//! Opt-in, serial offscreen checks. No compositor or service access.
use super::*;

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
