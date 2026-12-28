//! End-to-end button dispatch using the host's private Wayland peer. The
//! modeled transport records submissions, not merely accepted UI events.
use super::super::standalone::{overlay, session_in};
use super::*;
use htm_runtime::PipeWireAudioTarget::{self, DefaultSink, DefaultSource};

const HTML: &str = r#"<!doctype html><html><head>
<style>body{margin:0}header{display:flex;height:52px}button{width:150px;height:40px}</style></head><body>
<header id="bar" data-htm-surface="panel" data-htm-thickness="52">
<button id="mute" type="button" data-htm-element="action-button"
 data-htm-action="pipewire.audio.toggle_mute" data-htm-target="pipewire.default_sink">Toggle</button>
</header></body></html>"#;

fn start(target: &PipeWireAudioTarget) -> (TestPackage, LayerEventFixture, State, u64) {
    let html = match target {
        DefaultSink => HTML.to_owned(),
        DefaultSource => HTML.replace("default_sink", "default_source"),
        _ => unreachable!(),
    };
    let (fixture, events, mut state) = session_in(TestPackage::new("audio-gesture"), &html, true);
    state.pipewire = PipeWireSource::modeled_audio_defaults();
    events.advertise(&mut state, 41);
    overlay::present(&events, &mut state);
    assert!(state.running && state.failure.is_none());
    let owner = state.output_instances[0].panel_owner();
    state.pointer_focus = Some(owner);
    state.pointer_move(owner, 42., 18.);
    assert!(state.pipewire.modeled_mute_writes().is_empty());
    (fixture, events, state, owner)
}

#[test]
fn identical_device_switch_return_id_reuse_and_transient_loss_cancel_only_the_old_press() {
    for (target, id) in [(DefaultSink, 42), (DefaultSource, 44)] {
        for scenario in ["switch", "return", "reuse", "eligibility"] {
            let (_fixture, _events, mut state, owner) = start(&target);
            state.pointer_button(owner, true);
            match scenario {
                "switch" => state.pipewire.modeled_switch_default(target.clone(), true),
                "return" => {
                    state.pipewire.modeled_switch_default(target.clone(), true);
                    state.pipewire.modeled_switch_default(target.clone(), false);
                }
                "reuse" => state.pipewire.modeled_recycle_default(target.clone()),
                _ => state
                    .pipewire
                    .modeled_mute_eligibility_bounce(target.clone()),
            }
            // No UI fanout between the two observed transitions.
            state.fanout_current_pipewire_snapshot();
            state.pointer_button(owner, false);
            assert_eq!(state.manifest_actions, 0, "{scenario}");
            assert!(state.pipewire.modeled_mute_writes().is_empty());
            state.pointer_button(owner, true);
            state.pointer_button(owner, false);
            assert_eq!(
                state.pipewire.modeled_mute_writes(),
                &[(id + u32::from(scenario == "switch"), true)],
                "{scenario}"
            );
        }
    }
}

#[test]
fn volume_and_other_role_changes_do_not_cancel_an_eligible_press() {
    for (target, other, id) in [
        (DefaultSink, DefaultSource, 42),
        (DefaultSource, DefaultSink, 44),
    ] {
        let (_fixture, _events, mut state, owner) = start(&target);
        state.pointer_button(owner, true);
        state.pipewire.modeled_change_volume(target);
        state.pipewire.modeled_switch_default(other, true);
        state.fanout_current_pipewire_snapshot();
        state.pointer_button(owner, false);
        state.pointer_button(owner, false);
        assert_eq!(state.manifest_actions, 1);
        assert_eq!(state.pipewire.modeled_mute_writes(), &[(id, true)]);
    }
}

// Exercise the same operation on a root control, an inline component and a
// library export in one real card. The label is a reading, not feedback.
fn mixed_card(role: &str) -> (TestPackage, LayerEventFixture, State, usize) {
    let fixture = TestPackage::new("mute-permissions");
    let kit = fixture.0.join("kit");
    std::fs::create_dir(&kit).unwrap();
    std::fs::write(
        kit.join("shell.json"),
        r#"{"version":2,"package":{"kind":"library","id":"test.kit"},
        "components":[{"name":"audio-key","source":"key.html","inputs":[
          {"name":"press","type":"action-reference","required":true}]}]}"#,
    )
    .unwrap();
    std::fs::write(kit.join("key.html"), r#"<template data-htm-component="audio-key">
        <button type="button" data-htm-element="action-button" data-htm-action="input:press">Imported</button>
    </template>"#).unwrap();
    let html = r#"<!doctype html><head>
    <link rel="htm-library" href="kit" data-htm-alias="ui" data-htm-package="test.kit">
    <style>body{margin:0}header,aside{display:flex;gap:8px}aside{width:600px;height:80px}</style>
    <template data-htm-component="local-key">
      <htm-input name="press" type="action-reference" required></htm-input>
      <button type="button" data-htm-element="action-button" data-htm-action="input:press">Inline</button>
    </template>
    </head><body>
    <header id="bar" data-htm-surface="panel">
      <button id="show" type="button" data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="card">Details</button>
    </header>
    <aside id="card" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
      <htm-action name="toggle" source="pipewire.audio.toggle_mute" target="ROLE"></htm-action>
      <button id="direct" type="button" data-htm-element="action-button" data-htm-action="pipewire.audio.toggle_mute" data-htm-target="ROLE">Direct</button>
      <htm-use component="local-key" input-press="action:toggle"></htm-use>
      <htm-use component="ui.audio-key" input-press="action:toggle"></htm-use>
      <span id="reading" data-htm-element="state-text" data-htm-bind="ROLE.mute_state"></span>
      <button id="close" type="button" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
    </aside></body>"#
        .replace("ROLE", role);
    let (fixture, events, mut state) = session_in(fixture, &html, true);
    state.pipewire = PipeWireSource::modeled_audio_defaults();
    events.advertise(&mut state, 41);
    overlay::present(&events, &mut state);
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let panel = state.surface_index_by_owner(bar).unwrap();
    let b = state.surfaces[panel]
        .runtime
        .as_ref()
        .unwrap()
        .element_bounds("show")
        .unwrap();
    state.pointer_focus = Some(bar);
    state.pointer_move(
        bar,
        (b.x + b.width / 2.).into(),
        (b.y + b.height / 2.).into(),
    );
    state.pointer_button(bar, true);
    state.pointer_button(bar, false);
    overlay::present(&events, &mut state);
    let index = state.surface_index_by_owner(card).unwrap();
    assert!(state.surfaces[index].mapped);
    state.clear_pointer_focus();
    state.pointer_focus = Some(card);
    (fixture, events, state, index)
}

#[test]
fn submission_denial_keeps_the_reading_and_host_live_without_retry() {
    for (role, id) in [
        ("pipewire.default_sink", 42),
        ("pipewire.default_source", 44),
    ] {
        let (_fixture, _events, mut state, i) = mixed_card(role);
        let card = state.surfaces[i].owner;
        let control = state.surfaces[i]
            .runtime
            .as_ref()
            .unwrap()
            .element_bounds("direct")
            .unwrap();
        state.pointer_move(card, (control.x + 5.).into(), (control.y + 5.).into());
        state.pipewire.modeled_deny_mutes(true);
        state.pointer_button(card, true);
        state.pointer_button(card, false);
        for seconds in [1, 3, 30] {
            let now = Instant::now() + std::time::Duration::from_secs(seconds);
            assert!(state.pipewire.retry_timeout(now).is_none());
            state.handle_pipewire_deadlines(now);
        }
        assert!(state.running && state.failure.is_none());
        assert!(state.surfaces[i].mapped);
        assert_eq!(
            state.pipewire.snapshot().resources.controls.writes_failed,
            1
        );
        assert!(state.pipewire.modeled_mute_writes().is_empty());
        let doc = state.surfaces[i].runtime.as_ref().unwrap();
        assert_eq!(doc.element_state_token("direct").unwrap(), "failed");
        assert_eq!(doc.element_text("reading").unwrap(), "Unmuted");
        state.pipewire.modeled_deny_mutes(false);
        state.pointer_button(card, true);
        state.pointer_button(card, false);
        assert_eq!(state.pipewire.modeled_mute_writes(), &[(id, true)]);
        assert_eq!(
            state.surfaces[i]
                .runtime
                .as_ref()
                .unwrap()
                .element_text("reading")
                .unwrap(),
            "Unmuted"
        );
        state.pipewire.modeled_confirm_mute(id, true);
        state.fanout_pipewire_results(true);
        let doc = state.surfaces[i].runtime.as_ref().unwrap();
        assert_eq!(doc.element_state_token("direct").unwrap(), "idle");
        assert_eq!(doc.element_text("reading").unwrap(), "Muted");
    }
}

#[test]
fn readable_but_unwritable_defaults_block_direct_inline_and_imported_input_until_a_fresh_gesture() {
    for (role, target, id) in [
        ("pipewire.default_sink", DefaultSink, 42),
        ("pipewire.default_source", DefaultSource, 44),
    ] {
        let (_fixture, _events, mut state, i) = mixed_card(role);
        let card = state.surfaces[i].owner;
        let doc = state.surfaces[i].runtime.as_ref().unwrap();
        let controls: Vec<_> = doc
            .built_in_declarations()
            .into_iter()
            .filter(|d| d.pipewire_target.is_some())
            .map(|d| d.id.html_id.clone())
            .collect();
        assert_eq!(controls.len(), 3);
        for (idx, control) in controls.iter().enumerate() {
            let b = state.surfaces[i]
                .runtime
                .as_ref()
                .unwrap()
                .element_bounds(control)
                .unwrap();
            state.pointer_move(
                card,
                (b.x + b.width / 2.).into(),
                (b.y + b.height / 2.).into(),
            );
            state.pointer_button(card, true);
            state.pipewire.modeled_mute_writable(target.clone(), false);
            state.fanout_pipewire_results(true);
            let doc = state.surfaces[i].runtime.as_ref().unwrap();
            assert_eq!(doc.element_text("reading").unwrap(), "Unmuted");
            assert_eq!(doc.element_state_token(control).unwrap(), "unavailable");
            state.pipewire.modeled_mute_writable(target.clone(), true);
            state.fanout_pipewire_results(true);
            state.pointer_button(card, false);
            assert_eq!(state.pipewire.modeled_mute_writes().len(), idx);
            // Even a previously focused button must lose its keyboard route.
            let doc = state.surfaces[i].runtime.as_mut().unwrap();
            doc.keyboard_blur();
            for _ in 0..=idx {
                doc.keyboard_traverse(false).unwrap();
            }
            doc.keyboard_activate().unwrap();
            assert!(matches!(
                doc.take_routed_action(),
                Some(LiveAction::StandaloneMute { .. })
            ));
            state.pipewire.modeled_mute_writable(target.clone(), false);
            state.fanout_pipewire_results(true);
            let doc = state.surfaces[i].runtime.as_mut().unwrap();
            doc.keyboard_activate().unwrap();
            assert!(doc.take_routed_action().is_none());
            for reverse in [false, true] {
                doc.keyboard_traverse(reverse).unwrap();
                doc.keyboard_activate().unwrap();
                assert!(matches!(
                    doc.take_routed_action(),
                    Some(LiveAction::StandaloneOverlay { target: None, .. })
                ));
            }
            state.pointer_button(card, true);
            state.pointer_button(card, false);
            assert_eq!(state.pipewire.modeled_mute_writes().len(), idx);
            state.pipewire.modeled_mute_writable(target.clone(), true);
            state.fanout_pipewire_results(true);
            state.pointer_button(card, true);
            state.pointer_button(card, false);
            assert_eq!(state.pipewire.modeled_mute_writes().len(), idx + 1);
            assert_eq!(state.pipewire.modeled_mute_writes()[idx], (id, true));
            state.pipewire.modeled_confirm_mute(id, true);
            state.fanout_pipewire_results(true);
            state.pipewire.modeled_mute_writable(target.clone(), false);
            state.fanout_pipewire_results(true);
            assert_eq!(
                state.surfaces[i]
                    .runtime
                    .as_ref()
                    .unwrap()
                    .element_text("reading")
                    .unwrap(),
                "Muted"
            );
            state.pipewire.modeled_confirm_mute(id, false);
            state.pipewire.modeled_mute_writable(target.clone(), true);
            state.fanout_pipewire_results(true);
        }
    }
}
