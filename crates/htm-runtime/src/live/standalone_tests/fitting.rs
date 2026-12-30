use super::*;

fn panel(name: &str, style: &str, content: &str) -> LiveDocument {
    let entry = prepare_html(
        name,
        &format!(
            r#"<!doctype html><style>
        body {{ margin:0 }}
        header {{ background:white; font:16px/20px "DejaVu Sans Mono", monospace }}
        #label {{ white-space:nowrap; overflow:hidden; text-overflow:ellipsis }}
        {style}
        </style><header data-htm-surface="panel" id="bar">{content}</header>"#
        ),
    );
    instantiate(&entry, LiveDocumentKind::Panel).unwrap()
}

fn node<'a>(doc: &'a LiveDocument, selector: &str) -> &'a blitz_dom::Node {
    let id = doc.document.query_selector(selector).unwrap().unwrap();
    doc.document.get_node(id).unwrap()
}

fn label(doc: &LiveDocument) -> &blitz_dom::node::TextLayout {
    node(doc, "#label")
        .element_data()
        .unwrap()
        .inline_layout_data
        .as_deref()
        .unwrap()
}

fn paint(doc: &mut LiveDocument, width: u32, scale: u32) -> LiveFrame {
    doc.set_viewport(width, 40).unwrap();
    doc.render_for(LiveRenderRequest::new(width, 40, scale).unwrap())
        .unwrap()
}

#[test]
fn shaped_marker_matches_explicit_glyph_without_mutating_text() {
    const SOURCE: &str = "WWWWWWWWWWWWWWWWWWWWWWWWWWWW";
    let html = format!(r#"<div id="label">{SOURCE}</div>"#);
    let mut doc = panel("marker", "#label { width:108px }", &html);
    let mut clipped = panel("clip", "#label {width:108px;text-overflow:clip}", &html);
    let layout = label(&doc);
    let overflow = layout.text_overflow.as_ref().unwrap();
    let cut = overflow
        .resolve(&layout.layout, &overflow.lines[0], 0.)
        .unwrap();
    let width = overflow.marker.full_width();
    assert!(width > 0. && cut.marker_x + width <= overflow.max_width);
    let marker = overflow.marker.get(0).unwrap().runs().next().unwrap();
    let glyph = marker.clusters().next().unwrap().glyphs().next().unwrap();
    assert_ne!(glyph.id, 0);
    assert_eq!(layout.text, SOURCE);
    assert_eq!(
        layout.layout.full_width(),
        label(&clipped).layout.full_width()
    );
    // An independent reference with U+2026 as regular content, at the
    // measured cluster boundary. Only this test constructs a shortened string.
    let run = layout.layout.get(0).unwrap().runs().next().unwrap();
    let mut pen = 0.;
    let count = run
        .clusters()
        .take_while(|c| {
            pen += c.advance();
            pen <= cut.cut_x
        })
        .count();
    assert!((1..SOURCE.len()).contains(&count));
    let mut explicit = panel(
        "reference",
        "#label {width:108px;text-overflow:clip}",
        &format!(r#"<div id="label">{}…</div>"#, &SOURCE[..count]),
    );
    for scale in [120, 150, 180, 240] {
        let actual = paint(&mut doc, 220, scale);
        let control = paint(&mut clipped, 220, scale);
        let expected = paint(&mut explicit, 220, scale);
        assert!(actual.premultiplied_rgba != control.premultiplied_rgba);
        assert!(
            actual.premultiplied_rgba == expected.premultiplied_rgba,
            "scale {scale}"
        );
    }
}

#[test]
fn wrap_mode_refreshes_without_changing_the_box_width() {
    let mut doc = panel(
        "responsive-wrap",
        "#label {width:96px} @media (min-width:400px) {#label { white-space:normal }}",
        r#"<div id="label">one two three four five</div>"#,
    );
    for width in [480, 320, 480, 320] {
        doc.set_viewport(width, 40).unwrap();
        assert_eq!(label(&doc).layout.len() == 1, width < 400, "width {width}");
        assert_eq!(label(&doc).text_overflow.is_some(), width < 400);
    }
}

#[test]
fn intrinsic_sizing_and_emergency_breaks_are_distinct() {
    let make = |css: &str| {
        panel(
            "word-breaking",
            css,
            r#"<div id="label">abcdefghijabcdefghij</div>"#,
        )
    };
    let anywhere = make("#label {width:min-content;white-space:normal;overflow-wrap:anywhere}");
    let break_word = make("#label {width:min-content;white-space:normal;overflow-wrap:break-word}");
    let max = make("#label {width:max-content;white-space:normal}");
    let width = |doc: &LiveDocument| node_bounds(node(doc, "#label")).width;
    assert!(width(&anywhere) < width(&max));
    assert_eq!(width(&break_word), width(&max));
    for property in [
        "overflow-wrap:anywhere",
        "overflow-wrap:break-word",
        "word-break:break-all",
    ] {
        let doc = make(&format!(
            "#label {{width:fit-content;max-width:64px;white-space:normal;{property}}}"
        ));
        assert!(width(&doc) <= 64.);
        assert!(label(&doc).layout.len() > 1, "{property}");
        assert!(label(&doc).text_overflow.is_none(), "{property}");
    }
}

#[test]
fn flex_and_grid_preserve_fixed_neighbors_at_each_scale() {
    for layout in [
        "header {display:flex} #label {flex:1;min-width:0} b {flex-shrink:0}",
        "header {display:grid;grid-template-columns:auto minmax(0,1fr) auto}",
    ] {
        let mut doc = panel(
            "tracks",
            &format!(
                "{layout} header {{gap:12px}} b {{width:50px}} #label {{padding:2px 5px;border:1px solid;letter-spacing:1px}}"
            ),
            r#"<b>Icon</b><div id="label">Monitor speakers / DisplayPort</div><b id="end">Mute</b>"#,
        );
        for scale in [120, 150, 180, 240] {
            for width in [640, 240, 640] {
                paint(&mut doc, width, scale);
                assert_eq!(node_bounds(node(&doc, "#end")).width, 50.);
                assert_eq!(node_bounds(node(&doc, "#end")).x, width as f32 - 50.);
                assert_eq!(label(&doc).text_overflow.is_some(), width == 240);
            }
        }
    }
}

#[test]
fn subpixel_boundary_uses_the_shaped_advance() {
    // 32 monospace glyphs: a multiple of a CSS pixel at this size when
    // advances are whole pixels, otherwise choose a representable width.
    let text = "W".repeat(32);
    let html = format!(r#"<div id="label">{text}</div>"#);
    let source = panel("measure", "", &html);
    let advance = label(&source).layout.full_width();
    for delta in [-0.25, 0.0, 0.25] {
        let mut doc = panel(
            "boundary",
            &format!("#label {{width:{}px;margin-left:0.5px}}", advance + delta),
            &html,
        );
        for scale in [120, 150, 180, 240] {
            paint(&mut doc, 480, scale);
            let tl = label(&doc);
            assert_eq!(
                tl.text_overflow.is_some(),
                delta < 0.,
                "{advance} {delta} at {scale} {:?}",
                node_bounds(node(&doc, "#label"))
            );
        }
    }
}

#[test]
fn inline_end_uses_block_direction_not_the_first_text_run() {
    for (direction, text) in [
        ("ltr", "אוזניות Bluetooth — very long name"),
        ("rtl", "USB Studio — مكبرات الصوت في الغرفة"),
    ] {
        for align in ["start", "end"] {
            let mut doc = panel(
                "inline-end",
                &format!(
                    r#"#label {{direction:{direction};text-align:{align};width:152px;font-family:"DejaVu Sans",sans-serif}}"#
                ),
                &format!(r#"<div id="label">{text}</div>"#),
            );
            for scale in [120, 150, 180, 240] {
                paint(&mut doc, 300, scale);
                let tl = label(&doc);
                let overflow = tl.text_overflow.as_ref().expect("inline-end overflow");
                let cut = overflow
                    .resolve(&tl.layout, &overflow.lines[0], 0.)
                    .unwrap();
                assert_eq!(cut.is_rtl, direction == "rtl");
                assert_eq!(cut.marker_x < overflow.max_width / 2., cut.is_rtl);
            }
        }
    }
}

#[test]
fn mixed_size_runs_use_the_blocks_marker_and_whole_clusters() {
    let mut saw_cut = false;
    for width in [46, 61, 76, 92, 110, 138] {
        let rule =
            format!(r#"#label {{width:{width}px;font:16px/28px "DejaVu Sans", sans-serif}}"#);
        let doc = panel(
            "clusters",
            &rule,
            r#"<div id="label"><span style="font-size:21px">office á é affinity file</span></div>"#,
        );
        let tl = label(&doc);
        let overflow = tl.text_overflow.as_ref().unwrap();
        let cut = overflow
            .resolve(&tl.layout, &overflow.lines[0], 0.)
            .unwrap();
        assert_eq!(
            overflow
                .marker
                .get(0)
                .unwrap()
                .runs()
                .next()
                .unwrap()
                .font_size(),
            16.
        );
        let mut pen = 0.;
        let mut boundary = false;
        for run in tl.layout.get(0).unwrap().runs() {
            for c in run.clusters() {
                if pen == cut.cut_x {
                    assert!(!c.is_ligature_continuation());
                    assert!(!tl.text[c.text_range()].starts_with('\u{301}'));
                    boundary = true;
                }
                pen += c.advance();
            }
        }
        assert!(boundary);
        saw_cut |= cut.cut_x > 0.;
    }
    assert!(saw_cut);
}

#[test]
fn clipping_and_actual_overflow_are_both_required() {
    let html = r#"<div id="label">Long application name</div>"#;
    for (css, marker) in [
        ("overflow:visible", false),
        ("overflow:hidden", true),
        ("overflow:clip", true),
        ("overflow:auto", true),
        ("white-space:normal;overflow-wrap:anywhere", false),
        ("text-overflow:clip", false),
        ("width:max-content", false),
    ] {
        let doc = panel(
            "preconditions",
            &format!("#label {{width:82px;{css}}}"),
            html,
        );
        assert_eq!(label(&doc).text_overflow.is_some(), marker, "{css}");
    }
}

#[test]
fn forwarded_native_text_fits_in_each_nested_component_box() {
    let entry = prepare_html(
        "nested-fit",
        r#"<!doctype html><head>
        <style>body {margin:0} .row { --width: 112px } .wide { --width: 456px }</style>
        <template data-htm-component="fitted-label">
          <htm-input name="device" type="state-reference" value-type="string" required></htm-input>
          <style>.title {display:block;width:var(--width);overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font:14px/18px sans-serif}</style>
          <span class="title" data-htm-element="state-text" data-htm-bind="input.device"></span>
        </template>
        <template data-htm-component="device-row">
          <htm-input name="label" type="state-reference" value-type="string" required></htm-input>
          <htm-use component="fitted-label" input-device="input:label"></htm-use>
        </template>
        </head><body><header data-htm-surface="panel" id="bar">
          <htm-state name="device" source="pipewire.default_sink.description"></htm-state>
          <section class="row"><htm-use component="device-row" input-label="state:device"></htm-use></section>
          <section class="wide"><htm-use component="device-row" input-label="state:device"></htm-use></section>
        </header></body>"#,
    );
    let mut doc = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
    for value in [
        "USB",
        "Studio reference speaker pair 301",
        "Studio reference speaker pair 302",
        "USB",
    ] {
        doc.apply_provider_batch(ProviderUpdateBatch {
            text: &[(
                StateBindingKey::PipeWireDefaultSinkDescription,
                value.into(),
            )],
            ..Default::default()
        })
        .unwrap();
        // A document selector cannot cross the two component scopes. Resolve
        // each instance through its actual native binding identity.
        let targets = doc.builtins.binding_targets(
            StateBindingKey::PipeWireDefaultSinkDescription,
            StateValueKind::Text,
        );
        assert_eq!(targets.len(), 2);
        let mut widths = Vec::new();
        for target in targets {
            let identity = doc.builtins.indexed_node(target).unwrap();
            let id = doc.identities.resolve(&doc.document, identity).unwrap();
            let element = doc.document.get_node(id).unwrap();
            let width = element.final_layout().size.width as u32;
            widths.push(width);
            let layout = element
                .element_data()
                .unwrap()
                .inline_layout_data
                .as_deref()
                .unwrap();
            assert_eq!(layout.text, value);
            assert_eq!(
                layout.text_overflow.is_some(),
                width == 112 && value != "USB"
            );
        }
        widths.sort_unstable();
        assert_eq!(widths, [112, 456]);
    }
}
