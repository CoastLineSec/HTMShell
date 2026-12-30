//! Exercise the real test facade with an initialized, fallible stand-in.
//! A failure is injected at a specific boundary, never by changing a driver.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fail {
    Create,
    Resize,
    Recreate,
    Render,
    Readback,
}

struct Model {
    failure: Fail,
    creates: usize,
}
impl Model {
    fn check(&self, step: Fail, kind: BackendErrorKind) -> Result<(), BackendError> {
        if step == self.failure {
            Err(BackendError::new(kind, "modeled fault", true))
        } else {
            Ok(())
        }
    }
}

impl Renderer for Model {
    type Prepared = GpuPreparedScene;
    fn create_target(&mut self, _: RenderSurfaceId, _: RenderTarget) -> Result<(), BackendError> {
        self.creates += 1;
        self.check(
            if self.creates == 1 {
                Fail::Create
            } else {
                Fail::Recreate
            },
            BackendErrorKind::TargetAllocation,
        )
    }
    fn resize_target(&mut self, _: RenderSurfaceId, _: RenderTarget) -> Result<(), BackendError> {
        self.check(Fail::Resize, BackendErrorKind::TargetAllocation)
    }
    fn prepare(&mut self, _: &FramePlan, _: GpuPreparedScene) -> Result<(), BackendError> {
        Ok(())
    }
    fn render(&mut self, plan: &FramePlan, _: RenderTarget) -> Result<RenderResult, BackendError> {
        self.check(Fail::Render, BackendErrorKind::Render)?;
        Ok(RenderResult {
            scene_revision: plan.scene_revision,
            pixels: vec![],
            applied_damage: plan.damage.clone(),
            full_raster: true,
            prepared_resources: vec![],
        })
    }
    fn readback(&mut self, _: RenderResult) -> Result<Vec<u8>, BackendError> {
        self.check(Fail::Readback, BackendErrorKind::Readback)?;
        unreachable!("this model must fault before successful GPU readback")
    }
    fn release_resources(
        &mut self,
        _: &[(SceneResourceId, SceneResourceVersion)],
    ) -> Result<(), BackendError> {
        Ok(())
    }
    fn reset(&mut self) -> Result<(), BackendError> {
        Ok(())
    }
    fn release_target(&mut self, _: RenderSurfaceId) {}
    fn shutdown(&mut self) {}
}

#[test]
fn initialization_cannot_certify_a_frame_after_target_render_or_map_failure() {
    for (failure, kind) in [
        (Fail::Create, BackendErrorKind::TargetAllocation),
        (Fail::Recreate, BackendErrorKind::TargetAllocation),
        (Fail::Resize, BackendErrorKind::TargetAllocation),
        (Fail::Render, BackendErrorKind::Render),
        (Fail::Readback, BackendErrorKind::Readback),
    ] {
        let surface = RenderSurfaceId {
            instance: 3,
            generation: 1,
        };
        let plan = proof_plan(surface, None);
        let target = RenderTarget {
            width: plan.physical_width,
            height: plan.physical_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        let mut facade = OffscreenRenderer {
            gpu: Some(Model {
                failure,
                creates: 0,
            }),
            cpu: CpuReferenceRenderer::default(),
            trace: validation::Trace::default(),
            generation: 1,
            target: None,
            last_gpu_error: None,
        };
        match failure {
            Fail::Resize => facade
                .ensure_target(
                    surface,
                    RenderTarget {
                        width: target.width + 1,
                        ..target
                    },
                )
                .unwrap(),
            Fail::Recreate => facade
                .ensure_target(
                    RenderSurfaceId {
                        generation: 2,
                        ..surface
                    },
                    target,
                )
                .unwrap(),
            _ => (),
        }
        assert!(facade.gpu.is_some());
        let (pixels, path) = facade
            .render(
                &plan,
                target,
                CpuPreparedScene {
                    revision: plan.scene_revision,
                    recording: solid_recording(),
                },
            )
            .unwrap();
        assert_eq!(facade.last_gpu_error(), Some(kind), "{failure:?}");
        assert_eq!(path, RenderPath::CpuFallback);
        assert_eq!(pixels, cpu_pixels(solid_recording(), &plan));
    }
}
