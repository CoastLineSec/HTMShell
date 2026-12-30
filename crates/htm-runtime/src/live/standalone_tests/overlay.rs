use super::*;

fn entry(name: &str, css: &str) -> ValidatedManifest {
    prepare_html(
        name,
        &format!(
            r#"<!doctype html><html><head><style>
            html,body {{ margin:0 }}
            header {{ display:flex; gap:20px }}
            button {{ display:block; width:60px; height:30px; padding:0; border:0; flex:none }}
            #details {{ width:180px; height:120px; transform:translate(80px,40px) }}
            {css}
            </style></head><body>
            <header id="bar" data-htm-surface="panel">
              <button type="button" id="open" data-htm-element="action-button"
                data-htm-action="overlay.toggle" data-htm-target="details"><span>Open</span></button>
              <button type="button" id="other" data-htm-element="action-button"
                data-htm-action="overlay.toggle" data-htm-target="details">Other</button>
              <button type="button" id="inactive" data-htm-element="action-button"
                data-htm-action="overlay.toggle" data-htm-target="details" disabled>Off</button>
            </header>
            <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
              <button type="button" id="dismiss" data-htm-element="action-button"
                data-htm-action="overlay.close"><span>Close</span></button>
              <div id="cover"></div>
              {CLOCK}
            </aside>
            </body></html>"#
        ),
    )
}

fn overlay(entry: &ValidatedManifest) -> LiveDocument {
    LiveDocument::load_surface_snapshot(
        Arc::clone(entry.snapshot()),
        entry.surface("details").unwrap(),
        LiveDocumentKind::TransientOverlay,
        400,
        200,
    )
    .unwrap()
}

fn click(doc: &mut LiveDocument, x: f64, y: f64) -> Option<LiveAction> {
    doc.pointer_move(x, y).unwrap();
    doc.pointer_primary(true).unwrap();
    doc.pointer_primary(false).unwrap();
    doc.take_action()
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> LogicalRect {
    LogicalRect {
        x,
        y,
        width,
        height,
    }
}

// Three distinct bindings of the same action. Only the widget has a media rule.
// Hide an ancestor of the third button: a cached child layout is not eligibility.
fn responsive_entry(name: &str) -> ValidatedManifest {
    prepare_html(
        name,
        r#"<!doctype html><head>
      <style>body { margin:0 } header, aside { position:relative; height:40px }</style>
      <template data-htm-component="control-strip">
        <htm-input name="press" type="action-reference" required></htm-input>
        <style>
          button { position:absolute; top:4px; width:96px; height:32px;
                   margin:0; padding:0; border:0; background:#102030 }
          .first { left:8px } .second { left:128px } .third { left:248px }
          button:hover { background:#208040 }
          button:active { background:#804020 }
          button:focus { background:#204080 }
          @media (max-width:480px) {
            button { width:48px }
            .first { left:128px } .second { left:8px }
            .optional { display:none }
          }
        </style>
        <button type="button" class="first" data-htm-element="action-button" data-htm-action="input:press">A</button>
        <button type="button" class="second" data-htm-element="action-button" data-htm-action="input:press">B</button>
        <div class="optional">
          <button type="button" class="third" data-htm-element="action-button" data-htm-action="input:press">C</button>
        </div>
      </template>
    </head><body>
      <header id="bar" data-htm-surface="panel">
        <htm-action name="go" source="overlay.toggle" target="details"></htm-action>
        <htm-use component="control-strip" input-press="action:go"></htm-use>
      </header>
      <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
        <htm-action name="go" source="overlay.close"></htm-action>
        <htm-use component="control-strip" input-press="action:go"></htm-use>
      </aside>
    </body>"#,
    )
}

fn assert_button_fill(doc: &mut LiveDocument, x: usize, rgb: [u8; 3]) {
    let frame = doc.render().unwrap();
    let offset = (10 * frame.buffer_width as usize + x) * 4;
    assert_eq!(&frame.premultiplied_rgba[offset..offset + 3], &rgb);
}

#[test]
fn scoped_breakpoint_rehits_a_stationary_pointer_after_controls_swap() {
    let mut panel = instantiate(
        &responsive_entry("responsive-hover"),
        LiveDocumentKind::Panel,
    )
    .unwrap();
    // Only one motion event. At x=32 first B, then A, then B should be hovered.
    panel.pointer_move(32., 20.).unwrap();
    for (width, hovered) in [(480, ".second"), (481, ".first"), (479, ".second")] {
        panel.set_viewport(width, 40).unwrap();
        let slot = panel.document.query_selector(hovered).unwrap().unwrap();
        assert!(panel.document.get_node(slot).unwrap().is_hovered());
        assert_button_fill(&mut panel, 16, [32, 128, 64]);
        assert_button_fill(&mut panel, 136, [16, 32, 48]);
        assert_eq!(panel.take_routed_action(), None);
    }
    let resolves = panel.measurements().resolve_count;
    assert!(!panel.set_viewport(479, 40).unwrap());
    assert_eq!(panel.measurements().resolve_count, resolves);
}

#[test]
fn scoped_breakpoint_updates_panel_hits_and_retires_ineligible_press() {
    let mut panel = instantiate(
        &responsive_entry("responsive-panel"),
        LiveDocumentKind::Panel,
    )
    .unwrap();
    let activate = |doc: &mut LiveDocument, x| {
        doc.pointer_move(x, 20.).unwrap();
        doc.pointer_primary(true).unwrap();
        doc.pointer_primary(false).unwrap();
        doc.take_routed_action()
    };
    let regions = |doc: &mut LiveDocument| {
        let mut regions = doc.render().unwrap().input_regions;
        regions.sort_by(|a, b| a.x.total_cmp(&b.x));
        regions
    };
    let compact = [rect(8., 4., 48., 32.), rect(128., 4., 48., 32.)];
    assert_eq!(regions(&mut panel), compact);
    let first = activate(&mut panel, 152.).unwrap();
    let second = activate(&mut panel, 32.).unwrap();
    assert_ne!(first, second);
    assert_eq!(activate(&mut panel, 72.), None);
    panel.set_viewport(481, 40).unwrap();
    assert_eq!(
        regions(&mut panel),
        [
            rect(8., 4., 96., 32.),
            rect(128., 4., 96., 32.),
            rect(248., 4., 96., 32.)
        ]
    );
    assert_eq!(activate(&mut panel, 152.), Some(second.clone()));
    assert_eq!(activate(&mut panel, 72.), Some(first.clone()));
    assert_button_fill(&mut panel, 16, [32, 128, 64]);

    // The press on A must not transfer to B at A's former location.
    panel.pointer_move(32., 20.).unwrap();
    assert!(panel.pointer_primary(true).unwrap());
    assert_button_fill(&mut panel, 16, [128, 64, 32]);
    panel.set_viewport(479, 40).unwrap();
    panel.pointer_primary(false).unwrap();
    assert_eq!(panel.take_routed_action(), None);
    assert_eq!(regions(&mut panel), compact);
    assert_eq!(activate(&mut panel, 32.), Some(second));
    assert_eq!(activate(&mut panel, 152.), Some(first));
    assert_eq!(activate(&mut panel, 72.), None);

    panel.set_viewport(481, 40).unwrap();
    let third = activate(&mut panel, 296.).unwrap();
    assert!(panel.pointer_primary(true).unwrap());
    panel.set_viewport(480, 40).unwrap();
    assert!(panel.pressed_action.is_none());
    assert_eq!(regions(&mut panel), compact);
    panel.set_viewport(481, 40).unwrap();
    panel.pointer_primary(false).unwrap();
    assert_eq!(panel.take_routed_action(), None);
    assert_eq!(activate(&mut panel, 296.), Some(third));
    panel.set_viewport(480, 40).unwrap();
    assert_eq!(activate(&mut panel, 296.), None);
}

#[test]
fn scoped_breakpoint_preserves_moved_focus_and_clears_hidden_focus() {
    let mut card = overlay(&responsive_entry("responsive-focus"));
    let enter = |doc: &mut LiveDocument| {
        doc.keyboard_activate().unwrap();
        doc.take_routed_action()
    };
    assert!(card.keyboard_traverse(false).unwrap());
    let first = enter(&mut card).unwrap();
    assert_button_fill(&mut card, 136, [32, 64, 128]);
    card.set_viewport(481, 200).unwrap();
    assert_button_fill(&mut card, 16, [32, 64, 128]);
    assert_eq!(enter(&mut card), Some(first.clone()));
    assert!(card.keyboard_traverse(true).unwrap());
    let third = enter(&mut card).unwrap();
    assert_ne!(first, third);
    assert_button_fill(&mut card, 256, [32, 64, 128]);

    card.set_viewport(480, 200).unwrap();
    assert!(card.keyboard_focus.is_none());
    assert_eq!(enter(&mut card), None);
    assert!(card.keyboard_traverse(true).unwrap());
    let second = enter(&mut card).unwrap();
    assert_ne!(second, first);
    assert_ne!(second, third);
    assert!(card.keyboard_traverse(false).unwrap());
    assert_eq!(enter(&mut card), Some(first));

    card.set_viewport(481, 200).unwrap();
    assert!(card.keyboard_traverse(true).unwrap());
    assert_eq!(enter(&mut card), Some(third));
}

#[test]
fn opener_masks_are_separate_logical_boxes_and_clicks_require_the_same_button() {
    let entry = entry("button-masks", "");
    let mut panel = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
    panel.validate_standalone_input().unwrap();
    let request = LiveRenderRequest::new(480, 40, 150).unwrap();
    let frame = panel.render_for(request).unwrap();
    assert_eq!(frame.buffer_width, 600);
    let mut regions = frame.input_regions;
    regions.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert_eq!(
        regions,
        [rect(0.0, 0.0, 60.0, 30.0), rect(80.0, 0.0, 60.0, 30.0)]
    );
    for x in [60.0, 70.0, 140.0, 190.0] {
        assert_eq!(click(&mut panel, x, 15.0), None);
    }
    for x in [30.0, 59.5, 110.0] {
        assert_eq!(click(&mut panel, x, 15.0), Some(LiveAction::ToggleOverlay));
    }
    panel.pointer_move(30.0, 15.0).unwrap();
    panel.pointer_primary(true).unwrap();
    panel.pointer_move(110.0, 15.0).unwrap();
    panel.pointer_primary(false).unwrap();
    assert_eq!(panel.take_action(), None);
    assert!(!panel.keyboard_traverse(false).unwrap());
    panel.pointer_primary(true).unwrap();
    panel.pointer_leave();
    assert_eq!(panel.pointer_position(), None);
    assert!(!panel.pointer_primary(false).unwrap());
    assert_eq!(panel.take_action(), None);
}

#[test]
fn opener_masks_follow_overflow_visibility_transform_and_resize() {
    let entry = entry(
        "clipped-openers",
        "header{width:100px;overflow:hidden;border:2px solid red}
         #open{pointer-events:none} #other{transform:translateX(-10px)}",
    );
    let mut panel = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
    assert_eq!(
        panel.render().unwrap().input_regions,
        [rect(72.0, 2.0, 30.0, 30.0)]
    );
    assert_eq!(
        click(&mut panel, 90.0, 15.0),
        Some(LiveAction::ToggleOverlay)
    );
    assert_eq!(click(&mut panel, 103.0, 15.0), None);
    panel.set_viewport(90, 40).unwrap();
    assert_eq!(
        panel.render().unwrap().input_regions,
        [rect(72.0, 2.0, 18.0, 30.0)]
    );
}

#[test]
fn nonrectangular_opener_masks_are_rejected_before_presentation() {
    for (name, css) in [
        ("opener-rotate", "header{transform:rotate(3deg)}"),
        ("opener-clip", "#open{clip-path:circle(10px)}"),
    ] {
        let entry = entry(name, css);
        let panel = instantiate(&entry, LiveDocumentKind::Panel).unwrap();
        let error = panel.validate_standalone_input().unwrap_err().to_string();
        assert!(error.contains("rectangular input region"), "{error}");
    }
}

#[test]
fn overlay_root_is_the_card_for_pointer_focus_and_retained_clock_updates() {
    let entry = entry("standalone-card", "");
    let mut card = overlay(&entry);
    card.validate_standalone_input().unwrap();
    assert_eq!(
        card.render().unwrap().input_regions,
        [rect(80.0, 40.0, 180.0, 120.0)]
    );
    assert_eq!(click(&mut card, 30.0, 15.0), None);
    assert_eq!(click(&mut card, 200.0, 120.0), None);
    assert_eq!(
        click(&mut card, 110.0, 55.0),
        Some(LiveAction::CloseOverlay)
    );
    card.pointer_leave();
    assert!(card.keyboard_traverse(true).unwrap());
    card.keyboard_activate().unwrap();
    assert_eq!(card.take_action(), Some(LiveAction::CloseOverlay));
    assert!(card.keyboard_blur());
    let clock = card.element_identity("local-time").unwrap();
    card.apply_clock_output(&clock, "17:08", "2026-12-24T17:08:00+00:00", true)
        .unwrap();
    assert_eq!(card.element_text("local-time").unwrap(), "17:08");
    card.keyboard_activate().unwrap();
    assert_eq!(card.take_action(), None);
    card.validate_standalone_input().unwrap();
}

#[test]
fn reject_unreachable_close_after_layout_including_resize() {
    for (name, css) in [
        ("outside-card", "#dismiss{transform:translateX(200px)}"),
        (
            "covered-close",
            "#cover{position:absolute;top:0;left:0;width:90px;height:40px;background:red}",
        ),
        ("collapsed-card", "#details{height:0}"),
        ("hidden-close", "#dismiss{visibility:hidden}"),
        ("transparent-close", "#dismiss{opacity:0}"),
        ("filtered-close", "#dismiss{filter:opacity(0)}"),
        ("no-pointer", "#dismiss{pointer-events:none}"),
    ] {
        let mut card = overlay(&entry(name, css));
        let err = card.validate_standalone_input().unwrap_err().to_string();
        assert!(err.contains("reachable overlay.close"), "{name}: {err}");
        assert!(card.render().is_err());
    }
    let mut card = overlay(&entry("resize-card", ""));
    card.validate_standalone_input().unwrap();
    card.set_viewport(60, 100).unwrap();
    assert!(card.validate_standalone_input().is_err());
    card.set_viewport(400, 200).unwrap();
    card.validate_standalone_input().unwrap();
}

#[test]
fn zero_filter_opacity_on_a_group_cannot_hide_the_only_raised_close() {
    for (name, opacity, visible) in [
        ("filtered-parent-zero", "0%", false),
        ("filtered-parent-visible", "50%", true),
    ] {
        let source = format!(
            r#"<!doctype html><html><head><style>
            html,body {{ margin:0 }}
            aside {{ width:160px;height:80px }}
            div {{ position:relative;width:80px;height:60px;filter:brightness(.5) opacity({opacity}) }}
            #dismiss {{ position:absolute;top:8px;left:8px;z-index:1;width:48px;height:32px }}
            </style></head><body>
            <header id="bar" data-htm-surface="panel">
              <button type="button" id="open" data-htm-element="action-button"
                data-htm-action="overlay.toggle" data-htm-target="details">Open</button>
            </header>
            <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
              <div><button type="button" id="dismiss" data-htm-element="action-button"
                data-htm-action="overlay.close">Close</button></div>
            </aside></body></html>"#
        );
        let mut card = overlay(&prepare_html(name, &source));
        assert_eq!(card.validate_standalone_input().is_ok(), visible);
        assert_eq!(click(&mut card, 32.0, 24.0).is_some(), visible);
        card.pointer_leave();
        assert_eq!(card.keyboard_traverse(true).unwrap(), visible);
        card.keyboard_activate().unwrap();
        assert_eq!(card.take_action().is_some(), visible);
    }
}

#[test]
fn release_outside_card_cancels_even_over_an_overflowing_close_button() {
    let mut card = overlay(&entry(
        "overflowing-close",
        "#dismiss{transform:translateX(150px)}",
    ));
    card.validate_standalone_input().unwrap();
    card.pointer_move(245.0, 55.0).unwrap();
    assert!(card.pointer_primary(true).unwrap());
    card.pointer_move(265.0, 55.0).unwrap();
    card.pointer_primary(false).unwrap();
    assert_eq!(card.take_action(), None);
    assert_eq!(
        click(&mut card, 245.0, 55.0),
        Some(LiveAction::CloseOverlay)
    );
}

#[test]
fn focus_skips_inert_disabled_and_static_content_without_reusing_old_press() {
    let entry = prepare_html(
        "standalone-traversal",
        r#"<!doctype html><html><head><style>
        html,body { margin:0 } button { display:block; width:80px; height:24px; border:0; padding:0; }
        </style></head><body>
        <header id="bar" data-htm-surface="panel">
            <button type="button" id="open" data-htm-element="action-button"
                data-htm-action="overlay.toggle" data-htm-target="details">Open</button>
        </header>
        <aside id="details" data-htm-surface="overlay" data-htm-keyboard-interactivity="on-demand">
            <div inert><button type="button" id="inert" data-htm-element="action-button"
                data-htm-action="overlay.close">Inert</button></div>
            <button type="button" id="disabled" disabled data-htm-element="action-button"
                data-htm-action="overlay.close">Disabled</button>
            <button type="button" id="first" data-htm-element="action-button"
                data-htm-action="overlay.close">First</button>
            <span id="overlay-action">Static</span>
            <button type="button" id="last" data-htm-element="action-button"
                data-htm-action="overlay.close">Last</button>
        </aside>
        </body></html>"#,
    );
    let mut card = overlay(&entry);
    card.validate_standalone_input().unwrap();
    assert_eq!(click(&mut card, 35.0, 12.0), None);
    assert_eq!(click(&mut card, 35.0, 36.0), None);
    for (reverse, id) in [
        (false, "first"),
        (false, "last"),
        (false, "first"),
        (true, "last"),
    ] {
        assert!(card.keyboard_traverse(reverse).unwrap());
        assert_eq!(card.keyboard_focus, card.builtins.indexed_node(id));
    }
    card.pointer_move(35.0, 60.0).unwrap();
    assert!(card.pointer_primary(true).unwrap());
    assert_eq!(card.keyboard_focus, None);
    let mut replacement = overlay(&entry);
    replacement.pointer_move(35.0, 60.0).unwrap();
    assert!(!replacement.pointer_primary(false).unwrap());
    assert!(!replacement.keyboard_activate().unwrap());
    assert_eq!(replacement.take_action(), None);
}

#[test]
fn linked_details_matches_embedded_pixels_hit_targets_and_idle_updates() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let entries = ["single-file", "modular"].map(|directory| {
        ValidatedManifest::load_html(examples.join(directory).join("details.html")).unwrap()
    });
    for (id, kind, button, action) in [
        (
            "bar",
            LiveDocumentKind::Panel,
            "open-details",
            LiveAction::ToggleOverlay,
        ),
        (
            "details",
            LiveDocumentKind::TransientOverlay,
            "close-details",
            LiveAction::CloseOverlay,
        ),
    ] {
        let height = entries[0]
            .surface(id)
            .unwrap()
            .panel()
            .map_or(480, |p| p.thickness);
        let request = LiveRenderRequest::new(960, height, 150).unwrap();
        let mut docs = entries.each_ref().map(|entry| {
            let live = LiveDocument::load_surface_snapshot(
                Arc::clone(entry.snapshot()),
                entry.surface(id).unwrap(),
                kind,
                960,
                height,
            )
            .unwrap();
            let clock = live.clock_declarations().remove(0);
            (live, clock)
        });
        for time in ["10:22:30", "10:22:31"] {
            let [inline, linked] = docs.each_mut().map(|(live, clock)| {
                live.apply_clock_output(&clock.id, time, &format!("2026-12-25T{time}Z"), true)
                    .unwrap();
                let frame = live.render_pending_for(request, 1, 1).unwrap().unwrap();
                assert!(live.render_pending_for(request, 1, 1).unwrap().is_none());
                frame
            });
            assert_eq!(linked.input_regions, inline.input_regions);
            assert_eq!(linked.damage_estimate, inline.damage_estimate);
            assert!(
                linked.premultiplied_rgba == inline.premultiplied_rgba,
                "{id}: {time}"
            );
        }
        let bounds = docs[0].0.element_bounds(button).unwrap();
        let linked = &mut docs[1].0;
        assert_eq!(linked.element_bounds(button).unwrap(), bounds);
        assert_eq!(
            click(
                linked,
                f64::from(bounds.x + bounds.width / 2.0),
                f64::from(bounds.y + bounds.height / 2.0)
            ),
            Some(action)
        );
    }
}

#[test]
fn aligned_clock_damage_covers_every_changed_seconds_pixel() {
    use crate::render::logical_damage_to_physical;

    let example = include_str!("../../../../../examples/single-file/details.html");
    for (alignment, scale) in [
        ("center", 120),
        ("center", 150),
        ("right", 120),
        ("right", 150),
    ] {
        let entry = prepare_html(
            "aligned-seconds",
            &example.replace("text-align: center", &format!("text-align: {alignment}")),
        );
        let mut live = LiveDocument::load_surface_snapshot(
            Arc::clone(entry.snapshot()),
            entry.surface("details").unwrap(),
            LiveDocumentKind::TransientOverlay,
            800,
            480,
        )
        .unwrap();
        let request = LiveRenderRequest::new(800, 480, scale).unwrap();
        let clock = live.clock_declarations().remove(0);
        let mut tick = |text: &str| {
            let datetime = format!("2026-12-26T{text}Z");
            live.apply_clock_output(&clock.id, text, &datetime, true)
                .unwrap();
            live.render_pending_for(request, 1, 1).unwrap().unwrap()
        };
        let before = tick("04:00:34");
        let after = tick("04:00:35");
        assert_eq!(live.element_text("details-time").unwrap(), "04:00:35");
        assert!(
            after.damage_estimate.width < 320.0,
            "a tick must not repaint the whole card"
        );
        let rects = logical_damage_to_physical(
            &DamageRegion::Rects(vec![after.damage_estimate]),
            request.logical_width,
            request.logical_height,
            request.buffer_width,
            request.buffer_height,
            request.scale_numerator,
            request.scale_denominator,
        );
        let mut changed = 0;
        let before = before.premultiplied_rgba.as_chunks::<4>().0;
        let after = after.premultiplied_rgba.as_chunks::<4>().0;
        for (i, (a, b)) in before.iter().zip(after).enumerate() {
            if a == b {
                continue;
            }
            changed += 1;
            let (x, y) = (
                i as u32 % request.buffer_width,
                i as u32 / request.buffer_width,
            );
            assert!(
                rects.iter().any(
                    |r| (r.x..r.x + r.width).contains(&x) && (r.y..r.y + r.height).contains(&y)
                ),
                "{alignment} at {scale}/120: changed pixel ({x},{y}) outside {rects:?}"
            );
        }
        assert!(changed > 0);
        assert!(live.render_pending_for(request, 1, 1).unwrap().is_none());
    }
}

#[test]
#[cfg(feature = "gpu-renderer")]
fn gpu_uses_the_same_card_and_opener_regions_as_cpu() {
    let entry = entry("gpu-standalone-card", "");
    for (mut live, width, height) in [
        (overlay(&entry), 400, 200),
        (
            instantiate(&entry, LiveDocumentKind::Panel).unwrap(),
            480,
            40,
        ),
    ] {
        let request = LiveRenderRequest::new(width, height, 150).unwrap();
        let cpu = live.render_for(request).unwrap();
        let plan = live
            .prepare_gpu_pending_for(request, 8, 1)
            .unwrap()
            .unwrap();
        assert_eq!(plan.input_regions, cpu.input_regions);
        live.accept_gpu_frame(plan);
    }
}
