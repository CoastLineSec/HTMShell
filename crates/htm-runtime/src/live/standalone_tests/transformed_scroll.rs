use super::*;

const SCALES: [u32; 4] = [120, 150, 180, 240];
const CLOSE: &str = r#"<button id="exit" type="button" data-htm-element="action-button" data-htm-action="overlay.close"></button>"#;

fn card(name: &str, css: &str, body: &str) -> LiveDocument {
    let entry = prepare_html(
        name,
        &format!(
            r#"<!doctype html><style>
        html,body {{ margin:0; background:white }}
        aside {{ display:block; position:relative; width:256px; height:180px; background:white }}
        button {{ display:block; padding:0; border:0; margin:0; background:red; width:100px; height:8px }}
        #box {{ position:absolute; left:12px; top:10px; width:100px; height:70px; overflow:auto; transform-origin:0 0 }}
        #rescue {{ position:absolute; left:220px; top:120px; width:30px; height:20px }}
        .before {{ height:40px }} .after {{ height:180px }}
        {css}
        </style><body>
          <header id="bar" data-htm-surface="panel"><button id="open" type="button" data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="details">Details</button></header>
          <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">{body}</aside></body>"#
        ),
    );
    LiveDocument::load_surface_snapshot(
        Arc::clone(entry.snapshot()),
        entry.surface("details").unwrap(),
        LiveDocumentKind::TransientOverlay,
        256,
        180,
    )
    .unwrap()
}

fn click(doc: &mut LiveDocument, x: f64, y: f64) -> Option<LiveAction> {
    doc.pointer_move(x, y).unwrap();
    doc.pointer_primary(true).unwrap();
    doc.pointer_primary(false).unwrap();
    let result = doc.take_action();
    assert_eq!(doc.take_action(), None);
    result
}

fn frame(doc: &mut LiveDocument, n: u32) -> LiveFrame {
    doc.render_for(LiveRenderRequest::new(256, 180, n).unwrap())
        .unwrap()
}

fn pixel(frame: &LiveFrame, n: u32, x: f64, y: f64) -> [u8; 4] {
    let device = |v: f64| (v * f64::from(n) / 120.) as usize;
    let start = 4 * (device(y) * frame.buffer_width as usize + device(x));
    frame.premultiplied_rgba[start..start + 4]
        .try_into()
        .unwrap()
}

fn single_box(name: &str, css: &str, rescue: bool) -> LiveDocument {
    let second = if rescue {
        CLOSE.replace("exit", "rescue")
    } else {
        String::new()
    };
    card(
        name,
        css,
        &format!(
            r#"<div id="box"><div class="before"></div>{CLOSE}<div class="after"></div></div>{second}"#
        ),
    )
}

#[test]
fn painted_centers_survive_deep_scroll() {
    let mut misses = Vec::new();
    let mut samples = 0;
    for (transform, k, dy, offsets) in [
        ("none", 1., 0., &[0., 20., 40.][..]),
        ("translateY(4px)", 1., 4., &[0., 20., 40.]),
        ("scale(2)", 2., 0., &[0., 20., 40., 44., 50., 60., 80.]),
        ("scale(1.5)", 1.5, 0., &[0., 20., 40., 48., 60.]),
    ] {
        for n in [120, 150] {
            for &offset in offsets {
                let mut doc =
                    single_box("centers", &format!("#box {{transform:{transform}}}"), true);
                doc.pointer_move(40., 44.).unwrap();
                // Scroll is now local; keep the same physical displacement and target.
                if offset != 0. {
                    assert!(doc.pointer_scroll_vertical(offset / k).unwrap());
                }
                let y = 10. + dy + 44. * k - offset;
                assert_eq!(pixel(&frame(&mut doc, n), n, 40., y), [255, 0, 0, 255]);
                if click(&mut doc, 40., y) != Some(LiveAction::CloseOverlay) {
                    misses.push((transform, n, offset));
                }
                assert_eq!(click(&mut doc, 235., 130.), Some(LiveAction::CloseOverlay));
                samples += 1;
            }
        }
    }
    assert_eq!(samples, 36);
    assert!(misses.is_empty(), "{misses:?}");
}

#[test]
fn nested_scroll_preserves_sole_close_hover_and_keyboard() {
    let mut doc = card(
        "nested",
        "
        #box {top:0;transform-origin:0 10px;transform:scaleY(2)}
        #inner {height:48px;overflow:auto}
        button:hover {background:lime}
        button:active {background:blue}
    ",
        &format!(
            r#"<div id="box"><div style="height:20px"></div>
        <div id="inner"><div class="before"></div>{CLOSE}<div class="after"></div></div>
        <div class="after"></div></div>"#
        ),
    );
    doc.pointer_move(40., 8.).unwrap();
    assert!(doc.pointer_scroll_vertical(5.).unwrap());
    doc.pointer_move(40., 58.).unwrap();
    assert_eq!(
        pixel(&frame(&mut doc, 120), 120, 40., 108.),
        [255, 0, 0, 255]
    );
    assert!(doc.pointer_scroll_vertical(25.).unwrap());

    // Outer maps y -> 10 + 2*(y-10-5). The inner box starts at
    // y=20 on screen. The short button's center paints at 20+2*(44-25)
    // = 58. Its stationary coordinate is 19, with content coordinate 44.
    for n in SCALES {
        let f = frame(&mut doc, n);
        assert_eq!(pixel(&f, n, 40., 58.), [0, 255, 0, 255]);
        assert_eq!(pixel(&f, n, 40., 48.), [255; 4]);
        assert_eq!(pixel(&f, n, 40., 68.), [255; 4]);
    }
    doc.validate_standalone_input().unwrap();
    assert!(doc.pointer_primary(true).unwrap());
    assert_eq!(
        pixel(&frame(&mut doc, 150), 150, 40., 58.),
        [0, 0, 255, 255]
    );
    assert!(doc.pointer_primary(false).unwrap());
    assert_eq!(doc.take_action(), Some(LiveAction::CloseOverlay));
    doc.pointer_leave();
    assert!(doc.keyboard_traverse(false).unwrap());
    doc.keyboard_activate().unwrap();
    assert_eq!(doc.take_action(), Some(LiveAction::CloseOverlay));

    // Keep the mouse over the scrollport and move the entire Close out.
    doc.pointer_move(40., 58.).unwrap();
    assert!(doc.pointer_scroll_vertical(60.).unwrap());
    assert!(doc.validate_standalone_input().is_err());
    doc.keyboard_activate().unwrap();
    assert_eq!(doc.take_action(), None);
}

// Two distinct intents make interception observable even when no change of
// appearance is requested. No provider is installed or contacted.
fn layered_panel(name: &str, css: &str) -> LiveDocument {
    let root = std::env::temp_dir().join(format!("htm-scroll-{name}-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let file = root.join("panel.html");
    std::fs::write(&file,format!(r#"<!doctype html><style>
        html,body,button,section {{margin:0;padding:0;border:0}}
        #back {{position:absolute;z-index:1;inset:0;width:256px;height:180px;background:blue}}
        section {{position:absolute;z-index:2;left:40px;top:40px;width:80px;height:60px;overflow:auto;transform-origin:0 0}}
        #overlay-toggle {{display:block;width:200px;height:180px;background:red}}
        {css}
        </style><body id="panel-root">
        <button id="back" data-htm-element="action-button" data-htm-action="power_profile.set_balanced"></button>
        <section><button id="overlay-toggle" data-htm-element="action-button" data-htm-action="overlay.toggle"></button></section></body>"#)).unwrap();
    let live =
        LiveDocument::load_surface_document(&root, "panel.html", LiveDocumentKind::Panel, 256, 180)
            .unwrap();
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(root).unwrap();
    live
}

#[test]
fn scrolled_clip_rejects_both_sides_of_each_axis_without_swallowing_hits() {
    let mut wrong = vec![];
    // The oversized red control spans the stationary viewport and spills
    // beyond all four sides. Blue is an independent button behind it.
    for (name, css, left, top, right, bottom) in [
        ("wide", "scale(2,1.5)", 40., 40., 200., 130.),
        ("small", "scale(.75,.5)", 40., 40., 100., 70.),
        ("plain", "none", 40., 40., 120., 100.),
        (
            "offset",
            "translate(8px,4px) scale(1.5,2)",
            48.,
            44.,
            168.,
            164.,
        ),
    ] {
        let mut doc = layered_panel(name, &format!("section{{transform:{css}}}"));
        // No public horizontal wheel API: set the same offset read by
        // paint for the horizontal part of this two-axis geometry test.
        let slot = doc.document.query_selector("section").unwrap().unwrap();
        doc.pointer_move(70., 54.).unwrap();
        assert!(doc.pointer_scroll_vertical(24.5).unwrap(), "{name}");
        doc.document
            .get_node_mut(slot)
            .unwrap()
            .scroll_offset_mut()
            .x = 24.5;
        doc.resolve();
        let cx = (left + right) / 2.;
        let cy = (top + bottom) / 2.;
        for n in SCALES {
            let f = frame(&mut doc, n);
            for (x, y, inside) in [
                (left - 1., cy, false),
                (left + 1., cy, true),
                (right - 1., cy, true),
                (right + 1., cy, false),
                (cx, top - 1., false),
                (cx, top + 1., true),
                (cx, bottom - 1., true),
                (cx, bottom + 1., false),
            ] {
                let (rgba, action) = if inside {
                    ([255, 0, 0, 255], LiveAction::ToggleOverlay)
                } else {
                    ([0, 0, 255, 255], LiveAction::PowerProfileSetBalanced)
                };
                assert_eq!(pixel(&f, n, x, y), rgba, "{name} {n} {x},{y}");
                if click(&mut doc, x, y) != Some(action) {
                    wrong.push((name, n, x, y, inside));
                }
            }
        }
        doc.pointer_move(cx, cy).unwrap();
        assert!(doc.pointer_primary(true).unwrap());
        doc.pointer_move(10., 10.).unwrap();
        assert!(doc.pointer_primary(false).unwrap());
        assert_eq!(doc.take_action(), None);
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn clipped_overflow_cannot_steal_hover_or_press_even_at_zero_offset() {
    let mut doc = layered_panel(
        "partial",
        "
        section {height:50px; transform:scaleY(2)}
        #overlay-toggle {margin-top:46px; height:16px; margin-bottom:160px}
        #overlay-toggle:hover {background:lime}
        #back:active {background:yellow}
    ",
    );
    // The button paints y=132..164 before clipping; only y=132..140 survives.
    for attempt in 0..2 {
        doc.pointer_move(60., 148.).unwrap();
        assert_eq!(
            pixel(&frame(&mut doc, 120), 120, 60., 136.),
            [255, 0, 0, 255]
        );
        assert!(doc.pointer_primary(true).unwrap());
        assert_eq!(
            pixel(&frame(&mut doc, 120), 120, 60., 148.),
            [255, 255, 0, 255]
        );
        doc.pointer_primary(false).unwrap();
        assert_eq!(doc.take_action(), Some(LiveAction::PowerProfileSetBalanced));
        doc.pointer_move(60., 136.).unwrap();
        assert_eq!(
            pixel(&frame(&mut doc, 120), 120, 60., 136.),
            [0, 255, 0, 255]
        );
        assert_eq!(click(&mut doc, 60., 136.), Some(LiveAction::ToggleOverlay));
        if attempt == 0 {
            assert!(doc.pointer_scroll_vertical(10.).unwrap());
            assert!(doc.pointer_scroll_vertical(-10.).unwrap());
        }
    }
    // Scroll the button completely above the clip. The exposed blue
    // button, not the offscreen red one, owns a new press.
    assert!(doc.pointer_scroll_vertical(140.).unwrap());
    assert_eq!(
        pixel(&frame(&mut doc, 120), 120, 60., 12.),
        [0, 0, 255, 255]
    );
    assert_eq!(
        click(&mut doc, 60., 12.),
        Some(LiveAction::PowerProfileSetBalanced)
    );
    doc.pointer_leave();
    assert_eq!(doc.scroll_hover, None);
    assert_eq!(doc.scroll_active, None);
}

#[test]
fn non_axis_aligned_padded_rounded_clips_match_painted_samples() {
    for (name, css, rotate) in [
        (
            "quarter",
            "left:150px;top:20px;transform:rotate(90deg)",
            true,
        ),
        ("shear", "transform:skewX(45deg)", false),
    ] {
        let mut doc = layered_panel(
            name,
            &format!(
                "section{{width:72px;height:56px;padding:4px;border:4px solid blue;box-sizing:border-box;border-radius:20px;{css}}}"
            ),
        );
        // Both map a 72x56 border box. The stationary inner clip has
        // radius 16 centered at (20,20): (6,6) outside, (14,14) inside.
        let map = |x: f64, y: f64| {
            if rotate {
                (150. - y, 20. + x)
            } else {
                (40. + x + y, 40. + y)
            }
        };
        let (x, y) = map(36., 28.);
        doc.pointer_move(x, y).unwrap();
        assert!(doc.pointer_scroll_vertical(16.).unwrap());
        let slot = doc.document.query_selector("section").unwrap().unwrap();
        doc.document
            .get_node_mut(slot)
            .unwrap()
            .scroll_offset_mut()
            .x = if rotate { 0. } else { 16. };
        doc.resolve();
        for n in SCALES {
            let f = frame(&mut doc, n);
            for (u, v, visible) in [
                (6., 6., false),
                (14., 14., true),
                (36., 28., true),
                (70., 28., false),
                (36., 54., false),
            ] {
                let (x, y) = map(u, v);
                assert_eq!(
                    pixel(&f, n, x, y) == [255, 0, 0, 255],
                    visible,
                    "paint {name} {n} {x},{y}"
                );
                assert_eq!(
                    click(&mut doc, x, y) == Some(LiveAction::ToggleOverlay),
                    visible,
                    "hit {name} {n} {x},{y}"
                );
            }
        }
    }
}

#[test]
fn stationary_reflow_cannot_restore_a_cancelled_scrolled_press() {
    let mut doc = single_box(
        "reflow",
        "
        #box {transform:scale(2)}
        #exit:hover {background:lime}
        @media (max-width:240px) {#exit{display:none}}
    ",
        true,
    );
    doc.pointer_move(40., 48.).unwrap();
    assert!(doc.pointer_scroll_vertical(25.).unwrap());
    assert!(doc.pointer_primary(true).unwrap());
    assert!(doc.set_viewport(240, 180).unwrap());
    assert!(doc.pressed_action.is_none());
    assert!(doc.scroll_active.is_none());
    assert!(doc.set_viewport(256, 180).unwrap());
    let req = LiveRenderRequest::new(256, 180, 150).unwrap();
    let first = doc.render_pending_for(req, 1, 1).unwrap().unwrap();
    assert_eq!(pixel(&first, 150, 40., 48.), [0, 255, 0, 255]);
    assert!(!doc.pointer_primary(false).unwrap());
    assert_eq!(doc.take_action(), None);
    assert!(doc.render_pending_for(req, 1, 1).unwrap().is_none());
    assert_eq!(click(&mut doc, 40., 48.), Some(LiveAction::CloseOverlay));
}

fn check_button_frame(
    doc: &mut LiveDocument,
    [a, b]: [blitz_dom::NodeId; 2],
    x: f64,
    owner: blitz_dom::NodeId,
    active: bool,
    color: [u8; 4],
) {
    let width = if owner == a { 256 } else { 240 };
    let request = LiveRenderRequest::new(width, 180, 180).unwrap();
    let frame = doc.render_pending_for(request, 1, 1).unwrap().unwrap();
    assert_eq!(pixel(&frame, 180, x, 58.), color);
    assert_eq!(doc.pointer_position(), Some((x, 58.)));
    for slot in [a, b] {
        let node = doc.document.get_node(slot).unwrap();
        assert_eq!(node.is_hovered(), slot == owner);
        assert_eq!(node.is_active(), active && slot == owner);
    }
    assert_eq!(
        doc.pressed_action.as_ref().map(|p| p.node.slot),
        active.then_some(owner)
    );
    assert_eq!(doc.scroll_active, active.then_some(owner));
    assert_eq!(doc.take_routed_action(), None);
}

#[test]
fn clipping_a_held_button_cannot_transfer_or_restore_its_press() {
    for restore in [false, true] {
        let button = |id, label| {
            CLOSE
                .replace("exit", id)
                .replace("</button>", &format!("{label}</button>"))
        };
        let css = "
            aside {width:100%;background:#0b1524}
            button {font:14px sans-serif;background:#314a6a;color:white}
            #box {left:18px;top:16px;height:64px;width:170px;transform:scaleY(1.5);background:#213552}
            #exit {width:170px;height:24px;background:#4664dd}
            #exit:hover {background:#41e5c0;color:black}
            #exit:active {background:#ffbc51}
            #under {position:absolute;left:18px;top:40px;width:170px;height:36px;background:#725daa}
            #under:hover {background:#c6a1ff;color:black}
            #under:active {background:#ff8196}
            #rescue {left:172px;width:56px;height:32px}
            @media (max-width:240px) {#box {height:10px}}
        ";
        let body = format!(
            r#"{}<div id="box"><div class="before"></div>{}<div class="after"></div></div>{}"#,
            button("under", "B"),
            button("exit", "A"),
            button("rescue", "Exit")
        );
        let mut doc = card("held-clip", css, &body);
        let a = doc.document.query_selector("#exit").unwrap().unwrap();
        let b = doc.document.query_selector("#under").unwrap().unwrap();
        let request = |width| LiveRenderRequest::new(width, 180, 180).unwrap();
        // A and B both paint at y=40..76 after scrolling (16 + 1.5*(40 - 24)).
        // Narrowing changes only the stationary clip bottom from 112 to 31.
        doc.pointer_move(38., 58.).unwrap();
        assert!(doc.pointer_scroll_vertical(24.).unwrap());
        check_button_frame(&mut doc, [a, b], 38., a, false, [65, 229, 192, 255]);
        assert!(doc.pointer_primary(true).unwrap());
        assert!(!doc.pointer_scroll_vertical(12.).unwrap());
        check_button_frame(&mut doc, [a, b], 38., a, true, [255, 188, 81, 255]);
        doc.set_viewport(240, 180).unwrap();
        check_button_frame(&mut doc, [a, b], 38., b, false, [198, 161, 255, 255]);
        if restore {
            doc.set_viewport(256, 180).unwrap();
            check_button_frame(&mut doc, [a, b], 38., a, false, [65, 229, 192, 255]);
        }
        assert!(!doc.pointer_primary(false).unwrap());
        assert_eq!(doc.take_routed_action(), None);
        let width = if restore { 256 } else { 240 };
        assert!(
            doc.render_pending_for(request(width), 1, 1)
                .unwrap()
                .is_none()
        );

        let expect_route = |doc: &mut LiveDocument, id: &str| {
            assert!(doc.pointer_primary(false).unwrap());
            let Some(LiveAction::StandaloneOverlay {
                control,
                target: None,
            }) = doc.take_routed_action()
            else {
                panic!("missing Close for {id}")
            };
            assert_eq!(control.html_id, id);
            assert!(doc.authorizes_overlay_control(&control, None));
            assert_eq!(doc.take_routed_action(), None);
        };
        assert!(doc.pointer_primary(true).unwrap());
        if restore {
            check_button_frame(&mut doc, [a, b], 38., a, true, [255, 188, 81, 255]);
            expect_route(&mut doc, "exit");
        } else {
            check_button_frame(&mut doc, [a, b], 38., b, true, [255, 129, 150, 255]);
            expect_route(&mut doc, "under");
        }
        doc.pointer_move(200., 136.).unwrap();
        assert!(doc.pointer_primary(true).unwrap());
        expect_route(&mut doc, "rescue");
    }
}

#[test]
fn registered_button_loses_its_press_when_the_scrollport_clips_it() {
    // Required-control panels do not use standalone route validation.
    // Use distinct intents and inspect them locally, without a provider.
    for restore in [false, true] {
        let mut doc = layered_panel(
            "held-panel",
            "
            section {height:64px; top:16px; transform:scaleY(1.5)}
            #overlay-toggle {margin-top:40px;height:24px}
            section::after {display:block;content:'';height:180px}
            #overlay-toggle:hover {background:lime}
            #overlay-toggle:active {background:yellow}
            #back:hover {background:cyan}
            #back:active {background:magenta}
            @media (max-width:240px) {section {height:10px}}
            ",
        );
        let a = doc
            .document
            .query_selector("#overlay-toggle")
            .unwrap()
            .unwrap();
        let b = doc.document.query_selector("#back").unwrap().unwrap();
        doc.pointer_move(58., 88.).unwrap();
        assert!(doc.pointer_scroll_vertical(24.).unwrap());
        doc.pointer_move(58., 58.).unwrap();
        assert!(doc.pointer_primary(true).unwrap());
        check_button_frame(&mut doc, [a, b], 58., a, true, [255, 255, 0, 255]);
        doc.set_viewport(240, 180).unwrap();
        check_button_frame(&mut doc, [a, b], 58., b, false, [0, 255, 255, 255]);
        if restore {
            doc.set_viewport(256, 180).unwrap();
            check_button_frame(&mut doc, [a, b], 58., a, false, [0, 255, 0, 255]);
        }
        assert!(!doc.pointer_primary(false).unwrap());
        assert_eq!(doc.take_routed_action(), None);
        assert!(doc.pointer_primary(true).unwrap());
        let expected = if restore {
            check_button_frame(&mut doc, [a, b], 58., a, true, [255, 255, 0, 255]);
            LiveAction::ToggleOverlay
        } else {
            check_button_frame(&mut doc, [a, b], 58., b, true, [255, 0, 255, 255]);
            LiveAction::PowerProfileSetBalanced
        };
        assert!(doc.pointer_primary(false).unwrap());
        assert_eq!(doc.take_routed_action(), Some(expected));
        assert_eq!(doc.take_routed_action(), None);
    }
}
