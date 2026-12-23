use htm_runtime::{
    ComponentSlotProjectionOutcome, LiveAction, LiveDocument, LiveDocumentKind, LiveFrame,
    LiveFrameRect, ShellAction, ValidatedManifest,
};
use std::path::Path;
use std::sync::Arc;

fn button_bounds(document: &LiveDocument, action: ShellAction) -> LiveFrameRect {
    let button = document
        .built_in_declarations()
        .into_iter()
        .find(|element| element.action == Some(action))
        .unwrap();
    document.element_bounds(&button.id.html_id).unwrap()
}

fn painted_point(frame: &LiveFrame, bounds: &LiveFrameRect, color: [u8; 4]) -> (f64, f64) {
    assert!(bounds.x >= 0.0 && bounds.x + bounds.width <= frame.buffer_width as f32);
    assert!(bounds.y >= 0.0 && bounds.y + bounds.height <= frame.buffer_height as f32);
    for y in bounds.y as usize..(bounds.y + bounds.height) as usize {
        for x in bounds.x as usize..(bounds.x + bounds.width) as usize {
            let offset = (y * frame.buffer_width as usize + x) * 4;
            if frame.premultiplied_rgba[offset..offset + 4] == color {
                return (x as f64 + 0.5, y as f64 + 0.5);
            }
        }
    }
    panic!("missing {color:?} in button {bounds:?}");
}

fn click(document: &mut LiveDocument, (x, y): (f64, f64), action: LiveAction) {
    document.pointer_move(x, y).unwrap();
    document.pointer_primary(true).unwrap();
    document.pointer_primary(false).unwrap();
    assert_eq!(document.take_action(), Some(action));
    assert_eq!(document.take_action(), None);
    document.pointer_leave();
}

#[test]
fn themed_buttons_share_sources_and_keep_distinct_pixels_and_targets() {
    let manifest = ValidatedManifest::load_live(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/themed-buttons/shell.json"),
    )
    .unwrap();
    let snapshot = manifest.snapshot();
    let load = |name, kind, height| {
        LiveDocument::load_surface_snapshot(
            snapshot.clone(),
            manifest.surface(name).unwrap(),
            kind,
            800,
            height,
        )
        .unwrap()
    };
    let mut panel = load("panel", LiveDocumentKind::Panel, 56);
    let mut overlay = load("overlay", LiveDocumentKind::TransientOverlay, 600);
    let projections = overlay.component_slot_projections();
    assert_eq!(projections.len(), 2);
    assert_eq!(
        projections[0].outcome(),
        ComponentSlotProjectionOutcome::Fallback
    );
    assert_eq!(
        projections[1].outcome(),
        ComponentSlotProjectionOutcome::Assigned
    );

    let details = button_bounds(&panel, ShellAction::OverlayToggle);
    let update = button_bounds(&overlay, ShellAction::OverlayActivate);
    let close = button_bounds(&overlay, ShellAction::OverlayClose);
    assert!(update.x + update.width <= close.x);
    let bar = panel.render().unwrap();
    let card = overlay.render().unwrap();
    let spark = [0x28, 0x35, 0x53, 255];
    painted_point(&bar, &details, [0xdc, 0xe5, 0xfc, 255]);
    painted_point(&card, &update, [0x90, 0xef, 0xd4, 255]);
    painted_point(&card, &close, [0xff, 0xce, 0xab, 255]);
    click(
        &mut panel,
        painted_point(&bar, &details, spark),
        LiveAction::ToggleOverlay,
    );
    click(
        &mut overlay,
        painted_point(&card, &update, spark),
        LiveAction::ActivateOverlay,
    );
    click(
        &mut overlay,
        painted_point(&card, &close, spark),
        LiveAction::CloseOverlay,
    );
    for (bounds, ink, action) in [
        (
            &update,
            [0x10, 0x39, 0x2f, 255],
            LiveAction::ActivateOverlay,
        ),
        (&close, [0x56, 0x26, 0x12, 255], LiveAction::CloseOverlay),
    ] {
        click(&mut overlay, painted_point(&card, bounds, ink), action);
    }

    let template = snapshot.components().totals();
    let sheet = snapshot.component_styles().totals();
    let icon = snapshot.component_resources().totals();
    assert_eq!(
        (template.source_read_count, template.source_parse_count),
        (1, 1)
    );
    assert_eq!((sheet.source_read_count, sheet.source_parse_count), (1, 1));
    assert_eq!((icon.source_read_count, icon.source_parse_count), (1, 1));
    let source = &snapshot.component_resources().sources()[0];
    for (document, instances) in [(&mut panel, 1), (&mut overlay, 2)] {
        document.render().unwrap();
        assert_eq!(document.component_resource_usages().len(), instances);
        for usage in document.component_resource_usages() {
            assert!(Arc::ptr_eq(usage.source(), source));
        }
        assert_eq!(document.snapshot().unwrap().document_parse_count, 1);
        assert_eq!(document.resource_request_count(), 1); // Only the root stylesheet.
    }
}
