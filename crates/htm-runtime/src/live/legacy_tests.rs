use super::*;

fn classes<'a>(live: &'a LiveDocument, selector: &str) -> &'a str {
    let slot = required_selector(&live.document, selector).unwrap();
    live.document
        .get_node(slot)
        .unwrap()
        .element_data()
        .unwrap()
        .attr(local_name!("class"))
        .unwrap()
}

#[test]
fn legacy_panel_updates_keep_authored_style_and_toggle_only_host_classes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/legacy-classes");
    let mut live =
        LiveDocument::load_surface_document(&root, "panel.html", LiveDocumentKind::Panel, 500, 80)
            .unwrap();
    for open in [false, true, true, false] {
        live.update_panel_state(open, "idle").unwrap();
        let frame = live.render().unwrap();
        let i = (70 * frame.buffer_width as usize + 450) * 4;
        let expected = if open {
            [0, 255, 0, 255]
        } else {
            [255, 0, 0, 255]
        };
        assert_eq!(&frame.premultiplied_rgba[i..i + 4], &expected);
        let class = classes(&live, "#panel-root");
        let count = |token| {
            class
                .split_ascii_whitespace()
                .filter(|t| *t == token)
                .count()
        };
        assert_eq!(count("open"), usize::from(open));
        for token in ["Open", "compact", "panel"] {
            assert_eq!(count(token), 1);
        }
    }
}

#[test]
fn legacy_overlay_preserves_case_and_other_role_tokens_without_duplicates() {
    let mut live = LiveDocument::load_surface(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/two-surface-shell"),
        LiveDocumentKind::TransientOverlay,
        800,
        600,
    )
    .unwrap();
    live.set_class("#overlay-card", "theme\topen Activated activated activated")
        .unwrap();
    for count in [0, 1, 2, 0] {
        live.update_overlay_state(count, "test").unwrap();
        let class = classes(&live, "#overlay-card");
        assert_eq!(
            class,
            if count == 0 {
                "overlay-card theme open Activated"
            } else {
                "overlay-card theme open Activated activated"
            }
        );
    }
}

#[test]
fn registered_controls_do_not_receive_legacy_host_classes() {
    for (kind, selector) in [
        (LiveDocumentKind::Panel, "#panel-root"),
        (LiveDocumentKind::TransientOverlay, "#overlay-card"),
    ] {
        let mut live = LiveDocument::load_surface(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/built-in-panel"),
            kind,
            800,
            600,
        )
        .unwrap();
        live.set_class(selector, "author-only").unwrap();
        let changed = if kind == LiveDocumentKind::Panel {
            live.update_panel_state(true, "test")
        } else {
            live.update_overlay_state(1, "test")
        };
        assert!(!changed.unwrap());
        assert_eq!(classes(&live, selector), "author-only");
    }
}
