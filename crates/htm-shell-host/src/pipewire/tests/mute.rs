use super::*;
use PipeWireAudioOperation::{Mute, ToggleMute, Unmute};
use PipeWireAudioTarget::{DefaultSink, DefaultSource};

fn device(id: u32) -> Vec<PipeWireDelta> {
    let (name, class) = match id {
        42 => ("test-sink", "Audio/Sink"),
        43 => ("alternate-sink", "Audio/Sink"),
        44 => ("test-source", "Audio/Source"),
        45 => ("alternate-source", "Audio/Source"),
        _ => panic!("invalid test device"),
    };
    vec![
        PipeWireDelta::NodeAdded {
            raw_id: id,
            properties: BTreeMap::from([
                ("node.name".into(), name.into()),
                ("media.class".into(), class.into()),
                ("node.description".into(), "Identical device".into()),
            ]),
        },
        PipeWireDelta::NodePermissions {
            raw_id: id,
            writable: true,
        },
        PipeWireDelta::NodeInfo(model::RawNodeInfo {
            props_writable: Some(true),
            raw_id: id,
            state: model::PipeWireNodeState::Running,
            raw_state: pipewire::sys::pw_node_state_PW_NODE_STATE_RUNNING,
            state_error: None,
            input_ports: 2,
            output_ports: 2,
            properties: None,
        }),
        PipeWireDelta::NodeAudioInfo(RawNodeAudioInfo {
            mute_readonly: false,
            raw_id: id,
            channel_volumes: Some(vec![0.125; 2]),
            channel_positions: Some(vec![3, 4]),
            muted: Some(false),
        }),
    ]
}

fn assign(target: &PipeWireAudioTarget, second: bool) -> PipeWireDelta {
    let (key, name) = match (target, second) {
        (DefaultSink, false) => ("default.audio.sink", "test-sink"),
        (DefaultSink, true) => ("default.audio.sink", "alternate-sink"),
        (DefaultSource, false) => ("default.audio.source", "test-source"),
        (DefaultSource, true) => ("default.audio.source", "alternate-source"),
        _ => panic!("invalid test role"),
    };
    PipeWireDelta::MetadataProperty {
        raw_id: 80,
        subject: 0,
        key: Some(key.into()),
        type_name: Some("Spa:String:JSON".into()),
        value: Some(format!(r#"{{"name":"{name}"}}"#)),
    }
}

fn state(raw_id: u32, muted: bool) -> PipeWireDelta {
    PipeWireDelta::NodeAudioInfo(RawNodeAudioInfo {
        mute_readonly: false,
        raw_id,
        channel_volumes: None,
        channel_positions: None,
        muted: Some(muted),
    })
}

impl PipeWireSource {
    /// Uses the regular reconciler, request and confirmation paths. Only
    /// the final proxy submission is recorded instead of sent to PipeWire.
    pub(crate) fn modeled_audio_defaults() -> Self {
        let mut source = source_with_writable_defaults();
        source.modeled_mutes = Some(Default::default());
        source
            .reconciler
            .apply(
                (42..=45)
                    .flat_map(device)
                    .chain([assign(&DefaultSink, false), assign(&DefaultSource, false)]),
            )
            .unwrap();
        source
    }

    pub(crate) fn modeled_switch_default(&mut self, target: PipeWireAudioTarget, second: bool) {
        self.graph([assign(&target, second)]);
    }

    pub(crate) fn modeled_deny_mutes(&mut self, deny: bool) {
        self.modeled_mutes.as_mut().unwrap().denied = deny;
    }

    pub(crate) fn modeled_audio_disconnect(&mut self) {
        self.disconnect(Instant::now(), "modeled connection loss".into());
        // Only the test may reconnect this source, never the desktop transport.
        self.retry_deadline = None;
    }

    pub(crate) fn modeled_audio_reconnect(&mut self) {
        let next = self.snapshot().connection_generation + 1;
        self.reconciler.begin_generation(next).unwrap();
        self.reconciler
            .apply_unpublished((42..=45).flat_map(device).chain([
                PipeWireDelta::MetadataAdded {
                    raw_id: 80,
                    writable: true,
                },
                assign(&DefaultSink, false),
                assign(&DefaultSource, false),
            ]))
            .unwrap();
        self.reconciler.mark_ready().unwrap();
        self.lifecycle = PipeWireLifecycle::Ready;
    }

    pub(crate) fn modeled_confirm_mute(&mut self, raw_id: u32, muted: bool) {
        self.graph([state(raw_id, muted)]);
    }

    pub(crate) fn modeled_recycle_default(&mut self, target: PipeWireAudioTarget) {
        let raw_id = self.resolve_control_target(&target).unwrap().global_id;
        self.graph(
            [PipeWireDelta::NodeRemoved(raw_id)]
                .into_iter()
                .chain(device(raw_id)),
        );
    }

    pub(crate) fn modeled_change_volume(&mut self, target: PipeWireAudioTarget) {
        let raw_id = self.resolve_control_target(&target).unwrap().global_id;
        self.graph([PipeWireDelta::NodeAudioInfo(RawNodeAudioInfo {
            mute_readonly: false,
            raw_id,
            channel_volumes: Some(vec![1.0; 2]),
            channel_positions: None,
            muted: None,
        })]);
    }

    pub(crate) fn modeled_mute_eligibility_bounce(&mut self, target: PipeWireAudioTarget) {
        let raw_id = self.resolve_control_target(&target).unwrap().global_id;
        self.graph(
            [false, true].map(|writable| PipeWireDelta::NodePermissions { raw_id, writable }),
        );
    }

    pub(crate) fn modeled_mute_writable(&mut self, target: PipeWireAudioTarget, writable: bool) {
        let raw_id = self.resolve_control_target(&target).unwrap().global_id;
        self.graph([PipeWireDelta::NodePermissions { raw_id, writable }]);
    }

    pub(crate) fn modeled_mute_writes(&self) -> &[(u32, bool)] {
        &self.modeled_mutes.as_ref().unwrap().writes
    }

    fn graph(&mut self, deltas: impl IntoIterator<Item = PipeWireDelta>) {
        self.reconciler.apply(deltas).unwrap();
        self.reconcile_pending_writes(Instant::now());
    }

    fn issue(&mut self, request: PipeWireControlRequest) {
        let guard = self.mute_guard(&request.target).unwrap();
        self.request_standalone_mute(request, guard).unwrap();
    }

    fn observed_mute(&self, target: &PipeWireAudioTarget) -> Option<bool> {
        let id = self.resolve_control_target(target).ok()?;
        self.snapshot()
            .nodes
            .iter()
            .find(|n| n.id == id)?
            .audio
            .muted
    }
}

fn request(
    target: &PipeWireAudioTarget,
    operation: PipeWireAudioOperation,
    document: u64,
) -> PipeWireControlRequest {
    let mut control = control("button");
    control.document_generation.serial = document;
    PipeWireControlRequest {
        control,
        target: target.clone(),
        operation,
        volume: None,
    }
}

#[test]
fn equal_looking_devices_cannot_inherit_a_press_in_either_role() {
    for (target, other, id) in [
        (DefaultSink, DefaultSource, 42),
        (DefaultSource, DefaultSink, 44),
    ] {
        for transition in 0..5 {
            let mut source = PipeWireSource::modeled_audio_defaults();
            let before = source.snapshot().clone();
            let stamp = source.mute_guard(&target).unwrap();
            let unaffected = source.mute_guard(&other).unwrap();
            let click = request(&target, ToggleMute, 1);
            match transition {
                0 => source.modeled_switch_default(target.clone(), true),
                1 => {
                    source.modeled_switch_default(target.clone(), true);
                    source.modeled_switch_default(target.clone(), false);
                }
                2 => source.graph([assign(&target, true), assign(&target, false)]),
                3 => source.modeled_recycle_default(target.clone()),
                _ => source.modeled_mute_eligibility_bounce(target.clone()),
            }
            assert!(source.snapshot().sequence > before.sequence);
            if transition != 0 {
                assert!(source.snapshot().same_content(&before));
            }
            assert_eq!(source.mute_guard(&other), Some(unaffected));
            assert_ne!(source.mute_guard(&target), Some(stamp));
            assert!(
                source
                    .request_standalone_mute(click.clone(), stamp)
                    .is_err()
            );
            assert!(source.modeled_mute_writes().is_empty());
            assert!(source.writes.is_empty());
            assert!(
                source
                    .snapshot()
                    .nodes
                    .iter()
                    .all(|n| n.audio.muted == Some(false))
            );
            source.issue(click);
            assert_eq!(
                source.modeled_mute_writes(),
                &[(id + u32::from(transition == 0), true)]
            );
        }
    }
}

#[test]
fn independent_readings_and_duplicate_metadata_preserve_mute_lease() {
    let mut source = PipeWireSource::modeled_audio_defaults();
    let guard = source.mute_guard(&DefaultSink).unwrap();
    source.modeled_change_volume(DefaultSink);
    source.update_modeled_sink("A changed description", 0.75, true);
    source.modeled_switch_default(DefaultSource, true);
    assert_eq!(source.mute_guard(&DefaultSink), Some(guard));
    let sequence = source.snapshot().sequence;
    source.graph([assign(&DefaultSink, false)]);
    assert_eq!(source.snapshot().sequence, sequence);
    source
        .request_standalone_mute(request(&DefaultSink, ToggleMute, 1), guard)
        .unwrap();
    // A toggle uses the latest confirmed mute, not the reading at press.
    assert_eq!(source.modeled_mute_writes(), &[(42, false)]);
    assert_eq!(source.observed_mute(&DefaultSink), Some(true));
}

#[test]
fn missing_ambiguous_wrong_direction_or_read_only_nodes_cannot_be_muted() {
    let mut source = PipeWireSource::modeled_audio_defaults();
    let first = source.mute_guard(&DefaultSink).unwrap();
    source.modeled_mute_writable(DefaultSink, false);
    assert_eq!(source.mute_guard(&DefaultSink), None);
    source.modeled_mute_writable(DefaultSink, true);
    assert_ne!(source.mute_guard(&DefaultSink), Some(first));
    source.graph([PipeWireDelta::NodeAudioTracking {
        raw_id: 42,
        tracked: false,
    }]);
    assert_eq!(source.mute_guard(&DefaultSink), None);
    source.graph([PipeWireDelta::NodeAudioInfo(RawNodeAudioInfo {
        raw_id: 42,
        muted: Some(true),
        mute_readonly: true,
        channel_volumes: None,
        channel_positions: None,
    })]);
    assert_eq!(source.observed_mute(&DefaultSink), Some(true));
    assert_eq!(source.mute_guard(&DefaultSink), None);
    source.modeled_confirm_mute(42, true);
    let mut descriptor = device(42).remove(2);
    let PipeWireDelta::NodeInfo(info) = &mut descriptor else {
        unreachable!()
    };
    info.props_writable = Some(false);
    source.graph([descriptor]);
    assert_eq!(source.mute_guard(&DefaultSink), None);
    source.graph(device(42));
    let before = source.snapshot().sequence;
    source.graph([PipeWireDelta::NodeAdded {
        raw_id: 77,
        properties: BTreeMap::from([("node.name".into(), "test-sink".into())]),
    }]);
    assert!(source.snapshot().sequence > before);
    assert_eq!(source.mute_guard(&DefaultSink), None);
    source.graph([PipeWireDelta::NodeRemoved(77)]);
    let guard = source.mute_guard(&DefaultSink).unwrap();
    assert_ne!(first, guard);
    for bad in [
        request(&DefaultSource, ToggleMute, 1),
        request(&item_target(), ToggleMute, 1),
        request(&DefaultSink, PipeWireAudioOperation::SetVolume, 1),
    ] {
        assert!(source.request_standalone_mute(bad, guard).is_err());
    }
    let mut wrong_role = assign(&DefaultSink, false);
    let PipeWireDelta::MetadataProperty { value, .. } = &mut wrong_role else {
        unreachable!()
    };
    *value = Some(r#"{"name":"test-source"}"#.into());
    source.graph([wrong_role]);
    assert_eq!(source.mute_guard(&DefaultSink), None);
    assert!(source.modeled_mute_writes().is_empty());
}

#[test]
fn explicit_noops_rapid_toggles_and_opposing_requests_use_authoritative_state() {
    let mut source = PipeWireSource::modeled_audio_defaults();
    let speaker = |op| request(&DefaultSink, op, 1);
    source.issue(speaker(Unmute));
    assert_eq!(
        source.take_control_outcomes()[0].state,
        PipeWireControlState::Idle
    );
    assert!(source.modeled_mute_writes().is_empty());
    source.issue(speaker(ToggleMute));
    source.issue(request(&DefaultSink, ToggleMute, 2));
    assert_eq!(source.modeled_mute_writes(), &[(42, true)]);
    assert_eq!(source.observed_mute(&DefaultSink), Some(false));
    let pending = source.take_control_outcomes();
    assert_eq!(pending.len(), 2);
    assert!(
        pending
            .iter()
            .all(|r| r.state == PipeWireControlState::Pending)
    );
    source.graph([state(42, true)]);
    assert_eq!(source.modeled_mute_writes(), &[(42, true)]);
    let confirmed = source.take_control_outcomes();
    assert_eq!(confirmed.len(), 2);
    assert!(
        confirmed
            .iter()
            .all(|r| r.state == PipeWireControlState::Idle)
    );
    source.issue(speaker(Mute));
    assert_eq!(source.control_counters.duplicate_writes_suppressed, 2);
    source.issue(speaker(ToggleMute));
    source.issue(request(&DefaultSink, Mute, 2));
    assert_eq!(source.modeled_mute_writes(), &[(42, true), (42, false)]);
    source.graph([state(42, false)]);
    assert_eq!(
        source.modeled_mute_writes(),
        &[(42, true), (42, false), (42, true)]
    );
    assert_eq!(source.observed_mute(&DefaultSink), Some(false));
    source.graph([state(42, true)]);
    assert_eq!(source.observed_mute(&DefaultSink), Some(true));
    assert_eq!(source.observed_mute(&DefaultSource), Some(false));
    assert!(source.writes.is_empty());
}

#[test]
fn retired_or_retargeted_queue_owners_cannot_borrow_a_surviving_controls_authority() {
    #[derive(PartialEq)]
    enum Transition {
        RetireB,
        ReplaceAll,
        LoseEligibility,
        SwitchBack,
        RecycleId,
        Switch,
        Reconnect,
    }
    use Transition::*;
    for transition in [
        RetireB,
        ReplaceAll,
        LoseEligibility,
        SwitchBack,
        RecycleId,
        Switch,
        Reconnect,
    ] {
        let mut source = PipeWireSource::modeled_audio_defaults();
        let a = request(&DefaultSource, Mute, 1);
        let b = request(&DefaultSource, Unmute, 2);
        source.issue(a.clone());
        source.issue(b.clone());
        source.take_control_outcomes();
        match transition {
            RetireB => source.retire_mute_document(b.control.document_generation),
            ReplaceAll => source.retire_document_requests(),
            LoseEligibility => source.modeled_mute_eligibility_bounce(DefaultSource),
            SwitchBack => {
                source.graph([assign(&DefaultSource, true), assign(&DefaultSource, false)])
            }
            RecycleId => source.modeled_recycle_default(DefaultSource),
            Switch => source.modeled_switch_default(DefaultSource, true),
            Reconnect => {
                let old_guard = source.mute_guard(&DefaultSource).unwrap();
                source.modeled_audio_disconnect();
                assert!(source.writes.is_empty());
                source.modeled_audio_reconnect();
                assert_ne!(source.mute_guard(&DefaultSource), Some(old_guard));
            }
        }
        source.graph([state(44, true)]);
        assert_eq!(source.modeled_mute_writes(), &[(44, true)]);
        assert_eq!(source.control_counters.mute_writes_sent, 1);
        assert_eq!(source.control_counters.writes_coalesced, 1);
        // Only a switch to the alternate node makes the update to 44
        // irrelevant to the newly selected microphone.
        assert_eq!(
            source.observed_mute(&DefaultSource),
            Some(transition != Switch)
        );
        assert!(source.writes.is_empty());
        assert!(source.retry_timeout(Instant::now()).is_none());
        let outcomes = source.take_control_outcomes();
        if transition == RetireB {
            assert_eq!(
                outcomes,
                vec![PipeWireControlOutcome {
                    control: a.control.clone(),
                    state: PipeWireControlState::Idle
                }]
            );
        } else if transition == ReplaceAll {
            assert!(outcomes.is_empty());
        } else {
            assert_eq!(
                outcomes,
                [a.control.clone(), b.control].map(|control| PipeWireControlOutcome {
                    control,
                    state: PipeWireControlState::Unavailable,
                })
            );
        }
        assert_eq!(
            source.control_counters.writes_confirmed,
            u64::from(transition == RetireB)
        );
        // A survives retirement of B alone. A full document swap instead
        // needs a fresh control generation; neither case inherits B's intent.
        let current = if transition == Switch { 45 } else { 44 };
        source.modeled_confirm_mute(current, false);
        let fresh = if transition == ReplaceAll {
            request(&DefaultSource, Mute, 3)
        } else {
            a
        };
        source.issue(fresh.clone());
        assert_eq!(source.modeled_mute_writes(), &[(44, true), (current, true)]);
        assert_eq!(source.control_counters.mute_writes_sent, 2);
        source.modeled_confirm_mute(current, true);
        assert_eq!(source.observed_mute(&DefaultSource), Some(true));
        assert_eq!(
            source.take_control_outcomes(),
            [PipeWireControlState::Pending, PipeWireControlState::Idle].map(|state| {
                PipeWireControlOutcome {
                    control: fresh.control.clone(),
                    state,
                }
            })
        );
    }
}

#[test]
fn timeout_denied_submission_late_reading_and_provider_restart_are_contained() {
    let mut source = PipeWireSource::modeled_audio_defaults();
    let a = request(&DefaultSink, ToggleMute, 1);
    let stamp = source.mute_guard(&DefaultSink).unwrap();
    source.issue(a.clone());
    source.take_control_outcomes();
    source.reconcile_pending_writes(Instant::now() + CONTROL_TIMEOUT);
    assert_eq!(
        source.take_control_outcomes()[0].state,
        PipeWireControlState::Failed
    );
    source.graph([state(42, true)]);
    assert_eq!(source.observed_mute(&DefaultSink), Some(true));
    assert!(source.take_control_outcomes().is_empty());
    source.modeled_deny_mutes(true);
    assert!(
        source
            .request_standalone_mute(a.clone(), stamp)
            .unwrap_err()
            .contains("denied")
    );
    assert!(source.writes.is_empty());
    assert_eq!(source.control_counters.writes_failed, 1);
    assert_eq!(source.modeled_mute_writes(), &[(42, true)]);
    source.reconcile_pending_writes(Instant::now() + CONTROL_TIMEOUT);
    assert!(source.retry_timeout(Instant::now()).is_none());
    assert_eq!(source.control_counters.writes_failed, 1);
    assert_eq!(source.observed_mute(&DefaultSink), Some(true));
    source.modeled_deny_mutes(false);
    source.issue(a.clone());
    source.modeled_audio_disconnect();
    assert!(source.writes.is_empty());
    assert_eq!(source.mute_guard(&DefaultSink), None);
    source.modeled_audio_reconnect();
    assert!(source.request_standalone_mute(a.clone(), stamp).is_err());
    source.issue(a);
    assert_eq!(
        source.modeled_mute_writes(),
        &[(42, true), (42, false), (42, true)]
    );
}

#[test]
fn late_confirmation_in_same_turn_as_expiry_never_dispatches_queued_intent() {
    for late_by in [Duration::ZERO, Duration::from_millis(1)] {
        let mut source = PipeWireSource::modeled_audio_defaults();
        let a = request(&DefaultSink, Mute, 1);
        let b = request(&DefaultSink, Unmute, 2);
        source.issue(a.clone());
        source.issue(b.clone());
        source.take_control_outcomes();
        // Use the write's exact start, not a later sample of the system clock.
        let id = source.resolve_control_target(&DefaultSink).unwrap();
        let started = source.writes[&id].mute.as_ref().unwrap().started;
        source.reconciler.apply([state(42, true)]).unwrap();
        source.reconcile_pending_writes(started + CONTROL_TIMEOUT + late_by);
        assert_eq!(source.observed_mute(&DefaultSink), Some(true));
        assert_eq!(source.modeled_mute_writes(), &[(42, true)]);
        assert_eq!(source.control_counters.mute_writes_sent, 1);
        assert_eq!(source.control_counters.writes_timed_out, 1);
        assert!(source.writes.is_empty());
        assert_eq!(
            source.take_control_outcomes(),
            [a.control, b.control.clone()].map(|control| PipeWireControlOutcome {
                control,
                state: PipeWireControlState::Failed,
            })
        );
        source.issue(b.clone());
        assert_eq!(source.modeled_mute_writes(), &[(42, true), (42, false)]);
        source.modeled_confirm_mute(42, false);
        assert_eq!(source.observed_mute(&DefaultSink), Some(false));
        assert_eq!(source.control_counters.writes_confirmed, 1);
        assert_eq!(
            source.take_control_outcomes(),
            [PipeWireControlState::Pending, PipeWireControlState::Idle].map(|state| {
                PipeWireControlOutcome {
                    control: b.control.clone(),
                    state,
                }
            })
        );
    }
}

#[test]
fn repeated_shared_interaction_releases_coordinators_outcomes_and_deadlines() {
    let mut source = PipeWireSource::modeled_audio_defaults();
    for document in 1..=256 {
        source.issue(request(&DefaultSink, ToggleMute, document));
        source.issue(request(&DefaultSink, ToggleMute, document + 1));
        source.issue(request(&DefaultSource, ToggleMute, document));
        assert_eq!(source.writes.len(), 2);
        source.graph([state(42, true), state(44, true)]);
        assert!(source.writes.is_empty());
        assert_eq!(source.take_control_outcomes().len(), 6);
        source.retire_document_requests();
        source.graph([state(42, false), state(44, false)]);
        assert!(source.retry_timeout(Instant::now()).is_none());
        assert!(source.control_outcomes.is_empty());
    }
    assert_eq!(source.control_counters.mute_writes_sent, 512);
    assert_eq!(source.control_counters.writes_confirmed, 512);
    assert_eq!(source.control_counters.writes_coalesced, 256);
    source.set_demand(PipeWireDemand::default());
    assert_eq!(source.lifecycle, PipeWireLifecycle::Dormant);
    assert_eq!(source.mute_guard(&DefaultSink), None);
}
