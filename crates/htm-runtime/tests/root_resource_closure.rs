use htm_runtime::{
    LiveDocument, LiveDocumentKind, LiveFrame, PackageSnapshot, PackageSnapshotLoader, SurfaceKind,
    SurfaceTemplate,
};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

type Pixel = [u8; 4];
const RED: Pixel = [255, 0, 0, 255];
const BLUE: Pixel = [0, 0, 255, 255];
const GREEN: Pixel = [0, 255, 0, 255];
const BLACK: Pixel = [0, 0, 0, 255];
const IMPORT: &str = "styles/nested/images.css";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        Self::with_stylesheets("styles/base.css", "styles/base.css")
    }

    fn with_stylesheets(panel: &str, overlay: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "htmshell-root-closure-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self(root);
        for dir in ["views", "styles/nested", "assets"] {
            fs::create_dir_all(fixture.0.join(dir)).unwrap();
        }
        fs::write(
            fixture.manifest(),
            r#"{
                "version":2, "package":{"id":"org.example.closure","kind":"shell"},
                "dependencies":[], "surfaces":[
                    {"id":"panel","kind":"panel","document":"views/panel.html","outputs":"all",
                     "edge":"top","thickness":32,"reserveSpace":true},
                    {"id":"overlay","kind":"overlay","document":"views/overlay.html",
                     "outputs":"all","initiallyOpen":false}
                ]
            }"#,
        )
        .unwrap();
        // HTML URLs are package-relative. Each sheet, including the import,
        // resolves its own URLs relative to its own logical URL.
        for (name, sheet, root_id, controls) in [
            (
                "panel",
                panel,
                "panel-root",
                r#"<span id="panel-status">Closed</span><button id="overlay-toggle">Open</button>"#,
            ),
            (
                "overlay",
                overlay,
                "overlay-card",
                r#"<span id="overlay-status">Open</span><button id="overlay-action">Act</button>
                   <button id="overlay-close">Close</button>"#,
            ),
        ] {
            fs::write(
                fixture.0.join(format!("views/{name}.html")),
                format!(
                    r#"<!doctype html><html><head><link rel="stylesheet" href="{sheet}">
                    </head><body><main id="{root_id}">
                        <img src="assets/shared.png" alt="">
                        <div class="shared"></div><div class="late"></div>
                        <aside hidden>{controls}</aside>
                    </main></body></html>"#
                ),
            )
            .unwrap();
        }
        fs::write(
            fixture.0.join("styles/base.css"),
            r#"@import "nested/images.css";
               body { margin: 0; background: black }
               main { display: flex; background: black }
               img, div { width: 16px; height: 16px }"#,
        )
        .unwrap();
        fixture.import("first.png");
        fixture.png("first.png", GREEN);
        fixture
    }

    fn manifest(&self) -> PathBuf {
        self.0.join("shell.json")
    }

    fn import(&self, late: &str) {
        fs::write(
            self.0.join(IMPORT),
            format!(
                ".shared {{ background-image: url(../../assets/shared.png) }}
                 .open .late, .activated .late {{ background-image: url(../../assets/{late}) }}"
            ),
        )
        .unwrap();
    }

    fn png(&self, name: &str, pixel: Pixel) {
        let file = fs::File::create(self.0.join("assets").join(name)).unwrap();
        PngEncoder::new(file)
            .write_image(&pixel.repeat(16 * 16), 16, 16, ExtendedColorType::Rgba8)
            .unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pixel(frame: &LiveFrame, x: usize) -> Pixel {
    let offset = (8 * frame.buffer_width as usize + x) * 4;
    frame.premultiplied_rgba[offset..offset + 4]
        .try_into()
        .unwrap()
}

fn instantiate(snapshot: &Arc<PackageSnapshot>, surface: &SurfaceTemplate) -> LiveDocument {
    let kind = match surface.kind() {
        SurfaceKind::Panel => LiveDocumentKind::Panel,
        SurfaceKind::Overlay => LiveDocumentKind::TransientOverlay,
    };
    let live =
        LiveDocument::load_surface_snapshot(Arc::clone(snapshot), surface, kind, 64, 32).unwrap();
    assert_eq!(
        live.package_snapshot_generation(),
        Some(snapshot.generation())
    );
    live
}

fn assert_surface_pixels(snapshot: &Arc<PackageSnapshot>, shared: Pixel, late: Pixel) {
    for surface in &snapshot.root_manifest().unwrap().surfaces {
        let mut live = instantiate(snapshot, surface);
        let kind = live.kind();
        let frame = live.render().unwrap();
        assert_eq!(pixel(&frame, 8), shared, "{kind:?} img");
        assert_eq!(pixel(&frame, 24), shared, "{kind:?} imported background");
        assert_eq!(pixel(&frame, 40), BLACK, "{kind:?} inactive background");

        let changed = match surface.kind() {
            SurfaceKind::Panel => live.update_panel_state(true, "open"),
            SurfaceKind::Overlay => live.update_overlay_state(1, "activate"),
        };
        assert!(changed.unwrap());
        // No unrelated resize or interaction should be required to see a captured image.
        assert_eq!(
            pixel(&live.render().unwrap(), 40),
            late,
            "{kind:?} activated"
        );
    }
}

#[test]
fn each_generation_renders_its_own_imports_and_images_after_package_removal() {
    let fixture = Fixture::new();
    fixture.png("shared.png", RED);
    let mut loader = PackageSnapshotLoader::new();
    let first = loader.load_manifest(fixture.manifest()).unwrap();

    fixture.png("shared.png", BLUE);
    fixture.import("second.png");
    fixture.png("second.png", RED);
    fs::remove_file(fixture.0.join("assets/first.png")).unwrap();
    let candidate = loader.build_manifest_candidate(fixture.manifest()).unwrap();
    assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
    assert_surface_pixels(&first, RED, GREEN);

    // Neither publication nor instantiation can depend on the directory
    // still existing. Reinstantiate the older generation after the new one.
    drop(fixture);
    assert!(!first.composition_root().try_exists().unwrap());
    let second = loader.publish(candidate).unwrap();
    assert_eq!(second.generation().get(), first.generation().get() + 1);
    assert_surface_pixels(&second, BLUE, RED);
    assert_surface_pixels(&first, RED, GREEN);
}

#[test]
fn a_missing_shared_image_stays_missing_until_the_next_generation() {
    let fixture = Fixture::new();
    let mut loader = PackageSnapshotLoader::new();
    let candidate = loader.build_manifest_candidate(fixture.manifest()).unwrap();
    fixture.png("shared.png", BLUE);
    let missing = loader.publish(candidate).unwrap();
    let repaired = loader.load_manifest(fixture.manifest()).unwrap();
    // Both surfaces and both access paths share one file charge.
    let size = fs::metadata(fixture.0.join("assets/shared.png"))
        .unwrap()
        .len();
    assert_eq!(repaired.bytes_read(), missing.bytes_read() + size);
    assert_surface_pixels(&repaired, BLUE, GREEN);
    assert_surface_pixels(&missing, BLACK, GREEN);
}

#[test]
fn a_cyclic_import_rejects_replacement_without_disturbing_the_retained_snapshot() {
    let fixture = Fixture::new();
    fixture.png("shared.png", RED);
    let mut loader = PackageSnapshotLoader::new();
    let first = loader.load_manifest(fixture.manifest()).unwrap();
    fs::write(fixture.0.join(IMPORT), "@import url(../base.css);").unwrap();
    assert!(loader.build_manifest_candidate(fixture.manifest()).is_err());
    assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
    assert_surface_pixels(&first, RED, GREEN);
}

#[cfg(unix)]
#[test]
fn stylesheet_aliases_preserve_their_own_url_bases_and_capture_image_targets_once() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::with_stylesheets("panel/light.css", "overlay/dark.css");
    fixture.png("shared.png", RED);
    fs::write(
        fixture.0.join("theme.css"),
        "body { margin: 0 } main { display: flex } img, div { width: 16px; height: 16px }
         .shared { background-image: url(icon.png) }",
    )
    .unwrap();
    for (dir, sheet) in [("panel", "light.css"), ("overlay", "dark.css")] {
        let base = fixture.0.join(dir);
        fs::create_dir(&base).unwrap();
        symlink("../theme.css", base.join(sheet)).unwrap();
        symlink("../assets/shared.png", base.join("icon.png")).unwrap();
    }
    let mut loader = PackageSnapshotLoader::new();
    let shared = loader.load_manifest(fixture.manifest()).unwrap();
    let target = fixture.0.join("overlay/icon.png");
    fs::remove_file(&target).unwrap();
    symlink("../assets/first.png", target).unwrap();
    let switched = loader.load_manifest(fixture.manifest()).unwrap();
    let extra = fs::metadata(fixture.0.join("assets/first.png"))
        .unwrap()
        .len();
    assert_eq!(switched.bytes_read(), shared.bytes_read() + extra);
    drop(fixture);
    assert!(!shared.composition_root().try_exists().unwrap());

    for (snapshot, overlay) in [(&shared, RED), (&switched, GREEN)] {
        for surface in &snapshot.root_manifest().unwrap().surfaces {
            let kind = surface.kind();
            let expected = match kind {
                SurfaceKind::Panel => RED,
                SurfaceKind::Overlay => overlay,
            };
            let frame = instantiate(snapshot, surface).render().unwrap();
            assert_eq!(pixel(&frame, 8), RED, "{kind:?} direct image");
            assert_eq!(pixel(&frame, 24), expected, "{kind:?} stylesheet alias");
        }
    }
}

#[test]
fn same_generation_number_from_another_loader_does_not_authorize_a_surface() {
    let fixture = Fixture::new();
    let first = PackageSnapshotLoader::new()
        .load_manifest(fixture.manifest())
        .unwrap();
    let second = PackageSnapshotLoader::new()
        .load_manifest(fixture.manifest())
        .unwrap();
    assert_eq!(first.generation(), second.generation());
    let surface = first
        .root_manifest()
        .unwrap()
        .surfaces
        .iter()
        .find(|s| s.kind() == SurfaceKind::Panel)
        .unwrap();
    let result =
        LiveDocument::load_surface_snapshot(second, surface, LiveDocumentKind::Panel, 64, 32);
    assert!(
        matches!(result,Err(htm_runtime::RuntimeError::InvalidPackage(detail)) if detail.contains("does not belong"))
    );
}

#[test]
fn import_chains_have_a_bound_even_without_cycles() {
    let fixture = Fixture::new();
    let mut loader = PackageSnapshotLoader::new();
    fs::write(fixture.0.join("styles/base.css"), "@import '1';").unwrap();
    for depth in 1..15 {
        fs::write(
            fixture.0.join(format!("styles/{depth}")),
            format!("@import '{}';", depth + 1),
        )
        .unwrap();
    }
    fs::write(fixture.0.join("styles/15"), ".late { color: red }").unwrap();
    let first = loader.load_manifest(fixture.manifest()).unwrap();
    fs::write(fixture.0.join("styles/15"), "@import '16';").unwrap();
    fs::write(fixture.0.join("styles/16"), ".late { color: blue }").unwrap();
    let err = loader.load_manifest(fixture.manifest()).unwrap_err();
    assert_eq!(err.kind(), htm_runtime::PackageErrorKind::RootResourceLimit);
    assert_eq!(err.package_id(), Some("org.example.closure"));
    assert!(Arc::ptr_eq(&first, loader.current().unwrap()));
}

#[test]
fn invalid_embedded_import_cannot_replace_the_current_snapshot() {
    let fixture = Fixture::new();
    let mut loader = PackageSnapshotLoader::new();
    let first = loader.load_manifest(fixture.manifest()).unwrap();
    fs::write(
        fixture.0.join("views/overlay.html"),
        r#"<style>@import "";</style>"#,
    )
    .unwrap();
    let err = loader.load_manifest(fixture.manifest()).unwrap_err();
    assert_eq!(
        err.kind(),
        htm_runtime::PackageErrorKind::RootResourceInvalid
    );
    assert_eq!(err.logical_path(), Some("views/overlay.html"));
    assert!(Arc::ptr_eq(&first, loader.current().unwrap()));
}

#[test]
fn headless_capture_charges_raster_footprints_by_url_not_usage_or_file_extension() {
    // Metadata only: exercise the bounds without allocating a large pixel buffer.
    fn header(width: u32) -> Vec<u8> {
        let mut bytes = vec![];
        let mut writer = png::Encoder::new(&mut bytes, width, 4096)
            .write_header()
            .unwrap();
        writer.write_chunk(png::chunk::IDAT, &[0; 8]).unwrap();
        drop(writer);
        bytes
    }
    let fixture = Fixture::new();
    fs::remove_file(fixture.manifest()).unwrap();
    let path = fixture.0.join("assets/image.bin");
    fs::write(&path, header(4096)).unwrap();
    let input = fixture.0.join("index.html");
    let four = (0..4)
        .map(|id| format!(r#"<img src="assets/image.bin#{id}">"#))
        .collect::<String>();
    let mut loader = PackageSnapshotLoader::new();
    fs::write(&input, format!("{four}{four}")).unwrap();
    let first = loader.load_headless(&fixture.0).unwrap();
    fs::write(&input, format!(r#"{four}<img src="assets/image.bin#4">"#)).unwrap();
    let err = loader.load_headless(&fixture.0).unwrap_err();
    assert_eq!(err.kind(), htm_runtime::PackageErrorKind::RootResourceLimit);
    fs::write(&input, r#"<img src="assets/image.bin">"#).unwrap();
    fs::write(path, header(4097)).unwrap();
    let err = loader.load_headless(&fixture.0).unwrap_err();
    assert_eq!(err.kind(), htm_runtime::PackageErrorKind::RootResourceLimit);
    assert!(Arc::ptr_eq(&first, loader.current().unwrap()));
}

#[test]
fn sheet_relative_custom_property_and_embedded_import_survive_after_deletion() {
    let fixture = Fixture::new();
    fixture.png("shared.png", RED);
    for name in ["panel", "overlay"] {
        let path = fixture.0.join(format!("views/{name}.html"));
        let html = fs::read_to_string(&path)
            .unwrap()
            .replace(
                r#"<link rel="stylesheet" href="styles/base.css">"#,
                // HTML style elements contain raw text: Blitz no longer decodes
                // HTML character references inside the stylesheet.
                r#"<style>@import "styles/base.css";</style>"#,
            )
            .replace("<body>", r#"<body style="--art:url(first.png)">"#);
        fs::write(&path, html).unwrap();
    }
    fs::rename(
        fixture.0.join("assets/first.png"),
        fixture.0.join("styles/nested/first.png"),
    )
    .unwrap();
    fs::write(
        fixture.0.join(IMPORT),
        r#"
       .shared { background: url(../../assets/shared.png) }
       .open .late, .activated .late { background-image: var(--art) }"#,
    )
    .unwrap();
    let snapshot = PackageSnapshotLoader::new()
        .load_manifest(fixture.manifest())
        .unwrap();
    drop(fixture);
    assert_surface_pixels(&snapshot, RED, GREEN);
}

#[test]
fn registered_custom_images_are_captured_at_the_definition_base() {
    let fixture = Fixture::new();
    fs::remove_file(fixture.manifest()).unwrap();
    fs::write(fixture.0.join("index.html"),
        r#"<link rel="stylesheet" href="styles/base.css"><style>p { background:var(--art) }</style>"#).unwrap();
    let sheet = fixture.0.join("styles/base.css");
    fs::write(
        &sheet,
        r#"@property --art { syntax: "<image>"; inherits: true; initial-value: url(first.png); }"#,
    )
    .unwrap();
    let mut loader = PackageSnapshotLoader::new();
    let first = loader.load_headless(&fixture.0).unwrap();
    let moved = fixture.0.join("styles/first.png");
    fs::rename(fixture.0.join("assets/first.png"), &moved).unwrap();
    let second = loader.load_headless(&fixture.0).unwrap();
    assert_eq!(
        second.bytes_read(),
        first.bytes_read() + fs::metadata(moved).unwrap().len()
    );
}

#[test]
fn repeated_uses_bound_candidate_work_even_for_a_single_asset() {
    let fixture = Fixture::new();
    fs::remove_file(fixture.manifest()).unwrap();
    let loader = PackageSnapshotLoader::new();
    let path = fixture.0.join("index.html");
    let image = r#"<img src="assets/first.png">"#;
    fs::write(&path, image.repeat(16_384)).unwrap();
    let first = loader.build_headless_candidate(&fixture.0).unwrap();
    assert_eq!(
        first.bytes_read(),
        16_384 * image.len() as u64
            + fs::metadata(fixture.0.join("assets/first.png"))
                .unwrap()
                .len()
    );
    fs::write(&path, image.repeat(16_385)).unwrap();
    let error = loader.build_headless_candidate(&fixture.0).unwrap_err();
    assert_eq!(
        error.kind(),
        htm_runtime::PackageErrorKind::RootResourceLimit
    );
}
