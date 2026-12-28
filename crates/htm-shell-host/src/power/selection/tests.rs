use super::*;
use crate::power::{
    DeadlineMode, MAX_POWER_PROFILE_HOLDS_PER_PROCESS, MAX_SERVICE_STRING_BYTES, PROFILE_INTERFACE,
    PROFILE_PATH, PROPERTIES_INTERFACE, PerformanceDegradationReason, PowerTransportEvent,
    REQUEST_TIMEOUT, complete_profile_read, decode_profiles_map,
};
use PowerProfile::{Balanced, Performance, PowerSaver};
use htm_runtime::PipeWireControlLocator;

const MENU: [PowerProfile; 3] = [PowerSaver, Balanced, Performance];

fn control(document: u64) -> Control {
    Control {
        document_generation: ExperimentalDocumentIdentity { serial: document },
        locator: PipeWireControlLocator::Element("select".into()),
    }
}

fn ready() -> PowerService {
    let mut service = PowerService::modeled_power();
    service.set_subscriber_counts(0, 3);
    service.modeled_profiles(Balanced, &MENU);
    service
}

impl PowerService {
    /// Never connects to a bus. Only native submission and transport are
    /// modeled; use the production service, version fence and coordinator.
    pub(crate) fn modeled_power() -> Self {
        Self {
            modeled: true,
            ..Default::default()
        }
    }

    pub(crate) fn modeled_profiles(
        &mut self,
        current: PowerProfile,
        supported: &[PowerProfile],
    ) -> PowerSnapshot {
        assert!(self.modeled);
        if self.core.connection_generation == 0 {
            self.core.next_connection_generation();
        }
        let source_generation =
            self.core.profile_generation.transport + u64::from(!self.core.raw_profiles.available);
        self.apply_service_event(PowerTransportEvent::ProfilesSnapshot {
            connection_generation: self.core.connection_generation,
            snapshot: RawProfilesSnapshot {
                available: true,
                source_generation,
                active_profile: Some(current.wire().into()),
                profiles: supported
                    .iter()
                    .map(|choice| choice.wire().into())
                    .collect(),
                ..Default::default()
            },
        });
        self.current_snapshot().clone()
    }

    pub(crate) fn modeled_profile_loss(&mut self) -> PowerSnapshot {
        assert!(self.modeled);
        self.apply_service_event(PowerTransportEvent::ProfilesUnavailable {
            connection_generation: self.core.connection_generation,
            source_generation: self.core.profile_generation.transport,
        });
        self.current_snapshot().clone()
    }

    pub(crate) fn modeled_confirm_profile(&mut self, current: PowerProfile) -> PowerSnapshot {
        let snapshot = self.modeled_complete_profile_for_fanout(current);
        self.submit_queued_profile();
        snapshot
    }

    pub(crate) fn modeled_complete_profile_for_fanout(
        &mut self,
        current: PowerProfile,
    ) -> PowerSnapshot {
        assert!(self.modeled);
        let mut snapshot = self.core.raw_profiles.clone();
        snapshot.source_generation = self.core.profile_generation.transport;
        snapshot.active_profile = Some(current.wire().into());
        self.apply_service_event(PowerTransportEvent::ProfilesSnapshot {
            connection_generation: self.core.connection_generation,
            snapshot,
        });
        if let Some(requested) = self.pending_profile {
            self.modeled_result(requested, true);
        }
        self.current_snapshot().clone()
    }

    fn modeled_result(&mut self, profile: PowerProfile, succeeded: bool) {
        self.apply_service_event(PowerTransportEvent::ProfileRequestResult {
            connection_generation: self.core.connection_generation,
            source_generation: self.core.profile_generation.transport,
            profile,
            succeeded,
        });
    }

    fn select(&mut self, profile: PowerProfile, document: u64) {
        let guard = self.profile_guards()[profile.guard_index().unwrap()].unwrap();
        self.request_standalone_profile(profile, control(document), guard);
    }
}

fn wire_signal(choices: &[PowerProfile]) -> Message {
    let mut rows = Vec::<PropMap>::new();
    for choice in choices {
        let mut row = PropMap::new();
        row.insert(
            "Profile".into(),
            arg::Variant(Box::new(choice.wire().to_owned())),
        );
        rows.push(row);
    }
    let mut held = PropMap::new();
    for (key, value) in [
        ("Profile", "balanced"),
        ("ApplicationId", "fixture"),
        ("Reason", "test"),
    ] {
        held.insert(key.into(), arg::Variant(Box::new(value.to_owned())));
    }
    let mut properties = PropMap::new();
    properties.insert(
        "ActiveProfileHolds".into(),
        arg::Variant(Box::new(vec![held])),
    );
    properties.insert("Profiles".into(), arg::Variant(Box::new(rows)));
    properties.insert(
        "ActiveProfile".into(),
        arg::Variant(Box::new("balanced".to_owned())),
    );
    properties.insert(
        "PerformanceDegraded".into(),
        arg::Variant(Box::new("high-operating-temperature".to_owned())),
    );
    properties_changed(properties)
}

fn properties_changed(properties: PropMap) -> Message {
    Message::new_signal(PROFILE_PATH, PROPERTIES_INTERFACE, "PropertiesChanged")
        .unwrap()
        .append3(PROFILE_INTERFACE, properties, Vec::<String>::new())
}

#[test]
fn wire_profile_rows_control_each_choice_independently_of_holds_degradation_and_battery() {
    let mut service = ready();
    for mask in 0..8 {
        let expected = [mask & 1 != 0, mask & 2 != 0, mask & 4 != 0];
        let offered: Vec<_> = MENU
            .into_iter()
            .zip(expected)
            .filter_map(|(p, on)| on.then_some(p))
            .collect();
        let message = wire_signal(&offered);
        let (_, map, _) = message.read3::<String, PropMap, Vec<String>>().unwrap();
        let raw = decode_profiles_map(&map, 1);
        assert_eq!(raw.malformed_fields, 0);
        assert_eq!(raw.holds.len(), 1);
        assert_eq!(raw.holds[0].reason, "test");
        assert_eq!(signal_support(&message), Some(expected));
        service.apply_service_event(PowerTransportEvent::ProfilesSnapshot {
            connection_generation: 1,
            snapshot: raw,
        });
        assert_eq!(service.profile_guards().map(|g| g.is_some()), expected);
        let profiles = &service.current_snapshot().profiles;
        assert_eq!(profiles.holds[0].profile, Balanced);
        assert_eq!(profiles.holds[0].application_id, "fixture");
        assert_eq!(
            profiles.degradation,
            PerformanceDegradationReason::HighTemperature
        );
        assert_eq!(
            service.current_snapshot().profiles.performance_available,
            expected[2]
        );
        assert!(!service.current_snapshot().upower_available);
    }
}

#[test]
fn unknown_and_malformed_wire_rows_cannot_grant_additional_choices() {
    let mut service = ready();
    let mut rows = Vec::new();
    for name in ["turbo", "balanced"] {
        let mut row = PropMap::new();
        row.insert("Profile".into(), arg::Variant(Box::new(name.to_owned())));
        rows.push(row);
    }
    let mut wrong = PropMap::new();
    wrong.insert("Profile".into(), arg::Variant(Box::new(1_u32)));
    rows.extend([wrong, PropMap::new()]);
    let mixed: Box<dyn arg::RefArg> = Box::new(rows);
    let wrong_array: Box<dyn arg::RefArg> = Box::new("balanced".to_owned());
    for (choices, expected) in [
        (Some(mixed), true),
        (Some(wrong_array), false),
        (None, false),
    ] {
        let mut properties = PropMap::new();
        properties.insert(
            "ActiveProfile".into(),
            arg::Variant(Box::new("turbo".to_owned())),
        );
        if let Some(choices) = choices {
            properties.insert("Profiles".into(), arg::Variant(choices));
        }
        let message = properties_changed(properties);
        let (_, map, _) = message.read3::<String, PropMap, Vec<String>>().unwrap();
        service.apply_service_event(PowerTransportEvent::ProfilesSnapshot {
            connection_generation: 1,
            snapshot: decode_profiles_map(&map, 1),
        });
        let guards = service.profile_guards().map(|g| g.is_some());
        assert_eq!(guards, [false, expected, false]);
        assert_eq!(
            service.current_snapshot().profiles.current,
            PowerProfile::Unknown
        );
        assert_eq!(service.summary().profile_requests, 0);
    }
}

#[test]
fn dynamic_hold_rows_respect_the_collection_and_field_limits() {
    let decode = |holds: Vec<PropMap>| {
        let mut properties = PropMap::new();
        properties.insert("ActiveProfileHolds".into(), arg::Variant(Box::new(holds)));
        let (_, map, _) = properties_changed(properties)
            .read3::<String, PropMap, Vec<String>>()
            .unwrap();
        decode_profiles_map(&map, 1).holds
    };
    let hold = |oversized: &str| {
        let mut row = PropMap::new();
        for key in ["Profile", "ApplicationId", "Reason"] {
            let bytes = MAX_SERVICE_STRING_BYTES + usize::from(oversized == key);
            row.insert(key.into(), arg::Variant(Box::new("x".repeat(bytes))));
        }
        row
    };
    let limit = MAX_POWER_PROFILE_HOLDS_PER_PROCESS;
    assert_eq!(decode((0..limit).map(|_| hold("")).collect()).len(), limit);
    assert!(decode((0..=limit).map(|_| hold("")).collect()).is_empty());
    for key in ["Profile", "ApplicationId", "Reason"] {
        assert_eq!(decode(vec![hold(key), hold("")]).len(), 1);
    }
}

#[test]
fn same_batch_loss_cannot_be_hidden_by_equal_projection_or_old_queued_owner() {
    let mut service = ready();
    let old_guards = service.profile_guards();
    let before = service.current_snapshot().clone();
    service.select(Performance, 1);
    service.select(PowerSaver, 2);
    service.take_profile_outcomes();
    for choices in [&[Balanced, Performance][..], &MENU] {
        service.apply_service_event(PowerTransportEvent::ProfileSupportSignal {
            connection_generation: 1,
            source_generation: 1,
            supported: signal_support(&wire_signal(choices)).unwrap(),
        });
    }
    assert_eq!(service.profile_guards()[0], None);
    let after = service.modeled_profiles(Balanced, &MENU);
    assert!(before.semantically_eq(&after));
    assert!(after.sequence > before.sequence);
    assert_ne!(service.profile_guards()[0], old_guards[0]);
    assert_eq!(service.profile_guards()[1..], old_guards[1..]);
    assert!(service.take_profile_outcomes().is_empty());
    service.modeled_confirm_profile(Performance);
    assert_eq!(
        service.take_profile_outcomes(),
        [(control(1), Feedback::Idle)]
    );
    service.request_standalone_profile(PowerSaver, control(2), old_guards[0].unwrap());
    assert_eq!(service.summary().profile_requests, 1);
    assert!(service.take_profile_outcomes().is_empty());
    service.select(PowerSaver, 2);
    assert_eq!(service.summary().profile_requests, 2);
}

#[test]
fn latest_selection_cancels_superseded_feedback_and_never_claims_a_mismatched_confirmation() {
    let mut service = ready();
    service.select(Balanced, 3);
    assert_eq!(service.summary().profile_requests, 0);
    service.select(Performance, 1);
    service.select(PowerSaver, 2);
    service.select(PowerSaver, 2);
    service.select(Balanced, 3);
    service.select(Performance, 1);
    assert_eq!(
        service.take_profile_outcomes(),
        [
            (control(3), Feedback::Idle),
            (control(1), Feedback::Pending),
            (control(2), Feedback::Pending),
            (control(2), Feedback::Idle),
            (control(3), Feedback::Pending),
            (control(3), Feedback::Idle)
        ]
    );
    assert_eq!(service.queued_profile, None);
    service.modeled_confirm_profile(Balanced);
    assert_eq!(service.current_snapshot().profiles.current, Balanced);
    // A successful Set with a different actual result is failed button
    // feedback but not a denied transport request.
    assert_eq!(service.summary().profile_request_failures, 0);
    assert_eq!(
        service.take_profile_outcomes(),
        [(control(1), Feedback::Failed)]
    );
    service.select(Performance, 1);
    service.modeled_result(Performance, false);
    assert_eq!(service.summary().profile_request_failures, 1);
    assert_eq!(
        service.take_profile_outcomes(),
        [
            (control(1), Feedback::Pending),
            (control(1), Feedback::Failed)
        ]
    );
    assert_eq!(service.summary().profile_requests, 2);
    assert_eq!(service.current_snapshot().profiles.current, Balanced);
    assert!(service.pending_profile.is_none() && service.queued_profile.is_none());
}

#[test]
fn queued_choice_requires_the_originating_document_guard_and_fresh_property_read() {
    for retire in [None, Some(1), Some(2)] {
        let mut service = ready();
        service.select(PowerSaver, 1);
        service.select(Performance, 2);
        service.take_profile_outcomes();
        if let Some(serial) = retire {
            service.retire_profile_document(control(serial).document_generation);
        }
        service.modeled_profiles(PowerSaver, &MENU);
        assert_eq!(service.summary().profile_requests, 1);
        assert!(service.take_profile_outcomes().is_empty());
        service.modeled_confirm_profile(PowerSaver);
        let outcomes = service.take_profile_outcomes();
        assert_eq!(
            outcomes.contains(&(control(1), Feedback::Idle)),
            retire != Some(1)
        );
        assert!(
            outcomes
                .iter()
                .all(|(c, _)| Some(c.document_generation.serial) != retire)
        );
        assert_eq!(
            service.summary().profile_requests,
            if retire == Some(2) { 1 } else { 2 }
        );
        if retire == Some(2) {
            service.select(Performance, 3);
        }
        service.modeled_confirm_profile(Performance);
        assert_eq!(service.summary().profile_requests, 2);
        assert_eq!(service.current_snapshot().profiles.current, Performance);
    }
}

#[test]
fn service_incarnation_and_confirmation_failures_cannot_reauthorize_queued_selections() {
    let mut service = ready();
    service.set_modeled_charge(Some(true), Some(47));
    for i in 0..64 {
        let guard = service.profile_guards()[0].unwrap();
        service.select(PowerSaver, 1);
        service.select(Performance, 2);
        service.take_profile_outcomes();
        let connection_generation = service.core.connection_generation;
        let source_generation = service.core.profile_generation.transport;
        match i % 4 {
            0 => {
                service.modeled_profile_loss();
            }
            1 => {
                let mut snapshot = service.core.raw_profiles.clone();
                snapshot.source_generation = source_generation + 1;
                service.apply_service_event(PowerTransportEvent::ProfilesSnapshot {
                    connection_generation,
                    snapshot,
                });
            }
            _ => {
                let mut events = Vec::new();
                let malformed = PropMap::new();
                complete_profile_read(
                    &mut events,
                    connection_generation,
                    source_generation,
                    Some(PowerSaver),
                    (i % 4 == 2).then_some(&malformed),
                );
                for event in events {
                    service.apply_service_event(event);
                }
            }
        }
        service.modeled_profiles(Balanced, &MENU);
        service.request_standalone_profile(PowerSaver, control(1), guard);
        service.apply_service_event(PowerTransportEvent::ProfileRequestResult {
            connection_generation,
            source_generation,
            profile: PowerSaver,
            succeeded: true,
        });
        service.submit_queued_profile();
        assert_eq!(service.summary().profile_requests, i + 1);
        assert_ne!(service.profile_guards()[0], Some(guard));
        assert_eq!(service.current_snapshot().battery.percentage, Some(47));
        assert!(service.pending_profile.is_none() && service.queued_profile.is_none());
        assert!(service.selections.active.is_none() && service.selections.queued.is_none());
        assert!(
            service
                .take_profile_outcomes()
                .iter()
                .all(|(_, state)| *state != Feedback::Idle)
        );
    }
    service.set_subscriber_counts(0, 0);
    assert_eq!(service.profile_guards(), [None; 3]);
    assert_eq!(service.summary().subscribers, 0);
}

#[test]
fn profile_confirmation_before_expiry_releases_exactly_one_waiting_selection() {
    let mut service = ready();
    service.select(Performance, 1);
    service.select(PowerSaver, 2);
    service.take_profile_outcomes();
    service
        .arm_deadline(REQUEST_TIMEOUT, DeadlineMode::RequestTimeout)
        .unwrap();
    let expires = service.deadline.as_ref().unwrap().request_expires.unwrap();
    // Inject the dispatch timestamp; the modeled transport has no socket.
    service.handle_bus_ready_at(expires - std::time::Duration::from_nanos(1));
    assert_eq!(service.summary().request_timeouts, 0);
    assert_eq!(service.summary().profile_requests, 1);
    service.modeled_confirm_profile(Performance);
    assert_eq!(service.summary().profile_requests, 2);
    assert_eq!(service.current_snapshot().profiles.current, Performance);
    assert_eq!(service.pending_profile, Some(PowerSaver));
    assert_eq!(service.queued_profile, None);
    assert_eq!(
        service.take_profile_outcomes(),
        [
            (control(1), Feedback::Idle),
            (control(2), Feedback::Pending)
        ]
    );
    service.modeled_confirm_profile(PowerSaver);
    assert_eq!(service.current_snapshot().profiles.current, PowerSaver);
    assert_eq!(service.summary().profile_requests, 2);
    assert!(service.pending_profile.is_none() && service.queued_profile.is_none());
}

#[test]
fn profile_request_expiry_wins_over_a_ready_bus_at_deadline_and_later() {
    for late in [
        std::time::Duration::ZERO,
        std::time::Duration::from_millis(1),
    ] {
        let mut service = ready();
        service.select(Performance, 1);
        service.select(PowerSaver, 2);
        service
            .arm_deadline(REQUEST_TIMEOUT, DeadlineMode::RequestTimeout)
            .unwrap();
        let expires = service.deadline.as_ref().unwrap().request_expires.unwrap();
        service.handle_bus_ready_at(expires + late);
        assert_eq!(service.summary().request_timeouts, 1);
        assert_eq!(service.summary().profile_requests, 1);
        assert!(!service.current_snapshot().profiles.available);
        assert!(service.pending_profile.is_none() && service.queued_profile.is_none());
        service.core.next_connection_generation();
        service.modeled_profiles(Performance, &MENU);
        service.apply_service_event(PowerTransportEvent::ProfileRequestResult {
            connection_generation: 1,
            source_generation: 1,
            profile: Performance,
            succeeded: true,
        });
        service.submit_queued_profile();
        assert_eq!(service.summary().profile_requests, 1);
        assert_eq!(service.current_snapshot().profiles.current, Performance);
        assert!(service.take_profile_outcomes().is_empty());
        service.select(PowerSaver, 3);
        assert_eq!(service.summary().profile_requests, 2);
        service.modeled_confirm_profile(PowerSaver);
        assert_eq!(service.current_snapshot().profiles.current, PowerSaver);
    }
}

#[test]
fn failed_intervening_refresh_cannot_release_a_set_or_transfer_feedback() {
    let mut service = ready();
    service.select(Performance, 1);
    service.select(PowerSaver, 2);
    let mut events = Vec::new();
    complete_profile_read(&mut events, 1, 1, None, None);
    for event in events {
        service.apply_service_event(event);
    }
    assert_eq!(service.profile_guards(), [None; 3]);
    assert_eq!(service.pending_profile, Some(Performance));
    assert_eq!(service.queued_profile, None);
    service.modeled_profiles(Balanced, &MENU);
    assert!(service.take_profile_outcomes().is_empty());
    service.select(PowerSaver, 3);
    assert_eq!(service.summary().profile_requests, 1);
    service.modeled_complete_profile_for_fanout(Performance);
    service.retire_profile_document(control(3).document_generation);
    service.submit_queued_profile();
    assert_eq!(service.summary().profile_requests, 1);
    assert!(service.take_profile_outcomes().is_empty());
    service.select(PowerSaver, 4);
    service.modeled_result(PowerSaver, false);
    service.modeled_profile_loss();
    service.modeled_profiles(Performance, &MENU);
    // Denial and recovery were consumed in one batch. The new lease
    // must not inherit the previous control's failed or pending status.
    assert!(service.take_profile_outcomes().is_empty());
}
