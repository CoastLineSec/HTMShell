//! Interleave both surfaces through one renderer, as in the historical
//! open-card raster disappearance. No compositor is needed for this check.
use super::*;
use crate::LiveRenderRequest;
use crate::live::standalone_tests::images::{clock_and_card, image_boxes};

#[test]
fn standalone_image_plans_keep_static_resources_during_clock_and_hover() {
    clock_and_card("plans", |doc, request, owner, generation| {
        let frame = doc
            .prepare_gpu_pending_for(request, owner, generation)
            .unwrap()
            .unwrap();
        let plan = frame.plan();
        let images = plan.scene.live_resources();
        for kind in [ResourceKind::RasterImage, ResourceKind::Svg] {
            assert!(images.iter().any(|(id, _)| id.kind == kind), "{kind:?}");
            if !plan.delta.full_scene_replacement {
                assert!(
                    !plan
                        .delta
                        .resource_changes
                        .iter()
                        .any(|change| change.id.kind == kind)
                );
            }
        }
        let pixels = CpuRenderSession::default()
            .render_prepared_cpu(frame.prepared())
            .unwrap()
            .pixels;
        doc.accept_gpu_frame(frame);
        assert!(
            doc.prepare_gpu_pending_for(request, owner, generation)
                .unwrap()
                .is_none()
        );
        pixels
    });
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_standalone_images_survive_clock_hover_replacement_and_scaling() {
    let mut gpu = VelloOffscreenRenderer::new(false).unwrap();
    assert_ne!(gpu.info().device_type, "Cpu");
    let mut paint = |doc: &mut LiveDocument, request: LiveRenderRequest, owner, generation| {
        let frame = doc
            .prepare_gpu_pending_for(request, owner, generation)
            .unwrap()
            .unwrap();
        let surface = frame.plan().surface;
        let target = RenderTarget {
            width: frame.buffer_width,
            height: frame.buffer_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        let old = gpu.targets.keys().find(|id| id.instance == owner).copied();
        if let Some(old) = old {
            if old != surface {
                gpu.release_target(old);
            } else if gpu.targets[&surface].descriptor != target {
                gpu.resize_target(surface, target).unwrap();
            }
        }
        let actual = render_gpu_frame(&mut gpu, &frame);
        let expected = CpuRenderSession::default()
            .render_prepared_cpu(frame.prepared())
            .unwrap()
            .pixels;
        assert_tolerant_pixels(&expected, &actual, 4, 5.0);
        doc.accept_gpu_frame(frame);
        assert!(
            doc.prepare_gpu_pending_for(request, owner, generation)
                .unwrap()
                .is_none()
        );
        actual
    };
    image_boxes("gpu-boxes", &mut paint);
    clock_and_card("gpu-card", &mut paint);
    assert!(gpu.statistics().gpu_effect_image_handle_reuses > 0);
    assert_eq!(gpu.statistics().fallback_requests, 0);
}
