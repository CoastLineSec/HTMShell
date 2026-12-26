//! Real directory notifications with a standalone HTML entry and a transitive
//! library. The private display model never connects to a desktop.
use super::super::standalone::{HTML, options, overlay};
use super::*;
use std::fs;

const IMPORT: &str = r#"<link rel="htm-library" href="theme" data-htm-alias="ui"
    data-htm-package="test.theme">
    <template data-htm-component="inline-frame">
      <htm-use component="ui.mark-row"></htm-use>
    </template>"#;
const THEME: &str = r#"{"version":2,"package":{"kind":"library","id":"test.theme"},
    "dependencies":[{"alias":"base","id":"test.base","path":"base"}],
    "components":[{"name":"mark-row","source":"row.html"}]}"#;
const ROW: &str = r#"<template data-htm-component="mark-row">
    <htm-use component="base.mark-pair"></htm-use></template>"#;
const BASE: &str = r#"{"version":2,"package":{"kind":"library","id":"test.base"},
    "components":[{"name":"mark-pair","source":"pair.html","styles":["pair.css"],
      "inputs":[{"name":"level","type":"number","default":1}],
      "resources":[{"name":"badge","type":"raster","source":"badge.png"},
                   {"name":"symbol","type":"svg","source":"mark.svg"}]}]}"#;
const PAIR: &str = r#"<template data-htm-component="mark-pair">
    <img src="resource:badge" alt="">
    <img class="symbol" src="resource:symbol" alt="">
    <div class="swatch" style="width:20px"></div>
  </template>"#;
const CSS: &str = r#"img { position:absolute; top:8px; left:8px }
    .symbol { left:40px; width:32px; height:32px }
    .swatch { position:absolute; top:8px; left:80px; height:16px; background:#ff0000 }"#;

fn with_import(html: &str) -> String {
    let widget = r#"<htm-use component="inline-frame"></htm-use>"#;
    html.replace("</head>", &format!("{IMPORT}</head>"))
        .replace("</header>", &format!("{widget}</header>"))
        .replace("</aside>", &format!("{widget}</aside>"))
}

fn install(fixture: &TestPackage) -> PathBuf {
    let theme = fixture.0.join("theme");
    let base = theme.join("base");
    fs::create_dir_all(&base).unwrap();
    fs::write(theme.join("shell.json"), THEME).unwrap();
    fs::write(theme.join("row.html"), ROW).unwrap();
    fs::write(base.join("shell.json"), BASE).unwrap();
    fs::write(base.join("pair.html"), PAIR).unwrap();
    fs::write(base.join("pair.css"), CSS).unwrap();
    fs::write(base.join("badge.png"), BADGE).unwrap();
    fs::write(base.join("mark.svg"), SVG).unwrap();
    base
}

#[test]
fn standalone_library_watch_tracks_new_transitive_files_and_retires_rejected_paths() {
    let (fixture, options) = options();
    let entry = fixture.0.join("desktop.html");
    let theme = fixture.0.join("theme");
    let base = theme.join("base");
    let (mut state, mut watch) = start_watch(options);
    output(&mut state, 19);
    let original = serials(&state);
    let clock = state.clock.summary().generation;

    // Begin with two unresolvable imports. Only the latest rejected set
    // should survive the retry after the watches were armed.
    let html = with_import(HTML);
    for text in [html.replace("href=\"theme\"", "href=\"old\""), html.clone()] {
        fs::write(&entry, text).unwrap();
        settle_rejected_edit(&mut watch, &mut state);
    }
    fs::create_dir(fixture.0.join("old")).unwrap();
    assert_idle(&mut watch);
    fs::create_dir(&theme).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    fs::write(theme.join("shell.json"), "{").unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    fs::write(theme.join("shell.json"), THEME).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    fs::create_dir(&base).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    fs::write(base.join("shell.json"), BASE).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    for (name, bytes) in [
        ("pair.html", PAIR.as_bytes()),
        ("pair.css", CSS.as_bytes()),
        ("badge.png", BADGE),
        ("mark.svg", SVG.as_bytes()),
    ] {
        fs::write(base.join(name), bytes).unwrap();
        settle_rejected_edit(&mut watch, &mut state);
    }
    assert_eq!(generation(&state), 1);
    assert_eq!(serials(&state), original);
    assert_eq!(state.clock.summary().generation, clock);
    fs::write(theme.join("row.html"), ROW).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    assert_idle(&mut watch);
    let live = serials(&state);

    // Declare an absent asset in an already imported transitive library.
    let next = base.join("new/next.png");
    let updated = BASE.replace("badge.png", "new/next.png");
    fs::write(base.join("shell.json"), &updated).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    fs::create_dir(base.join("new")).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    fs::write(&next, &ORB[..32]).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(serials(&state), live);
    fs::write(&next, ORB).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 3);
    assert_eq!(fs::read_to_string(&entry).unwrap(), html);
    fs::remove_file(base.join("badge.png")).unwrap();
    assert_idle(&mut watch);

    // Replacing an entire dependency directory invalidates its inotify
    // descriptors. Reject the replacement until the package ID also matches.
    let active = serials(&state);
    let backup = theme.join("offline");
    fs::rename(&base, &backup).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    fs::write(
        backup.join("shell.json"),
        updated.replace("test.base", "test.other"),
    )
    .unwrap();
    fs::rename(backup, &base).unwrap();
    settle_rejected_edit(&mut watch, &mut state);
    assert_eq!(serials(&state), active);
    fs::write(base.join("shell.json"), updated).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(
        serials(&state),
        active,
        "restored bytes match the accepted graph"
    );
    fs::write(base.join("pair.css"), CSS.replace("#ff0000", "#00ff00")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 4);
    assert_eq!(fs::read_to_string(&entry).unwrap(), html);

    fs::write(entry, HTML).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 5);
    fs::remove_file(next).unwrap();
    fs::write(theme.join("shell.json"), "{").unwrap();
    assert_idle(&mut watch);
}

#[test]
fn standalone_library_edit_is_admitted_under_startup_watches_and_unused_sources_are_compared() {
    let (fixture, mut options) = options();
    let base = install(&fixture);
    let entry = fixture.0.join("desktop.html");
    let html = HTML.replace("</head>", &format!("{IMPORT}</head>"));
    fs::write(&entry, html).unwrap();
    options.manifest = ValidatedManifest::load_html(&entry).unwrap();
    let source = base.join("pair.html");
    let latest = PAIR.replace("20px", "17px");
    fs::write(&source, &latest).unwrap();
    let (mut state, mut watch) = start_watch(options);
    assert!(
        state.surfaces[0]
            .runtime
            .as_ref()
            .unwrap()
            .component_instances()
            .is_empty()
    );
    assert_eq!(state.clock.declaration_count(), 1);
    fs::write(&source, latest).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 1, "startup must have read latest bytes");

    // Same-length, same rendered result. Equality is over input bytes, not
    // just projected resources, export names or decoded pixels.
    fs::write(&source, PAIR).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 2);
    fs::write(base.join("pair.css"), CSS.replace("#ff0000", "#FF0000")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 3);
    fs::write(base.join("mark.svg"), SVG.replace("#7c9cff", "#7C9CFF")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 4);
    fs::write(base.join("shell.json"), BASE.replace("    ", "  \n ")).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(generation(&state), 5);
    assert_eq!(state.clock.declaration_count(), 1);
    assert_idle(&mut watch);
}

struct ExpectedMarks {
    level: &'static str,
    wide: bool,
    swatch: [u8; 4],
    raster: [u8; 4],
    vector: [u8; 4],
}

impl ExpectedMarks {
    fn check(&self, state: &mut State, closed: u64, version: u64) {
        let snapshot = Arc::clone(state.active_manifest().unwrap().snapshot());
        assert_eq!(snapshot.packages().len(), 3);
        assert_eq!(state.clock.declaration_count(), 4);
        assert_eq!(state.clock.summary().timer_descriptors, 1);
        for surface in &mut state.surfaces {
            assert!(Arc::ptr_eq(
                surface.package_snapshot.as_ref().unwrap(),
                &snapshot
            ));
            assert!(!surface.scheduler.frame_callback_outstanding());
            assert!(!surface.scheduler.dirty());
            assert_eq!(surface.mapped, surface.owner != closed);
            let live = surface.runtime.as_mut().unwrap();
            assert_eq!(live.component_instances().len(), 3);
            let levels = live
                .component_instances()
                .iter()
                .flat_map(|instance| instance.inputs().values())
                .map(|input| input.value().canonical_string())
                .collect::<Vec<_>>();
            assert_eq!(levels, [self.level]);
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
            assert_eq!(pixel(&frame, x + 20, y + 20), self.raster);
            assert_eq!(pixel(&frame, x + 47, y + 15), self.vector);
            assert_eq!(pixel(&frame, x + 84, y + 15), self.swatch);
            assert_eq!(pixel(&frame, x + 95, y + 15) == self.swatch, self.wide);
        }
    }
}

#[test]
fn standalone_library_only_edits_update_both_outputs_but_never_present_a_closed_card() {
    let (fixture, events, mut state) = overlay::start();
    let panel = state.output_instances[0].panel_owner();
    let closed = state.output_instances[1].overlay_owner();
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    overlay::present(&events, &mut state);
    let mut watch = DevelopmentWatch::start(&mut state.active_manifest().unwrap().clone()).unwrap();
    let base = install(&fixture);
    let entry = fixture.0.join("desktop.html");
    let html = with_import(&fs::read_to_string(&entry).unwrap()).replace(
        "</head>",
        "<style>#bar, #details { position:relative }</style></head>",
    );
    fs::write(&entry, &html).unwrap();
    let check =
        |watch: &mut DevelopmentWatch, state: &mut State, version, marks: &ExpectedMarks| {
            // As in the image reload tests, release buffers on behalf of the
            // compositor model. The host handles the actual frame callbacks.
            for surface in &mut state.surfaces {
                if surface.mapped {
                    surface.pool.release(1);
                    assert!(surface.pool.all_released());
                }
            }
            drive(watch, state);
            assert_idle(watch);
            assert_eq!(generation(state), version);
            overlay::present(&events, state);
            marks.check(state, closed, version);
        };
    let mut marks = ExpectedMarks {
        level: "1",
        wide: true,
        swatch: [255, 0, 0, 255],
        raster: [124, 196, 255, 255],
        vector: [124, 156, 255, 255],
    };
    check(&mut watch, &mut state, 2, &marks);
    fs::write(
        base.join("shell.json"),
        BASE.replace("default\":1", "default\":2"),
    )
    .unwrap();
    marks.level = "2";
    check(&mut watch, &mut state, 3, &marks);
    let temp = base.join("save.tmp");
    fs::write(&temp, PAIR.replace("20px", "10px")).unwrap();
    fs::rename(temp, base.join("pair.html")).unwrap();
    marks.wide = false;
    check(&mut watch, &mut state, 4, &marks);
    let sheet = base.join("pair.css");
    fs::write(&sheet, CSS.replace("#ff0000", "#00ff00")).unwrap();
    marks.swatch = [0, 255, 0, 255];
    check(&mut watch, &mut state, 5, &marks);
    fs::write(base.join("badge.png"), ORB).unwrap();
    marks.raster = [245, 247, 255, 255];
    check(&mut watch, &mut state, 6, &marks);
    fs::write(base.join("mark.svg"), SVG.replace("#7c9cff", "#18a04c")).unwrap();
    marks.vector = [24, 160, 76, 255];
    check(&mut watch, &mut state, 7, &marks);
    assert_eq!(fs::read_to_string(&entry).unwrap(), html);
    let previous = serials(&state);
    let clock = state.clock.summary().generation;
    let active = Arc::clone(state.active_manifest().unwrap().snapshot());
    let original = fs::read(&sheet).unwrap();
    fs::write(&sheet, &original).unwrap();
    drive(&mut watch, &mut state);
    assert_eq!(serials(&state), previous, "identical library save");
    assert_eq!(state.clock.summary().generation, clock);

    // An otherwise valid import change cannot slip through an incompatible
    // root edit. Repair just the root; the new library should install once.
    fs::write(&sheet, CSS).unwrap();
    fs::write(
        &entry,
        html.replace(
            "</head>",
            "<style>#close-details {display:none}</style></head>",
        ),
    )
    .unwrap();
    drive(&mut watch, &mut state);
    assert!(Arc::ptr_eq(
        state.active_manifest().unwrap().snapshot(),
        &active
    ));
    assert_eq!(serials(&state), previous);
    assert_eq!(state.clock.summary().generation, clock);
    marks.check(&mut state, closed, 7);
    fs::write(entry, html).unwrap();
    marks.swatch = [255, 0, 0, 255];
    check(&mut watch, &mut state, 8, &marks);
}
