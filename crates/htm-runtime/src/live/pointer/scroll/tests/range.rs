use super::{ACTION, LiveAction, LiveDocument, LiveRenderRequest, StateBindingKey, offset, panel};
use crate::{NumericValue, PipeWireAudioOperation, PipeWireAudioTarget, PipeWireControlIdentity};

const WRITABLE: StateBindingKey = StateBindingKey::PipeWireDefaultSinkCanSetVolume;

fn scrolled_range(name: &str) -> LiveDocument {
    let mut live = panel(
        name,
        "body { padding:10px 0 0 20px; background:#0b1020 }
         #box { transform-origin:20px 10px; transform:matrix(1.5,0,.5,2,10,0); background:#1d3557 }
         input { margin-left:10px; height:8px; color:#2dd4bf }
         button { margin-top:50px; background:#526487 }
         @media (max-width:190px) { #box { transform:scaleX(0) } }",
        &format!(
            "<div id='box'><div style='height:40px'></div>
             <input id='volume' type='range' min='0' max='1' step='0.01'
              data-htm-element='range-control' data-htm-bind='pipewire.default_sink.volume'
              data-htm-action='pipewire.audio.set_volume' data-htm-target='pipewire.default_sink'
              data-htm-enabled-bind='pipewire.default_sink.can_set_volume'>
             <div style='height:120px'></div></div>{ACTION}"
        ),
    );
    live.apply_bound_booleans(&[(WRITABLE, Some(true))])
        .unwrap();
    live.apply_bound_values(&[(
        StateBindingKey::PipeWireDefaultSinkVolume,
        NumericValue::Decimal(0.5),
    )])
    .unwrap();
    // With local scrolling, 30 CSS px displaces content by (15,60).
    // The 10px margin restores the original thumb and edge probes.
    live.pointer_move(112.0, 28.0).unwrap();
    assert!(live.pointer_scroll_vertical(30.0).unwrap());
    live
}

fn intent(live: &mut LiveDocument, value: f64) -> PipeWireControlIdentity {
    let Some(LiveAction::PipeWireAudio(request)) = live.take_action() else {
        panic!("missing range intent");
    };
    assert_eq!(request.target, PipeWireAudioTarget::DefaultSink);
    assert_eq!(request.operation, PipeWireAudioOperation::SetVolume);
    assert_eq!(request.volume.unwrap().get(), value);
    request.control
}

#[test]
fn deep_scroll_hits_the_thumb_and_drag_inverts_the_current_content_transform() {
    // (x,y) in #box -> (20 + 1.5x + .5(y - 10), 2y - 60) after scrolling.
    // Thumb (50,44) paints at (112,28). The viewport itself did not move.
    for scale in [120, 150, 180, 240] {
        let mut live = scrolled_range("range-drag");
        let request = LiveRenderRequest::new(200, 150, scale).unwrap();
        let check_thumb = |live: &mut LiveDocument, x: f64| {
            let frame = live.render_pending_for(request, 45, 1).unwrap().unwrap();
            // Inside the thumb but above the track; skew moves this row 1px left.
            let px = |v: f64| (v * f64::from(scale) / 120.0) as u32;
            let i = ((px(24.0) * frame.buffer_width + px(x - 1.0)) * 4) as usize;
            assert_eq!(&frame.premultiplied_rgba[i..i + 4], &[45, 212, 191, 255]);
        };
        check_thumb(&mut live, 112.0);
        assert!(live.pointer_primary(true).unwrap());
        let control = intent(&mut live, 0.5);
        assert!(!live.pointer_scroll_vertical(10.0).unwrap());
        assert_eq!(offset(&live, "#box"), 30.0);

        // Below the viewport at y=140, content y=100; x=177.5 maps to local 75.
        live.pointer_move(177.5, 140.0).unwrap();
        assert_eq!(intent(&mut live, 0.75), control);
        check_thumb(&mut live, 149.5);
        for (x, value) in [(5.0, 0.0), (195.0, 1.0)] {
            live.pointer_move(x, 28.0).unwrap();
            assert_eq!(intent(&mut live, value), control);
        }
        assert!(live.pointer_primary(false).unwrap());
        assert_eq!(live.take_action(), None);

        // At y=28 the clip ends at x=172, before the 100% thumb (x=181).
        // Capture may clamp there, but a new gesture cannot start there.
        live.pointer_move(181.0, 28.0).unwrap();
        assert!(!live.pointer_primary(true).unwrap());
        assert_eq!(live.take_action(), None);
    }
}

#[test]
fn deep_scroll_drag_rejects_singular_motion_and_cannot_revive_after_disable() {
    let mut live = scrolled_range("range-singular");
    assert!(live.pointer_primary(true).unwrap());
    let control = intent(&mut live, 0.5);
    live.set_viewport(180, 150).unwrap();
    live.pointer_move(12.0, 28.0).unwrap();
    assert!(live.pointer_primary(false).unwrap());
    assert_eq!(live.take_action(), None);
    assert!(!live.pointer_primary(true).unwrap());

    live.set_viewport(200, 150).unwrap();
    live.pointer_move(112.0, 28.0).unwrap();
    assert!(live.pointer_primary(true).unwrap());
    for enabled in [false, true] {
        live.apply_bound_booleans(&[(WRITABLE, Some(enabled))])
            .unwrap();
    }
    live.pointer_move(149.5, 28.0).unwrap();
    assert!(!live.pointer_primary(false).unwrap());
    assert_eq!(live.take_action(), None);
    assert!(live.pointer_primary(true).unwrap());
    assert_eq!(intent(&mut live, 0.75), control);
}
