//! Offscreen checks. Hardware cases are opt-in and serial. No compositor or service access.
use super::*;

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_standalone_clock_examples_repaint_and_sleep() {
    let mut gpu = VelloOffscreenRenderer::new(false).unwrap();
    assert_ne!(gpu.info().device_type, "Cpu");
    eprintln!("standalone clock adapter={:?}", gpu.info());
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/single-file");
    for (owner, file, scale) in [(51, "clock.html", 120), (52, "polished-clock.html", 150)] {
        let entry = crate::ValidatedManifest::load_html(examples.join(file)).unwrap();
        let panel = entry.surface("bar").unwrap();
        let height = panel.panel().unwrap().thickness;
        let mut live = LiveDocument::load_surface_snapshot(
            entry.snapshot().clone(),
            panel,
            LiveDocumentKind::Panel,
            1280,
            height,
        )
        .unwrap();
        let request = crate::LiveRenderRequest::new(1280, height, scale).unwrap();
        let mut cpu = CpuRenderSession::default();
        let mut previous = None;
        let clocks = live.clock_declarations();
        for minute in ["09", "10", "11"] {
            let time = format!("12:{minute}");
            let datetime = format!("2026-12-24T{time}:00+00:00");
            for clock in &clocks {
                let label = if clock.id.html_id == "local-date" {
                    "Thu, Dec 24"
                } else {
                    &time
                };
                live.apply_clock_output(&clock.id, label, &datetime, true)
                    .unwrap();
            }
            let frame = live
                .prepare_gpu_pending_for(request, owner, 1)
                .unwrap()
                .unwrap();
            assert!(frame.input_regions.is_empty() && frame.interactive_region.is_none());
            let reference = cpu.render_prepared_cpu(frame.prepared()).unwrap().pixels;
            let actual = render_gpu_frame(&mut gpu, &frame);
            assert_tolerant_pixels(&reference, &actual, 4, 5.0);
            if let Some(prior) = previous.replace(actual) {
                let now = previous.as_ref().unwrap();
                let width = frame.buffer_width as usize;
                assert!(
                    prior
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(now.as_chunks::<4>().0)
                        .enumerate()
                        .any(|(i, (a, b))| {
                            (width / 3..2 * width / 3).contains(&(i % width))
                                && a[0].abs_diff(b[0]) > 50
                        }),
                    "{file}: the central clock must actually repaint"
                );
            }
            live.accept_gpu_frame(frame);
            assert!(
                live.prepare_gpu_pending_for(request, owner, 1)
                    .unwrap()
                    .is_none()
            );
        }
    }
}

fn check_duo_frames(mut paint: impl FnMut(&crate::LiveGpuPreparedFrame) -> Vec<u8>) {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/single-file/meridian-duo.html");
    let entry = crate::ValidatedManifest::load_html(file).unwrap();
    let mut targets = [(53, "bar"), (54, "status")].map(|(owner, name)| {
        let panel = entry.surface(name).unwrap();
        let height = panel.panel().unwrap().thickness;
        let doc = LiveDocument::load_surface_snapshot(
            entry.snapshot().clone(),
            panel,
            LiveDocumentKind::Panel,
            1280,
            height,
        )
        .unwrap();
        let request = crate::LiveRenderRequest::new(1280, height, 150).unwrap();
        let [clock] = &doc.clock_declarations()[..] else {
            panic!("expected one clock on {name}")
        };
        (owner, doc, request, clock.clone(), None::<Vec<u8>>)
    });
    for (minute, second) in [("10:01", "58"), ("10:01", "59"), ("10:02", "00")] {
        for (owner, doc, request, clock, previous) in &mut targets {
            let minute_only = clock.format.cadence() == crate::ClockCadence::Minute;
            let full = format!("{minute}:{second}");
            let label = if minute_only { minute } else { &full };
            let seconds = if minute_only { "00" } else { second };
            let datetime = format!("2026-12-25T{minute}:{seconds}+00:00");
            doc.apply_clock_output(&clock.id, label, &datetime, true)
                .unwrap();
            let frame = doc.prepare_gpu_pending_for(*request, *owner, 1).unwrap();
            if minute_only && second == "59" {
                assert!(frame.is_none(), "seconds must not dirty the minute panel");
                continue;
            }
            let frame = frame.expect("changed clock must repaint its own panel");
            assert!(frame.input_regions.is_empty() && frame.interactive_region.is_none());
            let pixels = paint(&frame);
            if let Some(prior) = previous {
                let width = frame.buffer_width as usize;
                let columns = if minute_only {
                    3 * width / 4..width
                } else {
                    width / 3..2 * width / 3
                };
                assert!(
                    prior
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(pixels.as_chunks::<4>().0)
                        .enumerate()
                        .any(|(i, (a, b))| columns.contains(&(i % width))
                            && a[0].abs_diff(b[0]) > 50),
                    "missing clock change at {full} on surface {owner}"
                );
            }
            *previous = Some(pixels);
            doc.accept_gpu_frame(frame);
            assert!(
                doc.prepare_gpu_pending_for(*request, *owner, 1)
                    .unwrap()
                    .is_none()
            );
        }
    }
}

#[test]
fn standalone_duo_plans_only_repaint_when_their_clock_changes() {
    check_duo_frames(|frame| {
        CpuRenderSession::default()
            .render_prepared_cpu(frame.prepared())
            .unwrap()
            .pixels
    });
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_standalone_duo_interleaves_panel_updates() {
    let mut gpu = VelloOffscreenRenderer::new(false).unwrap();
    assert_ne!(gpu.info().device_type, "Cpu");
    check_duo_frames(|frame| {
        let reference = CpuRenderSession::default()
            .render_prepared_cpu(frame.prepared())
            .unwrap()
            .pixels;
        let actual = render_gpu_frame(&mut gpu, frame);
        assert_tolerant_pixels(&reference, &actual, 4, 5.0);
        actual
    });
    assert_eq!(gpu.statistics().frames_rendered, 5);
    assert_eq!(gpu.statistics().fallback_requests, 0);
}

fn render_details(
    gpu: &mut VelloOffscreenRenderer,
    directory: &str,
    first_owner: u64,
) -> [Vec<u8>; 2] {
    use crate::{LiveAction, LiveDocumentKind as Kind};
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(directory)
        .join("details.html");
    let entry = crate::ValidatedManifest::load_html(file).unwrap();
    [
        (
            first_owner,
            "bar",
            Kind::Panel,
            "open-details",
            LiveAction::ToggleOverlay,
        ),
        (
            first_owner + 1,
            "details",
            Kind::TransientOverlay,
            "close-details",
            LiveAction::CloseOverlay,
        ),
    ]
    .map(|(owner, id, kind, button, action)| {
        let template = entry.surface(id).unwrap();
        let height = template.panel().map_or(480, |panel| panel.thickness);
        let mut live = LiveDocument::load_surface_snapshot(
            entry.snapshot().clone(),
            template,
            kind,
            960,
            height,
        )
        .unwrap();
        let [clock] = &live.clock_declarations()[..] else {
            panic!("expected one clock on {id}");
        };
        live.apply_clock_output(&clock.id, "10:22:30", "2026-12-25T10:22:30+00:00", true)
            .unwrap();
        live.validate_standalone_input().unwrap();
        let request = crate::LiveRenderRequest::new(960, height, 150).unwrap();
        let frame = live
            .prepare_gpu_pending_for(request, owner, 1)
            .unwrap()
            .unwrap();
        let bounds = live.element_bounds(button).unwrap();
        let expected = if kind == Kind::Panel {
            bounds.clone()
        } else {
            live.snapshot().unwrap().card_bounds
        };
        assert_eq!(frame.input_regions, [expected]);
        let reference = CpuRenderSession::default()
            .render_prepared_cpu(frame.prepared())
            .unwrap()
            .pixels;
        let actual = render_gpu_frame(gpu, &frame);
        assert_tolerant_pixels(&reference, &actual, 4, 5.0);
        // Sample inside the light blue button, between the rounded corner and text.
        let x = bounds.x + 10.0;
        let y = bounds.y + bounds.height / 2.0;
        let physical = |v: f32| (f64::from(v) * request.scale_factor()) as usize;
        let offset = (physical(y) * frame.buffer_width as usize + physical(x)) * 4;
        let pixel = &actual[offset..offset + 4];
        assert!(
            pixel[1] > 200 && pixel[2] > 200 && pixel[3] == 255,
            "{button}: {pixel:?}"
        );
        live.accept_gpu_frame(frame);
        assert!(
            live.prepare_gpu_pending_for(request, owner, 1)
                .unwrap()
                .is_none()
        );
        live.pointer_move(x.into(), y.into()).unwrap();
        live.pointer_primary(true).unwrap();
        live.pointer_primary(false).unwrap();
        assert_eq!(live.take_action(), Some(action));
        actual
    })
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_standalone_details_buttons_hit_the_painted_logical_bounds() {
    let mut gpu = VelloOffscreenRenderer::new(false).unwrap();
    assert_ne!(gpu.info().device_type, "Cpu");
    render_details(&mut gpu, "single-file", 55);
    assert_eq!(gpu.statistics().frames_rendered, 2);
    assert_eq!(gpu.statistics().fallback_requests, 0);
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_standalone_linked_details_match_embedded_pixels() {
    let mut gpu = VelloOffscreenRenderer::new(false).unwrap();
    assert_ne!(gpu.info().device_type, "Cpu");
    let embedded = render_details(&mut gpu, "single-file", 55);
    let linked = render_details(&mut gpu, "modular", 57);
    for (expected, actual) in embedded.iter().zip(linked) {
        // Repeated Vello draws can vary by one RGB step on gradients.
        // Geometry and alpha must agree without any tolerance.
        assert_tolerant_pixels(expected, &actual, 1, 0.0);
        assert!(
            expected
                .as_chunks::<4>()
                .0
                .iter()
                .zip(actual.as_chunks::<4>().0)
                .all(|(a, b)| a[3] == b[3])
        );
    }
    assert_eq!(gpu.statistics().frames_rendered, 4);
    assert_eq!(gpu.statistics().fallback_requests, 0);
}

fn check_range_thumb_updates(mut paint: impl FnMut(&crate::LiveGpuPreparedFrame) -> Vec<u8>) {
    use super::super::partial::{DamageRenderDecision, select_damage_work};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/inline-pointer");
    let mut live = LiveDocument::load_surface(root, LiveDocumentKind::Panel, 640, 240).unwrap();
    let request = crate::LiveRenderRequest::new(640, 240, 150).unwrap();
    live.apply_bound_booleans(&[(StateBindingKey::PipeWireDefaultSinkCanSetVolume, Some(true))])
        .unwrap();
    let bounds = live.element_bounds("volume").unwrap();
    let physical = |v: f32| (f64::from(v) * request.scale_factor()) as u32;
    let x = |fraction: f32| physical(bounds.x + bounds.width * fraction);
    // Sample inside the thumb, above the track, so a changing fill alone
    // cannot pass. The old location must return to the plain background.
    let y = physical(bounds.y + bounds.height / 2.0 - 5.0);
    for (step, value) in [0.25, 0.75, 0.25].into_iter().enumerate() {
        let binding = [(
            StateBindingKey::PipeWireDefaultSinkVolume,
            crate::NumericValue::Decimal(f64::from(value)),
        )];
        let update = live.apply_bound_values(&binding).unwrap();
        assert_eq!(update.changed_value_elements, 1);
        let frame = live
            .prepare_gpu_pending_for(request, 46, 1)
            .unwrap()
            .expect("a volume-only update must invalidate the range");
        if step != 0 {
            let decision = select_damage_work(frame.plan(), true, false);
            let DamageRenderDecision::Partial { damage, .. } = decision else {
                panic!("expected partial range damage, got {decision:?}");
            };
            for px in [x(0.25), x(0.75)] {
                assert!(
                    damage.iter().any(|rect| {
                        (rect.x..rect.x + rect.width).contains(&px)
                            && (rect.y..rect.y + rect.height).contains(&y)
                    }),
                    "missing damage at ({px},{y}): {damage:?}"
                );
            }
        }
        let pixels = paint(&frame);
        let sample = |fraction| {
            let offset = ((y * frame.buffer_width + x(fraction)) * 4) as usize;
            &pixels[offset..offset + 4]
        };
        let contrast = |fraction| {
            sample(fraction)
                .iter()
                .zip(sample(0.5))
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap()
        };
        assert!(contrast(value) > 16, "missing thumb for volume {value}");
        assert!(contrast(1.0 - value) <= 1, "extra thumb for volume {value}");
        live.accept_gpu_frame(frame);
        let duplicate = live.apply_bound_values(&binding).unwrap();
        assert_eq!(duplicate.changed_value_elements, 0);
        assert!(
            live.prepare_gpu_pending_for(request, 46, 1)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn range_thumb_updates_damage_both_positions_and_return_to_idle() {
    // Inspect the GPU plan's actual shared recording even without an adapter.
    check_range_thumb_updates(|frame| {
        CpuRenderSession::default()
            .render_prepared_cpu(frame.prepared())
            .unwrap()
            .pixels
    });
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_range_thumb_moves_with_authoritative_volume() {
    let mut renderer = VelloOffscreenRenderer::new(false).expect("physical GPU adapter");
    assert_ne!(renderer.info().device_type, "Cpu");
    check_range_thumb_updates(|frame| render_gpu_frame(&mut renderer, frame));
    assert_eq!(renderer.statistics().fallback_requests, 0);
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_scroll_rehits_the_newly_visible_action_and_returns_to_idle() {
    let mut renderer = VelloOffscreenRenderer::new(false).expect("physical GPU adapter");
    assert_ne!(renderer.info().device_type, "Cpu");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scroll");
    let mut live =
        LiveDocument::load_surface_document(root, "panel.html", LiveDocumentKind::Panel, 200, 150)
            .unwrap();
    let request = crate::LiveRenderRequest::new(200, 150, 150).unwrap();
    live.pointer_move(40.0, 40.0).unwrap();
    let red = [255, 0, 0, 255];
    let lime = [0, 255, 0, 255];
    for (delta, color) in [(0.0, red), (300.0, lime), (-300.0, red)] {
        if delta != 0.0 {
            assert!(live.pointer_scroll_vertical(delta).unwrap());
        }
        let frame = live
            .prepare_gpu_pending_for(request, 45, 1)
            .unwrap()
            .unwrap();
        let pixels = render_gpu_frame(&mut renderer, &frame);
        // Logical (40, 40) at 125% scale; the pointer never moved.
        let i = ((50 * frame.buffer_width + 50) * 4) as usize;
        assert_eq!(&pixels[i..i + 4], &color);
        live.accept_gpu_frame(frame);
        let outward = if delta > 0.0 { 1.0 } else { -1.0 };
        assert!(!live.pointer_scroll_vertical(outward).unwrap());
        assert!(
            live.prepare_gpu_pending_for(request, 45, 1)
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(renderer.statistics().fallback_requests, 0);
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_empty_inset_clips_hide_and_restore_paint() {
    let mut renderer = VelloOffscreenRenderer::new(false).expect("physical GPU adapter");
    assert_ne!(renderer.info().device_type, "Cpu");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/empty-inset");
    let mut live =
        LiveDocument::load_surface_document(&root, "panel.html", LiveDocumentKind::Panel, 600, 200)
            .unwrap();
    let request = crate::LiveRenderRequest::new(600, 200, crate::LIVE_SCALE_DENOMINATOR).unwrap();
    for step in 0..3 {
        match step {
            1 => assert!(live.pointer_move(90.0, 90.0).unwrap()),
            2 => assert!(live.pointer_leave()),
            _ => {}
        }
        let frame = live
            .prepare_gpu_pending_for(request, 44, 1)
            .unwrap()
            .unwrap();
        let pixels = render_gpu_frame(&mut renderer, &frame);
        let sample = |x: usize| &pixels[(90 * 600 + x) * 4..][..4];
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        assert_eq!(sample(90), if step == 1 { blue } else { red });
        assert_eq!(sample(38), [0, 255, 0, 255]);
        for x in [178, 230, 370, 510] {
            assert_eq!(sample(x), blue, "step {step} at {x}");
        }
        live.accept_gpu_frame(frame);
    }
    assert_eq!(renderer.statistics().fallback_requests, 0);
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_all_manifest_examples_render_both_documents_across_replacement() {
    struct ExampleFrame {
        surface: RenderSurfaceId,
        document: ExperimentalDocumentIdentity,
        cpu: Vec<u8>,
        gpu: Vec<u8>,
    }

    fn render_pair(
        renderer: &mut VelloOffscreenRenderer,
        manifest: &crate::ValidatedManifest,
    ) -> Vec<ExampleFrame> {
        let mut frames = Vec::new();
        for surface in &manifest.manifest().surfaces {
            let generation = manifest.snapshot().generation();
            eprintln!("  {} generation={}", surface.id(), generation.get());
            let (instance, kind, height) = match surface.panel() {
                Some(panel) => (1, LiveDocumentKind::Panel, panel.thickness),
                None => (2, LiveDocumentKind::TransientOverlay, 960),
            };
            let request = crate::LiveRenderRequest::new(1440, height, 120).unwrap();
            let mut live = LiveDocument::load_surface_snapshot(
                Arc::clone(manifest.snapshot()),
                surface,
                kind,
                1440,
                height,
            )
            .unwrap();
            assert_eq!(live.package_snapshot_generation(), Some(generation));
            let frame = live
                .prepare_gpu_pending_for(request, instance, 1)
                .unwrap()
                .expect("fresh document needs an initial frame");
            assert!(frame.full_repaint_decision());
            let cpu = CpuRenderSession::default()
                .render_prepared_cpu(frame.prepared())
                .unwrap()
                .pixels;
            let gpu = render_gpu_frame(renderer, &frame);
            assert!(gpu.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0));
            assert_tolerant_pixels(&cpu, &gpu, 4, 5.0);
            frames.push(ExampleFrame {
                surface: frame.plan().surface,
                document: frame.plan().document,
                cpu,
                gpu,
            });
            live.accept_gpu_frame(frame);
        }
        assert_eq!(frames.len(), 2);
        frames
    }

    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut manifests: Vec<_> = std::fs::read_dir(examples)
        .unwrap()
        .map(|entry| entry.unwrap().path().join("shell.json"))
        .filter(|path| path.is_file())
        .collect();
    manifests.sort();
    assert!(!manifests.is_empty());
    let mut renderer = VelloOffscreenRenderer::new(false).expect("compatible physical GPU adapter");
    assert_ne!(renderer.info().device_type, "Cpu", "physical GPU required");
    eprintln!("manifest example adapter={:?}", renderer.info());
    for path in &manifests {
        eprintln!("{}", path.display());
        let initial = crate::ValidatedManifest::load_live(path).unwrap();
        let before = render_pair(&mut renderer, &initial);
        let next = initial.prepare_replacement().unwrap();
        assert_eq!(
            next.snapshot().generation().get(),
            initial.snapshot().generation().get() + 1
        );
        // Same source, same two targets, fresh documents. Retire only
        // the recordings before rendering the new generation.
        for frame in &before {
            renderer.release_surface_recording(frame.surface);
        }
        let after = render_pair(&mut renderer, &next);
        for (old, new) in before.into_iter().zip(after) {
            assert_eq!(old.surface, new.surface);
            assert_ne!(old.document, new.document);
            assert!(
                old.cpu == new.cpu,
                "CPU pixels changed on {:?}",
                old.surface
            );
            // Even two draws of the same prepared scene on Intel Vulkan
            // can differ by one 8-bit step at a few edge pixels. Reject any
            // larger channel change or drift affecting more than 1 in 10,000.
            let (error, percent) = pixel_difference_metrics(&old.gpu, &new.gpu);
            assert!(
                error <= 1 && percent <= 0.01,
                "GPU {:?}: max channel change {error}, {percent:.6}% different",
                old.surface
            );
            renderer.release_target(old.surface);
        }
    }
    let stats = renderer.statistics();
    let count = u64::try_from(manifests.len()).unwrap();
    assert_eq!(stats.target_creations, 2 * count);
    assert_eq!(stats.frames_rendered, 4 * count);
    assert_eq!(stats.readbacks, stats.frames_rendered);
    assert_eq!(stats.fallback_requests, 0);
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_legacy_examples_render_on_the_physical_adapter() {
    use crate::resource::{LocalOnlyResourceProvider, ResourceAudit};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut renderer = VelloOffscreenRenderer::new(false).expect("physical GPU adapter");
    assert_ne!(renderer.info().device_type, "Cpu");
    let mut check = |frame: &crate::render::PreparedRender| {
        let cpu = CpuRenderSession::default()
            .render_prepared_cpu(frame)
            .unwrap()
            .pixels;
        let gpu = render_prepared_frame(&mut renderer, frame);
        assert!(gpu.as_chunks::<4>().0.iter().any(|p| p[3] != 0));
        assert_tolerant_pixels(&cpu, &gpu, 4, 5.0);
        renderer.release_target(frame.plan.surface);
    };

    for (name, kind, height) in [
        ("live-overlay", LiveDocumentKind::SingleOverlay, 960),
        ("two-surface-shell", LiveDocumentKind::Panel, 64),
        ("two-surface-shell", LiveDocumentKind::TransientOverlay, 960),
    ] {
        eprintln!("{name} {kind:?}");
        let mut document = LiveDocument::load_surface(root.join(name), kind, 1440, height).unwrap();
        let request = crate::LiveRenderRequest::new(1440, height, 120).unwrap();
        let frame = document
            .prepare_gpu_pending_for(request, 1, 1)
            .unwrap()
            .unwrap();
        check(frame.prepared());
        document.accept_gpu_frame(frame);
    }

    // The headless examples have no live control IDs or surface templates.
    for name in ["basic-shell", "color-filters"] {
        eprintln!("{name}");
        let snapshot = PackageSnapshotLoader::new()
            .load_headless(root.join(name))
            .unwrap();
        let prepared = snapshot
            .headless_entry()
            .unwrap()
            .prepared_document()
            .unwrap();
        let audit = Arc::new(ResourceAudit::default());
        let provider = LocalOnlyResourceProvider::frozen(&prepared.root_resources, audit.clone());
        let viewport = ViewportSpec::default();
        let (w, h) = (viewport.logical_width, viewport.logical_height);
        let mut instance = snapshot
            .instantiate_document(
                prepared,
                1,
                DocumentConfig {
                    viewport: Some(Viewport::new(w, h, 1.0, ColorScheme::Dark)),
                    base_url: Some(LocalOnlyResourceProvider::virtual_document_url().to_owned()),
                    net_provider: Some(Arc::new(provider)),
                    html_parser_provider: Some(Arc::new(HtmlProvider)),
                    style_threading: StyleThreading::Sequential,
                    ..Default::default()
                },
            )
            .unwrap();
        let doc = &mut instance.document;
        crate::style_owner::activate_style_ownership(
            doc,
            &instance.style_ownership,
            &instance.style_activation,
        )
        .unwrap();
        doc.set_incremental_layout(true);
        crate::adapter::resolve_resources(doc, &audit, 0.0, &mut Vec::new());
        let ids = crate::identity::IdentityRegistry::from_document(doc);
        let mut reasons = FrameReasonSet::new();
        reasons.insert(FrameReason::ExplicitInvalidation);
        let frame = CpuRenderSession::default()
            .prepare_document_with_resources(
                doc,
                &ids,
                ExperimentalDocumentIdentity { serial: 1 },
                viewport,
                RenderSurfaceId {
                    instance: 1,
                    generation: 1,
                },
                w,
                h,
                120,
                120,
                reasons,
                true,
                &instance.resource_usages,
            )
            .unwrap()
            .unwrap();
        check(&frame);
    }
    assert_eq!(renderer.statistics().frames_rendered, 5);
    assert_eq!(renderer.statistics().fallback_requests, 0);
}
