mod model;
mod public;
mod reconcile;
mod transport;

use htm_runtime::{
    ContextualRepeatSnapshot, ItemBindingKey, MAX_PIPEWIRE_ACTIVE_PEAK_STREAMS, NumericValue,
    PipeWireAudioOperation, PipeWireAudioTarget, PipeWireControlIdentity, PipeWireControlRequest,
    PipeWireControlState, PipeWireDefaultControlRequest, PipeWireDefaultRole,
    PipeWireDefaultTarget, PipeWirePeakProjection, PipeWirePeakProjectionSet,
    PipeWirePeakStreamState, PipeWirePeakTarget, RepeatItemSnapshot,
};
pub use model::PipeWireAudioChannelPosition;
#[cfg(test)]
use model::PipeWireAvailability;
use model::PipeWireDelta;
pub(crate) use model::PipeWireSnapshot;
pub(crate) use public::{PipeWireDemand, PipeWireProjections};
pub use public::{PipeWireNodeDirection, PipeWireNodeType};
use reconcile::PipeWireReconciler;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fd::BorrowedFd;
use std::collections::{BTreeMap, BTreeSet};
use std::os::fd::RawFd;
use std::time::{Duration, Instant};
use transport::PipeWireTransport;

const RECONNECT_DELAYS: [Duration; 4] = [
    Duration::from_millis(250),
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
];
const DIAGNOSTIC_MAXIMUM_RUNTIME: Duration = Duration::from_secs(3);
const DIAGNOSTIC_SETTLE_TIME: Duration = Duration::from_millis(150);
const CONTROL_TIMEOUT: Duration = Duration::from_secs(2);
const VOLUME_WRITE_INTERVAL: Duration = Duration::from_millis(16);
const PEAK_PUBLICATION_INTERVAL: Duration = Duration::from_nanos(16_666_667);
const MAX_DEFAULT_CONTROL_IDENTITIES: usize = 4096;
const CONFIGURED_SINK_KEY: &str = "default.configured.audio.sink";
const CONFIGURED_SOURCE_KEY: &str = "default.configured.audio.source";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PipeWireControlOutcome {
    pub control: PipeWireControlIdentity,
    pub state: PipeWireControlState,
}

#[derive(Debug, Clone)]
struct PendingWrite<T> {
    sent: T,
    queued: Option<T>,
    started: Instant,
    layout_generation: Option<u64>,
    controls: BTreeMap<PipeWireControlIdentity, PipeWireAudioTarget>,
}

#[derive(Debug, Default)]
struct NodeWriteCoordinator {
    mute: Option<PendingWrite<bool>>,
    volume: Option<PendingWrite<Vec<model::FiniteVolume>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeakCoordinatorState {
    Starting,
    Ready,
    Failed,
    Unavailable,
}

#[derive(Debug)]
struct PeakCoordinator {
    stream_generation: u64,
    layout_generation: u64,
    state: PeakCoordinatorState,
    positions: Vec<u32>,
    peaks: Vec<model::FinitePeak>,
    // Graph changes can request a projection independently of the peak deadline.
    // Keep at most one unpublished vector out of that projection.
    pending: Option<model::FinitePeakVector>,
    last_publication: Instant,
    retry_deadline: Option<Instant>,
    backoff_index: usize,
}

impl PeakCoordinator {
    fn fail(&mut self, now: Instant, denied: bool) {
        self.pending = None;
        self.peaks.clear();
        if denied {
            self.state = PeakCoordinatorState::Unavailable;
            self.retry_deadline = None;
        } else {
            self.state = PeakCoordinatorState::Failed;
            self.retry_deadline = Some(now + RECONNECT_DELAYS[self.backoff_index]);
            self.backoff_index = (self.backoff_index + 1).min(RECONNECT_DELAYS.len() - 1);
        }
    }

    fn publish_if_due(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.last_publication) < PEAK_PUBLICATION_INTERVAL {
            return false;
        }
        let Some(vector) = self.pending.take() else {
            return false;
        };
        self.peaks.clear();
        self.peaks.extend_from_slice(vector.as_slice());
        self.state = PeakCoordinatorState::Ready;
        self.last_publication = now;
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreferredTarget {
    Node {
        id: model::PipeWireNodeId,
        name: String,
    },
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConfiguredValue {
    Cleared,
    Named(String),
    Unresolved,
}

#[derive(Debug, Clone)]
struct PendingDefaultWrite {
    sent: PreferredTarget,
    queued: Option<PreferredTarget>,
    started: Instant,
    connection_generation: u64,
    metadata_generation: u64,
    baseline: ConfiguredValue,
    controls: BTreeMap<PipeWireControlIdentity, PreferredTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PipeWireLifecycle {
    Dormant,
    Connecting,
    Synchronizing,
    Ready,
    Disconnected,
    Reconnecting,
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SynchronizationStage {
    First,
    Second,
    Ready,
}

pub(crate) struct PipeWireSource {
    lifecycle: PipeWireLifecycle,
    transport: Option<PipeWireTransport>,
    reconciler: PipeWireReconciler,
    next_generation: u64,
    expected_sync: Option<i32>,
    synchronization: SynchronizationStage,
    retry_deadline: Option<Instant>,
    backoff_index: usize,
    reconnect_attempts: u64,
    last_publication: Instant,
    demand: PipeWireDemand,
    writes: BTreeMap<model::PipeWireNodeId, NodeWriteCoordinator>,
    preferred_sink_write: Option<PendingDefaultWrite>,
    preferred_source_write: Option<PendingDefaultWrite>,
    control_outcomes: Vec<PipeWireControlOutcome>,
    control_counters: model::PipeWireControlCounters,
    peaks: BTreeMap<model::PipeWireNodeId, PeakCoordinator>,
    peak_capacity_denied: BTreeSet<model::PipeWireNodeId>,
    next_peak_stream_generation: u64,
    peak_publication_sequence: u64,
}

impl Default for PipeWireSource {
    fn default() -> Self {
        Self {
            lifecycle: PipeWireLifecycle::Dormant,
            transport: None,
            reconciler: PipeWireReconciler::default(),
            next_generation: 0,
            expected_sync: None,
            synchronization: SynchronizationStage::First,
            retry_deadline: None,
            backoff_index: 0,
            reconnect_attempts: 0,
            last_publication: Instant::now(),
            demand: PipeWireDemand::default(),
            writes: BTreeMap::new(),
            preferred_sink_write: None,
            preferred_source_write: None,
            control_outcomes: Vec::new(),
            control_counters: model::PipeWireControlCounters::default(),
            peaks: BTreeMap::new(),
            peak_capacity_denied: BTreeSet::new(),
            next_peak_stream_generation: 0,
            peak_publication_sequence: 0,
        }
    }
}

impl PipeWireSource {
    pub(crate) fn start(&mut self) {
        if self.lifecycle != PipeWireLifecycle::Dormant || self.demand.is_empty() {
            return;
        }
        self.attempt_connect(Instant::now(), false);
    }

    pub(crate) fn set_demand(&mut self, demand: PipeWireDemand) -> bool {
        if self.demand == demand {
            return false;
        }
        let preferred_capabilities_before = demand
            .is_empty()
            .then(|| preferred_capabilities(self.snapshot()));
        let was_empty = self.demand.is_empty();
        let had_audio = self.demand.audio_state || self.demand.audio_writes;
        let had_writes = self.demand.audio_writes;
        let had_sink_writes = self.demand.preferred_sink_writes;
        let had_source_writes = self.demand.preferred_source_writes;
        let peak_demand_changed = self.demand.peak_declarations != demand.peak_declarations;
        self.demand = demand.clone();
        let has_audio = demand.audio_state || demand.audio_writes;
        if !had_audio && has_audio {
            self.control_counters.audio_state_activations = self
                .control_counters
                .audio_state_activations
                .saturating_add(1);
        } else if had_audio && !has_audio {
            self.control_counters.audio_state_releases =
                self.control_counters.audio_state_releases.saturating_add(1);
        }
        self.sync_control_counters();
        if had_writes && !demand.audio_writes {
            self.finish_all_audio_controls(PipeWireControlState::Unavailable);
        }
        if had_sink_writes && !demand.preferred_sink_writes {
            self.finish_default_role(PipeWireDefaultRole::Sink, PipeWireControlState::Unavailable);
        }
        if had_source_writes && !demand.preferred_source_writes {
            self.finish_default_role(
                PipeWireDefaultRole::Source,
                PipeWireControlState::Unavailable,
            );
        }
        if demand.is_empty() {
            if let Some(transport) = self.transport.as_mut() {
                transport.stop_all_peak_streams();
            }
            self.sync_transport_resources();
            self.peaks.clear();
            self.peak_capacity_denied.clear();
            self.transport.take();
            self.retry_deadline = None;
            self.expected_sync = None;
            self.synchronization = SynchronizationStage::First;
            self.lifecycle = PipeWireLifecycle::Dormant;
            let _ = self.reconciler.mark_unavailable();
            if let Some(before) = preferred_capabilities_before.as_ref() {
                self.record_preferred_capability_updates(before);
            }
        } else if was_empty {
            self.start();
        } else if let Some(transport) = self.transport.as_mut() {
            transport.set_demand(demand);
            self.reconcile_callbacks(Instant::now());
        }
        if peak_demand_changed && !self.demand.is_empty() {
            self.reconcile_peak_demand(Instant::now());
        }
        true
    }

    pub(crate) fn lifecycle(&self) -> PipeWireLifecycle {
        self.lifecycle
    }

    pub(crate) fn snapshot(&self) -> &PipeWireSnapshot {
        self.reconciler.current()
    }

    pub(crate) fn resource_counters(&self) -> model::PipeWireResourceCounters {
        self.transport
            .as_ref()
            .map(PipeWireTransport::resources)
            .unwrap_or_else(|| self.snapshot().resources.clone())
    }

    pub(crate) fn peak_projections(&self) -> PipeWirePeakProjectionSet {
        let snapshot = self.snapshot();
        let mut projections = PipeWirePeakProjectionSet {
            default_sink_item_key: snapshot.defaults.actual_sink.node.map(node_item_key),
            default_source_item_key: snapshot.defaults.actual_source.node.map(node_item_key),
            monitorable_nodes: snapshot
                .nodes
                .iter()
                .filter(|node| {
                    public::can_monitor_peaks(snapshot, node)
                        && self.peaks.get(&node.id).is_none_or(|coordinator| {
                            coordinator.state != PeakCoordinatorState::Unavailable
                        })
                        && !self.peak_capacity_denied.contains(&node.id)
                })
                .map(|node| node_item_key(node.id))
                .collect(),
            nodes: BTreeMap::new(),
        };
        for (id, coordinator) in &self.peaks {
            let Some(node) = snapshot.nodes.iter().find(|node| node.id == *id) else {
                continue;
            };
            let positions =
                model::normalize_channel_positions(coordinator.peaks.len(), &coordinator.positions);
            let compensate = !node.properties.contains_key("device.id")
                && node.audio.channels.len() == coordinator.peaks.len();
            let peaks = coordinator
                .peaks
                .iter()
                .enumerate()
                .map(|(index, peak)| {
                    let mut value = peak.get();
                    if compensate {
                        let volume = node.audio.channels[index].get();
                        if volume > 0.0 {
                            value /= volume;
                        }
                    }
                    model::FinitePeak::new(value)
                })
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default();
            let maximum = peaks
                .iter()
                .map(|peak| peak.get())
                .fold(None::<f32>, |maximum, peak| {
                    Some(maximum.map_or(peak, |maximum| maximum.max(peak)))
                })
                .map(|value| NumericValue::Decimal(f64::from(value)))
                .unwrap_or(NumericValue::Unknown);
            let items = peaks
                .iter()
                .zip(&positions)
                .enumerate()
                .map(|(index, (peak, position))| RepeatItemSnapshot {
                    key: format!("{}:{index}:{}", coordinator.layout_generation, position.raw),
                    text: BTreeMap::from([
                        (ItemBindingKey::Position, position.token()),
                        (ItemBindingKey::PositionName, position.name()),
                        (ItemBindingKey::Status, "Ready".into()),
                        (
                            ItemBindingKey::IsAuxiliary,
                            if position.is_auxiliary() {
                                "true"
                            } else {
                                "false"
                            }
                            .into(),
                        ),
                        (
                            ItemBindingKey::IsCustom,
                            if position.is_custom() {
                                "true"
                            } else {
                                "false"
                            }
                            .into(),
                        ),
                    ]),
                    tokens: BTreeMap::from([
                        (ItemBindingKey::Position, position.token()),
                        (ItemBindingKey::Status, "ready".into()),
                        (
                            ItemBindingKey::IsAuxiliary,
                            if position.is_auxiliary() {
                                "true"
                            } else {
                                "false"
                            }
                            .into(),
                        ),
                        (
                            ItemBindingKey::IsCustom,
                            if position.is_custom() {
                                "true"
                            } else {
                                "false"
                            }
                            .into(),
                        ),
                    ]),
                    values: BTreeMap::from([
                        (ItemBindingKey::Index, NumericValue::Integer(index as i64)),
                        (
                            ItemBindingKey::Peak,
                            NumericValue::Decimal(f64::from(peak.get())),
                        ),
                    ]),
                    properties: BTreeMap::new(),
                    channels: None,
                    links: None,
                    link_groups: None,
                })
                .collect();
            projections.nodes.insert(
                node_item_key(*id),
                PipeWirePeakProjection {
                    node_item_key: node_item_key(*id),
                    stream_generation: coordinator.stream_generation,
                    layout_generation: coordinator.layout_generation,
                    state: match coordinator.state {
                        PeakCoordinatorState::Starting => PipeWirePeakStreamState::Starting,
                        PeakCoordinatorState::Ready => PipeWirePeakStreamState::Ready,
                        PeakCoordinatorState::Failed => PipeWirePeakStreamState::Failed,
                        PeakCoordinatorState::Unavailable => PipeWirePeakStreamState::Unavailable,
                    },
                    maximum: if coordinator.state == PeakCoordinatorState::Ready {
                        maximum
                    } else {
                        NumericValue::Unknown
                    },
                    channels: ContextualRepeatSnapshot {
                        source_generation: coordinator.layout_generation,
                        items: if coordinator.state == PeakCoordinatorState::Ready {
                            items
                        } else {
                            Vec::new()
                        },
                    },
                },
            );
        }
        projections
    }

    pub(crate) fn raw_poll_fd(&self) -> Option<RawFd> {
        self.transport.as_ref().map(PipeWireTransport::raw_fd)
    }

    pub(crate) fn retry_timeout(&self, now: Instant) -> Option<Duration> {
        let retry = self
            .retry_deadline
            .map(|deadline| deadline.saturating_duration_since(now));
        let control = self
            .writes
            .values()
            .flat_map(|coordinator| {
                [
                    coordinator.mute.as_ref().map(|write| write.started),
                    coordinator.volume.as_ref().map(|write| write.started),
                ]
            })
            .flatten()
            .min()
            .map(|started| (started + CONTROL_TIMEOUT).saturating_duration_since(now));
        let cadence = self
            .writes
            .iter()
            .filter_map(|(id, coordinator)| {
                let write = coordinator.volume.as_ref()?;
                let queued = write.queued.as_ref()?;
                let node = self.snapshot().nodes.iter().find(|node| node.id == *id)?;
                // Cadence can only advance a confirmed write. An unconfirmed
                // write waits for its provider event or the control timeout.
                (write.layout_generation == Some(node.audio.channel_layout_generation)
                    && !node.audio.channels.is_empty()
                    && volume_vectors_match(&node.audio.channels, &write.sent)
                    && !volume_vectors_match(&node.audio.channels, queued))
                .then(|| (write.started + VOLUME_WRITE_INTERVAL).saturating_duration_since(now))
            })
            .min();
        let default_control = [
            self.preferred_sink_write.as_ref(),
            self.preferred_source_write.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|write| (write.started + CONTROL_TIMEOUT).saturating_duration_since(now))
        .min();
        let peak = self
            .peaks
            .values()
            .flat_map(|coordinator| {
                [
                    coordinator
                        .pending
                        .is_some()
                        .then(|| coordinator.last_publication + PEAK_PUBLICATION_INTERVAL),
                    coordinator.retry_deadline,
                ]
            })
            .flatten()
            .map(|deadline| deadline.saturating_duration_since(now))
            .min();
        [retry, control, cadence, default_control, peak]
            .into_iter()
            .flatten()
            .min()
    }

    pub(crate) fn reconnect_if_due(&mut self, now: Instant) -> bool {
        let before = self.snapshot().sequence;
        let peak_before = self.peak_publication_sequence;
        self.reconcile_pending_writes(now);
        self.reconcile_peak_deadlines(now);
        if self.retry_deadline.is_some_and(|deadline| deadline <= now) {
            self.retry_deadline = None;
            self.attempt_connect(now, true);
        }
        self.snapshot().sequence != before || self.peak_publication_sequence != peak_before
    }

    pub(crate) fn handle_poll_error(&mut self, message: impl Into<String>) -> bool {
        let before = self.snapshot().sequence;
        self.disconnect(Instant::now(), message.into());
        self.snapshot().sequence != before
    }

    pub(crate) fn dispatch_ready(&mut self) -> bool {
        let before = self.snapshot().sequence;
        let peak_before = self.peak_publication_sequence;
        let Some(transport) = self.transport.as_mut() else {
            return false;
        };
        if let Err(error) = transport.dispatch_nonblocking() {
            self.disconnect(Instant::now(), error);
            return self.snapshot().sequence != before;
        }
        self.reconcile_callbacks(Instant::now());
        self.snapshot().sequence != before || self.peak_publication_sequence != peak_before
    }

    pub(crate) fn reconcile_callbacks(&mut self, now: Instant) {
        let (deltas, peak_events, peak_samples, mut resources) = {
            let Some(transport) = self.transport.as_mut() else {
                return;
            };
            let (peak_events, peak_samples) = transport.take_peak_staged();
            (
                transport.take_staged(),
                peak_events,
                peak_samples,
                transport.resources(),
            )
        };
        resources.reconnect_attempts = self.reconnect_attempts;
        self.reconciler.update_transport_counters(&resources);
        if deltas.is_empty() {
            self.reconcile_peak_events(peak_events, peak_samples, now);
            self.reconcile_peak_demand(now);
            return;
        }
        let preferred_capabilities = preferred_capabilities(self.snapshot());
        if let Some(error) = deltas.iter().find_map(|delta| match delta {
            PipeWireDelta::CoreError(message) | PipeWireDelta::SourceError(message) => {
                Some(message.clone())
            }
            _ => None,
        }) {
            self.disconnect(now, error);
            return;
        }
        let diagnostic_count = deltas
            .iter()
            .filter_map(|delta| match delta {
                PipeWireDelta::Diagnostic(message) => Some(message),
                _ => None,
            })
            .count();
        let audio_updates = deltas
            .iter()
            .filter(|delta| matches!(delta, PipeWireDelta::NodeAudioInfo(_)))
            .count();
        self.control_counters.audio_parameter_updates = self
            .control_counters
            .audio_parameter_updates
            .saturating_add(audio_updates as u64);
        self.sync_control_counters();
        self.reconciler.record_diagnostics(diagnostic_count);
        let completed = deltas
            .iter()
            .filter_map(|delta| match delta {
                PipeWireDelta::CoreDone(sequence) => Some(*sequence),
                _ => None,
            })
            .collect::<Vec<_>>();
        let graph_deltas = deltas.into_iter().filter(|delta| {
            !matches!(
                delta,
                PipeWireDelta::CoreDone(_)
                    | PipeWireDelta::CoreError(_)
                    | PipeWireDelta::SourceError(_)
                    | PipeWireDelta::Diagnostic(_)
            )
        });

        let result = if self.synchronization == SynchronizationStage::Ready {
            self.reconciler.apply(graph_deltas)
        } else {
            self.reconciler
                .apply_unpublished(graph_deltas)
                .map(|()| None)
        };
        let changed = match result {
            Ok(publication) => publication.is_some(),
            Err(error) => {
                self.disconnect(now, error.to_string());
                return;
            }
        };

        if completed
            .iter()
            .any(|sequence| Some(*sequence) == self.expected_sync)
        {
            match self.synchronization {
                SynchronizationStage::First => {
                    let Some(transport) = self.transport.as_ref() else {
                        self.disconnect(
                            now,
                            "PipeWire transport disappeared during synchronization".into(),
                        );
                        return;
                    };
                    let next = transport.request_sync(2);
                    match next {
                        Ok(sequence) => {
                            self.expected_sync = Some(sequence);
                            self.synchronization = SynchronizationStage::Second;
                        }
                        Err(error) => self.disconnect(now, error),
                    }
                }
                SynchronizationStage::Second => {
                    self.synchronization = SynchronizationStage::Ready;
                    self.expected_sync = None;
                    self.lifecycle = PipeWireLifecycle::Ready;
                    self.backoff_index = 0;
                    self.retry_deadline = None;
                    match self.reconciler.mark_ready() {
                        Ok(Some(_)) => self.last_publication = now,
                        Ok(None) => {}
                        Err(error) => self.disconnect(now, error.to_string()),
                    }
                }
                SynchronizationStage::Ready => {}
            }
        } else if self.synchronization == SynchronizationStage::Ready && changed {
            self.last_publication = now;
        }
        self.reconcile_pending_writes(now);
        self.record_preferred_capability_updates(&preferred_capabilities);
        self.reconcile_peak_events(peak_events, peak_samples, now);
        self.reconcile_peak_demand(now);
    }

    fn reconcile_peak_demand(&mut self, now: Instant) {
        // Defaults can move between nodes without any document changing.
        // Count aliases together before assigning the process-wide stream slots.
        let mut interests = BTreeMap::<_, usize>::new();
        for target in self.demand.peak_declarations.values() {
            if let Ok(id) = self.resolve_peak_target(target) {
                let count = interests.entry(id).or_default();
                *count = count.saturating_add(1);
            }
        }
        let mut desired = BTreeSet::new();
        self.peak_capacity_denied.clear();
        for (id, count) in interests {
            if count > htm_runtime::MAX_PIPEWIRE_PEAK_DECLARATIONS_PER_TARGET
                || desired.len() >= MAX_PIPEWIRE_ACTIVE_PEAK_STREAMS
            {
                self.peak_capacity_denied.insert(id);
            } else {
                desired.insert(id);
            }
        }
        let removed = self
            .peaks
            .keys()
            .filter(|id| !desired.contains(id))
            .copied()
            .collect::<Vec<_>>();
        for id in removed {
            if let Some(transport) = self.transport.as_mut() {
                transport.stop_peak_stream(id.global_id);
            }
            self.peaks.remove(&id);
            self.peak_publication_sequence = self.peak_publication_sequence.saturating_add(1);
        }
        for id in desired {
            if self.peaks.contains_key(&id) {
                continue;
            }
            let Some(node) = self
                .snapshot()
                .nodes
                .iter()
                .find(|node| node.id == id)
                .cloned()
            else {
                continue;
            };
            self.next_peak_stream_generation = self.next_peak_stream_generation.saturating_add(1);
            let stream_generation = self.next_peak_stream_generation;
            let target = node
                .properties
                .get("object.serial")
                .cloned()
                .unwrap_or_else(|| node.raw_global_id.to_string());
            let started = self.transport.as_mut().map_or_else(
                || Err("PipeWire transport is unavailable".to_owned()),
                |transport| {
                    transport.start_peak_stream(
                        node.raw_global_id,
                        stream_generation,
                        &target,
                        node.classification.sink,
                    )
                },
            );
            let mut coordinator = PeakCoordinator {
                stream_generation,
                layout_generation: 0,
                state: PeakCoordinatorState::Starting,
                positions: Vec::new(),
                peaks: Vec::new(),
                pending: None,
                last_publication: now.checked_sub(PEAK_PUBLICATION_INTERVAL).unwrap_or(now),
                retry_deadline: None,
                backoff_index: 0,
            };
            if let Err(error) = started {
                coordinator.fail(now, transport::is_permission_denial(&error));
            }
            self.peaks.insert(id, coordinator);
            self.peak_publication_sequence = self.peak_publication_sequence.saturating_add(1);
        }
    }

    fn resolve_peak_target(
        &self,
        target: &PipeWirePeakTarget,
    ) -> Result<model::PipeWireNodeId, String> {
        let id = match target {
            PipeWirePeakTarget::NodeItem {
                source_generation,
                item_key,
            } => {
                let id = parse_node_item_key(item_key)?;
                if id.connection_generation != *source_generation {
                    return Err("PipeWire peak node target is stale".into());
                }
                id
            }
            PipeWirePeakTarget::DefaultSink => self
                .snapshot()
                .defaults
                .actual_sink
                .node
                .ok_or_else(|| "PipeWire default sink is unresolved".to_owned())?,
            PipeWirePeakTarget::DefaultSource => self
                .snapshot()
                .defaults
                .actual_source
                .node
                .ok_or_else(|| "PipeWire default source is unresolved".to_owned())?,
        };
        self.snapshot()
            .nodes
            .iter()
            .find(|node| node.id == id)
            .is_some_and(|node| public::can_monitor_peaks(self.snapshot(), node))
            .then_some(id)
            .ok_or_else(|| "PipeWire peak target is unavailable".into())
    }

    fn reconcile_peak_events(
        &mut self,
        events: Vec<model::PipeWirePeakEvent>,
        samples: Vec<model::PipeWirePeakSamples>,
        now: Instant,
    ) {
        for event in events {
            let (raw_id, stream_generation) = match &event {
                model::PipeWirePeakEvent::Starting {
                    raw_id,
                    stream_generation,
                }
                | model::PipeWirePeakEvent::Format {
                    raw_id,
                    stream_generation,
                    ..
                }
                | model::PipeWirePeakEvent::Failed {
                    raw_id,
                    stream_generation,
                    ..
                } => (*raw_id, *stream_generation),
            };
            let id = model::PipeWireNodeId {
                connection_generation: self.snapshot().connection_generation,
                global_id: raw_id,
            };
            let Some(coordinator) = self.peaks.get_mut(&id) else {
                continue;
            };
            if coordinator.stream_generation != stream_generation {
                continue;
            }
            // Stopping a stream can enqueue another disconnect. A failed
            // generation is terminal, and a denial takes precedence over a
            // generic failure regardless of the order in the callback batch.
            if coordinator.state == PeakCoordinatorState::Unavailable
                || (coordinator.state == PeakCoordinatorState::Failed
                    && !matches!(event, model::PipeWirePeakEvent::Failed { denied: true, .. }))
            {
                continue;
            }
            match event {
                model::PipeWirePeakEvent::Starting { .. } => {
                    coordinator.state = PeakCoordinatorState::Starting;
                }
                model::PipeWirePeakEvent::Format {
                    layout_generation,
                    positions,
                    ..
                } => {
                    if layout_generation <= coordinator.layout_generation {
                        continue;
                    }
                    coordinator.layout_generation = layout_generation;
                    coordinator.positions = positions;
                    coordinator.peaks.clear();
                    coordinator.state = PeakCoordinatorState::Starting;
                    coordinator.pending = None;
                    coordinator.retry_deadline = None;
                    if !coordinator.positions.is_empty() {
                        coordinator.backoff_index = 0;
                    }
                    self.peak_publication_sequence =
                        self.peak_publication_sequence.saturating_add(1);
                }
                model::PipeWirePeakEvent::Failed { denied, .. } => {
                    coordinator.fail(now, denied);
                    if let Some(transport) = self.transport.as_mut() {
                        transport.stop_peak_stream(raw_id);
                    }
                    self.peak_publication_sequence =
                        self.peak_publication_sequence.saturating_add(1);
                }
            }
        }
        for sample in samples {
            let id = model::PipeWireNodeId {
                connection_generation: self.snapshot().connection_generation,
                global_id: sample.raw_id,
            };
            let Some(coordinator) = self.peaks.get_mut(&id) else {
                continue;
            };
            if coordinator.stream_generation != sample.stream_generation
                || matches!(
                    coordinator.state,
                    PeakCoordinatorState::Failed | PeakCoordinatorState::Unavailable
                )
            {
                continue;
            }
            let peaks = sample.peaks.as_slice();
            if sample.layout_generation == 0
                || coordinator.layout_generation != sample.layout_generation
                || peaks.len() != coordinator.positions.len()
            {
                continue;
            }
            if coordinator.peaks == peaks || coordinator.pending.as_ref() == Some(&sample.peaks) {
                if coordinator.peaks == peaks {
                    coordinator.pending = None;
                }
                if let Some(transport) = self.transport.as_mut() {
                    transport.record_peak_duplicate();
                }
                continue;
            }
            coordinator.pending = Some(sample.peaks);
            coordinator.retry_deadline = None;
            coordinator.backoff_index = 0;
            if coordinator.publish_if_due(now) {
                if let Some(transport) = self.transport.as_mut() {
                    transport.record_peak_publications(1);
                }
                self.peak_publication_sequence = self.peak_publication_sequence.saturating_add(1);
            }
        }
    }

    fn reconcile_peak_deadlines(&mut self, now: Instant) {
        let retries = self
            .peaks
            .iter()
            .filter(|(_, coordinator)| {
                coordinator
                    .retry_deadline
                    .is_some_and(|deadline| deadline <= now)
            })
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        for id in retries {
            let Some(node) = self
                .snapshot()
                .nodes
                .iter()
                .find(|node| node.id == id)
                .cloned()
            else {
                self.peaks.remove(&id);
                continue;
            };
            let Some(coordinator) = self.peaks.get_mut(&id) else {
                continue;
            };
            coordinator.retry_deadline = None;
            self.next_peak_stream_generation = self.next_peak_stream_generation.saturating_add(1);
            coordinator.stream_generation = self.next_peak_stream_generation;
            coordinator.layout_generation = 0;
            coordinator.positions.clear();
            coordinator.peaks.clear();
            coordinator.pending = None;
            coordinator.state = PeakCoordinatorState::Starting;
            let target = node
                .properties
                .get("object.serial")
                .cloned()
                .unwrap_or_else(|| node.raw_global_id.to_string());
            let result = self.transport.as_mut().map_or_else(
                || Err("PipeWire transport is unavailable".to_owned()),
                |transport| {
                    transport.start_peak_stream(
                        node.raw_global_id,
                        coordinator.stream_generation,
                        &target,
                        node.classification.sink,
                    )
                },
            );
            if let Err(error) = result {
                coordinator.fail(now, transport::is_permission_denial(&error));
            }
            self.peak_publication_sequence = self.peak_publication_sequence.saturating_add(1);
        }
        let mut publications = 0u64;
        for coordinator in self.peaks.values_mut() {
            if coordinator.publish_if_due(now) {
                publications = publications.saturating_add(1);
                self.peak_publication_sequence = self.peak_publication_sequence.saturating_add(1);
            }
        }
        if publications > 0
            && let Some(transport) = self.transport.as_mut()
        {
            transport.record_peak_publications(publications);
        }
    }

    pub(crate) fn request_control(
        &mut self,
        request: PipeWireControlRequest,
    ) -> Result<(), String> {
        if !self.demand.audio_writes {
            return Err("PipeWire audio writes have no active document demand".into());
        }
        let node_id = match self.resolve_control_target(&request.target) {
            Ok(node_id) => node_id,
            Err(error) => {
                self.control_counters.stale_writes_rejected = self
                    .control_counters
                    .stale_writes_rejected
                    .saturating_add(1);
                if matches!(
                    request.operation,
                    PipeWireAudioOperation::SetVolume | PipeWireAudioOperation::SetChannelVolume
                ) {
                    self.control_counters.stale_vectors_rejected = self
                        .control_counters
                        .stale_vectors_rejected
                        .saturating_add(1);
                    if matches!(request.operation, PipeWireAudioOperation::SetChannelVolume) {
                        self.control_counters.layout_invalidated_intents = self
                            .control_counters
                            .layout_invalidated_intents
                            .saturating_add(1);
                    }
                }
                self.sync_control_counters();
                return Err(error);
            }
        };
        let node = self
            .snapshot()
            .nodes
            .iter()
            .find(|node| node.id == node_id)
            .cloned()
            .ok_or_else(|| "PipeWire audio target is unavailable".to_owned())?;
        match request.operation {
            PipeWireAudioOperation::Mute
            | PipeWireAudioOperation::Unmute
            | PipeWireAudioOperation::ToggleMute => {
                if matches!(request.target, PipeWireAudioTarget::ChannelItem { .. }) {
                    return Err("PipeWire mute operations cannot target a channel".into());
                }
                if !node.audio.can_set_mute {
                    return Err("PipeWire audio target does not permit mute control".into());
                }
                let current = node
                    .audio
                    .muted
                    .ok_or_else(|| "PipeWire mute state is unavailable".to_owned())?;
                let desired = match request.operation {
                    PipeWireAudioOperation::Mute => true,
                    PipeWireAudioOperation::Unmute => false,
                    PipeWireAudioOperation::ToggleMute => !current,
                    PipeWireAudioOperation::SetVolume
                    | PipeWireAudioOperation::SetChannelVolume => unreachable!(),
                };
                if self
                    .writes
                    .get(&node_id)
                    .and_then(|coordinator| coordinator.mute.as_ref())
                    .is_none()
                    && current == desired
                {
                    self.control_counters.duplicate_writes_suppressed = self
                        .control_counters
                        .duplicate_writes_suppressed
                        .saturating_add(1);
                    self.sync_control_counters();
                    self.control_outcomes.push(PipeWireControlOutcome {
                        control: request.control,
                        state: PipeWireControlState::Idle,
                    });
                    return Ok(());
                }
                let pending = self.writes.entry(node_id).or_default().mute.as_mut();
                if let Some(pending) = pending {
                    self.control_counters.writes_coalesced =
                        self.control_counters.writes_coalesced.saturating_add(1);
                    pending.queued = (pending.sent != desired).then_some(desired);
                    pending
                        .controls
                        .insert(request.control.clone(), request.target.clone());
                } else {
                    if let Err(error) = self.send_mute(node_id, desired) {
                        self.control_counters.writes_failed =
                            self.control_counters.writes_failed.saturating_add(1);
                        self.sync_control_counters();
                        return Err(error);
                    }
                    self.writes.entry(node_id).or_default().mute = Some(PendingWrite {
                        sent: desired,
                        queued: None,
                        started: Instant::now(),
                        layout_generation: None,
                        controls: BTreeMap::from([(
                            request.control.clone(),
                            request.target.clone(),
                        )]),
                    });
                }
            }
            PipeWireAudioOperation::SetVolume | PipeWireAudioOperation::SetChannelVolume => {
                if matches!(request.operation, PipeWireAudioOperation::SetVolume)
                    == matches!(request.target, PipeWireAudioTarget::ChannelItem { .. })
                {
                    return Err("PipeWire volume operation and target do not match".into());
                }
                if !node.audio.can_set_volume {
                    return Err("PipeWire audio target does not permit volume control".into());
                }
                let desired_value = request
                    .volume
                    .and_then(|volume| model::FiniteVolume::new(volume.get() as f32))
                    .filter(|volume| volume.get() <= model::MAX_PERCEPTUAL_VOLUME)
                    .ok_or_else(|| "PipeWire volume request is outside its bound".to_owned())?;
                if node.audio.channels.is_empty() {
                    return Err("PipeWire channel volume state is unavailable".into());
                }
                match request.operation {
                    PipeWireAudioOperation::SetVolume => {
                        self.control_counters.average_intents =
                            self.control_counters.average_intents.saturating_add(1);
                    }
                    PipeWireAudioOperation::SetChannelVolume => {
                        self.control_counters.channel_intents =
                            self.control_counters.channel_intents.saturating_add(1);
                    }
                    _ => unreachable!(),
                }
                let base = self
                    .writes
                    .get(&node_id)
                    .and_then(|coordinator| coordinator.volume.as_ref())
                    .map(|pending| pending.queued.as_ref().unwrap_or(&pending.sent).clone())
                    .unwrap_or_else(|| node.audio.channels.clone());
                let desired = desired_volume_vector(
                    request.operation,
                    &request.target,
                    &node,
                    base,
                    desired_value,
                )
                .inspect_err(|_| {
                    self.control_counters.stale_vectors_rejected = self
                        .control_counters
                        .stale_vectors_rejected
                        .saturating_add(1);
                    if matches!(request.operation, PipeWireAudioOperation::SetChannelVolume) {
                        self.control_counters.layout_invalidated_intents = self
                            .control_counters
                            .layout_invalidated_intents
                            .saturating_add(1);
                    }
                })?;
                if self
                    .writes
                    .get(&node_id)
                    .and_then(|coordinator| coordinator.volume.as_ref())
                    .is_none()
                    && volume_vectors_match(&node.audio.channels, &desired)
                {
                    self.control_counters.duplicate_writes_suppressed = self
                        .control_counters
                        .duplicate_writes_suppressed
                        .saturating_add(1);
                    self.control_counters.duplicate_vectors_suppressed = self
                        .control_counters
                        .duplicate_vectors_suppressed
                        .saturating_add(1);
                    self.sync_control_counters();
                    self.control_outcomes.push(PipeWireControlOutcome {
                        control: request.control,
                        state: PipeWireControlState::Idle,
                    });
                    return Ok(());
                }
                let pending = self.writes.entry(node_id).or_default().volume.as_mut();
                if let Some(pending) = pending {
                    self.control_counters.writes_coalesced =
                        self.control_counters.writes_coalesced.saturating_add(1);
                    self.control_counters.vectors_coalesced =
                        self.control_counters.vectors_coalesced.saturating_add(1);
                    pending.queued =
                        (!volume_vectors_match(&pending.sent, &desired)).then_some(desired);
                    pending
                        .controls
                        .insert(request.control.clone(), request.target.clone());
                } else {
                    if let Err(error) = self.send_volume(&node, &desired) {
                        self.control_counters.writes_failed =
                            self.control_counters.writes_failed.saturating_add(1);
                        self.control_counters.vectors_failed =
                            self.control_counters.vectors_failed.saturating_add(1);
                        self.sync_control_counters();
                        return Err(error);
                    }
                    self.writes.entry(node_id).or_default().volume = Some(PendingWrite {
                        sent: desired,
                        queued: None,
                        started: Instant::now(),
                        layout_generation: Some(node.audio.channel_layout_generation),
                        controls: BTreeMap::from([(
                            request.control.clone(),
                            request.target.clone(),
                        )]),
                    });
                }
            }
        }
        self.control_outcomes.push(PipeWireControlOutcome {
            control: request.control,
            state: PipeWireControlState::Pending,
        });
        self.sync_control_counters();
        Ok(())
    }

    pub(crate) fn request_default_control(
        &mut self,
        request: PipeWireDefaultControlRequest,
    ) -> Result<(), String> {
        let demanded = match request.role {
            PipeWireDefaultRole::Sink => self.demand.preferred_sink_writes,
            PipeWireDefaultRole::Source => self.demand.preferred_source_writes,
        };
        if !demanded || !self.demand.configured_default_writes {
            return Err("PipeWire configured-default writes have no active document demand".into());
        }
        let target = self.resolve_default_target(request.role, &request.target)?;
        let authoritative = self.configured_value(request.role);
        // Both roles draw from one process budget. Check before taking either
        // coordinator or sending a write; confirmed no-ops retain no identity.
        let sink = self.preferred_sink_write.as_ref();
        let source = self.preferred_source_write.as_ref();
        let current = match request.role {
            PipeWireDefaultRole::Sink => sink,
            PipeWireDefaultRole::Source => source,
        };
        let needs_slot = match current {
            Some(write) => !write.controls.contains_key(&request.control),
            None => !target_matches_configured(&target, &authoritative),
        };
        if needs_slot
            && sink
                .map_or(0, |w| w.controls.len())
                .saturating_add(source.map_or(0, |w| w.controls.len()))
                >= MAX_DEFAULT_CONTROL_IDENTITIES
        {
            return Err("PipeWire preferred-default control identity limit reached".into());
        }
        let mut pending = self.take_default_role(request.role);
        if let Some(write) = pending.as_mut() {
            if write.sent == target {
                if let Some(replaced) = write.queued.take() {
                    let replaced_controls =
                        take_controls_for_target(&mut write.controls, &replaced);
                    self.finish_preferred_controls(replaced_controls, PipeWireControlState::Failed);
                    self.control_counters.default_requests_replaced = self
                        .control_counters
                        .default_requests_replaced
                        .saturating_add(1);
                }
                self.control_counters.duplicate_writes_suppressed = self
                    .control_counters
                    .duplicate_writes_suppressed
                    .saturating_add(1);
            } else if write.queued.as_ref() == Some(&target) {
                self.control_counters.duplicate_writes_suppressed = self
                    .control_counters
                    .duplicate_writes_suppressed
                    .saturating_add(1);
            } else {
                if let Some(replaced) = write.queued.replace(target.clone()) {
                    let replaced_controls =
                        take_controls_for_target(&mut write.controls, &replaced);
                    self.finish_preferred_controls(replaced_controls, PipeWireControlState::Failed);
                    self.control_counters.default_requests_replaced = self
                        .control_counters
                        .default_requests_replaced
                        .saturating_add(1);
                } else {
                    self.control_counters.default_requests_queued = self
                        .control_counters
                        .default_requests_queued
                        .saturating_add(1);
                }
            }
            write.controls.insert(request.control.clone(), target);
            self.put_default_role(request.role, pending);
        } else if target_matches_configured(&target, &authoritative) {
            self.control_counters.duplicate_writes_suppressed = self
                .control_counters
                .duplicate_writes_suppressed
                .saturating_add(1);
            self.control_outcomes.push(PipeWireControlOutcome {
                control: request.control,
                state: PipeWireControlState::Idle,
            });
            self.sync_control_counters();
            return Ok(());
        } else {
            if let Err(error) = self.send_preferred_default(request.role, &target) {
                self.control_counters.default_failures =
                    self.control_counters.default_failures.saturating_add(1);
                self.sync_control_counters();
                return Err(error);
            }
            let snapshot = self.snapshot();
            pending = Some(PendingDefaultWrite {
                sent: target.clone(),
                queued: None,
                started: Instant::now(),
                connection_generation: snapshot.connection_generation,
                metadata_generation: snapshot.defaults.metadata_generation,
                baseline: authoritative,
                controls: BTreeMap::from([(request.control.clone(), target)]),
            });
            self.put_default_role(request.role, pending);
        }
        match request.role {
            PipeWireDefaultRole::Sink => {
                self.control_counters.sink_requests_accepted = self
                    .control_counters
                    .sink_requests_accepted
                    .saturating_add(1);
            }
            PipeWireDefaultRole::Source => {
                self.control_counters.source_requests_accepted = self
                    .control_counters
                    .source_requests_accepted
                    .saturating_add(1);
            }
        }
        self.control_outcomes.push(PipeWireControlOutcome {
            control: request.control,
            state: PipeWireControlState::Pending,
        });
        self.sync_control_counters();
        Ok(())
    }

    pub(crate) fn take_control_outcomes(&mut self) -> Vec<PipeWireControlOutcome> {
        std::mem::take(&mut self.control_outcomes)
    }

    /// Only for a committed replacement of *all* documents, not output loss.
    /// Already sent writes may still change authoritative state. Drop their
    /// old controls and follow-up intents even if demand is identical.
    pub(crate) fn retire_document_requests(&mut self) {
        self.writes.clear();
        self.preferred_sink_write = None;
        self.preferred_source_write = None;
        self.control_outcomes.clear();
    }

    pub(crate) fn shutdown(&mut self) {
        self.lifecycle = PipeWireLifecycle::Stopping;
        self.retry_deadline = None;
        self.expected_sync = None;
        if let Some(transport) = self.transport.as_mut() {
            transport.stop_all_peak_streams();
        }
        self.sync_transport_resources();
        self.transport.take();
        self.peaks.clear();
        self.peak_capacity_denied.clear();
        self.finish_all_controls(PipeWireControlState::Unavailable);
    }

    fn attempt_connect(&mut self, now: Instant, reconnect: bool) {
        self.lifecycle = if reconnect {
            PipeWireLifecycle::Reconnecting
        } else {
            PipeWireLifecycle::Connecting
        };
        if reconnect {
            self.reconnect_attempts = self.reconnect_attempts.saturating_add(1);
        }
        self.next_generation = self.next_generation.saturating_add(1);
        self.peaks.clear();
        self.peak_capacity_denied.clear();
        self.peak_publication_sequence = self.peak_publication_sequence.saturating_add(1);
        if self.next_generation == 0 {
            self.next_generation = 1;
        }
        if self
            .reconciler
            .begin_generation(self.next_generation)
            .is_err()
        {
            self.disconnect(now, "failed to begin PipeWire generation".into());
            return;
        }
        let transport = match PipeWireTransport::connect(self.next_generation, self.demand.clone())
        {
            Ok(transport) => transport,
            Err(error) => {
                self.disconnect(now, error);
                return;
            }
        };
        let sequence = match transport.request_sync(1) {
            Ok(sequence) => sequence,
            Err(error) => {
                self.transport = Some(transport);
                self.disconnect(now, error);
                return;
            }
        };
        self.transport = Some(transport);
        self.expected_sync = Some(sequence);
        self.synchronization = SynchronizationStage::First;
        self.lifecycle = PipeWireLifecycle::Synchronizing;
    }

    fn disconnect(&mut self, now: Instant, _reason: String) {
        let preferred_capabilities_before = preferred_capabilities(self.snapshot());
        self.finish_all_controls(PipeWireControlState::Unavailable);
        if let Some(transport) = self.transport.as_mut() {
            transport.stop_all_peak_streams();
        }
        self.sync_transport_resources();
        self.transport.take();
        self.peaks.clear();
        self.peak_capacity_denied.clear();
        self.peak_publication_sequence = self.peak_publication_sequence.saturating_add(1);
        self.expected_sync = None;
        self.synchronization = SynchronizationStage::First;
        self.lifecycle = PipeWireLifecycle::Disconnected;
        let _ = self.reconciler.mark_unavailable();
        self.record_preferred_capability_updates(&preferred_capabilities_before);
        if self.demand.is_empty() {
            self.retry_deadline = None;
            self.lifecycle = PipeWireLifecycle::Dormant;
            self.last_publication = now;
            return;
        }
        let delay = RECONNECT_DELAYS[self.backoff_index.min(RECONNECT_DELAYS.len() - 1)];
        self.backoff_index = (self.backoff_index + 1).min(RECONNECT_DELAYS.len() - 1);
        self.retry_deadline = Some(now + delay);
        self.lifecycle = PipeWireLifecycle::Reconnecting;
        self.last_publication = now;
    }

    fn sync_transport_resources(&mut self) {
        let Some(transport) = self.transport.as_ref() else {
            return;
        };
        let mut resources = transport.resources();
        resources.reconnect_attempts = self.reconnect_attempts;
        self.reconciler.update_transport_counters(&resources);
    }

    fn resolve_control_target(
        &self,
        target: &PipeWireAudioTarget,
    ) -> Result<model::PipeWireNodeId, String> {
        let snapshot = self.snapshot();
        match target {
            PipeWireAudioTarget::DefaultSink => snapshot
                .defaults
                .actual_sink
                .node
                .ok_or_else(|| "default PipeWire sink is unresolved".into()),
            PipeWireAudioTarget::DefaultSource => snapshot
                .defaults
                .actual_source
                .node
                .ok_or_else(|| "default PipeWire source is unresolved".into()),
            PipeWireAudioTarget::NodeItem {
                source_generation,
                item_key,
            } => {
                if *source_generation != snapshot.connection_generation {
                    return Err("PipeWire node target belongs to a stale generation".into());
                }
                let id = parse_node_item_key(item_key)?;
                snapshot
                    .nodes
                    .iter()
                    .any(|node| node.id == id)
                    .then_some(id)
                    .ok_or_else(|| "PipeWire node target is unavailable".into())
            }
            PipeWireAudioTarget::ChannelItem {
                source_generation,
                node_item_key,
                ..
            } => {
                if *source_generation != snapshot.connection_generation {
                    return Err("PipeWire node target belongs to a stale generation".into());
                }
                let id = parse_node_item_key(node_item_key)?;
                let node = snapshot
                    .nodes
                    .iter()
                    .find(|node| node.id == id)
                    .ok_or_else(|| "PipeWire node target is unavailable".to_owned())?;
                channel_target_index(target, node)?;
                Ok(id)
            }
        }
    }

    fn resolve_default_target(
        &self,
        role: PipeWireDefaultRole,
        target: &PipeWireDefaultTarget,
    ) -> Result<PreferredTarget, String> {
        let snapshot = self.snapshot();
        if !snapshot.ready
            || !snapshot.defaults.metadata_available
            || !snapshot.defaults.metadata_writable
        {
            return Err("PipeWire configured-default metadata is not writable".into());
        }
        match target {
            PipeWireDefaultTarget::Clear => Ok(PreferredTarget::Clear),
            PipeWireDefaultTarget::NodeItem {
                source_generation,
                item_key,
            } => {
                if *source_generation != snapshot.connection_generation {
                    return Err(
                        "PipeWire preferred-default target belongs to a stale generation".into(),
                    );
                }
                let id = parse_node_item_key(item_key)?;
                let node = snapshot
                    .nodes
                    .iter()
                    .find(|node| node.id == id)
                    .ok_or_else(|| "PipeWire preferred-default target is unavailable".to_owned())?;
                let eligible = node.ready
                    && node.classification.audio
                    && match role {
                        PipeWireDefaultRole::Sink => node.classification.sink,
                        PipeWireDefaultRole::Source => node.classification.source,
                    };
                if !eligible {
                    return Err(
                        "PipeWire node is not eligible for the requested default role".into(),
                    );
                }
                let name = node
                    .name
                    .as_ref()
                    .filter(|name| !name.is_empty())
                    .cloned()
                    .ok_or_else(|| {
                        "PipeWire node lacks the name required by configured-default metadata"
                            .to_owned()
                    })?;
                if name.len() > model::MAX_NODE_TEXT_BYTES || name.contains('\0') {
                    return Err("PipeWire configured-default node name is invalid".into());
                }
                Ok(PreferredTarget::Node { id, name })
            }
        }
    }

    fn configured_value(&self, role: PipeWireDefaultRole) -> ConfiguredValue {
        let target = match role {
            PipeWireDefaultRole::Sink => &self.snapshot().defaults.configured_sink,
            PipeWireDefaultRole::Source => &self.snapshot().defaults.configured_source,
        };
        if let Some(name) = &target.metadata_name {
            ConfiguredValue::Named(name.clone())
        } else if target.unresolved_value.is_some() {
            ConfiguredValue::Unresolved
        } else {
            ConfiguredValue::Cleared
        }
    }

    fn send_preferred_default(
        &mut self,
        role: PipeWireDefaultRole,
        target: &PreferredTarget,
    ) -> Result<(), String> {
        let value = encode_preferred_target(target)?;
        let key = match role {
            PipeWireDefaultRole::Sink => CONFIGURED_SINK_KEY,
            PipeWireDefaultRole::Source => CONFIGURED_SOURCE_KEY,
        };
        self.transport
            .as_ref()
            .ok_or_else(|| "PipeWire transport is unavailable".to_owned())?
            .set_configured_default(key, value.as_deref())?;
        self.control_counters.metadata_writes_sent =
            self.control_counters.metadata_writes_sent.saturating_add(1);
        Ok(())
    }

    fn take_default_role(&mut self, role: PipeWireDefaultRole) -> Option<PendingDefaultWrite> {
        match role {
            PipeWireDefaultRole::Sink => self.preferred_sink_write.take(),
            PipeWireDefaultRole::Source => self.preferred_source_write.take(),
        }
    }

    fn put_default_role(
        &mut self,
        role: PipeWireDefaultRole,
        pending: Option<PendingDefaultWrite>,
    ) {
        match role {
            PipeWireDefaultRole::Sink => self.preferred_sink_write = pending,
            PipeWireDefaultRole::Source => self.preferred_source_write = pending,
        }
    }

    fn send_mute(&mut self, node: model::PipeWireNodeId, desired: bool) -> Result<(), String> {
        if node.connection_generation != self.snapshot().connection_generation {
            return Err("PipeWire mute target is stale".into());
        }
        self.transport
            .as_ref()
            .ok_or_else(|| "PipeWire transport is unavailable".to_owned())?
            .set_node_mute(node.global_id, desired)?;
        self.control_counters.mute_writes_sent =
            self.control_counters.mute_writes_sent.saturating_add(1);
        self.sync_control_counters();
        Ok(())
    }

    fn send_volume(
        &mut self,
        node: &model::PipeWireNodeSnapshot,
        desired: &[model::FiniteVolume],
    ) -> Result<(), String> {
        if desired.len() != node.audio.channels.len() {
            self.control_counters.stale_vectors_rejected = self
                .control_counters
                .stale_vectors_rejected
                .saturating_add(1);
            self.control_counters.layout_invalidated_intents = self
                .control_counters
                .layout_invalidated_intents
                .saturating_add(1);
            return Err("PipeWire volume vector belongs to a stale channel layout".into());
        }
        let channels = model::perceptual_channels_to_linear(desired)
            .ok_or_else(|| "PipeWire channel volumes cannot be encoded".to_owned())?;
        self.transport
            .as_ref()
            .ok_or_else(|| "PipeWire transport is unavailable".to_owned())?
            .set_node_channel_volumes(node.raw_global_id, channels)?;
        self.control_counters.volume_writes_sent =
            self.control_counters.volume_writes_sent.saturating_add(1);
        self.control_counters.vectors_sent = self.control_counters.vectors_sent.saturating_add(1);
        self.sync_control_counters();
        Ok(())
    }

    fn reconcile_pending_writes(&mut self, now: Instant) {
        let ids = self.writes.keys().copied().collect::<Vec<_>>();
        for id in ids {
            let Some(mut coordinator) = self.writes.remove(&id) else {
                continue;
            };
            let node = self
                .snapshot()
                .nodes
                .iter()
                .find(|node| node.id == id)
                .cloned();
            if let Some(mut write) = coordinator.mute.take() {
                self.reject_retargeted_controls(id, &mut write.controls);
                if !write.controls.is_empty() {
                    let state = node.as_ref().and_then(|node| node.audio.muted);
                    if state.is_none() {
                        self.finish_controls(write.controls, PipeWireControlState::Unavailable);
                    } else if state == Some(write.sent) {
                        if let Some(queued) =
                            write.queued.take().filter(|queued| Some(*queued) != state)
                        {
                            if self.send_mute(id, queued).is_ok() {
                                write.sent = queued;
                                write.started = now;
                                coordinator.mute = Some(write);
                            } else {
                                self.control_counters.writes_failed =
                                    self.control_counters.writes_failed.saturating_add(1);
                                self.finish_controls(write.controls, PipeWireControlState::Failed);
                            }
                        } else {
                            self.control_counters.writes_confirmed =
                                self.control_counters.writes_confirmed.saturating_add(1);
                            self.finish_controls(write.controls, PipeWireControlState::Idle);
                        }
                    } else if now.duration_since(write.started) >= CONTROL_TIMEOUT {
                        self.control_counters.writes_timed_out =
                            self.control_counters.writes_timed_out.saturating_add(1);
                        self.finish_controls(write.controls, PipeWireControlState::Failed);
                    } else {
                        coordinator.mute = Some(write);
                    }
                }
            }
            if let Some(mut write) = coordinator.volume.take() {
                self.reject_retargeted_controls(id, &mut write.controls);
                if !write.controls.is_empty() {
                    let layout_matches = node.as_ref().is_some_and(|node| {
                        write.layout_generation == Some(node.audio.channel_layout_generation)
                    });
                    let state = layout_matches
                        .then(|| node.as_ref().map(|node| node.audio.channels.as_slice()))
                        .flatten()
                        .filter(|channels| !channels.is_empty());
                    if !layout_matches {
                        self.control_counters.stale_vectors_rejected = self
                            .control_counters
                            .stale_vectors_rejected
                            .saturating_add(1);
                        self.control_counters.layout_invalidated_intents = self
                            .control_counters
                            .layout_invalidated_intents
                            .saturating_add(1);
                        self.finish_controls(write.controls, PipeWireControlState::Unavailable);
                    } else if state.is_none() {
                        self.finish_controls(write.controls, PipeWireControlState::Unavailable);
                    } else if state.is_some_and(|state| volume_vectors_match(state, &write.sent)) {
                        if let Some(queued) = write.queued.take().filter(|queued| {
                            !state.is_some_and(|state| volume_vectors_match(state, queued))
                        }) {
                            if now.duration_since(write.started) < VOLUME_WRITE_INTERVAL {
                                write.queued = Some(queued);
                                coordinator.volume = Some(write);
                            } else if node
                                .as_ref()
                                .is_some_and(|node| self.send_volume(node, &queued).is_ok())
                            {
                                write.sent = queued;
                                write.started = now;
                                coordinator.volume = Some(write);
                            } else {
                                self.control_counters.writes_failed =
                                    self.control_counters.writes_failed.saturating_add(1);
                                self.control_counters.vectors_failed =
                                    self.control_counters.vectors_failed.saturating_add(1);
                                self.finish_controls(write.controls, PipeWireControlState::Failed);
                            }
                        } else {
                            self.control_counters.writes_confirmed =
                                self.control_counters.writes_confirmed.saturating_add(1);
                            self.control_counters.vectors_confirmed =
                                self.control_counters.vectors_confirmed.saturating_add(1);
                            self.finish_controls(write.controls, PipeWireControlState::Idle);
                        }
                    } else if now.duration_since(write.started) >= CONTROL_TIMEOUT {
                        self.control_counters.writes_timed_out =
                            self.control_counters.writes_timed_out.saturating_add(1);
                        self.control_counters.vectors_timed_out =
                            self.control_counters.vectors_timed_out.saturating_add(1);
                        self.finish_controls(write.controls, PipeWireControlState::Failed);
                    } else {
                        coordinator.volume = Some(write);
                    }
                }
            }
            if coordinator.mute.is_some() || coordinator.volume.is_some() {
                self.writes.insert(id, coordinator);
            }
        }
        self.reconcile_preferred_default(PipeWireDefaultRole::Sink, now);
        self.reconcile_preferred_default(PipeWireDefaultRole::Source, now);
        self.sync_control_counters();
    }

    fn reconcile_preferred_default(&mut self, role: PipeWireDefaultRole, now: Instant) {
        let Some(mut write) = self.take_default_role(role) else {
            return;
        };
        let snapshot = self.snapshot();
        if !snapshot.ready
            || !snapshot.defaults.metadata_available
            || !snapshot.defaults.metadata_writable
        {
            self.control_counters.metadata_generation_cancellations = self
                .control_counters
                .metadata_generation_cancellations
                .saturating_add(1);
            self.finish_preferred_controls(write.controls, PipeWireControlState::Unavailable);
            return;
        }
        if write.connection_generation != snapshot.connection_generation
            || write.metadata_generation != snapshot.defaults.metadata_generation
        {
            self.control_counters.stale_default_confirmations_rejected = self
                .control_counters
                .stale_default_confirmations_rejected
                .saturating_add(1);
            self.control_counters.metadata_generation_cancellations = self
                .control_counters
                .metadata_generation_cancellations
                .saturating_add(1);
            self.finish_preferred_controls(write.controls, PipeWireControlState::Unavailable);
            return;
        }
        if !self.preferred_target_is_current(&write.sent) {
            self.control_counters.default_node_removal_cancellations = self
                .control_counters
                .default_node_removal_cancellations
                .saturating_add(1);
            self.finish_preferred_controls(write.controls, PipeWireControlState::Unavailable);
            return;
        }

        let authoritative = self.configured_value(role);
        if target_matches_configured(&write.sent, &authoritative) {
            let sent_controls = take_controls_for_target(&mut write.controls, &write.sent);
            self.finish_preferred_controls(sent_controls, PipeWireControlState::Idle);
            self.control_counters.default_confirmations = self
                .control_counters
                .default_confirmations
                .saturating_add(1);
            if let Some(queued) = write.queued.take() {
                if target_matches_configured(&queued, &authoritative) {
                    let queued_controls = take_controls_for_target(&mut write.controls, &queued);
                    self.finish_preferred_controls(queued_controls, PipeWireControlState::Idle);
                    self.finish_preferred_controls(write.controls, PipeWireControlState::Idle);
                    return;
                }
                if !self.preferred_target_is_current(&queued) {
                    self.control_counters.default_node_removal_cancellations = self
                        .control_counters
                        .default_node_removal_cancellations
                        .saturating_add(1);
                    self.finish_preferred_controls(
                        write.controls,
                        PipeWireControlState::Unavailable,
                    );
                    return;
                }
                if self.send_preferred_default(role, &queued).is_err() {
                    self.control_counters.default_failures =
                        self.control_counters.default_failures.saturating_add(1);
                    self.finish_preferred_controls(write.controls, PipeWireControlState::Failed);
                    return;
                }
                write.sent = queued;
                write.started = now;
                write.baseline = authoritative;
                self.put_default_role(role, Some(write));
                return;
            }
            self.finish_preferred_controls(write.controls, PipeWireControlState::Idle);
            return;
        }

        if authoritative != write.baseline && authoritative != ConfiguredValue::Unresolved {
            self.control_counters.default_external_overrides = self
                .control_counters
                .default_external_overrides
                .saturating_add(1);
            let sent_controls = take_controls_for_target(&mut write.controls, &write.sent);
            self.finish_preferred_controls(sent_controls, PipeWireControlState::Failed);
            if let Some(queued) = write.queued.take() {
                if target_matches_configured(&queued, &authoritative) {
                    let queued_controls = take_controls_for_target(&mut write.controls, &queued);
                    self.finish_preferred_controls(queued_controls, PipeWireControlState::Idle);
                    self.finish_preferred_controls(write.controls, PipeWireControlState::Idle);
                } else if self.preferred_target_is_current(&queued)
                    && self.send_preferred_default(role, &queued).is_ok()
                {
                    write.sent = queued;
                    write.started = now;
                    write.baseline = authoritative;
                    self.put_default_role(role, Some(write));
                } else {
                    self.control_counters.default_failures =
                        self.control_counters.default_failures.saturating_add(1);
                    self.finish_preferred_controls(write.controls, PipeWireControlState::Failed);
                }
            } else {
                self.finish_preferred_controls(write.controls, PipeWireControlState::Failed);
            }
            return;
        }

        if now.duration_since(write.started) >= CONTROL_TIMEOUT {
            self.control_counters.default_timeouts =
                self.control_counters.default_timeouts.saturating_add(1);
            let sent_controls = take_controls_for_target(&mut write.controls, &write.sent);
            self.finish_preferred_controls(sent_controls, PipeWireControlState::Failed);
            if let Some(queued) = write.queued.take() {
                if target_matches_configured(&queued, &authoritative) {
                    let queued_controls = take_controls_for_target(&mut write.controls, &queued);
                    self.finish_preferred_controls(queued_controls, PipeWireControlState::Idle);
                    self.finish_preferred_controls(write.controls, PipeWireControlState::Idle);
                } else if self.preferred_target_is_current(&queued)
                    && self.send_preferred_default(role, &queued).is_ok()
                {
                    write.sent = queued;
                    write.started = now;
                    write.baseline = authoritative;
                    self.put_default_role(role, Some(write));
                } else {
                    self.control_counters.default_failures =
                        self.control_counters.default_failures.saturating_add(1);
                    self.finish_preferred_controls(write.controls, PipeWireControlState::Failed);
                }
            } else {
                self.finish_preferred_controls(write.controls, PipeWireControlState::Failed);
            }
            return;
        }
        self.put_default_role(role, Some(write));
    }

    fn preferred_target_is_current(&self, target: &PreferredTarget) -> bool {
        match target {
            PreferredTarget::Clear => true,
            PreferredTarget::Node { id, name } => {
                self.snapshot()
                    .nodes
                    .iter()
                    .find(|node| node.id == *id)
                    .and_then(|node| node.name.as_ref())
                    == Some(name)
            }
        }
    }

    fn record_preferred_capability_updates(
        &mut self,
        before: &BTreeMap<model::PipeWireNodeId, (bool, bool)>,
    ) {
        let after = preferred_capabilities(self.snapshot());
        let ids = before
            .keys()
            .chain(after.keys())
            .copied()
            .collect::<BTreeSet<_>>();
        let mut sink_updates = 0u64;
        let mut source_updates = 0u64;
        for id in ids {
            let old = before.get(&id).copied().unwrap_or_default();
            let new = after.get(&id).copied().unwrap_or_default();
            sink_updates = sink_updates.saturating_add(u64::from(old.0 != new.0));
            source_updates = source_updates.saturating_add(u64::from(old.1 != new.1));
        }
        self.control_counters.preferred_sink_capability_updates = self
            .control_counters
            .preferred_sink_capability_updates
            .saturating_add(sink_updates);
        self.control_counters.preferred_source_capability_updates = self
            .control_counters
            .preferred_source_capability_updates
            .saturating_add(source_updates);
        self.sync_control_counters();
    }

    fn reject_retargeted_controls(
        &mut self,
        node: model::PipeWireNodeId,
        controls: &mut BTreeMap<PipeWireControlIdentity, PipeWireAudioTarget>,
    ) {
        let stale = controls
            .iter()
            .filter_map(|(control, target)| {
                (self.resolve_control_target(target) != Ok(node)).then_some(control.clone())
            })
            .collect::<Vec<_>>();
        for control in stale {
            let channel_target = matches!(
                controls.get(&control),
                Some(PipeWireAudioTarget::ChannelItem { .. })
            );
            controls.remove(&control);
            self.control_outcomes.push(PipeWireControlOutcome {
                control,
                state: PipeWireControlState::Unavailable,
            });
            self.control_counters.stale_writes_rejected = self
                .control_counters
                .stale_writes_rejected
                .saturating_add(1);
            if channel_target {
                self.control_counters.stale_vectors_rejected = self
                    .control_counters
                    .stale_vectors_rejected
                    .saturating_add(1);
                self.control_counters.layout_invalidated_intents = self
                    .control_counters
                    .layout_invalidated_intents
                    .saturating_add(1);
            }
        }
    }

    fn finish_controls(
        &mut self,
        controls: BTreeMap<PipeWireControlIdentity, PipeWireAudioTarget>,
        state: PipeWireControlState,
    ) {
        self.control_outcomes.extend(
            controls
                .into_keys()
                .map(|control| PipeWireControlOutcome { control, state }),
        );
    }

    fn finish_preferred_controls(
        &mut self,
        controls: BTreeMap<PipeWireControlIdentity, PreferredTarget>,
        state: PipeWireControlState,
    ) {
        self.control_outcomes.extend(
            controls
                .into_keys()
                .map(|control| PipeWireControlOutcome { control, state }),
        );
    }

    fn finish_default_role(&mut self, role: PipeWireDefaultRole, state: PipeWireControlState) {
        if let Some(write) = self.take_default_role(role) {
            self.finish_preferred_controls(write.controls, state);
        }
    }

    fn finish_all_audio_controls(&mut self, state: PipeWireControlState) {
        let writes = std::mem::take(&mut self.writes);
        for coordinator in writes.into_values() {
            if let Some(write) = coordinator.mute {
                self.finish_controls(write.controls, state);
            }
            if let Some(write) = coordinator.volume {
                self.finish_controls(write.controls, state);
            }
        }
    }

    fn finish_all_controls(&mut self, state: PipeWireControlState) {
        self.finish_all_audio_controls(state);
        self.finish_default_role(PipeWireDefaultRole::Sink, state);
        self.finish_default_role(PipeWireDefaultRole::Source, state);
    }

    fn sync_control_counters(&mut self) {
        self.reconciler
            .update_control_counters(&self.control_counters);
    }
}

fn volumes_match(left: model::FiniteVolume, right: model::FiniteVolume) -> bool {
    (left.get() - right.get()).abs() <= 0.0005
}

fn volume_vectors_match(left: &[model::FiniteVolume], right: &[model::FiniteVolume]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| volumes_match(*left, *right))
}

fn target_matches_configured(target: &PreferredTarget, configured: &ConfiguredValue) -> bool {
    match (target, configured) {
        (PreferredTarget::Clear, ConfiguredValue::Cleared) => true,
        (PreferredTarget::Node { name, .. }, ConfiguredValue::Named(configured)) => {
            name == configured
        }
        _ => false,
    }
}

fn preferred_node_capabilities(
    snapshot: &PipeWireSnapshot,
    node: &model::PipeWireNodeSnapshot,
) -> (bool, bool) {
    let eligible = snapshot.ready
        && snapshot.defaults.metadata_writable
        && node.ready
        && node.classification.audio
        && node.name.as_ref().is_some_and(|name| !name.is_empty());
    (
        eligible && node.classification.sink,
        eligible && node.classification.source,
    )
}

fn preferred_capabilities(
    snapshot: &PipeWireSnapshot,
) -> BTreeMap<model::PipeWireNodeId, (bool, bool)> {
    snapshot
        .nodes
        .iter()
        .map(|node| (node.id, preferred_node_capabilities(snapshot, node)))
        .collect()
}

fn encode_preferred_target(target: &PreferredTarget) -> Result<Option<String>, String> {
    match target {
        PreferredTarget::Clear => Ok(None),
        PreferredTarget::Node { name, .. } => {
            serde_json::to_string(&serde_json::json!({ "name": name }))
                .map(Some)
                .map_err(|error| format!("encode PipeWire configured-default target: {error}"))
        }
    }
}

fn take_controls_for_target(
    controls: &mut BTreeMap<PipeWireControlIdentity, PreferredTarget>,
    target: &PreferredTarget,
) -> BTreeMap<PipeWireControlIdentity, PreferredTarget> {
    let matching = controls
        .iter()
        .filter_map(|(control, current)| (current == target).then_some(control.clone()))
        .collect::<Vec<_>>();
    matching
        .into_iter()
        .filter_map(|control| controls.remove_entry(&control))
        .collect()
}

fn parse_node_item_key(value: &str) -> Result<model::PipeWireNodeId, String> {
    let (generation, raw_id) = value
        .split_once(':')
        .ok_or_else(|| "PipeWire node item key is malformed".to_owned())?;
    Ok(model::PipeWireNodeId {
        connection_generation: generation
            .parse::<u64>()
            .map_err(|_| "PipeWire node item generation is malformed".to_owned())?,
        global_id: raw_id
            .parse::<u32>()
            .map_err(|_| "PipeWire node item ID is malformed".to_owned())?,
    })
}

fn node_item_key(id: model::PipeWireNodeId) -> String {
    format!("{}:{}", id.connection_generation, id.global_id)
}

fn channel_target_index(
    target: &PipeWireAudioTarget,
    node: &model::PipeWireNodeSnapshot,
) -> Result<usize, String> {
    let PipeWireAudioTarget::ChannelItem {
        layout_generation,
        channel_item_key,
        ..
    } = target
    else {
        return Err("channel volume operation requires a contextual channel target".into());
    };
    if *layout_generation != node.audio.channel_layout_generation {
        return Err("PipeWire channel target belongs to a stale layout".into());
    }
    let mut parts = channel_item_key.split(':');
    let generation = parts
        .next()
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or_else(|| "PipeWire channel item generation is malformed".to_owned())?;
    let index = parts
        .next()
        .and_then(|value| value.parse::<usize>().ok())
        .ok_or_else(|| "PipeWire channel item index is malformed".to_owned())?;
    let raw = parts
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or_else(|| "PipeWire channel item position is malformed".to_owned())?;
    if parts.next().is_some()
        || generation != *layout_generation
        || node
            .audio
            .channel_positions
            .get(index)
            .is_none_or(|position| position.raw != raw)
    {
        return Err("PipeWire channel target is stale".into());
    }
    Ok(index)
}

fn desired_volume_vector(
    operation: PipeWireAudioOperation,
    target: &PipeWireAudioTarget,
    node: &model::PipeWireNodeSnapshot,
    base: Vec<model::FiniteVolume>,
    desired: model::FiniteVolume,
) -> Result<Vec<model::FiniteVolume>, String> {
    if base.len() != node.audio.channels.len() || base.is_empty() {
        return Err("PipeWire coordinated volume vector is stale".into());
    }
    match operation {
        PipeWireAudioOperation::SetVolume => {
            model::scaled_perceptual_channels(&base, desired.get())
                .ok_or_else(|| "PipeWire channel volumes cannot be scaled".to_owned())
        }
        PipeWireAudioOperation::SetChannelVolume => {
            let index = channel_target_index(target, node)?;
            let mut result = base;
            *result.get_mut(index).ok_or_else(|| {
                "PipeWire channel target is outside the current vector".to_owned()
            })? = desired;
            Ok(result)
        }
        _ => Err("mute operation cannot construct a volume vector".into()),
    }
}

pub(crate) fn run_pipewire_graph_diagnostic() -> Result<PipeWireSnapshot, String> {
    let started = Instant::now();
    let mut source = PipeWireSource::default();
    source.set_demand(PipeWireDemand {
        documents: 1,
        service: true,
        nodes: true,
        node_details: true,
        defaults: true,
        links: true,
        audio_state: false,
        audio_writes: false,
        channel_projection: false,
        channel_writes: false,
        property_keys: Default::default(),
        ..PipeWireDemand::default()
    });
    loop {
        let now = Instant::now();
        source.reconnect_if_due(now);
        if now.duration_since(started) >= DIAGNOSTIC_MAXIMUM_RUNTIME {
            break;
        }
        if source.lifecycle() == PipeWireLifecycle::Ready
            && now.duration_since(source.last_publication) >= DIAGNOSTIC_SETTLE_TIME
        {
            break;
        }
        let timeout = source
            .retry_timeout(now)
            .unwrap_or(Duration::from_millis(100))
            .min(Duration::from_millis(100));
        let timespec = duration_to_timespec(timeout);
        let raw_fd = source.raw_poll_fd();
        let mut descriptors = Vec::with_capacity(1);
        if let Some(raw_fd) = raw_fd {
            // The transport remains alive for the complete poll call.
            let fd = unsafe { BorrowedFd::borrow_raw(raw_fd) };
            descriptors.push(PollFd::from_borrowed_fd(
                fd,
                PollFlags::IN | PollFlags::ERR | PollFlags::HUP,
            ));
        }
        match poll(&mut descriptors, Some(&timespec)) {
            Ok(_) => {}
            Err(error) if error == rustix::io::Errno::INTR => continue,
            Err(error) => return Err(format!("poll PipeWire descriptor: {error}")),
        }
        let events = descriptors.first().map(PollFd::revents);
        drop(descriptors);
        if let Some(events) = events {
            if events.intersects(PollFlags::NVAL) {
                source.handle_poll_error("PipeWire loop descriptor became invalid");
            } else if events.intersects(PollFlags::IN | PollFlags::ERR | PollFlags::HUP) {
                source.dispatch_ready();
            }
        }
    }
    let snapshot = source.snapshot().clone();
    source.shutdown();
    Ok(snapshot)
}

pub fn run_pipewire_graph_diagnostic_json() -> Result<String, String> {
    run_pipewire_graph_diagnostic().and_then(|snapshot| {
        serde_json::to_string_pretty(&snapshot)
            .map_err(|error| format!("serialize PipeWire graph diagnostic: {error}"))
    })
}

pub(crate) fn duration_to_timespec(duration: Duration) -> Timespec {
    Timespec {
        tv_sec: duration.as_secs().min(i64::MAX as u64) as i64,
        tv_nsec: duration.subsec_nanos() as i64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use htm_runtime::{ExperimentalDocumentIdentity, PipeWireControlLocator};
    use model::{PipeWireNodeId, RawNodeAudioInfo};

    fn modeled_demand() -> PipeWireDemand {
        PipeWireDemand {
            documents: 1,
            service: true,
            ..PipeWireDemand::default()
        }
    }

    fn control(name: &str) -> PipeWireControlIdentity {
        PipeWireControlIdentity {
            document_generation: ExperimentalDocumentIdentity { serial: 9 },
            locator: PipeWireControlLocator::Element(name.to_owned()),
        }
    }

    fn item_target() -> PipeWireAudioTarget {
        PipeWireAudioTarget::NodeItem {
            source_generation: 1,
            item_key: "1:42".to_owned(),
        }
    }

    fn pending_control(
        control: PipeWireControlIdentity,
    ) -> BTreeMap<PipeWireControlIdentity, PipeWireAudioTarget> {
        BTreeMap::from([(control, item_target())])
    }

    fn source_with_audio_node() -> PipeWireSource {
        let mut source = PipeWireSource {
            lifecycle: PipeWireLifecycle::Ready,
            demand: PipeWireDemand {
                documents: 1,
                service: true,
                nodes: true,
                audio_state: true,
                audio_writes: true,
                ..PipeWireDemand::default()
            },
            ..PipeWireSource::default()
        };
        source.reconciler.begin_generation(1).unwrap();
        source
            .reconciler
            .apply_unpublished([
                PipeWireDelta::NodeAdded {
                    raw_id: 42,
                    properties: BTreeMap::from([
                        ("node.name".into(), "test-sink".into()),
                        ("media.class".into(), "Audio/Sink".into()),
                    ]),
                },
                PipeWireDelta::NodePermissions {
                    raw_id: 42,
                    writable: true,
                },
                PipeWireDelta::NodeTracking {
                    raw_id: 42,
                    tracked: true,
                },
                PipeWireDelta::NodeAudioTracking {
                    raw_id: 42,
                    tracked: true,
                },
                PipeWireDelta::NodeAudioInfo(RawNodeAudioInfo {
                    raw_id: 42,
                    channel_volumes: Some(vec![1.0, 0.125]),
                    channel_positions: Some(vec![3, 4]),
                    muted: Some(false),
                }),
            ])
            .unwrap();
        source.reconciler.mark_ready().unwrap();
        source
    }

    fn source_with_writable_defaults() -> PipeWireSource {
        let mut source = source_with_audio_node();
        source.demand.defaults = true;
        source.demand.configured_default_writes = true;
        source.demand.preferred_sink_writes = true;
        source.demand.preferred_source_writes = true;
        source
            .reconciler
            .apply([
                PipeWireDelta::NodeInfo(model::RawNodeInfo {
                    raw_id: 42,
                    state: model::PipeWireNodeState::Running,
                    raw_state: pipewire::sys::pw_node_state_PW_NODE_STATE_RUNNING,
                    state_error: None,
                    input_ports: 2,
                    output_ports: 0,
                    properties: None,
                }),
                PipeWireDelta::MetadataAdded {
                    raw_id: 80,
                    writable: true,
                },
                PipeWireDelta::MetadataProperty {
                    raw_id: 80,
                    subject: 0,
                    key: Some(CONFIGURED_SINK_KEY.into()),
                    type_name: Some("Spa:String:JSON".into()),
                    value: Some(r#"{"name":"old-sink"}"#.into()),
                },
            ])
            .unwrap();
        source
    }

    // Host layout and replacement tests use the real snapshot reconciler
    // with an existing (modeled) subscriber, never the user's graph.
    impl PipeWireSource {
        pub(crate) fn modeled_default_sink(description: &str, ratio: f32, muted: bool) -> Self {
            let mut source = source_with_writable_defaults();
            source.update_modeled_sink(description, ratio, muted);
            source
        }

        pub(crate) fn update_modeled_sink(&mut self, description: &str, ratio: f32, muted: bool) {
            self.reconciler
                .apply([
                    PipeWireDelta::NodeInfo(model::RawNodeInfo {
                        raw_id: 42,
                        state: model::PipeWireNodeState::Running,
                        raw_state: pipewire::sys::pw_node_state_PW_NODE_STATE_RUNNING,
                        state_error: None,
                        input_ports: 2,
                        output_ports: 0,
                        properties: Some(BTreeMap::from([
                            ("node.name".into(), "test-sink".into()),
                            ("media.class".into(), "Audio/Sink".into()),
                            ("node.description".into(), description.into()),
                        ])),
                    }),
                    PipeWireDelta::NodeAudioInfo(RawNodeAudioInfo {
                        raw_id: 42,
                        channel_volumes: Some(vec![ratio.powi(3); 2]),
                        channel_positions: Some(vec![3, 4]),
                        muted: Some(muted),
                    }),
                    PipeWireDelta::MetadataProperty {
                        raw_id: 80,
                        subject: 0,
                        key: Some("default.audio.sink".into()),
                        type_name: Some("Spa:String:JSON".into()),
                        value: Some(r#"{"name":"test-sink"}"#.into()),
                    },
                ])
                .unwrap();
        }
    }

    fn preferred_node_target() -> PreferredTarget {
        PreferredTarget::Node {
            id: PipeWireNodeId {
                connection_generation: 1,
                global_id: 42,
            },
            name: "test-sink".into(),
        }
    }

    fn pending_default(
        source: &PipeWireSource,
        target: PreferredTarget,
        control: PipeWireControlIdentity,
        started: Instant,
    ) -> PendingDefaultWrite {
        PendingDefaultWrite {
            sent: target.clone(),
            queued: None,
            started,
            connection_generation: source.snapshot().connection_generation,
            metadata_generation: source.snapshot().defaults.metadata_generation,
            baseline: ConfiguredValue::Named("old-sink".into()),
            controls: BTreeMap::from([(control, target)]),
        }
    }

    #[test]
    fn preferred_control_capacity_is_shared_between_default_roles() {
        let mut source = source_with_writable_defaults();
        let mut sink = pending_default(
            &source,
            PreferredTarget::Clear,
            control("sink"),
            Instant::now(),
        );
        for i in 1..MAX_DEFAULT_CONTROL_IDENTITIES {
            sink.controls
                .insert(control(&format!("sink-{i}")), PreferredTarget::Clear);
        }
        source.preferred_sink_write = Some(sink);
        let clear_source = |name| PipeWireDefaultControlRequest {
            control: control(name),
            role: PipeWireDefaultRole::Source,
            target: PipeWireDefaultTarget::Clear,
        };
        // A confirmed no-op doesn't need a pending control slot.
        source
            .request_default_control(clear_source("clear"))
            .unwrap();
        assert!(source.preferred_source_write.is_none());
        source
            .reconciler
            .apply([PipeWireDelta::MetadataProperty {
                raw_id: 80,
                subject: 0,
                key: Some(CONFIGURED_SOURCE_KEY.into()),
                type_name: Some("Spa:String:JSON".into()),
                value: Some(r#"{"name":"old-source"}"#.into()),
            }])
            .unwrap();
        let limit = "PipeWire preferred-default control identity limit reached";
        assert_eq!(
            source
                .request_default_control(clear_source("new"))
                .unwrap_err(),
            limit
        );
        assert_eq!(source.control_counters.default_failures, 0);
        assert!(source.preferred_source_write.is_none());

        source
            .preferred_sink_write
            .as_mut()
            .unwrap()
            .controls
            .remove(&control("sink"));
        source.preferred_source_write = Some(pending_default(
            &source,
            PreferredTarget::Clear,
            control("source"),
            Instant::now(),
        ));
        source
            .request_default_control(clear_source("source"))
            .unwrap();
        assert_eq!(
            source
                .request_default_control(clear_source("new"))
                .unwrap_err(),
            limit
        );
        assert_eq!(
            source
                .preferred_source_write
                .as_ref()
                .unwrap()
                .controls
                .len(),
            1
        );
        source
            .preferred_sink_write
            .as_mut()
            .unwrap()
            .controls
            .remove(&control("sink-1"));
        source.request_default_control(clear_source("new")).unwrap();
        assert_eq!(
            source
                .preferred_source_write
                .as_ref()
                .unwrap()
                .controls
                .len(),
            2
        );
    }

    #[test]
    fn configured_default_target_encoding_is_exact_and_clear_is_null() {
        assert_eq!(
            encode_preferred_target(&preferred_node_target()).unwrap(),
            Some(r#"{"name":"test-sink"}"#.into())
        );
        assert_eq!(
            encode_preferred_target(&PreferredTarget::Clear).unwrap(),
            None
        );
        assert_eq!(CONFIGURED_SINK_KEY, "default.configured.audio.sink");
        assert_eq!(CONFIGURED_SOURCE_KEY, "default.configured.audio.source");
    }

    #[test]
    fn preferred_capability_counters_track_each_node_once() {
        let mut source = source_with_writable_defaults();
        let before = preferred_capabilities(source.snapshot());
        let node_id = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        assert_eq!(before[&node_id], (true, false));

        source
            .reconciler
            .apply([PipeWireDelta::MetadataRemoved(80)])
            .unwrap();
        source.record_preferred_capability_updates(&before);

        assert_eq!(
            source
                .snapshot()
                .resources
                .controls
                .preferred_sink_capability_updates,
            1
        );
        assert_eq!(
            source
                .snapshot()
                .resources
                .controls
                .preferred_source_capability_updates,
            0
        );
    }

    #[test]
    fn authoritative_configured_metadata_confirms_only_the_matching_role() {
        let mut source = source_with_writable_defaults();
        let sink_control = control("sink");
        let source_control = control("source");
        source.preferred_sink_write = Some(pending_default(
            &source,
            preferred_node_target(),
            sink_control.clone(),
            Instant::now(),
        ));
        source.preferred_source_write = Some(PendingDefaultWrite {
            sent: preferred_node_target(),
            queued: None,
            started: Instant::now(),
            connection_generation: source.snapshot().connection_generation,
            metadata_generation: source.snapshot().defaults.metadata_generation,
            baseline: ConfiguredValue::Cleared,
            controls: BTreeMap::from([(source_control.clone(), preferred_node_target())]),
        });
        source
            .reconciler
            .apply([PipeWireDelta::MetadataProperty {
                raw_id: 80,
                subject: 0,
                key: Some(CONFIGURED_SINK_KEY.into()),
                type_name: Some("Spa:String:JSON".into()),
                value: Some(r#"{"name":"test-sink"}"#.into()),
            }])
            .unwrap();
        source.reconcile_pending_writes(Instant::now());
        let outcomes = source.take_control_outcomes();
        assert!(outcomes.contains(&PipeWireControlOutcome {
            control: sink_control,
            state: PipeWireControlState::Idle,
        }));
        assert!(
            !outcomes
                .iter()
                .any(|outcome| outcome.control == source_control)
        );
        assert!(source.preferred_sink_write.is_none());
        assert!(source.preferred_source_write.is_some());
    }

    #[test]
    fn newest_preferred_target_replaces_an_older_queued_target() {
        let mut source = source_with_writable_defaults();
        let sent_control = control("sent");
        let replaced_control = control("replaced");
        let newest_control = control("newest");
        source.preferred_sink_write = Some(PendingDefaultWrite {
            sent: preferred_node_target(),
            queued: Some(PreferredTarget::Clear),
            started: Instant::now(),
            connection_generation: source.snapshot().connection_generation,
            metadata_generation: source.snapshot().defaults.metadata_generation,
            baseline: ConfiguredValue::Named("old-sink".into()),
            controls: BTreeMap::from([
                (sent_control, preferred_node_target()),
                (replaced_control.clone(), PreferredTarget::Clear),
            ]),
        });

        source
            .request_default_control(PipeWireDefaultControlRequest {
                control: newest_control.clone(),
                role: PipeWireDefaultRole::Sink,
                target: PipeWireDefaultTarget::NodeItem {
                    source_generation: 1,
                    item_key: "1:42".into(),
                },
            })
            .unwrap();

        let pending = source.preferred_sink_write.as_ref().unwrap();
        assert!(pending.queued.is_none());
        assert_eq!(
            pending.controls.get(&newest_control),
            Some(&preferred_node_target())
        );
        let outcomes = source.take_control_outcomes();
        assert!(outcomes.contains(&PipeWireControlOutcome {
            control: replaced_control,
            state: PipeWireControlState::Failed,
        }));
        assert!(outcomes.contains(&PipeWireControlOutcome {
            control: newest_control,
            state: PipeWireControlState::Pending,
        }));
    }

    #[test]
    fn preferred_default_timeout_node_removal_and_metadata_replacement_are_contained() {
        let mut timed_out = source_with_writable_defaults();
        let timeout_control = control("timeout");
        timed_out.preferred_sink_write = Some(pending_default(
            &timed_out,
            preferred_node_target(),
            timeout_control.clone(),
            Instant::now() - CONTROL_TIMEOUT,
        ));
        timed_out.reconcile_pending_writes(Instant::now());
        assert_eq!(
            timed_out.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: timeout_control,
                state: PipeWireControlState::Failed,
            }]
        );

        let mut removed = source_with_writable_defaults();
        let removed_control = control("removed");
        removed.preferred_sink_write = Some(pending_default(
            &removed,
            preferred_node_target(),
            removed_control.clone(),
            Instant::now(),
        ));
        removed
            .reconciler
            .apply([PipeWireDelta::NodeRemoved(42)])
            .unwrap();
        removed.reconcile_pending_writes(Instant::now());
        assert_eq!(
            removed.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: removed_control,
                state: PipeWireControlState::Unavailable,
            }]
        );

        let mut replaced = source_with_writable_defaults();
        let replaced_control = control("metadata");
        replaced.preferred_sink_write = Some(pending_default(
            &replaced,
            preferred_node_target(),
            replaced_control.clone(),
            Instant::now(),
        ));
        replaced
            .reconciler
            .apply([PipeWireDelta::MetadataAdded {
                raw_id: 81,
                writable: true,
            }])
            .unwrap();
        replaced.reconcile_pending_writes(Instant::now());
        assert_eq!(
            replaced.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: replaced_control,
                state: PipeWireControlState::Unavailable,
            }]
        );
    }

    #[test]
    fn channel_and_average_intents_share_one_complete_vector() {
        let source = source_with_audio_node();
        let node = &source.snapshot().nodes[0];
        let channel = PipeWireAudioTarget::ChannelItem {
            source_generation: 1,
            node_item_key: "1:42".into(),
            layout_generation: 1,
            channel_item_key: "1:1:4".into(),
        };
        let right = desired_volume_vector(
            PipeWireAudioOperation::SetChannelVolume,
            &channel,
            node,
            node.audio.channels.clone(),
            model::FiniteVolume::new(0.8).unwrap(),
        )
        .unwrap();
        assert_eq!(right[0], node.audio.channels[0]);
        assert_eq!(right[1], model::FiniteVolume::new(0.8).unwrap());
        let scaled = desired_volume_vector(
            PipeWireAudioOperation::SetVolume,
            &item_target(),
            node,
            right,
            model::FiniteVolume::new(0.9).unwrap(),
        )
        .unwrap();
        assert_eq!(scaled.len(), 2);
        assert!((model::perceptual_average(&scaled).unwrap().get() - 0.9).abs() < 0.000_01);
        let linear = model::perceptual_channels_to_linear(&scaled).unwrap();
        assert_eq!(linear.len(), 2);
    }

    #[test]
    fn stale_channel_layout_cannot_construct_a_write() {
        let source = source_with_audio_node();
        let node = &source.snapshot().nodes[0];
        let stale = PipeWireAudioTarget::ChannelItem {
            source_generation: 1,
            node_item_key: "1:42".into(),
            layout_generation: 2,
            channel_item_key: "2:0:3".into(),
        };
        assert!(
            desired_volume_vector(
                PipeWireAudioOperation::SetChannelVolume,
                &stale,
                node,
                node.audio.channels.clone(),
                model::FiniteVolume::new(0.5).unwrap(),
            )
            .is_err()
        );
    }

    #[test]
    fn layout_replacement_invalidates_the_complete_coordinated_vector() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        let average_control = control("average");
        let channel_control = control("channel");
        let channel_target = PipeWireAudioTarget::ChannelItem {
            source_generation: 1,
            node_item_key: "1:42".into(),
            layout_generation: 1,
            channel_item_key: "1:0:3".into(),
        };
        source.writes.insert(
            node,
            NodeWriteCoordinator {
                mute: None,
                volume: Some(PendingWrite {
                    sent: vec![model::FiniteVolume::new(0.5).unwrap(); 2],
                    queued: Some(vec![model::FiniteVolume::new(0.75).unwrap(); 2]),
                    started: Instant::now(),
                    layout_generation: Some(1),
                    controls: BTreeMap::from([
                        (average_control.clone(), item_target()),
                        (channel_control.clone(), channel_target),
                    ]),
                }),
            },
        );
        source
            .reconciler
            .apply([PipeWireDelta::NodeAudioInfo(RawNodeAudioInfo {
                raw_id: 42,
                channel_volumes: None,
                channel_positions: Some(vec![4, 3]),
                muted: None,
            })])
            .unwrap();
        source.reconcile_pending_writes(Instant::now());
        let outcomes = source.take_control_outcomes();
        assert!(outcomes.contains(&PipeWireControlOutcome {
            control: average_control,
            state: PipeWireControlState::Unavailable,
        }));
        assert!(outcomes.contains(&PipeWireControlOutcome {
            control: channel_control,
            state: PipeWireControlState::Unavailable,
        }));
        assert!(source.writes.is_empty());
        assert_eq!(source.control_counters.layout_invalidated_intents, 2);
        assert_eq!(source.control_counters.stale_vectors_rejected, 2);
    }

    #[test]
    fn reconnect_schedule_is_bounded() {
        assert_eq!(
            RECONNECT_DELAYS,
            [
                Duration::from_millis(250),
                Duration::from_secs(1),
                Duration::from_secs(5),
                Duration::from_secs(30)
            ]
        );
    }

    #[test]
    fn duration_conversion_is_exact() {
        assert_eq!(
            duration_to_timespec(Duration::new(5, 123)),
            Timespec {
                tv_sec: 5,
                tv_nsec: 123
            }
        );
    }

    #[test]
    fn unavailable_snapshot_is_empty() {
        let source = PipeWireSource::default();
        assert_eq!(
            source.snapshot().availability,
            PipeWireAvailability::Unavailable
        );
        assert!(source.snapshot().nodes.is_empty());
        assert!(source.snapshot().links.is_empty());
    }

    #[test]
    fn shutdown_cancels_retry() {
        let mut source = PipeWireSource {
            lifecycle: PipeWireLifecycle::Reconnecting,
            retry_deadline: Some(Instant::now()),
            ..PipeWireSource::default()
        };
        source.shutdown();
        assert_eq!(source.lifecycle(), PipeWireLifecycle::Stopping);
        assert!(source.retry_deadline.is_none());
    }

    #[test]
    fn repeated_failures_advance_to_a_bounded_backoff() {
        let base = Instant::now();
        let mut source = PipeWireSource {
            demand: modeled_demand(),
            ..PipeWireSource::default()
        };
        for (index, expected) in RECONNECT_DELAYS.into_iter().enumerate() {
            let now = base + Duration::from_secs(index as u64 * 60);
            source.disconnect(now, "modeled failure".into());
            assert_eq!(source.retry_deadline, Some(now + expected));
        }
        let now = base + Duration::from_secs(300);
        source.disconnect(now, "modeled failure".into());
        assert_eq!(source.retry_deadline, Some(now + Duration::from_secs(30)));
    }

    #[test]
    fn poll_error_clears_stale_snapshot_before_retry() {
        let mut source = PipeWireSource {
            demand: modeled_demand(),
            ..PipeWireSource::default()
        };
        source.reconciler.begin_generation(1).unwrap();
        source
            .reconciler
            .apply([PipeWireDelta::NodeAdded {
                raw_id: 1,
                properties: std::collections::BTreeMap::new(),
            }])
            .unwrap();
        source.handle_poll_error("modeled descriptor failure");
        assert_eq!(
            source.snapshot().availability,
            PipeWireAvailability::Unavailable
        );
        assert!(source.snapshot().nodes.is_empty());
        assert_eq!(source.lifecycle(), PipeWireLifecycle::Reconnecting);
    }

    #[test]
    fn zero_demand_releases_transport_and_reconnect_deadline() {
        let mut source = PipeWireSource {
            lifecycle: PipeWireLifecycle::Reconnecting,
            retry_deadline: Some(Instant::now()),
            demand: modeled_demand(),
            ..PipeWireSource::default()
        };
        source.set_demand(PipeWireDemand::default());
        assert_eq!(source.lifecycle(), PipeWireLifecycle::Dormant);
        assert!(source.raw_poll_fd().is_none());
        assert!(source.retry_deadline.is_none());
        assert_eq!(
            source.snapshot().availability,
            PipeWireAvailability::Unavailable
        );
    }

    #[test]
    fn model_errors_are_displayable() {
        let error = super::model::PipeWireModelError::InvalidData("bad value".into());
        assert!(error.to_string().contains("bad value"));
    }

    #[test]
    fn authoritative_audio_updates_confirm_exact_controls() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        let mute = control("mute");
        let volume = control("volume");
        let started = Instant::now();
        source.writes.insert(
            node,
            NodeWriteCoordinator {
                mute: Some(PendingWrite {
                    sent: true,
                    queued: None,
                    started,
                    layout_generation: None,
                    controls: pending_control(mute.clone()),
                }),
                volume: Some(PendingWrite {
                    sent: vec![model::FiniteVolume::new(0.5).unwrap(); 2],
                    queued: None,
                    started,
                    layout_generation: Some(1),
                    controls: pending_control(volume.clone()),
                }),
            },
        );
        source
            .reconciler
            .apply([PipeWireDelta::NodeAudioInfo(RawNodeAudioInfo {
                raw_id: 42,
                channel_volumes: Some(vec![0.125, 0.125]),
                channel_positions: Some(vec![3, 4]),
                muted: Some(true),
            })])
            .unwrap();
        source.reconcile_pending_writes(started + Duration::from_millis(5));
        let outcomes = source.take_control_outcomes();
        assert!(outcomes.contains(&PipeWireControlOutcome {
            control: mute,
            state: PipeWireControlState::Idle,
        }));
        assert!(outcomes.contains(&PipeWireControlOutcome {
            control: volume,
            state: PipeWireControlState::Idle,
        }));
        assert!(source.writes.is_empty());
        assert_eq!(source.control_counters.writes_confirmed, 2);
        assert_eq!(source.control_counters.vectors_confirmed, 1);
    }

    #[test]
    fn control_timeout_removal_and_generation_loss_are_contained() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        let timed_out = control("timed-out");
        let started = Instant::now();
        source.writes.insert(
            node,
            NodeWriteCoordinator {
                mute: Some(PendingWrite {
                    sent: true,
                    queued: None,
                    started,
                    layout_generation: None,
                    controls: pending_control(timed_out.clone()),
                }),
                volume: None,
            },
        );
        source.reconcile_pending_writes(started + CONTROL_TIMEOUT);
        assert_eq!(
            source.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: timed_out,
                state: PipeWireControlState::Failed,
            }]
        );
        assert_eq!(source.control_counters.writes_timed_out, 1);
        assert_eq!(source.control_counters.vectors_timed_out, 0);

        let removed = control("removed");
        source.writes.insert(
            node,
            NodeWriteCoordinator {
                mute: Some(PendingWrite {
                    sent: true,
                    queued: None,
                    started,
                    layout_generation: None,
                    controls: pending_control(removed.clone()),
                }),
                volume: None,
            },
        );
        source
            .reconciler
            .apply([PipeWireDelta::NodeRemoved(42)])
            .unwrap();
        source.reconcile_pending_writes(started);
        assert_eq!(
            source.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: removed,
                state: PipeWireControlState::Unavailable,
            }]
        );

        let stale = control("stale-generation");
        source.writes.insert(
            node,
            NodeWriteCoordinator {
                mute: None,
                volume: Some(PendingWrite {
                    sent: vec![model::FiniteVolume::new(0.5).unwrap(); 2],
                    queued: None,
                    started,
                    layout_generation: Some(1),
                    controls: pending_control(stale.clone()),
                }),
            },
        );
        source.disconnect(started, "modeled reconnect".into());
        assert_eq!(
            source.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: stale,
                state: PipeWireControlState::Unavailable,
            }]
        );
    }

    #[test]
    fn default_target_replacement_rejects_the_old_control_identity() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        source
            .reconciler
            .apply([
                PipeWireDelta::MetadataAdded {
                    raw_id: 80,
                    writable: true,
                },
                PipeWireDelta::MetadataProperty {
                    raw_id: 80,
                    subject: 0,
                    key: Some("default.audio.sink".into()),
                    type_name: Some("Spa:String:JSON".into()),
                    value: Some(r#"{"name":"test-sink"}"#.into()),
                },
            ])
            .unwrap();
        assert_eq!(source.snapshot().defaults.actual_sink.node, Some(node));

        let pending = control("default-sink");
        source.writes.insert(
            node,
            NodeWriteCoordinator {
                mute: Some(PendingWrite {
                    sent: true,
                    queued: None,
                    started: Instant::now(),
                    layout_generation: None,
                    controls: BTreeMap::from([(pending.clone(), PipeWireAudioTarget::DefaultSink)]),
                }),
                volume: None,
            },
        );
        source
            .reconciler
            .apply([PipeWireDelta::MetadataRemoved(80)])
            .unwrap();
        source.reconcile_pending_writes(Instant::now());
        assert_eq!(
            source.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: pending,
                state: PipeWireControlState::Unavailable,
            }]
        );
        assert!(source.writes.is_empty());
    }

    #[test]
    fn queued_volume_intent_observes_the_write_cadence() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        let started = Instant::now();
        source.writes.insert(
            node,
            NodeWriteCoordinator {
                mute: None,
                volume: Some(PendingWrite {
                    sent: vec![model::FiniteVolume::new(0.75).unwrap(); 2],
                    queued: Some(vec![model::FiniteVolume::new(0.5).unwrap(); 2]),
                    started,
                    layout_generation: Some(1),
                    controls: pending_control(control("volume")),
                }),
            },
        );
        source.reconcile_pending_writes(started + Duration::from_millis(5));
        assert!(source.writes[&node].volume.is_some());
        assert!(source.take_control_outcomes().is_empty());
        assert_eq!(
            source.retry_timeout(started + Duration::from_millis(5)),
            Some(CONTROL_TIMEOUT - Duration::from_millis(5))
        );

        // The cadence deadline has elapsed, but the sent value remains
        // unconfirmed. Repeated host turns must not request zero-time polls.
        for elapsed in [20, 21, 100, 1_999] {
            let elapsed = Duration::from_millis(elapsed);
            source.reconcile_pending_writes(started + elapsed);
            assert!(source.writes[&node].volume.is_some());
            assert!(source.take_control_outcomes().is_empty());
            assert_eq!(
                source.retry_timeout(started + elapsed),
                Some(CONTROL_TIMEOUT - elapsed)
            );
        }

        source.reconcile_pending_writes(started + CONTROL_TIMEOUT);
        assert!(source.writes.is_empty());
        assert_eq!(source.retry_timeout(started + CONTROL_TIMEOUT), None);
        assert_eq!(source.control_counters.vectors_timed_out, 1);
        assert_eq!(
            source.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: control("volume"),
                state: PipeWireControlState::Failed,
            }]
        );
    }

    #[test]
    fn confirmed_queued_volume_intent_wakes_only_when_dispatch_can_progress() {
        let mut source = source_with_audio_node();
        let node = source.snapshot().nodes[0].id;
        let started = Instant::now();
        source.writes.insert(
            node,
            NodeWriteCoordinator {
                mute: None,
                volume: Some(PendingWrite {
                    sent: source.snapshot().nodes[0].audio.channels.clone(),
                    queued: Some(vec![model::FiniteVolume::new(0.25).unwrap(); 2]),
                    started,
                    layout_generation: Some(1),
                    controls: pending_control(control("volume")),
                }),
            },
        );
        source.reconcile_pending_writes(started + Duration::from_millis(5));
        assert_eq!(
            source.retry_timeout(started + Duration::from_millis(5)),
            Some(Duration::from_millis(11))
        );
        assert!(source.take_control_outcomes().is_empty());
        assert_eq!(
            source.retry_timeout(started + VOLUME_WRITE_INTERVAL),
            Some(Duration::ZERO)
        );

        // No native transport is created by this model. A ready replacement
        // reaches dispatch once, fails in containment, and leaves no deadline.
        source.reconcile_pending_writes(started + VOLUME_WRITE_INTERVAL);
        assert!(source.writes.is_empty());
        assert_eq!(source.retry_timeout(started + VOLUME_WRITE_INTERVAL), None);
        assert_eq!(source.control_counters.vectors_failed, 1);
        assert_eq!(source.control_counters.volume_writes_sent, 0);
        assert_eq!(
            source.take_control_outcomes(),
            vec![PipeWireControlOutcome {
                control: control("volume"),
                state: PipeWireControlState::Failed,
            }]
        );
    }

    #[test]
    fn document_replacement_retires_queued_writes_and_outcomes_with_equal_demand() {
        let mut source = source_with_writable_defaults();
        let started = Instant::now();
        let before = source.snapshot().clone();
        let demand = source.demand.clone();
        let node = &before.nodes[0];
        source.writes.insert(
            node.id,
            NodeWriteCoordinator {
                mute: Some(PendingWrite {
                    sent: false,
                    queued: Some(true),
                    started,
                    layout_generation: None,
                    controls: pending_control(control("mute")),
                }),
                volume: Some(PendingWrite {
                    sent: node.audio.channels.clone(),
                    queued: Some(vec![model::FiniteVolume::new(0.25).unwrap(); 2]),
                    started,
                    layout_generation: Some(node.audio.channel_layout_generation),
                    controls: pending_control(control("volume")),
                }),
            },
        );
        let mut sink = pending_default(&source, preferred_node_target(), control("sink"), started);
        sink.queued = Some(PreferredTarget::Clear);
        source.preferred_sink_write = Some(sink);
        source.preferred_source_write = Some(pending_default(
            &source,
            PreferredTarget::Clear,
            control("source"),
            started,
        ));
        source.control_outcomes.push(PipeWireControlOutcome {
            control: control("volume"),
            state: PipeWireControlState::Pending,
        });
        assert_eq!(source.retry_timeout(started), Some(VOLUME_WRITE_INTERVAL));

        source.retire_document_requests();
        assert!(!source.set_demand(demand));
        assert_eq!(source.retry_timeout(started), None);
        source.reconcile_pending_writes(started + CONTROL_TIMEOUT);
        assert!(source.take_control_outcomes().is_empty());
        assert_eq!(source.lifecycle(), PipeWireLifecycle::Ready);
        assert_eq!(source.snapshot(), &before);
    }

    #[test]
    fn queued_volume_deadlines_clear_on_disconnect_demand_release_and_shutdown() {
        for finish in 0..3 {
            let mut source = source_with_audio_node();
            let node = source.snapshot().nodes[0].id;
            let started = Instant::now();
            source.writes.insert(
                node,
                NodeWriteCoordinator {
                    mute: None,
                    volume: Some(PendingWrite {
                        sent: vec![model::FiniteVolume::new(0.75).unwrap(); 2],
                        queued: Some(vec![model::FiniteVolume::new(0.5).unwrap(); 2]),
                        started,
                        layout_generation: Some(1),
                        controls: pending_control(control("volume")),
                    }),
                },
            );
            let now = started + Duration::from_millis(20);
            match finish {
                0 => source.disconnect(now, "modeled connection loss".into()),
                1 => {
                    source.set_demand(PipeWireDemand::default());
                }
                2 => source.shutdown(),
                _ => unreachable!(),
            }
            assert!(source.writes.is_empty());
            assert_eq!(
                source.retry_timeout(now),
                (finish == 0).then_some(RECONNECT_DELAYS[0])
            );
            assert_eq!(
                source.take_control_outcomes(),
                vec![PipeWireControlOutcome {
                    control: control("volume"),
                    state: PipeWireControlState::Unavailable,
                }]
            );
        }
    }

    #[test]
    fn peak_projection_preserves_layout_identity_and_compensates_node_volume() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        let now = Instant::now();
        source.peaks.insert(
            node,
            PeakCoordinator {
                stream_generation: 5,
                layout_generation: 9,
                state: PeakCoordinatorState::Ready,
                positions: vec![3, 4],
                peaks: vec![
                    model::FinitePeak::new(0.5).unwrap(),
                    model::FinitePeak::new(0.25).unwrap(),
                ],
                pending: None,
                last_publication: now,
                retry_deadline: None,
                backoff_index: 0,
            },
        );

        let projections = source.peak_projections();
        let projection = &projections.nodes["1:42"];
        assert_eq!(projection.stream_generation, 5);
        assert_eq!(projection.layout_generation, 9);
        assert_eq!(projection.maximum, NumericValue::Decimal(0.5));
        assert_eq!(projection.channels.items.len(), 2);
        assert_eq!(projection.channels.items[0].key, "9:0:3");
        assert_eq!(projection.channels.items[1].key, "9:1:4");
        assert_eq!(
            projection.channels.items[1].values[&ItemBindingKey::Peak],
            NumericValue::Decimal(0.5)
        );

        source.peaks.get_mut(&node).unwrap().peaks[0] = model::FinitePeak::new(0.75).unwrap();
        let updated = source.peak_projections();
        assert_eq!(updated.nodes["1:42"].channels.items[0].key, "9:0:3");

        source.peaks.get_mut(&node).unwrap().layout_generation = 10;
        source.peaks.get_mut(&node).unwrap().positions.swap(0, 1);
        let replaced = source.peak_projections();
        assert_eq!(replaced.nodes["1:42"].channels.items[0].key, "10:0:4");
    }

    #[test]
    fn stale_peak_events_are_rejected_and_publication_is_cadence_bounded() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        let started = Instant::now();
        source.peaks.insert(
            node,
            PeakCoordinator {
                stream_generation: 7,
                layout_generation: 0,
                state: PeakCoordinatorState::Starting,
                positions: Vec::new(),
                peaks: Vec::new(),
                pending: None,
                last_publication: started,
                retry_deadline: None,
                backoff_index: 0,
            },
        );

        source.reconcile_peak_events(
            Vec::new(),
            vec![model::PipeWirePeakSamples {
                raw_id: 42,
                stream_generation: 6,
                layout_generation: 1,
                peaks: model::FinitePeakVector::from_perceptual(&[1.0]).unwrap(),
            }],
            started,
        );
        assert!(source.peaks[&node].peaks.is_empty());

        source.reconcile_peak_events(
            vec![model::PipeWirePeakEvent::Format {
                raw_id: 42,
                stream_generation: 7,
                layout_generation: 1,
                positions: vec![3],
            }],
            vec![model::PipeWirePeakSamples {
                raw_id: 42,
                stream_generation: 7,
                layout_generation: 1,
                peaks: model::FinitePeakVector::from_perceptual(&[1.0]).unwrap(),
            }],
            started + Duration::from_millis(1),
        );
        assert!(source.peaks[&node].pending.is_some());
        assert_eq!(
            source.peak_projections().nodes["1:42"].state,
            PipeWirePeakStreamState::Starting
        );
        assert_eq!(
            source.retry_timeout(started + Duration::from_millis(1)),
            Some(Duration::from_nanos(15_666_667))
        );

        source.reconcile_peak_deadlines(started + PEAK_PUBLICATION_INTERVAL);
        assert!(source.peaks[&node].pending.is_none());
        assert_eq!(
            source.peak_projections().nodes["1:42"].maximum,
            NumericValue::Decimal(1.0)
        );
    }

    #[test]
    fn peak_permission_denial_disables_capability_without_retry() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        source.peaks.insert(
            node,
            PeakCoordinator {
                stream_generation: 11,
                layout_generation: 0,
                state: PeakCoordinatorState::Starting,
                positions: Vec::new(),
                peaks: Vec::new(),
                pending: None,
                last_publication: Instant::now(),
                retry_deadline: None,
                backoff_index: 0,
            },
        );
        source.reconcile_peak_events(
            vec![model::PipeWirePeakEvent::Failed {
                raw_id: 42,
                stream_generation: 11,
                denied: true,
            }],
            Vec::new(),
            Instant::now(),
        );
        let coordinator = &source.peaks[&node];
        assert_eq!(coordinator.state, PeakCoordinatorState::Unavailable);
        assert!(coordinator.retry_deadline.is_none());
        let projections = source.peak_projections();
        assert!(!projections.monitorable_nodes.contains("1:42"));
        assert_eq!(
            projections.nodes["1:42"].state,
            PipeWirePeakStreamState::Unavailable
        );
    }

    fn source_with_monitorable_peak() -> PipeWireSource {
        let mut source = source_with_audio_node();
        source
            .reconciler
            .apply([PipeWireDelta::NodeInfo(model::RawNodeInfo {
                raw_id: 42,
                state: model::PipeWireNodeState::Running,
                raw_state: 4,
                state_error: None,
                input_ports: 2,
                output_ports: 2,
                properties: None,
            })])
            .unwrap();
        assert!(source.peak_projections().monitorable_nodes.contains("1:42"));
        source.demand.peak_declarations.insert(
            htm_runtime::PipeWirePeakMonitorIdentity {
                document_generation: ExperimentalDocumentIdentity { serial: 1 },
                locator: htm_runtime::PipeWirePeakMonitorLocator::Element("monitor".into()),
            },
            PipeWirePeakTarget::NodeItem {
                source_generation: 1,
                item_key: "1:42".into(),
            },
        );
        source
    }

    #[test]
    fn peak_demand_retries_use_the_full_backoff_from_initial_failure() {
        let mut source = source_with_monitorable_peak();
        let now = Instant::now();
        // The modeled source has no transport, so each stream start fails.
        source.reconcile_peak_demand(now);
        let mut time = now;
        for delay in RECONNECT_DELAYS
            .into_iter()
            .chain([Duration::from_secs(30)])
        {
            assert_eq!(source.retry_timeout(time), Some(delay));
            time += delay;
            source.reconcile_peak_deadlines(time);
        }
        source.demand.peak_declarations.clear();
        source.reconcile_peak_demand(time);
        assert!(source.retry_timeout(time).is_none());
    }

    fn source_with_ready_peak(now: Instant) -> PipeWireSource {
        let mut source = source_with_monitorable_peak();
        let node = source.snapshot().nodes[0].id;
        source.peaks.insert(
            node,
            PeakCoordinator {
                stream_generation: 2,
                layout_generation: 1,
                state: PeakCoordinatorState::Ready,
                positions: vec![3],
                peaks: vec![model::FinitePeak::new(0.5).unwrap()],
                pending: None,
                last_publication: now,
                retry_deadline: None,
                backoff_index: 0,
            },
        );
        source
    }

    impl PipeWireSource {
        pub(crate) fn modeled_mute_deadline(start: Instant) -> (Self, Instant) {
            let mut source = source_with_audio_node();
            let node = source.snapshot().nodes[0].id;
            source.writes.entry(node).or_default().mute = Some(PendingWrite {
                sent: true,
                queued: None,
                started: start,
                layout_generation: None,
                controls: pending_control(control("test")),
            });
            (source, start + CONTROL_TIMEOUT)
        }

        pub(crate) fn modeled_peak_deadline(start: Instant) -> (Self, Instant) {
            let mut source = source_with_ready_peak(start);
            source.reconcile_peak_events(vec![], vec![peak_sample(0.75)], start);
            (source, start + PEAK_PUBLICATION_INTERVAL)
        }
    }

    fn peak_monitor_id(serial: u64) -> htm_runtime::PipeWirePeakMonitorIdentity {
        htm_runtime::PipeWirePeakMonitorIdentity {
            document_generation: ExperimentalDocumentIdentity { serial },
            locator: htm_runtime::PipeWirePeakMonitorLocator::Element("monitor".into()),
        }
    }

    #[test]
    fn peak_demand_counts_default_and_explicit_aliases_and_recovers() {
        let now = Instant::now();
        let mut source = source_with_ready_peak(now);
        let id = source.snapshot().nodes[0].id;
        source.next_peak_stream_generation = source.peaks[&id].stream_generation;
        let old_generation = source.next_peak_stream_generation;
        let mut demand = source.demand.clone(); // One explicit monitor for 1:42.
        for serial in 2..=257 {
            demand
                .peak_declarations
                .insert(peak_monitor_id(serial), PipeWirePeakTarget::DefaultSink);
        }
        demand.peak_declarations.insert(
            peak_monitor_id(258),
            PipeWirePeakTarget::NodeItem {
                source_generation: 2,
                item_key: "1:42".into(),
            },
        );
        // Unresolved defaults and a stale row do not count.
        assert!(source.set_demand(demand.clone()));
        assert_eq!(source.peaks[&id].stream_generation, old_generation);
        source.reconcile_peak_events(vec![], vec![peak_sample(0.75)], now);
        assert!(source.peaks[&id].pending.is_some());

        // Resolving the default changes the count to 257 without a UI change.
        source
            .reconciler
            .apply([
                PipeWireDelta::MetadataAdded {
                    raw_id: 80,
                    writable: true,
                },
                PipeWireDelta::MetadataProperty {
                    raw_id: 80,
                    subject: 0,
                    key: Some("default.audio.sink".into()),
                    type_name: Some("Spa:String:JSON".into()),
                    value: Some(r#"{"name":"test-sink"}"#.into()),
                },
            ])
            .unwrap();
        source.reconcile_peak_demand(now);
        let unavailable = source.peak_projections();
        assert_eq!(unavailable.default_sink_item_key.as_deref(), Some("1:42"));
        assert!(!unavailable.monitorable_nodes.contains("1:42"));
        assert!(unavailable.nodes.is_empty());
        assert!(source.peaks.is_empty());
        assert!(source.retry_timeout(now).is_none());
        source.reconcile_peak_demand(now);
        assert_eq!(source.next_peak_stream_generation, old_generation);

        // At exactly 256, one fresh stream serves both aliases. This modeled
        // source has no transport, so simulate the successful stream start.
        demand.peak_declarations.remove(&peak_monitor_id(257));
        assert!(source.set_demand(demand));
        assert!(source.peak_projections().monitorable_nodes.contains("1:42"));
        assert_eq!(source.peaks.len(), 1);
        let stream = source.peaks.get_mut(&id).unwrap();
        let generation = stream.stream_generation;
        assert_eq!(generation, old_generation + 1);
        stream.state = PeakCoordinatorState::Starting;
        stream.retry_deadline = None;
        stream.last_publication = now;
        source.reconcile_peak_events(
            vec![model::PipeWirePeakEvent::Format {
                raw_id: 42,
                stream_generation: generation,
                layout_generation: 1,
                positions: vec![3],
            }],
            vec![peak_sample(1.0)],
            now + PEAK_PUBLICATION_INTERVAL,
        );
        assert_eq!(
            source.peak_projections().nodes["1:42"].maximum,
            NumericValue::Unknown
        );
        source.reconcile_peak_events(
            vec![],
            vec![model::PipeWirePeakSamples {
                stream_generation: generation,
                ..peak_sample(0.25)
            }],
            now + 2 * PEAK_PUBLICATION_INTERVAL,
        );
        assert_eq!(
            source.peak_projections().nodes["1:42"].maximum,
            NumericValue::Decimal(0.25)
        );
    }

    #[test]
    fn peak_demand_skips_overloaded_nodes_before_the_shared_stream_limit() {
        let now = Instant::now();
        let mut source = source_with_ready_peak(now);
        let id = source.snapshot().nodes[0].id;
        source.next_peak_stream_generation = source.peaks[&id].stream_generation;
        let target = |raw_id| PipeWirePeakTarget::NodeItem {
            source_generation: 1,
            item_key: format!("1:{raw_id}"),
        };
        let mut demand = source.demand.clone();
        let mut deltas = Vec::new();
        let last = 42 + MAX_PIPEWIRE_ACTIVE_PEAK_STREAMS as u32;
        for raw_id in 43..=last {
            deltas.extend([
                PipeWireDelta::NodeAdded {
                    raw_id,
                    properties: BTreeMap::from([
                        ("node.name".into(), format!("sink-{raw_id}")),
                        ("media.class".into(), "Audio/Sink".into()),
                    ]),
                },
                PipeWireDelta::NodeTracking {
                    raw_id,
                    tracked: true,
                },
                PipeWireDelta::NodeInfo(model::RawNodeInfo {
                    raw_id,
                    state: model::PipeWireNodeState::Running,
                    raw_state: 4,
                    state_error: None,
                    input_ports: 2,
                    output_ports: 2,
                    properties: None,
                }),
            ]);
            demand
                .peak_declarations
                .insert(peak_monitor_id(u64::from(raw_id)), target(raw_id));
        }
        source.reconciler.apply(deltas).unwrap();
        assert!(source.set_demand(demand.clone()));
        let other = PipeWireNodeId {
            global_id: 43,
            ..id
        };
        let tail = PipeWireNodeId {
            global_id: last,
            ..id
        };
        let other_generation = source.peaks[&other].stream_generation;
        assert_eq!(source.peaks.len(), MAX_PIPEWIRE_ACTIVE_PEAK_STREAMS);
        assert_eq!(source.peak_capacity_denied, BTreeSet::from([tail]));
        for serial in 1000..1256 {
            demand
                .peak_declarations
                .insert(peak_monitor_id(serial), target(42));
        }
        assert!(source.set_demand(demand));
        assert_eq!(source.peaks.len(), MAX_PIPEWIRE_ACTIVE_PEAK_STREAMS);
        assert_eq!(source.peak_capacity_denied, BTreeSet::from([id]));
        assert!(!source.peaks.contains_key(&id));
        assert!(source.peaks.contains_key(&tail));
        assert_eq!(source.peaks[&other].stream_generation, other_generation);
    }

    #[test]
    fn peak_demand_releases_a_target_that_stops_being_monitorable() {
        let now = Instant::now();
        let mut source = source_with_ready_peak(now);
        source
            .reconciler
            .apply([PipeWireDelta::NodeTracking {
                raw_id: 42,
                tracked: false,
            }])
            .unwrap();
        source.reconcile_peak_demand(now);
        assert!(source.peaks.is_empty());
        assert!(source.peak_projections().nodes.is_empty());
        assert!(source.retry_timeout(now).is_none());
    }

    fn peak_sample(value: f32) -> model::PipeWirePeakSamples {
        model::PipeWirePeakSamples {
            raw_id: 42,
            stream_generation: 2,
            layout_generation: 1,
            peaks: model::FinitePeakVector::from_perceptual(&[value]).unwrap(),
        }
    }

    #[test]
    fn pending_peak_is_private_until_deadline_and_return_to_current_cancels_publication() {
        let start = Instant::now();
        let mut source = source_with_ready_peak(start);
        for value in [0.125, 0.25, 0.25] {
            source.reconcile_peak_events(vec![], vec![peak_sample(value)], start);
            // A graph update can project all streams independently of the peak timer.
            assert_eq!(
                source.peak_projections().nodes["1:42"].maximum,
                NumericValue::Decimal(0.5)
            );
        }
        let due = start + PEAK_PUBLICATION_INTERVAL;
        source.reconcile_peak_deadlines(due);
        assert_eq!(
            source.peak_projections().nodes["1:42"].maximum,
            NumericValue::Decimal(0.25)
        );
        let published = source.peak_publication_sequence;
        source.reconcile_peak_events(vec![], vec![peak_sample(0.75)], due);
        source.reconcile_peak_events(vec![], vec![peak_sample(0.25)], due);
        assert!(source.retry_timeout(due).is_none());
        source.reconcile_peak_deadlines(due + PEAK_PUBLICATION_INTERVAL);
        assert_eq!(source.peak_publication_sequence, published);
    }

    #[test]
    fn withdrawn_peak_layout_rejects_pending_and_stale_callbacks() {
        let start = Instant::now();
        let mut source = source_with_ready_peak(start);
        source.reconcile_peak_events(vec![], vec![peak_sample(0.75)], start);
        let format = |layout_generation, positions| model::PipeWirePeakEvent::Format {
            raw_id: 42,
            stream_generation: 2,
            layout_generation,
            positions,
        };
        source.reconcile_peak_events(
            vec![format(2, vec![]), format(1, vec![3])],
            vec![peak_sample(1.0)],
            start,
        );
        assert!(source.retry_timeout(start).is_none());
        let projection = &source.peak_projections().nodes["1:42"];
        assert_eq!(projection.state, PipeWirePeakStreamState::Starting);
        assert_eq!(projection.maximum, NumericValue::Unknown);
        assert!(projection.channels.items.is_empty());
        let mut fresh = peak_sample(0.25);
        fresh.layout_generation = 3;
        source.reconcile_peak_events(
            vec![format(3, vec![3])],
            vec![fresh],
            start + PEAK_PUBLICATION_INTERVAL,
        );
        assert_eq!(
            source.peak_projections().nodes["1:42"].maximum,
            NumericValue::Decimal(0.25)
        );
    }

    #[test]
    fn failed_peak_cannot_be_revived_by_samples_from_the_same_dispatch() {
        let start = Instant::now();
        for denied in [true, false] {
            let mut source = source_with_ready_peak(start);
            source.reconcile_peak_events(vec![], vec![peak_sample(0.75)], start);
            source.reconcile_peak_events(
                vec![model::PipeWirePeakEvent::Failed {
                    raw_id: 42,
                    stream_generation: 2,
                    denied,
                }],
                vec![peak_sample(1.0)],
                start,
            );
            source.reconcile_peak_deadlines(start + PEAK_PUBLICATION_INTERVAL);
            let projections = source.peak_projections();
            let projection = &projections.nodes["1:42"];
            assert_eq!(projection.maximum, NumericValue::Unknown);
            assert!(projection.channels.items.is_empty());
            assert_eq!(
                projection.state,
                if denied {
                    PipeWirePeakStreamState::Unavailable
                } else {
                    PipeWirePeakStreamState::Failed
                }
            );
            assert_eq!(
                source.retry_timeout(start),
                (!denied).then_some(RECONNECT_DELAYS[0])
            );
        }
    }

    #[test]
    fn peak_denial_is_terminal_even_with_a_following_disconnect_or_format() {
        let now = Instant::now();
        let mut source = source_with_ready_peak(now);
        let failure = |denied| model::PipeWirePeakEvent::Failed {
            raw_id: 42,
            stream_generation: 2,
            denied,
        };
        source.reconcile_peak_events(vec![failure(true), failure(false)], vec![], now);
        assert!(source.retry_timeout(now).is_none());
        source.reconcile_peak_events(
            vec![model::PipeWirePeakEvent::Format {
                raw_id: 42,
                stream_generation: 2,
                layout_generation: 2,
                positions: vec![3],
            }],
            vec![],
            now,
        );
        assert_eq!(
            source.peak_projections().nodes["1:42"].state,
            PipeWirePeakStreamState::Unavailable
        );
    }

    #[test]
    fn peak_retry_backoff_is_bounded_and_readiness_resets_it() {
        let mut source = source_with_audio_node();
        let node = PipeWireNodeId {
            connection_generation: 1,
            global_id: 42,
        };
        let started = Instant::now();
        source.peaks.insert(
            node,
            PeakCoordinator {
                stream_generation: 11,
                layout_generation: 0,
                state: PeakCoordinatorState::Failed,
                positions: Vec::new(),
                peaks: Vec::new(),
                pending: None,
                last_publication: started,
                retry_deadline: Some(started),
                backoff_index: 0,
            },
        );

        source.reconcile_peak_deadlines(started);
        let first = &source.peaks[&node];
        assert_eq!(first.retry_deadline, Some(started + RECONNECT_DELAYS[0]));
        assert_eq!(first.backoff_index, 1);

        source.reconcile_peak_deadlines(started + RECONNECT_DELAYS[0]);
        let second = &source.peaks[&node];
        assert_eq!(
            second.retry_deadline,
            Some(started + RECONNECT_DELAYS[0] + RECONNECT_DELAYS[1])
        );
        assert_eq!(second.backoff_index, 2);

        // A stopped generation cannot negotiate a format. Model a successful
        // transport start on the next retry rather than reviving the failure.
        let stream_generation = second.stream_generation + 1;
        let next = source.peaks.get_mut(&node).unwrap();
        let retry = next.retry_deadline.take().unwrap();
        next.stream_generation = stream_generation;
        next.state = PeakCoordinatorState::Starting;
        source.reconcile_peak_events(
            vec![model::PipeWirePeakEvent::Format {
                raw_id: 42,
                stream_generation,
                layout_generation: 1,
                positions: vec![3],
            }],
            Vec::new(),
            retry,
        );
        let ready = &source.peaks[&node];
        assert!(ready.retry_deadline.is_none());
        assert_eq!(ready.backoff_index, 0);
    }
}
