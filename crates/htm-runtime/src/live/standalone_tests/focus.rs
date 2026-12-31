//! The real Axis card, without service access. Only Close is eligible.
use super::*;

pub(crate) fn axis(scale: u32) -> (LiveDocument, LiveRenderRequest) {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/text-fitting/axis.html");
    let entry = ValidatedManifest::load_html(&file).unwrap();
    let request = LiveRenderRequest::new(1040, 660, scale).unwrap();
    let card = LiveDocument::load_surface_snapshot(
        entry.snapshot().clone(),
        entry.surface("details").unwrap(),
        LiveDocumentKind::TransientOverlay,
        request.logical_width,
        request.logical_height,
    )
    .unwrap();
    (card, request)
}

#[test]
fn axis_first_frame_adds_and_clears_the_offset_outline_then_idles() {
    for scale in [120, 150] {
        let (mut card, request) = axis(scale);
        let draw = |card: &mut LiveDocument| {
            let frame = card.render_pending_for(request, 1, 1).unwrap().unwrap();
            assert!(card.render_pending_for(request, 1, 1).unwrap().is_none());
            frame
        };
        let before = draw(&mut card);
        let bounds = card.element_bounds("close").unwrap();
        assert!(card.keyboard_traverse(false).unwrap());
        let shown = draw(&mut card);
        let (mut reference, _) = axis(scale);
        assert!(reference.keyboard_traverse(false).unwrap());
        let fresh = reference.render_for(request).unwrap();
        assert!(shown.premultiplied_rgba == fresh.premultiplied_rgba);
        assert_eq!(shown.input_regions, before.input_regions);
        // At the middle of the straight left edge Axis leaves a 3px gap
        // before the 2px outline. Neither should enlarge the button.
        let pixel = |image: &LiveFrame, distance: f64| {
            let x = ((f64::from(bounds.x) - distance) * request.scale_factor()) as usize;
            let y = (f64::from(bounds.y + bounds.height / 2.) * request.scale_factor()) as usize;
            let i = (y * image.buffer_width as usize + x) * 4;
            <[u8; 4]>::try_from(&image.premultiplied_rgba[i..i + 4]).unwrap()
        };
        assert_ne!(pixel(&before, 4.), pixel(&shown, 4.));
        assert_eq!(pixel(&before, 1.), pixel(&shown, 1.));
        assert!(card.keyboard_blur());
        let cleared = draw(&mut card);
        assert!(cleared.premultiplied_rgba == before.premultiplied_rgba);
        assert_eq!(cleared.input_regions, before.input_regions);
        assert!(card.take_action().is_none());
    }
}
