use super::*;

fn subject_html(left: i32, top: i32, outer_filter: &str, child_filter: Option<&str>) -> String {
    let content = match child_filter {
        Some(filter) => {
            format!("<div style=\"width:16px;height:16px;background:red;filter:{filter}\"></div>")
        }
        None => String::new(),
    };
    let background = if child_filter.is_some() {
        "transparent"
    } else {
        "red"
    };
    format!(
        "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}#subject{{position:absolute;left:{left}px;top:{top}px;width:16px;height:16px;background:{background};filter:{outer_filter}}}</style></head><body><div id=\"subject\">{content}</div></body></html>"
    )
}

fn assert_translated_crop(
    actual: &CpuFrame,
    control: &CpuFrame,
    numerator: u32,
    delta_x: i32,
    delta_y: i32,
) {
    let actual_width = (64 * numerator / 120) as usize;
    let control_width = (128 * numerator / 120) as usize;
    let delta_x = delta_x * numerator as i32 / 120;
    let delta_y = delta_y * numerator as i32 / 120;
    let mut contributing_pixels = 0;
    for y in 0..actual_width {
        for x in 0..actual_width {
            let control_x = x as i32 + delta_x;
            let control_y = y as i32 + delta_y;
            let expected = if (0..control_width as i32).contains(&control_x)
                && (0..control_width as i32).contains(&control_y)
            {
                pixel(
                    control,
                    control_width,
                    control_x as usize,
                    control_y as usize,
                )
            } else {
                [0; 4]
            };
            assert_eq!(
                pixel(actual, actual_width, x, y),
                expected,
                "translation crop at ({x},{y}), scale={numerator}/120, delta=({delta_x},{delta_y})"
            );
            contributing_pixels += usize::from(expected[3] != 0);
        }
    }
    assert!(contributing_pixels > 0, "the control must spill into view");
}

fn render_subject_scaled(html: &str, logical: u32, numerator: u32) -> CpuFrame {
    let physical = logical * numerator / 120;
    render_html_scaled(html, logical, logical, physical, physical, numerator, 120)
}

#[test]
fn partly_offscreen_blur_matches_in_bounds_source_at_all_viewport_edges() {
    for numerator in [120, 150, 180] {
        let control =
            render_subject_scaled(&subject_html(48, 48, "blur(4px)", None), 128, numerator);
        for (left, top) in [(-8, 24), (56, 24), (24, -8), (24, 56)] {
            let actual =
                render_subject_scaled(&subject_html(left, top, "blur(4px)", None), 64, numerator);
            assert_translated_crop(&actual, &control, numerator, 48 - left, 48 - top);
        }
    }
}

#[test]
fn wholly_offscreen_blur_spills_into_view_at_all_viewport_edges() {
    for numerator in [120, 150, 180] {
        let control =
            render_subject_scaled(&subject_html(48, 48, "blur(8px)", None), 128, numerator);
        for (left, top) in [(-24, 24), (72, 24), (24, -24), (24, 72)] {
            let actual =
                render_subject_scaled(&subject_html(left, top, "blur(8px)", None), 64, numerator);
            assert_translated_crop(&actual, &control, numerator, 48 - left, 48 - top);
        }
    }
}

#[test]
fn ancestor_overflow_clip_applies_after_complete_blurred_source() {
    for numerator in [120, 150, 180] {
        let html = |overflow| {
            format!(
                "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}#clip{{position:absolute;left:16px;top:16px;width:16px;height:16px;overflow:{overflow}}}#subject{{position:absolute;left:-8px;top:4px;width:20px;height:16px;background:red;filter:blur(4px)}}</style></head><body><div id=\"clip\"><div id=\"subject\"></div></div></body></html>"
            )
        };
        let clipped = render_subject_scaled(&html("hidden"), 64, numerator);
        let control = render_subject_scaled(&html("visible"), 64, numerator);
        let width = (64 * numerator / 120) as usize;
        let start = (16 * numerator / 120) as usize;
        let end = (32 * numerator / 120) as usize;
        let mut contributing_pixels = 0;
        for y in 0..width {
            for x in 0..width {
                let expected = if (start..end).contains(&x) && (start..end).contains(&y) {
                    let value = pixel(&control, width, x, y);
                    contributing_pixels += usize::from(value[3] != 0);
                    value
                } else {
                    [0; 4]
                };
                assert_eq!(
                    pixel(&clipped, width, x, y),
                    expected,
                    "ancestor external clip at ({x},{y}), scale={numerator}/120"
                );
            }
        }
        assert!(contributing_pixels > 0);
    }
}

#[test]
fn nested_offscreen_child_effects_feed_ancestor_spatial_filters() {
    for (left, outer_filter) in [(-40, "drop-shadow(48px 0 0 blue)"), (-24, "blur(8px)")] {
        for numerator in [120, 150, 180] {
            let actual = render_subject_scaled(
                &subject_html(left, 24, outer_filter, Some("blur(2px)")),
                64,
                numerator,
            );
            let control = render_subject_scaled(
                &subject_html(48, 48, outer_filter, Some("blur(2px)")),
                128,
                numerator,
            );
            assert_translated_crop(&actual, &control, numerator, 48 - left, 24);
            if outer_filter.starts_with("drop-shadow") {
                let width = (64 * numerator / 120) as usize;
                let shadow = pixel(
                    &actual,
                    width,
                    (16 * numerator / 120) as usize,
                    (32 * numerator / 120) as usize,
                );
                assert_eq!(shadow[0], 0);
                assert!(shadow[2] > 0 && shadow[3] > 0);
            }
        }
    }
}

#[test]
fn offscreen_blur_matches_control_before_own_and_ancestor_scale() {
    let html = |left, top, ancestor| {
        let subject = "width:16px;height:16px;background:red;filter:blur(4px)";
        let transform = "transform:scale(2);transform-origin:0 0";
        let body = if ancestor {
            format!(
                "<div style=\"position:absolute;left:{left}px;top:{top}px;width:16px;height:16px;{transform}\"><div style=\"{subject}\"></div></div>"
            )
        } else {
            format!(
                "<div style=\"position:absolute;left:{left}px;top:{top}px;{subject};{transform}\"></div>"
            )
        };
        format!(
            "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}</style></head><body>{body}</body></html>"
        )
    };
    for ancestor in [false, true] {
        for numerator in [120, 150, 180] {
            let control = render_subject_scaled(&html(48, 48, ancestor), 128, numerator);
            for left in [-16, -40] {
                let actual = render_subject_scaled(&html(left, 16, ancestor), 64, numerator);
                assert_translated_crop(&actual, &control, numerator, 48 - left, 32);
            }
        }
    }
}

fn resolved_filter_fixture(html: &str) -> HtmlDocument {
    let mut document = HtmlDocument::from_html(
        html,
        DocumentConfig {
            viewport: Some(Viewport::new(64, 64, 1.0, ColorScheme::Dark)),
            html_parser_provider: Some(Arc::new(HtmlProvider)),
            style_threading: StyleThreading::Sequential,
            ..Default::default()
        },
    );
    document.set_incremental_layout(true);
    document.resolve_at_time_origin();
    document
}

fn render_filter_fixture(
    session: &mut CpuRenderSession,
    document: &mut HtmlDocument,
) -> Result<CpuFrame, RuntimeError> {
    let identities = IdentityRegistry::from_document(document);
    session
        .render_document(
            document,
            &identities,
            ExperimentalDocumentIdentity { serial: 78 },
            ViewportSpec {
                logical_width: 64,
                logical_height: 64,
                ..ViewportSpec::default()
            },
            RenderSurfaceId {
                instance: 78,
                generation: 1,
            },
            64,
            64,
            120,
            120,
            FrameReasonSet::new(),
            true,
        )
        .map(|frame| frame.expect("forced fixture render produces a frame"))
}

fn render_with_effect_statistics(html: &str) -> (CpuFrame, CpuEffectStatistics) {
    let mut document = resolved_filter_fixture(html);
    let mut session = CpuRenderSession::default();
    let frame = render_filter_fixture(&mut session, &mut document).unwrap();
    (frame, session.renderer.last_effect_statistics)
}

#[test]
fn noncontributing_offscreen_layers_preserve_plan_order_without_effect_allocation() {
    let visible = "<div style=\"position:absolute;left:24px;top:24px;width:16px;height:16px;background:red;filter:brightness(.5)\"></div>";
    let hidden = "<div style=\"position:absolute;left:-200px;top:-200px;width:16px;height:16px;background:blue;filter:blur(4px)\"></div>";
    let html = |body: &str| {
        format!(
            "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}</style></head><body>{body}</body></html>"
        )
    };
    let (control, control_statistics) = render_with_effect_statistics(&html(visible));
    assert_eq!(pixel(&control, 64, 32, 32), [128, 0, 0, 255]);
    assert_eq!(control_statistics.layer_creations, 1);
    for body in [format!("{hidden}{visible}"), format!("{visible}{hidden}")] {
        let (actual, statistics) = render_with_effect_statistics(&html(&body));
        assert_eq!(actual.pixels, control.pixels);
        assert_eq!(
            statistics.layer_creations,
            control_statistics.layer_creations
        );
        assert_eq!(
            statistics.filtered_pixels,
            control_statistics.filtered_pixels
        );
        assert_eq!(
            statistics.allocated_image_bytes,
            control_statistics.allocated_image_bytes
        );
    }
}

fn layer_cap_html(offscreen_clips: usize, filter: bool) -> String {
    let trigger = if filter {
        "<div style=\"position:absolute;left:48px;top:48px;width:4px;height:4px;background:blue;filter:brightness(.5)\"></div>"
    } else {
        ""
    };
    let offscreen = "<div style=\"position:absolute;left:-200px;top:-200px;width:1px;height:1px;background:linear-gradient(red,blue);overflow:hidden\"></div>".repeat(offscreen_clips);
    let clipped = "<div style=\"position:absolute;left:16px;top:16px;width:8px;height:8px;overflow:hidden\"><div style=\"width:24px;height:8px;background:red\"></div></div>";
    format!(
        "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}</style></head><body>{trigger}{offscreen}{clipped}</body></html>"
    )
}

fn layer_count(recording: &Scene) -> usize {
    recording
        .commands
        .iter()
        .filter(|command| {
            matches!(
                command,
                anyrender::recording::RenderCommand::PushLayer(_)
                    | anyrender::recording::RenderCommand::PushClipLayer(_)
            )
        })
        .count()
}

#[test]
fn ordinary_recording_rejects_missing_overflow_clips_before_accepting_the_scene() {
    let prepare = |html: &str| {
        prepare_scene(
            &mut resolved_filter_fixture(html),
            SceneRevision(1),
            ViewportSpec {
                logical_width: 64,
                logical_height: 64,
                ..ViewportSpec::default()
            },
        )
    };
    // Measure the background layers in the real recording. Each visible
    // filler below adds just one background push.
    let base = layer_cap_html(0, false);
    let baseline = layer_count(&prepare(&base).unwrap().recording);
    let fill = |total| {
        let filler = "<div style='position:absolute;width:1px;height:1px;background:linear-gradient(red,blue)'></div>";
        base.replacen(
            "<body>",
            &format!("<body>{}", filler.repeat(total - baseline)),
            1,
        )
    };
    assert_eq!(
        layer_count(&prepare(&fill(1_024)).unwrap().recording),
        1_024
    );
    assert!(matches!(
        prepare(&fill(1_025)),
        Err(RuntimeError::LimitExceeded(_))
    ));

    // Offscreen nodes are ordinarily culled. Move just the filler into view
    // so the painter exhausts its cumulative layer limit before the red box.
    let html = layer_cap_html(1_100, false).replace("-200px", "2px");
    let mut session = CpuRenderSession::default();
    let mut control = resolved_filter_fixture(&layer_cap_html(1_100, false));
    let frame = render_filter_fixture(&mut session, &mut control).unwrap();
    assert_eq!(pixel(&frame, 64, 32, 20), [0; 4]);
    let accepted_scene = Arc::clone(session.current_scene().unwrap());
    let mut excessive = resolved_filter_fixture(&html);
    match render_filter_fixture(&mut session, &mut excessive) {
        Err(RuntimeError::LimitExceeded(message)) => {
            assert_eq!(message, "paint recording exceeds 1024 layers")
        }
        Ok(frame) => panic!(
            "accepted over-budget ordinary scene: pixel beyond clip = {:?}",
            pixel(&frame, 64, 32, 20)
        ),
        Err(error) => panic!("unexpected failure: {error}"),
    }
    assert!(Arc::ptr_eq(
        &accepted_scene,
        session.current_scene().unwrap()
    ));
}

#[test]
fn complete_filter_recording_accepts_exact_layer_bound_and_rejects_one_over() {
    let recorded_layers = |html: &str| {
        let mut document = resolved_filter_fixture(html);
        let mut recording = Scene::new();
        paint_scene_with_options(
            &mut recording,
            &mut document,
            1.0,
            64,
            64,
            0,
            0,
            PaintOptions {
                disable_culling: true,
            },
        );
        layer_count(&recording)
    };
    let baseline_layers = recorded_layers(&layer_cap_html(0, true));
    assert!(baseline_layers > 0 && baseline_layers < 1_024);
    // Empty backgrounds no longer allocate layers. Use a gradient to exercise
    // the managed background clip, in addition to overflow when present.
    let layers_per_clip = recorded_layers(&layer_cap_html(1, true)) - baseline_layers;
    assert_eq!(layers_per_clip, 2);
    let unclipped =
        "<div style=\"position:absolute;left:-200px;top:-200px;width:1px;height:1px;background:linear-gradient(red,blue)\"></div>";
    let prepend = |html: &str, count: usize| {
        html.replacen("<body>", &format!("<body>{}", unclipped.repeat(count)), 1)
    };
    assert_eq!(
        recorded_layers(&prepend(&layer_cap_html(0, true), 1)),
        baseline_layers + 1
    );
    let exact_filler_count = (1_024 - baseline_layers) / layers_per_clip;
    let remainder = (1_024 - baseline_layers) % layers_per_clip;
    let exact = prepend(&layer_cap_html(exact_filler_count, true), remainder);
    let mut document = resolved_filter_fixture(&exact);
    let prepared = prepare_scene(
        &mut document,
        SceneRevision(1),
        ViewportSpec {
            logical_width: 64,
            logical_height: 64,
            ..ViewportSpec::default()
        },
    )
    .unwrap();
    assert_eq!(layer_count(&prepared.recording), 1_024);
    let (frame, _) = render_with_effect_statistics(&exact);
    assert_eq!(pixel(&frame, 64, 20, 20), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 64, 32, 20), [0; 4]);

    for excessive in [prepend(&exact, 1), layer_cap_html(1_100, true)] {
        let mut document = resolved_filter_fixture(&excessive);
        assert!(matches!(
            prepare_scene(
                &mut document,
                SceneRevision(2),
                ViewportSpec {
                    logical_width: 64,
                    logical_height: 64,
                    ..ViewportSpec::default()
                },
            ),
            Err(RuntimeError::LimitExceeded(message))
                if message == "complete filter recording exceeds 1024 layers"
        ));
    }
    // Without a filter the original painter still culls these ordinary
    // offscreen clips, so the complete-recording admission rule does not apply.
    let (ordinary, _) = render_with_effect_statistics(&layer_cap_html(1_100, false));
    assert_eq!(pixel(&ordinary, 64, 20, 20), [255, 0, 0, 255]);
    assert_eq!(pixel(&ordinary, 64, 32, 20), [0; 4]);
}

#[test]
fn complete_filter_layer_rejection_preserves_the_last_accepted_scene() {
    let mut session = CpuRenderSession::default();
    let mut accepted_document = resolved_filter_fixture(&layer_cap_html(0, true));
    let accepted_frame = render_filter_fixture(&mut session, &mut accepted_document).unwrap();
    let accepted_scene = Arc::clone(session.current_scene().unwrap());
    let mut excessive_document = resolved_filter_fixture(&layer_cap_html(1_023, true));
    assert!(matches!(
        render_filter_fixture(&mut session, &mut excessive_document),
        Err(RuntimeError::LimitExceeded(message))
            if message == "complete filter recording exceeds 1024 layers"
    ));
    assert!(Arc::ptr_eq(
        &accepted_scene,
        session.current_scene().unwrap()
    ));
    assert_eq!(accepted_frame.plan.scene_revision, accepted_scene.revision);
    assert_eq!(pixel(&accepted_frame, 64, 32, 20), [0; 4]);
}
