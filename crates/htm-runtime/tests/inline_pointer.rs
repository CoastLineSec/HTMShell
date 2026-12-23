use htm_runtime::{LiveAction, LiveDocument, LiveDocumentKind, LiveRenderRequest, StateBindingKey};
use std::path::Path;

fn panel() -> LiveDocument {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/inline-pointer");
    LiveDocument::load_surface(root, LiveDocumentKind::Panel, 320, 160).unwrap()
}

#[test]
fn inline_button_hover_press_and_release_follow_paint() {
    let mut live = panel();
    let bounds = live.element_bounds("overlay-toggle").unwrap();
    let x = f64::from(bounds.x + 6.0);
    let y = f64::from(bounds.y + bounds.height / 2.0);
    let request = LiveRenderRequest::new(320, 160, 150).unwrap();
    let sample = |doc: &mut LiveDocument| {
        let frame = doc.render_pending_for(request, 1, 1).unwrap().unwrap();
        let px = (x * request.scale_factor()) as usize;
        let py = (y * request.scale_factor()) as usize;
        let offset = 4 * (py * frame.buffer_width as usize + px);
        <[u8; 4]>::try_from(&frame.premultiplied_rgba[offset..offset + 4]).unwrap()
    };
    assert_eq!(sample(&mut live), [255, 0, 0, 255]);
    live.pointer_move(x, y).unwrap();
    assert!(live.snapshot().unwrap().interaction.hovered);
    assert_eq!(sample(&mut live), [0, 255, 0, 255]);
    assert!(live.pointer_primary(true).unwrap());
    assert!(live.snapshot().unwrap().interaction.active);
    assert_eq!(sample(&mut live), [0, 0, 255, 255]);

    // The old target included the parent's padding and border a second time.
    live.pointer_move(x + 27.0, y + 19.0).unwrap();
    assert!(!live.snapshot().unwrap().interaction.hovered);
    assert!(live.pointer_primary(false).unwrap());
    assert_eq!(live.take_action(), None);
    assert_eq!(sample(&mut live), [255, 0, 0, 255]);
    assert!(live.render_pending_for(request, 1, 1).unwrap().is_none());
}

#[test]
fn clipped_inline_button_text_cannot_reactivate_its_control() {
    let mut live = panel();
    let bounds = live.element_bounds("clipped").unwrap();
    live.pointer_move(
        f64::from(bounds.x + bounds.width / 2.0),
        f64::from(bounds.y + bounds.height / 2.0),
    )
    .unwrap();
    assert!(!live.pointer_primary(true).unwrap());
    assert!(!live.pointer_primary(false).unwrap());
    assert_eq!(live.take_action(), None);
}

#[test]
fn inline_range_press_and_drag_use_the_visible_track() {
    let mut live = panel();
    live.apply_bound_booleans(&[(StateBindingKey::PipeWireDefaultSinkCanSetVolume, Some(true))])
        .unwrap();
    let track = live.element_bounds("volume").unwrap();
    for (index, fraction) in [0.25, 0.75].into_iter().enumerate() {
        live.pointer_move(
            f64::from(track.x) + f64::from(track.width) * fraction,
            f64::from(track.y + track.height / 2.0),
        )
        .unwrap();
        if index == 0 {
            assert!(live.pointer_primary(true).unwrap());
        }
        let Some(LiveAction::PipeWireAudio(request)) = live.take_action() else {
            panic!("missing range intent at {fraction}");
        };
        assert_eq!(request.volume.unwrap().get(), fraction);
    }
    assert!(live.pointer_primary(false).unwrap());
    assert_eq!(live.take_action(), None);
}
