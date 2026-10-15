use htm_runtime::{
    ComponentInputName, ComponentInputValue, LiveDocument, LiveDocumentKind,
    MAX_COMPONENT_INSTANCES_PER_DOCUMENT, PackageErrorKind, PackageSnapshotLoader, StateBindingKey,
};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct Fixture(PathBuf);

impl Fixture {
    fn new(instances: usize, state: bool) -> Self {
        let root = std::env::temp_dir().join(format!(
            "htmshell-default-sharing-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir_all(&root).unwrap();
        let mut inputs: Vec<_> = (0..63)
            .map(|index| {
                serde_json::json!({
                    "name":format!("value-{index}"),"type":"string","default":"x".repeat(4_000),
                })
            })
            .collect();
        let aliases = if state {
            inputs.push(serde_json::json!({"name":"clock","type":"state-reference","valueType":"string","required":true}));
            serde_json::json!([{"name":"clock-time","source":"clock.time","valueType":"string"}])
        } else {
            serde_json::json!([])
        };
        let manifest = serde_json::json!({
            "version":2,"package":{"id":"org.example.defaults","kind":"shell","version":"1.0.0"},
            "dependencies":[],"components":[{"name":"shared-card","source":"card.html","inputs":inputs}],
            "surfaces":[
                {"id":"panel","kind":"panel","document":"panel.html","outputs":"all","edge":"top","thickness":96,"reserveSpace":true,"stateReferences":aliases},
                {"id":"overlay","kind":"overlay","document":"overlay.html","outputs":"all","initiallyOpen":false,"stateReferences":aliases}
            ],
        });
        let manifest = serde_json::to_vec(&manifest).unwrap();
        assert!(manifest.len() < 256 * 1024);
        fs::write(root.join("shell.json"), manifest).unwrap();
        let body = if state {
            r#"<span data-htm-element="state-text" data-htm-bind="input.clock"></span>"#
        } else {
            "<span>static</span>"
        };
        fs::write(
            root.join("card.html"),
            format!(r#"<template data-htm-component="shared-card">{body}</template>"#),
        )
        .unwrap();
        let fixture = Self(root);
        fixture.write_roots(instances, state);
        fixture
    }

    fn write_roots(&self, instances: usize, state: bool) {
        let invocation = if state {
            r#"<htm-use component="shared-card" input-clock="state:clock-time"></htm-use>"#
        } else {
            r#"<htm-use component="shared-card"></htm-use>"#
        };
        let uses = invocation.repeat(instances);
        fs::write(
            self.0.join("index.html"),
            if state { "<p>root</p>" } else { &uses },
        )
        .unwrap();
        fs::write(
            self.0.join("panel.html"),
            format!(
                r#"<main id="panel-root">{uses}<button id="overlay-toggle">Open</button></main>"#
            ),
        )
        .unwrap();
        fs::write(self.0.join("overlay.html"), format!(r#"<main id="overlay-card">{uses}<p id="overlay-status">Closed</p><button id="overlay-close">Close</button><button id="overlay-action">Act</button></main>"#)).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn shared_defaults_survive_maximum_instances_without_repeated_payload_or_map_allocations() {
    let fixture = Fixture::new(MAX_COMPONENT_INSTANCES_PER_DOCUMENT, false);
    let mut loader = PackageSnapshotLoader::new();
    let snapshot = loader.load_headless(&fixture.0).unwrap();
    let panel = snapshot
        .root_manifest()
        .unwrap()
        .surfaces
        .iter()
        .find(|surface| surface.id() == "panel")
        .unwrap();
    let first = LiveDocument::load_surface_snapshot(
        Arc::clone(&snapshot),
        panel,
        LiveDocumentKind::Panel,
        800,
        96,
    )
    .unwrap();
    let second = LiveDocument::load_surface_snapshot(
        Arc::clone(&snapshot),
        panel,
        LiveDocumentKind::Panel,
        800,
        96,
    )
    .unwrap();
    assert_eq!(
        first.component_instances().len(),
        MAX_COMPONENT_INSTANCES_PER_DOCUMENT
    );
    let inputs = first.component_instances()[0].inputs();
    assert_eq!(inputs.values().len(), 63);
    let definition = &snapshot.components().definitions()[0];
    for input in inputs.values() {
        let declaration = definition
            .inputs()
            .iter()
            .find(|declaration| declaration.name() == input.declaration().name())
            .unwrap();
        assert!(std::ptr::eq(declaration.default().unwrap(), input.value()));
    }
    let first_values = inputs.values().as_ptr();
    let first_version = inputs.version().deterministic_string().as_ptr();
    let mut identities = BTreeSet::new();
    for instance in first
        .component_instances()
        .iter()
        .chain(second.component_instances())
    {
        assert_eq!(instance.inputs().values().as_ptr(), first_values);
        assert_eq!(
            instance.inputs().version().deterministic_string().as_ptr(),
            first_version
        );
        assert!(identities.insert(instance.id().deterministic_string()));
    }

    // Full expanded diagnostics would repeat the payload and version thousands
    // of times. Refuse that optional output before cloning, not the candidate.
    let error = snapshot.deterministic_json().unwrap_err();
    assert_eq!(error.io_error_kind(), Some(std::io::ErrorKind::InvalidData));
    assert!(error.to_string().contains("component input diagnostics"));
    assert!(Arc::ptr_eq(loader.current().unwrap(), &snapshot));
    assert_eq!(
        loader.current().unwrap().generation(),
        snapshot.generation()
    );
    fixture.write_roots(MAX_COMPONENT_INSTANCES_PER_DOCUMENT + 1, false);
    assert_eq!(
        loader
            .build_headless_candidate(&fixture.0)
            .unwrap_err()
            .kind(),
        PackageErrorKind::ComponentInstanceLimit
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &snapshot));
}

#[test]
fn mixed_state_maps_share_literals_but_keep_output_local_reference_values() {
    let fixture = Fixture::new(16, true);
    let snapshot = PackageSnapshotLoader::new()
        .load_manifest(fixture.0.join("shell.json"))
        .unwrap();
    let panel = snapshot
        .root_manifest()
        .unwrap()
        .surfaces
        .iter()
        .find(|surface| surface.id() == "panel")
        .unwrap();
    let mut first = LiveDocument::load_surface_snapshot(
        Arc::clone(&snapshot),
        panel,
        LiveDocumentKind::Panel,
        800,
        96,
    )
    .unwrap();
    let second = LiveDocument::load_surface_snapshot(
        Arc::clone(&snapshot),
        panel,
        LiveDocumentKind::Panel,
        800,
        96,
    )
    .unwrap();
    let value_name = ComponentInputName::parse("value-0").unwrap();
    let state_name = ComponentInputName::parse("clock").unwrap();
    let default = snapshot.components().definitions()[0].inputs()[0]
        .default()
        .unwrap();
    let mut state_ids = BTreeSet::new();
    for instance in first
        .component_instances()
        .iter()
        .chain(second.component_instances())
    {
        assert!(std::ptr::eq(
            instance.inputs().get(&value_name).unwrap(),
            default
        ));
        let ComponentInputValue::StateReference(value) =
            instance.inputs().get(&state_name).unwrap()
        else {
            panic!("state reference expected")
        };
        assert!(state_ids.insert(value.deterministic_id().to_owned()));
        assert_eq!(value.source(), StateBindingKey::ClockTime);
    }
    assert_eq!(
        first
            .apply_bound_text(&[(StateBindingKey::ClockTime, "12:34".to_owned())])
            .unwrap()
            .changed_text_elements,
        16
    );
    assert!(
        first
            .component_instances()
            .iter()
            .all(|instance| std::ptr::eq(instance.inputs().get(&value_name).unwrap(), default))
    );
}
