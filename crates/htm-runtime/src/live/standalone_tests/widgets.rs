//! The same fixed-time checks run on CPU and on the opt-in physical renderer.
use super::images::{BLUE, Files, GREEN, RED, cpu, sample};
use super::*;
use style_traits::ToCss;

const COLLISIONS: &str = r#"<!doctype html><head>
    <style>
        body { margin: 0 }
        header { display: grid; grid-template-columns: repeat(7, 40px);
                 grid-template-rows: 40px; background: black }
        .tile { background: #e02040 }
    </style>
    <template data-htm-component="tile-pair">
        <!-- parent sheet -->
        <div class="tile"></div>
        <slot><div class="tile"></div></slot>
        <htm-use component="tile-end"></htm-use>
    </template>
    <template data-htm-component="tile-end">
        <!-- child sheet -->
        <div class="tile"></div>
    </template>
</head><body>
    <header id="bar" data-htm-surface="panel">
        <div class="tile"></div>
        <htm-use component="tile-pair">
            <div class="tile"></div>
        </htm-use>
        <htm-use component="tile-pair">
            <!-- Whitespace and comments must not suppress fallback. -->
        </htm-use>
    </header>
</body>"#;

#[test]
fn standalone_widget_first_and_last_stylesheet_preserve_slot_and_nested_ownership() {
    sheet_changes("widget-sheets", cpu);
}

pub(crate) fn sheet_changes(
    name: &str,
    mut paint: impl FnMut(&mut LiveDocument, LiveRenderRequest, u64, u64) -> Vec<u8>,
) {
    let files = Files::new(name, COLLISIONS);
    let mut entry = files.load();
    let parent = COLLISIONS.replace(
        "<!-- parent sheet -->",
        "<style>.tile { background: #20c060 }</style>",
    );
    let both = parent.replace(
        "<!-- child sheet -->",
        "<style>.tile { background: #2050e0 }</style>",
    );
    let black = [0, 0, 0, 255];
    for (edit, pair, child) in [
        (None, black, black),
        (Some(parent.as_str()), GREEN, black),
        (Some(both.as_str()), GREEN, BLUE),
        (Some(COLLISIONS), black, black),
    ] {
        if let Some(html) = edit {
            std::fs::write(files.0.join("desktop.html"), html).unwrap();
            entry = entry.prepare_replacement().unwrap();
        }
        let mut live = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
        assert_eq!(live.component_instances().len(), 4);
        assert!(live.clock_declarations().is_empty());
        let request = LiveRenderRequest::new(480, 40, 120).unwrap();
        let pixels = paint(&mut live, request, 81, entry.snapshot().generation().get());
        // Root tile; parent/projected/child; parent/fallback/child.
        let expected = [RED, pair, RED, child, pair, pair, child];
        for (column, color) in expected.into_iter().enumerate() {
            sample(request, &pixels, 40 * column as u32 + 20, 20, color);
        }
    }
}

const CHIPS: &str = r#"<!doctype html><head>
    <style>
        body { margin: 0 }
        header { display: flex; width: 480px }
        .first { --fill: #122030; color: white; font: 700 16px sans-serif }
        .second { --fill: #403020; color: #ffeedd; font: 400 12px sans-serif }
        img { width: 16px; height: 16px }
    </style>
    <template data-htm-component="time-chip">
        <htm-input name="label" default="Local"></htm-input>
        <style>
            .chip { display: flex; align-items: center; width: 240px; height: 40px;
                    background: var(--fill) }
            img[src="icon.png"] { width: 32px; height: 16px }
            .label { width: 64px }
        </style>
        <div class="chip">
            <img src="icon.png" alt="">
            <slot name="icon"><img src="symbol.svg" alt=""></slot>
            <span class="label" data-htm-element="state-text" data-htm-bind="input.label"></span>
            <slot></slot>
        </div>
    </template>
    <template data-htm-component="unused-chip">
        <style>.chip { background: red }</style>
        <img src="icon.png" alt="">
    </template>
</head><body>
    <header id="bar" data-htm-surface="panel">
        <div class="first">
            <htm-use component="time-chip">
                <time id="clock" data-htm-element="clock-text" data-htm-format="%H:%M:%S"></time>
            </htm-use>
        </div>
        <div class="second">
            <htm-use component="time-chip" input-label="Zone">
                <img slot="icon" src="symbol.svg" alt="">
                <span id="zone">East</span>
            </htm-use>
        </div>
    </header>
</body>"#;

#[test]
fn standalone_imported_images_and_clock_survive_removal_of_source_files() {
    imported_badge("cpu-imported", cpu);
}

const CALLER_IMAGES: &str = r#"<!doctype html><head>
    <style>
      body { margin:0; background:black; color:white }
      header { display:flex; align-items:center; height:40px }
      htm-resource { display:block; width:120px }
      img { width:1px }
    </style>
    <template data-htm-component="image-tile">
      <htm-input name="icon" type="resource-reference" resource-types="raster svg" required></htm-input>
      <img src="input:icon" width="32" height="32" alt="">
    </template>
    <template data-htm-component="tile-pair">
      <htm-input name="left" type="resource-reference" resource-types="raster svg" required></htm-input>
      <htm-input name="right" type="resource-reference" resource-types="raster svg" required></htm-input>
      <htm-use component="image-tile" input-icon="input:left"></htm-use>
      <htm-use component="image-tile" input-icon="input:right"></htm-use>
    </template>
    <template data-htm-component="time-chip">
      <htm-input name="mark" type="resource-reference" resource-types="raster svg" required></htm-input>
      <htm-input name="star" type="resource-reference" resource-types="raster svg" required></htm-input>
      <htm-use component="tile-pair" input-left="input:mark" input-right="input:star"></htm-use>
      <slot></slot>
    </template>
</head><body>
    <header id="bar" data-htm-surface="panel">
      <htm-resource name="logo" src="icon.png"></htm-resource>
      <htm-resource name="symbol" src="symbol.svg"></htm-resource>
      <htm-use component="time-chip" input-mark="resource:logo" input-star="resource:symbol"></htm-use>
      <htm-use component="time-chip" input-mark="resource:symbol" input-star="resource:logo">
        <time id="now" data-htm-element="clock-text" data-htm-format="%H:%M:%S"></time>
      </htm-use>
    </header>
</body>"#;

#[test]
fn standalone_widget_caller_images_survive_forwarding_and_projected_clock_repaint() {
    caller_images("cpu-widget-inputs", cpu);
}

pub(crate) fn caller_images(
    name: &str,
    mut paint: impl FnMut(&mut LiveDocument, LiveRenderRequest, u64, u64) -> Vec<u8>,
) {
    // Drop all files before even the first instantiation.
    let entry = Files::new(name, CALLER_IMAGES).load();
    let mut outputs = [(86, 120), (87, 150)].map(|(owner, scale)| {
        let live = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
        for selector in ["htm-resource", "img[src]"] {
            assert!(live.document.query_selector(selector).unwrap().is_none());
        }
        let [png, svg, svg_again, png_again] = live.component_resource_usages() else {
            panic!("expected four independently forwarded image usages");
        };
        for (a, b) in [(png, png_again), (svg, svg_again)] {
            assert_ne!(a.id(), b.id());
            assert_ne!(a.input_value_id().unwrap(), b.input_value_id().unwrap());
            assert!(Arc::ptr_eq(a.source(), b.source()));
        }
        let clock = live.element_identity("now").unwrap();
        let request = LiveRenderRequest::new(480, 40, scale).unwrap();
        (owner, live, clock, request, None::<Vec<u8>>)
    });
    let [first, second] = outputs
        .each_ref()
        .map(|(_, live, _, _, _)| live.component_resource_usages());
    for (a, b) in first.iter().zip(second) {
        assert_ne!(a.id(), b.id());
        assert!(Arc::ptr_eq(a.source(), b.source()));
    }
    // Interleave both targets. Check each small icon independently, not only
    // the whole-frame error budget, which might hide one missing image.
    for second in 0..=12 {
        let text = format!("10:22:{second:02}");
        for (owner, live, clock, request, previous) in &mut outputs {
            let change = live
                .apply_clock_output(clock, &text, &format!("2026-12-25T{text}Z"), true)
                .unwrap();
            assert!(change.changed_text);
            let pixels = paint(live, *request, *owner, 1);
            for (x, color) in [(16, RED), (48, GREEN), (80, GREEN), (112, RED)] {
                sample(*request, &pixels, x, 20, color);
            }
            if let Some(old) = previous {
                let stride = request.buffer_width as usize * 4;
                let start =
                    (128 * request.scale_numerator / request.scale_denominator) as usize * 4;
                assert!(
                    old.chunks_exact(stride)
                        .zip(pixels.chunks_exact(stride))
                        .any(|(a, b)| a[start..] != b[start..]),
                    "projected Clock failed to repaint at {text}"
                );
            }
            *previous = Some(pixels);
            assert_eq!(live.resource_request_count(), 0);
        }
    }
}

pub(crate) fn imported_badge(
    name: &str,
    mut paint: impl FnMut(&mut LiveDocument, LiveRenderRequest, u64, u64) -> Vec<u8>,
) {
    use std::fs;
    let entry = {
        let files = Files::new(
            name,
            r#"<!doctype html><head>
          <style>body {margin:0} img {width:1px}</style>
          <link rel="htm-library" href="kit" data-htm-alias="kit" data-htm-package="org.example.kit">
          </head><body><header id="bar" data-htm-surface="panel">
            <htm-use component="kit.time-badge">
              <time id="now" data-htm-element="clock-text" data-htm-format="%H:%M:%S"></time>
            </htm-use>
          </header></body>"#,
        );
        let kit = files.0.join("kit");
        fs::create_dir(&kit).unwrap();
        for file in ["icon.png", "symbol.svg"] {
            fs::rename(files.0.join(file), kit.join(file)).unwrap();
        }
        fs::write(
            kit.join("shell.json"),
            r#"{"version":2,"package":{"id":"org.example.kit","kind":"library"},
          "components":[{"name":"time-badge","source":"badge.html","styles":["badge.css"],
          "slots":[{"name":"default","required":true}],"resources":[
          {"name":"mark","type":"raster","source":"icon.png"},
          {"name":"star","type":"svg","source":"symbol.svg"}]}]}"#,
        )
        .unwrap();
        fs::write(kit.join("badge.html"),r#"<template data-htm-component="time-badge"><div class="badge"><img src="resource:mark" alt=""><img src="resource:star" alt=""><slot></slot></div></template>"#).unwrap();
        fs::write(
            kit.join("badge.css"),
            ".badge {display:flex;align-items:center;height:40px} img {width:32px;height:32px}",
        )
        .unwrap();
        files.load()
    };
    // No files remain. Reuse one validated snapshot for two different viewports.
    for (owner, scale) in [(84, 120), (85, 150)] {
        let mut live = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
        let clock = live.element_identity("now").unwrap();
        let request = LiveRenderRequest::new(480, 40, scale).unwrap();
        for text in ["00:59:59", "01:00:00"] {
            live.apply_clock_output(&clock, text, &format!("2026-12-25T{text}Z"), true)
                .unwrap();
            let pixels = paint(&mut live, request, owner, 1);
            sample(request, &pixels, 16, 20, RED);
            sample(request, &pixels, 48, 20, GREEN);
        }
    }
}

fn check_instances(live: &LiveDocument) {
    let [first, second] = live.component_instances() else {
        panic!("only the two instantiated chips should have live instances");
    };
    assert_eq!(first.definition_id(), second.definition_id());
    assert_ne!(first.id(), second.id());
    let [icon, fallback, repeated] = live.component_resource_usages() else {
        panic!("only definition-owned images and selected fallback are component usages");
    };
    assert_eq!(icon.instance(), first.id());
    assert_eq!(fallback.instance(), first.id());
    assert_eq!(repeated.instance(), second.id());
    assert_ne!(icon.id(), repeated.id());
    assert!(Arc::ptr_eq(icon.source(), repeated.source()));

    let doc = &live.document;
    // The component sheet matches the original relative src attribute, not
    // a synthetic image catalog key or the root's 16px image selector.
    for image in [icon, repeated] {
        let bounds = node_bounds(doc.get_node(image.node_slot()).unwrap());
        assert_eq!((bounds.width, bounds.height), (32., 16.));
    }
    let labels = doc.query_selector_all(".label").unwrap();
    assert_eq!(labels.len(), 2);
    for (index, label, projected, ink, size, weight) in [
        (0, "Local", "#clock", "rgb(255, 255, 255)", 16., "700"),
        (1, "Zone", "#zone", "rgb(255, 238, 221)", 12., "400"),
    ] {
        let node = doc.get_node(labels[index]).unwrap();
        assert_eq!(node.text_content(), label);
        let style = node.primary_styles().unwrap();
        let child = doc.query_selector(projected).unwrap().unwrap();
        let projected = doc.get_node(child).unwrap().primary_styles().unwrap();
        assert_eq!(style.slow_clone_color().to_css_string(), ink);
        assert_eq!(style.slow_clone_font_weight().to_css_string(), weight);
        assert_eq!(style.slow_clone_font_size().computed_size().px(), size);
        assert_eq!(projected.slow_clone_color(), style.slow_clone_color());
        assert_eq!(
            projected.slow_clone_font_size(),
            style.slow_clone_font_size()
        );
    }
}

#[test]
fn standalone_widget_instances_inherit_their_own_theme_and_share_static_images() {
    themed_chips("widget-chips", cpu);
}

pub(crate) fn themed_chips(
    name: &str,
    mut paint: impl FnMut(&mut LiveDocument, LiveRenderRequest, u64, u64) -> Vec<u8>,
) {
    // Drop all files before instantiating either output.
    let entry = Files::new(name, CHIPS).load();
    for (owner, scale) in [(82, 120), (83, 150)] {
        let mut live = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
        let [clock] = &live.clock_declarations()[..] else {
            panic!("only one projected Clock");
        };
        assert_eq!(clock.id, live.element_identity("clock").unwrap());
        assert!(live.live_state_consumer_metadata().is_empty());
        let request = LiveRenderRequest::new(480, 40, scale).unwrap();
        let mut tick = |text: &str| {
            live.apply_clock_output(&clock.id, text, &format!("2026-12-25T{text}Z"), true)
                .unwrap();
            let pixels = paint(&mut live, request, owner, 1);
            check_instances(&live);
            for (x, fill) in [(0, [18, 32, 48, 255]), (240, [64, 48, 32, 255])] {
                sample(request, &pixels, x + 16, 20, RED);
                sample(request, &pixels, x + 40, 20, GREEN);
                sample(request, &pixels, x + 230, 4, fill);
            }
            pixels
        };
        let first = tick("10:59:59");
        let second = tick("11:00:00");
        let stride = request.buffer_width as usize * 4;
        let mut changed = false;
        for (before, after) in first.chunks_exact(stride).zip(second.chunks_exact(stride)) {
            assert!(
                before[stride / 2..] == after[stride / 2..],
                "clock update changed the neighboring static chip"
            );
            changed |= before[..stride / 2] != after[..stride / 2];
        }
        assert!(changed, "the projected clock must repaint its own chip");
    }
}
