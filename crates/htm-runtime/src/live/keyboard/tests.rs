use super::*;
use crate::{
    ItemBindingKey, LiveAction, LiveFrame, LiveRenderRequest, PackageSnapshotLoader,
    PipeWireAudioTarget, RepeatItemSnapshot, RepeatSource, RepeatSourceSnapshot, StateBindingKey,
};
use std::path::Path;

mod focus;

fn overlay(name: &str, extra: &str) -> LiveDocument {
    let root =
        std::env::temp_dir().join(format!("htmshell-keyboard-{name}-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("overlay.html"), format!(
        r#"<!doctype html><style>
            html,body,button{{margin:0;padding:0;border:0}}
            button{{display:block;width:60px;height:24px;background:red}}
            button:focus{{background:lime}}
        </style><main id="overlay-card">
          {extra}
          <button id="overlay-action" data-htm-element="action-button" data-htm-action="overlay.activate"></button>
          <button id="overlay-close" data-htm-element="action-button" data-htm-action="overlay.close"></button>
          <span id="overlay-status" data-htm-element="state-text" data-htm-bind="overlay.status"></span>
        </main>"#
    )).unwrap();
    let live =
        LiveDocument::load_surface(&root, LiveDocumentKind::TransientOverlay, 300, 400).unwrap();
    std::fs::remove_file(root.join("overlay.html")).unwrap();
    std::fs::remove_dir(root).unwrap();
    live
}

fn activate(live: &mut LiveDocument) -> Option<LiveAction> {
    assert!(!live.keyboard_activate().unwrap());
    let action = live.take_action();
    assert_eq!(live.take_action(), None);
    action
}

fn assert_blurred(live: &LiveDocument) {
    assert_eq!(live.keyboard_focus, None);
    // Blitz routes unfocused events to the root element.
    assert_eq!(
        live.document.get_focussed_node_id(),
        live.document.try_root_element().map(|root| root.id)
    );
}

fn frame(live: &mut LiveDocument) -> LiveFrame {
    let request = LiveRenderRequest::new(300, 400, 120).unwrap();
    let frame = live.render_pending_for(request, 51, 1).unwrap().unwrap();
    assert!(live.render_pending_for(request, 51, 1).unwrap().is_none());
    frame
}

fn pixel(frame: &LiveFrame, y: usize) -> &[u8] {
    let index = (frame.buffer_width as usize * y + 10) * 4;
    &frame.premultiplied_rgba[index..index + 4]
}

#[test]
fn traversal_cycles_and_focus_repaints_without_a_pointer_or_click() {
    let mut live = overlay("focus", "");
    let red = [255, 0, 0, 255];
    let green = [0, 255, 0, 255];
    assert_eq!(activate(&mut live), None);
    assert!(!live.keyboard_blur());
    assert_eq!(pixel(&frame(&mut live), 12), red);
    assert!(live.keyboard_traverse(false).unwrap());
    let first = frame(&mut live);
    assert_eq!(pixel(&first, 12), green);
    assert_eq!(pixel(&first, 36), red);
    assert_eq!(activate(&mut live), Some(LiveAction::ActivateOverlay));
    assert!(live.keyboard_traverse(false).unwrap());
    let next = frame(&mut live);
    assert_eq!(pixel(&next, 12), red);
    assert_eq!(pixel(&next, 36), green);
    assert!(next.damage_estimate.y <= 12.0);
    assert!(next.damage_estimate.y + next.damage_estimate.height >= 36.0);
    assert_eq!(activate(&mut live), Some(LiveAction::CloseOverlay));
    assert!(live.keyboard_traverse(false).unwrap());
    assert_eq!(activate(&mut live), Some(LiveAction::ActivateOverlay));
    assert!(live.keyboard_traverse(true).unwrap());
    assert_eq!(activate(&mut live), Some(LiveAction::CloseOverlay));
    assert!(live.keyboard_blur());
    assert_eq!(activate(&mut live), None);
    assert_eq!(pixel(&frame(&mut live), 36), red);
    assert!(live.keyboard_traverse(true).unwrap());
    assert_eq!(activate(&mut live), Some(LiveAction::CloseOverlay));
    assert_eq!(live.pointer_position(), None);
    assert_eq!(live.snapshot().unwrap().interaction.click_count, 0);
}

#[test]
fn traversal_skips_ineligible_buttons_and_discards_focus_on_availability_loss() {
    let mut live = overlay(
        "guards",
        r#"
        <button id="disabled" data-htm-element="action-button" data-htm-action="overlay.close" disabled="false"></button>
        <button id="hidden" data-htm-element="action-button" data-htm-action="overlay.close" hidden></button>
        <div inert><button id="inert" data-htm-element="action-button" data-htm-action="overlay.close"></button></div>
        <button id="manual" data-htm-element="action-button" data-htm-action="overlay.close" tabindex="-1"></button>
        <div style="opacity:0"><button id="transparent" data-htm-element="action-button" data-htm-action="overlay.close"></button></div>
        <button id="gone" data-htm-element="action-button" data-htm-action="overlay.close" style="display:none"></button>
        <button id="invisible" data-htm-element="action-button" data-htm-action="overlay.close" style="visibility:hidden"></button>
        <button id="offscreen" data-htm-element="action-button" data-htm-action="overlay.close" style="transform:translateX(500px)"></button>
        <div style="height:16px;overflow:auto"><div style="height:30px"></div>
            <button id="clipped" data-htm-element="action-button" data-htm-action="overlay.close"></button>
        </div>
        <input type="text"><button>Unregistered</button>
        <button id="guarded" data-htm-element="action-button" data-htm-action="power_profile.set_performance"
                data-htm-enabled-bind="power_profile.performance_available"></button>
    "#,
    );
    assert!(live.keyboard_traverse(false).unwrap());
    assert_eq!(activate(&mut live), Some(LiveAction::ActivateOverlay));
    assert!(live.keyboard_blur());
    let key = StateBindingKey::PowerProfilePerformanceAvailable;
    live.apply_bound_booleans(&[(key, Some(true))]).unwrap();
    assert!(live.keyboard_traverse(false).unwrap());
    assert_eq!(
        activate(&mut live),
        Some(LiveAction::PowerProfileSetPerformance)
    );
    live.apply_bound_booleans(&[(key, None)]).unwrap();
    assert_blurred(&live);
    live.apply_bound_booleans(&[(key, Some(true))]).unwrap();
    assert_blurred(&live);
    assert_eq!(activate(&mut live), None);
    assert!(live.keyboard_traverse(false).unwrap());
    assert_eq!(
        activate(&mut live),
        Some(LiveAction::PowerProfileSetPerformance)
    );
}

#[test]
fn pointer_capture_and_keyboard_focus_never_double_dispatch() {
    let mut live = overlay("pointer", "");
    assert!(live.keyboard_traverse(true).unwrap());
    assert!(live.pointer_move(10.0, 10.0).unwrap());
    assert!(live.pointer_primary(true).unwrap());
    assert_blurred(&live);
    assert!(!live.keyboard_traverse(true).unwrap());
    assert_eq!(activate(&mut live), None);
    assert!(live.pointer_primary(false).unwrap());
    assert_eq!(live.take_action(), Some(LiveAction::ActivateOverlay));
    assert_eq!(activate(&mut live), None);
}

#[test]
fn component_actions_are_document_local_and_panels_never_accept_keys() {
    let snapshot = PackageSnapshotLoader::new()
        .load_manifest(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/package-graph/shell.json"),
        )
        .unwrap();
    let load = |id, kind| {
        let surface = snapshot
            .root_manifest()
            .unwrap()
            .surfaces
            .iter()
            .find(|surface| surface.id() == id)
            .unwrap();
        LiveDocument::load_surface_snapshot(snapshot.clone(), surface, kind, 640, 900).unwrap()
    };
    let mut first = load("overlay", LiveDocumentKind::TransientOverlay);
    let mut second = load("overlay", LiveDocumentKind::TransientOverlay);
    let mut panel = load("panel", LiveDocumentKind::Panel);
    assert!(!panel.keyboard_traverse(false).unwrap());
    assert_eq!(activate(&mut panel), None);
    assert!(first.keyboard_traverse(false).unwrap());
    assert_eq!(activate(&mut second), None);
    assert!(second.keyboard_traverse(true).unwrap());
    assert_eq!(activate(&mut first), Some(LiveAction::ActivateOverlay));
    assert!(first.keyboard_blur());
    assert_eq!(activate(&mut first), None);
    assert_eq!(activate(&mut second), Some(LiveAction::CloseOverlay));
}

#[test]
fn legacy_controls_use_their_existing_actions_in_document_order() {
    let mut live = LiveDocument::load_surface(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/two-surface-shell"),
        LiveDocumentKind::TransientOverlay,
        1280,
        720,
    )
    .unwrap();
    assert!(live.keyboard_traverse(false).unwrap());
    assert_eq!(activate(&mut live), Some(LiveAction::CloseOverlay));
    assert!(live.keyboard_traverse(false).unwrap());
    assert_eq!(activate(&mut live), Some(LiveAction::ActivateOverlay));
}

#[test]
fn repeated_buttons_reorder_and_replacement_never_inherits_a_retired_focus() {
    let mut live = overlay(
        "repeat",
        r#"
        <template id="nodes" data-htm-element="repeat" data-htm-source="pipewire.nodes">
            <div><button data-htm-element="action-button" data-htm-local-id="mute"
                    data-htm-action="pipewire.audio.toggle_mute" data-htm-enabled-bind="item.can_set_mute"></button></div>
        </template>
    "#,
    );
    let rows = |source_generation, keys: &[&str]| RepeatSourceSnapshot {
        source: RepeatSource::PipeWireNodes,
        source_generation,
        items: keys
            .iter()
            .map(|&key| RepeatItemSnapshot {
                key: key.to_owned(),
                text: BTreeMap::new(),
                tokens: BTreeMap::from([(ItemBindingKey::CanSetMute, "true".into())]),
                values: BTreeMap::new(),
                properties: BTreeMap::new(),
                channels: None,
                links: None,
                link_groups: None,
            })
            .collect(),
    };
    live.apply_repeat_source(&rows(1, &["a", "b"])).unwrap();
    assert!(live.keyboard_traverse(false).unwrap());
    let focused = live.keyboard_focus.unwrap();
    live.apply_repeat_source(&rows(1, &["b", "a"])).unwrap();
    assert_eq!(live.keyboard_focus, Some(focused));
    assert!(live.keyboard_traverse(true).unwrap());
    let Some(LiveAction::PipeWireAudio(request)) = activate(&mut live) else {
        panic!("expected a typed mute request")
    };
    assert_eq!(
        request.target,
        PipeWireAudioTarget::NodeItem {
            source_generation: 1,
            item_key: "b".into()
        }
    );
    let retired = live.keyboard_focus.unwrap();
    live.apply_repeat_source(&rows(2, &["b", "a"])).unwrap();
    assert!(live.identities.resolve(&live.document, retired).is_err());
    assert_blurred(&live);
    assert_eq!(activate(&mut live), None);
    assert!(live.keyboard_traverse(false).unwrap());
    assert_ne!(live.keyboard_focus.unwrap(), retired);

    // A held pointer cannot dispatch to the next generation of the same key.
    live.pointer_move(10.0, 10.0).unwrap();
    assert!(live.pointer_primary(true).unwrap());
    assert_blurred(&live);
    live.apply_repeat_source(&rows(3, &["b", "a"])).unwrap();
    assert!(!live.pointer_primary(false).unwrap());
    assert_eq!(activate(&mut live), None);
}

#[cfg(feature = "gpu-renderer")]
#[test]
fn gpu_preparation_damages_focus_changes_and_idles_on_activation() {
    let mut live = overlay("gpu", "");
    let request = LiveRenderRequest::new(300, 400, 120).unwrap();
    let initial = live
        .prepare_gpu_pending_for(request, 52, 1)
        .unwrap()
        .unwrap();
    let revision = initial.scene_revision();
    live.accept_gpu_frame(initial);
    assert!(live.keyboard_traverse(false).unwrap());
    let focused = live
        .prepare_gpu_pending_for(request, 52, 1)
        .unwrap()
        .unwrap();
    assert_eq!(focused.prior_scene_revision(), Some(revision));
    assert!(focused.damage_estimate.y <= 12.0);
    assert!(focused.damage_estimate.y + focused.damage_estimate.height >= 12.0);
    live.accept_gpu_frame(focused);
    assert_eq!(activate(&mut live), Some(LiveAction::ActivateOverlay));
    assert!(
        live.prepare_gpu_pending_for(request, 52, 1)
            .unwrap()
            .is_none()
    );
}
