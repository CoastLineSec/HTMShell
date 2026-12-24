use htm_runtime::{
    LiveAction, LiveDocument, LiveDocumentKind, LiveFrame, LiveRenderRequest, NumericValue,
    StateBindingKey,
};
use std::path::Path;

const SINK: StateBindingKey = StateBindingKey::PipeWireDefaultSinkVolume;
const WRITABLE: StateBindingKey = StateBindingKey::PipeWireDefaultSinkCanSetVolume;
const LIME: [u8; 4] = [0, 255, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

fn panel() -> LiveDocument {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/range-paint");
    let mut doc = LiveDocument::load_surface(root, LiveDocumentKind::Panel, 320, 160).unwrap();
    doc.apply_bound_booleans(&[(WRITABLE, Some(true))]).unwrap();
    doc
}

fn pending(doc: &mut LiveDocument) -> Option<LiveFrame> {
    doc.render_pending_for(LiveRenderRequest::new(320, 160, 120).unwrap(), 1, 1)
        .unwrap()
}

fn pixel(frame: &LiveFrame, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * frame.buffer_width + x) * 4) as usize;
    frame.premultiplied_rgba[offset..offset + 4]
        .try_into()
        .unwrap()
}

#[test]
fn range_distinguishes_unknown_zero_and_disabled_and_repaints_without_css_changes() {
    let mut doc = panel();
    let bounds = doc.element_bounds("volume").unwrap();
    assert_eq!((bounds.width, bounds.height), (128.0, 20.0));
    let empty = pending(&mut doc).unwrap();
    let track = pixel(&empty, 64, 10);
    assert_ne!(track, BLACK);
    assert_ne!(track, LIME);
    // Probe above the track so a filled bar without a thumb cannot pass.
    for (value, thumb) in [(0.0, 8), (0.5, 64), (1.0, 120)] {
        doc.apply_bound_values(&[(SINK, NumericValue::Decimal(value))])
            .unwrap();
        let frame = pending(&mut doc).unwrap();
        for x in [8, 64, 120] {
            assert_eq!(pixel(&frame, x, 5), if x == thumb { LIME } else { BLACK });
        }
        assert_eq!(
            pixel(&frame, 32, 10),
            if value == 0.0 { track } else { LIME }
        );
        assert!(pending(&mut doc).is_none());
    }
    doc.apply_bound_booleans(&[(WRITABLE, Some(false))])
        .unwrap();
    let disabled = pending(&mut doc).unwrap();
    let muted = pixel(&disabled, 120, 5);
    assert_ne!(muted, LIME);
    assert_ne!(muted, BLACK);
    doc.apply_bound_values(&[(SINK, NumericValue::Unknown)])
        .unwrap();
    assert!(pending(&mut doc).unwrap().premultiplied_rgba == empty.premultiplied_rgba);
}

#[test]
fn range_preview_follows_capture_and_cancellation_restores_confirmed_position() {
    let mut doc = panel();
    doc.apply_bound_values(&[(SINK, NumericValue::Decimal(0.25))])
        .unwrap();
    let initial = pending(&mut doc).unwrap();
    assert_eq!(pixel(&initial, 32, 5), LIME);
    doc.pointer_move(64.0, 10.0).unwrap();
    assert!(doc.pointer_primary(true).unwrap());
    assert_eq!(pixel(&pending(&mut doc).unwrap(), 64, 5), LIME);
    doc.pointer_move(96.0, 10.0).unwrap();
    let preview = pending(&mut doc).unwrap();
    assert_eq!(pixel(&preview, 96, 5), LIME);
    assert_eq!(pixel(&preview, 64, 5), BLACK);
    doc.pointer_leave();
    assert!(doc.take_action().is_none());
    assert!(pending(&mut doc).unwrap().premultiplied_rgba == initial.premultiplied_rgba);
}

#[test]
fn compact_range_uses_custom_bounds_and_matches_transformed_clip() {
    let mut doc = panel();
    doc.apply_bound_booleans(&[(
        StateBindingKey::PipeWireDefaultSourceCanSetVolume,
        Some(true),
    )])
    .unwrap();
    doc.apply_bound_values(&[(
        StateBindingKey::PipeWireDefaultSourceVolume,
        NumericValue::Decimal(1.0),
    )])
    .unwrap();
    // The visible midpoint is x=40+50. The final quarter is clipped.
    let frame = pending(&mut doc).unwrap();
    assert_eq!(pixel(&frame, 20, 23), BLACK);
    assert_eq!(pixel(&frame, 90, 23), LIME);
    let thumb_edge = pixel(&frame, 90, 21);
    assert_ne!(thumb_edge, BLACK);
    assert_eq!(pixel(&frame, 65, 21), BLACK);
    assert_ne!(pixel(&frame, 110, 23), BLACK);
    assert_eq!(pixel(&frame, 120, 23), BLACK);
    doc.pointer_move(120.0, 23.0).unwrap();
    assert!(!doc.pointer_primary(true).unwrap());
    doc.pointer_primary(false).unwrap();
    doc.pointer_move(65.0, 23.0).unwrap();
    assert!(doc.pointer_primary(true).unwrap());
    let Some(LiveAction::PipeWireAudio(request)) = doc.take_action() else {
        panic!("missing range intent");
    };
    assert_eq!(request.volume.unwrap().get(), 0.75);
    let dragged = pending(&mut doc).unwrap();
    assert_eq!(pixel(&dragged, 65, 21), thumb_edge);
    assert_eq!(pixel(&dragged, 90, 21), BLACK);
}
