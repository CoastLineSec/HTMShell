//! Real watch events and output roles on an isolated Wayland socket.
//! Seed both providers before introducing demand, never open real services.
use super::super::standalone::overlay;
use super::*;
use htm_runtime::StateBindingKey::{
    BatteryPercentage, PipeWireDefaultSinkMuteState, PipeWireDefaultSinkVolume,
};
use std::fs;

const DESKTOP: &str = r#"<!doctype html>
<head>
<style>
  body { margin:0 }
  header { display:flex; height:60px }
  aside { width:300px; height:140px; overflow:hidden; background:navy }
  button { display:block; width:80px; height:32px }
</style>
<template data-htm-component="percent-value">
  <htm-input name="amount" type="state-reference" value-type="number" required></htm-input>
  <data data-htm-element="state-value" data-htm-bind="input.amount" data-htm-format="percent"></data>
</template>
<template data-htm-component="level-wrapper">
  <htm-input name="level" type="state-reference" value-type="number" required></htm-input>
  <htm-use component="percent-value" input-amount="input:level"></htm-use>
</template>
<template data-htm-component="mute-flag">
  <htm-input name="status" type="state-reference" value-type="token" required></htm-input>
  <style>.flag { height:20px }</style>
  <div class="flag" data-htm-element="state-token" data-htm-bind="input.status">Sound</div>
</template>
</head>
<body>
<header id="bar" data-htm-surface="panel" data-htm-thickness="60">
  <htm-state name="charge" source="battery.percentage" value-type="number"></htm-state>
  <htm-state name="speaker" source="pipewire.default_sink.volume"></htm-state>
  <htm-state name="count" source="upower.device_count"></htm-state>
  <htm-state name="unused" source="clock.time"></htm-state>
  <htm-use component="level-wrapper" input-level="state:charge"></htm-use>
  <button id="open-details" type="button" data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="details">Show</button>
</header>
<aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
  <htm-state name="power" source="battery.percentage" value-type="number"></htm-state>
  <htm-state name="speaker" source="pipewire.default_sink.volume"></htm-state>
  <htm-state name="mute" source="pipewire.default_sink.mute_state" value-type="token"></htm-state>
  <htm-use component="level-wrapper" input-level="state:power"></htm-use>
  <htm-use component="level-wrapper" input-level="state:speaker"></htm-use>
  <htm-use component="mute-flag" input-status="state:mute"></htm-use>
  <button id="close-details" type="button" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
</aside>
</body>"#;

fn drain(events: &LayerEventFixture, state: &mut State) {
    // The test peer never attaches a compositor to release our buffers.
    for s in &mut state.surfaces {
        if s.mapped {
            s.pool.release(1);
        }
    }
    overlay::present(events, state);
    for s in &state.surfaces {
        assert!(!s.scheduler.dirty());
        assert!(!s.scheduler.frame_callback_outstanding());
    }
}

fn start() -> (TestPackage, LayerEventFixture, State) {
    let (fixture, events, mut state) = overlay::start();
    state.battery.set_modeled_charge(Some(true), Some(50));
    state.pipewire = PipeWireSource::modeled_default_sink("Studio", 0.5, false);
    fs::write(fixture.0.join("desktop.html"), DESKTOP).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    drain(&events, &mut state);
    let panel = state.output_instances[0].panel_owner();
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    drain(&events, &mut state);
    (fixture, events, state)
}

fn surface(state: &State, owner: u64) -> &ShellSurfaceState {
    &state.surfaces[state.surface_index_by_owner(owner).unwrap()]
}

fn live(state: &State, owner: u64) -> &LiveDocument {
    surface(state, owner).runtime.as_ref().unwrap()
}

fn reader_id(doc: &LiveDocument, key: StateBindingKey) -> String {
    assert_eq!(doc.binding_target_count(key), 1);
    doc.built_in_declarations()
        .into_iter()
        .find(|d| d.binding == Some(key))
        .unwrap()
        .id
        .html_id
}

fn reading(doc: &LiveDocument, key: StateBindingKey) -> String {
    doc.element_text(&reader_id(doc, key)).unwrap()
}

fn speaker(state: &mut State, level: f32, muted: bool) {
    state.pipewire.update_modeled_sink("Studio", level, muted);
    state.fanout_current_pipewire_snapshot();
}

fn charge(state: &mut State, present: Option<bool>, level: Option<u8>) {
    state.battery.set_modeled_charge(present, level);
    state.fanout_battery_snapshot(&state.battery.current_snapshot().clone());
}

#[test]
fn equal_percent_reassignment_switches_providers_and_retires_old_demand() {
    let (fixture, events, mut state) = start();
    let entry = fixture.0.join("desktop.html");
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let bar = state.output_instances[0].panel_owner();
    let open = state.output_instances[0].overlay_owner();
    let closed = state.output_instances[1].overlay_owner();
    let old_panel = live(&state, bar);
    let old_binding = old_panel.live_state_consumer_metadata().pop().unwrap();
    let old_control = old_panel.element_identity("open-details").unwrap();
    assert_eq!(reading(old_panel, BatteryPercentage), "50%");
    assert_eq!(
        reading(live(&state, open), PipeWireDefaultSinkVolume),
        "50%"
    );
    assert_eq!(state.battery.upower_subscriber_count(), 4);
    assert_eq!(state.aggregate_pipewire_demand().unwrap().documents, 2);
    assert!(state.clock.poll_fd().is_none());

    let switched = DESKTOP.replace("state:charge", "state:speaker");
    fs::write(&entry, &switched).unwrap();
    drive(&mut watch, &mut state);
    assert_idle(&mut watch);
    drain(&events, &mut state);
    assert!(surface(&state, open).mapped);
    let panel = live(&state, bar);
    assert!(panel.validate_element_identity(&old_control).is_err());
    let new_binding = panel.live_state_consumer_metadata().pop().unwrap();
    assert_ne!(new_binding.binding_identity, old_binding.binding_identity);
    assert_ne!(new_binding.source_identity, old_binding.source_identity);
    let second = live(&state, state.output_instances[1].panel_owner())
        .live_state_consumer_metadata()
        .pop()
        .unwrap();
    assert!(new_binding.source_identity.is_some());
    assert_eq!(new_binding.source_identity, second.source_identity);
    assert_ne!(new_binding.binding_identity, second.binding_identity);
    assert_ne!(new_binding.assignment_identity, second.assignment_identity);
    assert_eq!(panel.value_binding_target_count(BatteryPercentage), 0);
    assert_eq!(reading(panel, PipeWireDefaultSinkVolume), "50%");
    assert_eq!(state.battery.upower_subscriber_count(), 2);
    let demand = state.aggregate_pipewire_demand().unwrap();
    assert_eq!(demand.documents, 4);
    assert!(demand.audio_state && !demand.audio_writes);

    // The card still uses both sources. Change only the former panel
    // reading; neither panel should even request a frame.
    charge(&mut state, Some(true), Some(0));
    for output in &state.output_instances {
        let panel = output.panel_owner();
        assert_eq!(
            reading(live(&state, panel), PipeWireDefaultSinkVolume),
            "50%"
        );
        assert!(!surface(&state, panel).scheduler.dirty());
        assert_eq!(
            reading(live(&state, output.overlay_owner()), BatteryPercentage),
            "0%"
        );
    }
    assert!(surface(&state, open).scheduler.dirty());
    drain(&events, &mut state);
    for (ratio, muted, text, token) in [(1.25, true, "125%", "muted"), (0., false, "0%", "unmuted")]
    {
        speaker(&mut state, ratio, muted);
        for s in &state.surfaces {
            let doc = s.runtime.as_ref().unwrap();
            assert_eq!(reading(doc, PipeWireDefaultSinkVolume), text);
            if s.kind == SurfaceKind::Overlay {
                assert_eq!(
                    doc.element_state_token(&reader_id(doc, PipeWireDefaultSinkMuteState))
                        .unwrap(),
                    token
                );
                assert_eq!(reading(doc, BatteryPercentage), "0%");
            }
            assert_eq!(s.scheduler.dirty(), s.mapped);
        }
        drain(&events, &mut state);
        speaker(&mut state, ratio, muted);
        assert!(state.surfaces.iter().all(|s| !s.scheduler.dirty()));
    }
    assert_eq!(surface(&state, closed).summary.frames_committed, 0);
    assert_eq!(surface(&state, closed).summary.frame_callbacks, 0);
    assert!(surface(&state, closed).surface.is_none());

    // Keep every grant and forwarding hop, but drop all final consumers.
    let idle = switched.replace(
        r#"<data data-htm-element="state-value" data-htm-bind="input.amount" data-htm-format="percent"></data>"#,
        "<span>Static</span>",
    ).replace(r#" data-htm-element="state-token" data-htm-bind="input.status""#, "");
    fs::write(entry, idle).unwrap();
    drive(&mut watch, &mut state);
    drain(&events, &mut state);
    assert_eq!(state.battery.upower_subscriber_count(), 0);
    assert!(state.aggregate_pipewire_demand().unwrap().is_empty());
    assert_eq!(
        state.pipewire.lifecycle(),
        crate::pipewire::PipeWireLifecycle::Dormant
    );
    assert!(state.clock.poll_fd().is_none());
    for s in &state.surfaces {
        let runtime = s.runtime.as_ref().unwrap();
        assert!(runtime.component_instances().len() >= 2);
        assert!(runtime.live_state_consumer_metadata().is_empty());
    }
}

#[test]
fn incompatible_count_rejects_every_output_and_only_the_assignment_needs_repair() {
    let (fixture, events, mut state) = start();
    let entry = fixture.0.join("desktop.html");
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let old = Arc::clone(state.active_manifest().unwrap().snapshot());
    let ids = serials(&state);
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let original = live(&state, bar).live_state_consumer_metadata();
    let invalid = DESKTOP.replace("state:charge", "state:count");
    fs::write(&entry, &invalid).unwrap();
    let error = state
        .prepare_replacement()
        .err()
        .expect("count is not a percentage")
        .to_string();
    for detail in [
        "htm-state `count`",
        "upower.device_count",
        "level-wrapper",
        "percent-value",
        "format `percent`",
    ] {
        assert!(error.contains(detail), "{error}");
    }
    settle_rejected_edit(&mut watch, &mut state);
    assert!(Arc::ptr_eq(
        &old,
        state.active_manifest().unwrap().snapshot()
    ));
    assert_eq!(serials(&state), ids);
    assert_eq!(state.battery.upower_subscriber_count(), 4);
    assert_eq!(state.aggregate_pipewire_demand().unwrap().documents, 2);
    assert!(surface(&state, card).mapped);

    let stale = state.battery.current_snapshot().clone();
    for (present, value, expected) in [
        (Some(true), None, "—"),
        (None, None, "—"),
        (Some(true), Some(0), "0%"),
        (Some(true), Some(72), "72%"),
    ] {
        charge(&mut state, present, value);
        drain(&events, &mut state);
        for s in &state.surfaces {
            assert_eq!(
                reading(s.runtime.as_ref().unwrap(), BatteryPercentage),
                expected
            );
        }
    }
    let reconnected = live(&state, bar).live_state_consumer_metadata();
    assert_eq!(
        original[0].binding_identity,
        reconnected[0].binding_identity
    );
    assert_eq!(
        original[0].assignment_identity,
        reconnected[0].assignment_identity
    );
    assert_ne!(original[0].source_identity, reconnected[0].source_identity);
    state.fanout_battery_snapshot(&stale);
    assert_eq!(
        live(&state, bar).live_state_consumer_metadata(),
        reconnected
    );
    assert_eq!(reading(live(&state, bar), BatteryPercentage), "72%");
    assert!(!surface(&state, bar).scheduler.dirty());

    // No other edits, and no explicit reload call: drive the actual watcher.
    fs::write(entry, invalid.replace("state:count", "state:speaker")).unwrap();
    drive(&mut watch, &mut state);
    assert_idle(&mut watch);
    drain(&events, &mut state);
    assert!(serials(&state).iter().all(|id| !ids.contains(id)));
    assert_eq!(reading(live(&state, bar), PipeWireDefaultSinkVolume), "50%");
    assert_eq!(reading(live(&state, card), BatteryPercentage), "72%");
    assert!(surface(&state, card).mapped);
}

#[test]
fn scoped_token_style_rechecks_staged_and_live_close_reachability() {
    let (fixture, events, mut state) = start();
    let panel = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let other = state.output_instances[1].overlay_owner();
    let html = DESKTOP.replace(
        ".flag { height:20px }",
        r#".flag { height:20px } .flag[data-htm-state="muted"], .flag:hover { height:200px }"#,
    );
    fs::write(fixture.0.join("desktop.html"), html).unwrap();
    let ids = serials(&state);
    let next = state.prepare_replacement().unwrap();
    // A change between validation and commit makes the *proposed* card unsafe.
    speaker(&mut state, 0.5, true);
    let error = state.commit_replacement(next).unwrap_err().to_string();
    assert!(error.contains("reachable overlay.close"), "{error}");
    assert_eq!(serials(&state), ids);
    assert!(surface(&state, card).mapped);
    speaker(&mut state, 0.5, false);
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    drain(&events, &mut state);

    // With the same stylesheet now live, dismiss just the unsafe native role.
    let instance = live(&state, card).document_identity();
    speaker(&mut state, 0.5, true);
    assert!(surface(&state, card).surface.is_none());
    assert!(!surface(&state, card).scheduler.dirty());
    let frames = surface(&state, card).summary.frames_committed;
    speaker(&mut state, 1.25, false);
    drain(&events, &mut state);
    assert_eq!(surface(&state, card).summary.frames_committed, frames);
    assert_eq!(surface(&state, other).summary.frames_committed, 0);
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    drain(&events, &mut state);
    let doc = live(&state, card);
    assert_eq!(doc.document_identity(), instance);
    assert_eq!(reading(doc, PipeWireDefaultSinkVolume), "125%");
    assert!(surface(&state, card).mapped);
    let flag = doc
        .element_bounds(&reader_id(doc, PipeWireDefaultSinkMuteState))
        .unwrap();
    state.pointer_focus = Some(card);
    state.pointer_move(card, (flag.x + 5.).into(), (flag.y + 5.).into());
    drain(&events, &mut state);
    assert!(surface(&state, card).surface.is_none());
    assert!(state.pointer_focus.is_none());
    assert!(state.running && state.failure.is_none());
}

#[test]
fn token_driven_widget_width_suspends_and_restores_native_panel_input() {
    let (fixture, events, mut state) = start();
    let panel = state.output_instances[1].panel_owner();
    let card = state.output_instances[1].overlay_owner();
    let html = DESKTOP.replace(
        ".flag { height:20px }",
        r#".flag { flex:none; height:20px; width:80px } .flag[data-htm-state="muted"] { width:980px }"#,
    ).replace(
        r#"<htm-use component="level-wrapper" input-level="state:charge">"#,
        r#"<htm-state name="mute" source="pipewire.default_sink.mute_state" value-type="token"></htm-state>
        <htm-use component="mute-flag" input-status="state:mute"></htm-use>
        <htm-use component="level-wrapper" input-level="state:charge">"#,
    );
    fs::write(fixture.0.join("desktop.html"), html).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    drain(&events, &mut state);
    assert_eq!(
        live(&state, panel).token_binding_target_count(PipeWireDefaultSinkMuteState),
        1
    );
    let open = live(&state, panel).element_bounds("open-details").unwrap();
    let click = |state: &mut State| {
        state.pointer_focus = Some(panel);
        state.pointer_move(panel, (open.x + 10.).into(), (open.y + 10.).into());
        state.pointer_button(panel, true);
        state.pointer_button(panel, false);
    };
    speaker(&mut state, 0.5, true);
    drain(&events, &mut state);
    assert!(live(&state, panel).validate_standalone_input().is_err());
    click(&mut state);
    assert!(!surface(&state, card).desired_mapped);
    speaker(&mut state, 0.5, false);
    drain(&events, &mut state);
    assert!(live(&state, panel).validate_standalone_input().is_ok());
    click(&mut state);
    drain(&events, &mut state);
    assert!(surface(&state, card).mapped);
}
