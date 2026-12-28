use super::model::{PipeWireNodeId, PipeWireNodeSnapshot};
use super::{CONTROL_TIMEOUT, PipeWireControlOutcome, PipeWireLifecycle, PipeWireSource};
use htm_runtime::{
    ExperimentalDocumentIdentity, PipeWireAudioOperation, PipeWireAudioTarget,
    PipeWireControlIdentity, PipeWireControlRequest, PipeWireControlState,
};
use std::collections::BTreeMap;
use std::time::Instant;

#[cfg(test)]
#[derive(Default)]
pub(super) struct ModeledMutes {
    pub(super) writes: Vec<(u32, bool)>,
    pub(super) denied: bool,
}

#[derive(Debug)]
pub(super) struct MuteOrigin {
    pub(super) target: PipeWireAudioTarget,
    // Standalone input captures a lease; packages retain their existing routing.
    pub(super) guard: Option<u64>,
}

#[derive(Debug)]
pub(super) struct PendingMute {
    pub(super) sent: bool,
    // Only the most recent contrary intent may follow a confirmed write.
    // Other observers must not inherit its authority on output/document loss.
    pub(super) queued: Option<(bool, PipeWireControlIdentity)>,
    pub(super) started: Instant,
    pub(super) controls: BTreeMap<PipeWireControlIdentity, MuteOrigin>,
}

impl PendingMute {
    fn prune_queue(&mut self) {
        if self
            .queued
            .as_ref()
            .is_some_and(|(_, owner)| !self.controls.contains_key(owner))
        {
            self.queued = None;
        }
    }
}

impl PipeWireSource {
    pub(crate) fn mute_guard(&self, target: &PipeWireAudioTarget) -> Option<u64> {
        if self.lifecycle != PipeWireLifecycle::Ready {
            return None;
        }
        self.reconciler.mute_guard(target)
    }

    pub(crate) fn request_standalone_mute(
        &mut self,
        request: PipeWireControlRequest,
        guard: u64,
    ) -> Result<(), String> {
        if !matches!(
            request.operation,
            PipeWireAudioOperation::Mute
                | PipeWireAudioOperation::Unmute
                | PipeWireAudioOperation::ToggleMute
        ) || request.volume.is_some()
        {
            return Err(
                "standalone PipeWire controls permit only parameterless mute operations".into(),
            );
        }
        if self.mute_guard(&request.target) != Some(guard) {
            self.control_counters.stale_writes_rejected = self
                .control_counters
                .stale_writes_rejected
                .saturating_add(1);
            self.sync_control_counters();
            return Err("standalone PipeWire mute gesture is stale or unavailable".into());
        }
        self.request_audio(request, Some(guard))
    }

    /// Closing one card or retiring one output must not retire another
    /// document's pending request, even when both target the same node.
    pub(crate) fn retire_mute_document(&mut self, generation: ExperimentalDocumentIdentity) {
        self.writes.retain(|_, coordinator| {
            if let Some(write) = &mut coordinator.mute {
                write
                    .controls
                    .retain(|id, _| id.document_generation != generation);
                write.prune_queue();
                if write.controls.is_empty() {
                    coordinator.mute = None;
                }
            }
            coordinator.mute.is_some() || coordinator.volume.is_some()
        });
        self.control_outcomes
            .retain(|result| result.control.document_generation != generation);
    }

    fn mute_origin_valid(&self, node: PipeWireNodeId, origin: &MuteOrigin) -> bool {
        self.resolve_control_target(&origin.target) == Ok(node)
            && origin
                .guard
                .is_none_or(|guard| self.mute_guard(&origin.target) == Some(guard))
    }

    pub(super) fn send_mute(
        &mut self,
        node: PipeWireNodeId,
        desired: bool,
        origin: &MuteOrigin,
    ) -> Result<(), String> {
        if !self.demand.audio_writes
            || node.connection_generation != self.snapshot().connection_generation
            || !self.mute_origin_valid(node, origin)
            || !self
                .snapshot()
                .nodes
                .iter()
                .any(|n| n.id == node && n.audio.can_set_mute)
        {
            return Err("PipeWire mute target is stale or unavailable".into());
        }
        self.submit_mute(node.global_id, desired)?;
        self.control_counters.mute_writes_sent =
            self.control_counters.mute_writes_sent.saturating_add(1);
        self.sync_control_counters();
        Ok(())
    }

    fn submit_mute(&mut self, raw_id: u32, desired: bool) -> Result<(), String> {
        #[cfg(test)]
        if let Some(transport) = &mut self.modeled_mutes {
            if transport.denied {
                return Err("modeled PipeWire mute submission denied".into());
            }
            transport.writes.push((raw_id, desired));
            return Ok(());
        }
        self.transport
            .as_ref()
            .ok_or_else(|| "PipeWire transport is unavailable".to_owned())?
            .set_node_mute(raw_id, desired)
    }

    pub(super) fn reconcile_mute(
        &mut self,
        id: PipeWireNodeId,
        node: Option<&PipeWireNodeSnapshot>,
        mut write: PendingMute,
        now: Instant,
    ) -> Option<PendingMute> {
        write.controls.retain(|control, origin| {
            if self.mute_origin_valid(id, origin) {
                return true;
            }
            self.control_outcomes.push(PipeWireControlOutcome {
                control: control.clone(),
                state: PipeWireControlState::Unavailable,
            });
            self.control_counters.stale_writes_rejected = self
                .control_counters
                .stale_writes_rejected
                .saturating_add(1);
            false
        });
        write.prune_queue();
        if write.controls.is_empty() {
            return None;
        }
        let state = node
            .filter(|n| n.audio.can_set_mute)
            .and_then(|n| n.audio.muted);
        let outcome = if state.is_none() {
            PipeWireControlState::Unavailable
        } else if now.duration_since(write.started) >= CONTROL_TIMEOUT {
            // Timer and provider readiness may arrive together. A late reading
            // is authoritative but must not authorize an expired follow-up.
            self.control_counters.writes_timed_out =
                self.control_counters.writes_timed_out.saturating_add(1);
            PipeWireControlState::Failed
        } else if state == Some(write.sent) {
            if let Some((queued, owner)) = write.queued.take() {
                let origin = write.controls.get(&owner)?;
                if self.send_mute(id, queued, origin).is_ok() {
                    write.sent = queued;
                    write.started = now;
                    return Some(write);
                }
                self.control_counters.writes_failed =
                    self.control_counters.writes_failed.saturating_add(1);
                PipeWireControlState::Failed
            } else {
                self.control_counters.writes_confirmed =
                    self.control_counters.writes_confirmed.saturating_add(1);
                PipeWireControlState::Idle
            }
        } else {
            return Some(write);
        };
        self.finish_controls(write.controls, outcome);
        None
    }
}
