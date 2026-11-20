use htm_runtime::{
    COMPONENT_ACTION_REFERENCE_ACTIONS, ComponentActionTarget, ComponentInputType,
    MAX_SURFACE_ACTION_REFERENCES, PackageErrorKind, PackageSnapshot, PackageSnapshotLoader,
    ShellAction,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "htmshell-action-auth-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    fn write(&self, path: &str, contents: impl AsRef<[u8]>) {
        std::fs::write(self.root.join(path), contents).unwrap();
    }

    fn manifest(&self, panel: Value, overlay: Value) -> Value {
        self.write("panel.html", r#"<!doctype html><html><body><main id="panel-root"><time id="panel-clock" data-htm-element="clock-text" data-htm-format="%H:%M"></time><button id="overlay-toggle">Open</button></main></body></html>"#);
        self.write("overlay.html", r#"<!doctype html><html><body><main id="overlay-card"><time id="overlay-clock" data-htm-element="clock-text" data-htm-format="%H:%M"></time><p id="overlay-status">Closed</p><button id="overlay-close">Close</button><button id="overlay-action">Act</button></main></body></html>"#);
        json!({
            "version":2,
            "package":{"id":"org.example.action-shell","kind":"shell","version":"1.0.0"},
            "dependencies":[],"components":[],
            "surfaces":[
                {"id":"panel","kind":"panel","document":"panel.html","outputs":"all","edge":"top","thickness":96,"reserveSpace":true,"actionReferences":panel},
                {"id":"overlay","kind":"overlay","document":"overlay.html","outputs":"all","initiallyOpen":false,"actionReferences":overlay}
            ]
        })
    }

    fn load(
        &self,
        manifest: &Value,
    ) -> Result<Arc<PackageSnapshot>, htm_runtime::PackageLoadError> {
        self.write("shell.json", serde_json::to_vec(manifest).unwrap());
        PackageSnapshotLoader::new().load_manifest(self.root.join("shell.json"))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn surface<'a>(snapshot: &'a PackageSnapshot, id: &str) -> &'a htm_runtime::SurfaceTemplate {
    snapshot
        .root_manifest()
        .unwrap()
        .surfaces
        .iter()
        .find(|surface| surface.id() == id)
        .unwrap()
}

#[test]
fn action_reference_allowlist_contains_exactly_fourteen_existing_parameterless_actions() {
    assert_eq!(COMPONENT_ACTION_REFERENCE_ACTIONS.len(), 14);
    for action in COMPONENT_ACTION_REFERENCE_ACTIONS {
        let fixture = Fixture::new();
        let mut alias = json!({"name":"invoke","source":action.as_str()});
        if matches!(
            action,
            ShellAction::ClockEnable | ShellAction::ClockDisable | ShellAction::ClockToggle
        ) {
            alias["target"] = json!("panel-clock");
        }
        if matches!(
            action,
            ShellAction::PipeWireAudioMute
                | ShellAction::PipeWireAudioUnmute
                | ShellAction::PipeWireAudioToggleMute
        ) {
            alias["target"] = json!("pipewire.default_sink");
        }
        let is_overlay = matches!(
            action,
            ShellAction::OverlayClose | ShellAction::OverlayActivate
        );
        let manifest = fixture.manifest(
            if is_overlay {
                json!([])
            } else {
                json!([alias.clone()])
            },
            if is_overlay {
                json!([alias])
            } else {
                json!([])
            },
        );
        let snapshot = fixture.load(&manifest).unwrap();
        let surface = surface(&snapshot, if is_overlay { "overlay" } else { "panel" });
        assert_eq!(surface.action_references()[0].action(), action);
        assert_eq!(surface.action_references()[0].ordinal(), 0);
        assert_eq!(
            surface
                .prepared_document()
                .unwrap()
                .stats()
                .action_reference_values,
            0
        );
        assert_eq!(
            surface
                .prepared_document()
                .unwrap()
                .stats()
                .action_event_bindings,
            0
        );
    }
}

#[test]
fn contextual_numeric_and_unknown_action_sources_are_rejected_eagerly() {
    for action in ShellAction::ALL {
        if COMPONENT_ACTION_REFERENCE_ACTIONS.contains(&action) {
            continue;
        }
        let fixture = Fixture::new();
        let manifest = fixture.manifest(
            json!([{"name":"invoke","source":action.as_str()}]),
            json!([]),
        );
        assert_eq!(
            fixture.load(&manifest).unwrap_err().kind(),
            PackageErrorKind::SurfaceActionSourceIneligible
        );
    }
    let fixture = Fixture::new();
    let manifest = fixture.manifest(json!([{"name":"invoke","source":"shell.exec"}]), json!([]));
    assert_eq!(
        fixture.load(&manifest).unwrap_err().kind(),
        PackageErrorKind::SurfaceActionSourceUnknown
    );
}

#[test]
fn action_authorizations_preserve_existing_surface_kind_permissions() {
    for source in ["overlay.close", "overlay.activate"] {
        let fixture = Fixture::new();
        let manifest = fixture.manifest(json!([{"name":"invoke","source":source}]), json!([]));
        assert_eq!(
            fixture.load(&manifest).unwrap_err().kind(),
            PackageErrorKind::SurfaceActionSourceWrongSurface
        );
    }
    let fixture = Fixture::new();
    let manifest = fixture.manifest(
        json!([]),
        json!([{"name":"invoke","source":"overlay.toggle"}]),
    );
    assert_eq!(
        fixture.load(&manifest).unwrap_err().kind(),
        PackageErrorKind::SurfaceActionSourceWrongSurface
    );
}

#[test]
fn action_aliases_are_strict_ordered_bounded_and_surface_local() {
    let fixture = Fixture::new();
    let aliases = (0..MAX_SURFACE_ACTION_REFERENCES)
        .map(|index| json!({"name":format!("alias-{index}"),"source":"power_profile.set_balanced"}))
        .collect::<Vec<_>>();
    let mut manifest = fixture.manifest(
        json!(aliases),
        json!([{"name":"alias-0","source":"overlay.close"}]),
    );
    let snapshot = fixture.load(&manifest).unwrap();
    let panel = surface(&snapshot, "panel");
    let overlay = surface(&snapshot, "overlay");
    assert_eq!(panel.action_references().len(), 64);
    assert_eq!(panel.action_references()[63].ordinal(), 63);
    assert_ne!(
        panel.action_references()[0].deterministic_id(snapshot.generation()),
        overlay.action_references()[0].deterministic_id(snapshot.generation())
    );
    manifest["surfaces"][0]["actionReferences"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"overflow","source":"overlay.toggle"}));
    assert_eq!(
        fixture.load(&manifest).unwrap_err().kind(),
        PackageErrorKind::SurfaceActionReferenceAliasLimit
    );
    manifest["surfaces"][0]["actionReferences"] = json!([{"name":"same","source":"overlay.toggle"},{"name":"same","source":"overlay.toggle"}]);
    assert_eq!(
        fixture.load(&manifest).unwrap_err().kind(),
        PackageErrorKind::DuplicateSurfaceActionReferenceAlias
    );
    manifest["surfaces"][0]["actionReferences"] =
        json!([{"name":"Bad.Name","source":"overlay.toggle"}]);
    assert_eq!(
        fixture.load(&manifest).unwrap_err().kind(),
        PackageErrorKind::InvalidSurfaceActionReferenceDeclaration
    );
}

#[test]
fn action_target_profiles_reject_missing_extra_and_unapproved_targets() {
    for alias in [
        json!({"name":"invoke","source":"clock.toggle"}),
        json!({"name":"invoke","source":"clock.toggle","target":""}),
        json!({"name":"invoke","source":"pipewire.audio.mute"}),
        json!({"name":"invoke","source":"pipewire.audio.mute","target":"pipewire.configured_sink"}),
        json!({"name":"invoke","source":"pipewire.audio.mute","target":"42"}),
        json!({"name":"invoke","source":"overlay.toggle","target":"panel-clock"}),
        json!({"name":"invoke","source":"power_profile.set_balanced","target":""}),
        json!({"name":"invoke","source":"pipewire.defaults.clear_preferred_sink","target":"pipewire.default_sink"}),
    ] {
        let fixture = Fixture::new();
        let manifest = fixture.manifest(json!([alias]), json!([]));
        assert_eq!(
            fixture.load(&manifest).unwrap_err().kind(),
            PackageErrorKind::SurfaceActionTargetInvalid
        );
    }
    for (target, expected) in [
        (
            "pipewire.default_sink",
            ComponentActionTarget::PipeWireDefaultSink,
        ),
        (
            "pipewire.default_source",
            ComponentActionTarget::PipeWireDefaultSource,
        ),
    ] {
        let fixture = Fixture::new();
        let manifest = fixture.manifest(
            json!([{"name":"invoke","source":"pipewire.audio.mute","target":target}]),
            json!([]),
        );
        let snapshot = fixture.load(&manifest).unwrap();
        assert_eq!(
            surface(&snapshot, "panel").action_references()[0].target(),
            &expected
        );
    }
}

#[test]
fn even_unused_clock_aliases_require_one_root_owned_exact_clock_target() {
    for root in [
        r#"<main id="panel-root"><p id="panel-clock">not a clock</p></main>"#,
        r#"<main id="panel-root"><time id="panel-clock" data-htm-element="clock-text" data-htm-format="%H"></time><p id="panel-clock">duplicate</p></main>"#,
        r#"<main id="panel-root"><template><time id="panel-clock" data-htm-element="clock-text" data-htm-format="%H"></time></template></main>"#,
        r#"<main id="panel-root"><time id="different-clock" data-htm-element="clock-text" data-htm-format="%H"></time></main>"#,
    ] {
        let fixture = Fixture::new();
        let manifest = fixture.manifest(
            json!([{"name":"pause","source":"clock.disable","target":"panel-clock"}]),
            json!([]),
        );
        fixture.write("panel.html", root);
        assert_eq!(
            fixture.load(&manifest).unwrap_err().kind(),
            PackageErrorKind::SurfaceActionTargetInvalid
        );
    }
}

#[test]
fn action_reference_input_declarations_are_required_only_and_have_no_other_type_fields() {
    assert_eq!(
        ComponentInputType::parse("action-reference").unwrap(),
        ComponentInputType::ActionReference
    );
    for (declaration, expected) in [
        (
            json!({"name":"invoke","type":"action-reference"}),
            PackageErrorKind::ComponentActionReferenceRequiredFlagInvalid,
        ),
        (
            json!({"name":"invoke","type":"action-reference","required":false}),
            PackageErrorKind::ComponentActionReferenceRequiredFlagInvalid,
        ),
        (
            json!({"name":"invoke","type":"action-reference","required":true,"default":null}),
            PackageErrorKind::ComponentActionReferenceDefaultForbidden,
        ),
        (
            json!({"name":"invoke","type":"action-reference","required":true,"default":"overlay.toggle"}),
            PackageErrorKind::ComponentActionReferenceDefaultForbidden,
        ),
        (
            json!({"name":"invoke","type":"action-reference","required":true,"valueType":"string"}),
            PackageErrorKind::InvalidComponentActionReferenceInputDeclaration,
        ),
        (
            json!({"name":"invoke","type":"action-reference","required":true,"resourceTypes":["raster"]}),
            PackageErrorKind::InvalidComponentActionReferenceInputDeclaration,
        ),
    ] {
        let fixture = Fixture::new();
        let mut manifest = fixture.manifest(json!([]), json!([]));
        manifest["components"] =
            json!([{"name":"action-control","source":"component.html","inputs":[declaration]}]);
        fixture.write(
            "component.html",
            r#"<template data-htm-component="action-control"><p>Control</p></template>"#,
        );
        assert_eq!(fixture.load(&manifest).unwrap_err().kind(), expected);
    }
}

#[test]
fn unknown_action_authorization_and_declaration_fields_are_not_silently_ignored() {
    let fixture = Fixture::new();
    let mut manifest = fixture.manifest(
        json!([{"name":"invoke","source":"overlay.toggle","parameters":[]}]),
        json!([]),
    );
    assert_eq!(
        fixture.load(&manifest).unwrap_err().kind(),
        PackageErrorKind::UnknownField
    );
    manifest["surfaces"][0]["actionReferences"] = json!([]);
    manifest["components"] = json!([{"name":"action-control","source":"component.html","inputs":[{"name":"invoke","type":"action-reference","required":true,"parameters":[]}]}]);
    fixture.write(
        "component.html",
        r#"<template data-htm-component="action-control"><p>Control</p></template>"#,
    );
    assert_eq!(
        fixture.load(&manifest).unwrap_err().kind(),
        PackageErrorKind::UnknownField
    );
}

#[test]
fn action_authorization_diagnostics_are_finite_and_contain_no_provider_handles() {
    let fixture = Fixture::new();
    let manifest = fixture.manifest(
        json!([{"name":"pause","source":"clock.disable","target":"panel-clock"}]),
        json!([]),
    );
    let snapshot = fixture.load(&manifest).unwrap();
    let diagnostics: Value = serde_json::from_str(&snapshot.deterministic_json().unwrap()).unwrap();
    let authorization = &diagnostics["surface_action_reference_authorizations"][0];
    assert_eq!(authorization["name"], "pause");
    assert_eq!(authorization["source"], "clock.disable");
    assert_eq!(authorization["target"], "panel-clock");
    assert_eq!(authorization["target_category"], "root-clock");
    assert_eq!(
        diagnostics["prepared_root_documents"][0]["action_reference_values"],
        0
    );
    assert_eq!(
        diagnostics["prepared_root_documents"][0]["action_event_bindings"],
        0
    );
    assert!(
        !snapshot
            .deterministic_json()
            .unwrap()
            .contains(fixture.root.to_str().unwrap())
    );
}

#[test]
fn action_alias_and_required_fields_reject_null_instead_of_treating_it_as_omitted() {
    for alias in [
        json!({"name":"invoke","source":"overlay.toggle","target":null}),
        json!({"name":null,"source":"overlay.toggle"}),
        json!({"name":"invoke","source":null}),
    ] {
        let fixture = Fixture::new();
        let manifest = fixture.manifest(json!([alias]), json!([]));
        assert_eq!(
            fixture.load(&manifest).unwrap_err().kind(),
            PackageErrorKind::MalformedJson
        );
    }
    let fixture = Fixture::new();
    let mut manifest = fixture.manifest(json!([]), json!([]));
    manifest["components"] = json!([{"name":"action-control","source":"component.html","inputs":[{"name":"invoke","type":"action-reference","required":null}]}]);
    fixture.write(
        "component.html",
        r#"<template data-htm-component="action-control"><p>Control</p></template>"#,
    );
    assert_eq!(
        fixture.load(&manifest).unwrap_err().kind(),
        PackageErrorKind::MalformedJson
    );
}

#[test]
fn action_guard_sources_are_finite_and_match_each_authorized_target() {
    use htm_runtime::StateBindingKey;
    for (source, target, expected) in [
        (
            "pipewire.audio.mute",
            Some("pipewire.default_sink"),
            Some(StateBindingKey::PipeWireDefaultSinkCanSetMute),
        ),
        (
            "pipewire.audio.unmute",
            Some("pipewire.default_source"),
            Some(StateBindingKey::PipeWireDefaultSourceCanSetMute),
        ),
        (
            "pipewire.defaults.clear_preferred_sink",
            None,
            Some(StateBindingKey::PipeWireConfiguredSinkCanClear),
        ),
        (
            "pipewire.defaults.clear_preferred_source",
            None,
            Some(StateBindingKey::PipeWireConfiguredSourceCanClear),
        ),
        ("overlay.toggle", None, None),
    ] {
        let fixture = Fixture::new();
        let mut alias = json!({"name":"invoke","source":source});
        if let Some(target) = target {
            alias["target"] = json!(target);
        }
        let manifest = fixture.manifest(json!([alias]), json!([]));
        let snapshot = fixture.load(&manifest).unwrap();
        assert_eq!(
            surface(&snapshot, "panel").action_references()[0].required_enabled_binding(),
            expected
        );
    }
}

#[test]
fn replacing_a_clock_target_keeps_exact_descriptors_and_gets_fresh_authorization_identity() {
    let fixture = Fixture::new();
    let mut manifest = fixture.manifest(
        json!([{"name":"pause","source":"clock.disable","target":"panel-clock"}]),
        json!([]),
    );
    fixture.write("panel.html", r#"<!doctype html><html><body><main id="panel-root"><time id="panel-clock" data-htm-element="clock-text" data-htm-format="%H"></time><time id="other-clock" data-htm-element="clock-text" data-htm-format="%H"></time></main></body></html>"#);
    let mut loader = PackageSnapshotLoader::new();
    fixture.write("shell.json", serde_json::to_vec(&manifest).unwrap());
    let first = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    manifest["surfaces"][0]["actionReferences"][0]["target"] = json!("other-clock");
    fixture.write("shell.json", serde_json::to_vec(&manifest).unwrap());
    let second = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    let first_auth = &surface(&first, "panel").action_references()[0];
    let second_auth = &surface(&second, "panel").action_references()[0];
    assert_eq!(first_auth.target().as_str(), Some("panel-clock"));
    assert_eq!(second_auth.target().as_str(), Some("other-clock"));
    assert_ne!(
        first_auth.deterministic_id(first.generation()),
        second_auth.deterministic_id(second.generation())
    );
    assert!(
        !first_auth
            .deterministic_id(first.generation())
            .contains("panel-clock")
    );
}

#[test]
fn malformed_clock_configuration_rejects_before_publication_and_keeps_last_known_good() {
    let fixture = Fixture::new();
    let manifest = fixture.manifest(
        json!([{"name":"pause","source":"clock.disable","target":"panel-clock"}]),
        json!([]),
    );
    fixture.write("shell.json", serde_json::to_vec(&manifest).unwrap());
    let mut loader = PackageSnapshotLoader::new();
    let first = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    fixture.write("panel.html", r#"<!doctype html><html><body><main id="panel-root"><time id="panel-clock" data-htm-element="clock-text" data-htm-format="%:Y"></time></main></body></html>"#);
    let error = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap_err();
    assert_eq!(
        error.kind(),
        PackageErrorKind::ComponentActionReferenceConsumerBindingInvalid
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
    assert_eq!(loader.current().unwrap().generation(), first.generation());
    fixture.write("panel.html", r#"<!doctype html><html><body><main id="panel-root"><time id="panel-clock" data-htm-element="clock-text" data-htm-format="%H"></time></main></body></html>"#);
    let replacement = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    assert_eq!(replacement.generation().get(), first.generation().get() + 1);
}

#[test]
fn existing_audio_control_limit_counts_root_and_component_actions_before_publication() {
    let fixture = Fixture::new();
    let mut manifest = fixture.manifest(json!([{"name":"mute-output","source":"pipewire.audio.toggle_mute","target":"pipewire.default_sink"}]), json!([]));
    manifest["surfaces"][0]["stateReferences"] = json!([{"name":"can-mute","source":"pipewire.default_sink.can_set_mute","valueType":"boolean"}]);
    manifest["components"] = json!([{
        "name":"action-control","source":"component.html",
        "inputs":[{"name":"invoke","type":"action-reference","required":true},{"name":"enabled","type":"state-reference","valueType":"boolean","required":true}]
    }]);
    fixture.write("component.html", r#"<template data-htm-component="action-control"><button data-htm-element="action-button" data-htm-action="input:invoke" data-htm-enabled-bind="input.enabled">Mute</button></template>"#);
    fixture.write("shell.json", serde_json::to_vec(&manifest).unwrap());
    let write_panel = |count: usize| {
        let components = r#"<htm-use component="action-control" input-invoke="action:mute-output" input-enabled="state:can-mute"></htm-use>"#.repeat(count);
        fixture.write("panel.html", format!(r#"<!doctype html><html><body><main id="panel-root"><button id="root-mute" data-htm-element="action-button" data-htm-action="pipewire.audio.toggle_mute" data-htm-target="pipewire.default_sink" data-htm-enabled-bind="pipewire.default_sink.can_set_mute">Root mute</button>{components}</main></body></html>"#));
    };
    let mut loader = PackageSnapshotLoader::new();
    write_panel(htm_runtime::MAX_PIPEWIRE_AUDIO_CONTROLS_PER_DOCUMENT - 1);
    let first = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    write_panel(htm_runtime::MAX_PIPEWIRE_AUDIO_CONTROLS_PER_DOCUMENT);
    let error = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap_err();
    assert_eq!(
        error.kind(),
        PackageErrorKind::ComponentActionReferenceConsumerBindingInvalid
    );
    assert!(error.to_string().contains("129 PipeWire audio controls"));
    assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
    assert_eq!(loader.current().unwrap().generation(), first.generation());
}
