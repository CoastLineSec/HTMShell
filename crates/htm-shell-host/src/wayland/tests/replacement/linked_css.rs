//! Actual inotify events with disposable HTML entries and no desktop session.
use super::super::standalone::{HTML, options, overlay};
use super::*;
use std::fs;

fn with_sheet(html: &str, name: &str) -> String {
    html.replace(
        "</head>",
        &format!(r#"<link rel="stylesheet" href="{name}"></head>"#),
    )
}

fn assert_idle(watch: &mut DevelopmentWatch) {
    watch.on_events(PollFlags::IN, Instant::now()).unwrap();
    assert_eq!(watch.timeout(Instant::now()), None);
}

fn exhaust_retry(watch: &mut DevelopmentWatch, state: &mut State) {
    // Consume the bounded check for a save just before the new watches
    // were armed. Subsequent repairs must be detected by events alone.
    watch.reload_if_due(state, Instant::now() + std::time::Duration::from_secs(1));
    assert_idle(watch);
}

#[test]
fn watch_start_refreshes_css_and_replug_uses_the_accepted_sheet() {
    fn assert_width(state: &mut State, expected: f32) {
        for surface in &mut state.surfaces {
            let live = surface.runtime.as_mut().unwrap();
            live.set_viewport(800, 40).unwrap();
            assert_eq!(live.element_bounds("clock").unwrap().width, expected);
        }
    }
    let (fixture, mut options) = options();
    let entry = fixture.0.join("desktop.html");
    let sheet = fixture.0.join("theme.css");
    fs::write(&entry, with_sheet(HTML, "theme.css")).unwrap();
    fs::write(&sheet, "time {display:block;width:90px}").unwrap();
    options.manifest = ValidatedManifest::load_html(&entry).unwrap();
    // A save between entry admission and arming must be observed at startup.
    fs::write(&sheet, "time {display:block;width:120px}").unwrap();
    let (mut state, mut watch) = start_watch(options);
    let lost = output(&mut state, 19);
    assert_width(&mut state, 120.);
    let before = serials(&state);
    state.destroy_output_instance(lost);
    state.output_catalog.remove(lost.global_name).unwrap();
    let survivor = serials(&state);
    assert_eq!(survivor.len(), 1);
    fs::remove_file(&sheet).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);
    assert_ne!(output(&mut state, lost.global_name), lost);
    let restored = serials(&state);
    assert_eq!(restored.len(), 2);
    assert!(restored.contains(&survivor[0]));
    assert!(restored.iter().any(|id| !before.contains(id)));
    assert_width(&mut state, 120.);

    fs::write(&sheet, "time {display:block;width:150px}").unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert_width(&mut state, 150.);
    assert_eq!(state.clock.declaration_count(), 2);
    assert_idle(&mut watch);
}

#[test]
fn missing_and_invalid_links_recover_by_css_alone_then_retire_on_link_removal() {
    let (fixture, options) = options();
    let entry = fixture.0.join("desktop.html");
    let folder = fixture.0.join("themes");
    let sheet = folder.join("bar.css");
    let accent = fixture.0.join("accent.css");
    let (mut state, mut watch) = start_watch(options);
    output(&mut state, 19);
    let initial = serials(&state);

    fs::write(
        &entry,
        with_sheet(&with_sheet(HTML, "./themes/bar.css"), "accent.css"),
    )
    .unwrap();
    drive(&mut watch, &mut state);
    exhaust_retry(&mut watch, &mut state);
    assert_eq!(serials(&state), initial);
    fs::create_dir(&folder).unwrap();
    drive(&mut watch, &mut state);
    fs::write(folder.join("neighbor.css"), "body {color:red}").unwrap();
    assert_idle(&mut watch);
    fs::write(&accent, ":root { --accent: red }").unwrap();
    drive(&mut watch, &mut state);
    fs::write(&sheet, "@import 'forbidden.css';").unwrap();
    drive(&mut watch, &mut state);
    exhaust_retry(&mut watch, &mut state);
    assert_eq!(generation(&state), 1);
    assert_eq!(serials(&state), initial);

    let css = "body { background: var(--accent) }";
    fs::write(&sheet, css).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    let live = serials(&state);
    assert!(live.iter().all(|id| !initial.contains(id)));
    let clock = state.clock.summary().generation;
    let tmp = fixture.0.join("save.tmp");
    fs::write(&tmp, css).unwrap();
    fs::rename(&tmp, &sheet).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(serials(&state), live, "identical CSS was reinstalled");
    assert_eq!(state.clock.summary().generation, clock);

    fs::remove_file(&sheet).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(serials(&state), live);
    fs::write(&tmp, "body {background: blue}").unwrap();
    fs::rename(&tmp, &sheet).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 3);
    assert!(serials(&state).iter().all(|id| !live.contains(id)));
    assert_eq!(state.clock.declaration_count(), 2);
    assert_eq!(state.clock.summary().timer_descriptors, 1);

    fs::write(entry, HTML).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 4);
    fs::remove_file(sheet).unwrap();
    fs::remove_file(accent).unwrap();
    assert_idle(&mut watch);
}

#[test]
fn retry_paths_follow_only_the_latest_checked_links() {
    let (fixture, options) = options();
    let entry = fixture.0.join("desktop.html");
    let (mut state, mut watch) = start_watch(options);
    for name in ["first.css", "second.css"] {
        fs::write(&entry, with_sheet(HTML, name)).unwrap();
        drive(&mut watch, &mut state);
        exhaust_retry(&mut watch, &mut state);
    }
    fs::write(fixture.0.join("first.css"), "body {color:red}").unwrap();
    assert_idle(&mut watch);
    fs::write(&entry, with_sheet(HTML, "ignored/../invalid.css")).unwrap();
    drive(&mut watch, &mut state);
    exhaust_retry(&mut watch, &mut state);
    fs::write(fixture.0.join("invalid.css"), "").unwrap();
    fs::write(fixture.0.join("second.css"), "").unwrap();
    assert_idle(&mut watch);
    assert_eq!(generation(&state), 1);
    fs::write(entry, with_sheet(HTML, "second.css")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
}

#[test]
fn hidden_close_in_a_new_sheet_keeps_both_outputs_until_css_only_repair() {
    let (fixture, events, mut state) = overlay::start();
    let entry = fixture.0.join("desktop.html");
    let html = fs::read_to_string(&entry).unwrap();
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let panel = state
        .surfaces
        .iter()
        .find(|s| s.kind == SurfaceKind::Panel)
        .unwrap()
        .owner;
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    overlay::present(&events, &mut state);
    let mapped = |state: &State| {
        state
            .surfaces
            .iter()
            .filter(|s| s.mapped)
            .map(|s| s.owner)
            .collect::<Vec<_>>()
    };
    let owners = mapped(&state);
    assert_eq!(owners.len(), 3);

    let old = fixture.0.join("old.css");
    fs::write(&old, "button {width:110px}").unwrap();
    fs::write(&entry, with_sheet(&html, "old.css")).unwrap();
    drive(&mut watch, &mut state);
    overlay::present(&events, &mut state);
    assert_eq!(generation(&state), 2);
    let active = Arc::clone(state.active_manifest().unwrap().snapshot());
    let previous = serials(&state);
    let clock = state.clock.summary().generation;

    let next = fixture.0.join("new.css");
    fs::write(
        &next,
        "#bar {background:lime} #close-details {display:none}",
    )
    .unwrap();
    fs::write(&entry, with_sheet(&html, "new.css")).unwrap();
    state
        .active_manifest()
        .unwrap()
        .prepare_replacement()
        .expect("valid before live layout");
    drive(&mut watch, &mut state);
    assert_idle(&mut watch);
    // An unsuccessful replacement must not retire the accepted watch.
    fs::write(&old, "button {width:95px}").unwrap();
    drive(&mut watch, &mut state);
    assert!(Arc::ptr_eq(
        &active,
        state.active_manifest().unwrap().snapshot()
    ));
    assert_eq!(serials(&state), previous);
    assert_eq!(mapped(&state), owners);
    assert_eq!(state.clock.summary().generation, clock);

    fs::write(&next, "button {width:124px}").unwrap();
    drive(&mut watch, &mut state);
    overlay::present(&events, &mut state);
    assert_eq!(generation(&state), 3);
    assert_eq!(mapped(&state), owners);
    assert_eq!(state.clock.declaration_count(), 4);
    assert!(serials(&state).iter().all(|id| !previous.contains(id)));
    for surface in &state.surfaces {
        if surface.mapped {
            let button = if surface.kind == SurfaceKind::Panel {
                "open-details"
            } else {
                "close-details"
            };
            let bounds = surface
                .runtime
                .as_ref()
                .unwrap()
                .element_bounds(button)
                .unwrap();
            assert_eq!(bounds.width, 124.);
        } else {
            assert_eq!(surface.summary.frames_committed, 0);
            assert!(!surface.scheduler.frame_callback_outstanding());
            assert!(!surface.scheduler.dirty());
        }
    }
    fs::remove_file(old).unwrap();
    assert_idle(&mut watch);
}
