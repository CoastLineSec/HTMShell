//! Real image-only saves, with the Wayland roles on a private test socket.
use super::super::standalone::{options_for, overlay};
use super::*;
use htm_runtime::ResourceOriginAssociation;
use std::fs;

#[test]
fn unused_grants_are_watched_and_validated_without_creating_consumers() {
    let original = r#"<!doctype html><header id="bar" data-htm-surface="panel">
      <span>Static</span></header>"#;
    let (fixture, options) = options_for(original);
    let entry = fixture.0.join("desktop.html");
    let image = fixture.0.join("unused.svg");
    let (mut state, mut watch) = start_watch(options);
    let html = original.replace(
        "<span>",
        r#"<htm-resource name="spare" src="unused.svg"></htm-resource><span>"#,
    );
    fs::write(&entry, html).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);
    fs::write(&image, "broken").unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);

    // Same-length, equivalent SVG is still a different file. A byte-identical
    // save, in contrast, must not replace the document.
    for (version, bytes) in [
        (2, SVG.to_owned()),
        (2, SVG.to_owned()),
        (3, SVG.replace("#7c9cff", "#7C9CFF")),
    ] {
        fs::write(&image, bytes).unwrap();
        drive(&mut watch, &mut state);
        assert_idle(&mut watch);
        assert_eq!(generation(&state), version);
        assert!(state.clock.poll_fd().is_none());
        let live = state.surfaces[0].runtime.as_ref().unwrap();
        assert!(live.component_instances().is_empty());
        assert!(live.component_resource_usages().is_empty());
    }
    fs::write(entry, original).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 4);
    fs::remove_file(image).unwrap();
    assert_idle(&mut watch);
}

const HEAD: &str = r#"
    <link rel="htm-library" href="kit" data-htm-alias="ui" data-htm-package="test.kit">
    <style>#bar, #details { position:relative }</style>
    <template data-htm-component="inline-frame">
      <htm-input name="logo" type="resource-reference" resource-types="raster svg" required></htm-input>
      <htm-use component="ui.mark-row" input-icon="input:logo"></htm-use>
    </template></head>"#;
const KIT: &str = r#"{"version":2,"package":{"kind":"library","id":"test.kit"},
    "components":[{"name":"mark-row","source":"row.html","styles":["row.css"],
      "inputs":[{"name":"icon","type":"resource-reference","resourceTypes":["raster","svg"],"required":true}],
      "resources":[{"name":"badge","type":"svg","source":"mark.svg"}]}]}"#;
const ROW: &str = r#"<template data-htm-component="mark-row">
    <img src="input:icon" alt="">
    <img class="local" src="resource:badge" alt="">
  </template>"#;
const CSS: &str = r#"img { position:absolute; top:8px; left:8px }
    .local { left:40px; width:32px; height:32px }"#;

fn check_marks(state: &mut State, version: u64, panel: [u8; 4], card: [u8; 4]) {
    assert_eq!(generation(state), version);
    assert_eq!(state.clock.declaration_count(), 4);
    assert_eq!(state.clock.summary().timer_descriptors, 1);
    let snapshot = Arc::clone(state.active_manifest().unwrap().snapshot());
    let closed = state.output_instances[1].overlay_owner();
    for surface in &mut state.surfaces {
        assert!(Arc::ptr_eq(
            surface.package_snapshot.as_ref().unwrap(),
            &snapshot
        ));
        assert!(!surface.scheduler.dirty());
        assert!(!surface.scheduler.frame_callback_outstanding());
        assert_eq!(surface.mapped, surface.owner != closed);
        let live = surface.runtime.as_mut().unwrap();
        let [passed, local] = live.component_resource_usages() else {
            panic!("expected both the caller image and the library image");
        };
        assert_eq!(passed.origin().name().as_str(), "badge");
        assert_eq!(local.origin().name(), passed.origin().name());
        let ResourceOriginAssociation::Surface(origin) = passed.origin() else {
            panic!("forwarding lost the caller's resource ownership");
        };
        assert_eq!(origin.owner().surface_id(), surface.template_id);
        assert!(passed.input_value_id().is_some());
        assert!(local.input_value_id().is_none());
        assert_eq!(local.source().package_id().as_str(), "test.kit");
        if !surface.mapped {
            assert_eq!(surface.summary.frames_committed, 0);
            assert_eq!(surface.summary.frame_callbacks, 0);
            continue;
        }
        assert_eq!(surface.summary.frames_committed, version);
        assert_eq!(surface.summary.frame_callbacks, version);
        let bounds = live.snapshot().unwrap().card_bounds;
        let (x, y) = (bounds.x as usize, bounds.y as usize);
        let frame = live.render().unwrap();
        let expected = if surface.kind == SurfaceKind::Panel {
            panel
        } else {
            card
        };
        assert_eq!(pixel(&frame, x + 20, y + 20), expected);
        assert_eq!(pixel(&frame, x + 47, y + 15), [24, 160, 76, 255]);
    }
}

#[test]
fn direct_and_forwarded_grants_reload_atomically_across_panels_and_retained_cards() {
    let (fixture, events, mut state) = overlay::start();
    let panel = state.output_instances[0].panel_owner();
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    overlay::present(&events, &mut state);
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let kit = fixture.0.join("kit");
    fs::create_dir(&kit).unwrap();
    fs::write(kit.join("shell.json"), KIT).unwrap();
    fs::write(kit.join("row.html"), ROW).unwrap();
    fs::write(kit.join("row.css"), CSS).unwrap();
    fs::write(kit.join("mark.svg"), SVG.replace("#7c9cff", "#18a04c")).unwrap();
    let svg = fixture.0.join("mark.svg");
    let png = fixture.0.join("mark.png");
    fs::write(&svg, SVG).unwrap();
    fs::write(&png, BADGE).unwrap();
    let entry = fixture.0.join("desktop.html");
    let html = fs::read_to_string(&entry)
        .unwrap()
        .replace("</head>", HEAD)
        .replace(
            r#"<div class="label">"#,
            r#"<htm-resource name="badge" src="mark.svg"></htm-resource>
               <htm-use component="ui.mark-row" input-icon="resource:badge"></htm-use>
               <div class="label">"#,
        )
        .replace(
            r#"<div class="heading">"#,
            r#"<htm-resource name="badge" src="mark.png"></htm-resource>
               <htm-use component="inline-frame" input-logo="resource:badge"></htm-use>
               <div class="heading">"#,
        );
    let reload = |state: &mut State, watch: &mut DevelopmentWatch| {
        // This model issues callbacks but needs explicit wl_buffer releases.
        for surface in &mut state.surfaces {
            if surface.mapped {
                surface.pool.release(1);
            }
        }
        drive(watch, state);
        assert_idle(watch);
        overlay::present(&events, state);
    };
    fs::write(&entry, &html).unwrap();
    reload(&mut state, &mut watch);
    let old_panel = [124, 156, 255, 255];
    let old_card = [124, 196, 255, 255];
    check_marks(&mut state, 2, old_panel, old_card);

    // A good panel edit must not slip past a broken card image.
    let active = serials(&state);
    fs::write(&svg, SVG.replace("#7c9cff", "#ffeedd")).unwrap();
    fs::write(&png, &ORB[..33]).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(serials(&state), active);
    check_marks(&mut state, 2, old_panel, old_card);
    fs::write(&png, ORB).unwrap();
    reload(&mut state, &mut watch);
    check_marks(&mut state, 3, [255, 238, 221, 255], [245, 247, 255, 255]);

    // A change confined to the second surface must invalidate the entry too.
    fs::write(png, BADGE).unwrap();
    reload(&mut state, &mut watch);
    check_marks(&mut state, 4, [255, 238, 221, 255], old_card);
    assert_eq!(fs::read_to_string(entry).unwrap(), html);
}
