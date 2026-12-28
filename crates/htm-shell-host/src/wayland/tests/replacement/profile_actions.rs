//! Profile selection through normal standalone input, provider and reload paths.
//! Only the transport is replaced. The bus test instead uses a private daemon.
use super::super::standalone::session_in;
use super::*;
use PowerProfile::{Balanced, Performance, PowerSaver};
use std::fs;

mod bus;

const ALL: &[PowerProfile] = &[PowerSaver, Balanced, Performance];
const DESKTOP: &str = r#"<!doctype html>
<head>
<style>
  body { margin:0 }
  header, .row { display:flex; gap:12px }
  header { height:48px; background:#123456 }
  aside { width:450px; height:320px; overflow:hidden; background:#123456 }
  button { width:100px; height:32px; margin:0; padding:0; border:none }
  #card-sound { display:flex; align-items:center; justify-content:flex-start }
</style>
<template data-htm-component="profile-key">
  <htm-input name="choice" type="action-reference" required></htm-input>
  <style>button { width:100px; height:32px; margin:0; padding:0; border:none }</style>
  <button type="button" data-htm-element="action-button" data-htm-action="input:choice"><span>Save</span></button>
</template>
</head><body>
<header id="bar" data-htm-surface="panel" data-htm-thickness="48">
  <htm-action name="low" source="power_profile.set_power_saver"></htm-action>
  <button id="fast" type="button" data-htm-element="action-button" data-htm-action="power_profile.set_performance">Fast</button>
  <button id="normal" type="button" data-htm-element="action-button" data-htm-action="power_profile.set_balanced">Balanced</button>
  <htm-use component="profile-key" input-choice="action:low"></htm-use>
  <button id="sound" type="button" data-htm-element="action-button" data-htm-action="pipewire.audio.toggle_mute" data-htm-target="pipewire.default_sink">Mute</button>
  <button id="open" type="button" data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="details">Details</button>
  <span id="current" data-htm-element="state-text" data-htm-bind="power_profile.current"></span>
</header>
<aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
  <div class="row">
    <button id="performance" type="button" data-htm-element="action-button" data-htm-action="power_profile.set_performance">Fast</button>
    <button id="save" type="button" data-htm-element="action-button" data-htm-action="power_profile.set_power_saver">Save</button>
    <button id="card-sound" type="button" data-htm-element="action-button"
            data-htm-action="pipewire.audio.mute" data-htm-target="pipewire.default_sink">
      <img src="badge.png" alt="">Mute
    </button>
    <span id="reading" data-htm-element="state-text" data-htm-bind="power_profile.current"></span>
  </div>
  <button id="dismiss" type="button" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
</aside></body>"#;

fn start(html: &str, service: PowerService) -> (TestPackage, LayerEventFixture, State) {
    let fixture = TestPackage::new("profiles");
    fs::write(fixture.0.join("badge.png"), BADGE).unwrap();
    let (pkg, events, mut state) = session_in(fixture, html, true);
    state.battery = service;
    state.pipewire = PipeWireSource::modeled_audio_defaults();
    for id in [41, 42] {
        events.advertise(&mut state, id);
    }
    drain(&events, &mut state);
    assert_eq!(state.battery.summary().profile_requests, 0);
    (pkg, events, state)
}

fn advertise(state: &mut State, current: PowerProfile, choices: &[PowerProfile]) {
    let snapshot = state.battery.modeled_profiles(current, choices);
    state.fanout_power_results(Some(snapshot));
}

fn open_both(events: &LayerEventFixture, state: &mut State) -> [u64; 2] {
    for bar in [0, 1].map(|i| state.output_instances[i].panel_owner()) {
        click(state, bar, "open");
    }
    let cards = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    let short = surface(state, cards[0]).layer_surface.clone().unwrap();
    events.configure(state, &short, 1, 800, 160);
    drain(events, state);
    assert!(cards.iter().all(|&id| surface(state, id).mapped));
    cards
}

#[test]
fn button_only_panel_recovers_input_and_tracks_independent_choice_lifetimes() {
    let (start_html, _) = DESKTOP.split_once("<button id=\"sound\"").unwrap();
    let html = format!("{start_html}</header></body>");
    for transition in ["lost", "unsupported", "other"] {
        let (_pkg, events, mut state) = start(&html, PowerService::modeled_power());
        let bar = state.output_instances[0].panel_owner();
        assert_eq!(state.battery.profile_subscriber_count(), 2);
        assert_eq!(state.battery.upower_subscriber_count(), 0);
        assert!(frame(&mut state, bar).input_regions.is_empty());
        advertise(&mut state, Balanced, ALL);
        drain(&events, &mut state);
        assert_eq!(frame(&mut state, bar).input_regions.len(), 3);
        hover(&mut state, bar, "fast");
        state.pointer_button(bar, true);
        match transition {
            "lost" => {
                state.battery.modeled_profile_loss();
            }
            "unsupported" => {
                state
                    .battery
                    .modeled_profiles(Balanced, &[PowerSaver, Balanced]);
            }
            _ => {
                state
                    .battery
                    .modeled_profiles(Balanced, &[Balanced, Performance]);
            }
        }
        // Only one publication, with an identical final profile and support set.
        advertise(&mut state, Balanced, ALL);
        state.pointer_button(bar, false);
        assert_eq!(state.manifest_actions, u64::from(transition == "other"));
        if transition != "other" {
            click(&mut state, bar, "fast");
        }
        assert_eq!(state.battery.summary().profile_requests, 1);
        assert_eq!(
            live(&state, bar).element_state_token("fast").unwrap(),
            "pending"
        );
    }
}

#[test]
fn imported_button_only_panel_recovers_input_and_releases_the_last_profile_subscription() {
    let fixture = TestPackage::new("profile-library");
    let kit = fixture.0.join("kit");
    fs::create_dir(&kit).unwrap();
    fs::write(
        kit.join("shell.json"),
        r#"{"version":2,"package":{"kind":"library","id":"test.kit"},
            "components":[{"name":"profile-key","source":"key.html",
              "inputs":[{"name":"press","type":"action-reference","required":true}]}]}"#,
    )
    .unwrap();
    fs::write(
        kit.join("key.html"),
        r#"<template data-htm-component="profile-key">
          <button type="button" data-htm-element="action-button" data-htm-action="input:press">Save</button>
        </template>"#,
    )
    .unwrap();
    let html = r#"<!doctype html><head>
      <link rel="htm-library" href="kit" data-htm-alias="ui" data-htm-package="test.kit">
      <template data-htm-component="inline-key">
        <htm-input name="press" type="action-reference" required></htm-input>
        <htm-use component="ui.profile-key" input-press="input:press"></htm-use>
      </template>
    </head><body>
      <header id="bar" data-htm-surface="panel">
        <htm-action name="low" source="power_profile.set_power_saver"></htm-action>
        <htm-use component="inline-key" input-press="action:low"></htm-use>
      </header>
      <footer id="static" data-htm-surface="panel" data-htm-edge="bottom">
        <htm-action name="unused" source="power_profile.set_balanced"></htm-action>
        No control
      </footer>
    </body>"#;
    let (_fixture, events, mut state) = session_in(fixture, html, true);
    state.battery = PowerService::modeled_power();
    events.advertise(&mut state, 41);
    drain(&events, &mut state);
    let bar = state
        .surfaces
        .iter()
        .find(|s| s.template_id == "bar")
        .unwrap()
        .owner;
    let ids = serials(&state);
    assert_eq!(state.battery.profile_subscriber_count(), 1);
    assert_eq!(state.battery.upower_subscriber_count(), 0);
    assert!(state.aggregate_pipewire_demand().unwrap().is_empty());
    assert!(frame(&mut state, bar).input_regions.is_empty());
    advertise(&mut state, Balanced, ALL);
    drain(&events, &mut state);
    let regions = frame(&mut state, bar).input_regions;
    assert_eq!(regions.len(), 1);
    let button = &regions[0];
    state.pointer_focus = Some(bar);
    state.pointer_move(
        bar,
        (button.x + button.width / 2.).into(),
        (button.y + button.height / 2.).into(),
    );
    state.pointer_button(bar, true);
    advertise(&mut state, Balanced, &[Balanced, Performance]);
    drain(&events, &mut state);
    assert!(frame(&mut state, bar).input_regions.is_empty());
    advertise(&mut state, Balanced, ALL);
    drain(&events, &mut state);
    assert_eq!(serials(&state), ids);
    assert_eq!(frame(&mut state, bar).input_regions, regions);
    state.pointer_button(bar, false);
    assert_eq!(state.battery.summary().profile_requests, 0);
    state.pointer_button(bar, true);
    state.pointer_button(bar, false);
    assert_eq!(state.battery.summary().profile_requests, 1);
    events.registry_event(&mut state, wl_registry::Event::GlobalRemove { name: 41 });
    assert_eq!(state.battery.profile_subscriber_count(), 0);
    assert!(state.surfaces.is_empty());
}

fn unsafe_style() -> String {
    DESKTOP.replacen(
        "</style>",
        "#performance[data-htm-state=unavailable] { margin-bottom:200px }</style>",
        1,
    )
}

#[test]
fn staging_rechecks_performance_support_before_publishing_either_output() {
    let (pkg, events, mut state) = start(DESKTOP, PowerService::modeled_power());
    advertise(&mut state, Balanced, ALL);
    let cards = open_both(&events, &mut state);
    let ids = serials(&state);
    fs::write(
        pkg.0.join("desktop.html"),
        unsafe_style().replace("#123456", "#ff00ff"),
    )
    .unwrap();
    let next = state.prepare_replacement().unwrap();
    advertise(&mut state, Balanced, &[PowerSaver, Balanced]);
    let err = state.commit_replacement(next).unwrap_err().to_string();
    assert!(err.contains("reachable overlay.close"), "{err}");
    assert_eq!(generation(&state), 1);
    assert_eq!(ids, serials(&state));
    drain(&events, &mut state);
    for bar in [0, 1].map(|i| state.output_instances[i].panel_owner()) {
        assert_eq!(pixel(&frame(&mut state, bar), 780, 35), [18, 52, 86, 255]);
    }
    for card in cards {
        assert!(surface(&state, card).mapped);
        assert_eq!(
            live(&state, card)
                .element_state_token("card-sound")
                .unwrap(),
            "idle"
        );
        click(&mut state, card, "dismiss");
        assert!(!surface(&state, card).mapped);
    }
}

#[test]
fn losing_performance_closes_only_unsafe_overlay_and_reopens_with_latest_reading() {
    let (_pkg, events, mut state) = start(&unsafe_style(), PowerService::modeled_power());
    advertise(&mut state, Balanced, ALL);
    let [short, tall] = open_both(&events, &mut state);
    let check_art = |state: &mut State| {
        let rect = live(state, short).element_bounds("card-sound").unwrap();
        assert_eq!(
            pixel(
                &frame(state, short),
                rect.x as usize + 10,
                rect.y as usize + 16
            ),
            [124, 196, 255, 255]
        );
    };
    check_art(&mut state);
    hover(&mut state, short, "save");
    state.pointer_button(short, true);
    drain(&events, &mut state);
    let before = surface(&state, short).summary.frames_committed;
    advertise(&mut state, Balanced, &[PowerSaver, Balanced]);
    drain(&events, &mut state);
    assert!(surface(&state, short).surface.is_none());
    assert!(surface(&state, tall).mapped);
    assert!(live(&state, tall).element_bounds("dismiss").unwrap().y > 160.);
    advertise(&mut state, PowerSaver, ALL);
    drain(&events, &mut state);
    assert_eq!(surface(&state, short).summary.frames_committed, before);
    assert_eq!(surface(&state, short).pool.stats().total_mapped_bytes, 0);
    let bar = state.output_instances[0].panel_owner();
    click(&mut state, bar, "open");
    drain(&events, &mut state);
    check_art(&mut state);
    let actions = state.manifest_actions;
    hover(&mut state, short, "save");
    state.pointer_button(short, false);
    assert_eq!(state.manifest_actions, actions);
    assert_eq!(
        live(&state, short).element_text("reading").unwrap(),
        "Power saver"
    );
    assert_eq!(state.battery.summary().profile_requests, 0);
}

#[test]
fn invalid_profile_edit_holds_label_and_style_until_repair_and_audio_survives_loss() {
    let (pkg, events, mut state) = start(DESKTOP, PowerService::modeled_power());
    let bars = [0, 1].map(|i| state.output_instances[i].panel_owner());
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let entry = pkg.0.join("desktop.html");
    let before = serials(&state);
    let edited = DESKTOP
        .replace("#123456", "#ff00ff")
        .replace(">Fast<", ">Boost<");
    fs::write(&entry, edited.replace("set_power_saver", "set_custom")).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(before, serials(&state));
    for bar in bars {
        assert_eq!(live(&state, bar).element_text("fast").unwrap(), "Fast");
        assert_eq!(pixel(&frame(&mut state, bar), 780, 35), [18, 52, 86, 255]);
        assert_eq!(frame(&mut state, bar).input_regions.len(), 2);
    }
    let cards = open_both(&events, &mut state);
    click(&mut state, bars[0], "sound");
    assert_eq!(state.pipewire.modeled_mute_writes(), &[(42, true)]);
    state.pipewire.modeled_confirm_mute(42, true);
    state.fanout_pipewire_results(true);
    fs::write(entry, edited).unwrap();
    drive(&mut watch, &mut state);
    assert_idle(&mut watch);
    drain(&events, &mut state);
    assert_eq!(generation(&state), 2);
    for (bar, card) in bars.into_iter().zip(cards) {
        assert_eq!(live(&state, bar).element_text("fast").unwrap(), "Boost");
        assert_eq!(pixel(&frame(&mut state, bar), 780, 35), [255, 0, 255, 255]);
        click(&mut state, card, "dismiss");
        assert!(!surface(&state, card).mapped);
    }
    assert_eq!(state.battery.summary().profile_requests, 0);
}

#[test]
fn confirmation_dismissing_queued_owner_precedes_native_submission() {
    let html = DESKTOP
        .replace("<div class=\"row\">", r#"<span id="mode" data-htm-element="state-token" data-htm-bind="power_profile.current"></span><div class="row">"#)
        .replacen("</style>", "#mode[data-htm-state=performance] ~ #dismiss { margin-top:200px }</style>", 1);
    let (_pkg, events, mut state) = start(&html, PowerService::modeled_power());
    advertise(&mut state, Balanced, ALL);
    let [short, tall] = open_both(&events, &mut state);
    let bar = state.output_instances[1].panel_owner();
    click(&mut state, bar, "fast");
    click(&mut state, short, "save");
    assert_eq!(
        live(&state, short).element_state_token("save").unwrap(),
        "pending"
    );
    let confirmed = state
        .battery
        .modeled_complete_profile_for_fanout(Performance);
    state.fanout_power_results(Some(confirmed));
    drain(&events, &mut state);
    assert!(!surface(&state, short).mapped);
    assert!(surface(&state, tall).mapped);
    assert_eq!(state.battery.summary().profile_requests, 1);
}

#[test]
fn queued_card_selection_retires_on_close_output_loss_or_reload() {
    let (pkg, events, mut state) = start(DESKTOP, PowerService::modeled_power());
    let bar = state.output_instances[0].panel_owner();
    let idle = state.output_instances[0].overlay_owner();
    for cycle in 0..12 {
        let opener = state.output_instances[1].panel_owner();
        let card = state.output_instances[1].overlay_owner();
        advertise(&mut state, Balanced, ALL);
        if !surface(&state, card).mapped {
            click(&mut state, opener, "open");
        }
        drain(&events, &mut state);
        click(&mut state, bar, "fast");
        click(&mut state, card, "save");
        assert_eq!(state.battery.summary().profile_requests, cycle + 1);
        assert_eq!(
            live(&state, card).element_text("reading").unwrap(),
            "Balanced"
        );
        assert_eq!(
            live(&state, card).element_state_token("save").unwrap(),
            "pending"
        );
        match cycle % 3 {
            0 => {
                fs::write(
                    pkg.0.join("desktop.html"),
                    DESKTOP.replace("#123456", &format!("rgb(18,52,{cycle})")),
                )
                .unwrap();
                let next = state.prepare_replacement().unwrap();
                state.commit_replacement(next).unwrap();
            }
            1 => click(&mut state, card, "dismiss"),
            _ => {
                events.registry_event(&mut state, wl_registry::Event::GlobalRemove { name: 42 });
                assert_eq!(state.battery.profile_subscriber_count(), 2);
                events.advertise(&mut state, 42);
                assert_ne!(state.output_instances[1].overlay_owner(), card);
            }
        }
        let confirmed = state.battery.modeled_confirm_profile(Performance);
        state.fanout_power_results(Some(confirmed));
        drain(&events, &mut state);
        assert_eq!(state.battery.summary().profile_requests, cycle + 1);
        assert_eq!(state.battery.profile_subscriber_count(), 4);
        for output in &state.output_instances {
            let doc = live(&state, output.overlay_owner());
            assert_eq!(doc.element_text("reading").unwrap(), "Performance");
            assert_eq!(doc.element_state_token("save").unwrap(), "idle");
            assert_eq!(
                live(&state, output.panel_owner())
                    .element_text("current")
                    .unwrap(),
                "Performance"
            );
        }
        assert_eq!(surface(&state, idle).summary.frames_committed, 0);
    }
    for name in [41, 42] {
        events.registry_event(&mut state, wl_registry::Event::GlobalRemove { name });
    }
    assert!(state.surfaces.is_empty());
    assert_eq!(state.battery.profile_subscriber_count(), 0);
    assert_eq!(state.battery.upower_subscriber_count(), 0);
    assert!(state.battery.take_profile_outcomes().is_empty());
}
