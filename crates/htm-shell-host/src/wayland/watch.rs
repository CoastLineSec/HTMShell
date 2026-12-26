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
    // Only names outside the accepted graph: one missing package manifest,
    // or the latest standalone entry's checked local and library paths.
    retry: BTreeSet<PathBuf>,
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
            retry: BTreeSet::new(),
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

    fn cover_retry(
        &mut self,
        root: &Path,
        retry: BTreeSet<PathBuf>,
    ) -> Result<bool, ShellHostError> {
        if retry == self.retry {
            return Ok(false);
        }
        let covered = self.inputs.union(&retry).cloned().collect();
        self.source = arm(root, &covered)?;
        self.retry = retry;
        Ok(true)
    }

    fn read_candidate(
        &mut self,
        current: &ValidatedManifest,
    ) -> Result<ValidatedManifest, ShellHostError> {
        match current.prepare_replacement() {
            Ok(next) => Ok(next),
            Err(error) => {
                let retry = if current.is_standalone() {
                    // Includes direct and transitive library manifests,
                    // even when the dependency itself was missing.
                    Some(
                        error
                            .standalone_retry_inputs()
                            .iter()
                            .filter(|path| !self.inputs.contains(*path))
                            .cloned()
                            .collect(),
                    )
                } else {
                    error
                        .retry_input()
                        .filter(|path| !self.inputs.contains(*path))
                        .map(|path| BTreeSet::from([path.to_owned()]))
                };
                if let Some(retry) = retry
                    && self.cover_retry(current.package_root(), retry)?
                {
                    // Recheck once after changing coverage, never on a
                    // repeated rejection of the same files.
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
        let mut covered = self.inputs.union(&self.retry).cloned().collect();
        self.source = arm(current.package_root(), &covered)?;
        let mut manifest = self.read_candidate(current)?;
        let inputs = manifest.watch_inputs();
        let mut provisional = None;
        if inputs != covered {
            if current.is_standalone() {
                // Even a validated library or stylesheet may fail layout
                // checks in stage_replacement. Allow repairs to just that
                // dependency without resaving the HTML.
                let retry = inputs.difference(&self.inputs).cloned().collect();
                self.cover_retry(current.package_root(), retry)?;
                covered = self.inputs.union(&self.retry).cloned().collect();
            }
            // If accepted files would be dropped, arm the narrower set now
            // but keep watching the old names until the replacement commits.
            if inputs != covered {
                provisional = Some(arm(current.package_root(), &inputs)?);
            }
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
        // The standalone comparison includes all frozen library inputs.
        // Do not retire its Clock on a no-op save.
        if inputs == self.inputs && current.same_html_entry(&manifest) {
            return Ok(None);
        }
        let generation = manifest.snapshot().generation().get();
        let staged = state.stage_replacement(manifest)?;
        state.commit_replacement(staged)?;
        if let Some(source) = provisional {
            self.source = source;
        }
        self.inputs = inputs;
        self.retry.clear();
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
