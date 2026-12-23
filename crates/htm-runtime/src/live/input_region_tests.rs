use super::{LiveAction, LiveDocument, LiveDocumentKind, LiveRenderRequest, LogicalRect};

fn overlay(name: &str, css: &str) -> LiveDocument {
    let root = std::env::temp_dir().join(format!(
        "htmshell-input-region-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("overlay.html"),
        format!(
            r#"<!doctype html><style>
            html,body{{margin:0;background:black}}
            #overlay-card{{width:160px;height:140px;background:red}}
            button{{width:60px;height:30px;border:0;padding:0;display:block}}
            {css}
            </style><body><section><main id="overlay-card">
              <button id="overlay-action" data-htm-element="action-button" data-htm-action="overlay.activate">Update</button>
              <button id="overlay-close" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
              <span id="overlay-status" data-htm-element="state-text" data-htm-bind="overlay.status"></span>
            </main></section></body>"#
        ),
    )
    .unwrap();
    let document = LiveDocument::load_surface_document(
        &root,
        "overlay.html",
        LiveDocumentKind::TransientOverlay,
        400,
        200,
    )
    .unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    document
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> LogicalRect {
    LogicalRect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn translated_card_receives_input_where_painted_not_at_its_layout_origin() {
    let mut live = overlay("shift", "#overlay-card{transform:translateX(180px)}");
    let frame = live.render().unwrap();
    let rgb = |x: u32| {
        let offset = ((100 * frame.buffer_width + x) * 4) as usize;
        &frame.premultiplied_rgba[offset..offset + 3]
    };
    assert_eq!(rgb(100), &[0, 0, 0]);
    assert_eq!(rgb(280), &[255, 0, 0]);
    assert_eq!(frame.input_regions, [rect(180.0, 0.0, 160.0, 140.0)]);
    for (x, expected) in [(20.0, None), (200.0, Some(LiveAction::ActivateOverlay))] {
        live.pointer_move(x, 15.0).unwrap();
        live.pointer_primary(true).unwrap();
        live.pointer_primary(false).unwrap();
        assert_eq!(live.take_action(), expected);
    }
}

#[test]
fn nested_transform_uses_logical_pixels_and_tracks_resize_without_extra_frames() {
    let mut live = overlay(
        "nested",
        "section{margin-left:10px;transform:scale(1.5);transform-origin:top left}
         #overlay-card{width:50%;height:100px;transform:translate(-20px,50px)}",
    );
    for (width, right) in [(400, 272.5), (320, 212.5)] {
        live.set_viewport(width, 200).unwrap();
        let request = LiveRenderRequest::new(width, 200, 150).unwrap();
        let frame = live.render_pending_for(request, 1, 1).unwrap().unwrap();
        assert_eq!(frame.buffer_width, width * 5 / 4);
        assert_eq!(frame.input_regions, [rect(0.0, 75.0, right, 125.0)]);
        assert!(live.render_pending_for(request, 1, 1).unwrap().is_none());
    }
}

#[cfg(feature = "gpu-renderer")]
#[test]
fn gpu_preparation_and_cpu_frame_request_the_same_logical_input_region() {
    let style = "#overlay-card{transform:translate(260.5px,-12.5px)}";
    let request = LiveRenderRequest::new(400, 200, 150).unwrap();
    let cpu = overlay("cpu", style).render_for(request).unwrap();
    let mut gpu = overlay("gpu", style);
    let prepared = gpu.prepare_gpu_pending_for(request, 1, 1).unwrap().unwrap();
    assert_eq!(prepared.input_regions, [rect(260.5, 0.0, 139.5, 127.5)]);
    assert_eq!(prepared.input_regions, cpu.input_regions);
    gpu.accept_gpu_frame(prepared);
    assert!(
        gpu.prepare_gpu_pending_for(request, 1, 1)
            .unwrap()
            .is_none()
    );
}

#[test]
fn collapsed_or_offscreen_card_never_captures_the_original_rectangle() {
    for (name, transform) in [
        ("offscreen", "translateX(-200px)"),
        ("singular", "scaleX(0)"),
    ] {
        let mut live = overlay(name, &format!("#overlay-card{{transform:{transform}}}"));
        assert!(live.render().unwrap().input_regions.is_empty(), "{name}");
    }
}

#[test]
fn hover_and_leave_replace_the_input_region_on_the_changed_frame() {
    let mut live = overlay("hover", "#overlay-card:hover{transform:translateX(30px)}");
    let request = LiveRenderRequest::new(400, 200, 120).unwrap();
    for (x, shift) in [(0.0, 0.0), (120.0, 30.0), (300.0, 0.0)] {
        if x != 0.0 {
            live.pointer_move(x, 100.0).unwrap();
        }
        let frame = live.render_pending_for(request, 1, 1).unwrap().unwrap();
        assert_eq!(frame.input_regions, [rect(shift, 0.0, 160.0, 140.0)]);
        assert!(live.render_pending_for(request, 1, 1).unwrap().is_none());
    }
}

#[test]
fn hoisted_card_uses_the_painted_offset_without_shadow_or_outline_inflation() {
    let mut live = overlay(
        "hoisted",
        "section{margin-left:60px;padding:10px}
         #overlay-card{position:relative;z-index:3;transform:translateX(30px);
                       outline:4px solid blue;box-shadow:10px 0px black}",
    );
    let frame = live.render().unwrap();
    let red = (0..frame.buffer_width)
        .filter(|x| {
            let offset = ((100 * frame.buffer_width + x) * 4) as usize;
            frame.premultiplied_rgba[offset..offset + 3] == [255, 0, 0]
        })
        .collect::<Vec<_>>();
    assert_eq!(red.len(), 160);
    assert_eq!(
        frame.input_regions,
        [rect(red[0] as f32, 10.0, 160.0, 140.0)]
    );
}

#[test]
fn viewport_scroll_moves_the_card_but_scrolling_its_own_contents_does_not() {
    let mut live = overlay(
        "scroll",
        "section{height:300px;padding-top:40px}
         #overlay-card{transform:translateX(60px);overflow:auto}
         #overlay-status{display:block;width:300px;height:300px}",
    );
    let card = live
        .document
        .query_selector("#overlay-card")
        .unwrap()
        .unwrap();
    assert!(live.document.scroll_viewport_by_has_changed(0.0, -25.0));
    assert!(
        live.document
            .scroll_node_by_has_changed(card, -10.0, -9.0, |_| {})
    );
    live.resolve();
    let frame = live.render().unwrap();
    assert_eq!(frame.input_regions, [rect(60.0, 15.0, 160.0, 140.0)]);
}

#[test]
fn rotation_reserves_one_enclosing_rectangle_without_pixel_holes() {
    let mut live = overlay(
        "rotation",
        "section{padding:50px}
         #overlay-card{width:100px;height:100px;transform:rotate(45deg)}",
    );
    let frame = live.render().unwrap();
    let [region] = frame.input_regions.as_slice() else {
        panic!("expected one rectangle")
    };
    let side = 100.0 * 2.0_f32.sqrt();
    assert!((region.x - (100.0 - side / 2.0)).abs() < 0.001);
    assert!((region.y - region.x).abs() < 0.001);
    assert!((region.width - side).abs() < 0.001);
    assert!((region.height - side).abs() < 0.001);
}
