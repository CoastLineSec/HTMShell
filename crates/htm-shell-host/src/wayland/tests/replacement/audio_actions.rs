//! Two output roles on a private Wayland socket and the modeled PipeWire
//! reconciler. The actual desktop and its audio server are not involved.
use super::super::standalone::{overlay, session_in};
use super::*;
use htm_runtime::PipeWireAudioTarget::{DefaultSink, DefaultSource};
use std::fs;

const DESKTOP: &str = r#"<!doctype html>
<head>
<style>
  body { margin:0 }
  header, .row { display:flex; gap:12px }
  header { height:48px; background:#123456 }
  aside { width:360px; height:160px; overflow:hidden; background:#123456 }
  button { width:100px; height:32px; margin:0; padding:0; border:none }
  #card-sound { display:flex; align-items:center; justify-content:flex-start }
  #card-sound img { flex:none; width:20px; height:20px }
</style>
<template data-htm-component="audio-pill">
  <htm-input name="press" type="action-reference" required></htm-input>
  <style>button { width:100px; height:32px; margin:0; padding:0; border:none }</style>
  <button type="button" data-htm-element="action-button" data-htm-action="input:press">Mic</button>
</template>
</head>
<body>
<header id="bar" data-htm-surface="panel" data-htm-thickness="48">
  <htm-action name="mic" source="pipewire.audio.toggle_mute" target="pipewire.default_source"></htm-action>
  <button id="sound" type="button" data-htm-element="action-button" data-htm-action="pipewire.audio.toggle_mute" data-htm-target="pipewire.default_sink">Speaker</button>
  <htm-use component="audio-pill" input-press="action:mic"></htm-use>
  <button id="opener" type="button" data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="details">Details</button>
</header>
<aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
  <htm-action name="mic" source="pipewire.audio.mute" target="pipewire.default_source"></htm-action>
  <div class="row">
    <button id="card-sound" type="button" data-htm-element="action-button"
            data-htm-action="pipewire.audio.mute" data-htm-target="pipewire.default_sink">
      <img src="mark.svg" width="20" height="20" alt="">
      <span id="reading" data-htm-element="state-text" data-htm-bind="pipewire.default_sink.mute_state"></span>
    </button>
    <htm-use component="audio-pill" input-press="action:mic"></htm-use>
  </div>
  <button id="dismiss" type="button" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
</aside>
</body>"#;

fn start(html: &str, writable: bool) -> (TestPackage, LayerEventFixture, State) {
    let fixture = TestPackage::new("audio-actions");
    fs::write(fixture.0.join("mark.svg"), SVG).unwrap();
    let (fixture, events, mut state) = session_in(fixture, html, true);
    state.pipewire = PipeWireSource::modeled_audio_defaults();
    if !writable {
        for role in [DefaultSink, DefaultSource] {
            state.pipewire.modeled_mute_writable(role, false);
        }
    }
    for id in [41, 42] {
        events.advertise(&mut state, id);
    }
    present(&events, &mut state);
    (fixture, events, state)
}

fn present(events: &LayerEventFixture, state: &mut State) {
    drain(events, state);
    assert!(state.pipewire.modeled_mute_writes().is_empty());
}

fn drain(events: &LayerEventFixture, state: &mut State) {
    overlay::present(events, state);
    assert!(state.running && state.failure.is_none());
    for s in &mut state.surfaces {
        // The test socket has no compositor releasing buffers.
        let pool = s.pool.stats();
        for offset in 0..pool.active_buffers {
            s.pool.release(pool.allocations - offset as u64);
        }
        assert!(!s.scheduler.dirty() && !s.scheduler.frame_callback_outstanding());
        assert_eq!(s.summary.frame_callbacks, s.summary.frames_committed);
    }
}

fn surface(state: &State, owner: u64) -> &ShellSurfaceState {
    &state.surfaces[state.surface_index_by_owner(owner).unwrap()]
}

fn live(state: &State, owner: u64) -> &LiveDocument {
    surface(state, owner).runtime.as_ref().unwrap()
}

fn frame(state: &mut State, owner: u64) -> htm_runtime::LiveFrame {
    let index = state.surface_index_by_owner(owner).unwrap();
    assert!(state.surfaces[index].mapped);
    state.surfaces[index]
        .runtime
        .as_mut()
        .unwrap()
        .render()
        .unwrap()
}

fn hover(state: &mut State, owner: u64, id: &str) {
    let r = live(state, owner).element_bounds(id).unwrap();
    state.clear_pointer_focus();
    state.pointer_focus = Some(owner);
    state.pointer_move(owner, (r.x + 10.).into(), (r.y + 10.).into());
}

fn click(state: &mut State, owner: u64, id: &str) {
    hover(state, owner, id);
    state.pointer_button(owner, true);
    state.pointer_button(owner, false);
}

fn sink_writable(state: &mut State, value: bool) {
    state.pipewire.modeled_mute_writable(DefaultSink, value);
    state.fanout_current_pipewire_snapshot();
}

fn assert_speaker_artwork(state: &mut State, card: u64) {
    let b = live(state, card).element_bounds("card-sound").unwrap();
    let rendered = frame(state, card);
    // Left edge of the solid blue field in mark.svg.
    assert_eq!(
        pixel(&rendered, b.x as usize + 3, b.y as usize + 16),
        [124, 156, 255, 255]
    );
}

#[test]
fn audio_only_input_recovers_per_role_without_any_visible_audio_readings() {
    let (before, _) = DESKTOP.split_once("<button id=\"opener\"").unwrap();
    let html = format!("{before}</header></body>");
    let (_fixture, events, mut state) = start(&html, false);
    let demand = state.aggregate_pipewire_demand().unwrap();
    assert!(demand.audio_writes && demand.audio_state && demand.defaults);
    assert_eq!(demand.documents, 2);
    let bars = [0, 1].map(|i| state.output_instances[i].panel_owner());
    for bar in bars {
        assert!(frame(&mut state, bar).input_regions.is_empty());
        assert_eq!(
            live(&state, bar).element_state_token("sound").unwrap(),
            "unavailable"
        );
        click(&mut state, bar, "sound");
    }
    for (role, writable, expected) in [
        (DefaultSource, true, vec![112.]),
        (DefaultSink, true, vec![0., 112.]),
        (DefaultSource, false, vec![0.]),
        (DefaultSink, false, vec![]),
    ] {
        state.pipewire.modeled_mute_writable(role, writable);
        state.fanout_current_pipewire_snapshot();
        present(&events, &mut state);
        for bar in bars {
            let mut regions = frame(&mut state, bar).input_regions;
            regions.sort_by(|a, b| a.x.total_cmp(&b.x));
            assert_eq!(regions.iter().map(|r| r.x).collect::<Vec<_>>(), expected);
            assert!(regions.iter().all(|r| r.width == 100.));
        }
    }
    assert_eq!(state.manifest_actions, 0);
    for name in [41, 42] {
        events.registry_event(&mut state, wl_registry::Event::GlobalRemove { name });
    }
    assert!(state.aggregate_pipewire_demand().unwrap().is_empty());
}

#[test]
fn disconnected_audio_only_startup_recovers_input_without_replacing_the_document() {
    let (before, _) = DESKTOP.split_once("<button id=\"opener\"").unwrap();
    let html = format!("{before}</header></body>");
    let (_fixture, events, mut state) = session_in(TestPackage::new("audio-offline"), &html, true);
    state.pipewire = PipeWireSource::modeled_audio_defaults();
    state.pipewire.modeled_audio_disconnect();
    events.advertise(&mut state, 41);
    present(&events, &mut state);
    let bar = state.output_instances[0].panel_owner();
    let id = live(&state, bar).document_identity();
    assert!(frame(&mut state, bar).input_regions.is_empty());
    click(&mut state, bar, "sound");
    assert_eq!(state.manifest_actions, 0);
    state.pipewire.modeled_audio_reconnect();
    state.fanout_current_pipewire_snapshot();
    present(&events, &mut state);
    assert_eq!(live(&state, bar).document_identity(), id);
    assert_eq!(frame(&mut state, bar).input_regions.len(), 2);
    click(&mut state, bar, "sound");
    assert_eq!(state.pipewire.modeled_mute_writes(), &[(42, true)]);
    state.pipewire.modeled_confirm_mute(42, true);
    state.fanout_pipewire_results(true);
    drain(&events, &mut state);
    assert_eq!(
        live(&state, bar).element_state_token("sound").unwrap(),
        "idle"
    );
}

#[test]
fn authored_disabled_audio_keeps_empty_input_until_compatible_edit_removes_disabled() {
    let (before, _) = DESKTOP.split_once("<button id=\"opener\"").unwrap();
    let html = format!("{before}</header></body>");
    let disabled = html.replace("<button ", "<button disabled ");
    let (fixture, events, mut state) = start(&disabled, true);
    let bars = [0, 1].map(|i| state.output_instances[i].panel_owner());
    for bar in bars {
        assert!(frame(&mut state, bar).input_regions.is_empty());
        click(&mut state, bar, "sound");
    }
    assert_eq!(state.manifest_actions, 0);
    fs::write(fixture.0.join("desktop.html"), html).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    present(&events, &mut state);
    for bar in bars {
        assert_eq!(frame(&mut state, bar).input_regions.len(), 2);
    }
    click(&mut state, bars[1], "sound");
    assert_eq!(state.pipewire.modeled_mute_writes(), &[(42, true)]);
}

#[test]
fn staged_mute_availability_revalidates_close_before_any_output_publishes() {
    let (fixture, events, mut state) = start(DESKTOP, true);
    let bars = [0, 1].map(|i| state.output_instances[i].panel_owner());
    let cards = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    sink_writable(&mut state, false);
    for bar in bars {
        click(&mut state, bar, "opener");
    }
    present(&events, &mut state);
    let entry = fixture.0.join("desktop.html");
    // Only the availability-dependent layout is unsafe: while read-only
    // the speaker takes no extra space. Both audio controls stay in view.
    let html = DESKTOP.replacen(
        "</style>",
        "#card-sound[data-htm-state=idle] { margin-bottom:200px }</style>",
        1,
    );
    fs::write(entry, html).unwrap();
    let ids = serials(&state);
    let staged = state.prepare_replacement().unwrap();
    sink_writable(&mut state, true);
    let error = state.commit_replacement(staged).unwrap_err().to_string();
    assert!(error.contains("reachable overlay.close"), "{error}");
    assert_eq!(serials(&state), ids);
    assert_eq!(generation(&state), 1);
    present(&events, &mut state);
    for (bar, card) in bars.into_iter().zip(cards) {
        assert!(surface(&state, card).mapped);
        assert_eq!(frame(&mut state, bar).input_regions.len(), 3);
        click(&mut state, card, "dismiss");
        assert!(!surface(&state, card).mapped);
        click(&mut state, bar, "opener");
        present(&events, &mut state);
        assert!(surface(&state, card).mapped);
    }
    // The same Boolean must also be projected on initial staging, not
    // just after a provider stamp change.
    assert!(
        state
            .prepare_replacement()
            .err()
            .unwrap()
            .to_string()
            .contains("reachable overlay.close")
    );
}

#[test]
fn live_mute_availability_dismisses_only_the_card_whose_close_becomes_clipped() {
    // The same newly eligible button moves Close below 160px on both
    // outputs. Only the shorter viewport loses its last way to dismiss.
    let html = DESKTOP.replace("height:160px", "height:320px").replacen(
        "</style>",
        "#card-sound[data-htm-state=idle] { margin-bottom:200px }</style>",
        1,
    );
    let (_fixture, events, mut state) = start(&html, true);
    let bars = [0, 1].map(|i| state.output_instances[i].panel_owner());
    let [short, tall] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    sink_writable(&mut state, false);
    let configure_short = |state: &mut State| {
        let role = surface(state, short).layer_surface.clone().unwrap();
        events.configure(state, &role, 1, 800, 160);
    };
    for bar in bars {
        click(&mut state, bar, "opener");
    }
    configure_short(&mut state);
    present(&events, &mut state);
    assert!(surface(&state, short).mapped && surface(&state, tall).mapped);
    assert_speaker_artwork(&mut state, short);
    let before = serials(&state);
    let committed = surface(&state, short).summary.frames_committed;
    sink_writable(&mut state, true);
    present(&events, &mut state);
    assert!(surface(&state, short).surface.is_none());
    assert!(surface(&state, tall).mapped);
    assert!(live(&state, tall).element_bounds("dismiss").unwrap().y > 160.);
    for bar in bars {
        assert_eq!(frame(&mut state, bar).input_regions.len(), 3);
    }
    state.pipewire.modeled_confirm_mute(42, true);
    state.fanout_current_pipewire_snapshot();
    present(&events, &mut state);
    sink_writable(&mut state, false);
    present(&events, &mut state);
    let closed = surface(&state, short);
    assert_eq!(closed.summary.frames_committed, committed);
    assert_eq!(closed.summary.frame_callbacks, committed);
    assert_eq!(closed.pool.stats().total_mapped_bytes, 0);
    assert_eq!(
        live(&state, short).element_text("reading").unwrap(),
        "Muted"
    );
    click(&mut state, bars[0], "opener");
    configure_short(&mut state);
    present(&events, &mut state);
    assert_eq!(serials(&state), before);
    for card in [short, tall] {
        assert!(surface(&state, card).mapped);
        assert_eq!(live(&state, card).element_text("reading").unwrap(), "Muted");
        assert_speaker_artwork(&mut state, card);
        click(&mut state, card, "dismiss");
        assert!(!surface(&state, card).mapped);
    }
    present(&events, &mut state);
}

#[test]
fn reachable_audio_buttons_do_not_rescue_a_css_hidden_overlay_opener() {
    let (fixture, events, mut state) = start(DESKTOP, true);
    let ids = serials(&state);
    let html = DESKTOP.replacen("</style>", "#opener { display:none }</style>", 1);
    fs::write(fixture.0.join("desktop.html"), html).unwrap();
    let error = state.prepare_replacement().err().unwrap().to_string();
    assert!(error.contains("overlay.toggle"), "{error}");
    assert_eq!(serials(&state), ids);
    let bars = [0, 1].map(|i| state.output_instances[i].panel_owner());
    for bar in bars {
        assert_eq!(frame(&mut state, bar).input_regions.len(), 3);
        click(&mut state, bar, "opener");
    }
    present(&events, &mut state);
    assert!(
        state
            .output_instances
            .iter()
            .all(|o| surface(&state, o.overlay_owner()).mapped)
    );
}

#[test]
fn hover_obstructing_only_close_dismisses_one_card_and_retains_its_audio_and_artwork() {
    let html = DESKTOP.replacen(
        "</style>",
        "#card-sound:hover { margin-bottom:200px }</style>",
        1,
    );
    let (_fixture, events, mut state) = start(&html, true);
    let bars = [0, 1].map(|i| state.output_instances[i].panel_owner());
    let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    for bar in bars {
        click(&mut state, bar, "opener");
    }
    present(&events, &mut state);
    assert!(surface(&state, card).mapped && surface(&state, other).mapped);
    assert_speaker_artwork(&mut state, card);
    let document = live(&state, card).document_identity();
    assert_eq!(
        live(&state, card).element_text("reading").unwrap(),
        "Unmuted"
    );
    hover(&mut state, card, "card-sound");
    present(&events, &mut state);
    assert!(surface(&state, card).surface.is_none());
    assert!(state.pointer_focus.is_none());
    assert!(surface(&state, other).mapped);
    let committed = surface(&state, card).summary.frames_committed;
    state.pipewire.update_modeled_sink("Studio", 0.75, true);
    state.fanout_current_pipewire_snapshot();
    present(&events, &mut state);
    assert_eq!(surface(&state, card).summary.frames_committed, committed);
    assert_eq!(
        live(&state, other).element_text("reading").unwrap(),
        "Muted"
    );
    click(&mut state, bars[0], "opener");
    present(&events, &mut state);
    let doc = live(&state, card);
    assert_eq!(doc.document_identity(), document);
    assert_eq!(doc.element_text("reading").unwrap(), "Muted");
    assert_speaker_artwork(&mut state, card);
    click(&mut state, other, "dismiss");
    assert!(!surface(&state, other).mapped);
    assert!(surface(&state, card).mapped);
}

#[test]
fn invalid_audio_authority_blocks_style_everywhere_until_only_the_target_is_repaired() {
    let (fixture, events, mut state) = start(DESKTOP, false);
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    assert_eq!(frame(&mut state, bar).input_regions.len(), 1);
    click(&mut state, bar, "opener");
    present(&events, &mut state);
    let entry = fixture.0.join("desktop.html");
    let invalid = DESKTOP.replace("#123456", "#ff00ff").replacen(
        "pipewire.default_source",
        "pipewire.configured_source",
        1,
    );
    let before = serials(&state);
    fs::write(&entry, &invalid).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(serials(&state), before);
    let verify = |state: &mut State, color: [u8; 4]| {
        assert!(surface(state, card).mapped);
        for s in &mut state.surfaces {
            if s.mapped {
                let rendered = s.runtime.as_mut().unwrap().render().unwrap();
                let (x, y) = if s.kind == SurfaceKind::Panel {
                    (700, 20)
                } else {
                    (300, 125)
                };
                assert_eq!(pixel(&rendered, x, y), color);
            } else {
                assert_eq!(s.summary.frames_committed, 0);
            }
        }
    };
    verify(&mut state, [0x12, 0x34, 0x56, 255]);
    sink_writable(&mut state, true);
    present(&events, &mut state);
    assert_eq!(frame(&mut state, bar).input_regions.len(), 2);
    click(&mut state, card, "dismiss");
    click(&mut state, bar, "opener");
    present(&events, &mut state);
    fs::write(
        entry,
        invalid.replace("pipewire.configured_source", "pipewire.default_source"),
    )
    .unwrap();
    drive(&mut watch, &mut state);
    assert_idle(&mut watch);
    present(&events, &mut state);
    assert!(serials(&state).iter().all(|id| !before.contains(id)));
    assert_eq!(generation(&state), 2);
    assert_eq!(frame(&mut state, bar).input_regions.len(), 2);
    verify(&mut state, [255, 0, 255, 255]);
}

#[test]
fn opposing_intent_from_retired_card_never_survives_reload_close_or_output_loss() {
    let html = DESKTOP.replace(
        "pipewire.audio.mute\" data-htm-target=\"pipewire.default_sink",
        "pipewire.audio.unmute\" data-htm-target=\"pipewire.default_sink",
    );
    let (fixture, events, mut state) = start(&html, true);
    let bar = state.output_instances[0].panel_owner();
    let untouched = state.output_instances[0].overlay_owner();
    let mut sent = Vec::new();
    for cycle in 0..12 {
        let other_bar = state.output_instances[1].panel_owner();
        let card = state.output_instances[1].overlay_owner();
        if !surface(&state, card).mapped {
            click(&mut state, other_bar, "opener");
            drain(&events, &mut state);
        }
        // The first display requests mute. Before confirmation the second
        // queues unmute. Neither button owns the authoritative reading.
        click(&mut state, bar, "sound");
        click(&mut state, card, "card-sound");
        sent.push((42, true));
        assert_eq!(state.pipewire.modeled_mute_writes(), sent);
        assert_eq!(
            live(&state, card).element_text("reading").unwrap(),
            "Unmuted"
        );
        for (owner, id) in [(bar, "sound"), (card, "card-sound")] {
            assert_eq!(
                live(&state, owner).element_state_token(id).unwrap(),
                "pending"
            );
        }
        let retired =
            Arc::downgrade(live(&state, card).component_action_consumers()[0].action_reference());
        match cycle % 3 {
            0 => {
                let snapshot = Arc::downgrade(state.active_manifest().unwrap().snapshot());
                let css = html.replace("#123456", &format!("rgb(18,52,{cycle})"));
                fs::write(fixture.0.join("desktop.html"), css).unwrap();
                let next = state.prepare_replacement().unwrap();
                state.commit_replacement(next).unwrap();
                assert!(snapshot.upgrade().is_none());
                assert!(retired.upgrade().is_none());
                assert_eq!(
                    live(&state, bar).element_state_token("sound").unwrap(),
                    "idle"
                );
                assert!(state.pipewire.retry_timeout(Instant::now()).is_none());
            }
            1 => {
                click(&mut state, card, "dismiss");
                assert!(!surface(&state, card).mapped);
                assert_eq!(surface(&state, card).pool.stats().total_mapped_bytes, 0);
                assert!(retired.upgrade().is_some()); // retained, not an active requester
            }
            _ => {
                events.registry_event(&mut state, wl_registry::Event::GlobalRemove { name: 42 });
                assert!(retired.upgrade().is_none());
                assert_eq!(state.aggregate_pipewire_demand().unwrap().documents, 2);
                events.advertise(&mut state, 42);
                assert_ne!(state.output_instances[1].overlay_owner(), card);
            }
        }
        // A late confirmation updates all live readings. The opposite write
        // must not be sent, including when another output still owns 'mute'.
        state.pipewire.modeled_confirm_mute(42, true);
        state.fanout_pipewire_results(true);
        drain(&events, &mut state);
        assert_eq!(state.pipewire.modeled_mute_writes(), sent);
        assert!(state.pipewire.retry_timeout(Instant::now()).is_none());
        assert_eq!(state.aggregate_pipewire_demand().unwrap().documents, 4);
        for output in &state.output_instances {
            let doc = live(&state, output.overlay_owner());
            assert_eq!(doc.element_text("reading").unwrap(), "Muted");
            assert_eq!(doc.element_state_token("card-sound").unwrap(), "idle");
            assert_eq!(
                live(&state, output.panel_owner())
                    .element_state_token("sound")
                    .unwrap(),
                "idle"
            );
        }
        assert!(
            state
                .surfaces
                .iter()
                .all(|s| s.pool.stats().retired_buffers == 0)
        );
        assert_eq!(surface(&state, untouched).summary.frames_committed, 0);
        state.pipewire.modeled_confirm_mute(42, false);
        state.fanout_pipewire_results(true);
        drain(&events, &mut state);
    }
    assert_eq!(generation(&state), 5);
    assert_eq!(state.pipewire.modeled_mute_writes(), sent);
    for name in [41, 42] {
        events.registry_event(&mut state, wl_registry::Event::GlobalRemove { name });
    }
    assert!(state.surfaces.is_empty());
    assert!(state.aggregate_pipewire_demand().unwrap().is_empty());
    assert!(state.pipewire.retry_timeout(Instant::now()).is_none());
}
