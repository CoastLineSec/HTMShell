use super::*;
use crate::ValidatedManifest;
use std::fs;

#[test]
fn engine_indication_alone_damages_the_existing_owner_without_an_action() {
    use blitz_dom::FocusSource::{Keyboard, Pointer};
    // Exercise the embedder API, not HTMShell's pointer policy: a real
    // pointer press clears keyboard selection rather than focusing a button.
    let mut card = overlay(
        "cue-only",
        "<style>button:focus-visible {background:blue}</style>",
    );
    let id = card.builtins.indexed_node("overlay-action").unwrap().slot;
    for (source, expected) in [
        (Pointer, [0, 255, 0, 255]),
        (Keyboard, [0, 0, 255, 255]),
        (Pointer, [0, 255, 0, 255]),
    ] {
        assert!(card.document.set_focus_to_with_source(id, source));
        card.resolve();
        let image = frame(&mut card);
        assert_eq!(card.document.get_focussed_node_id(), Some(id));
        assert_eq!(pixel(&image, 12), expected);
        let damage = image.damage_estimate;
        assert!(damage.x <= 10. && damage.x + damage.width > 10.);
        assert!(damage.y <= 12. && damage.y + damage.height > 12.);
        assert_eq!(card.keyboard_focus, None);
        assert_eq!(activate(&mut card), None);
    }
}

#[test]
fn follow_up_hover_cannot_hide_and_then_revive_a_keyboard_selection() {
    let mut card = overlay(
        "focus-hover",
        "<style>#overlay-action:focus-visible {width:120px}
         #overlay-action:focus-visible:hover {opacity:0}</style>",
    );
    card.pointer_move(90., 12.).unwrap();
    assert!(card.keyboard_traverse(false).unwrap());
    assert_blurred(&card);
    card.pointer_move(160., 12.).unwrap();
    assert_eq!(activate(&mut card), None);
    assert!(card.keyboard_traverse(false).unwrap());
    assert_eq!(activate(&mut card), Some(LiveAction::ActivateOverlay));
}

#[test]
fn empty_clip_on_control_or_ancestor_clears_selection_but_partial_clip_does_not() {
    let mut card = overlay(
        "focus-inset",
        r#"<style>
          .mask {width:60px;clip-path:inset(0 48px 0 0)}
          @media (max-width:299px) { #edge {clip-path:inset(100%)} }
          @media (max-width:279px) { #edge {clip-path:none} .mask {clip-path:inset(0 0 0 100%)} }
        </style>
        <div class="mask"><button id="edge" data-htm-element="action-button"
            data-htm-action="overlay.close">Close</button></div>"#,
    );
    for width in [299, 279] {
        assert!(card.keyboard_traverse(false).unwrap());
        assert_eq!(activate(&mut card), Some(LiveAction::CloseOverlay));
        card.set_viewport(width, 400).unwrap();
        assert_blurred(&card);
        assert!(card.keyboard_traverse(false).unwrap());
        assert_eq!(activate(&mut card), Some(LiveAction::ActivateOverlay));
        assert!(card.keyboard_blur());
        card.set_viewport(300, 400).unwrap();
        assert_eq!(activate(&mut card), None);
    }
}

fn imported_buttons() -> ValidatedManifest {
    let root = std::env::temp_dir().join(format!("htmshell-focus-library-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let lib = root.join("kit");
    fs::create_dir(&lib).unwrap();
    fs::write(
        lib.join("shell.json"),
        r#"{"version":2,"package":{"id":"org.example.kit","kind":"library"},"components":[
          {"name":"action-row","source":"rows.html","styles":["row.css"],"inputs":[
            {"name":"press","type":"action-reference","required":true},
            {"name":"label","type":"string","required":true}]},
          {"name":"button-face","source":"rows.html","styles":["face.css"],
           "inputs":[{"name":"press","type":"action-reference","required":true}],
           "slots":[{"name":"default","required":true}]}
        ]}"#,
    )
    .unwrap();
    fs::write(
        lib.join("rows.html"),
        r#"<!doctype html>
        <template data-htm-component="action-row">
          <div class="row">
            <htm-use component="button-face" input-press="input:press">
              <span class="mark"></span>
              <span data-htm-element="state-text" data-htm-bind="input.label"></span>
            </htm-use>
          </div>
        </template>
        <template data-htm-component="button-face">
          <button type="button" data-htm-element="action-button" data-htm-action="input:press"><slot></slot></button>
        </template>"#,
    )
    .unwrap();
    fs::write(
        lib.join("row.css"),
        ".row { width:168px; height:32px; background:black }
         .row:focus-within { background:yellow }
         .mark { display:block; width:32px; height:32px; background:aqua }",
    )
    .unwrap();
    fs::write(
        lib.join("face.css"),
        "button { display:flex; align-items:center; justify-content:flex-start;
                  margin:0; padding:0; width:128px; height:32px; box-sizing:border-box;
                  border:0; border-right:16px solid black; border-radius:0; background:black }
         button:focus { background:lime }
         button:focus-visible { border-right-color:blue }
         button:focus-visible .mark { background:red !important }",
    )
    .unwrap();
    let path = root.join("desktop.html");
    fs::write(
        &path,
        r#"<!doctype html><head>
        <link rel="htm-library" href="kit" data-htm-alias="kit" data-htm-package="org.example.kit">
        <style>
          body { margin:0 } aside { width:240px; height:128px }
          section { background:black } section:focus-within { background:magenta }
          section button:focus-visible { background:red !important }
          #legacy { display:block; width:128px; height:32px; border:0; padding:0; background:black }
          #legacy:focus { background:red }
        </style></head><body>
        <header id="bar" data-htm-surface="panel">
          <button id="open" type="button" data-htm-element="action-button"
             data-htm-action="overlay.toggle" data-htm-target="details">Open</button>
        </header>
        <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
          <htm-action name="dismiss" source="overlay.close"></htm-action>
          <section>
            <htm-use component="kit.action-row" input-press="action:dismiss" input-label="A"></htm-use>
            <htm-use component="kit.action-row" input-press="action:dismiss" input-label="B"></htm-use>
          </section>
          <button id="legacy" type="button" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
        </aside></body>"#,
    )
    .unwrap();
    let entry = ValidatedManifest::load_html(&path);
    fs::remove_dir_all(root).unwrap();
    entry.unwrap()
}

fn check_cues(frame: &LiveFrame, selected: Option<usize>) {
    let black = [0, 0, 0, 255];
    let check = |x: usize, y: usize, color: [u8; 4]| {
        let i = (y * frame.buffer_width as usize + x) * 4;
        assert_eq!(
            &frame.premultiplied_rgba[i..i + 4],
            color,
            "({x},{y}), {selected:?}"
        );
    };
    for (row, y) in [16, 48].into_iter().enumerate() {
        let focused = selected == Some(row);
        // Projection stays row-owned; document CSS cannot style the face.
        // Sample the projected mark, :focus fill, :focus-visible border
        // and :focus-within row independently, away from text.
        check(16, y, [0, 255, 255, 255]);
        check(96, y, if focused { [0, 255, 0, 255] } else { black });
        check(120, y, if focused { [0, 0, 255, 255] } else { black });
        check(152, y, if focused { [255, 255, 0, 255] } else { black });
    }
    let group = matches!(selected, Some(0 | 1));
    check(200, 16, if group { [255, 0, 255, 255] } else { black });
    check(
        16,
        80,
        if selected == Some(2) {
            [255, 0, 0, 255]
        } else {
            black
        },
    );
}

#[test]
fn imported_focus_cues_follow_actual_ancestry_but_not_foreign_selectors() {
    let entry = imported_buttons();
    let load = || {
        LiveDocument::load_surface_snapshot(
            entry.snapshot().clone(),
            entry.surface("details").unwrap(),
            LiveDocumentKind::TransientOverlay,
            300,
            400,
        )
        .unwrap()
    };
    let (mut card, mut peer) = (load(), load());
    assert_ne!(card.document_identity(), peer.document_identity());
    let group = card.document.query_selector("section").unwrap().unwrap();
    check_cues(&frame(&mut peer), None);
    check_cues(&frame(&mut card), None);
    let mut controls = Vec::new();
    for (row, label) in ["A", "B", "Close"].into_iter().enumerate() {
        assert!(card.keyboard_traverse(false).unwrap());
        let slot = card.keyboard_focus.unwrap().slot;
        assert_eq!(card.document.get_focussed_node_id(), Some(slot));
        let node = card.document.get_node(slot).unwrap();
        assert!(node.is_focussed());
        assert_eq!(node.text_content().trim(), label);
        assert_eq!(
            card.document.get_node(group).unwrap().contains_focus(),
            row < 2
        );
        check_cues(&frame(&mut card), Some(row));
        assert!(!card.keyboard_activate().unwrap());
        let Some(LiveAction::StandaloneOverlay {
            control,
            target: None,
        }) = card.take_routed_action()
        else {
            panic!("expected a document-local Close");
        };
        assert_eq!(control.document_generation, card.document_identity());
        assert!(!controls.contains(&control));
        controls.push(control);
        assert_blurred(&peer);
        assert_eq!(activate(&mut peer), None);
        let request = LiveRenderRequest::new(300, 400, 120).unwrap();
        assert!(peer.render_pending_for(request, 51, 1).unwrap().is_none());
    }
    assert!(card.keyboard_blur());
    check_cues(&frame(&mut card), None);
}

#[test]
fn partial_clip_keeps_focus_but_total_clip_hidden_or_elision_retire_it() {
    let mut card = overlay(
        "focus-clip",
        r#"<style>
          .line { width:100px; white-space:nowrap; overflow:hidden }
          .line > * { display:inline-block; width:72px; height:24px; vertical-align:top }
          #edge { width:56px }
          @media (min-width:320px) { .line { width:160px } }
          @media (max-width:299px) { .line { width:72px } }
          @media (max-width:279px) { .line { width:160px; visibility:hidden } }
          @media (max-width:259px) { .line { width:100px; visibility:visible; text-overflow:ellipsis } }
        </style>
        <div class="line"><span>Label</span><button id="edge" data-htm-element="action-button"
            data-htm-action="overlay.close">Close</button></div>"#,
    );
    let edge = card.builtins.indexed_node("edge").unwrap();
    for width in [299, 279, 259] {
        card.set_viewport(320, 400).unwrap();
        assert!(card.keyboard_traverse(false).unwrap());
        card.set_viewport(300, 400).unwrap(); // 28px still inside the clip
        assert_eq!(card.keyboard_focus, Some(edge));
        assert_eq!(card.document.get_focussed_node_id(), Some(edge.slot));
        assert_eq!(activate(&mut card), Some(LiveAction::CloseOverlay));
        card.set_viewport(width, 400).unwrap();
        assert_blurred(&card);
        assert!(!card.document.get_node(edge.slot).unwrap().is_focussed());
        assert_eq!(activate(&mut card), None);
        assert!(card.keyboard_traverse(false).unwrap());
        assert_eq!(activate(&mut card), Some(LiveAction::ActivateOverlay));
        assert!(card.keyboard_blur());
        card.set_viewport(300, 400).unwrap();
        assert_blurred(&card);
        assert_eq!(activate(&mut card), None);
    }
    assert!(card.keyboard_traverse(false).unwrap());
    assert_eq!(activate(&mut card), Some(LiveAction::CloseOverlay));
}
