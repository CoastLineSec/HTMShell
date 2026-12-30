use super::*;

pub(crate) const SHORT: &str = "Headphones";
pub(crate) const LONG: &str = "Studio reference speakers — digital output";
const LONGER: &str = "Studio reference speakers — digital output A";
const SAME_PREFIX: &str = "Studio reference speakers — digital output B";
const HTML: &str = r#"<!doctype html><html><head><style>
    body { margin:0 }
    header { display:flex; gap:8px; height:40px; background:#112233 }
    button { display:block; flex:none; margin:0; border:0; padding:0 8px;
        box-sizing:border-box; width:160px; height:40px; text-align:left;
        background:#212121; color:white; font:16px/24px sans-serif }
    .label { display:block; white-space:nowrap; overflow:hidden; text-overflow:ellipsis }
    @media (min-width:1500px) { #open { width:640px } }
    #details { width:250px; height:120px }
    #inactive { visibility:hidden }
    </style></head><body>
    <header id="bar" data-htm-surface="panel">
      <button type="button" id="open" data-htm-element="action-button"
        data-htm-action="overlay.toggle" data-htm-target="details"><span class="label"><span
        id="title" data-htm-element="state-text" data-htm-bind="pipewire.default_sink.description"></span></span></button>
      <button type="button" id="other" data-htm-element="action-button"
        data-htm-action="overlay.toggle" data-htm-target="details">Other</button>
      <button type="button" id="off" disabled data-htm-element="action-button"
        data-htm-action="overlay.toggle" data-htm-target="details">Disabled</button>
      <button type="button" id="inactive" data-htm-element="action-button"
        data-htm-action="overlay.toggle" data-htm-target="details">Hidden</button>
    </header>
    <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
      <button type="button" id="dismiss" data-htm-element="action-button"
        data-htm-action="overlay.close"><span class="label">Close this information card</span></button>
    </aside>
    </body></html>"#;

fn panel(entry: &ValidatedManifest, width: u32) -> LiveDocument {
    LiveDocument::load_surface_snapshot(
        Arc::clone(entry.snapshot()),
        entry.surface("bar").unwrap(),
        LiveDocumentKind::Panel,
        width,
        40,
    )
    .unwrap()
}

pub(crate) fn description(doc: &mut LiveDocument, value: &str) {
    doc.apply_provider_batch(ProviderUpdateBatch {
        text: &[(
            StateBindingKey::PipeWireDefaultSinkDescription,
            value.into(),
        )],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(doc.element_text("title").unwrap(), value);
}

fn marker_x(doc: &LiveDocument) -> Option<f64> {
    let slot = doc.document.query_selector(".label").unwrap().unwrap();
    let node = doc.document.get_node(slot).unwrap();
    let layout = node.element_data()?.inline_layout_data.as_deref()?;
    let overflow = layout.text_overflow.as_ref()?;
    let cut = overflow.resolve(&layout.layout, overflow.lines.first()?, 0.)?;
    let offset = (cut.marker_x + overflow.marker.full_width() / 2.) / layout.layout.scale();
    Some(f64::from(node.absolute_position(offset, 0.).x))
}

pub(crate) const CLIP: &str = "#open:not(:hover) .label { text-overflow:clip }";

pub(crate) fn overflow_panel(name: &str, rule: &str) -> LiveDocument {
    let html = HTML.replace("</style>", &format!("{rule}</style>"));
    panel(&prepare_html(name, &html), 1280)
}

#[test]
fn changing_only_the_clipping_blocks_overflow_repaints_nested_text() {
    let mut live = overflow_panel("overflow-css", CLIP);
    description(&mut live, LONG);
    let request = LiveRenderRequest::new(1280, 40, 180).unwrap();
    let frame = |doc: &mut LiveDocument| doc.render_pending_for(request, 1, 1).unwrap().unwrap();
    let initial = frame(&mut live);
    assert!(marker_x(&live).is_none());
    live.pointer_move(32., 20.).unwrap();
    let marked = frame(&mut live);
    assert!(marker_x(&live).is_some());
    assert!(initial.premultiplied_rgba != marked.premultiplied_rgba);
    assert_eq!(initial.input_regions, marked.input_regions);
    live.pointer_move(164., 20.).unwrap();
    assert!(initial.premultiplied_rgba == frame(&mut live).premultiplied_rgba);
    assert!(live.render_pending_for(request, 1, 1).unwrap().is_none());
}

#[test]
fn descriptions_reveal_the_current_hidden_suffix_on_each_output() {
    let entry = prepare_html("overflow-dynamic", HTML);
    let mut narrow = panel(&entry, 1280);
    let mut wide = panel(&entry, 1600);
    let identity = narrow.document_identity();
    let mut prefixes = None;
    for value in [SHORT, LONG, LONGER, SAME_PREFIX, SHORT, "—", LONG] {
        let mut images = Vec::new();
        for (doc, width, scale, owner) in [(&mut narrow, 1280, 150, 1), (&mut wide, 1600, 150, 2)] {
            description(doc, value);
            let request = LiveRenderRequest::new(width, 40, scale).unwrap();
            let frame = doc.render_pending_for(request, owner, 1).unwrap().unwrap();
            let mut fresh = panel(&entry, width);
            description(&mut fresh, value);
            let reference = fresh.render_for(request).unwrap();
            assert!(
                frame.premultiplied_rgba == reference.premultiplied_rgba,
                "{value}"
            );
            assert_eq!(frame.input_regions, reference.input_regions);
            assert_eq!(
                marker_x(doc).is_some(),
                width == 1280 && !matches!(value, SHORT | "—")
            );
            assert!(doc.render_pending_for(request, owner, 1).unwrap().is_none());
            images.push(frame.premultiplied_rgba);
        }
        if value == LONGER {
            prefixes = Some(images);
        } else if value == SAME_PREFIX {
            let prior = prefixes.take().unwrap();
            assert!(prior[0] == images[0]);
            assert!(prior[1] != images[1]);
            narrow.set_viewport(1600, 40).unwrap();
            let request = LiveRenderRequest::new(1600, 40, 150).unwrap();
            let expanded = narrow.render_pending_for(request, 1, 1).unwrap().unwrap();
            assert!(marker_x(&narrow).is_none());
            assert!(expanded.premultiplied_rgba == images[1]);
            narrow.set_viewport(1280, 40).unwrap();
        }
    }
    assert_eq!(narrow.document_identity(), identity);
    assert_eq!(narrow.snapshot().unwrap().document_parse_count, 1);
}

#[test]
fn marker_and_changing_label_preserve_the_authorized_button() {
    let entry = prepare_html("overflow-buttons", HTML);
    let mut doc = panel(&entry, 1280);
    description(&mut doc, LONG);
    let marker = marker_x(&doc).unwrap();
    assert!((100.0..152.0).contains(&marker));
    for (x, active) in [
        (12., true),
        (marker, true),
        (156., true),
        (164., false),
        (177., true),
        (354., false),
        (530., false),
    ] {
        doc.pointer_move(x, 20.).unwrap();
        doc.pointer_primary(true).unwrap();
        doc.pointer_primary(false).unwrap();
        assert_eq!(
            doc.take_action(),
            active.then_some(LiveAction::ToggleOverlay),
            "x={x}"
        );
        assert_eq!(doc.take_action(), None);
    }
    doc.pointer_move(marker, 20.).unwrap();
    for value in [SHORT, LONG, SAME_PREFIX] {
        doc.pointer_primary(true).unwrap();
        description(&mut doc, value);
        doc.pointer_primary(false).unwrap();
        assert_eq!(doc.take_action(), Some(LiveAction::ToggleOverlay));
    }
    // Same grant, distinct control identities. The underlying text extends
    // beyond the clip but cannot steal a neighboring button's pointer.
    doc.pointer_primary(true).unwrap();
    doc.pointer_move(177., 20.).unwrap();
    doc.pointer_primary(false).unwrap();
    assert_eq!(doc.take_action(), None);
    for (width, selector) in [(1600, "#open"), (1280, "#other")] {
        doc.set_viewport(width, 40).unwrap();
        let slot = doc.document.query_selector(selector).unwrap().unwrap();
        assert!(doc.document.get_node(slot).unwrap().is_hovered());
    }

    let mut card = LiveDocument::load_surface_snapshot(
        Arc::clone(entry.snapshot()),
        entry.surface("details").unwrap(),
        LiveDocumentKind::TransientOverlay,
        400,
        200,
    )
    .unwrap();
    card.validate_standalone_input().unwrap();
    card.pointer_move(marker_x(&card).unwrap(), 20.).unwrap();
    card.pointer_primary(true).unwrap();
    card.pointer_primary(false).unwrap();
    assert_eq!(card.take_action(), Some(LiveAction::CloseOverlay));
    assert!(card.keyboard_traverse(false).unwrap());
    card.keyboard_activate().unwrap();
    assert_eq!(card.take_action(), Some(LiveAction::CloseOverlay));
}

#[test]
fn text_overflow_cannot_hide_an_atomic_close_inside_a_reachable_clip() {
    // The button still has 28 px inside the clip. The marker omits the
    // *whole* inline box; it must not authorize an invisible click or Close.
    let entry = prepare_html(
        "overflow-atomic",
        r#"<!doctype html><head><style>
      body {margin:0} aside {width:220px;height:100px}
      .line {width:100px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis}
      @media (min-width:420px) { .line {width:150px} }
      .line > * {display:inline-block;vertical-align:top;height:32px;width:72px}
      #close {border:0;margin:0;padding:0;width:56px;background:red}
      </style></head><body>
      <header id="bar" data-htm-surface="panel">
        <button type="button" id="open" data-htm-element="action-button"
          data-htm-action="overlay.toggle" data-htm-target="details">Details</button>
      </header>
      <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
        <div class="line"><span>Label</span><button type="button" id="close" data-htm-element="action-button"
          data-htm-action="overlay.close">Close</button></div>
      </aside></body>"#,
    );
    let mut card = LiveDocument::load_surface_snapshot(
        Arc::clone(entry.snapshot()),
        entry.surface("details").unwrap(),
        LiveDocumentKind::TransientOverlay,
        440,
        200,
    )
    .unwrap();
    card.validate_standalone_input().unwrap();
    card.pointer_move(84., 16.).unwrap();
    card.pointer_primary(true).unwrap();
    card.set_viewport(400, 200).unwrap();
    assert!(card.validate_standalone_input().is_err());
    card.set_viewport(440, 200).unwrap();
    card.pointer_primary(false).unwrap();
    assert_eq!(card.take_action(), None);
    assert!(card.keyboard_traverse(false).unwrap());
    let close = card.builtins.indexed_node("close").unwrap();
    assert_eq!(card.keyboard_focus, Some(close));
    assert_eq!(card.document.get_focussed_node_id(), Some(close.slot));
    card.set_viewport(400, 200).unwrap();
    assert!(card.keyboard_focus.is_none());
    // Blitz reports the root as the default target after blur.
    assert_eq!(
        card.document.get_focussed_node_id(),
        card.document.try_root_element().map(|root| root.id)
    );
    card.pointer_primary(true).unwrap();
    card.pointer_primary(false).unwrap();
    card.keyboard_traverse(false).unwrap();
    card.keyboard_activate().unwrap();
    assert_eq!(card.take_action(), None);
    card.set_viewport(440, 200).unwrap();
    card.keyboard_activate().unwrap();
    assert_eq!(card.take_action(), None);
    card.pointer_primary(true).unwrap();
    card.pointer_primary(false).unwrap();
    assert_eq!(card.take_action(), Some(LiveAction::CloseOverlay));
}

#[test]
fn only_the_painted_part_of_a_clipped_opener_can_claim_panel_input() {
    let entry = prepare_html(
        "overflow-opener",
        r#"<!doctype html><style>
        body {margin:0} header {height:40px}
        .line {width:100px;white-space:nowrap;overflow:hidden}
        @media (max-width:420px) {.line {text-overflow:ellipsis}}
        .line > * {display:inline-block;vertical-align:top;height:32px;width:72px}
        #open {border:0;margin:0;padding:0;width:56px;background:red}
        aside {width:160px;height:80px}
        </style><header id="bar" data-htm-surface="panel">
        <div class="line"><span>Label</span><button id="open" type="button"
        data-htm-element="action-button" data-htm-action="overlay.toggle"
        data-htm-target="details">Details</button></div></header>
        <aside id="details" data-htm-surface="overlay"><button id="close" type="button"
        data-htm-element="action-button" data-htm-action="overlay.close">Close</button></aside>"#,
    );
    let mut doc = panel(&entry, 421);
    doc.reconcile_reading_input().unwrap();
    let regions = doc.render().unwrap().input_regions;
    assert_eq!(regions.len(), 1);
    assert_eq!((regions[0].x, regions[0].width), (72., 28.));
    doc.pointer_move(101., 10.).unwrap();
    assert!(!doc.pointer_primary(true).unwrap());
    doc.pointer_move(80., 10.).unwrap();
    assert!(doc.pointer_primary(true).unwrap());
    doc.set_viewport(420, 40).unwrap();
    assert!(doc.validate_standalone_input().is_err());
    assert!(doc.reconcile_reading_input().is_err());
    assert!(doc.render().unwrap().input_regions.is_empty());
    doc.pointer_move(80., 10.).unwrap();
    assert!(!doc.pointer_primary(true).unwrap());
    doc.set_viewport(421, 40).unwrap();
    doc.reconcile_reading_input().unwrap();
    assert_eq!(doc.render().unwrap().input_regions, regions);
    doc.pointer_move(80., 10.).unwrap();
    doc.pointer_primary(false).unwrap();
    assert_eq!(doc.take_action(), None);
    doc.pointer_primary(true).unwrap();
    doc.pointer_primary(false).unwrap();
    assert_eq!(doc.take_action(), Some(LiveAction::ToggleOverlay));
}

#[test]
fn text_overflow_switch_on_an_atomic_only_registered_row_retires_hidden_hits() {
    let root = std::env::temp_dir().join(format!("htm-overflow-row-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let file = root.join("panel.html");
    std::fs::write(
        &file,
        r#"<!doctype html><style>
        html,body,button,section {margin:0;padding:0;border:0}
        section {width:100px; white-space:nowrap; overflow:hidden}
        section:hover {text-overflow:ellipsis}
        section > * {display:inline-block;vertical-align:top;height:32px;width:72px}
        #overlay-toggle {width:56px;background:red}
        </style><body id="panel-root">
        <section><span></span><button id="overlay-toggle" data-htm-element="action-button"
        data-htm-action="overlay.toggle"></button></section></body>"#,
    )
    .unwrap();
    let mut live =
        LiveDocument::load_surface_document(&root, "panel.html", LiveDocumentKind::Panel, 256, 40)
            .unwrap();
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(root).unwrap();
    let request = LiveRenderRequest::new(256, 40, 120).unwrap();
    let paints_button = |doc: &mut LiveDocument| {
        doc.render_pending_for(request, 1, 1)
            .unwrap()
            .unwrap()
            .premultiplied_rgba
            .as_chunks::<4>()
            .0
            .contains(&[255, 0, 0, 255])
    };
    assert!(paints_button(&mut live));
    live.pointer_move(84., 16.).unwrap();
    assert!(!paints_button(&mut live));
    assert!(!live.pointer_primary(true).unwrap());
    assert_eq!(live.take_routed_action(), None);
    live.pointer_move(160., 16.).unwrap();
    assert!(paints_button(&mut live));
}
