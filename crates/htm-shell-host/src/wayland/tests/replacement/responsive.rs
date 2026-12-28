//! Scoped breakpoints through configure, inotify replacement and role retirement
//! on private Wayland proxies. No document-level media rule invalidates styles.
use super::super::standalone::session_in;
use super::*;
use std::fs;

const IMPORT: &str =
    r#"<link rel="htm-library" href="kit" data-htm-alias="ui" data-htm-package="test.responsive">"#;
const ENTRY: &str = r#"<!doctype html><head>
  <link rel="stylesheet" href="theme.css">
  <!-- widget -->
</head><body>
<header id="bar" data-htm-surface="panel" data-htm-thickness="64">
  <htm-action name="go" source="overlay.toggle" target="details"></htm-action>
  <htm-use component="ui.mode-key" input-press="action:go"></htm-use>
</header>
<aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
  <htm-action name="go" source="overlay.close"></htm-action>
  <htm-use component="ui.mode-key" input-press="action:go"></htm-use>
</aside></body>"#;
const THEME: &str =
    "body { margin:0 } header,aside { position:relative; height:64px; background:#14243a }";
const KIT: &str = r#"{"version":2,"package":{"kind":"library","id":"test.responsive"},
  "components":[{"name":"mode-key","source":"key.html","styles":["key.css"],
   "inputs":[{"name":"press","type":"action-reference","required":true}]}]}"#;
const KEY: &str = r#"<template data-htm-component="mode-key">
  <button type="button" data-htm-element="action-button" data-htm-action="input:press">Details</button>
</template>"#;
const CSS: &str = r#"
  button { position:absolute; left:184px; top:12px; width:148px; height:40px;
           margin:0; padding:0; border:0; background:#3957c6 }
  @media (max-width:480px) { button { left:16px; width:120px; background:#007662 } }
"#;

fn inline_entry(css: &str) -> String {
    let definition = KEY.replace(
        "<button",
        &format!(
            r#"<htm-input name="press" type="action-reference" required></htm-input>
                    <style>{css}</style><button"#
        ),
    );
    ENTRY
        .replace("<!-- widget -->", &definition)
        .replace("ui.mode-key", "mode-key")
}

fn start(imported: bool) -> (TestPackage, LayerEventFixture, State) {
    let fixture = TestPackage::new("responsive");
    fs::write(fixture.0.join("theme.css"), THEME).unwrap();
    let html = if imported {
        let kit = fixture.0.join("kit");
        fs::create_dir(&kit).unwrap();
        fs::write(kit.join("shell.json"), KIT).unwrap();
        fs::write(kit.join("key.css"), CSS).unwrap();
        fs::write(kit.join("key.html"), KEY).unwrap();
        ENTRY.replace("<!-- widget -->", IMPORT)
    } else {
        inline_entry(CSS)
    };
    let (fixture, events, mut state) = session_in(fixture, &html, true);
    for id in [41, 42] {
        events.advertise(&mut state, id);
    }
    drain(&events, &mut state);
    for i in 0..2 {
        let bar = state.output_instances[i].panel_owner();
        activate(&mut state, bar);
        drain(&events, &mut state);
        assert!(surface(&state, state.output_instances[i].overlay_owner()).mapped);
    }
    (fixture, events, state)
}

fn button(state: &State, owner: u64) -> String {
    live(state, owner)
        .built_in_declarations()
        .into_iter()
        .find(|item| item.action.is_some())
        .unwrap()
        .id
        .html_id
}

fn activate(state: &mut State, owner: u64) {
    let id = button(state, owner);
    let actions = state.manifest_actions;
    click(state, owner, &id);
    assert_eq!(state.manifest_actions, actions + 1);
}

fn configure(events: &LayerEventFixture, state: &mut State, owner: u64, serial: u32, width: u32) {
    let role = surface(state, owner).layer_surface.clone().unwrap();
    let height = if surface(state, owner).panel.is_some() {
        64
    } else {
        480
    };
    events.configure(state, &role, serial, width, height);
    drain(events, state);
}

fn assert_key(state: &mut State, owner: u64, compact: bool) {
    assert!(surface(state, owner).mapped);
    let doc = live(state, owner);
    let rect = doc.element_bounds(&button(state, owner)).unwrap();
    let (x, width, color) = if compact {
        (16., 120., [0, 118, 98, 255])
    } else {
        (184., 148., [57, 87, 198, 255])
    };
    assert_eq!((rect.x, rect.width), (x, width));
    let view = frame(state, owner);
    assert_eq!(pixel(&view, x as usize + 6, 18), color);
    if surface(state, owner).panel.is_some() {
        assert_eq!(view.input_regions, [rect]);
    }
}

#[test]
fn scoped_close_reflows_after_wide_replacement_without_disturbing_the_other_output() {
    for imported in [false, true] {
        let (fixture, events, mut state) = start(imported);
        let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
        // Reinstall at 800px, independently of the original 1px startup.
        // The replacement must not stay on its wide branch when narrowed.
        fs::write(
            fixture.0.join("theme.css"),
            THEME.replace("#14243a", "#123456"),
        )
        .unwrap();
        let next = state.prepare_replacement().unwrap();
        state.commit_replacement(next).unwrap();
        drain(&events, &mut state);
        assert_key(&mut state, card, false);
        let docs = serials(&state);
        let other_frames = surface(&state, other).summary.frames_committed;
        let control = button(&state, card);
        for (serial, width) in [(2, 160), (3, 800), (4, 160)] {
            let frames = surface(&state, card).summary.frames_committed;
            configure(&events, &mut state, card, serial, width);
            assert_eq!(serials(&state), docs);
            assert_eq!(button(&state, card), control);
            assert_key(&mut state, card, width == 160);
            assert_key(&mut state, other, false);
            drain(&events, &mut state);
            assert_eq!(surface(&state, card).summary.frames_committed, frames + 1);
            assert_eq!(
                surface(&state, other).summary.frames_committed,
                other_frames
            );
        }
        activate(&mut state, card);
        drain(&events, &mut state);
        assert!(!surface(&state, card).mapped);
        assert!(surface(&state, other).mapped);
    }
}

#[test]
fn genuinely_hidden_scoped_close_dismisses_only_the_affected_card_and_stays_idle() {
    let (fixture, events, mut state) = start(false);
    let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    let bar = state.output_instances[0].panel_owner();
    let css = CSS.replace("left:16px", "display:none; left:16px");
    fs::write(fixture.0.join("desktop.html"), inline_entry(&css)).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    drain(&events, &mut state);
    assert_key(&mut state, card, false);
    let frames = surface(&state, card).summary.frames_committed;
    // Both boxes fit at 360. Only the new display:none rule can hide Close.
    configure(&events, &mut state, card, 2, 360);
    let closed = surface(&state, card);
    assert!(!closed.mapped && !closed.desired_mapped && closed.surface.is_none());
    assert_key(&mut state, other, false);
    activate(&mut state, other);
    drain(&events, &mut state);
    assert!(!surface(&state, other).mapped);
    assert_eq!(surface(&state, card).summary.frames_committed, frames);
    activate(&mut state, bar);
    drain(&events, &mut state);
    assert_key(&mut state, card, false);
    activate(&mut state, card);
    assert!(!surface(&state, card).mapped);
}

#[test]
fn watched_library_recovery_changes_the_breakpoint_atomically_and_survives_replug() {
    let (fixture, events, mut state) = start(true);
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let bar = state.output_instances[0].panel_owner();
    let [card, other] = [0, 1].map(|i| state.output_instances[i].overlay_owner());
    let key = surface(&state, bar).output_key;
    configure(&events, &mut state, bar, 2, 480);
    configure(&events, &mut state, card, 2, 480);
    assert_key(&mut state, bar, true);
    assert_key(&mut state, card, true);
    let before = serials(&state);
    let old = Arc::downgrade(state.active_manifest().unwrap().snapshot());
    let template = fixture.0.join("kit/key.html");
    let stylesheet = fixture.0.join("kit/key.css");
    fs::write(&stylesheet, CSS.replace("480px", "479px")).unwrap();
    fs::write(&template, KEY.replace("input:press", "input:missing")).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(serials(&state), before);
    assert_key(&mut state, bar, true);
    assert_key(&mut state, card, true);
    assert_key(&mut state, other, false);
    activate(&mut state, card);
    assert!(!surface(&state, card).mapped);
    activate(&mut state, bar);
    configure(&events, &mut state, card, 1, 480);
    assert_key(&mut state, card, true);

    // Repair only the template. Both new stylesheet and template now publish.
    fs::write(&template, KEY.replace("Details", "Toggle")).unwrap();
    drive(&mut watch, &mut state);
    assert_idle(&mut watch);
    drain(&events, &mut state);
    assert_eq!(generation(&state), 2);
    assert!(old.upgrade().is_none());
    assert!(serials(&state).iter().all(|id| !before.contains(id)));
    for owner in [bar, card, other] {
        assert_key(&mut state, owner, false);
    }
    let survivor = live(&state, other).document_identity();
    for (serial, width) in [(3, 479), (4, 480), (5, 479)] {
        configure(&events, &mut state, bar, serial, width);
        assert_key(&mut state, bar, width == 479);
    }
    events.registry_event(
        &mut state,
        wl_registry::Event::GlobalRemove {
            name: key.global_name,
        },
    );
    assert!(state.surface_index_by_owner(bar).is_none());
    assert!(state.surface_index_by_owner(card).is_none());
    let restored = events.advertise(&mut state, key.global_name);
    assert_ne!(restored, key);
    drain(&events, &mut state);
    let pair = state
        .output_instances
        .iter()
        .find(|p| p.key == restored)
        .unwrap();
    let (new_bar, new_card) = (pair.panel_owner(), pair.overlay_owner());
    assert!(!surface(&state, new_card).mapped);
    assert_key(&mut state, new_bar, false);
    configure(&events, &mut state, new_bar, 2, 479);
    assert_key(&mut state, new_bar, true);
    activate(&mut state, new_bar);
    drain(&events, &mut state);
    assert_key(&mut state, new_card, false);
    configure(&events, &mut state, new_card, 2, 160);
    assert_key(&mut state, new_card, true);
    assert_eq!(live(&state, other).document_identity(), survivor);
    assert_key(&mut state, other, false);
}
