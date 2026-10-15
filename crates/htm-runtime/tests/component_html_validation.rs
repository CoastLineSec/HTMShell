use htm_runtime::{PackageErrorKind, PackageSnapshotLoader};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct Fixture(PathBuf);

impl Fixture {
    fn new(component: &str, root: &str) -> Self {
        let root_path = std::env::temp_dir().join(format!(
            "htmshell-html-validation-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root_path).unwrap();
        fs::write(
            root_path.join("shell.json"),
            r#"{
              "version":2,
              "package":{"id":"org.example.html-validation","kind":"shell","version":"1.0.0"},
              "dependencies":[],
              "components":[{"name":"html-card","source":"card.html",
                "inputs":[{"name":"label","type":"string","default":"label"}],
                "slots":[{"name":"default","required":false}]}],
              "surfaces":[
                {"id":"panel","kind":"panel","document":"panel.html","outputs":"all","edge":"top","thickness":52,"reserveSpace":true},
                {"id":"overlay","kind":"overlay","document":"overlay.html","outputs":"all","initiallyOpen":false}
              ]
            }"#,
        ).unwrap();
        fs::write(root_path.join("card.html"), component).unwrap();
        for document in ["index.html", "panel.html", "overlay.html"] {
            fs::write(root_path.join(document), root).unwrap();
        }
        Self(root_path)
    }

    fn validate(&self) -> Result<(), PackageErrorKind> {
        PackageSnapshotLoader::new()
            .load_headless(&self.0)
            .map(|_| ())
            .map_err(|error| error.kind())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const COMPONENT: &str =
    r#"<template data-htm-component="html-card"><p>card</p><slot></slot></template>"#;
const INVOCATION: &str = r#"<htm-use component="html-card"></htm-use>"#;

#[test]
fn component_like_text_in_comments_and_css_is_not_a_control_tag() {
    let example = r#"<htm-use component="old-card" component="ignored-card" input-label="a" input-label="b">"#;
    let component = format!("<!-- {example} -->{COMPONENT}");
    let root = format!(
        r#"<!doctype html><html><head><style>.example::before {{ content: '{example}'; }}</style></head><body><!-- {example} -->{INVOCATION}</body></html>"#,
    );
    assert_eq!(Fixture::new(&component, &root).validate(), Ok(()));
}

#[test]
fn raw_text_and_quoted_attributes_are_not_scanned_for_markup() {
    let example = r#"<htm-use component="html-card" component="html-card">"#;
    let component = format!(
        r#"<template data-htm-component="html-card"><textarea>{example}</textarea><p title='{example}'>card</p><slot></slot></template>"#,
    );
    let root = format!(
        r#"<!doctype html><html><head><title>{example}</title></head><body><textarea>{example}</textarea><p title='{example}'>root</p>{INVOCATION}</body></html>"#,
    );
    assert_eq!(Fixture::new(&component, &root).validate(), Ok(()));
}

#[test]
fn actual_control_attribute_duplicates_reject_at_root_and_component_boundaries() {
    for (markup, expected) in [
        (
            r#"<htm-use component="html-card" COMPONENT="html-card"></htm-use>"#,
            PackageErrorKind::ComponentInvocationAttributes,
        ),
        (
            r#"<htm-use component="html-card" input-label="a" INPUT-LABEL="b"></htm-use>"#,
            PackageErrorKind::ComponentInputDuplicate,
        ),
        (
            r#"<htm-use component="html-card"><span slot="default" SLOT="default">text</span></htm-use>"#,
            PackageErrorKind::ComponentSlotAssignmentDuplicate,
        ),
    ] {
        let root = format!("<!doctype html><html><body>{markup}</body></html>");
        assert_eq!(Fixture::new(COMPONENT, &root).validate(), Err(expected));
        let component = format!(
            r#"<template data-htm-component="html-card">{markup}<slot></slot></template>"#,
        );
        assert_eq!(
            Fixture::new(&component, INVOCATION).validate(),
            Err(expected)
        );
    }
    assert_eq!(
        Fixture::new(
            r#"<template data-htm-component="html-card" DATA-HTM-COMPONENT="html-card"><slot></slot></template>"#,
            INVOCATION,
        ).validate(),
        Err(PackageErrorKind::InvalidComponentExport),
    );
    assert_eq!(
        Fixture::new(
            r#"<template data-htm-component="html-card"><slot name="default" NAME="default"></slot></template>"#,
            INVOCATION,
        ).validate(),
        Err(PackageErrorKind::ComponentSlotAttributesUnsupported),
    );
}

#[test]
fn duplicate_detection_survives_character_reference_lookahead_and_quoted_angles() {
    for prefix in [
        "&amp;",
        "&unknown;",
        "&#x",
        "&notit",
        "<!-- < > -->",
        "<p title='<x>'>text</p>",
    ] {
        let root = format!(
            r#"<!doctype html><html><body>{prefix}<htm-use component="html-card" input-label="a < b > c" input-label='duplicate'></htm-use></body></html>"#,
        );
        assert_eq!(
            Fixture::new(COMPONENT, &root).validate(),
            Err(PackageErrorKind::ComponentInputDuplicate),
            "prefix: {prefix}"
        );
    }
}

#[test]
fn unrelated_duplicate_attributes_retain_html_recovery_behavior() {
    let root = format!(
        r#"<!doctype html><html><body><p class="first" class="second">text</p><htm-use component="html-card"><span class="first" class="second">projected</span></htm-use>{INVOCATION}</body></html>"#,
    );
    assert_eq!(Fixture::new(COMPONENT, &root).validate(), Ok(()));
}

#[test]
fn incomplete_actual_tags_reject_without_rejecting_incomplete_example_text() {
    for root in [
        "<html><body><htm-use component='html-card'",
        "<html><body><div title='unfinished",
    ] {
        assert_eq!(
            Fixture::new(COMPONENT, root).validate(),
            Err(PackageErrorKind::ComponentSourceParse),
        );
    }
    for example in [
        "<!-- example <htm-use component='card'",
        "<textarea>example <htm-use component='card'",
    ] {
        assert_eq!(Fixture::new(COMPONENT, example).validate(), Ok(()));
    }
}
