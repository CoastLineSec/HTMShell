//! Event-driven development reload. No timer or filesystem work while idle.
mod source;

use self::source::Source;
use super::{PollFlags, ShellHostError, State, ValidatedManifest};
use std::collections::BTreeSet;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_millis(75);
const MAX_BATCH: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Batch {
    // First event fixes the upper bound. Later events move only the quiet edge.
    deadlines: Option<(Instant, Instant)>,
}

impl Batch {
    fn changed(&mut self, now: Instant) {
        let limit = self.deadlines.map_or(now + MAX_BATCH, |(_, limit)| limit);
        self.deadlines = Some(((now + QUIET).min(limit), limit));
    }

    fn timeout(&self, now: Instant) -> Option<Duration> {
        self.deadlines
            .map(|(due, _)| due.saturating_duration_since(now))
    }

    fn take_if_due(&mut self, now: Instant) -> bool {
        if self.timeout(now) == Some(Duration::ZERO) {
            self.deadlines = None;
            true
        } else {
            false
        }
    }
}

pub(super) struct DevelopmentWatch {
    source: Source,
    inputs: BTreeSet<PathBuf>,
    retry: Option<PathBuf>,
    batch: Batch,
}

fn arm(root: &Path, inputs: &BTreeSet<PathBuf>) -> Result<Source, ShellHostError> {
    Source::arm(root, inputs).map_err(|e| ShellHostError::io("watch package files", e))
}

impl DevelopmentWatch {
    pub(super) fn start(manifest: &mut ValidatedManifest) -> Result<Self, ShellHostError> {
        let inputs = manifest.watch_inputs();
        let source = arm(manifest.package_root(), &inputs)?;
        // Close the startup gap between discovering files and installing their
        // directory watches. Never present an unwatched graph.
        let checked = manifest
            .reload_live()
            .map_err(|e| ShellHostError::entry(manifest, e))?;
        if checked.watch_inputs() != inputs {
            return Err(ShellHostError::Manifest(
                "package inputs changed during watch startup; retry".into(),
            ));
        }
        *manifest = checked;
        Ok(Self {
            source,
            inputs,
            retry: None,
            batch: Batch::default(),
        })
    }

    pub(super) fn fd(&self) -> BorrowedFd<'_> {
        self.source.as_fd()
    }

    pub(super) fn timeout(&self, now: Instant) -> Option<Duration> {
        self.batch.timeout(now)
    }

    pub(super) fn on_events(
        &mut self,
        events: PollFlags,
        now: Instant,
    ) -> Result<(), ShellHostError> {
        if events.intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL) {
            return Err(ShellHostError::Manifest(
                "file notification source unavailable".into(),
            ));
        }
        if events.contains(PollFlags::IN)
            && self
                .source
                .drain()
                .map_err(|e| ShellHostError::io("read package events", e))?
        {
            self.batch.changed(now);
        }
        Ok(())
    }

    pub(super) fn reload_if_due(&mut self, state: &mut State, now: Instant) {
        if !self.batch.take_if_due(now) {
            return;
        }
        match self.replace(state) {
            Ok(Some(generation)) => {
                eprintln!("htmshell-live: installed package generation {generation}")
            }
            Ok(None) => {}
            Err(error) => {
                eprintln!("htmshell-live: reload rejected; keeping current shell: {error}")
            }
        }
    }

    fn read_candidate(
        &mut self,
        current: &ValidatedManifest,
    ) -> Result<ValidatedManifest, ShellHostError> {
        match current.prepare_replacement() {
            Ok(next) => Ok(next),
            Err(error) => {
                // A failed graph never becomes the watch set. Keep only the
                // exact missing dependency spelling in addition to active files.
                if let Some(path) = error.retry_input()
                    && !self.inputs.contains(path)
                    && self.retry.as_deref() != Some(path)
                {
                    let mut inputs = self.inputs.clone();
                    inputs.insert(path.to_owned());
                    self.source = arm(current.package_root(), &inputs)?;
                    self.retry = Some(path.to_owned());
                    // One bounded retry covers creation just before arm.
                    self.batch.changed(Instant::now());
                }
                Err(ShellHostError::entry(current, error))
            }
        }
    }

    fn replace(&mut self, state: &mut State) -> Result<Option<u64>, ShellHostError> {
        let current = state.active_manifest()?;
        // Directory replacement invalidates the old watch descriptors. Re-arm
        // first, then read. All writes during preparation remain queued.
        let mut covered = self.inputs.clone();
        covered.extend(self.retry.iter().cloned());
        self.source = arm(current.package_root(), &covered)?;
        let mut manifest = self.read_candidate(current)?;
        let inputs = manifest.watch_inputs();
        // The standalone entry is the entire configuration. A no-op save
        // should not retire all documents and reset their Clock subscriptions.
        // Never make this inference for packages with other inputs.
        if current.is_standalone()
            && self.retry.is_none()
            && inputs.len() == 1
            && inputs == self.inputs
            && let ([old], [new]) = (
                current.manifest().surfaces.as_slice(),
                manifest.manifest().surfaces.as_slice(),
            )
            && old.html() == new.html()
        {
            return Ok(None);
        }
        let mut provisional = None;
        if inputs != covered {
            provisional = Some(arm(current.package_root(), &inputs)?);
            // Edits can land between reading and re-arming, even if a
            // dependency was removed. Confirm under the new coverage.
            drop(manifest);
            manifest = self.read_candidate(current)?;
            if manifest.watch_inputs() != inputs {
                self.batch.changed(Instant::now());
                return Err(ShellHostError::Manifest(
                    "package inputs changed again during reload".into(),
                ));
            }
        }
        let generation = manifest.snapshot().generation().get();
        let staged = state.stage_replacement(manifest)?;
        state.commit_replacement(staged)?;
        if let Some(source) = provisional {
            self.source = source;
        }
        self.inputs = inputs;
        self.retry = None;
        Ok(Some(generation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_writes_have_one_deadline_bounded_by_first_change() {
        let start = Instant::now();
        let mut batch = Batch::default();
        assert_eq!(batch.timeout(start), None);
        for ms in [0, 60, 120, 180, 240] {
            let at = start + Duration::from_millis(ms);
            batch.changed(at);
            assert!(!batch.take_if_due(at));
            assert_eq!(
                batch.timeout(at),
                Some(QUIET.min(Duration::from_millis(250 - ms)))
            );
        }
        assert!(batch.take_if_due(start + MAX_BATCH));
        assert!(!batch.take_if_due(start + MAX_BATCH));
        batch.changed(start + MAX_BATCH);
        assert!(batch.take_if_due(start + MAX_BATCH + QUIET));
        assert_eq!(batch.timeout(start + MAX_BATCH + QUIET), None);
    }
}
