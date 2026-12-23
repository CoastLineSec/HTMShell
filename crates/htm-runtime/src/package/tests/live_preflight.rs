use super::{Fixture, v1, v2_shell};
use crate::{
    LiveDocument, LiveDocumentKind, PackageErrorKind, PackageLoadError, PackageSnapshot,
    PackageSnapshotLoader, ValidatedManifest,
};
use std::fs;
use std::sync::Arc;

const PANEL: &str = r#"<main id="panel-root">
    <button id="overlay-toggle" data-htm-element="action-button" data-htm-action="overlay.toggle">Open</button>
    <time id="clock" data-htm-element="clock-text" data-htm-format="%H:%M" data-htm-time-zone="UTC"></time>
</main>"#;
const OVERLAY: &str = r#"<main id="overlay-card">
    <button id="overlay-close" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
    <button id="overlay-action" data-htm-element="action-button" data-htm-action="overlay.activate">Update</button>
    <span id="overlay-status" data-htm-element="state-text" data-htm-bind="overlay.status"></span>
</main>"#;

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    // The loader orders surfaces by ID. Make the overlay the second root.
    fixture.write_root(
        &v2_shell("org.example.live", None, "[]").replace(r#""id":"overlay""#, r#""id":"popup""#),
    );
    fs::write(fixture.root.join("panel.html"), PANEL).unwrap();
    fs::write(fixture.root.join("overlay.html"), OVERLAY).unwrap();
    fixture
}

fn publish(
    loader: &mut PackageSnapshotLoader,
    fixture: &Fixture,
) -> Result<Arc<PackageSnapshot>, PackageLoadError> {
    let candidate = loader.build_manifest_candidate(fixture.manifest())?;
    loader.publish_live(candidate)
}

#[test]
fn second_document_failure_keeps_the_pair_and_does_not_consume_a_generation() {
    let fixture = fixture();
    let mut loader = PackageSnapshotLoader::new();
    let first = publish(&mut loader, &fixture).unwrap();
    assert_eq!(first.root_manifest().unwrap().surfaces[1].id(), "popup");
    let mut panel = LiveDocument::load_surface_snapshot(
        first.clone(),
        &first.root_manifest().unwrap().surfaces[0],
        LiveDocumentKind::Panel,
        800,
        52,
    )
    .unwrap();
    let identity = panel.element_identity("overlay-toggle").unwrap();
    let clocks = panel.clock_declarations();
    assert_eq!(clocks.len(), 1);
    // The prospective panel drops the Clock. Neither that change nor the
    // second document's declarations can become current on failure.
    fs::write(
        fixture.root.join("panel.html"),
        PANEL
            .lines()
            .filter(|line| !line.contains("<time"))
            .collect::<String>(),
    )
    .unwrap();
    for (overlay, expected) in [
        (
            OVERLAY.replace("overlay-card", "wrong-card"),
            "#overlay-card",
        ),
        (
            OVERLAY.replace("overlay-status", "wrong-status"),
            "#overlay-status",
        ),
        (
            OVERLAY.replace("overlay-close", "wrong-close"),
            "#overlay-close",
        ),
        (
            OVERLAY.replace("overlay-action", "wrong-control"),
            "#overlay-action",
        ),
        (
            OVERLAY.replace("overlay.activate", "overlay.close"),
            "overlay.activate",
        ),
        (
            OVERLAY.replace("overlay.close", "overlay.activate"),
            "overlay.close",
        ),
        (
            OVERLAY.replace(
                "overlay.activate\"",
                "clock.toggle\" data-htm-target=\"clock\"",
            ),
            "clock target",
        ),
    ] {
        fs::write(fixture.root.join("overlay.html"), overlay).unwrap();
        let err = publish(&mut loader, &fixture).unwrap_err();
        assert_eq!(err.kind(), PackageErrorKind::LiveDocumentInvalid, "{err}");
        assert_eq!(err.package_id(), Some("org.example.live"));
        assert_eq!(err.logical_path(), Some("overlay.html"));
        assert!(err.to_string().contains(expected), "{err}");
        assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
        assert_eq!(panel.element_identity("overlay-toggle").unwrap(), identity);
        assert_eq!(panel.clock_declarations(), clocks);
        assert!(panel.take_action().is_none());
    }
    fs::write(fixture.root.join("overlay.html"), OVERLAY).unwrap();
    let next = publish(&mut loader, &fixture).unwrap();
    assert_eq!(next.generation().get(), first.generation().get() + 1);
    assert!(Arc::ptr_eq(loader.current().unwrap(), &next));
}

#[test]
fn live_validation_uses_captured_documents_even_for_a_package_only_caller() {
    let fixture = fixture();
    let path = fixture.root.join("panel.html");
    let good = ValidatedManifest::load(fixture.manifest()).unwrap();
    fs::write(&path, PANEL.replace("panel-root", "wrong-root")).unwrap();
    let bad = ValidatedManifest::load(fixture.manifest()).unwrap();
    let live_error = ValidatedManifest::load_live(fixture.manifest()).unwrap_err();
    fs::remove_file(&path).unwrap();
    good.validate_for_live().unwrap();
    let host_error = bad.validate_for_live().unwrap_err();
    assert_eq!(live_error.to_string(), host_error.to_string());
    assert!(host_error.to_string().contains("#panel-root"));
    assert_eq!(host_error.logical_path(), Some("panel.html"));
}

#[test]
fn replacement_rechecks_both_roots_and_keeps_captured_files_per_generation() {
    fn sheet(manifest: &ValidatedManifest) -> &[u8] {
        let panel = manifest
            .surface("panel")
            .unwrap()
            .prepared_document()
            .unwrap();
        let file = panel
            .root_resources
            .0
            .values()
            .next()
            .unwrap()
            .as_ref()
            .unwrap();
        &file.bytes
    }

    let fixture = fixture();
    let source = fixture.root.join("alternate.json");
    fs::rename(fixture.manifest(), &source).unwrap();
    let css = fixture.root.join("panel.css");
    fs::write(&css, "body {color: red}").unwrap();
    fs::write(
        fixture.root.join("panel.html"),
        format!(r#"<link rel="stylesheet" href="panel.css">{PANEL}"#),
    )
    .unwrap();
    let original = ValidatedManifest::load_live(&source).unwrap();
    let overlay = fixture.root.join("overlay.html");
    fs::write(&css, "body {color: blue}").unwrap();
    fs::write(&overlay, OVERLAY.replace("overlay-status", "broken")).unwrap();
    let err = original.prepare_replacement().unwrap_err();
    assert_eq!(err.kind(), PackageErrorKind::LiveDocumentInvalid);
    assert_eq!(err.logical_path(), Some("overlay.html"));

    fs::write(&overlay, OVERLAY).unwrap();
    let discarded = original.prepare_replacement().unwrap();
    assert_eq!(discarded.snapshot().generation().get(), 2);
    let weak = Arc::downgrade(discarded.snapshot());
    drop(discarded);
    assert!(weak.upgrade().is_none());
    let next = original.prepare_replacement().unwrap();
    assert_eq!(original.snapshot().generation().get(), 1);
    assert_eq!(next.snapshot().generation().get(), 2);
    assert_eq!(next.source(), original.source());
    assert_eq!(next.parse_count(), 1);
    assert_eq!(sheet(&original), b"body {color: red}");
    assert_eq!(sheet(&next), b"body {color: blue}");
    let third = next.prepare_replacement().unwrap();
    assert_eq!(third.snapshot().generation().get(), 3);
}

#[test]
fn replacement_preserves_native_topology_but_allows_new_content_and_initial_state() {
    let fixture = fixture();
    let manifest = fs::read_to_string(fixture.manifest()).unwrap();
    let current = ValidatedManifest::load_live(fixture.manifest()).unwrap();
    for changed in [
        manifest.replace("org.example.live", "org.example.other"),
        manifest.replace(r#""id":"panel""#, r#""id":"bar""#),
        manifest.replace(r#""id":"popup""#, r#""id":"details""#),
        // Keep the set of IDs, but exchange their roles.
        manifest
            .replace(r#""id":"panel""#, r#""id":"bar""#)
            .replace(r#""id":"popup""#, r#""id":"panel""#)
            .replace(r#""id":"bar""#, r#""id":"popup""#),
        manifest.replace(r#""thickness":52"#, r#""thickness":64"#),
        manifest.replace(r#""reserveSpace":true"#, r#""reserveSpace":false"#),
    ] {
        fs::write(fixture.manifest(), changed).unwrap();
        let err = current.prepare_replacement().unwrap_err();
        assert_eq!(err.kind(), PackageErrorKind::RootTopologyFailure);
        assert_eq!(err.logical_path(), Some("shell.json"));
    }
    let changed = manifest
        .replace("overlay.html", "details.html")
        .replace(r#""initiallyOpen":false"#, r#""initiallyOpen":true"#);
    fs::write(fixture.manifest(), changed).unwrap();
    fs::write(fixture.root.join("details.html"), OVERLAY).unwrap();
    let next = current.prepare_replacement().unwrap();
    let popup = next.surface("popup").unwrap();
    assert!(popup.overlay().unwrap().initially_open);
    assert_eq!(popup.document(), std::path::Path::new("details.html"));
    assert_eq!(next.snapshot().generation().get(), 2);
}

#[test]
fn replacement_rejects_exhausted_generation_before_reading_the_manifest() {
    let fixture = fixture();
    let mut current = ValidatedManifest::load_live(fixture.manifest()).unwrap();
    Arc::get_mut(&mut current.snapshot).unwrap().generation =
        super::PackageSnapshotGeneration(u64::MAX);
    fs::remove_file(fixture.manifest()).unwrap();
    let err = current.prepare_replacement().unwrap_err();
    assert_eq!(err.kind(), PackageErrorKind::SnapshotGenerationOverflow);
    assert_eq!(current.snapshot().generation().get(), u64::MAX);
}

#[test]
fn a_manifestless_entry_cannot_be_published_as_a_live_pair() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("index.html"), PANEL).unwrap();
    let mut loader = PackageSnapshotLoader::new();
    let candidate = loader.build_headless_candidate(&fixture.root).unwrap();
    assert_eq!(
        loader.publish_live(candidate).unwrap_err().kind(),
        PackageErrorKind::RootTopologyFailure
    );
    assert!(loader.current().is_none());
    assert_eq!(
        loader
            .load_headless(&fixture.root)
            .unwrap()
            .generation()
            .get(),
        1
    );
}

#[test]
fn required_slots_are_unambiguous_and_registered_buttons_may_be_disabled() {
    let fixture = fixture();
    let mut loader = PackageSnapshotLoader::new();
    for (panel, selector) in [
        (
            PANEL.replace("overlay-toggle", "elsewhere"),
            "#overlay-toggle",
        ),
        (
            PANEL.replace(
                r#" data-htm-element="action-button" data-htm-action="overlay.toggle""#,
                "",
            ),
            "#overlay-toggle",
        ),
        (
            PANEL.replace("overlay.toggle", "power_profile.set_balanced"),
            "overlay.toggle",
        ),
        (format!("{PANEL}<div id=panel-root></div>"), "#panel-root"),
        (
            PANEL.replace("panel-root", "other") + "<template><div id=panel-root></div></template>",
            "#panel-root",
        ),
    ] {
        fs::write(fixture.root.join("panel.html"), panel).unwrap();
        let err = publish(&mut loader, &fixture).unwrap_err();
        assert_eq!(err.kind(), PackageErrorKind::LiveDocumentInvalid, "{err}");
        assert!(err.to_string().contains(selector), "{err}");
        assert!(loader.current().is_none());
    }
    fs::write(
        fixture.root.join("panel.html"),
        PANEL.replace("<button ", "<button disabled "),
    )
    .unwrap();
    assert_eq!(
        publish(&mut loader, &fixture).unwrap().generation().get(),
        1
    );
}

#[test]
fn legacy_host_mutations_need_direct_text_and_id_buttons_in_each_document() {
    let fixture = Fixture::new();
    fixture.write_root(&v1("legacy"));
    let panel = r#"<main id="panel-root"><p id="panel-status">Ready</p><button id="overlay-toggle">Toggle</button></main>"#;
    let overlay = r#"<main id="overlay-card"><p id="overlay-status">Open</p>
        <button id="overlay-close">Close</button><button id="overlay-action">Update</button>
        <span id="output-label">Output</span></main>"#;
    let mut loader = PackageSnapshotLoader::new();
    for (panel, overlay, selector) in [
        (
            panel.replace("panel-status", "other"),
            overlay.into(),
            "#panel-status",
        ),
        (
            panel.replace("button", "span"),
            overlay.into(),
            "#overlay-toggle",
        ),
        (
            format!("{panel}<p id=panel-status>Duplicate</p>"),
            overlay.into(),
            "#panel-status",
        ),
        (
            panel.into(),
            overlay.replace(">Open<", "><span>Open</span><"),
            "#overlay-status",
        ),
        (
            panel.into(),
            overlay.replace(">Output<", "><"),
            "#output-label",
        ),
        (
            panel.into(),
            format!("{overlay}<p id=surface-id-label></p>"),
            "#surface-id-label",
        ),
    ] {
        fs::write(fixture.root.join("panel.html"), panel).unwrap();
        fs::write(fixture.root.join("overlay.html"), overlay).unwrap();
        let err = publish(&mut loader, &fixture).unwrap_err();
        assert!(err.to_string().contains(selector), "{err}");
    }
    fs::write(fixture.root.join("panel.html"), panel).unwrap();
    fs::write(fixture.root.join("overlay.html"), overlay).unwrap();
    publish(&mut loader, &fixture).unwrap();
}
