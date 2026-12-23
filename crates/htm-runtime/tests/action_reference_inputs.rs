use htm_runtime::{
    ComponentInputValue, ComponentSlotProjectionOutcome, LiveDocument, LiveDocumentKind,
    PackageErrorKind, PackageSnapshot, PackageSnapshotLoader, ShellAction, StateBindingKey,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "htmshell-action-inputs-{}-{nonce}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        Self { root }
    }

    fn write(&self, name: &str, contents: impl AsRef<[u8]>) {
        std::fs::write(self.root.join(name), contents).unwrap();
    }

    fn package(&self, exports: Value, definitions: &str, body: &str) -> Value {
        self.panel(body);
        self.write("overlay.html", r#"<!doctype html><html><body><section id="overlay-card"><p id="overlay-status">Closed</p><button id="overlay-close">Close</button><button id="overlay-action">Update</button></section></body></html>"#);
        self.write("components.html", definitions);
        let manifest = json!({
            "version": 2,
            "package": {"id":"org.example.action-inputs", "kind":"shell", "version":"1.0.0"},
            "dependencies": [], "components": exports,
            "surfaces": [
                {"id":"panel", "kind":"panel", "document":"panel.html", "outputs":"all", "edge":"top", "thickness":96, "reserveSpace":true,
                 "actionReferences":[{"name":"perform", "source":"overlay.toggle"}]},
                {"id":"overlay", "kind":"overlay", "document":"overlay.html", "outputs":"all", "initiallyOpen":false}
            ]
        });
        self.manifest(&manifest);
        manifest
    }

    fn panel(&self, body: &str) {
        self.write("panel.html", format!(
            "<!doctype html><html><head><style>html,body{{margin:0}}button{{display:block;width:120px;height:32px}}</style></head><body><main id=\"panel-root\">{body}<button id=\"overlay-toggle\">Root</button></main></body></html>"
        ));
    }

    fn manifest(&self, manifest: &Value) {
        self.write("shell.json", serde_json::to_vec(manifest).unwrap());
    }

    fn load(&self) -> Result<Arc<PackageSnapshot>, htm_runtime::PackageLoadError> {
        PackageSnapshotLoader::new().load_manifest(self.root.join("shell.json"))
    }

    fn live(snapshot: &Arc<PackageSnapshot>) -> LiveDocument {
        let panel = snapshot
            .root_manifest()
            .unwrap()
            .surfaces
            .iter()
            .find(|surface| surface.id() == "panel")
            .unwrap();
        LiveDocument::load_surface_snapshot(
            Arc::clone(snapshot),
            panel,
            LiveDocumentKind::Panel,
            640,
            96,
        )
        .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn action_input() -> Value {
    json!({"name":"fire", "type":"action-reference", "required":true})
}

fn export(name: &str, inputs: Value) -> Value {
    json!({"name":name, "source":"components.html", "inputs":inputs, "slots":[], "styles":[], "resources":[]})
}

fn definition(name: &str, body: &str) -> String {
    format!("<template data-htm-component=\"{name}\">{body}</template>")
}

const BUTTON: &str = r#"<button type="button" data-htm-element="action-button" data-htm-action="input:fire"><span>Invoke</span></button>"#;
const DIRECT: &str = r#"<htm-use component="action-leaf" input-fire="action:perform"></htm-use>"#;

fn direct_fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.package(
        json!([export("action-leaf", json!([action_input()]))]),
        &definition("action-leaf", BUTTON),
        DIRECT,
    );
    fixture
}

#[test]
fn direct_action_assignments_are_distinct_immutable_values_with_shared_authorization() {
    let fixture = Fixture::new();
    fixture.package(
        json!([export("action-leaf", json!([action_input()]))]),
        &definition("action-leaf", BUTTON),
        &DIRECT.repeat(2),
    );
    let snapshot = fixture.load().unwrap();
    let live = Fixture::live(&snapshot);
    let consumers = live.component_action_consumers();
    assert_eq!(consumers.len(), 2);
    let a = consumers[0].action_reference();
    let b = consumers[1].action_reference();
    assert_ne!(a.deterministic_id(), b.deterministic_id());
    assert!(Arc::ptr_eq(a.authorization(), b.authorization()));
    assert_eq!(a.action(), ShellAction::OverlayToggle);
    assert!(a.forwarding_provenance().is_empty());
    assert_ne!(consumers[0].binding_id(), consumers[1].binding_id());
    assert_ne!(consumers[0].instance_id(), consumers[1].instance_id());
    let panel = snapshot
        .root_manifest()
        .unwrap()
        .surfaces
        .iter()
        .find(|s| s.id() == "panel")
        .unwrap();
    assert_eq!(
        panel
            .prepared_document()
            .unwrap()
            .stats()
            .action_reference_values,
        2
    );
    assert_eq!(
        panel
            .prepared_document()
            .unwrap()
            .stats()
            .action_event_bindings,
        2
    );
    assert!(live.pipewire_demand().is_empty());
}

#[test]
fn two_hop_branching_forwarding_preserves_original_authority_and_distinct_hops() {
    let fixture = Fixture::new();
    let inputs = json!([action_input()]);
    let definitions = [
        definition(
            "action-root",
            r#"<htm-use component="action-middle" input-fire="input:fire"></htm-use>"#,
        ),
        definition(
            "action-middle",
            &r#"<htm-use component="action-leaf" input-fire="input:fire"></htm-use>"#.repeat(2),
        ),
        definition("action-leaf", BUTTON),
    ]
    .join("");
    fixture.package(
        json!([
            export("action-root", inputs.clone()),
            export("action-middle", inputs.clone()),
            export("action-leaf", inputs)
        ]),
        &definitions,
        r#"<htm-use component="action-root" input-fire="action:perform"></htm-use>"#,
    );
    let snapshot = fixture.load().unwrap();
    let live = Fixture::live(&snapshot);
    assert_eq!(live.component_instances().len(), 4);
    let consumers = live.component_action_consumers();
    assert_eq!(consumers.len(), 2);
    let first = consumers[0].action_reference();
    let second = consumers[1].action_reference();
    assert_eq!(first.forwarding_provenance().len(), 2);
    assert_eq!(second.forwarding_provenance().len(), 2);
    assert_eq!(
        first.forwarding_provenance()[0],
        second.forwarding_provenance()[0]
    );
    assert_ne!(
        first.forwarding_provenance()[1],
        second.forwarding_provenance()[1]
    );
    assert!(Arc::ptr_eq(first.authorization(), second.authorization()));
    assert_eq!(first.authorization().owner().surface_id(), "panel");
    let ids = live
        .component_instances()
        .iter()
        .flat_map(|instance| instance.inputs().values())
        .map(|input| {
            let ComponentInputValue::ActionReference(value) = input.value() else {
                panic!("unexpected family")
            };
            value.deterministic_id()
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(ids.len(), 4);
}

#[test]
fn fallback_action_consumer_is_callee_owned_but_projected_action_stays_caller_owned() {
    let fixture = Fixture::new();
    let mut box_export = export("action-box", json!([action_input()]));
    box_export["slots"] = json!([{"name":"default", "required":false}]);
    let definitions = [
        definition(
            "action-box",
            &format!("<section><slot>{BUTTON}</slot></section>"),
        ),
        definition(
            "action-parent",
            &format!(
                r#"<htm-use component="action-box" input-fire="input:fire">{BUTTON}</htm-use>"#
            ),
        ),
    ]
    .join("");
    fixture.package(json!([box_export, export("action-parent", json!([action_input()]))]), &definitions,
        r#"<htm-use component="action-box" input-fire="action:perform"></htm-use><htm-use component="action-parent" input-fire="action:perform"></htm-use>"#);
    let live = Fixture::live(&fixture.load().unwrap());
    assert_eq!(live.component_action_consumers().len(), 2);
    let fallback = live
        .component_action_consumers()
        .iter()
        .find(|consumer| {
            live.component_fallback_nodes()
                .iter()
                .any(|node| node.dom_slot() == consumer.node_slot())
        })
        .unwrap();
    let fallback_node = live
        .component_fallback_nodes()
        .iter()
        .find(|node| node.dom_slot() == fallback.node_slot())
        .unwrap();
    assert_eq!(fallback.instance_id(), fallback_node.instance_id());
    let projected = live
        .component_action_consumers()
        .iter()
        .find(|consumer| {
            live.projected_component_nodes()
                .iter()
                .any(|node| node.dom_slot() == consumer.node_slot())
        })
        .unwrap();
    let parent = live
        .component_instances()
        .iter()
        .find(|instance| instance.reference().name().as_str() == "action-parent")
        .unwrap();
    assert_eq!(projected.instance_id(), parent.id());
    assert!(
        live.component_slot_projections()
            .iter()
            .any(|record| record.outcome() == ComponentSlotProjectionOutcome::Fallback)
    );
    assert!(
        live.component_slot_projections()
            .iter()
            .any(|record| record.outcome() == ComponentSlotProjectionOutcome::Assigned)
    );
}

#[test]
fn root_projected_content_cannot_capture_callee_action_input() {
    let fixture = Fixture::new();
    let mut component = export("action-box", json!([action_input()]));
    component["slots"] = json!([{"name":"default", "required":false}]);
    fixture.package(
        json!([component]),
        &definition("action-box", "<slot></slot>"),
        &format!(
            r#"<htm-use component="action-box" input-fire="action:perform">{BUTTON}</htm-use>"#
        ),
    );
    assert_eq!(
        fixture.load().unwrap_err().kind(),
        PackageErrorKind::ComponentActionReferenceConsumerWrongType
    );
}

#[test]
fn sibling_input_is_not_an_implicit_namespace() {
    let fixture = Fixture::new();
    fixture.package(json!([
        export("action-owner", json!([action_input()])), export("action-sibling", json!([]))
    ]), &[definition("action-owner", BUTTON), definition("action-sibling", BUTTON)].join(""),
        r#"<htm-use component="action-owner" input-fire="action:perform"></htm-use><htm-use component="action-sibling"></htm-use>"#);
    assert_eq!(
        fixture.load().unwrap_err().kind(),
        PackageErrorKind::ComponentActionReferenceConsumerUnknown
    );
}

#[test]
fn direct_assignment_grammar_is_exact_and_required() {
    let fixture = direct_fixture();
    for value in [
        "action:",
        "Action:perform",
        "action:perform?query",
        "action:perform#fragment",
        "action:other/perform",
        "action:%70erform",
        "action://perform",
        "perform",
        "input.",
    ] {
        fixture.panel(&format!(
            r#"<htm-use component="action-leaf" input-fire="{value}"></htm-use>"#
        ));
        assert_eq!(
            fixture.load().unwrap_err().kind(),
            PackageErrorKind::ComponentActionReferenceAssignmentMalformed,
            "{value}"
        );
    }
    fixture.panel(r#"<htm-use component="action-leaf" input-fire="action:unknown"></htm-use>"#);
    assert_eq!(
        fixture.load().unwrap_err().kind(),
        PackageErrorKind::ComponentActionReferenceAliasUnknown
    );
    fixture.panel(r#"<htm-use component="action-leaf"></htm-use>"#);
    assert_eq!(
        fixture.load().unwrap_err().kind(),
        PackageErrorKind::ComponentActionReferenceAssignmentMissing
    );
}

#[test]
fn component_cannot_establish_direct_surface_authority() {
    let fixture = Fixture::new();
    fixture.package(
        json!([
            export("action-parent", json!([])),
            export("action-leaf", json!([action_input()]))
        ]),
        &[
            definition("action-parent", DIRECT),
            definition("action-leaf", BUTTON),
        ]
        .join(""),
        r#"<htm-use component="action-parent"></htm-use>"#,
    );
    assert_eq!(
        fixture.load().unwrap_err().kind(),
        PackageErrorKind::ComponentActionReferenceAliasWrongSurface
    );
}

#[test]
fn unknown_forwarding_input_and_unforwarded_child_are_rejected() {
    for (assignment, expected) in [
        (
            " input-fire=\"input:unknown\"",
            PackageErrorKind::ComponentActionReferenceForwardingSourceUnknown,
        ),
        (
            "",
            PackageErrorKind::ComponentActionReferenceAssignmentMissing,
        ),
    ] {
        let fixture = Fixture::new();
        fixture.package(
            json!([
                export("action-parent", json!([action_input()])),
                export("action-leaf", json!([action_input()]))
            ]),
            &[
                definition(
                    "action-parent",
                    &format!("<htm-use component=\"action-leaf\"{assignment}></htm-use>"),
                ),
                definition("action-leaf", BUTTON),
            ]
            .join(""),
            r#"<htm-use component="action-parent" input-fire="action:perform"></htm-use>"#,
        );
        assert_eq!(fixture.load().unwrap_err().kind(), expected);
    }
}

#[test]
fn literal_state_and_resource_families_cannot_be_forwarded_as_actions() {
    for input in [
        json!({"name":"fire", "type":"string", "required":true}),
        json!({"name":"fire", "type":"state-reference", "valueType":"boolean", "required":true}),
        json!({"name":"fire", "type":"resource-reference", "resourceTypes":["svg"], "required":true}),
    ] {
        let fixture = Fixture::new();
        fixture.package(
            json!([
                export("action-parent", json!([input])),
                export("action-leaf", json!([action_input()]))
            ]),
            &[
                definition(
                    "action-parent",
                    r#"<htm-use component="action-leaf" input-fire="input:fire"></htm-use>"#,
                ),
                definition("action-leaf", BUTTON),
            ]
            .join(""),
            "<p>unused definitions must still validate</p>",
        );
        assert_eq!(
            fixture.load().unwrap_err().kind(),
            PackageErrorKind::ComponentActionReferenceForwardingSourceWrongType
        );
    }
}

#[test]
fn actions_cannot_be_forwarded_as_state_or_resource_references() {
    let targets = [
        (
            json!({"name":"value", "type":"state-reference", "valueType":"boolean", "required":true}),
            PackageErrorKind::ComponentStateReferenceForwardingSourceWrongType,
        ),
        (
            json!({"name":"value", "type":"resource-reference", "resourceTypes":["svg"], "required":true}),
            PackageErrorKind::ComponentResourceReferenceForwardingSourceWrongType,
        ),
    ];
    for (target, expected) in targets {
        let fixture = Fixture::new();
        fixture.package(
            json!([
                export("action-parent", json!([action_input()])),
                export("other-child", json!([target]))
            ]),
            &[
                definition(
                    "action-parent",
                    r#"<htm-use component="other-child" input-value="input:fire"></htm-use>"#,
                ),
                definition("other-child", "<p>Child</p>"),
            ]
            .join(""),
            r#"<htm-use component="action-parent" input-fire="action:perform"></htm-use>"#,
        );
        assert_eq!(fixture.load().unwrap_err().kind(), expected);
    }
}

#[test]
fn reference_looking_strings_remain_literals_without_forwarding_authority() {
    let fixture = Fixture::new();
    fixture.package(
        json!([
            export("action-parent", json!([action_input()])),
            export(
                "literal-child",
                json!([{"name":"value", "type":"string", "required":true}])
            )
        ]),
        &[
            definition(
                "action-parent",
                r#"<htm-use component="literal-child" input-value="input:fire"></htm-use>"#,
            ),
            definition(
                "literal-child",
                r#"<span data-htm-element="state-text" data-htm-bind="input.value"></span>"#,
            ),
        ]
        .join(""),
        r#"<htm-use component="action-parent" input-fire="action:perform"></htm-use>"#,
    );
    let live = Fixture::live(&fixture.load().unwrap());
    let child = live
        .component_instances()
        .iter()
        .find(|instance| instance.reference().name().as_str() == "literal-child")
        .unwrap();
    assert_eq!(
        child.inputs().values()[0].value(),
        &ComponentInputValue::String("input:fire".to_owned())
    );
    assert!(live.component_action_consumers().is_empty());
}

#[test]
fn action_consumers_reject_unknown_wrong_family_and_malformed_input_names() {
    for (inputs, action, expected) in [
        (
            json!([action_input()]),
            "input:unknown",
            PackageErrorKind::ComponentActionReferenceConsumerUnknown,
        ),
        (
            json!([{"name":"fire", "type":"string", "required":true}]),
            "input:fire",
            PackageErrorKind::ComponentActionReferenceConsumerWrongType,
        ),
        (
            json!([{"name":"fire", "type":"state-reference", "valueType":"boolean", "required":true}]),
            "input:fire",
            PackageErrorKind::ComponentActionReferenceConsumerWrongType,
        ),
        (
            json!([action_input()]),
            "input.fire",
            PackageErrorKind::ComponentActionReferenceConsumerMalformed,
        ),
        (
            json!([action_input()]),
            "overlay.toggle",
            PackageErrorKind::ComponentActionReferenceConsumerMalformed,
        ),
        (
            json!([action_input()]),
            "input:",
            PackageErrorKind::ComponentActionReferenceConsumerMalformed,
        ),
    ] {
        let fixture = Fixture::new();
        fixture.package(json!([export("action-leaf", inputs)]), &definition("action-leaf", &format!(r#"<button data-htm-element="action-button" data-htm-action="{action}">Fire</button>"#)), "<p>Invalid unused definition</p>");
        assert_eq!(fixture.load().unwrap_err().kind(), expected);
    }
}

#[test]
fn input_action_consumption_is_button_only_and_not_a_general_attribute_expression() {
    for body in [
        r#"<span data-htm-element="action-button" data-htm-action="input:fire">Fire</span>"#,
        r#"<button data-htm-action="input:fire">Fire</button>"#,
        r#"<div data-htm-action="input:fire">Fire</div>"#,
    ] {
        let fixture = Fixture::new();
        fixture.package(
            json!([export("action-leaf", json!([action_input()]))]),
            &definition("action-leaf", body),
            DIRECT,
        );
        assert!(fixture.load().is_err(), "{body}");
    }
}

#[test]
fn action_reference_values_cannot_be_formatted_by_state_consumers() {
    for body in [
        r#"<span data-htm-element="state-text" data-htm-bind="input.fire"></span>"#,
        r#"<span data-htm-element="state-token" data-htm-bind="input.fire"></span>"#,
        r#"<data data-htm-element="state-value" data-htm-bind="input.fire"></data>"#,
    ] {
        let fixture = Fixture::new();
        fixture.package(
            json!([export("action-leaf", json!([action_input()]))]),
            &definition("action-leaf", body),
            DIRECT,
        );
        assert_eq!(
            fixture.load().unwrap_err().kind(),
            PackageErrorKind::ComponentInputConsumerTypeMismatch
        );
    }
}

#[test]
fn root_markup_cannot_consume_or_forward_a_component_action_input() {
    let fixture = direct_fixture();
    fixture.panel(r#"<button id="capture" data-htm-element="action-button" data-htm-action="input:fire">Fire</button>"#);
    assert_eq!(
        fixture.load().unwrap_err().kind(),
        PackageErrorKind::ComponentActionReferenceConsumerWrongType
    );
    fixture.panel(r#"<htm-use component="action-leaf" input-fire="input:fire"></htm-use>"#);
    assert_eq!(
        fixture.load().unwrap_err().kind(),
        PackageErrorKind::ComponentActionReferenceForwardingSourceWrongType
    );
}

#[test]
fn pipewire_enabled_input_must_match_the_existing_target_specific_guard() {
    for (source, target, guard) in [
        (
            "pipewire.audio.toggle_mute",
            Some("pipewire.default_sink"),
            "pipewire.default_sink.can_set_mute",
        ),
        (
            "pipewire.audio.mute",
            Some("pipewire.default_source"),
            "pipewire.default_source.can_set_mute",
        ),
        (
            "pipewire.defaults.clear_preferred_sink",
            None,
            "pipewire.configured_sink.can_clear",
        ),
        (
            "pipewire.defaults.clear_preferred_source",
            None,
            "pipewire.configured_source.can_clear",
        ),
    ] {
        let fixture = Fixture::new();
        let mut manifest = fixture.package(json!([export("action-leaf", json!([action_input(), {"name":"ready", "type":"state-reference", "valueType":"boolean", "required":true}]))]),
            &definition("action-leaf", r#"<button data-htm-element="action-button" data-htm-action="input:fire" data-htm-enabled-bind="input.ready">Fire</button>"#),
            r#"<htm-use component="action-leaf" input-fire="action:perform" input-ready="state:ready"></htm-use>"#);
        let mut alias = json!({"name":"perform", "source":source});
        if let Some(target) = target {
            alias["target"] = json!(target);
        }
        manifest["surfaces"][0]["actionReferences"] = json!([alias]);
        manifest["surfaces"][0]["stateReferences"] =
            json!([{"name":"ready", "source":guard, "valueType":"boolean"}]);
        fixture.manifest(&manifest);
        let live = Fixture::live(&fixture.load().unwrap());
        assert_eq!(
            live.binding_target_count(guard.parse::<StateBindingKey>().unwrap()),
            1
        );
        manifest["surfaces"][0]["stateReferences"][0]["source"] =
            json!("power_profile.availability");
        fixture.manifest(&manifest);
        assert_eq!(
            fixture.load().unwrap_err().kind(),
            PackageErrorKind::ComponentActionReferenceConsumerBindingInvalid
        );
    }
}

#[test]
fn live_preflight_requires_an_expanded_button_for_the_exact_action() {
    let fixture = Fixture::new();
    let mut leaf = export("action-leaf", json!([action_input()]));
    leaf["slots"] = json!([{"name":"default", "required":false}]);
    let mut manifest = fixture.package(
        json!([leaf, export("action-parent", json!([action_input()]))]),
        &[
            definition(
                "action-leaf",
                &format!("<section><slot>{BUTTON}</slot></section>"),
            ),
            definition(
                "action-parent",
                r#"<htm-use component="action-leaf" input-fire="input:fire"></htm-use>"#,
            ),
        ]
        .join(""),
        "",
    );
    let panel = |body: &str| {
        fixture.write(
            "panel.html",
            format!(r#"<main id="panel-root">{body}</main>"#),
        );
    };
    let parent = r#"<htm-use component="action-parent" input-fire="action:perform"></htm-use>"#;
    panel(parent);
    let mut loader = PackageSnapshotLoader::new();
    let publish = |loader: &mut PackageSnapshotLoader| {
        let candidate = loader
            .build_manifest_candidate(fixture.root.join("shell.json"))
            .unwrap();
        loader.publish_live(candidate)
    };
    let good = publish(&mut loader).unwrap();
    assert_eq!(Fixture::live(&good).component_action_consumers().len(), 1);
    // Neither an unused alias nor a projected label suppressing the fallback is a button.
    for body in [
        "",
        r#"<htm-use component="action-leaf" input-fire="action:perform"><span>Details</span></htm-use>"#,
    ] {
        panel(body);
        assert!(
            publish(&mut loader)
                .unwrap_err()
                .to_string()
                .contains("#overlay-toggle")
        );
        assert!(Arc::ptr_eq(loader.current().unwrap(), &good));
    }
    panel(parent);
    manifest["surfaces"][0]["actionReferences"][0]["source"] = json!("power_profile.set_balanced");
    fixture.manifest(&manifest);
    assert!(
        publish(&mut loader)
            .unwrap_err()
            .to_string()
            .contains("#overlay-toggle")
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &good));
}

#[test]
fn invalid_action_candidate_preserves_current_snapshot_and_live_bindings() {
    let fixture = direct_fixture();
    let mut loader = PackageSnapshotLoader::new();
    let current = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    let live = Fixture::live(&current);
    let binding = live.component_action_consumers()[0].binding_id().to_owned();
    let generation = current.generation();
    for body in [
        r#"<htm-use component="action-leaf"></htm-use>"#,
        r#"<htm-use component="action-leaf" input-fire="action:unknown"></htm-use>"#,
        r#"<button id="capture" data-htm-element="action-button" data-htm-action="input:fire">Bad</button>"#,
    ] {
        fixture.panel(body);
        assert!(
            loader
                .load_manifest(fixture.root.join("shell.json"))
                .is_err()
        );
        assert!(Arc::ptr_eq(loader.current().unwrap(), &current));
        assert_eq!(loader.current().unwrap().generation(), generation);
        assert_eq!(live.component_action_consumers()[0].binding_id(), binding);
    }
    fixture.panel(DIRECT);
    let next = loader
        .load_manifest(fixture.root.join("shell.json"))
        .unwrap();
    assert_eq!(next.generation().get(), generation.get() + 1);
    let replacement = Fixture::live(&next);
    assert_ne!(
        replacement.component_action_consumers()[0].binding_id(),
        binding
    );
}

#[test]
fn modeled_output_instances_share_authorization_but_not_concrete_or_event_identities() {
    let fixture = direct_fixture();
    let snapshot = fixture.load().unwrap();
    let outputs = (0..3).map(|_| Fixture::live(&snapshot)).collect::<Vec<_>>();
    let ids = outputs
        .iter()
        .map(|live| live.component_action_consumers()[0].binding_id())
        .collect::<BTreeSet<_>>();
    assert_eq!(ids.len(), 3);
    let values = outputs
        .iter()
        .map(|live| {
            live.component_action_consumers()[0]
                .action_reference()
                .deterministic_id()
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(values.len(), 3);
    let authorization = outputs[0].component_action_consumers()[0]
        .action_reference()
        .authorization();
    for live in &outputs[1..] {
        assert!(Arc::ptr_eq(
            authorization,
            live.component_action_consumers()[0]
                .action_reference()
                .authorization()
        ));
        assert_ne!(
            outputs[0].component_action_consumers()[0].instance_id(),
            live.component_action_consumers()[0].instance_id()
        );
    }
    drop(outputs);
    let readded = Fixture::live(&snapshot);
    assert_eq!(readded.component_action_consumers().len(), 1);
}
