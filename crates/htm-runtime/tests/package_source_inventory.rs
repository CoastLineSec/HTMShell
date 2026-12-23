use htm_runtime::{PackageErrorKind, PackageSnapshotLoader, PackageSourceEntry, PackageSourceRole};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        for _ in 0..1_000 {
            let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "htmshell-source-inventory-{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Self { root },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create inventory fixture: {error}"),
            }
        }
        panic!("no unused inventory fixture directory");
    }

    fn write(&self, relative: &str, bytes: impl AsRef<[u8]>) {
        let path = self.root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn manifest(&self, relative: &str, value: &Value) {
        self.write(relative, serde_json::to_vec_pretty(value).unwrap());
    }

    fn root_documents(&self) {
        for path in ["panel.html", "overlay.html", "index.html"] {
            self.write(path, "<!doctype html><html><body><p>Root</p></body></html>");
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn surfaces() -> Value {
    json!([
        {"id":"panel", "kind":"panel", "document":"panel.html", "outputs":"all",
         "edge":"top", "thickness":48, "reserveSpace":true},
        {"id":"overlay", "kind":"overlay", "document":"overlay.html", "outputs":"all",
         "initiallyOpen":false}
    ])
}

fn shell(version: u32) -> Value {
    match version {
        1 => json!({"version":1, "id":"inventory-shell", "surfaces":surfaces()}),
        2 => json!({
            "version":2,
            "package":{"id":"org.example.shell", "kind":"shell"},
            "dependencies":[], "components":[], "surfaces":surfaces()
        }),
        _ => unreachable!(),
    }
}

fn library(id: &str) -> Value {
    json!({
        "version":2, "package":{"id":id, "kind":"library"},
        "dependencies":[], "components":[]
    })
}

fn dependency(alias: &str, id: &str, path: &str) -> Value {
    json!({"alias":alias, "id":id, "path":path})
}

fn svg() -> &'static str {
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 3"><rect width="4" height="3" fill="#55aaff"/></svg>"##
}

fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(&[255, 0, 0, 255], 1, 1, ExtendedColorType::Rgba8)
        .unwrap();
    bytes
}

fn entry<'a>(
    inventory: &'a [PackageSourceEntry],
    package: &str,
    path: &str,
) -> &'a PackageSourceEntry {
    let matches: Vec<_> = inventory
        .iter()
        .filter(|entry| {
            entry.package_id().as_str() == package && entry.logical_path() == Path::new(path)
        })
        .collect();
    assert_eq!(matches.len(), 1, "expected one record for {package}:{path}");
    matches[0]
}

fn assert_ordered_relative(inventory: &[PackageSourceEntry]) {
    let keys: Vec<_> = inventory
        .iter()
        .map(|entry| (entry.package_id().as_str(), entry.logical_path()))
        .collect();
    assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    for entry in inventory {
        assert!(entry.logical_path().is_relative());
        assert!(entry.composition_relative_path().is_relative());
        assert!(!entry.roles().is_empty());
        assert!(entry.roles().windows(2).all(|pair| pair[0] < pair[1]));
    }
}

#[test]
fn manifest_and_headless_modes_inventory_only_their_actual_entries_for_both_schemas() {
    for version in [1, 2] {
        let fixture = Fixture::new();
        fixture.root_documents();
        fixture.manifest("shell.json", &shell(version));
        fixture.write("unreferenced.txt", "not part of the graph");
        let owner = if version == 1 {
            "local.inventory-shell"
        } else {
            "org.example.shell"
        };

        let mut loader = PackageSnapshotLoader::new();
        let candidate = loader
            .build_manifest_candidate(fixture.root.join("shell.json"))
            .unwrap();
        let candidate_inventory = candidate.source_inventory().to_vec();
        assert_eq!(candidate_inventory.len(), 3);
        assert_ordered_relative(&candidate_inventory);
        assert_eq!(
            entry(&candidate_inventory, owner, "shell.json").roles(),
            &[PackageSourceRole::Manifest]
        );
        for path in ["panel.html", "overlay.html"] {
            assert_eq!(
                entry(&candidate_inventory, owner, path).roles(),
                &[PackageSourceRole::SurfaceDocument]
            );
        }
        let published = loader.publish(candidate).unwrap();
        assert_eq!(published.source_inventory(), candidate_inventory);

        let headless_candidate = loader.build_headless_candidate(&fixture.root).unwrap();
        assert_eq!(headless_candidate.source_inventory().len(), 4);
        assert_eq!(
            entry(headless_candidate.source_inventory(), owner, "index.html").roles(),
            &[PackageSourceRole::HeadlessEntry]
        );
        let headless = loader.publish(headless_candidate).unwrap();
        assert_ordered_relative(headless.source_inventory());
        for original in published.source_inventory() {
            assert!(headless.source_inventory().contains(original));
        }
        assert_eq!(published.source_inventory(), candidate_inventory);
    }
}

#[test]
fn manifestless_headless_inventory_has_no_invented_manifest_or_surface() {
    let fixture = Fixture::new();
    fixture.root_documents();
    let mut loader = PackageSnapshotLoader::new();
    let candidate = loader.build_headless_candidate(&fixture.root).unwrap();
    assert_eq!(candidate.source_inventory().len(), 1);
    let source = entry(
        candidate.source_inventory(),
        "local.headless-root",
        "index.html",
    );
    assert_eq!(source.roles(), &[PackageSourceRole::HeadlessEntry]);
    assert_eq!(source.composition_relative_path(), Path::new("index.html"));
    let inventory = candidate.source_inventory().to_vec();
    let snapshot = loader.publish(candidate).unwrap();
    assert_eq!(snapshot.source_inventory(), inventory);
}

#[test]
fn shared_documents_styles_and_catalog_assets_merge_roles_without_duplicate_records() {
    let fixture = Fixture::new();
    fixture.root_documents();
    let resources = json!([
        {"name":"icon", "type":"raster", "source":"assets/icon.png"},
        {"name":"symbol", "type":"svg", "source":"assets/symbol.svg"}
    ]);
    let mut manifest = shell(2);
    manifest["components"] = json!([
        {"name":"first-row", "source":"components/shared.html", "styles":["components/shared.css"],
         "resources":resources},
        {"name":"second-row", "source":"components/shared.html", "styles":["components/shared.css"],
         "resources":resources}
    ]);
    for surface in manifest["surfaces"].as_array_mut().unwrap() {
        surface["document"] = json!("index.html");
        surface["resources"] = resources.clone();
    }
    manifest["surfaces"][0]["document"] = json!("./index.html");
    fixture.manifest("shell.json", &manifest);
    fixture.write(
        "components/shared.html",
        r#"<template data-htm-component="first-row"><span class="label">First</span></template>
           <template data-htm-component="second-row"><span class="label">Second</span></template>"#,
    );
    fixture.write("components/shared.css", ".label { color: red; }");
    fixture.write("assets/icon.png", png());
    fixture.write("assets/symbol.svg", svg());

    // Neither component is instantiated. Their declared files are still eagerly read.
    let snapshot = PackageSnapshotLoader::new()
        .load_headless(&fixture.root)
        .unwrap();
    let inventory = snapshot.source_inventory();
    assert_eq!(inventory.len(), 6);
    assert_ordered_relative(inventory);
    assert_eq!(
        entry(inventory, "org.example.shell", "index.html").roles(),
        &[
            PackageSourceRole::SurfaceDocument,
            PackageSourceRole::HeadlessEntry
        ]
    );
    for (path, role) in [
        (
            "components/shared.html",
            PackageSourceRole::ComponentDocument,
        ),
        (
            "components/shared.css",
            PackageSourceRole::ComponentStylesheet,
        ),
        ("assets/icon.png", PackageSourceRole::RasterResource),
        ("assets/symbol.svg", PackageSourceRole::SvgResource),
    ] {
        assert_eq!(entry(inventory, "org.example.shell", path).roles(), &[role]);
    }
    assert_eq!(snapshot.component_resources().sources().len(), 2);
    assert_eq!(snapshot.component_styles().sources().len(), 1);
}

fn diamond_fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.root_documents();
    let mut root = shell(2);
    root["dependencies"] = json!([
        dependency("controls", "org.example.controls", "packages/controls"),
        dependency("shared", "org.example.shared", "packages/controls/shared")
    ]);
    fixture.manifest("shell.json", &root);
    let mut controls = library("org.example.controls");
    controls["dependencies"] = json!([dependency("shared", "org.example.shared", "shared")]);
    fixture.manifest("packages/controls/shell.json", &controls);
    let mut shared = library("org.example.shared");
    shared["components"] = json!([{
        "name":"badge-mark", "source":"components/badge.html",
        "styles":["components/badge.css"],
        "resources":[{"name":"symbol", "type":"svg", "source":"assets/symbol.svg"}]
    }]);
    fixture.manifest("packages/controls/shared/shell.json", &shared);
    fixture.write(
        "packages/controls/shared/components/badge.html",
        r#"<template data-htm-component="badge-mark"><span class="badge">Badge</span></template>"#,
    );
    fixture.write(
        "packages/controls/shared/components/badge.css",
        ".badge { color: blue; }",
    );
    fixture.write("packages/controls/shared/assets/symbol.svg", svg());
    fixture
}

#[test]
fn dependency_diamond_is_deduplicated_and_order_is_independent_of_location_and_traversal() {
    let first_fixture = diamond_fixture();
    let second_fixture = diamond_fixture();
    let first = PackageSnapshotLoader::new()
        .load_manifest(first_fixture.root.join("shell.json"))
        .unwrap();
    assert_eq!(first.packages().len(), 3);
    assert_eq!(first.source_inventory().len(), 8);
    assert_ordered_relative(first.source_inventory());
    let shared = entry(
        first.source_inventory(),
        "org.example.shared",
        "assets/symbol.svg",
    );
    assert_eq!(
        shared.composition_relative_path(),
        Path::new("packages/controls/shared/assets/symbol.svg")
    );
    let root_path = second_fixture.root.join("shell.json");
    let mut root: Value = serde_json::from_slice(&fs::read(root_path).unwrap()).unwrap();
    root["dependencies"].as_array_mut().unwrap().reverse();
    second_fixture.manifest("shell.json", &root);
    let second = PackageSnapshotLoader::new()
        .load_manifest(second_fixture.root.join("shell.json"))
        .unwrap();
    assert_eq!(first.source_inventory(), second.source_inventory());
}

#[test]
fn one_composition_file_retains_distinct_declaring_package_owners() {
    let fixture = diamond_fixture();
    let root_path = fixture.root.join("shell.json");
    let mut root: Value = serde_json::from_slice(&fs::read(root_path).unwrap()).unwrap();
    root["surfaces"][0]["resources"] = json!([{
        "name":"root-symbol", "type":"svg",
        "source":"packages/controls/shared/assets/symbol.svg"
    }]);
    fixture.manifest("shell.json", &root);
    let snapshot = PackageSnapshotLoader::new()
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    let inventory = snapshot.source_inventory();
    assert_eq!(inventory.len(), 9);
    let caller = entry(
        inventory,
        "org.example.shell",
        "packages/controls/shared/assets/symbol.svg",
    );
    let library = entry(inventory, "org.example.shared", "assets/symbol.svg");
    assert_eq!(
        caller.composition_relative_path(),
        library.composition_relative_path()
    );
    assert_ne!(caller.package_id(), library.package_id());
    assert_eq!(caller.roles(), &[PackageSourceRole::SvgResource]);
    assert_eq!(library.roles(), &[PackageSourceRole::SvgResource]);
    assert_ordered_relative(inventory);
}

#[test]
fn missing_new_library_asset_preserves_current_inventory_until_repaired_candidate_is_published() {
    let fixture = diamond_fixture();
    let mut loader = PackageSnapshotLoader::new();
    let first = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    let generation = first.generation();
    let retained_inventory = first.source_inventory().to_vec();
    let library_path = "packages/controls/shared/shell.json";
    let mut library: Value =
        serde_json::from_slice(&fs::read(fixture.root.join(library_path)).unwrap()).unwrap();
    library["components"][0]["resources"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"new-symbol", "type":"svg", "source":"assets/new-symbol.svg"}));
    fixture.manifest(library_path, &library);

    let failure = loader
        .build_manifest_candidate(fixture.root.join("shell.json"))
        .unwrap_err();
    assert_eq!(failure.kind(), PackageErrorKind::ComponentResourceMissing);
    assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
    assert_eq!(loader.current().unwrap().generation(), generation);
    assert_eq!(
        loader.current().unwrap().source_inventory(),
        retained_inventory
    );

    fixture.write("packages/controls/shared/assets/new-symbol.svg", svg());
    let candidate = loader
        .build_manifest_candidate(fixture.root.join("shell.json"))
        .unwrap();
    assert_eq!(
        candidate.source_inventory().len(),
        retained_inventory.len() + 1
    );
    assert_eq!(
        entry(
            candidate.source_inventory(),
            "org.example.shared",
            "assets/new-symbol.svg"
        )
        .roles(),
        &[PackageSourceRole::SvgResource]
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
    assert_eq!(
        loader.current().unwrap().source_inventory(),
        retained_inventory
    );
    let candidate_inventory = candidate.source_inventory().to_vec();
    let second = loader.publish(candidate).unwrap();
    assert_eq!(second.generation().get(), generation.get() + 1);
    assert!(Arc::ptr_eq(loader.current().unwrap(), &second));
    assert_eq!(second.source_inventory(), candidate_inventory);
    assert_eq!(first.source_inventory(), retained_inventory);
    for original in &retained_inventory {
        assert!(second.source_inventory().contains(original));
    }
}

#[test]
fn rejected_publication_preserves_snapshot_and_source_inventory() {
    let fixture = diamond_fixture();
    let path = fixture.root.join("shell.json");
    let mut loader = PackageSnapshotLoader::new();
    let first = loader.load_manifest(&path).unwrap();
    let retained = first.source_inventory().to_vec();
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["surfaces"][0]["document"] = json!("broken-panel.html");
    manifest["surfaces"][0]["actionReferences"] =
        json!([{"name":"toggle", "source":"overlay.toggle"}]);
    fixture.manifest("shell.json", &manifest);
    fixture.write(
        "broken-panel.html",
        r#"<html><body><span id="bad" data-htm-element="action-button" data-htm-action="overlay.toggle">Bad</span></body></html>"#,
    );
    let candidate = loader.build_manifest_candidate(&path).unwrap();
    assert_ne!(candidate.source_inventory(), retained);
    assert_eq!(
        entry(
            candidate.source_inventory(),
            "org.example.shell",
            "broken-panel.html"
        )
        .roles(),
        &[PackageSourceRole::SurfaceDocument]
    );
    let error = loader.publish(candidate).unwrap_err();
    assert_eq!(
        error.kind(),
        PackageErrorKind::ComponentActionReferenceConsumerBindingInvalid
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
    assert_eq!(loader.current().unwrap().source_inventory(), retained);
    assert_eq!(loader.current().unwrap().generation(), first.generation());
}

#[test]
fn root_provider_css_and_images_are_outside_graph_source_inventory() {
    let fixture = Fixture::new();
    fixture.root_documents();
    fixture.manifest("shell.json", &shell(2));
    let html = r#"<!doctype html><html><head><link rel="stylesheet" href="root.css">
        <style>.icon:hover { background-image: url(hover.png); }</style></head>
        <body><img class="icon" src="root.png" alt="Root resource"></body></html>"#;
    for path in ["panel.html", "overlay.html", "index.html"] {
        fixture.write(path, html);
    }
    fixture.write(
        "root.css",
        "@import url(imported.css); body { color: red; }",
    );
    fixture.write(
        "imported.css",
        "body { background-image: url(background.png); }",
    );
    for path in ["root.png", "hover.png", "background.png"] {
        fixture.write(path, png());
    }
    let mut loader = PackageSnapshotLoader::new();
    let snapshot = loader.load_headless(&fixture.root).unwrap();
    let inventory = snapshot.source_inventory().to_vec();
    let paths: Vec<_> = inventory.iter().map(|entry| entry.logical_path()).collect();
    assert_eq!(
        paths,
        ["index.html", "overlay.html", "panel.html", "shell.json"].map(Path::new)
    );

    // The per-document URL capture is separate from the declared inventory.
    // Remove all its files: only the new candidate's byte charge should change.
    let captured: u64 = [
        "root.css",
        "imported.css",
        "root.png",
        "hover.png",
        "background.png",
    ]
    .iter()
    .map(|name| fs::metadata(fixture.root.join(name)).unwrap().len())
    .sum();
    for path in [
        "root.css",
        "imported.css",
        "root.png",
        "hover.png",
        "background.png",
    ] {
        fs::remove_file(fixture.root.join(path)).unwrap();
    }
    let rebuilt = loader.build_headless_candidate(&fixture.root).unwrap();
    assert_eq!(snapshot.bytes_read(), rebuilt.bytes_read() + captured);
    assert_eq!(rebuilt.source_inventory(), inventory);
    assert_eq!(snapshot.source_inventory(), inventory);
}

#[cfg(unix)]
#[test]
fn custom_manifest_filename_remains_lossless_without_inventing_shell_json() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let fixture = Fixture::new();
    fixture.root_documents();
    let filename = PathBuf::from(OsString::from_vec(b"custom-\xff.json".to_vec()));
    fs::write(
        fixture.root.join(&filename),
        serde_json::to_vec(&shell(2)).unwrap(),
    )
    .unwrap();
    let snapshot = PackageSnapshotLoader::new()
        .load_manifest(fixture.root.join(&filename))
        .unwrap();
    assert_eq!(snapshot.source_inventory().len(), 3);
    let manifests: Vec<_> = snapshot
        .source_inventory()
        .iter()
        .filter(|entry| entry.roles().contains(&PackageSourceRole::Manifest))
        .collect();
    assert_eq!(manifests.len(), 1);
    assert_eq!(manifests[0].logical_path(), filename);
    assert_eq!(manifests[0].composition_relative_path(), filename);
    assert!(manifests[0].logical_path().to_str().is_none());
    assert_ordered_relative(snapshot.source_inventory());
}
