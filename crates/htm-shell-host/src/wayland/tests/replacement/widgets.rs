//! Inline widget edits through real file notifications, without a desktop.
use super::super::standalone::{options_for, overlay};
use super::*;
use htm_runtime::ComponentSlotProjectionOutcome::{Assigned, Fallback};
use std::fs;

fn pixel(frame: &htm_runtime::LiveFrame, x: usize, y: usize) -> &[u8] {
    let start = 4 * (y * frame.buffer_width as usize + x);
    &frame.premultiplied_rgba[start..start + 4]
}

const CHIPS: &str = r#"<!doctype html><head>
<style>
  body { margin:0; background:#12192e }
  header { display:flex; background:#12192e }
  section { width:100px }
  .swatch { background:#ff00ff }
</style>
<template data-htm-component="count-chip">
  <htm-input name="count" type="number" default="2"></htm-input>
  <div class="swatch" style="width:20px;height:12px"></div>
  <span data-htm-element="state-text" data-htm-bind="input.count"></span>
  <slot>Offline</slot>
</template>
</head><body>
<header id="bar" data-htm-surface="panel">
  <section style="--accent:#00ff00">
    <htm-use component="count-chip">
      <time id="clock" data-htm-element="clock-text" data-htm-format="%H:%M"></time>
    </htm-use>
  </section>
  <section style="--accent:#ff8000">
    <htm-use component="count-chip" input-count="7">
      <!-- use fallback -->
    </htm-use>
  </section>
  <div class="swatch" style="width:20px;height:12px"></div>
</header></body>"#;

#[test]
fn first_and_last_widget_sheet_edits_preserve_themes_slots_and_root_isolation() {
    let (fixture, options) = options_for(CHIPS);
    let entry = fixture.0.join("desktop.html");
    let (mut state, mut watch) = start_watch(options);
    output(&mut state, 19);
    let styled = CHIPS.replace(
        "</htm-input>",
        "</htm-input><style>.swatch { background:var(--accent) }</style>",
    );
    // Change the shared layout and a default, leaving both callers untouched.
    let edited =
        styled
            .replace("default=\"2\"", "default=\"4\"")
            .replacen("width:20px", "width:32px", 1);
    let bg = [18, 25, 46, 255];
    let accents = [[0, 255, 0, 255], [255, 128, 0, 255]];
    for (version, html, colors, wide, default) in [
        (1, CHIPS, [bg; 2], false, "2"),
        (2, styled.as_str(), accents, false, "2"),
        (3, edited.as_str(), accents, true, "4"),
        (4, CHIPS, [bg; 2], false, "2"),
    ] {
        if version != 1 {
            fs::write(&entry, html).unwrap();
            drive(&mut watch, &mut state);
        }
        assert_eq!(generation(&state), version);
        assert_eq!(state.surfaces.len(), 2);
        assert_eq!(state.clock.declaration_count(), 2);
        assert_eq!(state.clock.summary().timer_descriptors, 1);
        for surface in &mut state.surfaces {
            let live = surface.runtime.as_mut().unwrap();
            live.set_viewport(400, 40).unwrap();
            let frame = live.render().unwrap();
            assert!(frame.input_regions.is_empty());
            assert_eq!(pixel(&frame, 206, 6), [255, 0, 255, 255]);
            assert_eq!(live.component_instances().len(), 2);
            assert_eq!(live.component_slot_projections().len(), 2);
            for (i, color) in colors.into_iter().enumerate() {
                let input = &live.component_instances()[i].inputs().values()[0];
                assert_eq!(input.value().canonical_string(), [default, "7"][i]);
                assert_eq!(
                    live.component_slot_projections()[i].outcome(),
                    [Assigned, Fallback][i]
                );
                assert_eq!(pixel(&frame, i * 100 + 6, 6), color);
                assert_eq!(
                    pixel(&frame, i * 100 + 26, 6),
                    if wide { color } else { bg }
                );
            }
        }
    }
}

#[test]
fn widget_reconnect_reuses_last_good_definition_but_never_the_old_instances() {
    let (fixture, options) = options_for(CHIPS);
    let (mut state, mut watch) = start_watch(options);
    let lost = output(&mut state, 19);
    let instances = |state: &State| {
        state
            .surfaces
            .iter()
            .map(|surface| {
                let live = surface.runtime.as_ref().unwrap();
                live.component_instances()
                    .iter()
                    .map(|i| i.id().clone())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let before = instances(&state);
    assert_eq!(before.len(), 2);
    assert_eq!(before[0].len(), 2);
    state.destroy_output_instance(lost);
    state.output_catalog.remove(lost.global_name).unwrap();
    assert_eq!(state.clock.declaration_count(), 1);
    let path = fixture.0.join("desktop.html");
    fs::write(&path, CHIPS.replace("type=\"number\"", "type=\"boolean\"")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);
    assert_ne!(output(&mut state, lost.global_name), lost);
    let after = instances(&state);
    assert_eq!(after.len(), 2);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1].len(), 2);
    assert!(
        after[1]
            .iter()
            .all(|id| !before.iter().flatten().any(|old| old == id))
    );
    assert_eq!(state.clock.declaration_count(), 2);
    assert_eq!(state.clock.summary().timer_descriptors, 1);
    fs::write(path, CHIPS.replace("Offline", "Online")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert_eq!(state.clock.declaration_count(), 2);
    assert!(
        instances(&state)
            .iter()
            .flatten()
            .all(|id| !after.iter().flatten().any(|old| old == id))
    );
}

#[test]
fn rejected_widget_edits_do_not_replace_either_output_or_its_projected_clock() {
    let (fixture, options) = options_for(CHIPS);
    let entry = fixture.0.join("desktop.html");
    let (mut state, mut watch) = start_watch(options);
    output(&mut state, 19);
    let active = Arc::clone(state.active_manifest().unwrap().snapshot());
    let initial = serials(&state);
    let clock = state.clock.summary().generation;
    let changed = CHIPS.replace("default=\"2\"", "default=\"5\"");
    for bad in [
        changed.replace("input-count=\"7\"", "input-count=\"7px\""),
        changed.replace("</slot>", "</slot><slot></slot>"),
        changed.replace("default=\"5\"", "required"),
        changed.replace("<header ", "<header data-htm-edge=\"bottom\" "),
    ] {
        fs::write(&entry, bad).unwrap();
        drive(&mut watch, &mut state);
        assert_eq!(serials(&state), initial);
        assert_eq!(state.clock.summary().generation, clock);
        assert!(Arc::ptr_eq(
            state.active_manifest().unwrap().snapshot(),
            &active
        ));
        assert_eq!(watch.timeout(Instant::now()), None);
    }
    fs::write(entry, changed).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert!(serials(&state).iter().all(|id| !initial.contains(id)));
    assert_eq!(state.clock.declaration_count(), 2);
    for surface in &state.surfaces {
        let live = surface.runtime.as_ref().unwrap();
        let count = &live.component_instances()[0].inputs().values()[0];
        assert_eq!(count.value().canonical_string(), "5");
    }
}

#[test]
fn widget_only_images_recover_and_refresh_on_panels_and_just_the_open_card() {
    const MARKS: &str = r#"
      <style>#bar, #details { position:relative }</style>
      <template data-htm-component="local-marks">
        <style>
          img { position:absolute; top:8px; left:8px }
          .symbol { left:40px; width:32px; height:32px }
        </style>
        <img src="badge.png" alt="">
        <img src="mark.svg" class="symbol" alt="">
      </template></head>"#;
    const BADGE: &[u8] = include_bytes!(
        "../../../../../../examples/package-graph/packages/controls/shared/assets/badge-icon.png"
    );
    const ORB: &[u8] = include_bytes!(
        "../../../../../../examples/package-graph/packages/controls/assets/status-orb.png"
    );
    const SVG: &str = include_str!("../../../../../../examples/basic-shell/assets/mark.svg");

    let (fixture, events, mut state) = overlay::start();
    let panel = state.output_instances[0].panel_owner();
    let closed = state.output_instances[1].overlay_owner();
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    overlay::present(&events, &mut state);
    let entry = fixture.0.join("desktop.html");
    let png = fixture.0.join("badge.png");
    let svg = fixture.0.join("mark.svg");
    let html = fs::read_to_string(&entry)
        .unwrap()
        .replace("</head>", MARKS)
        .replace(
            "</header>",
            "<htm-use component=\"local-marks\"></htm-use></header>",
        )
        .replace(
            "</aside>",
            "<htm-use component=\"local-marks\"></htm-use></aside>",
        );
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let initial = serials(&state);
    fs::write(&entry, &html).unwrap();
    drive(&mut watch, &mut state);
    // Consume the retry after adding watches so only a new event can repair the edit.
    watch.reload_if_due(
        &mut state,
        Instant::now() + std::time::Duration::from_secs(1),
    );
    assert_eq!(watch.timeout(Instant::now()), None);
    fs::write(&png, BADGE).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(serials(&state), initial);
    assert_eq!(generation(&state), 1);

    for (version, raster, vector) in [
        (2, [124, 196, 255, 255], [124, 156, 255, 255]),
        (3, [245, 247, 255, 255], [124, 156, 255, 255]),
        (4, [245, 247, 255, 255], [24, 160, 76, 255]),
    ] {
        // The private compositor sends frame callbacks, but not wl_buffer.release.
        for surface in &mut state.surfaces {
            if surface.mapped {
                surface.pool.release(1);
                assert!(surface.pool.all_released());
            }
        }
        match version {
            2 => fs::write(&svg, SVG),
            3 => fs::write(&png, ORB),
            _ => fs::write(&svg, SVG.replace("#7c9cff", "#18a04c")),
        }
        .unwrap();
        drive(&mut watch, &mut state);
        assert_eq!(generation(&state), version);
        overlay::present(&events, &mut state);
        let snapshot = Arc::clone(state.active_manifest().unwrap().snapshot());
        assert_eq!(state.clock.declaration_count(), 4);
        assert_eq!(state.clock.summary().timer_descriptors, 1);
        for surface in &mut state.surfaces {
            assert!(Arc::ptr_eq(
                surface.package_snapshot.as_ref().unwrap(),
                &snapshot
            ));
            assert_eq!(surface.mapped, surface.owner != closed);
            assert!(!surface.scheduler.frame_callback_outstanding());
            assert!(!surface.scheduler.dirty());
            let live = surface.runtime.as_mut().unwrap();
            assert_eq!(live.component_instances().len(), 1);
            if !surface.mapped {
                assert_eq!(surface.summary.frames_committed, 0);
                assert_eq!(surface.summary.frame_callbacks, 0);
                continue;
            }
            assert_eq!(surface.summary.frames_committed, version);
            assert_eq!(surface.summary.frame_callbacks, version);
            let origin = live.snapshot().unwrap().card_bounds;
            let (x, y) = (origin.x as usize, origin.y as usize);
            let frame = live.render().unwrap();
            // Stay inside the solid center of both the 20px badge and
            // 24px orb, accounting for the card's 1px border.
            assert_eq!(pixel(&frame, x + 20, y + 20), raster);
            assert_eq!(pixel(&frame, x + 47, y + 15), vector);
        }
    }

    let installed = serials(&state);
    fs::write(
        entry,
        html.replace(
            "#bar, #details",
            "#close-details { display:none } #bar, #details",
        ),
    )
    .unwrap();
    fs::write(png, BADGE).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(
        serials(&state),
        installed,
        "hidden Close must veto the image edit too"
    );
    assert_eq!(generation(&state), 4);
}
