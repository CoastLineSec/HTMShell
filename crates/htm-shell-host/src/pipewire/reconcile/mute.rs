//! A default role is not a device identity. Issue a new, opaque stamp for
//! every uninterrupted period of authority over a particular concrete node.
//! These stamps stay private: public readings keep their existing meanings.

use super::{
    DEFAULT_AUDIO_SINK, DEFAULT_AUDIO_SOURCE, NodeRecord, PipeWireDelta,
    PipeWireNodeClassification, PipeWireNodeId, PipeWireNodeState, PipeWireReconciler,
    PipeWireSnapshot,
};
use htm_runtime::PipeWireAudioTarget;

const ROLES: [&str; 2] = [DEFAULT_AUDIO_SINK, DEFAULT_AUDIO_SOURCE];

#[derive(Debug, Clone, Copy)]
struct Lease {
    node: PipeWireNodeId,
    stamp: u64,
}

#[derive(Debug, Default)]
pub(super) struct MuteLeases {
    // Never reset on reconnect, metadata replacement or demand withdrawal.
    last_stamp: u64,
    active: [Option<Lease>; 2],
    revoked: bool,
}

pub(super) fn affected_node(delta: &PipeWireDelta) -> Option<u32> {
    match delta {
        PipeWireDelta::NodeAdded { raw_id, .. }
        | PipeWireDelta::NodePermissions { raw_id, .. }
        | PipeWireDelta::NodeTracking { raw_id, .. }
        | PipeWireDelta::NodeAudioTracking { raw_id, .. }
        | PipeWireDelta::NodeRemoved(raw_id) => Some(*raw_id),
        PipeWireDelta::NodeInfo(info) => Some(info.raw_id),
        PipeWireDelta::NodeAudioInfo(info) => Some(info.raw_id),
        _ => None,
    }
}

impl NodeRecord {
    fn name(&self) -> Option<&str> {
        self.detail_properties
            .as_ref()
            .unwrap_or(&self.registry_properties)
            .get("node.name")
            .map(String::as_str)
    }

    fn can_mute(&self, role: &str) -> bool {
        if !(self.ready
            && self.audio_tracked
            && self.writable
            && self.props_writable
            && self.muted.is_some())
            || self.mute_readonly
            || !matches!(
                self.state,
                PipeWireNodeState::Running | PipeWireNodeState::Idle | PipeWireNodeState::Suspended
            )
        {
            return false;
        }
        let props = self
            .detail_properties
            .as_ref()
            .unwrap_or(&self.registry_properties);
        let class = PipeWireNodeClassification::from_properties(
            props.get("media.class").map(String::as_str),
            props,
            self.input_ports,
            self.output_ports,
        );
        class.audio
            && !class.stream
            && match role {
                DEFAULT_AUDIO_SINK => class.sink,
                DEFAULT_AUDIO_SOURCE => class.source,
                _ => false,
            }
    }
}

impl PipeWireReconciler {
    pub(in crate::pipewire) fn mute_guard(&self, target: &PipeWireAudioTarget) -> Option<u64> {
        match target {
            PipeWireAudioTarget::DefaultSink => self.mute.active[0],
            PipeWireAudioTarget::DefaultSource => self.mute.active[1],
            _ => None,
        }
        .map(|lease| lease.stamp)
    }

    /// Invalidate *before* the next delta can restore the same apparent state.
    /// Inspect only the two active roles and the changed node, not all nodes.
    pub(super) fn observe_mute_eligibility(&mut self, changed_node: Option<u32>) {
        for (role, active) in ROLES.into_iter().zip(&mut self.mute.active) {
            let Some(lease) = *active else { continue };
            let id = lease.node.global_id;
            let assigned = self.metadata.get(role).and_then(|v| v.name.as_deref());
            let valid = self.nodes.get(&id).is_some_and(|node| {
                assigned.is_some()
                    && node.name() == assigned
                    && (changed_node != Some(id) || node.can_mute(role))
            });
            // A newly ambiguous name must not move a request to another device.
            let ambiguous = changed_node
                .filter(|other| *other != id)
                .and_then(|other| self.nodes.get(&other))
                .is_some_and(|other| other.name() == assigned);
            if !valid || ambiguous {
                *active = None;
                self.mute.revoked = true;
            }
        }
    }

    /// Issue stamps only for the final ready snapshot. A fresh stamp must
    /// reach input validation even if all visible readings compare equal.
    pub(super) fn refresh_mute_leases(&mut self, snapshot: &PipeWireSnapshot) -> bool {
        let mut changed = std::mem::take(&mut self.mute.revoked);
        let defaults = [
            &snapshot.defaults.actual_sink,
            &snapshot.defaults.actual_source,
        ];
        for ((role, target), active) in ROLES.into_iter().zip(defaults).zip(&mut self.mute.active) {
            let Some(id) = target.node.filter(|_| snapshot.ready) else {
                changed |= active.take().is_some();
                continue;
            };
            if active.is_some_and(|lease| lease.node == id) {
                continue;
            }
            changed |= active.take().is_some();
            let Some(node) = self.nodes.get(&id.global_id) else {
                continue;
            };
            if !node.can_mute(role)
                || self
                    .nodes
                    .values()
                    .any(|other| other.raw_id != id.global_id && other.name() == node.name())
            {
                continue;
            }
            // Exhaustion must never wrap a retired gesture back into validity.
            if let Some(stamp) = self.mute.last_stamp.checked_add(1) {
                self.mute.last_stamp = stamp;
                *active = Some(Lease { node: id, stamp });
                changed = true;
            }
        }
        changed
    }
}
