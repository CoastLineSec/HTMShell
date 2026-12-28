use htm_runtime::{
    CLOCK_FORMAT_CONVERSIONS, CLOCK_FORMAT_FLAGS, CLOCK_PUBLIC_ATTRIBUTES,
    COMPONENT_ACTION_REFERENCE_ACTIONS, ClockFormat, ContextualRepeatSource, ItemBindingKey,
    LiveDocument, LiveDocumentKind, LiveRenderRequest, MAX_ACTION_EVENT_BINDINGS_PER_PREPARED_ROOT,
    MAX_ACTION_REFERENCE_VALUES_PER_PREPARED_ROOT, MAX_CANDIDATE_BYTES,
    MAX_COMPONENT_EXPANDED_NODES, MAX_COMPONENT_EXPORTS_PER_GRAPH,
    MAX_COMPONENT_EXPORTS_PER_PACKAGE, MAX_COMPONENT_INPUT_ATTRIBUTES,
    MAX_COMPONENT_INPUT_LITERAL_BYTES, MAX_COMPONENT_INPUT_NAME_BYTES,
    MAX_COMPONENT_INPUT_STRING_BYTES, MAX_COMPONENT_INPUTS, MAX_COMPONENT_INSTANCES_PER_DOCUMENT,
    MAX_COMPONENT_NAME_BYTES, MAX_COMPONENT_NESTING_DEPTH, MAX_COMPONENT_RASTER_DECODED_BYTES,
    MAX_COMPONENT_RASTER_HEIGHT, MAX_COMPONENT_RASTER_PIXELS, MAX_COMPONENT_RASTER_SOURCE_BYTES,
    MAX_COMPONENT_RASTER_WIDTH, MAX_COMPONENT_REFERENCES_PER_DOCUMENT,
    MAX_COMPONENT_RESOURCE_ASSOCIATIONS_PER_PACKAGE, MAX_COMPONENT_RESOURCE_DECLARATIONS,
    MAX_COMPONENT_RESOURCE_NAME_BYTES, MAX_COMPONENT_RESOURCE_PATH_BYTES,
    MAX_COMPONENT_RESOURCE_PATH_COMPONENTS, MAX_COMPONENT_RESOURCE_SNAPSHOT_DECODED_BYTES,
    MAX_COMPONENT_RESOURCE_SOURCES_PER_PACKAGE, MAX_COMPONENT_SLOT_NAME_BYTES, MAX_COMPONENT_SLOTS,
    MAX_COMPONENT_SOURCE_BYTES, MAX_COMPONENT_SOURCE_NODES, MAX_COMPONENT_STYLESHEET_BYTES,
    MAX_COMPONENT_STYLESHEET_FILES_PER_PACKAGE, MAX_COMPONENT_STYLESHEET_PATH_BYTES,
    MAX_COMPONENT_STYLESHEETS, MAX_COMPONENT_SVG_DEPTH, MAX_COMPONENT_SVG_HEIGHT,
    MAX_COMPONENT_SVG_NODES, MAX_COMPONENT_SVG_PATH_SEGMENTS, MAX_COMPONENT_SVG_PIXELS,
    MAX_COMPONENT_SVG_SOURCE_BYTES, MAX_COMPONENT_SVG_WIDTH,
    MAX_CONTEXTUAL_GRAPH_REPEATS_PER_DOCUMENT, MAX_CONTEXTUAL_LINK_GROUP_REPEATS_PER_NODE_TEMPLATE,
    MAX_CONTEXTUAL_LINK_REPEATS_PER_GROUP_TEMPLATE, MAX_CONTEXTUAL_REPEATS_PER_DOCUMENT,
    MAX_CONTEXTUAL_REPEATS_PER_NODE_TEMPLATE, MAX_DEPENDENCY_DEPTH, MAX_DIRECT_DEPENDENCIES,
    MAX_PACKAGE_ALIAS_BYTES, MAX_PACKAGE_ID_BYTES, MAX_PACKAGE_MANIFEST_BYTES,
    MAX_PACKAGES_PER_GRAPH, MAX_PIPEWIRE_ACTIVE_PEAK_STREAMS,
    MAX_PIPEWIRE_AUDIO_CONTROLS_PER_DOCUMENT, MAX_PIPEWIRE_AUDIO_CONTROLS_PER_ITEM,
    MAX_PIPEWIRE_BINDINGS_PER_ITEM, MAX_PIPEWIRE_CHANNEL_BINDINGS_PER_ITEM,
    MAX_PIPEWIRE_CHANNEL_RANGE_CONTROLS_PER_DOCUMENT, MAX_PIPEWIRE_CHANNEL_RANGE_CONTROLS_PER_ITEM,
    MAX_PIPEWIRE_CHANNELS_PER_NODE, MAX_PIPEWIRE_DEFAULT_CONTROLS_PER_DOCUMENT,
    MAX_PIPEWIRE_DEFAULT_CONTROLS_PER_ITEM, MAX_PIPEWIRE_ENABLED_PEAK_MONITORS_PER_DOCUMENT,
    MAX_PIPEWIRE_GRAPH_BINDINGS_PER_ITEM, MAX_PIPEWIRE_LINK_GROUP_REPEAT_DECLARATIONS_PER_DOCUMENT,
    MAX_PIPEWIRE_LINK_GROUPS_PER_PROCESS, MAX_PIPEWIRE_LINK_REPEAT_DECLARATIONS_PER_DOCUMENT,
    MAX_PIPEWIRE_LINKS_PER_PROCESS, MAX_PIPEWIRE_NODES_PER_PROCESS,
    MAX_PIPEWIRE_PEAK_ACTIONS_PER_MONITOR, MAX_PIPEWIRE_PEAK_BINDINGS_PER_MONITOR,
    MAX_PIPEWIRE_PEAK_CHANNEL_BINDINGS_PER_ITEM, MAX_PIPEWIRE_PEAK_CHANNEL_REPEATS_PER_MONITOR,
    MAX_PIPEWIRE_PEAK_CHANNELS_PER_STREAM, MAX_PIPEWIRE_PEAK_DECLARATIONS_PER_TARGET,
    MAX_PIPEWIRE_PEAK_MONITORS_PER_DOCUMENT, MAX_PIPEWIRE_PEAK_MONITORS_PER_ITEM,
    MAX_PIPEWIRE_PERCEPTUAL_VOLUME, MAX_PIPEWIRE_PROPERTY_KEY_BYTES,
    MAX_PIPEWIRE_PROPERTY_KEYS_PER_DOCUMENT, MAX_PIPEWIRE_PROPERTY_KEYS_PER_PROCESS,
    MAX_PIPEWIRE_PROPERTY_LOOKUPS_PER_ITEM, MAX_PIPEWIRE_RELATION_BINDINGS_PER_ITEM,
    MAX_PIPEWIRE_REPEAT_DECLARATIONS_PER_DOCUMENT, MAX_RANGE_CONTROLS_PER_DOCUMENT,
    MAX_RANGE_CONTROLS_PER_ITEM, MAX_RESOURCE_REFERENCE_VALUES_PER_PREPARED_ROOT,
    MAX_STATE_REFERENCE_CONSUMER_BINDINGS_PER_PREPARED_ROOT,
    MAX_STATE_REFERENCE_VALUES_PER_PREPARED_ROOT, MAX_SURFACE_ACTION_REFERENCES,
    MAX_SURFACE_STATE_REFERENCES, PeakBindingKey, RepeatSource, ShellAction, StateBindingKey,
    StateToken, StateValueFormat, StateValueKind, built_in_registry_names,
};
use htm_shell_host::{
    PerformanceDegradationReason, PipeWireAudioChannelPosition, PipeWireNodeDirection,
    PipeWireNodeType, PowerProfile, SurfaceKind, UPowerDeviceState, UPowerDeviceType,
    ValidatedManifest,
};
use std::fs;
use std::path::{Path, PathBuf};

#[path = "documentation/audio_actions.rs"]
mod audio_actions;
#[path = "documentation/power_actions.rs"]
mod power_actions;
#[path = "documentation/readings.rs"]
mod readings;
#[path = "documentation/widget_actions.rs"]
mod widget_actions;
#[path = "documentation/widget_readings.rs"]
mod widget_readings;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

// Check the host's preflight and both actual document loads without services.
fn render_manifest(path: &Path) {
    let manifest = ValidatedManifest::load_live(path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let next = manifest
        .prepare_replacement()
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert_eq!(
        next.snapshot().generation().get(),
        manifest.snapshot().generation().get() + 1
    );
    for surface in &manifest.manifest().surfaces {
        let (kind, height) = match surface.panel() {
            Some(panel) => (LiveDocumentKind::Panel, panel.thickness),
            None => (LiveDocumentKind::TransientOverlay, 960),
        };
        let render = |generation: &ValidatedManifest| {
            let mut document = LiveDocument::load_surface_snapshot(
                generation.snapshot().clone(),
                generation.surface(surface.id()).unwrap(),
                kind,
                1440,
                height,
            )
            .unwrap_or_else(|error| panic!("{} {}: {error}", path.display(), surface.id()));
            let frame = document
                .render_for(LiveRenderRequest::new(1440, height, 120).unwrap())
                .unwrap_or_else(|error| panic!("{} {}: {error}", path.display(), surface.id()));
            assert!(
                frame
                    .premultiplied_rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] != 0),
                "{} {} rendered blank",
                path.display(),
                surface.id()
            );
            (document.document_identity(), frame.premultiplied_rgba)
        };
        let (before, pixels) = render(&manifest);
        let (after, reloaded) = render(&next);
        assert_ne!(before, after);
        assert!(
            pixels == reloaded,
            "{} {} changed after an unchanged reload",
            path.display(),
            surface.id()
        );
    }
}

#[test]
fn all_example_shells_create_and_render_both_live_documents() {
    let mut manifests: Vec<_> = fs::read_dir(workspace_root().join("examples"))
        .unwrap()
        .map(|entry| entry.unwrap().path().join("shell.json"))
        .filter(|path| path.is_file())
        .collect();
    manifests.sort();
    assert!(!manifests.is_empty());
    for path in manifests {
        render_manifest(&path);
    }
}

fn snippet<'a>(page: &'a str, section: &str, language: &str) -> &'a str {
    let section_text = page
        .split_once(&format!("{section}\n"))
        .unwrap()
        .1
        .split("\n## ")
        .next()
        .unwrap();
    section_text
        .split_once(&format!("```{language}\n"))
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("htmshell-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn panel(&self, markup: &str) -> Result<LiveDocument, htm_runtime::RuntimeError> {
        fs::write(
            self.0.join("panel.html"),
            format!(
                r#"<!doctype html><body id="panel-root" style="margin:0">
                {markup}
                <button id="overlay-toggle" data-htm-element="action-button"
                        data-htm-action="overlay.toggle">Details</button></body>"#
            ),
        )
        .unwrap();
        LiveDocument::load_surface_document(
            &self.0,
            "panel.html",
            LiveDocumentKind::Panel,
            480,
            120,
        )
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn single_file_walkthrough_validates_and_recovers_from_an_invalid_edit() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/single-file.md")).unwrap();
    let original = snippet(&page, "Save as desktop.html", "html");
    let example = fs::read_to_string(root.join("examples/single-file/clock.html")).unwrap();
    assert_eq!(original, example.trim_end());

    let scratch = Scratch::new("single-file-walkthrough");
    let path = scratch.0.join("desktop.html");
    fs::write(&path, original).unwrap();
    let initial = ValidatedManifest::load_html(&path).unwrap();
    let format = |entry: &ValidatedManifest| {
        let live = LiveDocument::load_surface_snapshot(
            entry.snapshot().clone(),
            entry.surface("bar").unwrap(),
            LiveDocumentKind::Panel,
            480,
            40,
        )
        .unwrap();
        live.clock_declarations()[0].format.source().to_owned()
    };
    assert_eq!(format(&initial), "%H:%M");
    fs::write(&path, original.replace("%H:%M", "%H:%M:%S")).unwrap();
    let seconds = initial.prepare_replacement().unwrap();
    assert_eq!(format(&seconds), "%H:%M:%S");
    fs::write(&path, original.replace("%H:%M", "%H:%M:%")).unwrap();
    assert!(seconds.prepare_replacement().is_err());
    assert_eq!(format(&seconds), "%H:%M:%S");
    fs::write(&path, original.replace("#162233", "#382252")).unwrap();
    let restored = seconds.prepare_replacement().unwrap();
    assert_eq!(format(&restored), "%H:%M");
}

#[test]
fn adding_the_documented_footer_preserves_both_backgrounds_on_a_conflicting_edit() {
    let page = fs::read_to_string(workspace_root().join("docs/guide/single-file.md")).unwrap();
    let clock = snippet(&page, "Save as desktop.html", "html");
    let footer = snippet(&page, "Add a bottom panel", "html");
    let theme = snippet(&page, "Share a theme, not a layout", "css");
    let html = clock
        .replace("header {", "header, footer {")
        .replace("</body>", &format!("{footer}\n</body>"))
        .replace("</style>", &format!("{theme}\n</style>"));
    let scratch = Scratch::new("two-panel-walkthrough");
    let path = scratch.0.join("desktop.html");
    fs::write(&path, &html).unwrap();
    let initial = ValidatedManifest::load_html(&path).unwrap();
    let check_backgrounds = |entry: &ValidatedManifest, expected: [u8; 4]| {
        for id in ["bar", "status"] {
            let surface = entry.surface(id).unwrap();
            let mut document = LiveDocument::load_surface_snapshot(
                entry.snapshot().clone(),
                surface,
                LiveDocumentKind::Panel,
                480,
                surface.panel().unwrap().thickness,
            )
            .unwrap();
            let frame = document.render().unwrap();
            assert_eq!(frame.premultiplied_rgba[..4], expected, "{id}");
        }
    };
    check_backgrounds(&initial, [0x16, 0x22, 0x33, 255]);
    let recolored = html.replace("#162233", "#382252");
    fs::write(&path, recolored.replace("bottom", "top")).unwrap();
    assert!(initial.prepare_replacement().is_err());
    check_backgrounds(&initial, [0x16, 0x22, 0x33, 255]);
    fs::write(&path, recolored).unwrap();
    check_backgrounds(
        &initial.prepare_replacement().unwrap(),
        [0x38, 0x22, 0x52, 255],
    );
}

#[test]
fn documented_targeted_footer_keeps_a_universal_header_and_requires_restart_to_retarget() {
    use htm_runtime::{ClockTimeZone, OutputScope, PanelEdge};

    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/single-file.md")).unwrap();
    let footer = snippet(&page, "Choose one display", "html");
    let scratch = Scratch::new("targeted-footer");
    let path = scratch.0.join("desktop.html");
    let example =
        fs::read_to_string(root.join("examples/single-file/targeted-footer.html")).unwrap();
    assert!(example.contains(footer));
    fs::write(&path, &example).unwrap();
    let entry = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(entry.watch_inputs(), [PathBuf::from("desktop.html")].into());
    assert_eq!(entry.manifest().surfaces.len(), 2);
    let header = entry.surface("bar").unwrap();
    assert_eq!(header.outputs(), OutputScope::All);
    assert_eq!(header.panel().unwrap().edge, PanelEdge::Top);
    let status = entry.surface("status").unwrap();
    let target = OutputScope::Named("DP-4".into());
    assert_eq!(status.outputs(), target);
    assert_eq!(status.panel().unwrap().edge, PanelEdge::Bottom);
    for (surface, zone, format) in [
        (header, ClockTimeZone::Local, "%H:%M:%S"),
        (status, ClockTimeZone::Utc, "%H:%M"),
    ] {
        let document = LiveDocument::load_surface_snapshot(
            entry.snapshot().clone(),
            surface,
            LiveDocumentKind::Panel,
            480,
            surface.panel().unwrap().thickness,
        )
        .unwrap();
        let clocks = document.clock_declarations();
        assert_eq!(clocks.len(), 1);
        assert_eq!(clocks[0].time_zone, zone);
        assert_eq!(clocks[0].format.source(), format);
    }

    fs::write(&path, example.replace(r#"data-htm-output="DP-4""#, "")).unwrap();
    assert!(entry.prepare_replacement().is_err());
    assert_eq!(status.outputs(), target);
    let restarted = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(
        restarted.surface("status").unwrap().outputs(),
        OutputScope::All
    );
}

#[test]
fn single_file_details_walkthrough_and_example_have_working_controls() {
    use htm_runtime::{ClockTimeZone, LiveAction, OutputScope, OverlayKeyboard};

    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/single-file.md")).unwrap();
    let clock = snippet(&page, "Save as desktop.html", "html");
    let surfaces = snippet(&page, "Open a Details card", "html");
    let css = snippet(&page, "Open a Details card", "css");
    let (head, body) = clock.split_once("<body>").unwrap();
    let (_, tail) = body.split_once("</body>").unwrap();
    let walkthrough = format!("{head}<body>{surfaces}</body>{tail}")
        .replace("</style>", &format!("{css}\n</style>"));
    let example = fs::read_to_string(root.join("examples/single-file/details.html")).unwrap();

    for (name, html) in [("details-guide", walkthrough), ("details-example", example)] {
        let scratch = Scratch::new(name);
        let path = scratch.0.join("desktop.html");
        fs::write(&path, html).unwrap();
        let entry = ValidatedManifest::load_html(&path).unwrap();
        assert_eq!(entry.watch_inputs(), [PathBuf::from("desktop.html")].into());
        assert_eq!(entry.manifest().surfaces.len(), 2);
        let panel = entry.surface("bar").unwrap();
        let card = entry.surface("details").unwrap();
        assert_eq!(panel.standalone_overlay_target(), Some("details"));
        let overlay = card.overlay().unwrap();
        assert!(!overlay.initially_open);
        assert_eq!(overlay.keyboard_interactivity, OverlayKeyboard::OnDemand);

        for (surface, kind, height, id, action, zone) in [
            (
                panel,
                LiveDocumentKind::Panel,
                panel.panel().unwrap().thickness,
                "open-details",
                LiveAction::ToggleOverlay,
                ClockTimeZone::Local,
            ),
            (
                card,
                LiveDocumentKind::TransientOverlay,
                480,
                "close-details",
                LiveAction::CloseOverlay,
                ClockTimeZone::Utc,
            ),
        ] {
            assert_eq!(surface.outputs(), OutputScope::All);
            let mut live = LiveDocument::load_surface_snapshot(
                entry.snapshot().clone(),
                surface,
                kind,
                480,
                height,
            )
            .unwrap();
            let clocks = live.clock_declarations();
            assert_eq!(clocks.len(), 1);
            let clock = &clocks[0];
            assert_eq!(clock.time_zone, zone);
            let text = match clock.format.source() {
                "%H:%M" => "23:59",
                "%H:%M:%S" => "23:59:59",
                "UTC %H:%M:%S" => "UTC 23:59:59",
                other => panic!("unexpected format {other}"),
            };
            live.apply_clock_output(&clock.id, text, "2026-09-30T23:59:59+00:00", true)
                .unwrap();
            let frame = live.render().unwrap();
            let [region] = frame.input_regions.as_slice() else {
                panic!("{name} {id}: expected a single input rectangle");
            };
            assert!(region.x > 0.0 && region.x + region.width < 480.0);
            let button = live.element_bounds(id).unwrap();
            let x = button.x + button.width / 2.0;
            let y = button.y + button.height / 2.0;
            assert!((region.x..region.x + region.width).contains(&x));
            assert!((region.y..region.y + region.height).contains(&y));
            live.pointer_move(f64::from(x), f64::from(y)).unwrap();
            live.pointer_primary(true).unwrap();
            live.pointer_primary(false).unwrap();
            assert_eq!(live.take_action(), Some(action), "{name} {id}");
            if kind == LiveDocumentKind::TransientOverlay {
                assert_eq!(frame.premultiplied_rgba[3], 0, "opaque card exterior");
                live.keyboard_traverse(false).unwrap();
                live.keyboard_activate().unwrap();
                assert_eq!(live.take_action(), Some(LiveAction::CloseOverlay));
            }
        }
    }
}

#[test]
fn linked_theme_walkthrough_matches_the_example_and_recovers_without_an_html_edit() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/single-file.md")).unwrap();
    let link = snippet(&page, "Link a local stylesheet", "html");
    let original = fs::read_to_string(root.join("examples/single-file/details.html")).unwrap();
    let (head, rest) = original.split_once("<style>").unwrap();
    let (css, body) = rest.split_once("</style>").unwrap();
    let html = fs::read_to_string(root.join("examples/modular/details.html")).unwrap();
    let theme = fs::read_to_string(root.join("examples/modular/theme.css")).unwrap();
    assert_eq!(html, format!("{head}{link}{body}"));
    assert!(
        theme
            .lines()
            .map(str::trim_start)
            .eq(css.trim().lines().map(str::trim_start))
    );

    let scratch = Scratch::new("linked-theme-walkthrough");
    let entry = scratch.0.join("details.html");
    let sheet = scratch.0.join("theme.css");
    let renamed = scratch.0.join("theme-old.css");
    fs::write(&entry, html).unwrap();
    fs::write(&sheet, &theme).unwrap();
    let original = ValidatedManifest::load_html(&entry).unwrap();
    assert_eq!(
        original.watch_inputs(),
        [PathBuf::from("details.html"), PathBuf::from("theme.css")].into()
    );

    let check_buttons = |manifest: &ValidatedManifest, color: [u8; 4]| {
        for (id, button, kind, height) in [
            ("bar", "open-details", LiveDocumentKind::Panel, 60),
            (
                "details",
                "close-details",
                LiveDocumentKind::TransientOverlay,
                480,
            ),
        ] {
            let mut live = LiveDocument::load_surface_snapshot(
                manifest.snapshot().clone(),
                manifest.surface(id).unwrap(),
                kind,
                640,
                height,
            )
            .unwrap();
            let frame = live.render().unwrap();
            // Sample the solid fill, away from the rounded corners and label.
            let rect = live.element_bounds(button).unwrap();
            let x = rect.x as u32 + 12;
            let y = (rect.y + rect.height / 2.0) as u32;
            let offset = ((y * frame.buffer_width + x) * 4) as usize;
            assert_eq!(
                &frame.premultiplied_rgba[offset..offset + 4],
                &color,
                "{id}"
            );
        }
    };
    let cyan = [0x97, 0xe6, 0xef, 255];
    let pink = [0xff, 0x80, 0xde, 255];
    check_buttons(&original, cyan);
    fs::write(&sheet, theme.replace("#97e6ef", "#ff80de")).unwrap();
    let recolored = original.prepare_replacement().unwrap();
    check_buttons(&recolored, pink);
    fs::rename(&sheet, &renamed).unwrap();
    assert!(recolored.prepare_replacement().is_err());
    check_buttons(&recolored, pink);
    fs::write(&renamed, theme).unwrap();
    fs::rename(&renamed, &sheet).unwrap();
    check_buttons(&recolored.prepare_replacement().unwrap(), cyan);
}

#[test]
fn local_image_walkthrough_shares_the_mark_and_recolors_the_compass() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/single-file.md")).unwrap();
    let image = snippet(&page, "Show a local image", "html");
    let examples = root.join("examples/images");
    let scratch = Scratch::new("local-image-walkthrough");
    fs::create_dir(scratch.0.join("assets")).unwrap();
    let copy = |path: &str| {
        fs::copy(examples.join(path), scratch.0.join(path)).unwrap();
    };

    // The minimal example should need only the PNG, even when copied alone.
    copy("image.html");
    let entry = scratch.0.join("image.html");
    assert!(fs::read_to_string(&entry).unwrap().contains(image));
    assert!(ValidatedManifest::load_html(&entry).is_err());
    copy("assets/mark.png");
    let minimal = ValidatedManifest::load_html(&entry).unwrap();
    assert_eq!(minimal.manifest().surfaces.len(), 1);

    let check_images = |manifest: &ValidatedManifest, pink: bool| {
        for surface in &manifest.manifest().surfaces {
            let (kind, height) = match surface.panel() {
                Some(panel) => (LiveDocumentKind::Panel, panel.thickness),
                None => (LiveDocumentKind::TransientOverlay, 480),
            };
            let mut live = LiveDocument::load_surface_snapshot(
                manifest.snapshot().clone(),
                surface,
                kind,
                640,
                height,
            )
            .unwrap();
            let frame = live.render().unwrap();
            let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
            // Coral occurs only in the PNG. Pink is the edited SVG fill,
            // distinct from the gold also used for the theme's UTC labels.
            assert!(pixels.contains(&[255, 107, 107, 255]), "{}", surface.id());
            assert_eq!(
                pixels.contains(&[255, 66, 220, 255]),
                pink,
                "{}",
                surface.id()
            );
        }
    };
    check_images(&minimal, false);

    for file in ["meridian.html", "theme.css", "assets/compass.svg"] {
        copy(file);
    }
    let atlas = ValidatedManifest::load_html(scratch.0.join("meridian.html")).unwrap();
    assert_eq!(atlas.manifest().surfaces.len(), 3);
    assert_eq!(
        atlas.watch_inputs(),
        [
            "meridian.html",
            "theme.css",
            "assets/mark.png",
            "assets/compass.svg",
        ]
        .map(PathBuf::from)
        .into()
    );
    check_images(&atlas, false);
    let compass = scratch.0.join("assets/compass.svg");
    let svg = fs::read_to_string(&compass).unwrap();
    fs::write(&compass, svg.replace("#ffcf84", "#ff42dc")).unwrap();
    let pink = atlas.prepare_replacement().unwrap();
    check_images(&pink, true);

    let mark = scratch.0.join("assets/mark.png");
    let backup = scratch.0.join("assets/backup.png");
    fs::rename(&mark, &backup).unwrap();
    assert!(pink.prepare_replacement().is_err());
    check_images(&pink, true);
    fs::rename(backup, mark).unwrap();
    fs::write(compass, svg).unwrap();
    check_images(&pink.prepare_replacement().unwrap(), false);
}

fn widget_surface(entry: &ValidatedManifest, id: &str, width: u32) -> LiveDocument {
    let surface = entry.surface(id).unwrap();
    let (kind, height) = match surface.panel() {
        Some(panel) => (LiveDocumentKind::Panel, panel.thickness),
        None => (LiveDocumentKind::TransientOverlay, 480),
    };
    LiveDocument::load_surface_snapshot(entry.snapshot().clone(), surface, kind, width, height)
        .unwrap()
}

#[test]
fn image_walkthrough_slot_and_reference_show_the_same_favorite() {
    let root = workspace_root();
    let guide = fs::read_to_string(root.join("docs/guide/widget-images.md")).unwrap();
    let html = snippet(&guide, "Pass one image", "html");
    let source = root.join("examples/widget-images");
    assert_eq!(
        html,
        fs::read_to_string(source.join("minimal.html"))
            .unwrap()
            .trim()
    );
    let scratch = Scratch::new("widget-image");
    fs::create_dir(scratch.0.join("assets")).unwrap();
    let star = "assets/star.svg";
    fs::copy(source.join(star), scratch.0.join(star)).unwrap();
    let paint = |contents: &str, usages| {
        let path = scratch.0.join("minimal.html");
        fs::write(&path, contents).unwrap();
        let entry = ValidatedManifest::load_html(path).unwrap();
        let mut doc = widget_surface(&entry, "bar", 360);
        assert_eq!(doc.component_resource_usages().len(), usages);
        let frame = doc.render().unwrap();
        assert!(frame.input_regions.is_empty());
        assert!(
            frame
                .premultiplied_rgba
                .as_chunks::<4>()
                .0
                .contains(&[255, 207, 132, 255])
        );
        frame.premultiplied_rgba
    };
    let mut snippets = guide
        .split("## Pass one image")
        .next()
        .unwrap()
        .split("```html\n")
        .skip(1)
        .map(|s| s.split_once("\n```").unwrap().0);
    let mut slotted = html.to_owned();
    let template =
        html.find("<template").unwrap()..html.find("</template>").unwrap() + "</template>".len();
    slotted.replace_range(template, snippets.next().unwrap());
    let content = slotted.find("<htm-resource").unwrap()
        ..slotted.find("</htm-use>").unwrap() + "</htm-use>".len();
    slotted.replace_range(content, snippets.next().unwrap());
    assert!(paint(&slotted, 0) == paint(html, 1));
}

#[test]
fn orbit_keeps_caller_icons_through_two_forwards_and_image_only_recovery() {
    let scratch = Scratch::new("widget-orbit");
    let source = workspace_root().join("examples/widget-images");
    let files = [
        "desktop.html",
        "theme.css",
        "dials/shell.json",
        "dials/widgets.html",
        "dials/widgets.css",
        "assets/star.svg",
        "assets/orb.png",
    ];
    for file in files {
        let dst = scratch.0.join(file);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::copy(source.join(file), dst).unwrap();
    }
    let original = ValidatedManifest::load_html(scratch.0.join("desktop.html")).unwrap();
    assert_eq!(original.watch_inputs(), files.map(PathBuf::from).into());
    let check = |entry: &ValidatedManifest, pink| {
        for (id, clocks, buttons, values) in
            [("bar", 1, 1, 4), ("status", 0, 0, 2), ("details", 2, 1, 6)]
        {
            let mut doc = widget_surface(entry, id, 640);
            assert_eq!(
                entry
                    .surface(id)
                    .unwrap()
                    .prepared_document()
                    .unwrap()
                    .stats()
                    .resource_reference_values,
                values
            );
            assert_eq!(doc.component_resource_usages().len(), 2);
            assert_eq!(doc.clock_declarations().len(), clocks);
            let frame = doc.render().unwrap();
            assert_eq!(frame.input_regions.len(), buttons);
            let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
            assert!(pixels.contains(&[124, 196, 255, 255]), "{id}: PNG");
            assert_eq!(pixels.contains(&[255, 66, 220, 255]), pink, "{id}: SVG");
        }
    };
    check(&original, false);
    let svg = scratch.0.join("assets/star.svg");
    fs::write(
        &svg,
        fs::read_to_string(&svg)
            .unwrap()
            .replace("#ffcf84", "#ff42dc"),
    )
    .unwrap();
    let pink = original.prepare_replacement().unwrap();
    check(&pink, true);
    let png = scratch.0.join("assets/orb.png");
    let backup = scratch.0.join("assets/backup.png");
    fs::rename(&png, &backup).unwrap();
    assert!(pink.prepare_replacement().is_err());
    check(&pink, true);
    fs::rename(backup, png).unwrap();
    check(&pink.prepare_replacement().unwrap(), true);
}

const HARBOR_FILES: [&str; 7] = [
    "harbor/shell.json",
    "harbor/widgets.html",
    "harbor/widgets.css",
    "harbor/signal.svg",
    "harbor/beacons/shell.json",
    "harbor/beacons/light.html",
    "harbor/beacons/mark.png",
];

fn copy_harbor(name: &str, files: &[&str]) -> Scratch {
    let source = workspace_root().join("examples/widget-library");
    let scratch = Scratch::new(name);
    fs::create_dir_all(scratch.0.join("harbor/beacons")).unwrap();
    for file in HARBOR_FILES.iter().chain(files) {
        fs::copy(source.join(file), scratch.0.join(file)).unwrap();
    }
    assert!(!scratch.0.join("shell.json").exists());
    scratch
}

#[test]
fn harbor_inline_and_imported_clocks_paint_identically() {
    let scratch = copy_harbor("harbor-clock", &["inline.html", "imported.html"]);
    let page = fs::read_to_string(workspace_root().join("docs/guide/widget-libraries.md")).unwrap();
    let html = fs::read_to_string(scratch.0.join("imported.html")).unwrap();
    for section in ["Add a label to an existing panel", "Import a clock"] {
        for line in snippet(&page, section, "html").lines() {
            assert!(html.contains(line.trim()), "missing {line}");
        }
    }
    let render = |file: &str| {
        let entry = ValidatedManifest::load_html(scratch.0.join(file)).unwrap();
        let mut panel = widget_surface(&entry, "bar", 480);
        assert_eq!(panel.component_instances().len(), 1);
        assert!(panel.component_resource_usages().is_empty());
        let clocks = panel.clock_declarations();
        assert_eq!(clocks.len(), 1);
        panel
            .apply_clock_output(&clocks[0].id, "12:34:56", "2026-09-30T12:34:56Z", true)
            .unwrap();
        let frame = panel.render().unwrap();
        assert!(frame.input_regions.is_empty());
        let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
        assert!(pixels.contains(&[255, 180, 130, 255]), "{file}: accent");
        frame.premultiplied_rgba
    };
    assert!(render("inline.html") == render("imported.html"));
}

#[test]
fn harbor_desktop_keeps_images_and_controls_through_library_recovery() {
    let files = ["desktop.html", "theme.css"];
    let scratch = copy_harbor("harbor-desktop", &files);
    let entry = ValidatedManifest::load_html(scratch.0.join("desktop.html")).unwrap();
    assert_eq!(
        entry.watch_inputs(),
        HARBOR_FILES
            .iter()
            .chain(&files)
            .map(PathBuf::from)
            .collect()
    );
    let check = |generation: &ValidatedManifest, pink: bool| {
        for (id, clocks, controls) in [("bar", 1, 1), ("status", 0, 0), ("details", 1, 1)] {
            let mut document = widget_surface(generation, id, 640);
            assert_eq!(document.component_resource_usages().len(), 2);
            assert_eq!(document.clock_declarations().len(), clocks);
            let frame = document.render().unwrap();
            let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
            assert!(pixels.contains(&[124, 196, 255, 255]), "{id}: PNG");
            assert_eq!(pixels.contains(&[255, 66, 220, 255]), pink, "{id}: SVG");
            assert_eq!(frame.input_regions.len(), controls, "{id}");
        }
    };
    check(&entry, false);
    let svg = scratch.0.join("harbor/signal.svg");
    let backup = scratch.0.join("harbor/signal-backup.svg");
    fs::rename(&svg, &backup).unwrap();
    assert!(entry.prepare_replacement().is_err());
    check(&entry, false);
    let markup = fs::read_to_string(backup).unwrap();
    fs::write(svg, markup.replace("#ffb482", "#ff42dc")).unwrap();
    check(&entry.prepare_replacement().unwrap(), true);
}

#[test]
fn minimal_widget_walkthrough_paints_like_two_handwritten_labels() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/widgets.md")).unwrap();
    let html = snippet(&page, "Start with a slot", "html");
    let file = fs::read_to_string(root.join("examples/widgets/minimal.html")).unwrap();
    assert_eq!(html, file.trim());
    let scratch = Scratch::new("widget-minimal");
    let path = scratch.0.join("desktop.html");
    let render = |html: &str, uses: usize| {
        fs::write(&path, html).unwrap();
        let entry = ValidatedManifest::load_html(&path).unwrap();
        assert_eq!(entry.watch_inputs(), [PathBuf::from("desktop.html")].into());
        let mut panel = widget_surface(&entry, "bar", 480);
        assert_eq!(panel.component_instances().len(), uses);
        assert!(panel.clock_declarations().is_empty());
        let frame = panel.render().unwrap();
        assert!(frame.input_regions.is_empty());
        frame.premultiplied_rgba
    };
    let (_, body) = html.split_once("<body").unwrap();
    let handwritten = format!("<!doctype html><body{body}")
        .replace(r#"<htm-use component="note-chip">"#, "<strong>")
        .replace("</htm-use>", "</strong>")
        .replace("<strong></strong>", "<strong>Ready</strong>");
    let expected = render(&handwritten, 0);
    assert!(render(html, 2) == expected);
    let commented = html.replace("></htm-use>", ">\n  <!-- empty -->\n</htm-use>");
    assert!(render(&commented, 2) == expected);
    assert!(render(&commented.replace("<!-- empty -->", "Hello"), 2) != expected);
}

#[test]
fn twins_walkthrough_edits_both_widgets_and_keeps_their_distinct_inputs() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/widgets.md")).unwrap();
    let html = fs::read_to_string(root.join("examples/widgets/twins.html")).unwrap();
    for section in ["Give each copy its own time and color", "Supply both slots"] {
        for line in snippet(&page, section, "html").lines() {
            assert!(html.contains(line.trim()), "missing {line}");
        }
    }
    let scratch = Scratch::new("widget-twins");
    let path = scratch.0.join("desktop.html");
    fs::write(&path, &html).unwrap();
    let first = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(first.watch_inputs(), [PathBuf::from("desktop.html")].into());
    let check = |entry: &ValidatedManifest, background: [u8; 4], right: &str| {
        let mut panel = widget_surface(entry, "bar", 480);
        assert_eq!(panel.component_instances().len(), 4);
        let values: Vec<_> = panel
            .component_instances()
            .iter()
            .flat_map(|instance| instance.inputs().values())
            .map(|input| input.value().canonical_string())
            .collect();
        assert_eq!(values, ["1", "LOCAL", right, "UTC"]);
        let clocks = panel.clock_declarations();
        assert_eq!(clocks.len(), 2);
        for clock in clocks {
            let (format, time) = match clock.id.html_id.as_str() {
                "local-time" => ("%H:%M:%S", "12:34:56"),
                "utc-time" => ("%H:%M", "17:34"),
                id => panic!("unexpected Clock {id}"),
            };
            assert_eq!(clock.format.source(), format);
            panel
                .apply_clock_output(&clock.id, time, "2026-09-30T17:34:56Z", true)
                .unwrap();
        }
        let frame = panel.render().unwrap();
        assert!(frame.input_regions.is_empty());
        let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
        for (left, accent) in [(0, [121, 237, 211, 255]), (240, [255, 194, 135, 255])] {
            let paints = |color| {
                pixels
                    .as_chunks::<480>()
                    .0
                    .iter()
                    .any(|row| row[left..left + 240].contains(&color))
            };
            assert!(paints(accent) && paints(background), "chip at {left}");
        }
        let local = panel.element_bounds("local-time").unwrap();
        let utc = panel.element_bounds("utc-time").unwrap();
        assert!(local.width > 0.0 && local.x + local.width < utc.x);
        assert!(utc.width > 0.0 && utc.x + utc.width <= 480.0);
    };
    check(&first, [16, 23, 41, 255], "2");
    let edited = html.replace("#101729", "#442458");
    fs::write(&path, &edited).unwrap();
    let purple = first.prepare_replacement().unwrap();
    check(&purple, [68, 36, 88, 255], "2");
    let change_index = |new: &str| {
        fs::write(
            &path,
            edited.replace("input-index=\"2\"", &format!("input-index=\"{new}\"")),
        )
        .unwrap();
    };
    change_index("two");
    assert!(purple.prepare_replacement().is_err());
    check(&purple, [68, 36, 88, 255], "2");
    change_index("3");
    check(
        &purple.prepare_replacement().unwrap(),
        [68, 36, 88, 255],
        "3",
    );
}

#[test]
fn meridian_relay_renders_the_two_widget_images_on_all_three_surfaces() {
    let examples = workspace_root().join("examples/widgets");
    let scratch = Scratch::new("widget-relay");
    let files = [
        "meridian.html",
        "theme.css",
        "assets/mark.png",
        "assets/compass.svg",
    ];
    fs::create_dir(scratch.0.join("assets")).unwrap();
    for file in files {
        fs::copy(examples.join(file), scratch.0.join(file)).unwrap();
    }
    let entry = ValidatedManifest::load_html(scratch.0.join("meridian.html")).unwrap();
    assert_eq!(entry.watch_inputs(), files.map(PathBuf::from).into());
    // The theme also uses gold, so check the actual SVG with a distinctive color.
    let svg = scratch.0.join("assets/compass.svg");
    let markup = fs::read_to_string(&svg).unwrap();
    fs::write(svg, markup.replace("#ffcf84", "#ff42dc")).unwrap();
    let pink = entry.prepare_replacement().unwrap();
    for (surface, clocks, controls) in [("bar", 1, 1), ("status", 0, 0), ("details", 1, 1)] {
        for (generation, recolored) in [(&entry, false), (&pink, true)] {
            let mut document = widget_surface(generation, surface, 640);
            assert_eq!(document.component_resource_usages().len(), 2);
            assert_eq!(document.clock_declarations().len(), clocks);
            let frame = document.render().unwrap();
            let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
            assert!(pixels.contains(&[255, 107, 107, 255]), "{surface}: PNG");
            assert_eq!(
                pixels.contains(&[255, 66, 220, 255]),
                recolored,
                "{surface}: SVG"
            );
            assert_eq!(frame.input_regions.len(), controls, "{surface}");
        }
    }
}

#[test]
fn two_panel_examples_keep_their_documented_settings_when_copied_alone() {
    use htm_runtime::PanelEdge;

    let examples = workspace_root().join("examples/single-file");
    for (file, top, bottom, reserve_bottom) in [
        ("two-panels.html", 40, 32, false),
        ("meridian-duo.html", 52, 36, true),
    ] {
        let scratch = Scratch::new(file);
        let path = scratch.0.join("desktop.html");
        fs::copy(examples.join(file), &path).unwrap();
        let entry = ValidatedManifest::load_html(&path).unwrap();
        assert_eq!(entry.watch_inputs(), [PathBuf::from("desktop.html")].into());
        assert_eq!(entry.manifest().surfaces.len(), 2);
        for (id, edge, height, reserve) in [
            ("bar", PanelEdge::Top, top, true),
            ("status", PanelEdge::Bottom, bottom, reserve_bottom),
        ] {
            let panel = entry.surface(id).unwrap().panel().unwrap();
            assert_eq!(panel.edge, edge);
            assert_eq!(panel.thickness, height);
            assert_eq!(panel.reserve_space, reserve);
        }
    }
}

#[test]
fn single_file_examples_render_clock_text_without_companion_files_or_controls() {
    use htm_runtime::{ClockTimeZone, PanelEdge};

    let examples = workspace_root().join("examples/single-file");
    for (file, height, count) in [("clock.html", 40, 1), ("polished-clock.html", 52, 3)] {
        let scratch = Scratch::new(file);
        let path = scratch.0.join("desktop.html");
        fs::copy(examples.join(file), &path).unwrap();
        let entry = ValidatedManifest::load_html(&path).unwrap();
        assert_eq!(entry.watch_inputs(), [PathBuf::from("desktop.html")].into());
        assert_eq!(entry.manifest().surfaces.len(), 1);
        let surface = entry.surface("bar").unwrap();
        let panel = surface.panel().unwrap();
        assert_eq!(panel.edge, PanelEdge::Top);
        assert!(panel.reserve_space);
        assert_eq!(panel.thickness, height);
        for width in [480, 1440] {
            let mut live = LiveDocument::load_surface_snapshot(
                entry.snapshot().clone(),
                surface,
                LiveDocumentKind::Panel,
                width,
                height,
            )
            .unwrap();
            let blank = live.render().unwrap();
            let clocks = live.clock_declarations();
            assert_eq!(clocks.len(), count);
            // Supply fixed projections as the native Clock service would. No wall
            // time, compositor or system-local time zone is needed for this test.
            for clock in clocks {
                let (text, zone) = match clock.id.html_id.as_str() {
                    "local-date" => ("Wed, Sep 30", ClockTimeZone::Local),
                    "local-time" => ("23:59", ClockTimeZone::Local),
                    "utc-time" => ("23:59", ClockTimeZone::Utc),
                    other => panic!("unexpected clock {other}"),
                };
                assert!(clock.enabled);
                assert_eq!(clock.time_zone, zone);
                live.apply_clock_output(&clock.id, text, "2026-09-30T23:59:00+00:00", true)
                    .unwrap();
            }
            let frame = live.render().unwrap();
            assert!(frame.input_regions.is_empty());
            assert!(frame.interactive_region.is_none());
            assert_eq!(live.measurements().action_count, 0);
            // Look for newly painted light text in each expected area, not
            // merely an opaque background or an element in the document.
            let mut ink = [0; 3];
            for (i, (before, after)) in blank
                .premultiplied_rgba
                .as_chunks::<4>()
                .0
                .iter()
                .zip(frame.premultiplied_rgba.as_chunks::<4>().0)
                .enumerate()
            {
                if before != after && after[..3].iter().all(|&c| c > 180) {
                    let x = i % width as usize;
                    ink[3 * x / width as usize] += 1;
                }
            }
            assert!(ink[1] > 0, "{file} at {width}: local clock not visible");
            if count == 3 {
                assert!(
                    ink[0] > 0 && ink[2] > 0,
                    "{file} at {width}: date or UTC missing"
                );
            }
        }
    }
}

fn first_shell_fixture(name: &str) -> Scratch {
    let root = workspace_root();
    let scratch = Scratch::new(name);
    let path = &scratch.0;
    let page = fs::read_to_string(root.join("docs/guide/first-shell.md")).unwrap();
    let manifest = path.join("shell.json");
    let json = snippet(&page, "Manifest", "json");
    let panel = snippet(&page, "Panel HTML", "html");
    fs::write(&manifest, json).unwrap();
    fs::write(path.join("panel.html"), panel).unwrap();
    fs::write(
        path.join("overlay.html"),
        snippet(&page, "Overlay HTML", "html"),
    )
    .unwrap();
    fs::write(path.join("style.css"), snippet(&page, "CSS", "css")).unwrap();
    fs::create_dir(path.join("assets")).unwrap();
    fs::copy(
        root.join("examples/static-panel/assets/htmshell-icon.png"),
        path.join("assets/htmshell-icon.png"),
    )
    .unwrap();
    scratch
}

#[test]
fn first_shell_overlay_buttons_hit_their_painted_positions() {
    use htm_runtime::LiveAction;

    let scratch = first_shell_fixture("first-shell-buttons");
    let manifest = ValidatedManifest::load_live(scratch.0.join("shell.json")).unwrap();
    let mut overlay = LiveDocument::load_surface_snapshot(
        manifest.snapshot().clone(),
        manifest.surface("overlay").unwrap(),
        LiveDocumentKind::TransientOverlay,
        1440,
        960,
    )
    .unwrap();
    overlay
        .apply_bound_text(&[
            (StateBindingKey::OverlayStatus, "Overlay: open".into()),
            (
                StateBindingKey::OverlayActivationCount,
                "Activations: 0".into(),
            ),
        ])
        .unwrap();
    let frame = overlay.render().unwrap();
    let alpha = |x: f32, y: f32| {
        let pixel = y as usize * frame.buffer_width as usize + x as usize;
        frame.premultiplied_rgba[4 * pixel + 3]
    };
    for (id, action) in [
        ("overlay-action", LiveAction::ActivateOverlay),
        ("overlay-close", LiveAction::CloseOverlay),
    ] {
        let bounds = overlay.element_bounds(id).unwrap();
        let x = bounds.x + bounds.width / 2.0;
        let y = bounds.y + bounds.height / 2.0;
        assert!(
            frame.input_regions.iter().any(|region| {
                (region.x..region.x + region.width).contains(&x)
                    && (region.y..region.y + region.height).contains(&y)
            }),
            "{id} center outside the overlay input region"
        );
        // The buttons are opaque. Counting the card's padding twice moved
        // both targets onto the translucent card background instead.
        assert_eq!(alpha(x, y), 255, "{id} center");
        assert!(
            (1..255).contains(&alpha(x + 24.0, y + 24.0)),
            "{id} padding"
        );
        for (offset, expected) in [(0.0, Some(action)), (24.0, None)] {
            overlay
                .pointer_move(f64::from(x + offset), f64::from(y + offset))
                .unwrap();
            overlay.pointer_primary(true).unwrap();
            overlay.pointer_primary(false).unwrap();
            assert_eq!(overlay.take_action(), expected, "{id} offset {offset}");
        }
    }
}

#[test]
fn first_shell_and_component_walkthroughs_render_as_written() {
    let root = workspace_root();
    let scratch = first_shell_fixture("first-shell");
    let path = &scratch.0;
    let manifest = path.join("shell.json");
    let json = fs::read_to_string(&manifest).unwrap();
    let panel = fs::read_to_string(path.join("panel.html")).unwrap();
    render_manifest(&manifest);

    let guide = fs::read_to_string(root.join("docs/guide/components.md")).unwrap();
    let reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/README.md")).unwrap();
    let library = path.join("controls");
    fs::create_dir_all(library.join("components")).unwrap();
    fs::write(
        library.join("shell.json"),
        snippet(&guide, "Export a definition", "json"),
    )
    .unwrap();
    fs::write(
        library.join("components/status-card.html"),
        snippet(&guide, "Define a template", "html"),
    )
    .unwrap();
    fs::create_dir(path.join("components")).unwrap();
    fs::write(
        path.join("components/status-card.html"),
        snippet(&reference, "Component definition", "html"),
    )
    .unwrap();
    let definitions: serde_json::Value =
        serde_json::from_str(snippet(&reference, "Component definition", "json")).unwrap();
    let first: serde_json::Value = serde_json::from_str(&json).unwrap();
    let percentage = "Reusable percentage widget";
    let usage = "Use the percentage widget";
    let widget: serde_json::Value =
        serde_json::from_str(snippet(&guide, percentage, "json")).unwrap();
    fs::write(
        path.join("components/percent-label.html"),
        snippet(&guide, percentage, "html"),
    )
    .unwrap();
    let mut shell = serde_json::json!({
        "version": 2, "package": {"id":"org.example.demo", "kind":"shell"},
        "dependencies": [{"id":"org.example.controls","alias":"controls","path":"controls"}],
        "surfaces": first["surfaces"], "components": definitions["components"]
    });
    shell["components"].as_array_mut().unwrap().push(widget);
    let panel_entry = shell["surfaces"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|surface| surface["kind"] == "panel")
        .unwrap();
    panel_entry["stateReferences"] = serde_json::from_str(snippet(&guide, usage, "json")).unwrap();
    fs::write(&manifest, shell.to_string()).unwrap();
    let uses = format!(
        "{}{}{}{}",
        snippet(&guide, "Instantiate a component", "html"),
        snippet(&guide, "Use a library component", "html"),
        snippet(&reference, "Component use", "html"),
        snippet(&guide, usage, "html")
    );
    let (main, tail) = panel
        .split_once("</main>")
        .expect("first-shell panel has a main element");
    fs::write(
        path.join("panel.html"),
        format!("{main}{uses}</main>{tail}"),
    )
    .unwrap();
    render_manifest(&manifest);

    // A computed but unpainted property is not a CSS load failure. Check
    // both rejection paths on the same otherwise valid component.
    shell["components"][0]["styles"] = serde_json::json!(["card.css"]);
    fs::write(&manifest, shell.to_string()).unwrap();
    let css = path.join("card.css");
    fs::write(&css, "article { outline-offset: 3px; }").unwrap();
    render_manifest(&manifest);
    for (declaration, kind) in [
        (
            "color: not-a-color",
            htm_runtime::PackageErrorKind::ComponentStylesheetParseFailure,
        ),
        (
            "background-image: url(icon.png)",
            htm_runtime::PackageErrorKind::ComponentStylesheetForbiddenUrlResource,
        ),
    ] {
        fs::write(&css, format!("article {{ {declaration}; }}")).unwrap();
        let error = ValidatedManifest::load_live(&manifest).unwrap_err();
        assert_eq!(error.kind(), kind);
    }
}

fn markdown_files(root: &Path) -> Vec<PathBuf> {
    fn visit(directory: &Path, files: &mut Vec<PathBuf>) {
        let mut entries: Vec<_> = fs::read_dir(directory)
            .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
            .map(|entry| entry.expect("directory entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                visit(&path, files);
            } else if path.extension().is_some_and(|extension| extension == "md") {
                files.push(path);
            }
        }
    }

    let mut files = Vec::new();
    visit(root, &mut files);
    files
}

fn public_reference_files(root: &Path) -> Vec<PathBuf> {
    let docs = root.join("docs");
    let mut files = vec![root.join("README.md"), docs.join("README.md")];
    files.extend(markdown_files(&docs.join("architecture")));
    files.extend(markdown_files(&docs.join("guide")));
    files.extend(markdown_files(&docs.join("types")));
    files.sort();
    files
}

fn read_joined(files: &[PathBuf]) -> String {
    files
        .iter()
        .map(|path| {
            fs::read_to_string(path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn documented_name(text: &str, name: &str) -> bool {
    text.contains(&format!("`{name}`")) || text.lines().any(|line| line.trim() == name)
}

fn formatted_decimal(value: u64) -> String {
    let digits = value.to_string();
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(digit);
    }
    formatted
}

fn markdown_targets(text: &str) -> Vec<&str> {
    let mut targets = Vec::new();
    let mut remaining = text;
    while let Some(start) = remaining.find("](") {
        let after = &remaining[start + 2..];
        let Some(end) = after.find(')') else {
            break;
        };
        targets.push(after[..end].trim());
        remaining = &after[end + 1..];
    }
    targets
}

#[test]
fn public_documentation_links_and_example_paths_resolve() {
    let root = workspace_root();
    let docs = root.join("docs");
    let overview = fs::read_to_string(docs.join("README.md")).unwrap();
    let overview_links = markdown_targets(&overview);
    assert!(overview_links.contains(&"guide/README.md"));
    assert!(overview_links.contains(&"architecture/paint-coverage.md"));
    // A page can exist and have valid outgoing links yet be impossible to
    // find from its section index. Check both directions.
    for section in ["guide", "types"] {
        let directory = docs.join(section);
        let index = fs::read_to_string(directory.join("README.md")).unwrap();
        let links = markdown_targets(&index);
        for page in markdown_files(&directory) {
            if !page.ends_with("README.md") {
                let path = page.strip_prefix(&directory).unwrap().to_str().unwrap();
                assert!(links.contains(&path), "{section} index omits {path}");
                if section == "guide" {
                    assert!(
                        overview_links.contains(&format!("guide/{path}").as_str()),
                        "documentation overview omits guide/{path}"
                    );
                }
            }
        }
    }
    let mut files = markdown_files(&docs);
    files.push(root.join("README.md"));

    for file in files {
        let text = fs::read_to_string(&file).expect("Markdown is UTF-8");
        for target in markdown_targets(&text) {
            if target.is_empty()
                || target.starts_with("https://")
                || target.starts_with("http://")
                || target.starts_with("mailto:")
            {
                continue;
            }
            assert!(
                !target.contains(".internal"),
                "{} links to private material: {target}",
                file.display()
            );
            let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
            let resolved = if path.is_empty() {
                file.clone()
            } else {
                file.parent().expect("Markdown parent").join(path)
            };
            assert!(
                resolved.exists(),
                "{} has unresolved link {target}",
                file.display()
            );
            if !anchor.is_empty() {
                // Public anchors target simple, unique Markdown headings.
                let destination = fs::read_to_string(&resolved).unwrap();
                assert!(
                    destination
                        .lines()
                        .filter(|line| line.starts_with('#'))
                        .any(|line| {
                            line.trim_start_matches('#')
                                .trim()
                                .to_ascii_lowercase()
                                .replace(' ', "-")
                                == anchor
                        }),
                    "{} has unresolved heading {target}",
                    file.display()
                );
            }
        }
    }

    for path in [
        "assets/branding/htmshell-logo.png",
        "assets/branding/htmshell-icon.png",
        "examples/static-panel/shell.json",
        "examples/static-panel/panel.html",
        "examples/static-panel/overlay.html",
        "examples/static-panel/style.css",
        "examples/static-panel/assets/shell.svg",
        "examples/static-panel/assets/htmshell-icon.png",
        "examples/static-panel/assets/overlay.svg",
        "examples/bottom-panel/shell.json",
        "examples/bottom-panel/panel.html",
        "examples/bottom-panel/overlay.html",
        "examples/bottom-panel/style.css",
        "examples/themed-buttons/shell.json",
        "examples/themed-buttons/panel.html",
        "examples/themed-buttons/overlay.html",
        "examples/themed-buttons/style.css",
        "examples/themed-buttons/components/theme-button.html",
        "examples/themed-buttons/components/theme-button.css",
        "examples/themed-buttons/assets/spark.svg",
        "examples/clock-panel/shell.json",
        "examples/formatted-clock/shell.json",
        "examples/formatted-clock/panel.html",
        "examples/formatted-clock/overlay.html",
        "examples/formatted-clock/style.css",
        "examples/battery-panel/shell.json",
        "examples/battery-panel/assets/battery.svg",
        "examples/battery-panel/assets/htmshell-icon.png",
        "examples/power/shell.json",
        "examples/power/panel.html",
        "examples/power/overlay.html",
        "examples/power/style.css",
        "examples/power/assets/power.svg",
        "examples/audio-inspector/shell.json",
        "examples/audio-inspector/panel.html",
        "examples/audio-inspector/overlay.html",
        "examples/audio-inspector/style.css",
        "examples/audio-basic/shell.json",
        "examples/audio-basic/index.html",
        "examples/audio-basic/overlay.html",
        "examples/audio-basic/style.css",
        "examples/audio-control-center/shell.json",
        "examples/audio-control-center/panel.html",
        "examples/audio-control-center/overlay.html",
        "examples/audio-control-center/style.css",
        "examples/color-filters/index.html",
        "examples/color-filters/style.css",
        "examples/color-filters/assets/palette.svg",
        "examples/color-filters/assets/alpha-grid.png",
        "examples/package-graph/shell.json",
        "examples/package-graph/index.html",
        "examples/package-graph/panel.html",
        "examples/package-graph/overlay.html",
        "examples/package-graph/style.css",
        "examples/package-graph/packages/controls/shell.json",
        "examples/package-graph/packages/controls/shared/shell.json",
        "examples/package-graph/packages/controls/components/status-card.html",
        "examples/package-graph/packages/controls/components/status-card.css",
        "examples/package-graph/packages/controls/components/status-card-density.css",
        "examples/package-graph/packages/controls/components/component-frames.css",
        "examples/package-graph/assets/root-projected.png",
        "examples/package-graph/packages/controls/assets/status-orb.png",
        "examples/package-graph/packages/controls/assets/photo-swatch.jpg",
        "examples/package-graph/packages/controls/assets/alpha-chip.webp",
        "examples/package-graph/packages/controls/assets/control-symbol.svg",
        "examples/package-graph/packages/controls/shared/components/badge-label.html",
        "examples/package-graph/packages/controls/shared/components/badge-label.css",
        "examples/package-graph/packages/controls/shared/assets/badge-icon.png",
        "examples/package-graph/packages/controls/shared/assets/badge-symbol.svg",
    ] {
        assert!(
            root.join(path).is_file(),
            "documented path is missing: {path}"
        );
    }
}

#[test]
fn local_package_documentation_matches_the_loader_contract() {
    let root = workspace_root();
    let guide = fs::read_to_string(root.join("docs/guide/packages.md")).unwrap();
    let reference = fs::read_to_string(root.join("docs/types/HTMShell.Package/README.md")).unwrap();
    let manifest_reference =
        fs::read_to_string(root.join("docs/types/HTMShell/ShellManifest.md")).unwrap();
    let public = format!("{guide}\n{reference}\n{manifest_reference}");

    for statement in [
        "`shell` package",
        "`library` package",
        "Only that package may declare",
        "reverse-DNS",
        "`local.`",
        "SemVer 2.0.0",
        "dependency-first",
        "Symbolic links are rejected",
        "network",
        "global package search",
        "cycles",
        "immutable generation",
        "last successfully published snapshot",
        "`--watch`",
        "75 ms",
        "250 ms",
        "one candidate",
        "Existing outputs keep their overlay open state",
        "Headless and live",
        "component definitions",
        "hot reload",
    ] {
        assert!(
            public.contains(statement),
            "missing local package contract: {statement}"
        );
    }
    for (value, unit) in [
        (MAX_PACKAGES_PER_GRAPH as u64, "Packages per graph"),
        (
            MAX_DIRECT_DEPENDENCIES as u64,
            "Direct dependencies per package",
        ),
        (MAX_DEPENDENCY_DEPTH as u64, "Dependency depth"),
        (MAX_PACKAGE_ID_BYTES as u64, "Package ID"),
        (MAX_PACKAGE_ALIAS_BYTES as u64, "Dependency alias"),
    ] {
        assert!(
            guide.contains(&format!("| {unit} | {value}")),
            "package guide does not match source limit {unit}={value}"
        );
    }
    assert!(guide.contains(&format!(
        "| Package manifest | {} KiB |",
        MAX_PACKAGE_MANIFEST_BYTES / 1024
    )));
    assert!(guide.contains(&format!(
        "| Total candidate bytes read | {} MiB |",
        MAX_CANDIDATE_BYTES / (1024 * 1024)
    )));

    let manifest = ValidatedManifest::load(root.join("examples/package-graph/shell.json")).unwrap();
    let package_ids = manifest
        .snapshot()
        .packages()
        .iter()
        .map(|package| package.id().as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        package_ids,
        [
            "dev.coastlinesec.htmshell.shared",
            "dev.coastlinesec.htmshell.controls",
            "dev.coastlinesec.htmshell.package-graph",
        ]
    );
    assert_eq!(manifest.manifest().surfaces.len(), 2);
    assert_eq!(manifest.snapshot().root_package().dependencies().len(), 2);
    assert!(
        !manifest
            .deterministic_package_graph_json()
            .unwrap()
            .contains(root.to_str().unwrap())
    );
}

#[test]
fn component_documentation_matches_the_composition_contract() {
    let root = workspace_root();
    let package_guide = fs::read_to_string(root.join("docs/guide/packages.md")).unwrap();
    let guide = fs::read_to_string(root.join("docs/guide/components.md")).unwrap();
    let reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/README.md")).unwrap();
    let input_reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/Input.md")).unwrap();
    let slot_reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/Slot.md")).unwrap();
    let style_reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/Style.md")).unwrap();
    assert!(markdown_targets(&style_reference).contains(&"../../architecture/paint-coverage.md"));
    assert!(markdown_targets(&guide).contains(&"../architecture/paint-coverage.md"));
    let resource_reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/Resource.md")).unwrap();
    let resource_input_reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/ResourceReferenceInput.md"))
            .unwrap();
    let state_input_reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/StateReferenceInput.md"))
            .unwrap();
    let action_input_reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Component/ActionReferenceInput.md"))
            .unwrap();
    let manifest_reference =
        fs::read_to_string(root.join("docs/types/HTMShell/ShellManifest.md")).unwrap();
    let public = format!(
        "{package_guide}\n{guide}\n{reference}\n{input_reference}\n{resource_input_reference}\n{state_input_reference}\n{action_input_reference}\n{slot_reference}\n{style_reference}\n{resource_reference}\n{manifest_reference}"
    );

    for statement in [
        "`components`",
        "`name`, `source`",
        "data-htm-component",
        "`htm-use`",
        "Bare references",
        "direct dependency alias",
        "transitive aliases",
        "Nested",
        "cycles",
        "non-rendering component host",
        "no layout box",
        "inert",
        "Only the root",
        "literal inputs",
        "`string`, `number`, `boolean`, `token`, `color`, and `length`",
        "`input-*`",
        "`input.<name>`",
        "`state-text`",
        "`state-token`",
        "`state-value`",
        "instance-local",
        "explicitly supplied equivalent value",
        "state-reference",
        "action-reference",
        "resource-reference",
        "`resourceTypes`",
        "`valueType`",
        "`stateReferences`",
        "`actionReferences`",
        "action:show-details",
        "data-htm-action=\"input:activate\"",
        "`required: true`",
        "`input:icon`",
        "parent accepted-kind set must be a subset",
        "strict local",
        "surface catalog",
        "source stays owned",
        "callee image owns",
        "zero filesystem reads",
        "ordinary root",
        "`state:name`",
        "`input.name`",
        "provider demand",
        "equal-value suppression",
        "closed retained overlay",
        "interpolation",
        "slots",
        "default or named content slots",
        "`required`",
        "fallback",
        "caller ownership",
        "caller order",
        "direct child",
        "`slot=\"<name>\"`",
        "template determines rendered order",
        "no layout box",
        "no paint",
        "named slots",
        "Shadow DOM",
        "component-local IDs",
        "scoped component stylesheets",
        "`styles`",
        "ownership-aware",
        "legacy document-global",
        "Root styles",
        "fallback nodes",
        "nested child",
        "projected",
        "manifest declaration order",
        "`:hover`",
        "`:active`",
        "no public attribute",
        "selector rewriting",
        "`:host`",
        "`::slotted()`",
        "`@import`",
        "`@font-face`",
        "`resources`",
        "resource:speaker-symbol",
        "static WebP",
        "Animated content is rejected",
        "straight-alpha RGBA8",
        "opened without following symbolic links",
        "unused component definitions",
        "definition-owned image",
        "Fallback content",
        "Assigned slot content retains caller ownership",
        "Dependency package aliases are not resource lookup paths",
        "device generation",
        "action authority",
        "component device rows",
        "component channel rows",
        "`item.channels`",
        "`item:position_name`",
        "`item:volume`",
        "`item:status`",
        "simple SVG",
        "no secondary filesystem read",
        "CSS-free",
        "text",
        "IDs",
        "hot reload",
        "Headless and live",
        "Multi-output",
    ] {
        assert!(
            public.contains(statement),
            "missing static component contract: {statement}"
        );
    }

    for (value, label) in [
        (MAX_COMPONENT_NAME_BYTES as u64, "Component name"),
        (
            MAX_COMPONENT_EXPORTS_PER_PACKAGE as u64,
            "Component exports per package",
        ),
        (
            MAX_COMPONENT_EXPORTS_PER_GRAPH as u64,
            "Component exports per graph",
        ),
        (
            MAX_COMPONENT_SOURCE_NODES as u64,
            "Source nodes per definition",
        ),
        (
            MAX_COMPONENT_INSTANCES_PER_DOCUMENT as u64,
            "Component instances per prepared document",
        ),
        (
            MAX_COMPONENT_REFERENCES_PER_DOCUMENT as u64,
            "Referenced definitions per prepared document",
        ),
        (
            MAX_COMPONENT_NESTING_DEPTH as u64,
            "Component nesting depth",
        ),
        (
            MAX_COMPONENT_EXPANDED_NODES as u64,
            "Expanded nodes per prepared document",
        ),
    ] {
        let documented_value = formatted_decimal(value);
        assert!(
            guide.contains(&format!("| {label} | {documented_value}")),
            "component guide does not match source limit {label}={value}"
        );
    }
    assert!(guide.contains(&format!(
        "| Component source document | {} MiB |",
        MAX_COMPONENT_SOURCE_BYTES / (1024 * 1024)
    )));
    for (value, label) in [
        (
            MAX_COMPONENT_INPUTS as u64,
            "Input declarations per component",
        ),
        (
            MAX_COMPONENT_INPUT_ATTRIBUTES as u64,
            "Supplied inputs per invocation",
        ),
        (MAX_COMPONENT_INPUT_NAME_BYTES as u64, "Input name bytes"),
        (
            MAX_COMPONENT_INPUT_STRING_BYTES as u64,
            "String input bytes",
        ),
    ] {
        let documented_value = formatted_decimal(value);
        assert!(
            input_reference.contains(&format!("| {label} | {documented_value}")),
            "component input reference does not match source limit {label}={value}"
        );
    }
    assert!(input_reference.contains(&format!(
        "| Supplied literal bytes per invocation | {} KiB |",
        MAX_COMPONENT_INPUT_LITERAL_BYTES / 1024
    )));
    assert!(resource_input_reference.contains(&format!(
        "| Concrete resource-reference values per prepared root | {} |",
        formatted_decimal(MAX_RESOURCE_REFERENCE_VALUES_PER_PREPARED_ROOT as u64)
    )));
    assert!(resource_input_reference.contains(&format!(
        "| Resources per surface | {MAX_COMPONENT_RESOURCE_DECLARATIONS} |"
    )));
    assert!(state_input_reference.contains(&format!(
        "| State-reference aliases per surface | {MAX_SURFACE_STATE_REFERENCES} |"
    )));
    assert!(state_input_reference.contains(&format!(
        "| Concrete state-reference values per prepared root | {} |",
        formatted_decimal(MAX_STATE_REFERENCE_VALUES_PER_PREPARED_ROOT as u64)
    )));
    assert!(state_input_reference.contains(&format!(
        "| State consumer bindings per prepared root | {} |",
        formatted_decimal(MAX_STATE_REFERENCE_CONSUMER_BINDINGS_PER_PREPARED_ROOT as u64)
    )));
    // Unescaped pipes inside code spans split Markdown cells too. Require
    // three columns and check each role's actual tag, attribute and type.
    let consumers = state_input_reference
        .split_once("## Consumers\n")
        .unwrap()
        .1
        .split_once("\n## ")
        .unwrap()
        .0;
    let rows = consumers
        .lines()
        .filter(|row| row.starts_with('|'))
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 6);
    for row in &rows {
        assert_eq!(row.matches('|').count(), 4, "broken consumer table: {row}");
    }
    for (row, (tags, binding, value_type)) in rows[2..].iter().zip([
        ("`span`, `p`, `output`", "state-text", "string"),
        ("`div`, `span`, `section`", "state-token", "token"),
        ("`data`", "state-value", "number"),
        ("`button`", "data-htm-enabled-bind", "boolean"),
    ]) {
        let mut cells = row.split('|').skip(1).map(str::trim);
        assert_eq!(cells.next().unwrap(), tags);
        assert!(cells.next().unwrap().contains(binding), "{row}");
        assert_eq!(cells.next().unwrap(), format!("`{value_type}`"));
    }
    assert_eq!(StateBindingKey::ALL.len(), 87);
    for (limit, label) in [
        (
            MAX_SURFACE_ACTION_REFERENCES,
            "Action-reference aliases per surface",
        ),
        (
            MAX_ACTION_REFERENCE_VALUES_PER_PREPARED_ROOT,
            "Concrete action-reference values per prepared root",
        ),
        (
            MAX_ACTION_EVENT_BINDINGS_PER_PREPARED_ROOT,
            "Action event bindings per prepared root",
        ),
    ] {
        assert!(
            action_input_reference.contains(&format!(
                "| {label} | {} |",
                formatted_decimal(limit as u64)
            )),
            "action reference documentation does not match {label}"
        );
    }
    assert_eq!(COMPONENT_ACTION_REFERENCE_ACTIONS.len(), 14);
    for action in COMPONENT_ACTION_REFERENCE_ACTIONS {
        assert!(action_input_reference.contains(&format!("`{}`", action.as_str())));
    }
    let percent = state_input_reference
        .split_once("## Percentage format\n")
        .unwrap()
        .1
        .split_once("\n## ")
        .unwrap()
        .0;
    for key in StateBindingKey::ALL {
        assert_eq!(
            percent
                .lines()
                .any(|row| row.starts_with('|') && row.contains(&format!("`{}`", key.as_str()))),
            key.allowed_value_formats()
                .contains(&StateValueFormat::Percent),
            "percentage sources disagree for {}",
            key.as_str()
        );
        let accepted = [
            (StateValueKind::Text, "string"),
            (StateValueKind::Value, "number"),
            (StateValueKind::Boolean, "boolean"),
            (StateValueKind::Token, "token"),
        ]
        .into_iter()
        .filter_map(|(kind, name)| key.supports(kind).then_some(name))
        .collect::<Vec<_>>()
        .join(", ");
        let row = format!(
            "| `{}` | {} | {} |",
            key.as_str(),
            key.scope().as_str(),
            accepted
        );
        assert!(
            state_input_reference.contains(&row),
            "state-reference source table omits or mistypes {row}"
        );
    }
    assert!(slot_reference.contains(&format!(
        "| Slot declarations per component | {MAX_COMPONENT_SLOTS} |"
    )));
    assert!(slot_reference.contains(&format!(
        "| Slot name bytes | {MAX_COMPONENT_SLOT_NAME_BYTES} |"
    )));
    assert!(style_reference.contains(&format!("at most {MAX_COMPONENT_STYLESHEETS} entries")));
    assert!(style_reference.contains(&format!(
        "at most {MAX_COMPONENT_STYLESHEET_FILES_PER_PACKAGE} unique"
    )));
    assert!(style_reference.contains(&format!(
        "at most {MAX_COMPONENT_STYLESHEET_PATH_BYTES} bytes"
    )));
    assert!(style_reference.contains(&format!(
        "at most {} MiB",
        MAX_COMPONENT_STYLESHEET_BYTES / (1024 * 1024)
    )));
    for (value, label) in [
        (
            MAX_COMPONENT_RESOURCE_DECLARATIONS as u64,
            "Resource declarations per component",
        ),
        (
            MAX_COMPONENT_RESOURCE_ASSOCIATIONS_PER_PACKAGE as u64,
            "Resource associations per package",
        ),
        (
            MAX_COMPONENT_RESOURCE_SOURCES_PER_PACKAGE as u64,
            "Unique resource source files per package",
        ),
        (
            MAX_COMPONENT_RESOURCE_NAME_BYTES as u64,
            "Logical resource name",
        ),
        (
            MAX_COMPONENT_RESOURCE_PATH_BYTES as u64,
            "Logical source path",
        ),
        (
            MAX_COMPONENT_RESOURCE_PATH_COMPONENTS as u64,
            "Source path components",
        ),
        (MAX_COMPONENT_RASTER_WIDTH as u64, "Raster width"),
        (MAX_COMPONENT_RASTER_HEIGHT as u64, "Raster height"),
        (MAX_COMPONENT_RASTER_PIXELS, "Raster pixels"),
        (MAX_COMPONENT_SVG_WIDTH as u64, "SVG natural width"),
        (MAX_COMPONENT_SVG_HEIGHT as u64, "SVG natural height"),
        (MAX_COMPONENT_SVG_PIXELS, "SVG natural area"),
        (MAX_COMPONENT_SVG_NODES as u64, "SVG allowed nodes"),
        (MAX_COMPONENT_SVG_DEPTH as u64, "SVG element depth"),
        (
            MAX_COMPONENT_SVG_PATH_SEGMENTS as u64,
            "SVG normalized path segments",
        ),
    ] {
        let documented_value = formatted_decimal(value);
        assert!(
            resource_reference.contains(&format!("| {label} | {documented_value}")),
            "component resource reference does not match source limit {label}={value}"
        );
    }
    for (value, label) in [
        (
            MAX_COMPONENT_RASTER_SOURCE_BYTES,
            "Encoded raster source file",
        ),
        (MAX_COMPONENT_RASTER_DECODED_BYTES, "One decoded raster"),
        (
            MAX_COMPONENT_RESOURCE_SNAPSHOT_DECODED_BYTES,
            "Decoded component resources per snapshot",
        ),
    ] {
        assert!(
            resource_reference.contains(&format!("| {label} | {} MiB |", value / (1024 * 1024))),
            "component resource reference does not match source limit {label}={value}"
        );
    }
    assert!(resource_reference.contains(&format!(
        "| Encoded SVG source file | {} MiB |",
        MAX_COMPONENT_SVG_SOURCE_BYTES / (1024 * 1024)
    )));

    let manifest = ValidatedManifest::load(root.join("examples/package-graph/shell.json")).unwrap();
    let example_manifest =
        fs::read_to_string(root.join("examples/package-graph/shell.json")).unwrap();
    let example_panel = fs::read_to_string(root.join("examples/package-graph/panel.html")).unwrap();
    let example_components = fs::read_to_string(
        root.join("examples/package-graph/packages/controls/components/status-card.html"),
    )
    .unwrap();
    let example_component_manifest =
        fs::read_to_string(root.join("examples/package-graph/packages/controls/shell.json"))
            .unwrap();
    let example_shared = fs::read_to_string(
        root.join("examples/package-graph/packages/controls/shared/components/badge-label.html"),
    )
    .unwrap();
    let example_styles = fs::read_to_string(
        root.join("examples/package-graph/packages/controls/components/status-card.css"),
    )
    .unwrap();
    for expected in [
        "\"resources\"",
        "\"surface-photo\"",
        "\"surface-symbol\"",
        "\"type\": \"resource-reference\"",
        "\"resourceTypes\"",
        "\"required\": true",
        "\"stateReferences\"",
        "\"type\": \"state-reference\"",
        "\"valueType\": \"string\"",
    ] {
        assert!(
            format!("{example_manifest}\n{example_component_manifest}").contains(expected),
            "package graph example omits {expected}"
        );
    }
    for expected in [
        "input-photo=\"resource:surface-photo\"",
        "input-symbol=\"resource:surface-symbol\"",
        "src=\"assets/root-projected.png\"",
        "input-time=\"state:current-time\"",
        "data-htm-bind=\"clock.time\"",
    ] {
        assert!(
            example_panel.contains(expected),
            "package graph panel omits {expected}"
        );
    }
    for expected in [
        "input-icon=\"input:icon\"",
        "input-icon=\"input:photo\"",
        "input-icon=\"input:symbol\"",
        "input-icon=\"resource:status-orb\"",
        "src=\"input:photo\"",
        "input-time=\"input:time\"",
        "data-htm-bind=\"input.time\"",
    ] {
        assert!(
            example_components.contains(expected),
            "package graph component omits {expected}"
        );
    }
    assert!(example_shared.contains("src=\"input:icon\""));
    assert!(example_styles.contains("filter:"));
    assert!(
        root.join("examples/package-graph/assets/surface-symbol.svg")
            .is_file()
    );
    let snapshot = manifest.snapshot();
    assert_eq!(snapshot.components().definitions().len(), 15);
    assert_eq!(snapshot.components().totals().source_read_count, 2);
    assert_eq!(snapshot.components().totals().source_parse_count, 2);
    assert_eq!(snapshot.component_styles().sources().len(), 5);
    assert_eq!(snapshot.component_styles().totals().source_read_count, 5);
    assert_eq!(snapshot.component_styles().totals().source_parse_count, 5);
    assert_eq!(snapshot.component_styles().associations().len(), 12);
    assert_eq!(snapshot.component_resources().sources().len(), 8);
    assert_eq!(snapshot.component_resources().totals().source_read_count, 8);
    assert_eq!(
        snapshot.component_resources().totals().source_decode_count,
        5
    );
    assert_eq!(
        snapshot.component_resources().totals().source_parse_count,
        3
    );
    assert_eq!(
        snapshot
            .component_resources()
            .totals()
            .svg_resolver_statistics,
        Default::default()
    );
    assert_eq!(snapshot.component_resources().associations().len(), 11);
    assert_eq!(
        snapshot.component_resources().surface_associations().len(),
        4
    );
    assert_eq!(
        snapshot
            .components()
            .dependency_first_order()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [
            "dev.coastlinesec.htmshell.shared:badge-label",
            "dev.coastlinesec.htmshell.shared:unstyled-note",
            "dev.coastlinesec.htmshell.shared:state-clock-label",
            "dev.coastlinesec.htmshell.shared:state-forwarder",
            "dev.coastlinesec.htmshell.shared:action-control",
            "dev.coastlinesec.htmshell.shared:action-forwarder",
            "dev.coastlinesec.htmshell.shared:resource-image",
            "dev.coastlinesec.htmshell.controls:status-card",
            "dev.coastlinesec.htmshell.controls:required-frame",
            "dev.coastlinesec.htmshell.controls:projected-label",
            "dev.coastlinesec.htmshell.controls:resource-forwarder",
            "dev.coastlinesec.htmshell.controls:resource-showcase",
            "dev.coastlinesec.htmshell.controls:state-dashboard",
            "dev.coastlinesec.htmshell.controls:action-forwarder",
            "dev.coastlinesec.htmshell.controls:intrinsic-image",
        ]
    );
    let diagnostic = manifest.deterministic_package_graph_json().unwrap();
    for expected in [
        "\"component_exports\"",
        "\"dependency_first_components\"",
        "\"component_instances\"",
        "\"instance_paths\"",
        "\"inputs\"",
        "\"semantic_version\"",
        "\"consumers\"",
        "\"slots\"",
        "\"projections\"",
        "\"projected_nodes\"",
        "\"fallback_nodes\"",
        "\"styles\"",
        "\"stylesheets\"",
        "\"component_stylesheet_sources\"",
        "\"matching_mode\"",
        "\"root_style_owner\"",
        "\"style_scope_definitions\"",
        "\"style_scope_instances\"",
        "\"style_owned_nodes\"",
        "\"resources\"",
        "\"component_raster_sources\"",
        "\"component_svg_sources\"",
        "\"component_resource_totals\"",
        "\"surface_resource_associations\"",
        "\"resource_types\"",
        "\"resource_reference_values\"",
        "\"surface_state_reference_authorizations\"",
        "\"state_value_type\"",
        "\"state_reference_values\"",
        "\"state_consumer_bindings\"",
        "\"state_source_route_identity\"",
        "\"state_authorization\"",
        "\"state_binding_identity\"",
        "\"resource_source_identity\"",
        "\"resource_semantic_version\"",
        "\"resource_owner\"",
        "\"forwarding\"",
        "\"original_owner\"",
        "\"input_value\"",
        "\"resource_usages\"",
        "\"semantic_version\"",
        "\"format\"",
        "\"encoded_bytes\"",
        "\"decoded_bytes\"",
        "\"association\"",
    ] {
        assert!(
            diagnostic.contains(expected),
            "component diagnostic omits {expected}"
        );
    }
    assert!(!diagnostic.contains(root.to_str().unwrap()));

    assert_eq!(built_in_registry_names().len(), 8);
    assert!(!built_in_registry_names().contains(&"htm-use"));
}

#[test]
fn project_branding_uses_one_logo_and_consistent_icon() {
    let root = workspace_root();
    let logo = "assets/branding/htmshell-logo.png";
    let icon = "assets/branding/htmshell-icon.png";
    let readme = fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.starts_with("<p align=\"center\">"));
    assert!(readme.contains(logo));
    let docs = fs::read_to_string(root.join("docs/README.md")).unwrap();
    assert!(docs.contains(icon));
    let icon_bytes = fs::read(root.join(icon)).unwrap();
    for package in ["static-panel", "battery-panel"] {
        let package = root.join("examples").join(package);
        assert_eq!(
            fs::read(package.join("assets/htmshell-icon.png")).unwrap(),
            icon_bytes
        );
        assert!(
            fs::read_to_string(package.join("panel.html"))
                .unwrap()
                .contains("src=\"assets/htmshell-icon.png\"")
        );
        let mut panel = LiveDocument::load_surface_document(
            &package,
            "panel.html",
            LiveDocumentKind::Panel,
            1280,
            62,
        )
        .unwrap();
        panel.render().unwrap();
        assert_eq!(panel.snapshot().unwrap().document_parse_count, 1);
    }
}

#[test]
fn public_documentation_style_is_safe_and_page_shape_is_stable() {
    let root = workspace_root();
    for file in public_reference_files(&root) {
        let text = fs::read_to_string(&file).expect("Markdown is UTF-8");
        for forbidden in [
            "\u{2013}",
            "\u{2014}",
            ".internal/",
            "Gate A",
            "Gate B",
            "Gate C",
            "Gate D",
            "/home/james/",
        ] {
            assert!(
                !text.contains(forbidden),
                "{} contains forbidden public documentation text: {forbidden}",
                file.display()
            );
        }
        assert_eq!(
            text.lines().filter(|line| line.starts_with("# ")).count(),
            1,
            "{} must contain exactly one H1",
            file.display()
        );
    }
}

#[test]
fn documented_filter_depth_includes_the_element_being_painted() {
    let scratch = Scratch::new("documented-filter-depth");
    // At level eight the black square is inverted. At level nine the
    // declaration is rejected without suppressing the square underneath.
    for (ancestors, expected) in [(7, [255, 255, 255, 255]), (8, [0, 0, 0, 255])] {
        let markup = format!(
            r#"{}<div style="width:40px;height:40px;background:black;filter:invert(1)"></div>{}"#,
            r#"<div style="filter:brightness(1)">"#.repeat(ancestors),
            "</div>".repeat(ancestors)
        );
        let frame = scratch.panel(&markup).unwrap().render().unwrap();
        let center = ((20 * frame.buffer_width + 20) * 4) as usize;
        assert_eq!(
            &frame.premultiplied_rgba[center..center + 4],
            &expected,
            "{ancestors} ancestors"
        );
    }
}

#[test]
fn foreground_filter_docs_and_example_cover_cpu_and_native_vello_boundaries() {
    let root = workspace_root();
    let readme = fs::read_to_string(root.join("README.md")).unwrap();
    let guide_index = fs::read_to_string(root.join("docs/guide/README.md")).unwrap();
    let guide = fs::read_to_string(root.join("docs/guide/visual-effects.md")).unwrap();
    let architecture = fs::read_to_string(root.join("docs/architecture/renderer.md")).unwrap();
    let reference = read_joined(&markdown_files(&root.join("docs/types/HTMShell.CSS")));
    let html = fs::read_to_string(root.join("examples/color-filters/index.html")).unwrap();
    let css = fs::read_to_string(root.join("examples/color-filters/style.css")).unwrap();
    let svg = fs::read_to_string(root.join("examples/color-filters/assets/palette.svg")).unwrap();
    let public =
        format!("{readme}\n{guide_index}\n{guide}\n{architecture}\n{reference}\n{html}\n{css}");
    for page in [&architecture, &reference, &guide] {
        assert!(page.contains("eight filtered levels, including the element itself"));
        assert!(!page.contains("eight filtered ancestors"));
    }

    for function in [
        "blur()",
        "brightness()",
        "contrast()",
        "drop-shadow()",
        "grayscale()",
        "hue-rotate()",
        "invert()",
        "opacity()",
        "saturate()",
        "sepia()",
    ] {
        assert!(
            public.contains(function),
            "missing rendered filter: {function}"
        );
    }
    for statement in [
        "left to right",
        "encoded sRGB",
        "complete SourceGraphic",
        "box shadows",
        "complete declaration",
        "1,024 UTF-8 bytes",
        "at most 16 functions",
        "All ten",
        "`backdrop-filter` are not supported",
        "distinct from the `opacity` property",
        "ceil(3 * sigma)",
        "transparent black",
        "premultiplied",
        "64 logical pixels",
        "all ten functions with bounded native GPU effect layers",
        "experimental native Vello execution",
        "complete CPU-frame fallback",
        "executes blur natively",
        "cumulative physical blur reach",
        "Backing-to-surface conversion remains full target",
        "native Vello drop shadow",
        "current-stage alpha",
        "Fractional physical offsets",
        "Vello remains optional and experimental",
        "256 distinct normalized foreground-filter declarations",
        "256 active filtered elements",
        "512 logical pixels on each side",
        "32 finite",
    ] {
        assert!(
            public.contains(statement),
            "missing filter boundary: {statement}"
        );
    }
    for forbidden in [
        "native GPU backdrop",
        "renderer selector",
        "HTMSHELL_RENDERER",
        "foreground and\nbackdrop filters currently use CPU fallback",
        "color and blur subset",
        "blur pending on GPU",
        "drop shadow pending on GPU",
        "foreground filters always use CPU fallback",
    ] {
        assert!(
            !public.contains(forbidden),
            "public filter documentation overstates or exposes {forbidden}"
        );
    }
    for syntax in [
        "brightness(1.35)",
        "contrast(1.35)",
        "grayscale(1)",
        "hue-rotate(90deg)",
        "invert(1)",
        "opacity(55%)",
        "saturate(1.8)",
        "sepia(1)",
        "blur(1px)",
        "blur(3px)",
        "blur(8px)",
        "drop-shadow(5px 4px 2px rgb(0 0 0 / 80%))",
        "drop-shadow(5px 5px currentColor)",
        "drop-shadow(7px 6px 0 #071020)",
        "drop-shadow(-7px -5px 2px #071020)",
    ] {
        assert!(css.contains(syntax), "example omits {syntax}");
    }
    assert!(css.matches("brightness(1.1)").count() >= 2);
    assert!(html.contains("nested color filters"));
    assert!(html.contains("nested blur"));
    assert!(html.contains("nested element shadows"));
    assert!(html.contains("Filtered text"));
    assert!(html.contains("Blurred text"));
    assert!(html.contains("text silhouette"));
    assert!(html.contains("SVG silhouette"));
    assert!(html.contains("transparent raster holes"));
    assert!(html.contains("box-shadow geometry"));
    assert!(html.contains("drop-shadow silhouette"));
    assert!(html.contains("alpha-grid.png"));
    assert!(css.contains("box-shadow:"));
    assert!(css.contains("drop-shadow("));
    assert!(css.contains("blur(2px) drop-shadow("));
    assert!(css.contains("drop-shadow(7px 0 2px #ff557f) blur(2px)"));
    assert!(css.contains("overflow: hidden"));
    assert!(css.contains("transform:"));
    assert!(svg.contains("<svg"));
    for forbidden in ["backdrop-filter", "<script"] {
        assert!(!format!("{html}\n{css}").contains(forbidden));
    }

    let effect_source =
        fs::read_to_string(root.join("crates/htm-runtime/src/render/effects.rs")).unwrap();
    for constant in [
        "MAX_FOREGROUND_EFFECT_FUNCTIONS: usize = 16",
        "MAX_FOREGROUND_EFFECT_SERIALIZED_BYTES: usize = 1_024",
        "MAX_FILTER_DECLARATIONS_PER_DOCUMENT: usize = 256",
        "MAX_ACTIVE_FILTERED_ELEMENTS_PER_SURFACE: usize = 256",
        "MAX_FILTER_NESTING_DEPTH: usize = 8",
        "MAX_FOREGROUND_EFFECT_FACTOR: f32 = 8.0",
        "MAX_HUE_ROTATION_TURNS: f32 = 100.0",
        "MAX_FOREGROUND_BLUR_SIGMA: f32 = 64.0",
        "MAX_FOREGROUND_SHADOW_OFFSET: f32 = 256.0",
        "MAX_FOREGROUND_EFFECT_EXPANSION: f32 = 512.0",
        "MAX_EFFECT_LAYER_DIMENSION: u32 = 4_096",
        "MAX_EFFECT_IMAGE_BYTES: usize = 64 * 1024 * 1024",
        "MAX_EFFECT_SURFACE_BYTES: usize = 256 * 1024 * 1024",
        "MAX_EFFECT_PIPELINE_VARIANTS: usize = 32",
    ] {
        assert!(
            effect_source.contains(constant),
            "foreground documentation validation is stale relative to {constant}"
        );
    }

    htm_runtime::run_package_with_options(
        root.join("examples/color-filters"),
        htm_runtime::ExperimentOptions {
            viewport: htm_runtime::ViewportSpec {
                logical_width: 1440,
                logical_height: 900,
                ..htm_runtime::ViewportSpec::default()
            },
            render_png: true,
            run_interaction: false,
            output_directory: None,
        },
    )
    .expect("color-filter example CPU render");
}

#[test]
fn public_builtin_inventory_matches_the_registry() {
    let root = workspace_root();
    let registry = built_in_registry_names();
    let guide = fs::read_to_string(root.join("docs/guide/state-and-actions.md")).unwrap();
    let reference =
        fs::read_to_string(root.join("docs/types/HTMShell.Elements/README.md")).unwrap();
    assert!(guide.contains(&format!("through {} built-in declarations", registry.len())));
    assert!(reference.contains(&format!(
        "contains {} immutable built-in behavior declarations",
        registry.len()
    )));
    let mut listed = reference
        .lines()
        .filter_map(|line| line.strip_prefix("- [`"))
        .filter_map(|line| line.split_once("`]("))
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    listed.sort_unstable();
    let mut expected = registry.to_vec();
    expected.sort_unstable();
    assert_eq!(listed, expected, "public built-in inventory has drifted");
}

#[test]
fn typed_public_names_are_covered_by_the_reference() {
    let root = workspace_root();
    let reference = read_joined(&markdown_files(&root.join("docs/types")));
    assert_eq!(built_in_registry_names().len(), 8);

    for name in built_in_registry_names() {
        assert!(
            documented_name(&reference, name),
            "built-in element is undocumented: {name}"
        );
    }
    for key in StateBindingKey::ALL {
        assert!(
            documented_name(&reference, key.as_str()),
            "state key is undocumented: {}",
            key.as_str()
        );
    }
    for action in ShellAction::ALL {
        assert!(
            documented_name(&reference, action.as_str()),
            "action is undocumented: {}",
            action.as_str()
        );
    }
    for token in StateToken::ALL {
        assert!(
            documented_name(&reference, token.as_str()),
            "state token is undocumented: {}",
            token.as_str()
        );
    }
    for source in RepeatSource::ALL {
        assert!(
            documented_name(&reference, source.as_str()),
            "repeat source is undocumented: {}",
            source.as_str()
        );
    }
    for source in ContextualRepeatSource::ALL {
        assert!(
            documented_name(&reference, source.as_str()),
            "contextual repeat source is undocumented: {}",
            source.as_str()
        );
    }
    for binding in ItemBindingKey::ALL {
        assert!(
            documented_name(&reference, binding.as_str()),
            "repeat item binding is undocumented: {}",
            binding.as_str()
        );
    }
    for binding in PeakBindingKey::ALL {
        assert!(
            documented_name(&reference, binding.as_str()),
            "peak binding is undocumented: {}",
            binding.as_str()
        );
    }
    for format in StateValueFormat::ALL {
        assert!(
            documented_name(&reference, format.as_str()),
            "state-value format is undocumented: {}",
            format.as_str()
        );
    }
    for attribute in [
        "data-htm-source",
        "data-htm-local-id",
        "data-htm-format",
        "data-htm-enabled-bind",
        "data-htm-property-key",
        "data-htm-state",
        "data-htm-enabled",
        "min",
        "max",
        "step",
        "disabled",
        "value",
    ] {
        assert!(
            documented_name(&reference, attribute),
            "power declaration attribute is undocumented: {attribute}"
        );
    }

    for (limit, label) in [
        (
            MAX_PIPEWIRE_AUDIO_CONTROLS_PER_DOCUMENT,
            "PipeWire audio controls per document",
        ),
        (
            MAX_PIPEWIRE_AUDIO_CONTROLS_PER_ITEM,
            "PipeWire audio controls per repeated item",
        ),
        (
            MAX_PIPEWIRE_DEFAULT_CONTROLS_PER_DOCUMENT,
            "PipeWire preferred-default controls per document",
        ),
        (
            MAX_PIPEWIRE_DEFAULT_CONTROLS_PER_ITEM,
            "PipeWire preferred-default controls per repeated item",
        ),
        (
            MAX_RANGE_CONTROLS_PER_DOCUMENT,
            "range controls per document",
        ),
        (
            MAX_RANGE_CONTROLS_PER_ITEM,
            "range controls per repeated item",
        ),
        (
            MAX_CONTEXTUAL_REPEATS_PER_NODE_TEMPLATE,
            "contextual repeats per node template",
        ),
        (
            MAX_CONTEXTUAL_REPEATS_PER_DOCUMENT,
            "contextual repeats per document",
        ),
        (MAX_PIPEWIRE_CHANNELS_PER_NODE, "public channels per node"),
        (
            MAX_PIPEWIRE_CHANNEL_BINDINGS_PER_ITEM,
            "channel bindings per item",
        ),
        (
            MAX_PIPEWIRE_CHANNEL_RANGE_CONTROLS_PER_ITEM,
            "channel range controls per item",
        ),
        (
            MAX_PIPEWIRE_CHANNEL_RANGE_CONTROLS_PER_DOCUMENT,
            "channel range controls per document",
        ),
        (
            MAX_PIPEWIRE_LINK_REPEAT_DECLARATIONS_PER_DOCUMENT,
            "PipeWire link repeats per document",
        ),
        (
            MAX_PIPEWIRE_LINK_GROUP_REPEAT_DECLARATIONS_PER_DOCUMENT,
            "PipeWire link-group repeats per document",
        ),
        (
            MAX_CONTEXTUAL_LINK_REPEATS_PER_GROUP_TEMPLATE,
            "member-link repeats per group template",
        ),
        (
            MAX_CONTEXTUAL_LINK_GROUP_REPEATS_PER_NODE_TEMPLATE,
            "link-group repeats per node template",
        ),
        (
            MAX_CONTEXTUAL_GRAPH_REPEATS_PER_DOCUMENT,
            "contextual graph repeats per document",
        ),
        (
            MAX_PIPEWIRE_GRAPH_BINDINGS_PER_ITEM,
            "PipeWire graph bindings per item",
        ),
        (
            MAX_PIPEWIRE_RELATION_BINDINGS_PER_ITEM,
            "PipeWire relation bindings per item",
        ),
        (
            MAX_PIPEWIRE_REPEAT_DECLARATIONS_PER_DOCUMENT,
            "PipeWire node repeats per document",
        ),
        (MAX_PIPEWIRE_NODES_PER_PROCESS, "public PipeWire nodes"),
        (
            MAX_PIPEWIRE_BINDINGS_PER_ITEM,
            "PipeWire node bindings per item",
        ),
        (
            MAX_PIPEWIRE_PROPERTY_LOOKUPS_PER_ITEM,
            "PipeWire property lookups per item",
        ),
        (
            MAX_PIPEWIRE_PROPERTY_KEYS_PER_DOCUMENT,
            "PipeWire property keys per document",
        ),
        (
            MAX_PIPEWIRE_PROPERTY_KEYS_PER_PROCESS,
            "PipeWire property keys per process",
        ),
        (
            MAX_PIPEWIRE_PROPERTY_KEY_BYTES,
            "PipeWire property key bytes",
        ),
        (MAX_PIPEWIRE_LINKS_PER_PROCESS, "public PipeWire links"),
        (
            MAX_PIPEWIRE_LINK_GROUPS_PER_PROCESS,
            "public PipeWire link groups",
        ),
    ] {
        assert!(
            reference.contains(&limit.to_string()),
            "{label} limit is undocumented: {limit}"
        );
    }
    assert!(
        reference.contains(&format!(
            "runtime maximum is `{MAX_PIPEWIRE_PERCEPTUAL_VOLUME:.1}`"
        )),
        "PipeWire amplification maximum is undocumented"
    );
    assert!(
        reference.contains("clip or distort"),
        "PipeWire amplification warning is undocumented"
    );
    for device_type in UPowerDeviceType::ALL {
        assert!(
            documented_name(&reference, device_type.token().as_str()),
            "UPower device type is undocumented: {}",
            device_type.token().as_str()
        );
    }
    for state in UPowerDeviceState::ALL {
        assert!(
            documented_name(&reference, state.token().as_str()),
            "UPower device state is undocumented: {}",
            state.token().as_str()
        );
    }
    for profile in PowerProfile::ALL {
        assert!(
            documented_name(&reference, profile.wire()),
            "power profile is undocumented: {}",
            profile.wire()
        );
    }
    for degradation in PerformanceDegradationReason::ALL {
        assert!(
            documented_name(&reference, degradation.token().as_str()),
            "degradation reason is undocumented: {}",
            degradation.token().as_str()
        );
    }
    for node_type in PipeWireNodeType::ALL {
        assert!(
            documented_name(&reference, node_type.token().as_str()),
            "PipeWire node type is undocumented: {}",
            node_type.token().as_str()
        );
    }
    for direction in PipeWireNodeDirection::ALL {
        assert!(
            documented_name(&reference, direction.token().as_str()),
            "PipeWire direction is undocumented: {}",
            direction.token().as_str()
        );
    }
    for position in PipeWireAudioChannelPosition::NAMED {
        assert!(
            documented_name(&reference, &position.token()),
            "PipeWire channel position is undocumented: {}",
            position.token()
        );
    }
    for position in [
        PipeWireAudioChannelPosition::AUXILIARY_FIRST,
        PipeWireAudioChannelPosition::AUXILIARY_LAST,
        PipeWireAudioChannelPosition::CUSTOM_FIRST,
        PipeWireAudioChannelPosition::CUSTOM_LAST,
    ] {
        assert!(
            documented_name(&reference, &position.token()),
            "PipeWire ranged channel position is undocumented: {}",
            position.token()
        );
    }
    for attribute in CLOCK_PUBLIC_ATTRIBUTES {
        assert!(
            documented_name(&reference, attribute),
            "clock attribute is undocumented: {attribute}"
        );
    }
    for conversion in CLOCK_FORMAT_CONVERSIONS {
        assert!(
            documented_name(&reference, conversion),
            "clock format conversion is undocumented: {conversion}"
        );
        ClockFormat::compile(conversion).unwrap_or_else(|error| {
            panic!("documented conversion {conversion} is invalid: {error}")
        });
    }
    for flag in CLOCK_FORMAT_FLAGS {
        assert!(
            documented_name(&reference, &flag.to_string()),
            "clock format flag is undocumented: {flag}"
        );
    }

    for (kind, name) in [
        (SurfaceKind::Panel, "panel"),
        (SurfaceKind::Overlay, "overlay"),
    ] {
        assert!(
            documented_name(&reference, name),
            "surface kind is undocumented: {kind:?}"
        );
    }
}

#[test]
fn peak_monitor_reference_example_and_limits_are_complete() {
    let root = workspace_root();
    let reference = read_joined(&markdown_files(&root.join("docs/types")));
    let guide = fs::read_to_string(root.join("docs/guide/audio.md")).unwrap();
    let example = fs::read_to_string(root.join("examples/audio-inspector/overlay.html")).unwrap();
    let css = fs::read_to_string(root.join("examples/audio-inspector/style.css")).unwrap();
    let public = format!("{reference}\n{guide}");

    for name in [
        "peak-monitor",
        "peak.channels",
        "pipewire.peaks.enable",
        "pipewire.peaks.disable",
        "pipewire.peaks.toggle",
        "item.can_monitor_peaks",
        "pipewire.default_sink.can_monitor_peaks",
        "pipewire.default_source.can_monitor_peaks",
        "disabled",
        "suspended",
        "unavailable",
        "starting",
        "ready",
        "failed",
        "capture-adjacent",
        "raw samples",
        "60 per second",
    ] {
        assert!(public.contains(name), "missing peak documentation: {name}");
    }

    assert!(example.contains(r#"data-htm-target="pipewire.default_sink""#));
    assert!(example.contains(r#"data-htm-target="pipewire.default_source""#));
    assert!(example.contains(r#"data-htm-enabled="true""#));
    assert!(example.contains(r#"data-htm-enabled="false""#));
    assert!(example.contains("capture-adjacent"));
    assert!(css.contains(r#"[data-htm-state="starting"]"#));
    assert!(css.contains(r#"[data-htm-state="suspended"]"#));

    for limit in [
        MAX_PIPEWIRE_PEAK_MONITORS_PER_DOCUMENT,
        MAX_PIPEWIRE_PEAK_MONITORS_PER_ITEM,
        MAX_PIPEWIRE_ENABLED_PEAK_MONITORS_PER_DOCUMENT,
        MAX_PIPEWIRE_PEAK_ACTIONS_PER_MONITOR,
        MAX_PIPEWIRE_PEAK_CHANNEL_REPEATS_PER_MONITOR,
        MAX_PIPEWIRE_PEAK_BINDINGS_PER_MONITOR,
        MAX_PIPEWIRE_PEAK_CHANNEL_BINDINGS_PER_ITEM,
        MAX_PIPEWIRE_PEAK_CHANNELS_PER_STREAM,
        MAX_PIPEWIRE_ACTIVE_PEAK_STREAMS,
        MAX_PIPEWIRE_PEAK_DECLARATIONS_PER_TARGET,
    ] {
        assert!(
            public.contains(&limit.to_string()),
            "peak limit is undocumented: {limit}"
        );
    }
}

#[test]
fn documented_manifests_validate_without_wayland() {
    let root = workspace_root();
    for path in [
        "examples/static-panel/shell.json",
        "examples/bottom-panel/shell.json",
        "examples/clock-panel/shell.json",
        "examples/formatted-clock/shell.json",
        "examples/battery-panel/shell.json",
        "examples/power/shell.json",
        "examples/audio-basic/shell.json",
        "examples/audio-control-center/shell.json",
        "examples/audio-inspector/shell.json",
    ] {
        let manifest = ValidatedManifest::load(root.join(path))
            .unwrap_or_else(|error| panic!("documented manifest {path} is invalid: {error}"));
        assert_eq!(manifest.parse_count(), 1);
        assert_eq!(manifest.manifest().version, 1);
        assert_eq!(manifest.manifest().surfaces.len(), 2);
    }
    for path in [
        "examples/upower-device-rows/shell.json",
        "examples/pipewire-channel-rows/shell.json",
        "examples/themed-buttons/shell.json",
    ] {
        let manifest = ValidatedManifest::load(root.join(path)).unwrap_or_else(|error| {
            panic!("documented component example {path} is invalid: {error}")
        });
        assert_eq!(manifest.parse_count(), 1);
        assert_eq!(manifest.manifest().version, 2);
        assert_eq!(manifest.manifest().surfaces.len(), 2);
    }
}

#[test]
fn documented_pipewire_buttons_render_only_with_the_matching_guards() {
    let root = workspace_root().join("docs/types/HTMShell.Elements");
    let buttons = fs::read_to_string(root.join("action-button.md")).unwrap();
    let repeats = fs::read_to_string(root.join("repeat.md")).unwrap();
    let mute = snippet(&buttons, "Mute a default device", "html");
    let nodes = snippet(&repeats, "PipeWire node controls", "html");
    let scratch = Scratch::new("documented-audio-buttons");
    for (markup, guard) in [
        (
            mute.to_owned(),
            StateBindingKey::PipeWireDefaultSinkCanSetMute,
        ),
        (
            mute.replace("default_sink", "default_source"),
            StateBindingKey::PipeWireDefaultSourceCanSetMute,
        ),
    ] {
        let mut panel = scratch.panel(&format!("{markup}{nodes}")).unwrap();
        panel.render().unwrap();
        let demand = panel.pipewire_demand();
        assert!(
            demand.audio_writes && demand.preferred_sink_writes && demand.preferred_source_writes
        );
        assert_eq!(panel.boolean_binding_target_count(guard), 1);
    }
    for (invalid, reason) in [
        (
            mute.replace(
                r#"data-htm-enabled-bind="pipewire.default_sink.can_set_mute""#,
                "",
            ),
            "matching `can_set_mute`",
        ),
        (
            mute.replace("default_sink.can_set_mute", "default_source.can_set_mute"),
            "matching `can_set_mute`",
        ),
        (
            nodes.replace(
                "item.can_set_preferred_sink",
                "item.can_set_preferred_source",
            ),
            "item.can_set_preferred_sink",
        ),
        (
            nodes.replace(
                "item.can_set_preferred_source",
                "item.can_set_preferred_sink",
            ),
            "item.can_set_preferred_source",
        ),
        (
            nodes.replace(
                "<button ",
                r#"<button data-htm-target="pipewire.default_sink" "#,
            ),
            "forbidden for an item-local action",
        ),
    ] {
        let Err(error) = scratch.panel(&invalid) else {
            panic!("invalid PipeWire declaration accepted: {invalid}");
        };
        assert!(error.to_string().contains(reason), "{error}");
    }
}

#[test]
fn documented_component_mute_derives_the_guard_without_an_extra_state_input() {
    let docs = workspace_root().join("docs");
    let scratch = Scratch::new("documented-audio-component");
    let first = fs::read_to_string(docs.join("guide/first-shell.md")).unwrap();
    let actions =
        fs::read_to_string(docs.join("types/HTMShell.Component/ActionReferenceInput.md")).unwrap();
    let input: serde_json::Value =
        serde_json::from_str(snippet(&actions, "Declaration", "json")).unwrap();
    let shell: serde_json::Value =
        serde_json::from_str(snippet(&first, "Manifest", "json")).unwrap();
    let mut manifest = serde_json::json!({
        "version": 2, "package": {"id": "org.example.mixer", "kind": "shell"},
        "surfaces": shell["surfaces"],
        "components": [{"name": "details-control", "source": "mute.html", "inputs": [input]}],
    });
    manifest["surfaces"][0]["actionReferences"] = serde_json::json!([{
        "name": "mute", "source": "pipewire.audio.toggle_mute", "target": "pipewire.default_source"
    }]);
    let path = &scratch.0;
    fs::write(path.join("shell.json"), manifest.to_string()).unwrap();
    fs::write(
        path.join("mute.html"),
        snippet(&actions, "Consumer and interaction", "html"),
    )
    .unwrap();
    fs::write(
        path.join("panel.html"),
        r#"<!doctype html><body id="panel-root">
        <button id="overlay-toggle" data-htm-element="action-button"
                data-htm-action="overlay.toggle">Open</button>
        <htm-use component="details-control" input-activate="action:mute"></htm-use></body>"#,
    )
    .unwrap();
    fs::write(
        path.join("overlay.html"),
        snippet(&first, "Overlay HTML", "html"),
    )
    .unwrap();
    fs::write(path.join("style.css"), snippet(&first, "CSS", "css")).unwrap();
    let manifest = ValidatedManifest::load_live(path.join("shell.json")).unwrap();
    let mut panel = LiveDocument::load_surface_snapshot(
        manifest.snapshot().clone(),
        manifest.surface("panel").unwrap(),
        LiveDocumentKind::Panel,
        480,
        62,
    )
    .unwrap();
    panel.render().unwrap();
    assert_eq!(
        panel.boolean_binding_target_count(StateBindingKey::PipeWireDefaultSourceCanSetMute),
        1
    );
    assert_eq!(
        panel.boolean_binding_target_count(StateBindingKey::PipeWireDefaultSinkCanSetMute),
        0
    );
}

#[test]
fn audio_example_uses_only_the_typed_control_surface() {
    let root = workspace_root();
    let panel = fs::read_to_string(root.join("examples/audio-inspector/panel.html")).unwrap();
    let overlay = fs::read_to_string(root.join("examples/audio-inspector/overlay.html")).unwrap();
    let style = fs::read_to_string(root.join("examples/audio-inspector/style.css")).unwrap();
    let example = format!("{panel}\n{overlay}\n{style}");
    for name in [
        "range-control",
        "pipewire.audio.set_volume",
        "pipewire.audio.toggle_mute",
        "pipewire.default_sink",
        "pipewire.default_source",
        "item.volume",
        "item.mute_state",
        "item.audio_status",
        "item.channels",
        "item.channel_count",
        "item.channel_status",
        "item.position",
        "item.position_name",
        "item.index",
        "item.is_auxiliary",
        "item.is_custom",
        "pipewire.audio.set_channel_volume",
        "pipewire.link_count",
        "pipewire.link_group_count",
        "pipewire.links",
        "pipewire.link_groups",
        "item.links",
        "item.link_groups",
        "item.source.description",
        "item.target.description",
        "item.peer.description",
        "item.connection_direction",
        "pipewire.defaults.set_preferred_sink",
        "pipewire.defaults.set_preferred_source",
        "pipewire.defaults.clear_preferred_sink",
        "pipewire.defaults.clear_preferred_source",
        "item.can_set_preferred_sink",
        "item.can_set_preferred_source",
        "pipewire.configured_sink.can_clear",
        "pipewire.configured_source.can_clear",
        "peak-monitor",
        "peak.channels",
        "pipewire.peaks.enable",
        "pipewire.peaks.disable",
        "pipewire.peaks.toggle",
        "peak.maximum",
        "pending",
        "failed",
    ] {
        assert!(example.contains(name), "audio example omits `{name}`");
    }
    for forbidden in ["pipewire.configured_sink\"", "pipewire.configured_source\""] {
        assert!(
            !overlay.contains(forbidden),
            "audio example uses forbidden control surface `{forbidden}`"
        );
    }
}

#[test]
fn all_audio_examples_validate_built_ins_css_and_headless_rendering() {
    let root = workspace_root();
    for (package, document, kind, width, height) in [
        (
            "examples/audio-basic",
            "index.html",
            LiveDocumentKind::Panel,
            1280,
            72,
        ),
        (
            "examples/audio-basic",
            "overlay.html",
            LiveDocumentKind::TransientOverlay,
            1280,
            720,
        ),
        (
            "examples/audio-control-center",
            "panel.html",
            LiveDocumentKind::Panel,
            1280,
            58,
        ),
        (
            "examples/audio-control-center",
            "overlay.html",
            LiveDocumentKind::TransientOverlay,
            1280,
            720,
        ),
        (
            "examples/audio-inspector",
            "panel.html",
            LiveDocumentKind::Panel,
            1280,
            54,
        ),
        (
            "examples/audio-inspector",
            "overlay.html",
            LiveDocumentKind::TransientOverlay,
            1280,
            720,
        ),
    ] {
        let mut live =
            LiveDocument::load_surface_document(root.join(package), document, kind, width, height)
                .unwrap_or_else(|error| panic!("{package}/{document} is invalid: {error}"));
        live.render_for(LiveRenderRequest::new(width, height, 120).unwrap())
            .unwrap_or_else(|error| panic!("{package}/{document} did not render: {error}"));
        assert_eq!(live.snapshot().unwrap().document_parse_count, 1);
    }
}

#[test]
fn audio_examples_form_a_narrow_progression() {
    let root = workspace_root();
    let basic = read_joined(&[
        root.join("examples/audio-basic/index.html"),
        root.join("examples/audio-basic/overlay.html"),
        root.join("examples/audio-basic/style.css"),
    ]);
    for required in [
        "pipewire.availability",
        "pipewire.default_sink.description",
        "pipewire.default_sink.volume",
        "pipewire.default_sink.mute_state",
        "pipewire.audio.toggle_mute",
        "pipewire.audio.set_volume",
    ] {
        assert!(basic.contains(required), "audio-basic omits `{required}`");
    }
    for excluded in [
        "pipewire.nodes",
        "pipewire.links",
        "item.channels",
        "peak-monitor",
        "pipewire.defaults.",
    ] {
        assert!(
            !basic.contains(excluded),
            "audio-basic exceeds its onboarding scope with `{excluded}`"
        );
    }

    let control_center = read_joined(&[
        root.join("examples/audio-control-center/panel.html"),
        root.join("examples/audio-control-center/overlay.html"),
        root.join("examples/audio-control-center/style.css"),
    ]);
    for required in [
        "pipewire.configured_sink.description",
        "pipewire.configured_source.description",
        "pipewire.defaults.set_preferred_sink",
        "pipewire.defaults.set_preferred_source",
        "pipewire.nodes",
        "item.is_stream",
        "item.channels",
        "pipewire.audio.set_channel_volume",
        r#"[data-htm-state="pending"]"#,
        r#"[data-htm-state="failed"]"#,
    ] {
        assert!(
            control_center.contains(required),
            "audio-control-center omits `{required}`"
        );
    }
    for excluded in [
        "pipewire.links",
        "pipewire.link_groups",
        "peak-monitor",
        "peak.channels",
    ] {
        assert!(
            !control_center.contains(excluded),
            "audio-control-center exceeds its control scope with `{excluded}`"
        );
    }

    let inspector = read_joined(&[
        root.join("examples/audio-inspector/panel.html"),
        root.join("examples/audio-inspector/overlay.html"),
        root.join("examples/audio-inspector/style.css"),
    ]);
    for required in [
        "pipewire.links",
        "pipewire.link_groups",
        "item.link_groups",
        "item.peer.description",
        "peak-monitor",
        "peak.channels",
        "capture-adjacent",
    ] {
        assert!(
            inspector.contains(required),
            "audio-inspector omits `{required}`"
        );
    }
    assert!(
        inspector.contains(
            r#"data-htm-target="pipewire.default_source"
                 data-htm-enabled="false""#
        ),
        "the public inspector must not enable source monitoring by default"
    );
    for example in [&basic, &control_center, &inspector] {
        assert!(!example.contains(r#"max="2""#));
        assert!(!example.contains("/home/"));
        assert!(!example.contains(".internal"));
    }
}

#[test]
fn pipewire_reference_is_derived_from_the_typed_public_inventory() {
    let root = workspace_root();
    let reference = read_joined(&markdown_files(
        &root.join("docs/types/HTMShell.Services.PipeWire"),
    ));

    for key in StateBindingKey::ALL
        .into_iter()
        .filter(|key| key.as_str().starts_with("pipewire."))
    {
        assert!(
            documented_name(&reference, key.as_str()),
            "PipeWire state key is absent from the module reference: {}",
            key.as_str()
        );
        for token in key.token_values() {
            assert!(
                documented_name(&reference, token),
                "PipeWire token `{token}` for `{}` is undocumented",
                key.as_str()
            );
        }
    }
    for key in ItemBindingKey::ALL.into_iter().filter(|key| {
        key.supports_source(RepeatSource::PipeWireNodes)
            || key.supports_source(RepeatSource::PipeWireLinks)
            || key.supports_source(RepeatSource::PipeWireLinkGroups)
            || ContextualRepeatSource::ALL
                .into_iter()
                .any(|source| key.supports_contextual(source))
            || key.supports_peak_channel()
    }) {
        assert!(
            documented_name(&reference, key.as_str()),
            "PipeWire item key is absent from the module reference: {}",
            key.as_str()
        );
    }
    for key in PeakBindingKey::ALL {
        assert!(
            documented_name(&reference, key.as_str()),
            "PipeWire peak key is absent from the module reference: {}",
            key.as_str()
        );
    }
}

#[test]
fn service_validation_contract_is_tracked_and_explicit() {
    let root = workspace_root();
    let contract = fs::read_to_string(root.join("docs/architecture/service-validation.md"))
        .expect("the service validation contract is required in every checkout");
    for name in ["Clock", "UPower", "Power Profiles", "PipeWire"] {
        assert!(contract.contains(name), "missing service contract: {name}");
    }
    assert!(contract.contains("not a proof of external API parity"));
    assert!(!contract.contains(".internal"));
}

#[test]
fn clock_public_contract_is_complete_without_private_evidence() {
    let root = workspace_root();
    let reference = read_joined(&[
        root.join("docs/types/HTMShell.Services.Clock/Clock.md"),
        root.join("docs/types/HTMShell.Elements/clock-text.md"),
        root.join("docs/types/HTMShell.Actions/Clock.md"),
    ]);
    assert!(documented_name(&reference, "clock.time"));
    for attribute in CLOCK_PUBLIC_ATTRIBUTES {
        assert!(
            reference.contains(attribute),
            "undocumented clock attribute: {attribute}"
        );
    }
    for conversion in CLOCK_FORMAT_CONVERSIONS {
        assert!(
            ClockFormat::compile(conversion).is_ok(),
            "invalid public clock conversion: {conversion}"
        );
        assert!(
            reference.contains(conversion),
            "undocumented clock conversion: {conversion}"
        );
    }
}

#[test]
fn power_public_contract_is_complete_without_private_evidence() {
    let root = workspace_root();
    let reference = read_joined(&markdown_files(
        &root.join("docs/types/HTMShell.Services.UPower"),
    ));
    for key in StateBindingKey::ALL.into_iter().filter(|key| {
        ["battery.", "upower.", "power_profile."]
            .iter()
            .any(|prefix| key.as_str().starts_with(prefix))
    }) {
        assert!(
            documented_name(&reference, key.as_str()),
            "undocumented power key: {}",
            key.as_str()
        );
        for token in key.token_values() {
            assert!(
                documented_name(&reference, token),
                "undocumented power token: {token}"
            );
        }
    }
    for token in UPowerDeviceType::ALL
        .into_iter()
        .map(|value| value.token().as_str())
        .chain(
            UPowerDeviceState::ALL
                .into_iter()
                .map(|value| value.token().as_str()),
        )
        .chain(
            PowerProfile::ALL
                .into_iter()
                .map(|value| value.token().as_str()),
        )
        .chain(
            PerformanceDegradationReason::ALL
                .into_iter()
                .map(|value| value.token().as_str()),
        )
    {
        assert!(
            documented_name(&reference, token),
            "undocumented power enum token: {token}"
        );
    }
}

#[test]
fn legacy_live_examples_render_without_a_manifest() {
    for (name, kind, height) in [
        ("live-overlay", LiveDocumentKind::SingleOverlay, 960),
        ("two-surface-shell", LiveDocumentKind::Panel, 64),
        ("two-surface-shell", LiveDocumentKind::TransientOverlay, 960),
    ] {
        let root = workspace_root().join("examples").join(name);
        let mut document = LiveDocument::load_surface(root, kind, 1440, height).unwrap();
        let frame = document.render().unwrap();
        assert!(
            frame
                .premultiplied_rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] != 0),
            "{name} {kind:?}"
        );
    }
}
