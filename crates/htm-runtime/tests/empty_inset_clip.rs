use htm_runtime::{
    LIVE_SCALE_DENOMINATOR, LiveAction, LiveDocument, LiveDocumentKind, LiveFrame,
    LiveRenderRequest,
};
use std::path::Path;

fn panel() -> LiveDocument {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/empty-inset");
    LiveDocument::load_surface_document(&root, "panel.html", LiveDocumentKind::Panel, 600, 200)
        .unwrap()
}

fn pixel(frame: &LiveFrame, x: u32) -> [u8; 4] {
    let offset = ((90 * frame.buffer_width + x) * 4) as usize;
    frame.premultiplied_rgba[offset..offset + 4]
        .try_into()
        .unwrap()
}

#[test]
fn collapsed_insets_expose_the_lower_control_for_paint_and_hits() {
    let mut live = panel();
    let frame = live.render().unwrap();
    // Transformed ancestor with zero width, zero height, then overlapping edges.
    for x in [230, 370, 510] {
        assert_eq!(pixel(&frame, x), [0, 0, 255, 255], "paint at {x}");
        live.pointer_move(f64::from(x), 90.0).unwrap();
        live.pointer_primary(true).unwrap();
        live.pointer_primary(false).unwrap();
        assert_eq!(
            live.take_action(),
            Some(LiveAction::PowerProfileSetBalanced),
            "hit at {x}"
        );
    }
    // An ancestor clip hides the child's outline, but an own clip does not.
    assert_eq!(pixel(&frame, 178), [0, 0, 255, 255]);
    assert_eq!(pixel(&frame, 318), [0, 255, 0, 255]);
}

#[test]
fn collapse_and_restore_damage_the_old_and_new_paint() {
    let mut live = panel();
    let request = LiveRenderRequest::new(600, 200, LIVE_SCALE_DENOMINATOR).unwrap();
    let initial = live.render_pending_for(request, 44, 1).unwrap().unwrap();
    assert_eq!(pixel(&initial, 90), [255, 0, 0, 255]);
    for collapsed in [true, false] {
        if collapsed {
            assert!(live.pointer_move(90.0, 90.0).unwrap());
        } else {
            assert!(live.pointer_leave());
        }
        let frame = live.render_pending_for(request, 44, 1).unwrap().unwrap();
        assert_eq!(
            pixel(&frame, 90),
            if collapsed {
                [0, 0, 255, 255]
            } else {
                [255, 0, 0, 255]
            }
        );
        assert_eq!(pixel(&frame, 38), [0, 255, 0, 255]);
        let damage = frame.damage_estimate;
        assert!(damage.x <= 40.0 && damage.y <= 40.0);
        assert!(damage.x + damage.width >= 140.0 && damage.y + damage.height >= 140.0);
        assert!(damage.width < 600.0 && damage.height < 200.0);
        assert!(live.render_pending_for(request, 44, 1).unwrap().is_none());
    }
}
