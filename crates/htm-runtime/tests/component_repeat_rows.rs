use htm_runtime::{
    ComponentInputValue, ComponentRepeatItemField, ItemBindingKey, LiveDocument, LiveDocumentKind,
    NumericValue, PackageErrorKind, PackageSnapshot, PackageSnapshotLoader, RepeatItemSnapshot,
    RepeatSource, RepeatSourceSnapshot, StateToken, StateValueFormat,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

const DEFINITION: &str = r#"<article class="device-row">
    <span data-htm-element="state-text" data-htm-bind="input.label"></span>
    <data data-htm-element="state-value" data-htm-bind="input.charge" data-htm-format="percent"></data>
    <span data-htm-element="state-token" data-htm-bind="input.condition"></span>
    <span data-htm-element="state-text" data-htm-bind="input.literal"></span>
</article>"#;

const INVOCATION: &str = r#"<htm-use component="device-row" input-label="item:model" input-charge="item:percentage" input-condition="item:state" input-literal="item:model"></htm-use>"#;
const CHANNEL_INVOCATION: &str = r#"<htm-use component="device-row" input-label="item:position_name" input-charge="item:volume" input-condition="item:status" input-literal="item:position_name"></htm-use>"#;

fn repeat(source: &str, content: &str) -> String {
    format!(
        "<template id=\"devices\" data-htm-element=\"repeat\" data-htm-source=\"{source}\">\n{content}\n</template>"
    )
}

fn contextual(source: &str, content: &str) -> String {
    format!(
        "<template data-htm-element=\"repeat\" data-htm-source=\"{source}\">{content}</template>"
    )
}

fn node_channels(content: &str) -> String {
    let declared = contextual("item.channels", content);
    repeat("pipewire.nodes", &format!("<article>{declared}</article>"))
}

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "htmshell-repeat-rows-{}-{nonce}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        let fixture = Self { root };
        fixture.write(
            "shell.json",
            serde_json::to_vec(&json!({
                "version": 2,
                "package": {"id": "org.example.repeat-rows", "kind": "shell", "version": "1.0.0"},
                "dependencies": [],
                "components": [{"name": "device-row", "source": "components.html", "inputs": [
                    {"name": "label", "type": "state-reference", "valueType": "string", "required": true},
                    {"name": "charge", "type": "state-reference", "valueType": "number", "required": true},
                    {"name": "condition", "type": "state-reference", "valueType": "token", "required": true},
                    {"name": "literal", "type": "string", "required": true}
                ]}],
                "surfaces": [
                    {"id": "panel", "kind": "panel", "document": "panel.html", "outputs": "all", "edge": "top", "thickness": 96, "reserveSpace": true},
                    {"id": "overlay", "kind": "overlay", "document": "overlay.html", "outputs": "all", "initiallyOpen": false}
                ]
            }))
            .unwrap(),
        );
        fixture.write(
            "overlay.html",
            r#"<!doctype html><main id="overlay-card"><p id="overlay-status">Closed</p><button id="overlay-close">Close</button><button id="overlay-action">Act</button></main>"#,
        );
        fixture.definition(DEFINITION);
        fixture.body(&repeat("upower.devices", INVOCATION));
        fixture
    }

    fn write(&self, name: &str, contents: impl AsRef<[u8]>) {
        std::fs::write(self.root.join(name), contents).unwrap();
    }

    fn definition(&self, body: &str) {
        self.write(
            "components.html",
            format!("<template data-htm-component=\"device-row\">\n{body}\n</template>"),
        );
    }

    fn body(&self, body: &str) {
        let page = format!(
            "<!doctype html><main id=\"panel-root\">{body}<button id=\"overlay-toggle\">Details</button></main>"
        );
        self.write("panel.html", &page);
        self.write("index.html", &page);
    }

    fn manifest(&self) -> PathBuf {
        self.root.join("shell.json")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn live_panel(snapshot: &Arc<PackageSnapshot>, width: u32) -> LiveDocument {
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
        width,
        96,
    )
    .unwrap()
}

#[test]
fn device_repeat_prepares_typed_item_projections_without_scalar_authorization() {
    let fixture = Fixture::new();
    let snapshot = PackageSnapshotLoader::new()
        .load_manifest(fixture.manifest())
        .unwrap();
    let headless = PackageSnapshotLoader::new()
        .load_headless(&fixture.root)
        .unwrap();
    assert_eq!(
        headless
            .headless_entry()
            .unwrap()
            .prepared_document()
            .unwrap()
            .stats()
            .state_consumer_bindings,
        3
    );

    let mut panel = live_panel(&snapshot, 640);
    assert!(panel.component_instances().is_empty());
    assert!(panel.component_input_consumers().is_empty());
    assert_eq!(panel.built_in_summary().repeat_declarations, 1);

    let key = "7:/org/freedesktop/UPower/devices/diagnostic_private_key";
    let update = panel
        .apply_repeat_source(&RepeatSourceSnapshot {
            source: RepeatSource::UPowerDevices,
            source_generation: 7,
            items: vec![RepeatItemSnapshot {
                key: key.to_owned(),
                text: BTreeMap::from([(ItemBindingKey::Model, "Example battery".to_owned())]),
                tokens: BTreeMap::from([(
                    ItemBindingKey::State,
                    StateToken::Discharging.as_str().to_owned(),
                )]),
                values: BTreeMap::from([(ItemBindingKey::Percentage, NumericValue::Decimal(42.0))]),
                properties: BTreeMap::new(),
                channels: None,
                links: None,
                link_groups: None,
            }],
        })
        .unwrap();
    assert_eq!(update.insertions, 1);
    let row = panel
        .component_instances()
        .iter()
        .find(|instance| !instance.is_item_prototype())
        .expect("a live item has its own component instance");
    assert_eq!(panel.component_instances().len(), 1);
    assert_eq!(row.top_level_slots().len(), 1);
    let expected = [
        ComponentInputValue::ItemStateReference(ComponentRepeatItemField::Model),
        ComponentInputValue::ItemStateReference(ComponentRepeatItemField::Percentage),
        ComponentInputValue::ItemStateReference(ComponentRepeatItemField::State),
        ComponentInputValue::String("item:model".to_owned()),
    ];
    assert_eq!(row.inputs().values().len(), expected.len());
    for (input, expected) in row.inputs().values().iter().zip(expected) {
        assert_eq!(input.value(), &expected);
    }
    assert_eq!(panel.component_input_consumers().len(), 4);
    for (consumer, expected) in panel.component_input_consumers().iter().zip([
        Some((ItemBindingKey::Model, StateValueFormat::Raw)),
        Some((ItemBindingKey::Percentage, StateValueFormat::Percent)),
        Some((ItemBindingKey::State, StateValueFormat::Raw)),
        None,
    ]) {
        assert_eq!(consumer.instance_id(), row.id());
        assert_eq!(consumer.item_state_binding(), expected);
        assert!(!consumer.is_live_state_reference());
        assert!(consumer.state_binding_id().is_none());
    }
    assert!(
        !row.id()
            .deterministic_string()
            .contains("diagnostic_private_key")
    );
    assert!(!format!("{row:?}").contains("diagnostic_private_key"));
    assert!(
        !headless
            .deterministic_json()
            .unwrap()
            .contains("diagnostic_private_key")
    );
}

#[test]
fn responsive_repeat_rows_share_current_rules_across_insert_reorder_and_retirement() {
    let fixture = Fixture::new();
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture.manifest()).unwrap()).unwrap();
    manifest["components"][0]["styles"] = json!(["row.css"]);
    fixture.write("shell.json", serde_json::to_vec(&manifest).unwrap());
    fixture.write(
        "panel.html",
        format!(
            r#"<!doctype html><link rel="stylesheet" href="style.css"><main id="panel-root">
               {}<button id="overlay-toggle">Details</button></main>"#,
            repeat("upower.devices", INVOCATION)
        ),
    );
    // Red exposes a root selector crossing into the row, or a component
    // selector seeing a different instance as its sibling.
    fixture.write(
        "style.css",
        "html, body { margin: 0; background: black }
         .device-row span { background: red !important }",
    );
    fixture.write(
        "row.css",
        r#".device-row { width: 148px }
           @media (max-width: 480px) { .device-row { width: 120px } }
           .device-row > * { display: none }
           .device-row > [data-htm-state] { display: block; height: 16px }
           [data-htm-state="charging"] { background: lime }
           [data-htm-state="discharging"] { background: blue }
           .device-row + .device-row span { background: red !important }"#,
    );
    let snapshot = PackageSnapshotLoader::new()
        .load_manifest(fixture.manifest())
        .unwrap();
    assert_eq!(snapshot.component_styles().totals().source_parse_count, 1);
    let mut panel = live_panel(&snapshot, 479);
    let document = panel.document_identity();
    let device = |key: &str, state: StateToken| RepeatItemSnapshot {
        key: key.to_owned(),
        text: BTreeMap::from([(ItemBindingKey::Model, key.to_owned())]),
        tokens: BTreeMap::from([(ItemBindingKey::State, state.as_str().to_owned())]),
        values: BTreeMap::new(),
        properties: BTreeMap::new(),
        channels: None,
        links: None,
        link_groups: None,
    };
    let mut devices = RepeatSourceSnapshot {
        source: RepeatSource::UPowerDevices,
        source_generation: 1,
        items: vec![device("a", StateToken::Charging)],
    };
    let check = |live: &mut LiveDocument, edge: usize, colors: &[[u8; 4]]| {
        assert_eq!(live.document_identity(), document);
        assert_eq!(live.component_instances().len(), colors.len());
        let frame = live.render().unwrap();
        for (index, color) in colors.iter().enumerate() {
            let end = ((16 * index + 8) * frame.buffer_width as usize + edge) * 4;
            assert_eq!(
                &frame.premultiplied_rgba[end - 4..end],
                color,
                "row {index}, width {edge}"
            );
            assert_eq!(&frame.premultiplied_rgba[end..end + 4], &[0, 0, 0, 255]);
        }
    };
    let green = [0, 255, 0, 255];
    let blue = [0, 0, 255, 255];
    panel.apply_repeat_source(&devices).unwrap();
    let a = panel.component_instances()[0].id().clone();
    check(&mut panel, 120, &[green]);
    panel.set_viewport(481, 96).unwrap();
    check(&mut panel, 148, &[green]);
    assert_eq!(panel.component_instances()[0].id(), &a);
    devices.items.push(device("b", StateToken::Discharging));
    panel.apply_repeat_source(&devices).unwrap();
    check(&mut panel, 148, &[green, blue]);
    let b = panel.component_instances()[1].id().clone();
    assert_ne!(a, b);
    assert_eq!(
        panel.component_instances()[0].definition_id(),
        panel.component_instances()[1].definition_id()
    );
    panel.set_viewport(479, 96).unwrap();
    check(&mut panel, 120, &[green, blue]);
    devices.items.swap(0, 1);
    let moved = panel.apply_repeat_source(&devices).unwrap();
    assert_eq!(moved.identity_reuses, 2);
    assert_eq!(moved.subtree_clones, 0);
    check(&mut panel, 120, &[blue, green]);
    for retained in [&a, &b] {
        assert!(
            panel
                .component_instances()
                .iter()
                .any(|row| row.id() == retained)
        );
    }
    let removed = devices.items.pop().unwrap();
    panel.apply_repeat_source(&devices).unwrap();
    check(&mut panel, 120, &[blue]);
    assert_eq!(panel.component_instances()[0].id(), &b);
    assert!(
        panel
            .component_input_consumers()
            .iter()
            .all(|c| c.instance_id() == &b)
    );
    devices.items.push(removed);
    panel.apply_repeat_source(&devices).unwrap();
    check(&mut panel, 120, &[blue, green]);
    assert!(panel.component_instances().iter().all(|row| row.id() != &a));
    assert!(panel.component_instances().iter().any(|row| row.id() == &b));
    panel.set_viewport(481, 96).unwrap();
    check(&mut panel, 148, &[blue, green]);
}

#[test]
fn repeat_component_candidates_reject_unauthorized_sources_shapes_and_assignments_atomically() {
    let fixture = Fixture::new();
    let mut loader = PackageSnapshotLoader::new();
    let current = loader.load_manifest(fixture.manifest()).unwrap();
    let unsupported = PackageErrorKind::ComponentRepeatNotSupported;
    let malformed = PackageErrorKind::ComponentStateReferenceAssignmentMalformed;
    let valid = repeat("upower.devices", INVOCATION);
    let cases = [
        (repeat("pipewire.nodes", INVOCATION), unsupported),
        (repeat("upower.unknown", INVOCATION), unsupported),
        (format!("<template>{valid}</template>"), unsupported),
        (
            format!("<section data-htm-element=\"peak-monitor\">{valid}</section>"),
            unsupported,
        ),
        (format!("<template>{INVOCATION}</template>"), unsupported),
        (
            repeat(
                "upower.devices",
                &format!("<article>{INVOCATION}</article>"),
            ),
            unsupported,
        ),
        (
            repeat(
                "upower.devices",
                &format!("{INVOCATION}<article></article>"),
            ),
            unsupported,
        ),
        (
            repeat(
                "upower.devices",
                &INVOCATION.replace("</htm-use>", "<p>child</p></htm-use>"),
            ),
            unsupported,
        ),
        (INVOCATION.to_owned(), malformed),
        (valid.replace("item:model", "item:native_path"), malformed),
        (valid.replace("item:model", "state:clock"), malformed),
        (valid.replace("item:model", "input:parent"), malformed),
        (valid.replace("item:model", "item:Model"), malformed),
        (
            valid.replace(
                "input-label=\"item:model\"",
                "input-label=\"item:percentage\"",
            ),
            PackageErrorKind::ComponentStateReferenceAssignmentTypeMismatch,
        ),
        (
            valid.replace(" input-charge=\"item:percentage\"", ""),
            PackageErrorKind::ComponentStateReferenceAssignmentMissing,
        ),
        (valid.replace(" id=\"devices\"", ""), unsupported),
    ];
    for (body, expected) in cases {
        fixture.body(&body);
        assert_eq!(
            loader.load_manifest(fixture.manifest()).unwrap_err().kind(),
            expected,
            "{body}"
        );
        assert!(Arc::ptr_eq(loader.current().unwrap(), &current));
    }

    fixture.body(&valid);
    fixture.definition(&format!("{DEFINITION}<aside></aside>"));
    assert_eq!(
        loader.load_manifest(fixture.manifest()).unwrap_err().kind(),
        unsupported
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &current));
    fixture.definition(&DEFINITION.replace("input.label", "item.model"));
    assert_eq!(
        loader.load_manifest(fixture.manifest()).unwrap_err().kind(),
        PackageErrorKind::ComponentStateActionNotSupported
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &current));

    fixture.definition(DEFINITION);
    let next = loader.load_manifest(fixture.manifest()).unwrap();
    assert_eq!(next.generation().get(), current.generation().get() + 1);

    // Isolate headless preflight from the unchanged live surface documents.
    let headless = loader.load_headless(&fixture.root).unwrap();
    fixture.write(
        "index.html",
        format!("<section data-htm-element=\"peak-monitor\">{valid}</section>"),
    );
    assert_eq!(
        loader.load_headless(&fixture.root).unwrap_err().kind(),
        unsupported
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &headless));
}

#[test]
fn oversized_static_row_is_rejected_in_headed_and_headless_candidates() {
    let fixture = Fixture::new();
    let mut loader = PackageSnapshotLoader::new();
    let baseline = loader.load_manifest(fixture.manifest()).unwrap();
    let children = "<i></i>".repeat(htm_runtime::MAX_CLONED_NODES_PER_REPEAT);
    fixture.definition(&format!("<article>{children}</article>"));
    let headed = loader.load_manifest(fixture.manifest()).unwrap_err();
    assert_eq!(headed.kind(), PackageErrorKind::ComponentRepeatNotSupported);
    assert!(Arc::ptr_eq(loader.current().unwrap(), &baseline));
    let headless = loader.load_headless(&fixture.root).unwrap_err();
    assert_eq!(
        headless.kind(),
        PackageErrorKind::ComponentRepeatNotSupported
    );
    assert!(Arc::ptr_eq(loader.current().unwrap(), &baseline));
}

#[test]
fn contextual_channel_component_candidates_use_exact_inner_fields() {
    let fixture = Fixture::new();
    let plain = contextual("item.channels", "<span>Plain row</span>");
    let component = contextual("item.channels", CHANNEL_INVOCATION);
    let wrapped = format!("<article><section>{plain}</section><div>{component}</div></article>");
    fixture.body(&repeat("pipewire.nodes", &wrapped));
    let mut loader = PackageSnapshotLoader::new();
    let headed = loader.load_manifest(fixture.manifest()).unwrap();
    let headless = loader.load_headless(&fixture.root).unwrap();
    let panel = headed
        .root_manifest()
        .unwrap()
        .surfaces
        .iter()
        .find(|surface| surface.id() == "panel")
        .unwrap();
    for prepared in [
        panel.prepared_document().unwrap(),
        headless
            .headless_entry()
            .unwrap()
            .prepared_document()
            .unwrap(),
    ] {
        assert_eq!(prepared.stats().state_consumer_bindings, 3);
    }
    let diagnostic = headless.deterministic_json().unwrap();
    for field in ["item:position_name", "item:volume", "item:status"] {
        assert!(diagnostic.contains(field), "missing {field}");
    }
}

#[test]
fn contextual_channel_rejects_lexical_escapes_and_cross_source_fields_atomically() {
    let fixture = Fixture::new();
    let mut loader = PackageSnapshotLoader::new();
    let baseline = loader.load_manifest(fixture.manifest()).unwrap();
    let unsupported = PackageErrorKind::ComponentRepeatNotSupported;
    let malformed = PackageErrorKind::ComponentStateReferenceAssignmentMalformed;
    let marker = contextual("item.channels", CHANNEL_INVOCATION);
    let wrapped = format!("<article>{marker}</article>");
    let valid = node_channels(CHANNEL_INVOCATION);
    let plain_channel = contextual("item.channels", "<span>Plain channel</span>");
    let plain_link_group = contextual("item.link_groups", "<span>Plain link group</span>");
    let cases = [
        (marker.clone(), unsupported),
        (
            valid.replacen("<template ", "<template data-htm-local-id=\"invalid\" ", 1),
            unsupported,
        ),
        (
            valid.replacen("<template ", "<template data-htm-bind=\"item.name\" ", 1),
            unsupported,
        ),
        (repeat("pipewire.nodes", &marker), unsupported),
        (repeat("pipewire.link_groups", &wrapped), unsupported),
        (repeat("upower.devices", &wrapped), unsupported),
        (format!("<template>{valid}</template>"), unsupported),
        (
            repeat(
                "pipewire.nodes",
                &format!("<article><template>{marker}</template></article>"),
            ),
            unsupported,
        ),
        (
            repeat(
                "pipewire.nodes",
                &format!(
                    "<article><section data-htm-element=\"peak-monitor\">{marker}</section></article>"
                ),
            ),
            unsupported,
        ),
        (
            node_channels(&format!("<article>{marker}</article>")),
            unsupported,
        ),
        (
            repeat("pipewire.nodes", &format!("{wrapped}<aside></aside>")),
            unsupported,
        ),
        (
            node_channels(&format!("<article>{CHANNEL_INVOCATION}</article>")),
            unsupported,
        ),
        (
            node_channels(&format!("{CHANNEL_INVOCATION}<span></span>")),
            unsupported,
        ),
        (repeat("pipewire.nodes", CHANNEL_INVOCATION), unsupported),
        (
            repeat(
                "pipewire.nodes",
                &format!("<article>{marker}{plain_channel}</article>"),
            ),
            unsupported,
        ),
        (
            repeat(
                "pipewire.nodes",
                &format!("<article>{marker}{plain_link_group}</article>"),
            ),
            unsupported,
        ),
        (
            repeat(
                "pipewire.nodes",
                &format!("<article><section>{plain_channel}</section>{marker}</article>"),
            ),
            unsupported,
        ),
        (repeat("upower.devices", CHANNEL_INVOCATION), malformed),
        (CHANNEL_INVOCATION.to_owned(), malformed),
        (node_channels(INVOCATION), malformed),
        (
            valid.replace(
                "input-label=\"item:position_name\"",
                "input-label=\"item:name\"",
            ),
            malformed,
        ),
        (
            valid.replace(
                "input-label=\"item:position_name\"",
                "input-label=\"state:clock\"",
            ),
            malformed,
        ),
        (
            valid.replace(
                "input-label=\"item:position_name\"",
                "input-label=\"item:volume\"",
            ),
            PackageErrorKind::ComponentStateReferenceAssignmentTypeMismatch,
        ),
    ];
    for (body, expected) in cases {
        fixture.body(&body);
        let failure = loader.load_manifest(fixture.manifest()).unwrap_err();
        assert_eq!(failure.kind(), expected, "{body}: {failure}");
        assert!(Arc::ptr_eq(loader.current().unwrap(), &baseline));
    }

    fixture.body(&valid);
    let headed = loader.load_manifest(fixture.manifest()).unwrap();
    assert_eq!(headed.generation().get(), baseline.generation().get() + 1);

    // Exercise a headless entry that is distinct from the headed documents.
    let headless = loader.load_headless(&fixture.root).unwrap();
    fixture.write("index.html", repeat("pipewire.nodes", &marker));
    let failure = loader.load_headless(&fixture.root).unwrap_err();
    assert_eq!(failure.kind(), unsupported);
    assert!(Arc::ptr_eq(loader.current().unwrap(), &headless));
}

#[test]
fn oversized_static_contextual_row_is_rejected_by_both_candidate_paths() {
    let fixture = Fixture::new();
    let mut loader = PackageSnapshotLoader::new();
    let baseline = loader.load_manifest(fixture.manifest()).unwrap();
    let children = "<i></i>".repeat(htm_runtime::MAX_CLONED_NODES_PER_REPEAT);
    fixture.definition(&format!("<article>{children}</article>"));
    fixture.body(&node_channels(CHANNEL_INVOCATION));
    for candidate in [
        loader.load_manifest(fixture.manifest()),
        loader.load_headless(&fixture.root),
    ] {
        let failure = candidate.unwrap_err();
        assert_eq!(
            failure.kind(),
            PackageErrorKind::ComponentRepeatNotSupported
        );
        assert!(Arc::ptr_eq(loader.current().unwrap(), &baseline));
    }
}
