use crate::{LiveAction, LiveDocument, LiveDocumentKind, LiveRenderRequest, StateBindingKey};

mod range;

const ACTION: &str = "<button id='overlay-toggle' data-htm-element='action-button' data-htm-action='overlay.toggle'></button>";

fn panel(name: &str, css: &str, content: &str) -> LiveDocument {
    let root = std::env::temp_dir().join(format!("htmshell-wheel-{name}-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(
        root.join("panel.html"),
        format!(
            "<!doctype html><style>
            html,body,button,input {{ margin:0;padding:0;border:0 }}
            #box {{ width:100px;height:60px;overflow:auto }}
            button,input {{ display:block;width:100px;height:40px }}
            {css}
        </style><body id='panel-root'>{content}</body>"
        ),
    )
    .unwrap();
    let live =
        LiveDocument::load_surface_document(&root, "panel.html", LiveDocumentKind::Panel, 200, 150)
            .unwrap();
    std::fs::remove_file(root.join("panel.html")).unwrap();
    std::fs::remove_dir(root).unwrap();
    live
}

fn slot(live: &LiveDocument, selector: &str) -> blitz_dom::NodeId {
    live.document.query_selector(selector).unwrap().unwrap()
}

fn offset(live: &LiveDocument, selector: &str) -> f64 {
    live.document
        .get_node(slot(live, selector))
        .unwrap()
        .scroll_offset()
        .y
}

fn scroll_panel() -> LiveDocument {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scroll");
    LiveDocument::load_surface_document(root, "panel.html", LiveDocumentKind::Panel, 200, 150)
        .unwrap()
}

#[test]
fn newly_visible_action_rehits_under_stationary_pointer_and_returns_to_idle() {
    let mut live = scroll_panel();
    let request = LiveRenderRequest::new(200, 150, 150).unwrap();
    let pixel = |frame: &crate::LiveFrame| {
        let i = ((50 * frame.buffer_width + 50) * 4) as usize;
        <[u8; 4]>::try_from(&frame.premultiplied_rgba[i..i + 4]).unwrap()
    };
    assert!(!live.pointer_scroll_vertical(120.0).unwrap());
    live.pointer_move(40.0, 40.0).unwrap();
    assert!(!live.pointer_primary(true).unwrap());
    assert_eq!(
        pixel(&live.render_pending_for(request, 41, 1).unwrap().unwrap()),
        [255, 0, 0, 255]
    );
    assert!(live.pointer_scroll_vertical(f64::MAX).unwrap());
    let frame = live.render_pending_for(request, 41, 1).unwrap().unwrap();
    assert_eq!(pixel(&frame), [0, 255, 0, 255]);
    assert!(frame.damage_estimate.y <= 40.0);
    assert!(frame.damage_estimate.y + frame.damage_estimate.height >= 40.0);
    assert!(!live.pointer_scroll_vertical(1.0).unwrap());
    assert!(live.render_pending_for(request, 41, 1).unwrap().is_none());
    assert!(live.pointer_primary(true).unwrap());
    assert!(!live.pointer_scroll_vertical(-300.0).unwrap());
    assert!(live.pointer_primary(false).unwrap());
    assert_eq!(live.take_action(), Some(LiveAction::ToggleOverlay));
    assert_eq!(live.take_action(), None);
    assert!(live.pointer_scroll_vertical(-f64::MAX).unwrap());
    assert!(!live.pointer_primary(true).unwrap());
    assert!(live.scrolled_nodes.is_empty());
}

#[test]
fn deep_scroll_keeps_the_container_clip_and_damage_at_the_viewport() {
    let mut live = panel(
        "deep",
        "#panel-root{width:100px;height:60px;overflow:auto}
         section{height:180px}#one{height:60px;background:red}#two{height:60px;background:blue}",
        &format!("<section></section><div id='one'></div><div id='two'></div>{ACTION}"),
    );
    let request = LiveRenderRequest::new(200, 150, 120).unwrap();
    live.pointer_move(30.0, 30.0).unwrap();
    let initial = live.render_pending_for(request, 42, 1).unwrap().unwrap();
    let scroller = slot(&live, "#panel-root");
    for (delta, color) in [(180.0, [255, 0, 0, 255]), (60.0, [0, 0, 255, 255])] {
        assert!(live.pointer_scroll_vertical(delta).unwrap());
        let frame = live.render_pending_for(request, 42, 1).unwrap().unwrap();
        let i = ((30 * frame.buffer_width + 30) * 4) as usize;
        assert_eq!(&frame.premultiplied_rgba[i..i + 4], &color);
        assert_eq!(frame.input_regions, initial.input_regions);
        assert!(frame.damage_estimate.y <= 30.0);
        assert!(frame.damage_estimate.y + frame.damage_estimate.height >= 30.0);
        let scene = live.render_session.current_scene().unwrap();
        let view = scene
            .nodes
            .iter()
            .find(|node| node.id.dom.is_some_and(|id| id.slot == scroller))
            .unwrap();
        assert_eq!(view.bounds.clip, initial.input_regions[0]);
    }
}

#[test]
fn inline_content_moves_once_by_the_logical_delta() {
    let mut live = panel(
        "inline",
        "#box{height:40px;font:16px/20px sans-serif;color:red;background:black}",
        &format!("<div id='box'>A<br><span style='color:lime'>B</span><br>C<br>D</div>{ACTION}"),
    );
    live.pointer_move(60.0, 10.0).unwrap();
    let request = LiveRenderRequest::new(200, 150, 120).unwrap();
    let initial = live.render_pending_for(request, 43, 1).unwrap().unwrap();
    let row = 20 * initial.buffer_width as usize * 4;
    let second = &initial.premultiplied_rgba[row..row * 2];
    assert!(second.as_chunks::<4>().0.iter().any(|p| p[1] > 128));
    assert!(live.pointer_scroll_vertical(20.0).unwrap());
    assert_eq!(offset(&live, "#box"), 20.0);
    let shifted = live.render_pending_for(request, 43, 1).unwrap().unwrap();
    assert!(second == &shifted.premultiplied_rgba[..row]);
}

#[cfg(feature = "gpu-renderer")]
#[test]
fn gpu_preparation_damages_the_scrolled_view_once_per_batch() {
    let mut live = scroll_panel();
    let request = LiveRenderRequest::new(200, 150, 150).unwrap();
    live.pointer_move(40.0, 40.0).unwrap();
    let first = live
        .prepare_gpu_pending_for(request, 44, 1)
        .unwrap()
        .unwrap();
    let first_revision = first.scene_revision();
    let input = first.input_regions.clone();
    live.accept_gpu_frame(first);
    assert!(live.pointer_scroll_vertical(180.0).unwrap());
    assert!(live.pointer_scroll_vertical(180.0).unwrap());
    let next = live
        .prepare_gpu_pending_for(request, 44, 1)
        .unwrap()
        .unwrap();
    assert_eq!(next.prior_scene_revision(), Some(first_revision));
    assert_eq!(next.input_regions, input);
    assert_eq!(next.interactive_region.as_ref().unwrap().y, 20.0);
    assert!(next.damage_estimate.y <= 40.0);
    assert!(next.damage_estimate.y + next.damage_estimate.height >= 40.0);
    live.accept_gpu_frame(next);
    assert!(!live.pointer_scroll_vertical(1.0).unwrap());
    assert!(
        live.prepare_gpu_pending_for(request, 44, 1)
            .unwrap()
            .is_none()
    );
}

#[test]
fn deepest_scrollable_box_owns_the_axis_even_at_a_boundary() {
    let mut live = panel(
        "nested",
        "#inner{width:50px;height:40px;overflow-y:scroll}section{height:100px}",
        &format!(
            "<div id='box'><div id='inner'><section></section></div><section></section></div>{ACTION}"
        ),
    );
    live.pointer_move(20.0, 20.0).unwrap();
    assert!(live.pointer_scroll_vertical(0.25).unwrap());
    assert_eq!(offset(&live, "#inner"), 0.25);
    assert!(live.pointer_scroll_vertical(200.0).unwrap());
    assert_eq!(offset(&live, "#inner"), 60.0);
    assert!(!live.pointer_scroll_vertical(5.0).unwrap());
    assert_eq!(offset(&live, "#box"), 0.0);
    live.pointer_move(80.0, 20.0).unwrap();
    assert!(live.pointer_scroll_vertical(10.0).unwrap());
    assert_eq!(offset(&live, "#box"), 10.0);
    live.pointer_leave();
    assert!(!live.pointer_scroll_vertical(10.0).unwrap());
    assert_eq!(offset(&live, "#box"), 10.0);
}

#[test]
fn non_scrollable_hidden_or_missed_boxes_do_not_move() {
    for (name, css, x) in [
        ("hidden", "#box{overflow:hidden}", 30.0),
        ("short", "#box{height:120px}", 30.0),
        ("outside", "", 101.0),
        ("clipped", "#box{clip-path:inset(0 60px 0 0)}", 70.0),
        ("transparent", "#box{pointer-events:none}", 30.0),
    ] {
        let mut live = panel(
            name,
            css,
            &format!("<div id='box'><section style='height:100px'></section></div>{ACTION}"),
        );
        live.pointer_move(x, 30.0).unwrap();
        assert!(live.pointer_scroll_vertical(f64::NAN).is_err());
        assert!(live.pointer_scroll_vertical(f64::INFINITY).is_err());
        assert!(!live.pointer_scroll_vertical(0.0).unwrap());
        assert!(!live.pointer_scroll_vertical(40.0).unwrap(), "{name}");
        assert_eq!(offset(&live, "#box"), 0.0);
    }
}

#[test]
fn translated_scroll_is_document_local_and_clamps_on_resize() {
    let make = |name| {
        panel(
            name,
            "#box{height:40vh;width:60px;transform:translateX(110px)}",
            &format!("<div id='box'><section style='height:140px'></section></div>{ACTION}"),
        )
    };
    let mut first = make("local-first");
    let second = make("local-second");
    first.pointer_move(20.0, 20.0).unwrap();
    assert!(!first.pointer_scroll_vertical(50.0).unwrap());
    first.pointer_move(140.0, 20.0).unwrap();
    assert!(first.pointer_scroll_vertical(100.0).unwrap());
    assert_eq!(offset(&first, "#box"), 80.0);
    assert_eq!(offset(&second, "#box"), 0.0);
    first.set_viewport(200, 400).unwrap();
    assert_eq!(offset(&first, "#box"), 0.0);
    assert!(first.scrolled_nodes.is_empty());
}

#[test]
fn shrink_clamps_after_removal_and_forgets_retired_scrollers() {
    let mut live = panel(
        "remove",
        "section{height:100px}",
        &format!("<div id='box'><section></section><section></section></div>{ACTION}"),
    );
    live.pointer_move(20.0, 20.0).unwrap();
    live.pointer_scroll_vertical(200.0).unwrap();
    assert_eq!(offset(&live, "#box"), 140.0);
    live.pointer_leave();
    let remove = |live: &mut LiveDocument, selector| {
        let id = slot(live, selector);
        let key = live
            .identities
            .identity_for_slot(&live.document, id)
            .unwrap();
        let slots = live.identities.subtree_slots(&live.document, key).unwrap();
        live.document.mutate().remove_and_drop_node(id).unwrap();
        live.identities
            .retire_removed(&live.document, &slots)
            .unwrap();
        live.resolve();
    };
    remove(&mut live, "section");
    assert_eq!(offset(&live, "#box"), 40.0);
    assert_eq!(live.scrolled_nodes.len(), 1);
    remove(&mut live, "#box");
    assert!(live.scrolled_nodes.is_empty());
}

#[test]
fn wheel_never_sets_volume_or_interrupts_a_captured_range() {
    let mut live = panel("range", "section{height:100px}",
        &format!("<div id='box'><input id='volume' type='range' data-htm-element='range-control'
            data-htm-bind='pipewire.default_sink.volume' data-htm-action='pipewire.audio.set_volume'
            data-htm-target='pipewire.default_sink' data-htm-enabled-bind='pipewire.default_sink.can_set_volume'
            min='0' max='1' step='0.01'><section></section></div>{ACTION}"));
    live.apply_bound_booleans(&[(StateBindingKey::PipeWireDefaultSinkCanSetVolume, Some(true))])
        .unwrap();
    live.pointer_move(20.0, 20.0).unwrap();
    assert!(live.pointer_scroll_vertical(5.0).unwrap());
    assert_eq!(live.take_action(), None);
    assert!(live.pointer_primary(true).unwrap());
    assert!(matches!(
        live.take_action(),
        Some(LiveAction::PipeWireAudio(_))
    ));
    assert!(!live.pointer_scroll_vertical(25.0).unwrap());
    assert_eq!(offset(&live, "#box"), 5.0);
    assert_eq!(live.take_action(), None);
    assert!(live.pointer_primary(false).unwrap());
}
