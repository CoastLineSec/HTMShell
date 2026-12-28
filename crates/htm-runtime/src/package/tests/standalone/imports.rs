use super::*;

const LINK: &str =
    "<link rel=htm-library href=widgets data-htm-alias=ui data-htm-package=org.example.widgets>";
const USE: &str = "<htm-use component=ui.test-chip></htm-use>";

fn load(fixture: &Fixture, head: &str, body: &str) -> Result<ValidatedManifest, PackageLoadError> {
    let path = fixture.root.join("desktop.html");
    fs::write(
        &path,
        format!(
            "<!doctype html>\n<head>\n{head}\n</head><body>{}</body>",
            panel("", body)
        ),
    )
    .unwrap();
    ValidatedManifest::load_html(path)
}

fn fixture(chip: &str, other: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.write_library("widgets", r#"{
        "version":2, "package":{"id":"org.example.widgets","kind":"library"},
        "dependencies":[], "components":[
          {"name":"test-chip","source":"widgets.html"},
          {"name":"other-chip","source":"widgets.html","slots":[{"name":"default","required":false}]}
        ]
    }"#);
    fs::write(
        fixture.root.join("widgets/widgets.html"),
        format!(
            "<!doctype html><template data-htm-component=test-chip>{chip}</template>\
             <template data-htm-component=other-chip>{other}</template>"
        ),
    )
    .unwrap();
    fixture
}

#[test]
fn standalone_library_metadata_is_strictly_local_and_head_only() {
    let fixture = fixture("ready", "<slot></slot>");
    load(&fixture, LINK, USE).unwrap();
    for invalid in [
        LINK.replace(" href=widgets", ""),
        LINK.replace(" data-htm-alias=ui", ""),
        LINK.replace(" data-htm-package=org.example.widgets", ""),
        LINK.replace("alias=ui", "alias=ui alias=ui"),
        LINK.replace("alias=ui", "alias=ui data-htm-alias=ui"),
        LINK.replace('>', " media=all>"),
        LINK.replace("htm-library", "'htm-library stylesheet'"),
        format!("<template data-htm-component=local-chip>{LINK}</template>"),
    ] {
        assert!(load(&fixture, &invalid, "bar").is_err(), "{invalid}");
    }
    for (invalid, kind) in [
        (LINK.to_owned(), PackageErrorKind::DuplicateAlias),
        (
            LINK.replace("alias=ui", "alias=Bad.Name"),
            PackageErrorKind::InvalidDependencyAlias,
        ),
        (
            LINK.replace("alias=ui", "alias=self"),
            PackageErrorKind::ReservedDependencyAlias,
        ),
    ] {
        let error = load(&fixture, &format!("{LINK}\n{invalid}"), "bar").unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
        assert!(error.html_diagnostic().contains("4:1:"), "{error}");
    }
    let invalid_id = LINK.replace("example.widgets", "Bad.Name");
    let error = load(&fixture, &invalid_id, "bar").unwrap_err();
    assert!(error.html_diagnostic().contains("3:1:"), "{error}");
    for path in [
        "",
        ".",
        "..",
        "../widgets",
        "foo/../widgets",
        "foo//widgets",
        "/widgets",
        "file:widgets",
        "https://example.org",
        "two words",
        "widgets/",
        "widgets#badge",
        "widgets?badge",
        "%2e%2e/widgets",
        "&#46;&#46;/widgets",
        "widgets\\path",
    ] {
        let invalid = LINK.replace("href=widgets", &format!("href='{path}'"));
        let error = load(&fixture, &invalid, "bar").unwrap_err();
        assert_eq!(
            error.kind(),
            PackageErrorKind::InvalidDependencyPath,
            "{error}"
        );
        assert!(error.html_diagnostic().contains("3:1:"), "{error}");
    }
    assert!(load(&fixture, "", LINK).is_err());
    let limit = (0..=MAX_DIRECT_DEPENDENCIES)
        .map(|n| LINK.replace("alias=ui", &format!("alias=ui{n}")))
        .collect::<String>();
    assert_eq!(
        load(&fixture, &limit, "bar").unwrap_err().kind(),
        PackageErrorKind::DirectDependencyLimit
    );
}

#[test]
fn standalone_library_and_inline_names_are_distinct_and_links_are_metadata() {
    let fixture = fixture("<b>external</b>", "<slot></slot>");
    fs::write(fixture.root.join("main.css"), "b { color: red }").unwrap();
    let import = LINK
        .replace("htm-library", "' HTM-LIBRARY '")
        .replace("href=widgets", "href=./widgets");
    let head = format!(
        "<link rel=stylesheet href=main.css>{import}\
        <template data-htm-component=test-chip><i>local</i>{USE}</template>"
    );
    let shell = load(
        &fixture,
        &head,
        &format!("{USE}<section><htm-use component=test-chip></htm-use></section>"),
    )
    .unwrap();
    let instance = shell
        .snapshot()
        .instantiate_document(
            shell.surface("bar").unwrap().prepared_document().unwrap(),
            1,
            structural_document_config(
                crate::resource::LocalOnlyResourceProvider::virtual_document_url(),
            ),
        )
        .unwrap();
    assert_eq!(instance.instances.len(), 3);
    let doc = &instance.document;
    for (selector, value) in [
        ("header > b", "external"),
        ("section i", "local"),
        ("section b", "external"),
    ] {
        let id = doc.query_selector(selector).unwrap().unwrap();
        assert_eq!(doc.get_node(id).unwrap().text_content(), value);
    }
    assert!(
        doc.query_selector("link[data-htm-alias], template, htm-use")
            .unwrap()
            .is_none()
    );
    for invalid in [
        "test-chip",
        "ui.missing-chip",
        "hidden.test-chip",
        "ui.hidden.test-chip",
    ] {
        let body = USE.replace("ui.test-chip", invalid);
        assert!(load(&fixture, LINK, &body).is_err(), "{body}");
    }
}

#[test]
fn standalone_library_slot_can_receive_a_reading_but_not_discover_one() {
    let reading = "<data id=charge data-htm-element=state-value data-htm-bind=battery.percentage data-htm-format=percent></data>";
    let caller = format!("<htm-use component=ui.other-chip>{reading}</htm-use>");
    let shell = load(&fixture("ready", "<slot></slot>"), LINK, &caller).unwrap();
    let mut bar = live(&shell, "bar");
    let key = crate::StateBindingKey::BatteryPercentage;
    assert_eq!(bar.value_binding_target_count(key), 1);
    bar.apply_bound_values(&[(key, crate::NumericValue::Integer(87))])
        .unwrap();
    assert_eq!(bar.element_text("charge").unwrap(), "87%");

    let owned = reading.replace("id=charge ", "");
    assert!(load(&fixture(&owned, "<slot></slot>"), LINK, USE).is_err());
    let fallback = format!("<slot>{owned}</slot>");
    assert!(load(&fixture("ready", &fallback), LINK, &caller).is_err());
}

#[test]
fn standalone_library_rejects_reachable_controls_including_fallback_and_projection() {
    let button = "<button type=button>no</button>";
    let nested = "<htm-use component=other-chip></htm-use>";
    let projection = format!("<htm-use component=other-chip>{button}</htm-use>");
    for (chip, other) in [
        (button, "<slot></slot>"),
        ("<span role=button>no</span>", "<slot></slot>"),
        ("<input>", "<slot></slot>"),
        (nested, "<slot><button type=button>no</button></slot>"),
        (
            "<htm-use component=other-chip>override</htm-use>",
            "<slot><button type=button>no</button></slot>",
        ),
        (projection.as_str(), "<slot></slot>"),
    ] {
        let fixture = fixture(chip, other);
        load(&fixture, LINK, "unused").unwrap();
        let error = load(&fixture, LINK, USE).unwrap_err().html_diagnostic();
        assert!(error.contains("must be passive"), "{chip} {other}: {error}");
        let head = format!("{LINK}<template data-htm-component=unused-chip>{USE}</template>");
        let error = load(&fixture, &head, "unused")
            .unwrap_err()
            .html_diagnostic();
        assert!(error.contains("must be passive"), "{error}");
    }
}

// Use a real mixed v2 library, unchanged.
fn mixed_library() -> (Fixture, String) {
    let fixture = Fixture::new();
    let original = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/package-graph/packages/controls/shared");
    for relative in [
        "shell.json",
        "components/badge-label.html",
        "components/badge-label.css",
        "components/action-control.css",
        "assets/badge-icon.png",
        "assets/badge-symbol.svg",
    ] {
        let path = fixture.root.join("widgets").join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(original.join(relative), path).unwrap();
    }
    let link = LINK.replace("org.example.widgets", "dev.coastlinesec.htmshell.shared");
    (fixture, link)
}

#[test]
fn standalone_library_mixed_exports_accept_only_caller_granted_images() {
    let (fixture, link) = mixed_library();
    // The passive badge owns its stylesheet and both images.
    let badge = "<htm-use component=ui.badge-label input-label=Ready></htm-use>";
    let shell = load(&fixture, &link, badge).unwrap();
    let stats = shell
        .surface("bar")
        .unwrap()
        .prepared_document()
        .unwrap()
        .stats();
    assert_eq!(stats.referenced_definitions, 1);
    assert_eq!(stats.state_consumer_bindings, 0);
    assert_eq!(stats.action_event_bindings, 0);
    // The badge owns a raster called badge-icon. Neither the desktop nor
    // an inline caller can borrow that name from the library.
    let icon = "<htm-use component=ui.resource-image input-icon=resource:badge-icon></htm-use>";
    let inline = format!("{link}<template data-htm-component=unused-chip>{icon}</template>");
    for (head, body) in [(&link, icon), (&inline, "")] {
        let error = load(&fixture, head, body).unwrap_err();
        assert_eq!(
            error.kind(),
            PackageErrorKind::ComponentResourceReferenceDirectResourceUnknown,
            "{error}"
        );
    }
    // Giving our own SVG the same name must not affect the badge.
    fs::copy(
        fixture.root.join("widgets/assets/badge-symbol.svg"),
        fixture.root.join("caller.svg"),
    )
    .unwrap();
    let grant = "<htm-resource name=badge-icon src=caller.svg></htm-resource>";
    let shell = load(&fixture, &link, &format!("{grant}{badge}{icon}")).unwrap();
    let instance = widgets::instantiate(&shell);
    let mut sources = instance
        .resource_usages
        .iter()
        .filter(|usage| usage.origin().name().as_str() == "badge-icon");
    let own = sources.next().unwrap();
    assert!(matches!(
        own.origin(),
        crate::ResourceOriginAssociation::Component(_)
    ));
    assert_eq!(own.source().kind(), ComponentResourceKind::Raster);
    let passed = sources.next().unwrap();
    assert!(matches!(
        passed.origin(),
        crate::ResourceOriginAssociation::Surface(_)
    ));
    assert_eq!(passed.source().kind(), ComponentResourceKind::Svg);
    assert!(sources.next().is_none());
}

#[test]
fn standalone_library_mixed_exports_forward_only_caller_granted_readings() {
    let (fixture, link) = mixed_library();
    // Only a surface can grant the clock, not an inline wrapper.
    let time = "<htm-use component=ui.state-forwarder input-time=state:clock></htm-use>";
    assert_eq!(
        load(&fixture, &link, time).unwrap_err().kind(),
        PackageErrorKind::ComponentStateReferenceAliasUnknown
    );
    let inline = format!("{link}<template data-htm-component=unused-chip>{time}</template>");
    assert_eq!(
        load(&fixture, &inline, "").unwrap_err().kind(),
        PackageErrorKind::ComponentStateReferenceAliasWrongSurface
    );
    let grant = "<htm-state name=clock source=clock.time></htm-state>";
    let head = format!(
        "{link}
        <template data-htm-component=outer-clock>
          <htm-input name=when type=state-reference value-type=string required></htm-input>
          <htm-use component=ui.state-forwarder input-time=input:when></htm-use>
        </template>"
    );
    let wrapper = "<htm-use component=outer-clock input-when=state:clock></htm-use>";
    let shell = load(&fixture, &head, &format!("{grant}{time}{wrapper}")).unwrap();
    let bar = live(&shell, "bar");
    assert_eq!(
        bar.text_binding_target_count(crate::StateBindingKey::ClockTime),
        4
    );
    // Both imported instances feed two readers each. They share authority
    // but not concrete assignments, even with the same source and labels.
    let grants = shell.surface("bar").unwrap().state_references();
    let levels: Vec<_> = bar
        .component_input_consumers()
        .iter()
        .map(|consumer| {
            let state = consumer.state_reference().unwrap();
            assert!(Arc::ptr_eq(state.authorization(), &grants[0]));
            state.forwarding_provenance().len()
        })
        .collect();
    assert_eq!(levels, [1, 1, 2, 2]);
    assert!(bar.component_action_consumers().is_empty());
}

#[test]
fn standalone_library_mixed_exports_cannot_grant_actions() {
    let (fixture, link) = mixed_library();
    for (export, assignment) in [
        (
            "action-control",
            "input-label=Update input-activate=action:update",
        ),
        ("action-forwarder", ""),
    ] {
        let call = format!("<htm-use component=ui.{export} {assignment}></htm-use>");
        let inline = format!("{link}<template data-htm-component=unused-chip>{call}</template>");
        for (head, body) in [(&link, call.as_str()), (&inline, "")] {
            let error = load(&fixture, head, body).unwrap_err();
            let expected = if assignment.is_empty() {
                PackageErrorKind::ComponentActionReferenceAssignmentMissing
            } else if body.is_empty() {
                PackageErrorKind::ComponentActionReferenceAliasWrongSurface
            } else {
                PackageErrorKind::ComponentActionReferenceAliasUnknown
            };
            assert_eq!(error.kind(), expected, "{error}");
            let diagnostic = error.html_diagnostic();
            assert!(
                diagnostic.contains("action-reference")
                    && diagnostic.contains(export)
                    && diagnostic.contains("htm-use"),
                "{diagnostic}"
            );
        }
    }
}

#[test]
fn imported_button_admission_checks_even_suppressed_fallback_controls() {
    let fixture = Fixture::new();
    fixture.write_library(
        "widgets",
        r#"{
          "version":2, "package":{"id":"org.example.widgets","kind":"library"},
          "dependencies":[], "components":[
            {"name":"test-chip","source":"widgets.html",
             "slots":[{"name":"default","required":false}],
             "inputs":[{"name":"press","type":"action-reference","required":true}]}
          ]
        }"#,
    );
    let caller = format!(
        "{LINK}{}
        {}",
        panel(
            "",
            &format!(
                "<htm-action name=open source=overlay.toggle target=details></htm-action>
             {TOGGLE}<htm-use component=ui.test-chip input-press=action:open>Override</htm-use>"
            )
        ),
        overlay("", CLOSE)
    );
    let path = fixture.root.join("desktop.html");
    fs::write(&path, caller).unwrap();
    let button = "<button type=button data-htm-element=action-button data-htm-action=input:press>Details</button>";
    let write = |content: &str| {
        let html =
            format!("<template data-htm-component=test-chip><slot>{content}</slot></template>");
        fs::write(fixture.root.join("widgets/widgets.html"), html).unwrap();
    };
    write(button);
    let shell = ValidatedManifest::load_html(&path).unwrap();
    assert!(live(&shell, "bar").component_action_consumers().is_empty());
    for wrong in [
        button.replace("type=button", "type=submit"),
        button.replace("type=button", "type=button onclick=run"),
        button.replace("input:press", "overlay.toggle"),
        button.replace("input:press", "input:press data-htm-target=details"),
        button.replace("Details", button),
        "<htm-action name=local source=overlay.close></htm-action>".to_owned(),
    ] {
        write(&wrong);
        assert!(shell.prepare_replacement().is_err(), "{wrong}");
    }
}

#[test]
fn mixed_exports_accept_the_same_authorized_action_directly_and_via_nested_forwarding() {
    let (fixture, link) = mixed_library();
    let path = fixture.root.join("desktop.html");
    let head = format!(
        "{link}
      <template data-htm-component=outer-chip>
        <htm-input name=press type=action-reference required></htm-input>
        <htm-use component=ui.action-forwarder input-activate=input:press></htm-use>
      </template>"
    );
    let panel = panel(
        "",
        "
      <htm-action name=show source=overlay.toggle target=details></htm-action>
      <htm-use component=ui.badge-label input-label=Ready></htm-use>
      <htm-use component=ui.action-control input-label=Toggle input-activate=action:show></htm-use>
      <htm-use component=outer-chip input-press=action:show></htm-use>",
    );
    let card = overlay(
        "",
        "
      <htm-action name=show source=overlay.close></htm-action>
      <htm-use component=ui.action-control input-label=Close input-activate=action:show></htm-use>",
    );
    let entry = format!("<head>{head}</head>{panel}{card}");
    fs::write(&path, &entry).unwrap();
    let shell = ValidatedManifest::load_html(&path).unwrap();
    let bar = live(&shell, "bar");
    let details = live(&shell, "details");
    let [first, second] = bar.component_action_consumers() else {
        panic!("expected both openers")
    };
    let [close] = details.component_action_consumers() else {
        panic!("expected one self-close")
    };
    assert_eq!(first.action_reference().forwarding_provenance().len(), 0);
    assert_eq!(second.action_reference().forwarding_provenance().len(), 2);
    for button in [first, second] {
        let grant = button.action_reference().authorization();
        assert_eq!(grant.action(), crate::ShellAction::OverlayToggle);
        assert_eq!(grant.target().as_str(), Some("details"));
        assert_eq!(grant.owner().surface_id(), "bar");
    }
    let grant = close.action_reference().authorization();
    assert_eq!(grant.action(), crate::ShellAction::OverlayClose);
    assert_eq!(grant.target().as_str(), None);
    assert_eq!(grant.owner().surface_id(), "details");

    fs::write(
        &path,
        entry.replace("input-activate=action:show", "input-activate=action:typo"),
    )
    .unwrap();
    let error = shell.prepare_replacement().unwrap_err().html_diagnostic();
    for part in [
        "desktop.html",
        "ui.action-control",
        "action-reference",
        "activate",
        "action:typo",
        "#bar",
        "action:show",
    ] {
        assert!(error.contains(part), "{error}");
    }
    assert!(!error.contains("overlay.close"), "{error}");
}

#[test]
fn imported_action_forwarder_preserves_distinct_caller_audio_roles() {
    let (fixture, link) = mixed_library();
    let body = "<htm-action name=sound source=pipewire.audio.toggle_mute target=pipewire.default_sink></htm-action>
        <htm-action name=mic source=pipewire.audio.mute target=pipewire.default_source></htm-action>
        <htm-use component=ui.action-forwarder input-activate=action:sound></htm-use>
        <htm-use component=ui.action-forwarder input-activate=action:mic></htm-use>";
    let shell = load(&fixture, &link, body).unwrap();
    let bar = live(&shell, "bar");
    let [speaker, mic] = bar.component_action_consumers() else {
        panic!("two controls expected")
    };
    for (button, operation, role, guard) in [
        (
            speaker,
            crate::ShellAction::PipeWireAudioToggleMute,
            "pipewire.default_sink",
            crate::StateBindingKey::PipeWireDefaultSinkCanSetMute,
        ),
        (
            mic,
            crate::ShellAction::PipeWireAudioMute,
            "pipewire.default_source",
            crate::StateBindingKey::PipeWireDefaultSourceCanSetMute,
        ),
    ] {
        let reference = button.action_reference();
        assert_eq!(reference.forwarding_provenance().len(), 1);
        assert_eq!(reference.authorization().owner().surface_id(), "bar");
        assert_eq!(reference.action(), operation);
        assert_eq!(reference.target().as_str(), Some(role));
        assert_eq!(bar.boolean_binding_target_count(guard), 1);
    }
    let invalid = body.replace("action:mic", "state:mic");
    let message = load(&fixture, &link, &invalid)
        .unwrap_err()
        .html_diagnostic();
    for expected in [
        "desktop.html",
        "ui.action-forwarder",
        "input `activate`",
        "read-only state reference cannot authorize an action",
        "action-reference",
        "state:mic",
        "#bar",
    ] {
        assert!(message.contains(expected), "{message}");
    }
}

#[test]
fn imported_profile_forwarding_preserves_choice_and_targetless_authority() {
    let (fixture, link) = mixed_library();
    let body = "<htm-action name=fast source=power_profile.set_performance></htm-action>
        <htm-action name=slow source=power_profile.set_power_saver></htm-action>
        <htm-use component=ui.action-forwarder input-activate=action:fast></htm-use>
        <htm-use component=ui.action-forwarder input-activate=action:slow></htm-use>";
    let shell = load(&fixture, &link, body).unwrap();
    let bar = live(&shell, "bar");
    let [fast, slow] = bar.component_action_consumers() else {
        panic!("two controls expected")
    };
    for (button, operation, guard) in [
        (
            fast,
            crate::ShellAction::PowerProfileSetPerformance,
            crate::StateBindingKey::PowerProfilePerformanceAvailable,
        ),
        (
            slow,
            crate::ShellAction::PowerProfileSetPowerSaver,
            crate::StateBindingKey::PowerProfileAvailability,
        ),
    ] {
        let reference = button.action_reference();
        assert_eq!(reference.forwarding_provenance().len(), 1);
        assert_eq!(reference.authorization().owner().surface_id(), "bar");
        assert_eq!(reference.action(), operation);
        assert_eq!(reference.target().as_str(), None);
        assert_eq!(
            reference.authorization().required_enabled_binding(),
            Some(guard)
        );
        assert_eq!(bar.boolean_binding_target_count(guard), 1);
    }
}

fn state_library(value_type: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.write_library(
        "widgets",
        &r#"{
        "version":2, "package":{"id":"org.example.widgets","kind":"library"},
        "dependencies":[], "components":[
            {"name":"test-chip","source":"widgets.html","inputs":[
                {"name":"reading","type":"state-reference","valueType":"TYPE","required":true}
            ]}
        ]
    }"#
        .replace("TYPE", value_type),
    );
    fixture
}

#[test]
fn standalone_imports_exclude_boolean_state_even_on_an_unconsumed_input() {
    let fixture = state_library("boolean");
    fs::write(
        fixture.root.join("widgets/widgets.html"),
        "<template data-htm-component=test-chip>Ready</template>",
    )
    .unwrap();
    // Valid package declaration, unsupported standalone export.
    load(&fixture, LINK, "No instance").unwrap();
    let err = load(&fixture, LINK, USE).unwrap_err();
    assert_eq!(err.kind(), PackageErrorKind::ComponentFeatureNotSupported);
    let message = err.html_diagnostic();
    for part in ["test-chip", "htm-use", "boolean state-reference", "reading"] {
        assert!(message.contains(part), "{message}");
    }
}

#[test]
fn standalone_library_only_formatter_edits_are_checked_against_the_granted_source() {
    let fixture = state_library("number");
    let path = fixture.root.join("widgets/widgets.html");
    let definition = "<template data-htm-component=test-chip>
        <data data-htm-element=state-value data-htm-bind=input.reading></data>
    </template>";
    fs::write(&path, definition).unwrap();
    let head = format!(
        "{LINK}
        <template data-htm-component=outer-chip>
          <htm-input name=level type=state-reference value-type=number required></htm-input>
          <htm-use component=ui.test-chip input-reading=input:level></htm-use>
        </template>"
    );
    let caller = "<htm-state name=count source=upower.device_count></htm-state>
        <htm-use component=outer-chip input-level=state:count></htm-use>";
    let shell = load(&fixture, &head, caller).unwrap();
    let mut bar = live(&shell, "bar");
    fs::write(
        &path,
        definition.replace("<data ", "<data data-htm-format=percent "),
    )
    .unwrap();
    let err = shell.prepare_replacement().unwrap_err();
    assert_eq!(
        err.kind(),
        PackageErrorKind::ComponentInputConsumerTypeMismatch
    );
    let message = err.html_diagnostic();
    for part in [
        "htm-state `count`",
        "upower.device_count",
        "outer-chip",
        "test-chip",
        "reading",
        "percent",
    ] {
        assert!(message.contains(part), "{message}");
    }
    let count = crate::StateBindingKey::UPowerDeviceCount;
    let update = bar
        .apply_bound_values(&[(count, crate::NumericValue::Integer(3))])
        .unwrap();
    assert_eq!(update.changed_value_elements, 1);

    // Repair only the imported file and keep the desktop HTML unchanged.
    fs::write(
        &path,
        definition.replace("<data ", "<data data-htm-format=raw "),
    )
    .unwrap();
    let next = shell.prepare_replacement().unwrap();
    assert!(!shell.same_html_entry(&next));
    assert_eq!(live(&next, "bar").value_binding_target_count(count), 1);
}

#[test]
fn standalone_library_nested_imports_keep_private_aliases_and_own_image_grants() {
    let fixture = Fixture::new();
    fixture.write_library(
        "widgets",
        r#"{
        "version":2,"package":{"id":"org.example.widgets","kind":"library"},
        "dependencies":[{"id":"org.example.inner","path":"inner","alias":"private"}],
        "components":[
          {"name":"test-chip","source":"entry.html"},
          {"name":"icon-chip","source":"entry.html",
           "resources":[{"name":"symbol","type":"svg","source":"symbol.svg"}]}
        ]
    }"#,
    );
    fixture.write_library(
        "widgets/inner",
        r#"{
        "version":2,"package":{"id":"org.example.inner","kind":"library"},
        "dependencies":[],"components":[
          {"name":"leaf-chip","source":"leaf.html"},
          {"name":"leaf-image","source":"leaf.html","inputs":[
            {"name":"icon","type":"resource-reference","resourceTypes":["svg"],"required":true}
          ]}
        ]
    }"#,
    );
    fs::write(
        fixture.root.join("widgets/symbol.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20"><circle cx="10" cy="10" r="6"/></svg>"#,
    ).unwrap();
    fs::write(
        fixture.root.join("widgets/inner/leaf.html"),
        r#"<!doctype html>
        <template data-htm-component="leaf-chip">Ready</template>
        <template data-htm-component="leaf-image"><img src="input:icon" alt=""></template>"#,
    )
    .unwrap();
    fs::write(
        fixture.root.join("widgets/entry.html"),
        r#"<!doctype html>
        <template data-htm-component="test-chip"><htm-use component="private.leaf-chip"></htm-use></template>
        <template data-htm-component="icon-chip">
          <htm-use component="private.leaf-image" input-icon="resource:symbol"></htm-use>
        </template>"#,
    ).unwrap();
    let shell = load(&fixture, LINK, USE).unwrap();
    assert_eq!(
        shell
            .surface("bar")
            .unwrap()
            .prepared_document()
            .unwrap()
            .stats()
            .referenced_definitions,
        2
    );
    let private = USE.replace("ui.test-chip", "private.leaf-chip");
    let error = load(&fixture, LINK, &private).unwrap_err();
    assert_eq!(error.kind(), PackageErrorKind::ComponentAliasUnknown);
    let shell = load(&fixture, LINK, &USE.replace("test-chip", "icon-chip")).unwrap();
    let instance = widgets::instantiate(&shell);
    assert_eq!(instance.instances.len(), 2);
    assert_eq!(instance.resource_usages.len(), 1);
    let usage = &instance.resource_usages[0];
    assert!(usage.input_value_id().is_some());
    assert_eq!(usage.origin().name().as_str(), "symbol");
    let crate::ResourceOriginAssociation::Component(origin) = usage.origin() else {
        panic!("the library's own image became a surface grant");
    };
    assert_eq!(origin.definition().name().as_str(), "icon-chip");
    assert_eq!(
        origin.definition().package_id().as_str(),
        "org.example.widgets"
    );
}
