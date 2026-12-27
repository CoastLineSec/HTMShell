use super::*;
use crate::LiveRenderRequest;
use crate::live::standalone_tests::widgets::{
    caller_images, imported_badge, sheet_changes, themed_chips,
};

fn check_widgets(mode: &str, mut render: impl FnMut(&crate::LiveGpuPreparedFrame) -> Vec<u8>) {
    let mut paint = |doc: &mut LiveDocument, request: LiveRenderRequest, owner, generation| {
        let frame = doc
            .prepare_gpu_pending_for(request, owner, generation)
            .unwrap()
            .unwrap();
        assert!(frame.input_regions.is_empty() && frame.interactive_region.is_none());
        let plan = frame.plan();
        if !doc.clock_declarations().is_empty() {
            let resources = plan.scene.live_resources();
            for kind in [ResourceKind::RasterImage, ResourceKind::Svg] {
                assert!(resources.iter().any(|(id, _)| id.kind == kind));
                if !plan.delta.full_scene_replacement {
                    assert!(
                        !plan
                            .delta
                            .resource_changes
                            .iter()
                            .any(|c| c.id.kind == kind)
                    );
                }
            }
        }
        let pixels = render(&frame);
        doc.accept_gpu_frame(frame);
        assert!(
            doc.prepare_gpu_pending_for(request, owner, generation)
                .unwrap()
                .is_none()
        );
        pixels
    };
    sheet_changes(&format!("{mode}-widget-sheets"), &mut paint);
    themed_chips(&format!("{mode}-widget-chips"), &mut paint);
    imported_badge(&format!("{mode}-imported"), &mut paint);
    caller_images(&format!("{mode}-widget-inputs"), &mut paint);
}

fn reference(frame: &crate::LiveGpuPreparedFrame) -> Vec<u8> {
    CpuRenderSession::default()
        .render_prepared_cpu(frame.prepared())
        .unwrap()
        .pixels
}

#[test]
fn standalone_widget_plans_preserve_static_icons_and_passive_input() {
    check_widgets("plans", reference);
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_standalone_widgets_preserve_isolation_images_and_projected_clock() {
    let mut gpu = VelloOffscreenRenderer::new(false).unwrap();
    assert_ne!(gpu.info().device_type, "Cpu");
    check_widgets("gpu", |frame| {
        let surface = frame.plan().surface;
        if let Some(old) = gpu
            .targets
            .keys()
            .find(|id| id.instance == surface.instance)
            .copied()
            && old != surface
        {
            gpu.release_target(old);
        }
        let pixels = render_gpu_frame(&mut gpu, frame);
        assert_tolerant_pixels(&reference(frame), &pixels, 4, 5.0);
        pixels
    });
    assert_eq!(gpu.statistics().fallback_requests, 0);
}
