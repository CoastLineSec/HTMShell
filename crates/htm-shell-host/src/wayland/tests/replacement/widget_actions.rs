//! Exercise the whole standalone path on two private Wayland outputs. The
//! imported button receives three independent capabilities named "control"
//! and a reading. No device, desktop or real service is involved.
use super::super::keyboard::{ENTER, Keys, TAB};
use super::super::standalone::{overlay, session_in};
use super::*;
use htm_runtime::StateBindingKey::{PipeWireDefaultSinkMuteState, PipeWireDefaultSinkVolume};
use std::fs;

const DESKTOP: &str = r#"<!doctype html>
<head>
<link rel="htm-library" href="kit" data-htm-alias="ui" data-htm-package="test.kit">
<style>
  body { margin:0 }
  header { display:flex; gap:12px; height:60px; background:#123456 }
  aside { width:300px; height:140px; overflow:hidden; background:#123456 }
</style>
<template data-htm-component="sound-chip">
  <htm-input name="press" type="action-reference" required></htm-input>
  <htm-input name="art" type="resource-reference" resource-types="svg" required></htm-input>
  <htm-input name="mute" type="state-reference" value-type="token" required></htm-input>
  <htm-input name="level" type="state-reference" value-type="number" required></htm-input>
  <htm-use component="ui.button-face" input-press="input:press" input-icon="input:art"
           input-status="input:mute" input-value="input:level"></htm-use>
</template>
</head>
<body>
<header id="bar" data-htm-surface="panel" data-htm-thickness="60">
  <htm-action name="control" source="overlay.toggle" target="details"></htm-action>
  <htm-resource name="control" src="mark.svg"></htm-resource>
  <htm-state name="control" source="pipewire.default_sink.mute_state" value-type="token"></htm-state>
  <htm-state name="volume" source="pipewire.default_sink.volume"></htm-state>
  <htm-use component="sound-chip" input-press="action:control" input-art="resource:control"
           input-mute="state:control" input-level="state:volume"></htm-use>
  <htm-use component="sound-chip" input-press="action:control" input-art="resource:control"
           input-mute="state:control" input-level="state:volume"></htm-use>
</header>
<aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
  <htm-action name="control" source="overlay.close"></htm-action>
  <htm-resource name="control" src="mark.svg"></htm-resource>
  <htm-state name="control" source="pipewire.default_sink.mute_state" value-type="token"></htm-state>
  <htm-state name="volume" source="pipewire.default_sink.volume"></htm-state>
  <htm-use component="sound-chip" input-press="action:control" input-art="resource:control"
           input-mute="state:control" input-level="state:volume"></htm-use>
</aside>
</body>"#;

const KIT: &str = r#"{"version":2,"package":{"kind":"library","id":"test.kit"},
 "components":[{"name":"button-face","source":"face.html","styles":["face.css"],"inputs":[
   {"name":"press","type":"action-reference","required":true},
   {"name":"icon","type":"resource-reference","resourceTypes":["svg"],"required":true},
   {"name":"status","type":"state-reference","valueType":"token","required":true},
   {"name":"value","type":"state-reference","valueType":"number","required":true}
 ]}]}"#;

const FACE: &str = r#"<template data-htm-component="button-face">
  <div class="flag" data-htm-element="state-token" data-htm-bind="input.status"></div>
  <button type="button" data-htm-element="action-button" data-htm-action="input:press">
    <img src="input:icon" width="20" height="20" alt="">
    <data data-htm-element="state-value" data-htm-bind="input.value" data-htm-format="percent"></data>
  </button>
</template>"#;

const CSS: &str = r#"
.flag { flex:none; height:12px; width:8px }
button { flex:none; display:flex; align-items:center; justify-content:flex-start;
         width:100px; height:32px; border:0; padding:0; margin:0; background:white }
img { width:20px; height:20px }
"#;

fn start() -> (TestPackage, LayerEventFixture, State) {
    start_with(DESKTOP)
}

fn start_with(html: &str) -> (TestPackage, LayerEventFixture, State) {
    let fixture = TestPackage::new("widget-actions");
    let kit = fixture.0.join("kit");
    fs::create_dir(&kit).unwrap();
    fs::write(kit.join("shell.json"), KIT).unwrap();
    fs::write(kit.join("face.html"), FACE).unwrap();
    fs::write(kit.join("face.css"), CSS).unwrap();
    fs::write(fixture.0.join("mark.svg"), SVG).unwrap();
    let (fixture, events, mut state) = session_in(fixture, html, true);
    state.pipewire = PipeWireSource::modeled_default_sink("Studio", 0.5, false);
    for id in [41, 42] {
        events.advertise(&mut state, id);
    }
    present(&events, &mut state);
    assert_eq!(state.manifest_actions, 0);
    (fixture, events, state)
}

fn present(events: &LayerEventFixture, state: &mut State) {
    overlay::present(events, state);
    assert!(state.running && state.failure.is_none());
    for s in &mut state.surfaces {
        // No compositor sends wl_buffer.release on the private socket.
        // Reopening a card or rescaling allocates a fresh range of IDs.
        let pool = s.pool.stats();
        for offset in 0..pool.active_buffers {
            s.pool.release(pool.allocations - offset as u64);
        }
        assert!(s.pool.all_released());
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

// Never rely on registration order or private component ID spelling.
fn button(state: &State, owner: u64, index: usize) -> (f64, f64) {
    let doc = live(state, owner);
    let mut buttons: Vec<_> = doc
        .built_in_declarations()
        .into_iter()
        .filter(|d| d.action.is_some())
        .map(|d| doc.element_bounds(&d.id.html_id).unwrap())
        .collect();
    buttons.sort_by(|a, b| a.x.total_cmp(&b.x));
    let rect = &buttons[index];
    (rect.x.into(), (rect.y + rect.height / 2.).into())
}

fn move_to(state: &mut State, owner: u64, x: f64, y: f64) {
    if state.pointer_focus != Some(owner) {
        state.clear_pointer_focus();
        state.pointer_focus = Some(owner);
    }
    state.pointer_move(owner, x, y);
}

fn press(state: &mut State, owner: u64, index: usize) {
    let (x, y) = button(state, owner, index);
    move_to(state, owner, x + 10., y); // artwork
    state.pointer_button(owner, true);
}

fn click(state: &mut State, owner: u64, index: usize) {
    let before = state.manifest_actions;
    press(state, owner, index);
    let (x, y) = button(state, owner, index);
    move_to(state, owner, x + 27., y); // child percentage
    state.pointer_button(owner, false);
    state.pointer_button(owner, false);
    assert_eq!(state.manifest_actions, before + 1);
}

fn speaker(state: &mut State, volume: f32, muted: bool) {
    state.pipewire.update_modeled_sink("Studio", volume, muted);
    state.fanout_current_pipewire_snapshot();
}

#[test]
fn shared_grant_does_not_share_a_press_across_instances_outputs_or_replug() {
    let (_fixture, events, mut state) = start();
    let [first, second] = [0, 1].map(|i| state.output_instances[i].panel_owner());
    let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    let mut bindings = std::collections::HashSet::new();
    for s in &state.surfaces {
        let doc = live(&state, s.owner);
        let is_panel = s.kind == SurfaceKind::Panel;
        assert_eq!(
            doc.component_action_consumers().len(),
            if is_panel { 2 } else { 1 }
        );
        for button in doc.component_action_consumers() {
            assert!(bindings.insert(button.binding_id()));
            let action = button.action_reference();
            assert_eq!(action.forwarding_provenance().len(), 1);
            assert_eq!(action.authorization().owner().surface_id(), s.template_id);
            assert_eq!(action.target().as_str(), is_panel.then_some("details"));
        }
    }
    let (x, y) = button(&state, first, 1);
    for release in [x + 10., x - 5.] {
        // second button and the gap
        press(&mut state, first, 0);
        move_to(&mut state, first, release, y);
        state.pointer_button(first, false);
    }
    press(&mut state, first, 0);
    state.clear_pointer_focus();
    state.pointer_button(first, false);
    assert_eq!(state.manifest_actions, 0);
    click(&mut state, first, 1);
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    assert!(!surface(&state, other).mapped);
    click(&mut state, second, 0);
    present(&events, &mut state);
    assert!(surface(&state, other).mapped);
    press(&mut state, other, 0);
    events.registry_event(&mut state, wl_registry::Event::GlobalRemove { name: 42 });
    assert!(state.pointer_focus.is_none());
    assert_eq!(state.aggregate_pipewire_demand().unwrap().documents, 2);
    events.advertise(&mut state, 42);
    present(&events, &mut state);
    let new_bar = state.output_instances[1].panel_owner();
    let new_card = state.output_instances[1].overlay_owner();
    assert_ne!(other, new_card);
    assert!(!surface(&state, new_card).desired_mapped);
    click(&mut state, new_bar, 0);
    present(&events, &mut state);
    state.pointer_button(other, false);
    state.pointer_button(new_card, false);
    assert!(surface(&state, new_card).mapped);
    click(&mut state, new_card, 0);
    assert!(!surface(&state, new_card).desired_mapped);
    assert!(surface(&state, card).mapped);
    assert_eq!(state.manifest_actions, 4);
}

#[test]
#[ignore = "requires sendmsg on an isolated Unix socket pair; no compositor"]
fn repeat_widget_clicks_reloads_and_close_at_fractional_scale_retire_all_old_bindings() {
    let (fixture, mut events, mut state) = start();
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let untouched = state.output_instances[1].overlay_owner();
    let scale = surface(&state, bar).fractional_scale.clone().unwrap();
    events.preferred_scale(&mut state, &scale, 150);
    present(&events, &mut state);
    assert_eq!(surface(&state, bar).summary.buffer_width, 1000);

    for n in 0..24 {
        click(&mut state, bar, n % 2);
        let scale = surface(&state, card).fractional_scale.clone().unwrap();
        events.preferred_scale(&mut state, &scale, 150);
        present(&events, &mut state);
        assert_eq!(surface(&state, card).summary.buffer_width, 1000);
        let old = Arc::downgrade(state.active_manifest().unwrap().snapshot());
        let action =
            Arc::downgrade(live(&state, card).component_action_consumers()[0].action_reference());
        let css = format!("{CSS} button {{ background:rgb({n},32,48) }}");
        fs::write(fixture.0.join("kit/face.css"), css).unwrap();
        let next = state.prepare_replacement().unwrap();
        state.commit_replacement(next).unwrap();
        present(&events, &mut state);
        assert!(old.upgrade().is_none());
        assert!(action.upgrade().is_none());
        assert!(surface(&state, card).mapped);
        click(&mut state, card, 0);
        present(&events, &mut state);
        assert!(surface(&state, card).surface.is_none());
        assert_eq!(surface(&state, card).pool.stats().total_mapped_bytes, 0);
        assert_eq!(surface(&state, untouched).summary.frames_committed, 0);
        let demand = state.aggregate_pipewire_demand().unwrap();
        assert_eq!(demand.documents, 4);
        assert!(demand.audio_state && !demand.audio_writes);
        assert!(state.clock.poll_fd().is_none());
        for s in &state.surfaces {
            let live = s.runtime.as_ref().unwrap();
            assert_eq!(
                live.component_action_consumers().len(),
                if s.kind == SurfaceKind::Panel { 2 } else { 1 }
            );
            assert_eq!(s.pool.stats().retired_buffers, 0);
        }
        // Flush to the private peer so the host does not back up.
        assert!(!events.requests().is_empty());
    }
    assert_eq!(state.manifest_actions, 48);
    assert_eq!(generation(&state), 25);
    for name in [41, 42] {
        events.registry_event(&mut state, wl_registry::Event::GlobalRemove { name });
    }
    assert!(state.surfaces.is_empty());
    assert!(state.aggregate_pipewire_demand().unwrap().is_empty());
}

fn assert_theme(state: &mut State, color: [u8; 4]) {
    for s in &mut state.surfaces {
        if s.mapped {
            let frame = s.runtime.as_mut().unwrap().render().unwrap();
            let (x, y) = if s.kind == SurfaceKind::Panel {
                (780, 10)
            } else {
                (250, 120)
            };
            assert_eq!(pixel(&frame, x, y), color);
        }
    }
}

fn assert_volume(doc: &LiveDocument, expected: &str) {
    let reading = doc
        .built_in_declarations()
        .into_iter()
        .find(|d| d.binding == Some(PipeWireDefaultSinkVolume))
        .unwrap();
    assert_eq!(doc.element_text(&reading.id.html_id).unwrap(), expected);
}

fn assert_icon(state: &mut State, owner: u64, color: [u8; 4]) {
    let (x, y) = button(state, owner, 0);
    let index = state.surface_index_by_owner(owner).unwrap();
    let frame = state.surfaces[index]
        .runtime
        .as_mut()
        .unwrap()
        .render()
        .unwrap();
    // Inside mark.svg's solid blue (or recolored) field, left of the T.
    assert_eq!(pixel(&frame, x as usize + 3, y as usize), color);
}

#[test]
fn full_control_budget_replicates_and_disabled_secondary_widgets_stay_click_through() {
    let disabled = r#"<template data-htm-component="disabled-pill">
      <htm-input name="press" type="action-reference" required></htm-input>
      <button disabled type="button" data-htm-element="action-button"
              data-htm-action="input:press">Details</button></template>"#;
    let instance = r#"<htm-use component="disabled-pill" input-press="action:show"></htm-use>"#;
    // The existing two openers and one Close leave room for 61 buttons.
    let footer = format!(
        r#"<footer id="secondary" data-htm-surface="panel" data-htm-edge="bottom">
        <htm-action name="show" source="overlay.toggle" target="details"></htm-action>
        {}</footer>"#,
        instance.repeat(61)
    );
    let html = DESKTOP
        .replace("</head>", &format!("{disabled}</head>"))
        .replace("</body>", &format!("{footer}</body>"));
    let (fixture, events, mut state) = start_with(&html);
    let entry = fixture.0.join("desktop.html");
    fs::write(&entry, html.replace(">Details<", ">Show<")).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    present(&events, &mut state);
    assert_eq!(state.output_instances.len(), 2);
    for output in &state.output_instances {
        let mut count = 0;
        for s in state
            .surfaces
            .iter_mut()
            .filter(|s| s.output_key == output.key)
        {
            let doc = s.runtime.as_mut().unwrap();
            count += doc.component_action_consumers().len();
            if s.template_id == "secondary" {
                assert!(doc.render().unwrap().input_regions.is_empty());
            }
        }
        assert_eq!(count, 64);
    }
    let ids = serials(&state);
    fs::write(
        entry,
        html.replace("</footer>", &format!("{instance}</footer>")),
    )
    .unwrap();
    let Err(error) = state.prepare_replacement() else {
        panic!("accepted 65 controls")
    };
    assert!(error.to_string().contains("64"), "{error}");
    assert_eq!(serials(&state), ids);
    assert_eq!(state.manifest_actions, 0);
}

#[test]
fn text_overflow_imported_buttons_recover_the_latest_reading_without_reusing_a_press() {
    use htm_runtime::StateBindingKey::PipeWireDefaultSinkDescription;
    const FIRST: &str = "Studio speakers digital output A";
    const SECOND: &str = "Studio speakers digital output B";
    let html = r#"<!doctype html><head>
      <link rel="htm-library" href="kit" data-htm-alias="ui" data-htm-package="test.kit">
      <style>
        body { margin:0 } header { display:flex; gap:12px }
        aside { width:240px; height:140px }
        .wide { --button-width:420px }
      </style></head><body>
      <header id="bar" data-htm-surface="panel" data-htm-thickness="60">
        <htm-action name="go" source="overlay.toggle" target="details"></htm-action>
        <htm-state name="device" source="pipewire.default_sink.description"></htm-state>
        <htm-use component="ui.device-chip" input-label="state:device" input-press="action:go"></htm-use>
        <div class="wide"><htm-use component="ui.device-chip" input-label="state:device" input-press="action:go"></htm-use></div>
      </header>
      <aside id="details" data-htm-surface="overlay">
        <htm-action name="go" source="overlay.close"></htm-action>
        <htm-state name="device" source="pipewire.default_sink.description"></htm-state>
        <htm-use component="ui.device-chip" input-label="state:device" input-press="action:go"></htm-use>
      </aside></body>"#;
    let fixture = TestPackage::new("text-overflow");
    let kit = fixture.0.join("kit");
    fs::create_dir(&kit).unwrap();
    fs::write(
        kit.join("shell.json"),
        r#"{"version":2,"package":{"kind":"library","id":"test.kit"},
      "components":[{"name":"device-chip","source":"face.html","styles":["face.css"],"inputs":[
        {"name":"press","type":"action-reference","required":true},
        {"name":"label","type":"state-reference","valueType":"string","required":true}]}]}"#,
    )
    .unwrap();
    fs::write(
        kit.join("face.html"),
        r#"<template data-htm-component="device-chip">
      <button type="button" data-htm-element="action-button" data-htm-action="input:press">
        <span data-htm-element="state-text" data-htm-bind="input.label"></span>
      </button></template>"#,
    )
    .unwrap();
    let css = "button { display:block; width:var(--button-width,112px); height:32px; padding:0; border:0; margin:0 }
               span { display:block; font:16px sans-serif; white-space:nowrap; overflow:hidden; text-overflow:ellipsis }";
    fs::write(kit.join("face.css"), css).unwrap();
    let (fixture, events, mut state) = session_in(fixture, html, true);
    state.pipewire = PipeWireSource::modeled_default_sink(FIRST, 0.5, false);
    for id in [41, 42] {
        events.advertise(&mut state, id);
    }
    present(&events, &mut state);
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let other = state.output_instances[1].overlay_owner();
    let check = |state: &State, expected: &str| {
        for (owner, count) in [(bar, 2), (card, 1), (other, 1)] {
            let doc = live(state, owner);
            assert_eq!(
                doc.text_binding_target_count(PipeWireDefaultSinkDescription),
                count
            );
            for label in doc
                .built_in_declarations()
                .into_iter()
                .filter(|d| d.binding == Some(PipeWireDefaultSinkDescription))
            {
                assert_eq!(doc.element_text(&label.id.html_id).unwrap(), expected);
            }
        }
        assert_eq!(surface(state, other).summary.frames_committed, 0);
    };
    check(&state, FIRST);
    assert_eq!(button(&state, bar, 1).0, 124.);
    click(&mut state, bar, 1);
    present(&events, &mut state);
    click(&mut state, card, 0);
    present(&events, &mut state);
    let closed = surface(&state, card).summary.frames_committed;
    state.pipewire.modeled_audio_disconnect();
    state.fanout_current_pipewire_snapshot();
    present(&events, &mut state);
    check(&state, "—");
    state.pipewire.modeled_audio_reconnect();
    state.pipewire.update_modeled_sink(SECOND, 0.5, false);
    state.fanout_current_pipewire_snapshot();
    present(&events, &mut state);
    check(&state, SECOND);

    let before = serials(&state);
    let path = fixture.0.join("desktop.html");
    fs::write(&path, html.replacen("action:go", "action:invalid", 1)).unwrap();
    fs::write(kit.join("face.css"), css.replace("112px", "180px")).unwrap();
    assert!(state.prepare_replacement().is_err());
    assert_eq!(serials(&state), before);
    assert_eq!(button(&state, bar, 1).0, 124.);
    press(&mut state, bar, 0);
    fs::write(path, html).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    state.pointer_button(bar, false);
    present(&events, &mut state);
    assert_eq!(state.manifest_actions, 2);
    assert_eq!(button(&state, bar, 1).0, 192.);
    assert_eq!(surface(&state, card).summary.frames_committed, closed);
    click(&mut state, bar, 0);
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    check(&state, SECOND);
}

#[test]
fn imported_button_edit_retires_press_even_when_release_hits_the_same_artwork() {
    let (fixture, events, mut state) = start();
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    assert_icon(&mut state, bar, [124, 156, 255, 255]);
    press(&mut state, bar, 0);
    let old = live(&state, bar).document_identity();
    fs::write(
        fixture.0.join("kit/face.html"),
        FACE.replace("</button>", "Go</button>"),
    )
    .unwrap();
    fs::write(
        fixture.0.join("mark.svg"),
        SVG.replace("#7c9cff", "#18a04c"),
    )
    .unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    present(&events, &mut state);
    assert_ne!(live(&state, bar).document_identity(), old);
    assert_icon(&mut state, bar, [24, 160, 76, 255]);
    let (x, y) = button(&state, bar, 0);
    move_to(&mut state, bar, x + 10., y);
    state.pointer_button(bar, false);
    assert_eq!(state.manifest_actions, 0);
    assert!(!surface(&state, card).desired_mapped);
    click(&mut state, bar, 0);
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
}

#[test]
fn widget_dispatch_rejects_wrong_output_target_and_retired_generation() {
    let (fixture, events, mut state) = start();
    let first = state.output_instances[0].panel_owner();
    let second = state.output_instances[1].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let own = state.surface_index_by_owner(first).unwrap();
    let other = state.surface_index_by_owner(second).unwrap();
    let (x, y) = button(&state, first, 0);
    let doc = state.surfaces[own].runtime.as_mut().unwrap();
    doc.pointer_move(x + 10., y).unwrap();
    doc.pointer_primary(true).unwrap();
    doc.pointer_primary(false).unwrap();
    let routed = doc.take_routed_action().unwrap();
    let LiveAction::StandaloneOverlay { control, target } = &routed else {
        panic!("widget must carry a validated route");
    };
    assert_eq!(target.as_deref(), Some("details"));
    let forged = LiveAction::StandaloneOverlay {
        control: control.clone(),
        target: Some("not-details".into()),
    };
    state.dispatch_action(other, routed.clone(), None);
    state.dispatch_action(own, forged, None);
    assert_eq!(state.manifest_actions, 0);
    assert!(state.running && state.failure.is_none());

    fs::write(
        fixture.0.join("desktop.html"),
        DESKTOP.replace("#123456", "#abcdef"),
    )
    .unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    present(&events, &mut state);
    state.dispatch_action(own, routed, None);
    assert_eq!(state.manifest_actions, 0);
    assert!(!surface(&state, card).desired_mapped);
    click(&mut state, first, 0);
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
}

#[test]
fn rejected_authority_blocks_css_on_both_outputs_and_repair_retires_pressed_binding() {
    let (fixture, events, mut state) = start();
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let entry = fixture.0.join("desktop.html");
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let closed = state.output_instances[1].overlay_owner();
    click(&mut state, bar, 0);
    present(&events, &mut state);
    let before = serials(&state);
    let binding = live(&state, bar).component_action_consumers()[0]
        .binding_id()
        .to_owned();
    let invalid =
        DESKTOP
            .replace("#123456", "#ff00ff")
            .replacen("action:control", "action:typo", 1);
    fs::write(&entry, &invalid).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(serials(&state), before);
    assert_theme(&mut state, [0x12, 0x34, 0x56, 255]);
    speaker(&mut state, 0.82, false);
    present(&events, &mut state);
    assert_volume(live(&state, card), "82%");
    assert_volume(live(&state, closed), "82%");
    assert!(surface(&state, card).mapped);

    press(&mut state, card, 0);
    fs::write(entry, invalid.replace("action:typo", "action:control")).unwrap();
    drive(&mut watch, &mut state);
    assert_idle(&mut watch);
    assert_eq!(generation(&state), 2);
    assert!(serials(&state).iter().all(|id| !before.contains(id)));
    assert_ne!(
        live(&state, bar).component_action_consumers()[0].binding_id(),
        binding
    );
    state.pointer_button(card, false);
    present(&events, &mut state);
    state.pointer_button(card, false);
    assert_eq!(state.manifest_actions, 1);
    assert!(surface(&state, card).mapped);
    assert_theme(&mut state, [255, 0, 255, 255]);
    assert_volume(live(&state, card), "82%");
    assert_eq!(surface(&state, closed).summary.frames_committed, 0);
    click(&mut state, card, 0);
    assert!(!surface(&state, card).mapped);
}

#[test]
fn widget_only_close_lost_to_hover_dismisses_only_that_output_without_readings() {
    let html = include_str!("../../../../../../examples/widget-actions/minimal.html")
        .replace("aside {", "aside { --hover-events:none;")
        .replace(
            "button:hover {",
            "button:hover { pointer-events:var(--hover-events,auto);",
        );
    let (_fixture, events, mut state) = session_in(TestPackage::new("widget-hover"), &html, true);
    for id in [41, 42] {
        events.advertise(&mut state, id);
    }
    present(&events, &mut state);
    let bars = [0, 1].map(|i| state.output_instances[i].panel_owner());
    let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    for bar in bars {
        click(&mut state, bar, 0);
        present(&events, &mut state);
    }
    assert!(surface(&state, card).mapped && surface(&state, other).mapped);
    assert_eq!(live(&state, card).measurements().binding_count, 0);
    let (x, y) = button(&state, card, 0);
    move_to(&mut state, card, x + 10., y);
    present(&events, &mut state);
    assert!(surface(&state, card).surface.is_none());
    assert!(!surface(&state, card).presentation_failed);
    assert!(surface(&state, other).mapped);
    assert_eq!(state.manifest_actions, 2);
}

// When muted on the narrow card, Close has 28px inside the clip. Switching
// from clip to ellipsis removes its *whole* atomic box, not its layout bounds.
const ATOMIC: &str = r#"<!doctype html><head><style>
  body { margin:0 }
  header { height:60px; background:#123456 }
  aside { width:300px; height:140px; background:#123456 }
  .line { width:160px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis }
  @media (max-width:480px) { .line { width:100px } }
  .line > * { display:inline-block; vertical-align:top; height:32px }
  #flag { width:32px }
  #flag[data-htm-state=muted] { width:72px }
  button { border:0; margin:0; padding:0; width:56px; height:32px; background:red }
  </style></head><body>
  <header id="bar" data-htm-surface="panel" data-htm-thickness="60">
    <button type="button" id="open" data-htm-element="action-button"
      data-htm-action="overlay.toggle" data-htm-target="details">Details</button>
  </header>
  <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
    <div class="line"><div id="flag" data-htm-element="state-token"
      data-htm-bind="pipewire.default_sink.mute_state"></div><button id="close" type="button"
      data-htm-element="action-button" data-htm-action="overlay.close">Close</button></div>
    <data id="level" data-htm-element="state-value" data-htm-bind="pipewire.default_sink.volume"
      data-htm-format="percent"></data>
  </aside></body>"#;

fn open_atomic_cards(events: &LayerEventFixture, state: &mut State) -> [u64; 2] {
    let cards = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    for bar in [0, 1].map(|i| state.output_instances[i].panel_owner()) {
        click(state, bar, 0);
    }
    let role = surface(state, cards[1]).layer_surface.clone().unwrap();
    events.configure(state, &role, 1, 480, 480);
    present(events, state);
    assert!(cards.iter().all(|&id| surface(state, id).mapped));
    cards
}

#[test]
fn focused_close_cannot_lend_its_eligibility_to_an_unfocused_replacement() {
    // Only a focused card can fit the whole Close after mute. The old card
    // is focused; a replacement must start unselected, even on the same seat.
    let html = ATOMIC.replace(
        "</style>",
        ".line:focus-within #flag { width:32px } #close:focus-visible { background:lime }</style>",
    );
    let (fixture, events, mut state) = start_with(&html);
    let cards = open_atomic_cards(&events, &mut state);
    let narrow = cards[1];
    let index = state.surface_index_by_owner(narrow).unwrap();
    let path = fixture.0.join("desktop.html");
    let ids = serials(&state);
    let mut k = Keys::bind(fixture, events, state);
    k.enter(index, &[]);
    k.tap(TAB);
    present(&k.events, &mut k.state);
    let proposed = html.replace("#123456", "#ff00ff");
    fs::write(&path, &proposed).unwrap();
    let next = k.state.prepare_replacement().unwrap();
    speaker(&mut k.state, 0.5, true);
    let error = k.state.commit_replacement(next).unwrap_err().to_string();
    assert!(error.contains("reachable overlay.close"), "{error}");
    assert_eq!(serials(&k.state), ids);
    assert_eq!(generation(&k.state), 1);
    present(&k.events, &mut k.state);
    assert_theme(&mut k.state, [0x12, 0x34, 0x56, 255]);
    assert_eq!(button(&k.state, narrow, 0).0, 32.);
    assert_eq!(pixel(&frame(&mut k.state, narrow), 34, 2), [0, 255, 0, 255]);
    assert_eq!(button(&k.state, cards[0], 0).0, 72.);
    k.tap(ENTER);
    assert!(!surface(&k.state, narrow).mapped);
    assert!(surface(&k.state, cards[0]).mapped);

    fs::write(path, proposed.replace("width:100px", "width:128px")).unwrap();
    let next = k.state.prepare_replacement().unwrap();
    k.state.commit_replacement(next).unwrap();
    present(&k.events, &mut k.state);
    assert_eq!(generation(&k.state), 2);
    assert!(serials(&k.state).iter().all(|id| !ids.contains(id)));
    assert_theme(&mut k.state, [255, 0, 255, 255]);
    assert_eq!(k.state.manifest_actions, 3);
}

#[test]
fn focus_within_suppressing_the_only_close_dismisses_just_its_output() {
    // With both cards the same width and reading, only the focused card
    // loses its sole Close. Blurring it during reconciliation must not hide
    // that loss from the host or trigger a corrective frame loop.
    let html = ATOMIC.replace("#flag[data-", ".line:focus-within #flag[data-");
    let (fixture, events, mut state) = start_with(&html);
    let [other, card] = open_atomic_cards(&events, &mut state);
    let role = surface(&state, other).layer_surface.clone().unwrap();
    events.configure(&mut state, &role, 2, 480, 480);
    present(&events, &mut state);
    let index = state.surface_index_by_owner(card).unwrap();
    let bar = state.output_instances[1].panel_owner();
    let mut k = Keys::bind(fixture, events, state);
    k.enter(index, &[ENTER]);
    k.tap(TAB);
    present(&k.events, &mut k.state);
    let frames = surface(&k.state, card).summary.frames_committed;
    speaker(&mut k.state, 0.5, true);
    present(&k.events, &mut k.state);
    assert!(surface(&k.state, card).surface.is_none());
    assert!(surface(&k.state, other).mapped);
    k.tap(ENTER); // Stale repeat/release after unmapping.
    click(&mut k.state, other, 0);
    assert!(!surface(&k.state, other).mapped);
    speaker(&mut k.state, 0.75, false);
    present(&k.events, &mut k.state);
    assert_eq!(surface(&k.state, card).summary.frames_committed, frames);
    click(&mut k.state, bar, 0);
    let role = surface(&k.state, card).layer_surface.clone().unwrap();
    k.events.configure(&mut k.state, &role, 1, 480, 480);
    present(&k.events, &mut k.state);
    assert_volume(live(&k.state, card), "75%");
    k.tap(TAB);
    k.tap(ENTER); // New native role, no seat enter yet.
    k.enter(index, &[]);
    k.tap(ENTER); // No inherited selection either.
    assert_eq!(k.state.manifest_actions, 4);
    assert!(surface(&k.state, card).mapped);
    k.tap(TAB);
    k.tap(ENTER);
    assert_eq!(k.state.manifest_actions, 5);
    assert!(surface(&k.state, card).surface.is_none());
    present(&k.events, &mut k.state);
}

#[test]
fn self_hiding_keyboard_focus_cannot_strand_the_retained_card() {
    let html = include_str!("../../../../../../examples/widget-actions/minimal.html")
        .replace("button:focus {", "button:focus-visible { display:none;");
    let (fixture, events, mut state) = session_in(TestPackage::new("focus-hide"), &html, true);
    events.advertise(&mut state, 41);
    present(&events, &mut state);
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let index = state.surface_index_by_owner(card).unwrap();
    click(&mut state, bar, 0);
    present(&events, &mut state);
    let frames = surface(&state, card).summary.frames_committed;
    let mut k = Keys::bind(fixture, events, state);
    k.enter(index, &[]);
    k.tap(TAB); // :focus-visible removes the sole Close itself.
    present(&k.events, &mut k.state);
    assert!(surface(&k.state, card).surface.is_none());
    assert_eq!(surface(&k.state, card).summary.frames_committed, frames);
    // No provider, resize, or pointer event on the card to repair a stale
    // display:none. The very first reopened frame must have a working Close.
    click(&mut k.state, bar, 0);
    present(&k.events, &mut k.state);
    assert!(surface(&k.state, card).mapped);
    assert_eq!(surface(&k.state, card).summary.frames_committed, frames + 1);
    k.enter(index, &[]);
    k.tap(ENTER);
    assert_eq!(k.state.manifest_actions, 2);
    click(&mut k.state, card, 0);
    assert_eq!(k.state.manifest_actions, 3);
    assert!(surface(&k.state, card).surface.is_none());
}

#[test]
fn ellipsis_suppressing_a_staged_close_rejects_both_outputs_until_repaired() {
    let (fixture, events, mut state) =
        start_with(&ATOMIC.replace("text-overflow:ellipsis", "text-overflow:clip"));
    let cards = open_atomic_cards(&events, &mut state);
    let ids = serials(&state);
    let entry = fixture.0.join("desktop.html");
    let proposed = ATOMIC.replace("#123456", "#ff00ff");
    fs::write(&entry, &proposed).unwrap();
    let next = state.prepare_replacement().unwrap();
    speaker(&mut state, 0.5, true);
    let error = state.commit_replacement(next).unwrap_err().to_string();
    assert!(error.contains("reachable overlay.close"), "{error}");
    assert_eq!(serials(&state), ids);
    assert_eq!(generation(&state), 1);
    present(&events, &mut state);
    assert_theme(&mut state, [0x12, 0x34, 0x56, 255]);
    // In particular the old narrow card's clipped 28px must still work.
    for card in cards {
        assert_eq!(button(&state, card, 0).0, 72.);
        assert_eq!(pixel(&frame(&mut state, card), 74, 2), [255, 0, 0, 255]);
        click(&mut state, card, 0);
        assert!(!surface(&state, card).mapped);
    }
    open_atomic_cards(&events, &mut state);
    assert_eq!(state.manifest_actions, 6);
    assert_eq!(serials(&state), ids);
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    fs::write(entry, proposed.replace("width:100px", "width:128px")).unwrap();
    drive(&mut watch, &mut state);
    assert_idle(&mut watch);
    present(&events, &mut state);
    assert_eq!(generation(&state), 2);
    assert!(serials(&state).iter().all(|id| !ids.contains(id)));
    assert!(cards.iter().all(|&id| surface(&state, id).mapped));
    assert_theme(&mut state, [255, 0, 255, 255]);
    for card in cards {
        click(&mut state, card, 0);
    }
    assert_eq!(state.manifest_actions, 8);
}

#[test]
fn ellipsis_suppressing_a_live_close_retires_only_its_own_card_and_press() {
    let (_fixture, events, mut state) = start_with(ATOMIC);
    let [wide, narrow] = open_atomic_cards(&events, &mut state);
    let ids = serials(&state);
    let frames = surface(&state, narrow).summary.frames_committed;
    let role_generation = surface(&state, narrow).role_generation;
    press(&mut state, narrow, 0);
    speaker(&mut state, 0.5, true);
    present(&events, &mut state);
    assert!(surface(&state, narrow).surface.is_none());
    assert!(surface(&state, wide).mapped);
    assert!(state.pointer_focus.is_none());
    assert_eq!(button(&state, narrow, 0).0, 72.);
    assert_eq!(button(&state, wide, 0).0, 72.);
    state.pointer_button(wide, false);
    assert_eq!(state.manifest_actions, 2);
    click(&mut state, wide, 0);
    assert!(!surface(&state, wide).mapped);
    for (volume, muted) in [(0.25, true), (0.75, false)] {
        speaker(&mut state, volume, muted);
        present(&events, &mut state);
        let closed = surface(&state, narrow);
        assert_eq!(closed.summary.frames_committed, frames);
        assert_eq!(closed.pool.stats().total_mapped_bytes, 0);
    }
    let bar = state.output_instances[1].panel_owner();
    click(&mut state, bar, 0);
    let role = surface(&state, narrow).layer_surface.clone().unwrap();
    events.configure(&mut state, &role, 1, 480, 480);
    present(&events, &mut state);
    assert_eq!(serials(&state), ids);
    assert!(surface(&state, narrow).role_generation > role_generation);
    assert_eq!(surface(&state, narrow).summary.frames_committed, frames + 1);
    assert_volume(live(&state, narrow), "75%");
    let (x, y) = button(&state, narrow, 0);
    move_to(&mut state, narrow, x + 10., y);
    state.pointer_button(narrow, false);
    assert_eq!(state.manifest_actions, 4);
    assert!(surface(&state, narrow).mapped);
    click(&mut state, narrow, 0);
    assert_eq!(state.manifest_actions, 5);
    assert!(!surface(&state, narrow).mapped);
    present(&events, &mut state);
}

#[test]
fn imported_widget_close_is_rechecked_at_commit_on_live_readings_and_on_hover() {
    let (fixture, events, mut state) = start();
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let other = state.output_instances[1].overlay_owner();
    click(&mut state, bar, 0);
    present(&events, &mut state);
    let ids = serials(&state);
    let style = format!("{CSS} .flag[data-htm-state=muted], .flag:hover {{ height:200px }}");
    fs::write(fixture.0.join("kit/face.css"), style).unwrap();
    let next = state.prepare_replacement().unwrap();
    speaker(&mut state, 0.5, true);
    let error = state.commit_replacement(next).unwrap_err().to_string();
    assert!(error.contains("reachable overlay.close"), "{error}");
    assert_eq!(serials(&state), ids);
    assert!(surface(&state, card).mapped);
    // The rejected generation must not block the old Close or its opener.
    present(&events, &mut state);
    click(&mut state, card, 0);
    assert!(!surface(&state, card).mapped);
    click(&mut state, bar, 0);
    present(&events, &mut state);
    assert_eq!(serials(&state), ids);
    assert!(surface(&state, card).mapped);
    assert_eq!(state.manifest_actions, 3);
    speaker(&mut state, 0.5, false);
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    present(&events, &mut state);

    let doc = live(&state, card).document_identity();
    press(&mut state, card, 0);
    speaker(&mut state, 0.5, true);
    assert!(surface(&state, card).surface.is_none());
    assert!(state.pointer_focus.is_none());
    let frames = surface(&state, card).summary.frames_committed;
    speaker(&mut state, 1.25, false);
    present(&events, &mut state);
    assert_eq!(surface(&state, card).summary.frames_committed, frames);
    assert_eq!(surface(&state, other).summary.frames_committed, 0);
    click(&mut state, bar, 1);
    present(&events, &mut state);
    let (x, y) = button(&state, card, 0);
    move_to(&mut state, card, x + 10., y);
    state.pointer_button(card, false);
    assert_eq!(state.manifest_actions, 4);
    assert!(surface(&state, card).mapped);
    assert_eq!(live(&state, card).document_identity(), doc);
    assert_volume(live(&state, card), "125%");
    assert_icon(&mut state, card, [124, 156, 255, 255]);
    let flag = live(&state, card)
        .built_in_declarations()
        .into_iter()
        .find(|d| d.binding == Some(PipeWireDefaultSinkMuteState))
        .unwrap();
    let bounds = live(&state, card).element_bounds(&flag.id.html_id).unwrap();
    move_to(
        &mut state,
        card,
        (bounds.x + 3.).into(),
        (bounds.y + 3.).into(),
    );
    present(&events, &mut state);
    assert!(surface(&state, card).surface.is_none());
    assert!(state.pointer_focus.is_none());
}

#[test]
fn token_driven_imported_widget_width_suspends_both_openers_and_cancels_capture() {
    let (fixture, events, mut state) = start();
    let bar = state.output_instances[1].panel_owner();
    let card = state.output_instances[1].overlay_owner();
    let css = format!("{CSS} .flag[data-htm-state=muted] {{ width:980px }}");
    fs::write(fixture.0.join("kit/face.css"), css).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    present(&events, &mut state);
    let (x, y) = button(&state, bar, 0);
    press(&mut state, bar, 0);
    speaker(&mut state, 0.5, true);
    present(&events, &mut state);
    assert!(live(&state, bar).validate_standalone_input().is_err());
    assert!(live(&state, bar).pointer_position().is_none());
    move_to(&mut state, bar, x + 10., y);
    state.pointer_button(bar, true);
    speaker(&mut state, 0.5, false);
    present(&events, &mut state);
    assert!(live(&state, bar).validate_standalone_input().is_ok());
    move_to(&mut state, bar, x + 10., y);
    state.pointer_button(bar, false);
    assert_eq!(state.manifest_actions, 0);
    assert!(!surface(&state, card).desired_mapped);
    click(&mut state, bar, 0);
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
}

#[test]
fn losing_only_the_pressed_widget_cancels_capture_even_if_it_returns_before_release() {
    let html = DESKTOP.replace(
        "</header>",
        r#"<button type="button" id="more" data-htm-element="action-button"
             data-htm-action="overlay.toggle" data-htm-target="details">More</button></header>"#,
    );
    let (fixture, events, mut state) = start_with(&html);
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let css = format!("{CSS} .flag[data-htm-state=muted] + button {{ pointer-events:none }}");
    fs::write(fixture.0.join("kit/face.css"), css).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    present(&events, &mut state);

    press(&mut state, bar, 0);
    speaker(&mut state, 0.5, true);
    present(&events, &mut state);
    // The direct opener remains available. A whole-panel mask check alone
    // would miss that the captured widget lost its eligibility in between.
    assert!(live(&state, bar).validate_standalone_input().is_ok());
    let index = state.surface_index_by_owner(bar).unwrap();
    let masks = |s: &mut State| {
        s.surfaces[index]
            .runtime
            .as_mut()
            .unwrap()
            .render()
            .unwrap()
            .input_regions
            .len()
    };
    assert_eq!(masks(&mut state), 1);
    speaker(&mut state, 0.5, false);
    present(&events, &mut state);
    assert_eq!(masks(&mut state), 3);
    let (x, y) = button(&state, bar, 0);
    move_to(&mut state, bar, x + 10., y);
    state.pointer_button(bar, false);
    assert_eq!(state.manifest_actions, 0);
    assert!(!surface(&state, card).desired_mapped);

    // By contrast an ordinary reading change must not consume a valid press.
    press(&mut state, bar, 0);
    speaker(&mut state, 0.6, false);
    state.pointer_button(bar, false);
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    click(&mut state, bar, 2);
    assert!(!surface(&state, card).desired_mapped);
    assert_eq!(state.manifest_actions, 2);
}
