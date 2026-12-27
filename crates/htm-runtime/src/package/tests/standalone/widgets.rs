use super::*;

const USE: &str = "<htm-use component=test-chip></htm-use>";

#[test]
fn inline_widgets_do_not_admit_library_paths_controls_or_recovered_directives() {
    let def = widget("<slot></slot>");
    for markup in [
        "<htm-use component=test-chip/>",
        "<htm-use component=test-chip>",
        "<htm-use component=test-chip></slot>",
        "<htm-use component=lib:test-chip></htm-use>",
        "<htm-use component=test-chip id=first></htm-use>",
        "<htm-use component=test-chip onclick=run></htm-use>",
        "<htm-use component=test-chip component=test-chip></htm-use>",
        "<htm-use component=unknown-chip></htm-use>",
        "<slot></slot>",
        "<htm-input name=x required></htm-input>",
        &def,
    ] {
        rejected(&def, markup);
    }
    for defs in [
        "<template data-htm-component=bad></template>",
        "<template data-htm-component=test-chip>",
        "<template data-htm-component=test-chip><slot/></template>",
        &widget(&def),
        &format!("{def}{def}"),
    ] {
        rejected(defs, "");
    }
    for body in [
        format!("<htm-use component=test-chip>{TOGGLE}</htm-use>"),
        TOGGLE.replace("<span>Show</span>", USE),
    ] {
        let html = entry(&def, &body).replace("</body>", &format!("{}</body>", overlay("", CLOSE)));
        assert!(read(&html).is_err(), "{html}");
    }
}

#[test]
fn inline_widgets_validate_forward_uses_cycles_depth_and_declaration_limits() {
    let chain = |depth| {
        (1..=depth)
            .map(|n| {
                let child = if n == depth {
                    "done".to_owned()
                } else {
                    format!("<htm-use component=chip-{}></htm-use>", n + 1)
                };
                format!("<template data-htm-component=chip-{n}>{child}</template>")
            })
            .collect::<String>()
    };
    let root = "<htm-use component=chip-1></htm-use>";
    let shell = read(&entry(&chain(32), root)).unwrap();
    assert_eq!(instantiate(&shell).instances.len(), 32);
    rejected(&chain(33), root);
    rejected(&chain(3).replace("done", root), "");
    for (limit, element) in [
        (64, "<htm-input name=x-n default=''></htm-input>"),
        (32, "<slot name=x-n></slot>"),
        (16, "<style>.x-n {color:red}</style>"),
    ] {
        let list = (1..=limit)
            .map(|n| element.replace("x-n", &format!("x-{n}")))
            .collect::<String>();
        read(&entry(&widget(&list), USE)).unwrap();
        rejected(&widget(&(list + element)), USE);
    }
}

#[test]
fn widget_limits_count_metadata_and_unreachable_definitions() {
    let prelude = "<htm-input name=x required></htm-input><style>b {color:red}</style>";
    let body = format!("{prelude}{}", "<b></b>".repeat(9_997));
    read(&entry(&widget(&body), "")).unwrap();
    let error = rejected(&widget(&(body + "<b></b>")), "");
    assert!(
        error.contains("10001") && error.contains("10000"),
        "{error}"
    );

    let definitions = (0..256)
        .map(|n| format!("<template data-htm-component=name-{n}></template>"))
        .collect::<String>();
    read(&entry(&definitions, "")).unwrap();
    assert!(rejected(&(definitions + &widget("")), "").contains("256"));

    let with_sheets = (0..4)
        .map(|n| {
            format!(
                "<template data-htm-component=card-{n}>{}</template>",
                "<style>div {color:blue}</style>".repeat(16)
            )
        })
        .collect::<String>();
    read(&entry(&with_sheets, "")).unwrap();
    assert!(rejected(&(with_sheets + &widget("<style></style>")), "").contains("64"));
}

#[test]
fn unused_widget_images_are_validated_and_watched_but_not_instantiated() {
    let fixture = Fixture::new();
    let path = fixture.root.join("desktop.html");
    let image = fixture.root.join("mark.svg");
    let definition = widget("<style>img { width:20px }</style><img src='mark.svg' alt=''>");
    fs::write(&path, entry(&definition, "static")).unwrap();
    assert!(ValidatedManifest::load_html(&path).is_err());
    let write = |r| {
        fs::write(&image,format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><circle cx="12" cy="12" r="{r}"/></svg>"#)).unwrap()
    };
    write(4);
    let shell = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(
        shell.watch_inputs(),
        ["desktop.html", "mark.svg"].map(PathBuf::from).into()
    );
    let root = shell.surface("bar").unwrap().prepared_document().unwrap();
    assert_eq!(root.stats().referenced_definitions, 0);
    assert_eq!(root.stats().state_consumer_bindings, 0);
    assert_eq!(root.standalone_images.paths().count(), 0);
    let instance = instantiate(&shell);
    assert!(instance.instances.is_empty() && instance.resource_usages.is_empty());
    assert!(shell.same_html_entry(&shell.prepare_replacement().unwrap()));
    write(8);
    assert!(!shell.same_html_entry(&shell.prepare_replacement().unwrap()));
}

fn entry(definitions: &str, content: &str) -> String {
    format!(
        "<!doctype html>\n<head>\n{definitions}\n</head><body>\n{}\n</body>",
        panel("", content)
    )
}

fn widget(body: &str) -> String {
    format!("<template data-htm-component=test-chip>{body}</template>")
}

fn rejected(definitions: &str, content: &str) -> String {
    read(&entry(definitions, content))
        .expect_err("invalid widget accepted")
        .html_diagnostic()
}

pub(super) fn instantiate(shell: &ValidatedManifest) -> crate::component::InstantiatedDocument {
    shell
        .snapshot()
        .instantiate_document(
            shell.surface("bar").unwrap().prepared_document().unwrap(),
            1,
            structural_document_config(
                crate::resource::LocalOnlyResourceProvider::virtual_document_url(),
            ),
        )
        .unwrap()
}

#[test]
fn inline_widgets_share_literal_rules_and_create_no_native_bindings() {
    let mut definition = String::new();
    let mut content = String::new();
    for (name, ty, value) in [
        ("label", "", "A &amp; B"),
        ("count", "type=number", "3.5"),
        ("flag", "type=boolean", "true"),
        ("status", "type=token", "ready"),
        ("tint", "type=color", "#c7f9ff"),
        ("spacing", "type=length", "18px"),
    ] {
        definition += &format!("<htm-input name={name} {ty} default='{value}'></htm-input>\n");
        content += &format!(
            "<span class={name} data-htm-element=state-text data-htm-bind=input.{name}></span>"
        );
    }
    let uses = format!(
        "<div>{USE}</div><section><htm-use component=test-chip input-label='Idle' input-count='1'></htm-use></section>"
    );
    let shell = read(&entry(&widget(&(definition + &content)), &uses)).unwrap();
    let stats = shell
        .surface("bar")
        .unwrap()
        .prepared_document()
        .unwrap()
        .stats();
    assert_eq!(stats.component_instances, 2);
    assert_eq!(stats.referenced_definitions, 1);
    assert_eq!(stats.state_consumer_bindings, 0);
    assert_eq!(stats.action_event_bindings, 0);
    let instance = instantiate(&shell);
    let doc = &instance.document;
    for (selector, value) in [
        ("div .label", "A & B"),
        ("div .count", "3.5"),
        ("section .label", "Idle"),
        ("section .count", "1"),
    ] {
        let id = doc.query_selector(selector).unwrap().unwrap();
        assert_eq!(doc.get_node(id).unwrap().text_content(), value);
    }
    assert!(
        doc.query_selector("template, htm-use, htm-input")
            .unwrap()
            .is_none()
    );
    assert_eq!(instance.input_consumers.len(), 12);
}

#[test]
fn inline_widget_formatting_neither_masks_fallback_nor_satisfies_required_slots() {
    let spaces = "\n \t <!-- format --> \r\n  ";
    let definition =
        widget("<p><slot>fallback</slot></p><div><slot name=face data-htm-required></slot></div>");
    let missing = format!("<htm-use component=test-chip>{spaces}</htm-use>");
    let error = rejected(&definition, &missing);
    assert!(error.contains("face"), "{error}");
    let caller =
        format!("<htm-use component=test-chip>{spaces}<b slot=face>caller</b>{spaces}</htm-use>");
    let instance = instantiate(&read(&entry(&definition, &caller)).unwrap());
    for (selector, value) in [("p", "fallback"), ("div b", "caller")] {
        let doc = &instance.document;
        let id = doc.query_selector(selector).unwrap().unwrap();
        assert_eq!(doc.get_node(id).unwrap().text_content(), value);
    }
    assert_eq!(instance.instances.len(), 1);
    assert!(!instance.fallback_nodes.is_empty());
    assert!(!instance.projected_nodes.is_empty());
    rejected(&definition, &caller.replace("slot=face", "slot=other"));
}

#[test]
fn inline_widget_invalid_calls_report_both_sites_including_nested_uses() {
    let chip = widget(
        "<htm-input name=count type=number required></htm-input><data data-htm-element=state-value data-htm-bind=input.count></data>",
    );
    for attr in ["", "input-count=three", "input-count=4 input-extra=bad"] {
        let err = rejected(
            &chip,
            &format!("<htm-use component=test-chip {attr}></htm-use>"),
        );
        assert!(
            err.contains("5:") && err.contains("htm-use `test-chip` (defined at 3:1)"),
            "{err}"
        );
    }
    let outer = format!("{chip}\n<template data-htm-component=outer-chip>\n  {USE}</template>");
    let err = rejected(&outer, "<htm-use component=outer-chip></htm-use>");
    assert!(
        err.contains("5:3: htm-use `test-chip` (defined at 3:1)"),
        "{err}"
    );
}

#[test]
fn inline_image_inputs_use_exact_kind_sets_and_no_defaults() {
    let definition = |attrs: &str| {
        widget(&format!(
            "<htm-input name=icon type=resource-reference {attrs}></htm-input><img src=input:icon alt=''>"
        ))
    };
    for allowed in ["raster", "svg", "raster svg", "  svg\n raster\t"] {
        let head = definition(&format!("resource-types='{allowed}' required"));
        let shell = read(&entry(&head, "")).unwrap();
        assert!(instantiate(&shell).resource_usages.is_empty());
        assert_eq!(
            read(&entry(&head, USE)).unwrap_err().kind(),
            PackageErrorKind::ComponentResourceReferenceAssignmentMissing
        );
    }
    for invalid in [
        "required",
        "resource-types='' required",
        "resource-types='  ' required",
        "resource-types='svg svg' required",
        "resource-types='raster svg raster' required",
        "resource-types='raster,svg' required",
        "resource-types='SVG' required",
        "resource-types='font' required",
        "resource-types=svg",
        "resource-types=svg default=resource:mark",
        "resource-types=svg required default=''",
        "resource-types=svg required=false",
        "resource-types=svg required=true",
        "resource-types=svg required value-type=string",
    ] {
        let error = rejected(&definition(invalid), "");
        assert!(
            error.contains("icon") && error.contains("test-chip"),
            "{invalid}: {error}"
        );
    }
    let literal = "<htm-input name=icon resource-types=svg required></htm-input>";
    assert!(rejected(&widget(literal), "").contains("resource-types"));
}

#[test]
fn inline_image_recovery_cannot_substitute_a_different_input() {
    let head = widget(
        "<htm-input name=first type=resource-reference resource-types=svg required></htm-input>\
         <htm-input name=second type=resource-reference resource-types=svg required></htm-input>\
         <table><tr><td><img src=input:first></td><td><img src=input:second></td></tr></table>",
    );
    read(&entry(&head, "")).unwrap();
    // A direct image outside a table cell gets moved before the table by
    // HTML recovery. It must not claim the first input's declaration site.
    let moved = head.replace(
        "</td><td><img src=input:second></td></tr>",
        "</td></tr><img src=input:second>",
    );
    let error = rejected(&moved, "");
    assert!(error.contains("recovery moved a widget image"), "{error}");
}

#[test]
fn inline_image_forwarding_checks_the_contract_even_without_an_instance() {
    let leaf = widget(
        "<htm-input name=icon type=resource-reference resource-types=svg required></htm-input>\
         <img src=input:icon alt=''>",
    );
    let wrapper = |contract: &str, source: &str| {
        format!(
            "{leaf}\n<template data-htm-component=outer-chip>\n\
         <htm-input name=mark {contract} required></htm-input>\n\
         <htm-use component=test-chip input-icon=input:{source}></htm-use></template>"
        )
    };
    let svg = "type=resource-reference resource-types=svg";
    read(&entry(&wrapper(svg, "mark"), "")).unwrap();
    for (definition, kind) in [
        (
            wrapper("type=string", "mark"),
            PackageErrorKind::ComponentResourceReferenceForwardingSourceWrongType,
        ),
        (
            wrapper(svg, "other"),
            PackageErrorKind::ComponentResourceReferenceForwardingSourceUnknown,
        ),
        (
            wrapper(
                "type=resource-reference resource-types='svg raster'",
                "mark",
            ),
            PackageErrorKind::ComponentResourceReferenceForwardingKindsIncompatible,
        ),
    ] {
        let error = read(&entry(&definition, "")).unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
        let message = error.html_diagnostic();
        assert!(
            message.contains("6:1: htm-use") && message.contains("test-chip"),
            "{message}"
        );
    }
    for (invalid, kind) in [
        (
            "input:other",
            PackageErrorKind::ComponentResourceReferenceConsumerUnknown,
        ),
        (
            "input:icon?x",
            PackageErrorKind::ComponentResourceReferenceConsumerMalformed,
        ),
    ] {
        let error = read(&entry(&leaf.replace("input:icon", invalid), "")).unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
    }
}

fn image_fixture() -> Fixture {
    let fixture = Fixture::new();
    fs::write(
        fixture.root.join("mark.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
             <circle cx="8" cy="8" r="6"/>
           </svg>"#,
    )
    .unwrap();
    fixture
}

#[test]
fn inline_widgets_cannot_assign_a_generated_local_image_name() {
    let fixture = image_fixture();
    let path = fixture.root.join("desktop.html");
    let head = "<template data-htm-component=outer-chip>\
                <img src=mark.svg alt=''>\
                <htm-use component=test-chip input-icon=resource:image-0></htm-use></template>\
                <template data-htm-component=test-chip>\
                <htm-input name=icon type=resource-reference resource-types=svg required></htm-input>\
                <img src=input:icon alt=''></template>";
    fs::write(&path, entry(head, "")).unwrap();
    let error = ValidatedManifest::load_html(&path).unwrap_err();
    assert_eq!(
        error.kind(),
        PackageErrorKind::ComponentResourceReferenceDirectResourceUnknown,
        "{error}"
    );
}

#[test]
fn inline_image_forwarding_preserves_the_caller_in_fallback_and_projection() {
    let fixture = image_fixture();
    let path = fixture.root.join("desktop.html");
    let head = r#"
        <template data-htm-component="display-chip">
          <htm-input name="icon" type="resource-reference" resource-types="raster svg" required></htm-input>
          <slot><img src="input:icon" alt="fallback"></slot>
        </template>
        <template data-htm-component="test-chip">
          <htm-input name="mark" type="resource-reference" resource-types="svg" required></htm-input>
          <htm-use component="display-chip" input-icon="input:mark"></htm-use>
          <htm-use component="display-chip" input-icon="input:mark">
            <img src="input:mark" alt="projection">
          </htm-use>
        </template>"#;
    let body = "<htm-resource name=badge src=mark.svg></htm-resource>\
                <htm-use component=test-chip input-mark=resource:badge></htm-use>";
    fs::write(&path, entry(head, body)).unwrap();
    let shell = ValidatedManifest::load_html(&path).unwrap();
    let stats = shell
        .surface("bar")
        .unwrap()
        .prepared_document()
        .unwrap()
        .stats();
    assert_eq!(stats.resource_reference_values, 3);
    assert_eq!(stats.state_consumer_bindings, 0);
    assert_eq!(stats.action_event_bindings, 0);
    let doc = instantiate(&shell);
    let [fallback, projection] = doc.resource_usages.as_slice() else {
        panic!("expected one fallback and one projected image");
    };
    assert!(Arc::ptr_eq(fallback.source(), projection.source()));
    assert_eq!(
        fallback.instance().definition().name().as_str(),
        "display-chip"
    );
    assert_eq!(
        projection.instance().definition().name().as_str(),
        "test-chip"
    );
    assert_ne!(fallback.input_value_id(), projection.input_value_id());
    for usage in &doc.resource_usages {
        assert!(matches!(
            usage.origin(),
            crate::ResourceOriginAssociation::Surface(_)
        ));
        assert_eq!(usage.origin().name().as_str(), "badge");
    }
    // Assigned content is still test-chip's markup; it cannot see icon.
    let changed = head.replace("input:mark\" alt", "input:icon\" alt");
    let error = read(&entry(&changed, "")).unwrap_err();
    assert_eq!(
        error.kind(),
        PackageErrorKind::ComponentResourceReferenceConsumerUnknown
    );
}

#[test]
fn inline_widget_declarations_are_strict_even_if_unused() {
    for contents in [
        "<htm-input name=x></htm-input>",
        "<htm-input name=x required=false></htm-input>",
        "<htm-input name=x required default=x></htm-input>",
        "<htm-input name=x required data-value=x></htm-input>",
        "<htm-input name=x required></htm-input><htm-input name=x required></htm-input>",
        "<htm-input name=x required>body</htm-input>",
        "<htm-input name=x type=boolean default=yes></htm-input>",
        "<htm-input name=x type=length default=5em></htm-input>",
        "<htm-input name=x type=state-reference required></htm-input>",
        "<htm-input name=x type=action-reference default=open></htm-input>",
        "<htm-input name=x type=resource-reference required></htm-input>",
        "<style></style><htm-input name=x required></htm-input>",
        "<div><htm-input name=x required></htm-input></div>",
        "<div><style></style></div>",
        "<div></div><style></style>",
        "<style>div { background: url(local.png) }</style>",
        "<link rel=stylesheet href=other.css>",
        "<style media=print></style>",
        "<slot></slot><slot></slot>",
        "<slot name=face data-htm-required>fallback</slot>",
        "<slot data-htm-required=false></slot>",
        "<slot><slot name=nested></slot></slot>",
        "<span id=in-widget></span>",
        "<span role=button></span>",
        "<span data-htm-element=state-text data-htm-bind=clock.time></span>",
        "<span data-htm-element=state-text data-htm-bind=input.unknown></span>",
        "<div data-htm-surface=panel></div>",
        CLOCK,
        TOGGLE,
        USE,
    ] {
        let result = read(&entry(&widget(contents), ""));
        assert!(result.is_err(), "unexpectedly accepted {contents}");
    }
}
