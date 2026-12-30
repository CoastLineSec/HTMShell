use blitz_dom::{DocumentConfig, StyleThreading};
use blitz_html::{HtmlDocument, HtmlProvider};
use blitz_traits::shell::{ColorScheme, Viewport};
use std::sync::Arc;
use style_traits::ToCss;

fn viewport(w: u32, h: u32) -> Viewport {
    Viewport::new(w, h, 1.0, ColorScheme::Dark)
}

fn fixture(w: u32, h: u32) -> HtmlDocument {
    HtmlDocument::from_html(
        r#"<!doctype html><style>
            :root { --size: 21px; }
            .item { width: 77px }
        </style>
        <div id="a" class="item"></div>
        <div id="b" class="item"></div>
        <div id="late" class="item"></div>
        <div id="other" class="item"></div>
        <div id="fixed" class="item" style="width: 13px"></div>
        <div id="root" class="item"></div>"#,
        DocumentConfig {
            viewport: Some(viewport(w, h)),
            html_parser_provider: Some(Arc::new(HtmlProvider)),
            style_threading: StyleThreading::Sequential,
            ..Default::default()
        },
    )
}

fn width(doc: &HtmlDocument, name: &str, expected: u32) {
    let node = doc.get_node(doc.get_element_by_id(name).unwrap()).unwrap();
    assert_eq!(
        node.primary_styles().unwrap().get_width().to_css_string(),
        format!("{expected}px"),
        "computed width of {name}"
    );
    assert_eq!(node.final_layout().size.width, expected as f32, "{name}");
}

#[test]
fn scoped_media_before_first_layout_and_delayed_membership() {
    // No document query: nothing in the ordinary author origin changes.
    let mut doc = fixture(479, 100);
    let sheet = doc.make_author_stylesheet(
        ".item {width:148px} @media(max-width:480px){ .item {width:120px} }",
    );
    let scope = doc.create_selector_scope([sheet]).unwrap();
    let a = doc.create_selector_scope_instance(&scope).unwrap();
    let late = doc.create_selector_scope_instance(&scope).unwrap();
    let id = doc.get_element_by_id("a").unwrap();
    doc.set_node_selector_scope(id, id, &a).unwrap();
    doc.set_viewport(viewport(481, 100));
    let b = doc.create_selector_scope_instance(&scope).unwrap();
    for (name, instance) in [("b", &b), ("late", &late)] {
        let id = doc.get_element_by_id(name).unwrap();
        doc.set_node_selector_scope(id, id, instance).unwrap();
    }
    assert_ne!(b.id(), late.id());
    assert_eq!(b.scope_id(), late.scope_id());
    for w in [481, 480, 479, 481, 481, 1920, 360] {
        doc.set_viewport(viewport(w, 100));
        doc.resolve_at_frame_time();
        for name in ["a", "b", "late"] {
            width(&doc, name, if w <= 480 { 120 } else { 148 });
        }
        width(&doc, "root", 77);
    }
}

#[test]
fn scoped_breakpoints_follow_each_document_and_definition() {
    fn build(w: u32) -> HtmlDocument {
        let mut doc = fixture(w, 100);
        let first = doc.make_author_stylesheet(
            ".item {width: 88px}
             .item:root {width: 99px}
             @media (max-width: 480px) { .item {width:var(--size)} }
             @media (max-width: 360px) { .item {width: 37px} }",
        );
        let last = doc.make_author_stylesheet(
            "@media (max-width: 360px) { .item {width: 36px} }
             @media (min-width: 481px) {
                .item {width: 93px}
                @media (min-height: 101px) { .item {width: 94px} }
             }",
        );
        let other = doc.make_author_stylesheet(
            ".item {width: 60px} @media(min-width:600px){ .item {width: 61px} }",
        );
        let scope = doc.create_selector_scope([first, last]).unwrap();
        let other = doc.create_selector_scope([other]).unwrap();
        let instance = doc.create_selector_scope_instance(&scope).unwrap();
        let root = doc.get_element_by_id("a").unwrap();
        for name in ["a", "b", "fixed"] {
            let id = doc.get_element_by_id(name).unwrap();
            doc.set_node_selector_scope(id, root, &instance).unwrap();
        }
        let id = doc.get_element_by_id("other").unwrap();
        let sibling = doc.create_selector_scope_instance(&other).unwrap();
        doc.set_node_selector_scope(id, id, &sibling).unwrap();
        doc.resolve_at_frame_time();
        doc
    }

    let mut left = build(1);
    let mut right = build(600);
    for (w, h, size, other) in [
        (360, 100, 36, 60),
        (479, 100, 21, 60),
        (480, 100, 21, 60),
        (481, 100, 93, 60),
        (481, 101, 94, 60),
        (599, 101, 94, 60),
        (600, 101, 94, 61),
        (600, 100, 93, 61),
        (360, 100, 36, 60),
    ] {
        left.set_viewport(viewport(w, h));
        left.resolve_at_frame_time();
        width(&left, "a", size);
        width(&left, "b", size);
        width(&left, "other", other);
        width(&left, "fixed", 13);
        width(&left, "root", 77);
        right.resolve_at_frame_time();
        width(&right, "a", 93);
        width(&right, "other", 61);
    }
    right.set_viewport(viewport(480, 100));
    right.resolve_at_frame_time();
    width(&right, "a", 21);
    width(&left, "a", 36);
}
