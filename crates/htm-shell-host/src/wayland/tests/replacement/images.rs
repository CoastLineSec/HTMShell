//! Standalone image edits through real inotify events. No live compositor.
use super::super::standalone::{HTML, options, overlay};
use super::*;
use std::fs;

const BADGE: &[u8] = include_bytes!(
    "../../../../../../examples/package-graph/packages/controls/shared/assets/badge-icon.png"
);
const ORB: &[u8] = include_bytes!(
    "../../../../../../examples/package-graph/packages/controls/assets/status-orb.png"
);

fn assert_idle(watch: &mut DevelopmentWatch) {
    watch.on_events(PollFlags::IN, Instant::now()).unwrap();
    assert_eq!(watch.timeout(Instant::now()), None);
}

fn settle_rejected_edit(watch: &mut DevelopmentWatch, state: &mut State) {
    drive(watch, state);
    // Drain the bounded recheck so each repair below requires a real event.
    watch.reload_if_due(state, Instant::now() + std::time::Duration::from_secs(1));
    assert_idle(watch);
}

fn assert_pixel(live: &mut LiveDocument, x: usize, y: usize, expected: [u8; 4]) {
    // A Clock tick can change the frame without changing the actual image.
    let frame = live.render().unwrap();
    let offset = (y * frame.buffer_width as usize + x) * 4;
    assert_eq!(&frame.premultiplied_rgba[offset..offset + 4], &expected);
}

#[test]
fn new_svg_recovers_on_creation_reloads_same_size_edits_and_retires_its_watch() {
    let (fixture, options) = options();
    let entry = fixture.0.join("desktop.html");
    let folder = fixture.0.join("assets");
    let image = folder.join("mark.svg");
    let (mut state, mut watch) = start_watch(options);
    fs::create_dir(&folder).unwrap();
    fs::write(
        &entry,
        HTML.replace(
            "<time",
            r#"<img style="display:block;width:32px;height:32px" src="assets/mark.svg" alt=""><time"#,
        ),
    )
    .unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);

    let svg = include_str!("../../../../../../examples/basic-shell/assets/mark.svg");
    let recolored = svg.replace("#7c9cff", "#18a04c");
    assert_eq!(svg.len(), recolored.len());
    for (version, bytes, expected) in [
        (2, svg, [124, 156, 255, 255]),
        (3, recolored.as_str(), [24, 160, 76, 255]),
    ] {
        fs::write(&image, bytes).unwrap();
        drive(&mut watch, &mut state);
        assert_eq!(generation(&state), version);
        let live = state.surfaces[0].runtime.as_mut().unwrap();
        live.set_viewport(400, 40).unwrap();
        assert_pixel(live, 8, 7, expected);
    }
    fs::write(entry, HTML).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 4);
    fs::remove_file(image).unwrap();
    assert_idle(&mut watch);
}

#[test]
fn image_only_edits_swap_pixels_and_intrinsic_size_together_on_both_outputs() {
    fn check(state: &mut State, size: f32, color: [u8; 4]) {
        assert_eq!(state.surfaces.len(), 2);
        let snapshot = Arc::clone(state.active_manifest().unwrap().snapshot());
        for surface in &mut state.surfaces {
            assert!(Arc::ptr_eq(
                surface.package_snapshot.as_ref().unwrap(),
                &snapshot
            ));
            let live = surface.runtime.as_mut().unwrap();
            live.set_viewport(400, 40).unwrap();
            assert_pixel(live, 10, 10, color);
            // The unsized image determines where the second flex item starts.
            assert_eq!(live.element_bounds("clock").unwrap().x, size);
        }
    }

    let (fixture, mut options) = options();
    let entry = fixture.0.join("desktop.html");
    let image = fixture.0.join("icon.png");
    let html = HTML
        .replace(
            "</style>",
            "header {display:flex;align-items:start}</style>",
        )
        .replace("<time", r#"<img src="icon.png" alt=""><time"#);
    fs::write(&entry, html).unwrap();
    fs::write(&image, BADGE).unwrap();
    options.manifest = ValidatedManifest::load_html(entry).unwrap();
    let (mut state, mut watch) = start_watch(options);
    output(&mut state, 19);
    let active = Arc::clone(state.active_manifest().unwrap().snapshot());
    let initial = serials(&state);
    let clock = state.clock.summary().generation;
    check(&mut state, 20., [124, 196, 255, 255]);

    // A no-op save, deletion and truncated PNG must all keep the old documents.
    for content in [Some(BADGE), None, Some(&ORB[..33])] {
        match content {
            Some(bytes) => fs::write(&image, bytes).unwrap(),
            None => fs::remove_file(&image).unwrap(),
        }
        drive(&mut watch, &mut state);
        assert_idle(&mut watch);
        assert!(Arc::ptr_eq(
            state.active_manifest().unwrap().snapshot(),
            &active
        ));
        assert_eq!(serials(&state), initial);
        assert_eq!(state.clock.summary().generation, clock);
        check(&mut state, 20., [124, 196, 255, 255]);
    }
    let tmp = fixture.0.join("save.tmp");
    fs::write(&tmp, ORB).unwrap();
    fs::rename(tmp, image).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    check(&mut state, 24., [245, 247, 255, 255]);
    assert_eq!(state.clock.declaration_count(), 2);
    assert_eq!(state.clock.summary().timer_descriptors, 1);
    assert_idle(&mut watch);
}

#[test]
fn card_only_image_recovers_without_resaving_html_and_stays_idle_while_closed() {
    let (fixture, events, mut state) = overlay::start();
    let entry = fixture.0.join("desktop.html");
    let html = fs::read_to_string(&entry)
        .unwrap()
        .replace(
            "</head>",
            r#"<link rel="stylesheet" href="theme.css"></head>"#,
        )
        .replace("</aside>", r#"<img src="card.png" alt=""></aside>"#);
    let sheet = fixture.0.join("theme.css");
    let image = fixture.0.join("card.png");
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let panel = state.output_instances[0].panel_owner();
    let opened = state.output_instances[0].overlay_owner();
    let closed = state.output_instances[1].overlay_owner();
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    overlay::present(&events, &mut state);
    // This fixture delivers frame callbacks, not wl_buffer.release. Give the
    // first slot back on each mapped surface for the two image presentations.
    for surface in &mut state.surfaces {
        if surface.mapped {
            surface.pool.release(1);
            assert!(surface.pool.all_released());
        }
    }

    let active = serials(&state);
    fs::write(entry, html).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    fs::write(&image, BADGE).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(serials(&state), active);
    fs::write(
        sheet,
        "#details {position:relative} img {position:absolute;top:0;left:0}",
    )
    .unwrap();
    drive(&mut watch, &mut state);

    // The first template is the panel, with no image. Comparing just its
    // frozen resources would discard the second edit as an unchanged save.
    for (version, color) in [(2, [124, 196, 255, 255]), (3, [245, 247, 255, 255])] {
        if version == 3 {
            fs::write(&image, ORB).unwrap();
            drive(&mut watch, &mut state);
        }
        assert_eq!(generation(&state), version);
        overlay::present(&events, &mut state);
        assert_eq!(state.clock.declaration_count(), 4);
        assert_eq!(state.clock.summary().timer_descriptors, 1);
        for surface in &state.surfaces {
            assert_eq!(surface.mapped, surface.owner != closed);
            assert!(!surface.scheduler.dirty());
            assert!(!surface.scheduler.frame_callback_outstanding());
        }
        let card = &state.surfaces[state.surface_index_by_owner(closed).unwrap()];
        assert_eq!(card.summary.frames_committed, 0);
        let index = state.surface_index_by_owner(opened).unwrap();
        let card = &mut state.surfaces[index];
        assert_eq!(card.summary.frames_committed, version);
        assert_eq!(card.summary.frame_callbacks, version);
        let live = card.runtime.as_mut().unwrap();
        let bounds = live.snapshot().unwrap().card_bounds;
        assert_pixel(live, bounds.x as usize + 13, bounds.y as usize + 13, color);
        assert_idle(&mut watch);
    }
}
