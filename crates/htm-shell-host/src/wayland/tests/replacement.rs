use super::*;

mod audio_actions;
mod audio_gestures;
mod images;
mod libraries;
mod linked_css;
mod native;
mod profile_actions;
mod resource_inputs;
mod responsive;
mod state_inputs;
pub(super) mod transformed_scroll;
mod widget_actions;
mod widgets;

const BADGE: &[u8] = include_bytes!(
    "../../../../../examples/package-graph/packages/controls/shared/assets/badge-icon.png"
);
const ORB: &[u8] =
    include_bytes!("../../../../../examples/package-graph/packages/controls/assets/status-orb.png");
const SVG: &str = include_str!("../../../../../examples/basic-shell/assets/mark.svg");

fn pixel(frame: &htm_runtime::LiveFrame, x: usize, y: usize) -> &[u8] {
    let start = 4 * (y * frame.buffer_width as usize + x);
    &frame.premultiplied_rgba[start..start + 4]
}

fn output(state: &mut State, name: u32) -> OutputKey {
    let key = add_test_output(state, name);
    state.reconcile_output_with_role_creation(key, model_role_creation);
    assert!(state.running && state.failure.is_none());
    key
}

fn generation(state: &State) -> u64 {
    let SessionOptions::Manifest(options) = &state.options else {
        unreachable!()
    };
    options.manifest.snapshot().generation().get()
}

fn serials(state: &State) -> Vec<u64> {
    state
        .surfaces
        .iter()
        .map(|s| s.runtime.as_ref().unwrap().document_identity().serial)
        .collect()
}

fn drain(events: &LayerEventFixture, state: &mut State) {
    super::standalone::overlay::present(events, state);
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

#[test]
fn replacement_rejects_last_pair_without_touching_first_then_recovers() {
    let (fixture, mut state) = recovery_fixture(false, 1, 1);
    for id in 41..44 {
        output(&mut state, id);
    }
    let initial = serials(&state);
    let initial_clock = state.clock.summary().generation;
    let initial_instances = state.next_instance_generation;
    let first = Arc::downgrade(state.surfaces[0].package_snapshot.as_ref().unwrap());
    state.surfaces[0].scheduler.frame_committed();
    let (too_many, _) = recovery_fixture(false, 64, 40);
    for doc in ["panel.html", "overlay.html"] {
        std::fs::copy(too_many.0.join(doc), fixture.0.join(doc)).unwrap();
    }
    assert!(
        matches!(state.prepare_replacement(), Err(ShellHostError::Clock(msg)) if msg.contains("process limit"))
    );
    assert_eq!(serials(&state), initial);
    assert_eq!(generation(&state), 1);
    assert_eq!(state.clock.summary().generation, initial_clock);
    assert_eq!(state.next_instance_generation, initial_instances);
    assert_eq!(state.clock.declaration_count(), 6);
    assert!(state.surfaces[0].scheduler.frame_callback_outstanding());

    let (fixed, _) = recovery_fixture(false, 1, 1);
    for doc in ["panel.html", "overlay.html"] {
        std::fs::copy(fixed.0.join(doc), fixture.0.join(doc)).unwrap();
    }
    let next = state.prepare_replacement().unwrap();
    assert_eq!(serials(&state), initial);
    state.commit_replacement(next).unwrap();
    assert!(first.upgrade().is_none());
    assert_eq!(generation(&state), 2);
    assert!(serials(&state).iter().all(|id| !initial.contains(id)));
    assert_eq!(state.clock.summary().generation, initial_clock + 1);
    assert_eq!(state.clock.declaration_count(), 6);
    for surface in &state.surfaces {
        assert_eq!(
            surface
                .package_snapshot
                .as_ref()
                .unwrap()
                .generation()
                .get(),
            2
        );
        assert!(surface.instance_generation > initial_instances);
        assert_eq!(
            surface.scheduler.dirty(),
            surface.kind == SurfaceKind::Panel
        );
        assert_eq!(surface.summary.frames_committed, 0);
        assert!(
            surface
                .runtime
                .as_ref()
                .unwrap()
                .measurements()
                .resolve_count
                > 0
        );
    }
    let owner = state.surfaces[0].owner;
    assert!(state.surfaces[0].scheduler.frame_callback_outstanding());
    state.on_frame_done(owner, 1);
    assert!(!state.surfaces[0].scheduler.frame_callback_outstanding());
    assert!(state.surfaces[0].scheduler.dirty());
}

#[test]
fn replacement_rejects_removed_output_and_retired_snapshot() {
    let (_fixture, mut state) = recovery_fixture(true, 1, 1);
    output(&mut state, 10);
    let lost = output(&mut state, 11);
    let next = state.prepare_replacement().unwrap();
    state.destroy_output_instance(lost);
    let survivor = serials(&state);
    assert!(state.commit_replacement(next).is_err());
    assert_eq!(serials(&state), survivor);
    assert_eq!(state.clock.declaration_count(), 2);
    assert_eq!(generation(&state), 1);
    let next = state.prepare_replacement().unwrap();
    let stale = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    assert!(state.commit_replacement(stale).is_err());
    assert_eq!(generation(&state), 2);
    output(&mut state, 12);
    assert!(
        state
            .surfaces
            .iter()
            .all(|s| s.package_snapshot.as_ref().unwrap().generation().get() == 2)
    );
}

#[test]
fn replacement_preserves_open_state_and_activations_but_drops_a_press() {
    let (fixture, mut state) = recovery_fixture(true, 0, 0);
    output(&mut state, 11);
    let overlay = state.output_instances[0].overlay_owner();
    let index = state.surface_index_by_owner(overlay).unwrap();
    state.output_instances[0]
        .legacy
        .as_mut()
        .unwrap()
        .overlay_activation_count = 7;
    state.pointer_focus = Some(overlay);
    state.surfaces[index].configures.receive(620, 480);
    state.surfaces[index].mapped = true;
    let runtime = state.surfaces[index].runtime.as_mut().unwrap();
    runtime.set_viewport(620, 480).unwrap();
    let rect = runtime.snapshot().unwrap().action_bounds.unwrap();
    assert!(rect.width > 0. && rect.height > 0.);
    runtime
        .pointer_move(
            f64::from(rect.x + rect.width * 0.5),
            f64::from(rect.y + rect.height * 0.5),
        )
        .unwrap();
    assert!(
        runtime.pointer_primary(true).unwrap(),
        "press within {rect:?}"
    );
    let path = fixture.0.join("overlay.html");
    let good = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, good.replace("overlay-card", "missing")).unwrap();
    assert!(state.prepare_replacement().is_err());
    assert_eq!(generation(&state), 1);
    std::fs::write(&path, good.replace("Update", "Apply")).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    state.pointer_button(overlay, false);
    assert_eq!(state.pointer_focus, Some(overlay));
    assert_eq!(
        state.output_instances[0].shared().overlay_activation_count,
        7
    );
    assert!(state.output_instances[0].shared().overlay_open);
    assert!(state.surfaces[index].mapped && state.surfaces[index].scheduler.dirty());
    let runtime = state.surfaces[index].runtime.as_mut().unwrap();
    assert_eq!(runtime.snapshot().unwrap().interaction.click_count, 0);
    let frame = runtime.render().unwrap();
    assert_eq!((frame.logical_width, frame.logical_height), (620, 480));

    // A release delayed beyond first presentation cannot complete the old
    // press. A NEW click needs no motion: the compositor kept pointer focus.
    state.surfaces[index].awaiting_replacement_commit = false;
    state.pointer_button(overlay, false);
    assert_eq!(
        state.output_instances[0].shared().overlay_activation_count,
        7
    );
    state.pointer_button(overlay, true);
    state.pointer_button(overlay, false);
    assert_eq!(
        state.output_instances[0].shared().overlay_activation_count,
        8
    );
}

#[test]
fn replacement_restores_host_state_on_the_new_legacy_classes_only() {
    let (fixture, mut state) = recovery_fixture(true, 0, 0);
    output(&mut state, 11);
    let owner = state.output_instances[0].panel_owner();
    let index = state.surface_index_by_owner(owner).unwrap();
    state.surfaces[index].configures.receive(400, 40);
    for (class, expected) in [("compact", [255, 0, 0, 255]), ("wide", [0, 255, 0, 255])] {
        std::fs::write(
            fixture.0.join("panel.html"),
            format!(
                r#"<!doctype html>
            <style>
              body {{margin:0;background:black}} main {{height:40px}}
              .panel.wide.open {{background:lime}}
              .panel.compact.open {{background:red}}
            </style>
            <main id="panel-root" class="{class}">
              <span id="panel-status">Ready</span><button id="overlay-toggle">Details</button>
            </main>"#
            ),
        )
        .unwrap();
        let next = state.prepare_replacement().unwrap();
        state.commit_replacement(next).unwrap();
        let frame = state.surfaces[index]
            .runtime
            .as_mut()
            .unwrap()
            .render()
            .unwrap();
        let i = (35 * frame.buffer_width as usize + 380) * 4;
        assert_eq!(&frame.premultiplied_rgba[i..i + 4], &expected);
    }
}

#[test]
fn replacement_rehits_the_focused_point_not_the_previous_button() {
    let (fixture, mut state) = recovery_fixture(true, 0, 0);
    output(&mut state, 11);
    output(&mut state, 12);
    let owner = state.output_instances[0].overlay_owner();
    let index = state.surface_index_by_owner(owner).unwrap();
    state.pointer_focus = Some(owner);
    state.surfaces[index].configures.receive(620, 480);
    state.surfaces[index].mapped = true;
    let live = state.surfaces[index].runtime.as_mut().unwrap();
    live.set_viewport(620, 480).unwrap();
    let rect = live.snapshot().unwrap().action_bounds.unwrap();
    let (x, y) = (
        f64::from(rect.x + rect.width * 0.5),
        f64::from(rect.y + rect.height * 0.5),
    );
    state.pointer_move(owner, x, y);
    let path = fixture.0.join("overlay.html");
    let html = std::fs::read_to_string(&path).unwrap();
    for spec in [r#"style="margin-left:200px""#, "disabled", ""] {
        std::fs::write(
            &path,
            html.replace(
                "id=\"overlay-action\"",
                &format!("id=\"overlay-action\" {spec}"),
            ),
        )
        .unwrap();
        if spec.is_empty() {
            state.clear_pointer_focus();
        }
        let next = state.prepare_replacement().unwrap();
        state.commit_replacement(next).unwrap();
        state.surfaces[index].awaiting_replacement_commit = false;
        state.pointer_button(owner, true);
        state.pointer_button(owner, false);
        assert!(
            state
                .output_instances
                .iter()
                .all(|pair| pair.shared().overlay_activation_count == 0
                    && pair.shared().overlay_open)
        );
    }
}

fn watched() -> (TestPackage, State, DevelopmentWatch) {
    let (fixture, options) = recovery_options(false, 1, 1);
    let (state, watch) = start_watch(options);
    (fixture, state, watch)
}

fn start_watch(mut options: ManifestHostOptions) -> (State, DevelopmentWatch) {
    let watch = DevelopmentWatch::start(&mut options.manifest).unwrap();
    let mut state = State::new(
        SessionOptions::for_manifest(options).unwrap(),
        Instant::now(),
        0,
    );
    output(&mut state, 23);
    (state, watch)
}

fn drive(watch: &mut DevelopmentWatch, state: &mut State) {
    let time = Instant::now();
    watch.on_events(PollFlags::IN, time).unwrap();
    let wait = watch.timeout(time).expect("an input changed");
    assert!(wait <= std::time::Duration::from_millis(75));
    watch.reload_if_due(state, time + wait);
}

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

#[test]
fn standalone_watch_tracks_only_the_entry_and_recovers_without_a_companion() {
    use super::standalone::{HTML, options};

    let (fixture, options) = options();
    let path = fixture.0.join("desktop.html");
    let (mut state, mut watch) = start_watch(options);
    output(&mut state, 19);
    let active = serials(&state);
    let owners = |state: &State| state.surfaces.iter().map(|s| s.owner).collect::<Vec<_>>();
    let initial_owners = owners(&state);
    assert_eq!(active.len(), 2);
    assert_ne!(active[0], active[1]);
    let clock_generation = state.clock.summary().generation;
    std::fs::write(fixture.0.join("shell.json"), "not a manifest").unwrap();
    watch.on_events(PollFlags::IN, Instant::now()).unwrap();
    assert_eq!(watch.timeout(Instant::now()), None);

    let tmp = fixture.0.join("save.tmp");
    std::fs::write(&tmp, HTML).unwrap();
    std::fs::rename(&tmp, &path).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);
    assert_eq!(serials(&state), active);
    assert_eq!(state.clock.summary().generation, clock_generation);

    std::fs::remove_file(&path).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(serials(&state), active);
    for bad in [
        HTML.replace("%H:%M", "%"),
        HTML.replace("id=\"bar\"", "id=\"other\""),
        HTML.replace("<header", r#"<header data-htm-thickness="80""#),
        HTML.replace("</header>", "<button>Ignored?</button></header>"),
    ] {
        std::fs::write(&path, bad).unwrap();
        drive(&mut watch, &mut state);
        assert_eq!(generation(&state), 1);
        assert_eq!(serials(&state), active);
        assert_eq!(state.clock.summary().generation, clock_generation);
        assert_eq!(state.clock.declaration_count(), 2);
    }
    let fixed = HTML
        .replace("%H:%M", "%H:%M:%S")
        .replace("#162233", "#224466");
    std::fs::write(&tmp, fixed).unwrap();
    std::fs::rename(&tmp, &path).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert_eq!(owners(&state), initial_owners);
    assert!(serials(&state).iter().all(|id| !active.contains(id)));
    assert_eq!(state.clock.declaration_count(), 2);
    assert_eq!(state.clock.summary().timer_descriptors, 1);
    for surface in &state.surfaces {
        let runtime = surface.runtime.as_ref().unwrap();
        assert_eq!(runtime.element_text("clock").unwrap().len(), 8);
        assert!(surface.scheduler.dirty());
        assert_eq!(surface.role_generation, 1);
    }
    let static_only = r#"<!doctype html><header id="bar" data-htm-surface="panel">Hello</header>"#;
    std::fs::write(&path, static_only).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 3);
    assert_eq!(owners(&state), initial_owners);
    assert_eq!(state.clock.subscriber_count(), 0);
    assert!(state.clock.poll_fd().is_none());
    assert_eq!(watch.timeout(Instant::now()), None);
}

#[test]
fn standalone_watch_validates_an_inactive_panel_and_replugs_the_latest_good_content() {
    let html =
        super::standalone::HTML.replace("id=\"bar\"", "id=\"bar\" data-htm-output=\"Studio\"");
    let (fixture, options) = super::standalone::options_for(&html);
    let path = fixture.0.join("desktop.html");
    let (mut state, mut watch) = start_watch(options);
    assert!(state.surfaces.is_empty());
    let updated = html.replace("%H:%M", "New %H:%M");
    for (edit, expected) in [
        (html.replace("%H:%M", "%"), 1),
        (html.replace("Studio", "same-label"), 1),
        (updated.clone(), 2),
    ] {
        std::fs::write(&path, edit).unwrap();
        drive(&mut watch, &mut state);
        assert_eq!(generation(&state), expected);
        assert_eq!(state.clock.subscriber_count(), 0);
        assert!(state.clock.poll_fd().is_none());
        assert!(state.surfaces.is_empty());
    }
    let key = state.output_catalog.key_for_global(23).unwrap();
    state.output_catalog.set_name(key, "Studio".into());
    state.reconcile_output_with_role_creation(key, model_role_creation);
    assert_eq!(state.surfaces.len(), 1);
    assert_eq!(state.clock.subscriber_count(), 1);
    let text = |state: &State| {
        state.surfaces[0]
            .runtime
            .as_ref()
            .unwrap()
            .element_text("clock")
            .unwrap()
    };
    assert!(text(&state).starts_with("New "));

    let owner = state.surfaces[0].owner;
    let initial = serials(&state);
    std::fs::write(&path, updated.replace("Studio", "Elsewhere")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert_eq!(serials(&state), initial);
    std::fs::write(&path, updated.replace("New ", "Next ")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 3);
    assert_eq!(state.surfaces[0].owner, owner);
    assert!(text(&state).starts_with("Next "));
    assert_eq!(state.clock.subscriber_count(), 1);
    assert_eq!(state.clock.summary().maximum_subscribers, 1);
}

#[test]
fn standalone_watch_swaps_all_six_documents_by_name_or_none() {
    let top = r#"<header id="bar" data-htm-surface="panel"><time id="clock" data-htm-element="clock-text" data-htm-format="%H:%M"></time></header>"#;
    let bottom = r#"<footer id="status" data-htm-surface="panel" data-htm-edge="bottom"><span id="caption">Old</span></footer>"#;
    let html = format!("<!doctype html><body>{top}{bottom}</body>");
    let (fixture, options) = super::standalone::options_for(&html);
    let path = fixture.0.join("desktop.html");
    let (mut state, mut watch) = start_watch(options);
    output(&mut state, 19);
    output(&mut state, 41);
    let initial = serials(&state);
    assert_eq!(initial.len(), 6);
    let memberships = |state: &State| {
        state
            .surfaces
            .iter()
            .map(|s| (s.output_key, s.template_id.clone(), s.owner))
            .collect::<Vec<_>>()
    };
    let slots = memberships(&state);
    let active = Arc::clone(state.active_manifest().unwrap().snapshot());
    let clock = state.clock.summary().generation;
    state.surfaces[5].scheduler.frame_committed();
    for edit in [
        html.clone(),
        html.replace("bottom", "top"),
        html.replace("status", "renamed"),
        html.replace(bottom, ""),
        html.replace("id=\"status\"", "id=\"status\" data-htm-thickness=\"86\""),
        html.replace("Old", "Bad").replace("%H:%M", "%"),
    ] {
        std::fs::write(&path, edit).unwrap();
        drive(&mut watch, &mut state);
        assert!(Arc::ptr_eq(
            &active,
            state.active_manifest().unwrap().snapshot()
        ));
        assert_eq!(serials(&state), initial);
        assert_eq!(memberships(&state), slots);
        assert_eq!(state.clock.summary().generation, clock);
        assert_eq!(state.clock.declaration_count(), 3);
    }

    let corrected = format!("<!doctype html><body>{bottom}{top}</body>")
        .replace("%H:%M", "%H:%M:%S")
        .replace(
            r#"<span id="caption">Old</span>"#,
            r#"<time id="caption" data-htm-element="clock-text" data-htm-format="New %H:%M"></time>"#,
        );
    std::fs::write(&path, corrected).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert_eq!(state.clock.summary().generation, clock + 1);
    assert_eq!(state.clock.declaration_count(), 6);
    assert_eq!(state.clock.summary().timer_descriptors, 1);
    assert_eq!(memberships(&state), slots);
    assert!(serials(&state).iter().all(|id| !initial.contains(id)));
    for surface in &state.surfaces {
        let runtime = surface.runtime.as_ref().unwrap();
        match surface.template_id.as_str() {
            "bar" => assert_eq!(runtime.element_text("clock").unwrap().len(), 8),
            "status" => assert!(runtime.element_text("caption").unwrap().starts_with("New ")),
            _ => unreachable!(),
        }
        assert!(surface.scheduler.dirty());
        assert!(Arc::ptr_eq(
            surface.package_snapshot.as_ref().unwrap(),
            state.active_manifest().unwrap().snapshot()
        ));
    }
    assert!(state.surfaces[5].scheduler.frame_callback_outstanding());
    state.on_frame_done(state.surfaces[5].owner, 1);
    assert!(state.surfaces[5].scheduler.dirty());
    assert!(!state.surfaces[5].scheduler.frame_callback_outstanding());
}

#[test]
fn watch_rename_delete_and_recover_with_closed_overlay() {
    let (fixture, mut state, mut watch) = watched();
    let path = fixture.0.join("overlay.html");
    let good = std::fs::read_to_string(&path).unwrap();
    let active = serials(&state);
    std::fs::remove_file(&path).unwrap();
    drive(&mut watch, &mut state);
    std::fs::write(&path, "not a live overlay").unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(serials(&state), active);
    assert_eq!(state.clock.declaration_count(), 2);
    let temp = fixture.0.join("save.tmp");
    std::fs::write(&temp, good.replace("Update", "Apply")).unwrap();
    std::fs::rename(&temp, &path).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert_ne!(serials(&state), active);
    assert_eq!(state.clock.declaration_count(), 2);
    assert!(state.surfaces[0].scheduler.dirty());
    let closed = &state.surfaces[1];
    assert!(!closed.desired_mapped && !closed.scheduler.dirty());
    assert!(!closed.scheduler.frame_callback_outstanding());
    assert_eq!(closed.summary.frames_committed, 0);
    assert_eq!(watch.timeout(Instant::now()), None);
}

#[test]
fn watch_new_dependency_recovers_without_resaving_root_and_retires_old_paths() {
    let (fixture, mut state, mut watch) = watched();
    let manifest = fixture.0.join("shell.json");
    let original = std::fs::read_to_string(&manifest).unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&original).unwrap();
    json["dependencies"] =
        serde_json::json!([{"id":"test.lib","alias":"lib","path":"packages/lib"}]);
    std::fs::write(&manifest, json.to_string()).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);
    // Let even the create-before-arm retry expire; no timer loop.
    watch.reload_if_due(
        &mut state,
        Instant::now() + std::time::Duration::from_secs(1),
    );
    assert_eq!(watch.timeout(Instant::now()), None);
    let library = fixture.0.join("packages/lib");
    std::fs::create_dir_all(&library).unwrap();
    let dependency = library.join("shell.json");
    std::fs::write(&dependency, "{").unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);
    std::fs::write(
        &dependency,
        r#"{"version":2,"package":{"kind":"library","id":"test.lib"}}"#,
    )
    .unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert_eq!(
        state.active_manifest().unwrap().snapshot().packages().len(),
        2
    );
    std::fs::write(&manifest, original).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 3);
    std::fs::remove_file(dependency).unwrap();
    watch.on_events(PollFlags::IN, Instant::now()).unwrap();
    assert_eq!(watch.timeout(Instant::now()), None);
}

#[test]
#[ignore = "serial development reload stress; checks process-wide descriptors"]
fn watch_500_replacements_retire_each_generation_and_return_to_idle() {
    fn sample() -> (usize, usize) {
        let fds = std::fs::read_dir("/proc/self/fd").unwrap().count();
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let rss_kib = status
            .lines()
            .find(|line| line.starts_with("VmRSS:"))
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (fds, rss_kib)
    }
    let before = sample();
    let (fixture, mut state, mut watch) = watched();
    let panel = fixture.0.join("panel.html");
    let html = std::fs::read_to_string(&panel).unwrap();
    let active = sample();
    for cycle in 1..=500 {
        let old = Arc::downgrade(state.active_manifest().unwrap().snapshot());
        std::fs::write(&panel, html.replace("Details", &format!("Details {cycle}"))).unwrap();
        drive(&mut watch, &mut state);
        assert_eq!(generation(&state), cycle + 1);
        assert!(old.upgrade().is_none());
        assert_eq!(state.clock.declaration_count(), 2);
        let surface = &mut state.surfaces[0];
        assert!(surface.scheduler.dirty());
        assert!(!surface.scheduler.frame_callback_outstanding());
        surface.scheduler.frame_committed();
        let owner = surface.owner;
        let role = surface.role_generation;
        state.on_frame_done(owner, role);
        assert!(
            state
                .surfaces
                .iter()
                .all(|s| !s.scheduler.dirty() && !s.scheduler.frame_callback_outstanding())
        );
        assert_eq!(state.surfaces[0].summary.frame_callbacks, cycle);
        assert_eq!(state.surfaces[1].summary.frame_callbacks, 0);
        assert_eq!(watch.timeout(Instant::now()), None);
        if cycle % 50 == 0 {
            let (fds, rss) = sample();
            eprintln!("cycle={cycle} fds={fds} rss_kib={rss}");
            assert_eq!(fds, active.0);
        }
    }
    state.destroy_output_instance(state.output_instances[0].key);
    assert_eq!(state.clock.subscriber_count(), 0);
    assert!(state.clock.poll_fd().is_none());
    drop((watch, state));
    let after = sample();
    eprintln!("baseline={before:?} active={active:?} after={after:?}");
    assert_eq!(after.0, before.0);
}

#[test]
fn watch_imported_styles_and_new_root_files_replace_both_outputs() {
    let (fixture, mut state, mut watch) = watched();
    output(&mut state, 24);
    let path = fixture.0.join("panel.html");
    let html = std::fs::read_to_string(&path).unwrap();
    let sheet = fixture.0.join("theme.css");
    std::fs::write(&sheet, "@import 'colors.css';").unwrap();
    std::fs::write(
        &path,
        html.replace(
            "<body>",
            r#"<link rel="stylesheet" href="theme.css"><body>"#,
        ),
    )
    .unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    let imported = fixture.0.join("colors.css");
    for color in ["red", "green"] {
        let before = serials(&state);
        std::fs::write(&imported, format!("button {{ color: {color} }}")).unwrap();
        drive(&mut watch, &mut state);
        assert!(
            serials(&state)
                .iter()
                .all(|serial| !before.contains(serial))
        );
        assert_eq!(state.clock.declaration_count(), 4);
    }
    assert_eq!(generation(&state), 4);
    assert_eq!(watch.timeout(Instant::now()), None);
}

#[test]
fn watch_package_graph_keeps_both_library_button_colors_until_topology_recovers() {
    use std::fs;

    fn check_panels(state: &mut State, magenta: bool) {
        assert_eq!(state.surfaces.len(), 4);
        for surface in &mut state.surfaces {
            if surface.kind == SurfaceKind::Overlay {
                assert!(!surface.desired_mapped && !surface.scheduler.dirty());
                assert!(!surface.scheduler.frame_callback_outstanding());
                assert_eq!(surface.summary.frames_committed, 0);
                continue;
            }
            let live = surface.runtime.as_mut().unwrap();
            live.set_viewport(3440, 52).unwrap();
            let frame = live.render().unwrap();
            // Check the edited fill, not a whole-frame diff that a Clock tick could satisfy.
            let edited = frame
                .premultiplied_rgba
                .as_chunks::<4>()
                .0
                .contains(&[255, 0, 255, 255]);
            assert_eq!(edited, magenta, "panel owner {}", surface.owner);
        }
    }

    let (fixture, mut options) = recovery_options(false, 0, 0);
    let example = ValidatedManifest::load(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/package-graph/shell.json"),
    )
    .unwrap();
    for input in example.watch_inputs() {
        let target = fixture.0.join(&input);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(example.package_root().join(input), target).unwrap();
    }
    let root = fixture.0.join("shell.json");
    options.manifest = ValidatedManifest::load(&root).unwrap();
    let (mut state, mut watch) = start_watch(options);
    output(&mut state, 24);
    check_panels(&mut state, false);

    let sheet = fixture
        .0
        .join("packages/controls/shared/components/action-control.css");
    let css = fs::read_to_string(&sheet).unwrap();
    fs::write(&sheet, css.replace("#354264", "#ff00ff")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    check_panels(&mut state, true);

    let active = serials(&state);
    let original = fs::read_to_string(&root).unwrap();
    for (field, value) in [
        ("thickness", serde_json::json!(64)),
        ("edge", serde_json::json!("bottom")),
    ] {
        let mut changed: serde_json::Value = serde_json::from_str(&original).unwrap();
        changed["surfaces"][0][field] = value;
        fs::write(&root, changed.to_string()).unwrap();
        fs::write(&sheet, &css).unwrap();
        drive(&mut watch, &mut state);
        assert_eq!(generation(&state), 2);
        assert_eq!(serials(&state), active);
        check_panels(&mut state, true);
    }

    fs::write(&root, original).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 3);
    assert!(serials(&state).iter().all(|id| !active.contains(id)));
    check_panels(&mut state, false);
}
