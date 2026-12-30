use super::cpu_effects::{
    CpuEffectPlan, CpuEffectScratch, CpuEffectStatistics, collect_effect_plans, execute_cpu_effects,
};
use super::{
    BackendError, BackendErrorKind, DamageRegion, FramePlan, FrameReason, FrameReasonSet,
    PixelFormat, RenderResult, RenderSurfaceId, RenderTarget, Renderer, RetainedScene,
    SceneChangeKind, SceneRevision, build_retained_scene_with_resources,
    logical_damage_to_physical,
};
use crate::frame_geometry::PhysicalFrameSize;
use crate::identity::IdentityRegistry;
use crate::model::ViewportSpec;
use crate::{ComponentResourceUsage, ExperimentalDocumentIdentity, RuntimeError};
use anyrender::{PaintScene, Scene, render_to_buffer};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_html::HtmlDocument;
#[cfg(test)]
use blitz_paint::paint_scene;
use blitz_paint::{PaintOptions, paint_scene_with_options};
use kurbo::Affine;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct CpuPreparedScene {
    pub(crate) revision: SceneRevision,
    pub(crate) recording: Scene,
}

#[derive(Default)]
pub(super) struct CpuReferenceRenderer {
    prepared: BTreeMap<SceneRevision, CpuPreparedScene>,
    targets: BTreeMap<RenderSurfaceId, RenderTarget>,
    effect_plans: BTreeMap<SceneRevision, Vec<CpuEffectPlan>>,
    effect_scratch: CpuEffectScratch,
    last_effect_statistics: CpuEffectStatistics,
}

impl Renderer for CpuReferenceRenderer {
    type Prepared = CpuPreparedScene;

    fn create_target(
        &mut self,
        surface: RenderSurfaceId,
        target: RenderTarget,
    ) -> Result<(), BackendError> {
        PhysicalFrameSize::new(target.width, target.height).map_err(|error| {
            BackendError::new(BackendErrorKind::TargetAllocation, error.to_string(), true)
        })?;
        self.targets.insert(surface, target);
        Ok(())
    }

    fn resize_target(
        &mut self,
        surface: RenderSurfaceId,
        target: RenderTarget,
    ) -> Result<(), BackendError> {
        if !self.targets.contains_key(&surface) {
            return Err(BackendError::new(
                BackendErrorKind::TargetAllocation,
                "cannot resize a missing CPU target",
                true,
            ));
        }
        self.create_target(surface, target)
    }

    fn prepare(&mut self, plan: &FramePlan, prepared: Self::Prepared) -> Result<(), BackendError> {
        if prepared.revision != plan.scene_revision {
            return Err(BackendError::new(
                BackendErrorKind::ResourcePreparation,
                "CPU recording revision does not match the frame plan",
                true,
            ));
        }
        self.effect_plans
            .insert(plan.scene_revision, collect_effect_plans(&plan.scene));
        self.prepared.insert(prepared.revision, prepared);
        Ok(())
    }

    fn render(
        &mut self,
        plan: &FramePlan,
        target: RenderTarget,
    ) -> Result<RenderResult, BackendError> {
        if !plan.presentation_eligible
            || target.width != plan.physical_width
            || target.height != plan.physical_height
            || target.pixel_format != plan.pixel_format
            || self.targets.get(&plan.surface) != Some(&target)
        {
            return Err(BackendError::new(
                BackendErrorKind::InvalidPlan,
                "CPU render target does not match the frame plan",
                false,
            ));
        }
        let prepared = self.prepared.get(&plan.scene_revision).ok_or_else(|| {
            BackendError::new(
                BackendErrorKind::ResourcePreparation,
                "CPU recording is unavailable for the requested scene revision",
                true,
            )
        })?;
        let scale = f64::from(plan.scale_numerator) / f64::from(plan.scale_denominator);
        let plans = self.effect_plans.get(&plan.scene_revision).ok_or_else(|| {
            BackendError::new(
                BackendErrorKind::ResourcePreparation,
                "CPU effect plans are unavailable for the requested scene revision",
                true,
            )
        })?;
        let (recording, statistics) = execute_cpu_effects(
            &prepared.recording,
            plans,
            target.width,
            target.height,
            scale,
            &mut self.effect_scratch,
        )?;
        self.last_effect_statistics = statistics;
        let pixels = render_to_buffer::<VelloCpuImageRenderer, _>(
            |target| target.append_scene(recording, Affine::IDENTITY),
            target.width,
            target.height,
        );
        Ok(RenderResult {
            scene_revision: plan.scene_revision,
            pixels,
            applied_damage: plan.damage.clone(),
            full_raster: true,
            prepared_resources: plan.scene.live_resources(),
        })
    }

    fn readback(&mut self, result: RenderResult) -> Result<Vec<u8>, BackendError> {
        Ok(result.pixels)
    }

    fn release_resources(
        &mut self,
        _live: &[(super::SceneResourceId, super::SceneResourceVersion)],
    ) -> Result<(), BackendError> {
        if self.prepared.len() > 2 {
            let newest = self.prepared.keys().next_back().copied();
            self.prepared
                .retain(|revision, _| Some(*revision) == newest);
            self.effect_plans
                .retain(|revision, _| Some(*revision) == newest);
        }
        Ok(())
    }

    fn reset(&mut self) -> Result<(), BackendError> {
        self.prepared.clear();
        self.effect_plans.clear();
        self.effect_scratch = CpuEffectScratch::default();
        self.last_effect_statistics = CpuEffectStatistics::default();
        self.targets.clear();
        Ok(())
    }

    fn release_target(&mut self, surface: RenderSurfaceId) {
        self.targets.remove(&surface);
    }

    fn shutdown(&mut self) {
        self.prepared.clear();
        self.effect_plans.clear();
        self.effect_scratch = CpuEffectScratch::default();
        self.last_effect_statistics = CpuEffectStatistics::default();
        self.targets.clear();
    }
}

impl CpuReferenceRenderer {
    fn has_target(&self, surface: RenderSurfaceId) -> bool {
        self.targets.contains_key(&surface)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CpuFrame {
    pub plan: Arc<FramePlan>,
    pub pixels: Vec<u8>,
    pub full_raster: bool,
}

#[derive(Clone)]
pub(crate) struct PreparedRender {
    pub(crate) plan: Arc<FramePlan>,
    pub(crate) prepared: CpuPreparedScene,
    scene: Arc<RetainedScene>,
    surface: RenderSurfaceId,
    size: [u32; 4],
    scale: [u32; 2],
}

#[derive(Default)]
pub(crate) struct CpuRenderSession {
    next_revision: u64,
    current_scene: Option<Arc<RetainedScene>>,
    current_surface: Option<RenderSurfaceId>,
    current_size: Option<[u32; 4]>,
    current_scale: Option<[u32; 2]>,
    renderer: CpuReferenceRenderer,
    recovery_pending: bool,
    full_repaint_pending: bool,
}

impl CpuRenderSession {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_document(
        &mut self,
        document: &mut HtmlDocument,
        identities: &IdentityRegistry,
        document_identity: ExperimentalDocumentIdentity,
        viewport: ViewportSpec,
        surface: RenderSurfaceId,
        physical_width: u32,
        physical_height: u32,
        scale_numerator: u32,
        scale_denominator: u32,
        reasons: FrameReasonSet,
        force: bool,
    ) -> Result<Option<CpuFrame>, RuntimeError> {
        let Some(prepared) = self.prepare_document(
            document,
            identities,
            document_identity,
            viewport,
            surface,
            physical_width,
            physical_height,
            scale_numerator,
            scale_denominator,
            reasons,
            force,
        )?
        else {
            return Ok(None);
        };
        let frame = self.render_prepared_cpu(&prepared)?;
        self.accept_prepared(&prepared);
        Ok(Some(frame))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_document(
        &mut self,
        document: &mut HtmlDocument,
        identities: &IdentityRegistry,
        document_identity: ExperimentalDocumentIdentity,
        viewport: ViewportSpec,
        surface: RenderSurfaceId,
        physical_width: u32,
        physical_height: u32,
        scale_numerator: u32,
        scale_denominator: u32,
        reasons: FrameReasonSet,
        force: bool,
    ) -> Result<Option<PreparedRender>, RuntimeError> {
        self.prepare_document_with_resources(
            document,
            identities,
            document_identity,
            viewport,
            surface,
            physical_width,
            physical_height,
            scale_numerator,
            scale_denominator,
            reasons,
            force,
            &[],
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_document_with_resources(
        &mut self,
        document: &mut HtmlDocument,
        identities: &IdentityRegistry,
        document_identity: ExperimentalDocumentIdentity,
        viewport: ViewportSpec,
        surface: RenderSurfaceId,
        physical_width: u32,
        physical_height: u32,
        scale_numerator: u32,
        scale_denominator: u32,
        reasons: FrameReasonSet,
        force: bool,
        component_resources: &[ComponentResourceUsage],
    ) -> Result<Option<CpuFrame>, RuntimeError> {
        let Some(prepared) = self.prepare_document_with_resources(
            document,
            identities,
            document_identity,
            viewport,
            surface,
            physical_width,
            physical_height,
            scale_numerator,
            scale_denominator,
            reasons,
            force,
            component_resources,
        )?
        else {
            return Ok(None);
        };
        let frame = self.render_prepared_cpu(&prepared)?;
        self.accept_prepared(&prepared);
        Ok(Some(frame))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_document_with_resources(
        &mut self,
        document: &mut HtmlDocument,
        identities: &IdentityRegistry,
        document_identity: ExperimentalDocumentIdentity,
        viewport: ViewportSpec,
        surface: RenderSurfaceId,
        physical_width: u32,
        physical_height: u32,
        scale_numerator: u32,
        scale_denominator: u32,
        mut reasons: FrameReasonSet,
        force: bool,
        component_resources: &[ComponentResourceUsage],
    ) -> Result<Option<PreparedRender>, RuntimeError> {
        PhysicalFrameSize::new(physical_width, physical_height)?;
        if scale_numerator == 0 || scale_denominator == 0 {
            return Err(RuntimeError::InvalidPackage(
                "renderer scale numerator and denominator must be nonzero".into(),
            ));
        }
        self.next_revision = self.next_revision.checked_add(1).ok_or_else(|| {
            RuntimeError::LimitExceeded("retained scene revision exhausted".into())
        })?;
        let candidate = build_retained_scene_with_resources(
            document,
            identities,
            document_identity,
            SceneRevision(self.next_revision),
            viewport,
            component_resources,
        )?;
        let previous = self.current_scene.as_deref();
        let delta = super::scene::diff_retained_scenes(previous, &candidate);
        let surface_changed = self.current_surface.is_some_and(|prior| prior != surface);
        let size = [
            viewport.logical_width,
            viewport.logical_height,
            physical_width,
            physical_height,
        ];
        let size_changed = self.current_size.is_some_and(|prior| prior != size);
        let scale = [scale_numerator, scale_denominator];
        let scale_changed = self.current_scale.is_some_and(|prior| prior != scale);
        if previous.is_none() {
            reasons.insert(FrameReason::InitialPresentation);
        }
        if surface_changed {
            reasons.insert(FrameReason::MappedTransition);
        }
        if size_changed {
            reasons.insert(FrameReason::SurfaceResize);
        }
        if scale_changed {
            reasons.insert(FrameReason::ScaleChange);
        }
        if !delta.resource_changes.is_empty() {
            reasons.insert(FrameReason::ResourceChange);
        }
        if delta
            .changes
            .iter()
            .any(|change| change.kinds.contains(&SceneChangeKind::Geometry))
        {
            reasons.insert(FrameReason::LayoutChange);
        }
        if !delta.is_empty() && reasons.is_empty() {
            reasons.insert(FrameReason::DocumentMutation);
        }
        if self.recovery_pending {
            reasons.insert(FrameReason::RendererRecovery);
        }
        if self.full_repaint_pending {
            reasons.insert(FrameReason::ExplicitInvalidation);
        }
        if delta.is_empty()
            && !surface_changed
            && !size_changed
            && !scale_changed
            && !self.recovery_pending
            && !self.full_repaint_pending
            && !force
        {
            return Ok(None);
        }

        let damage = if previous.is_none()
            || surface_changed
            || size_changed
            || scale_changed
            || self.recovery_pending
            || self.full_repaint_pending
        {
            DamageRegion::Full
        } else {
            DamageRegion::from_delta(previous, &candidate, &delta)
        };
        let scene = Arc::new(candidate);
        let plan = Arc::new(FramePlan {
            surface,
            document: document_identity,
            scene_revision: scene.revision,
            prior_scene_revision: previous.map(|scene| scene.revision),
            logical_width: viewport.logical_width,
            logical_height: viewport.logical_height,
            physical_width,
            physical_height,
            scale_numerator,
            scale_denominator,
            pixel_format: PixelFormat::PremultipliedRgba8,
            clear: true,
            scene: Arc::clone(&scene),
            delta,
            full_repaint: matches!(damage, DamageRegion::Full),
            damage,
            reasons,
            presentation_eligible: true,
        });
        let prepared = prepare_scene(document, plan.scene_revision, viewport)?;
        Ok(Some(PreparedRender {
            plan,
            prepared,
            scene,
            surface,
            size,
            scale,
        }))
    }

    pub(crate) fn render_prepared_cpu(
        &mut self,
        prepared: &PreparedRender,
    ) -> Result<CpuFrame, RuntimeError> {
        let plan = &prepared.plan;
        let target = RenderTarget {
            width: plan.physical_width,
            height: plan.physical_height,
            pixel_format: PixelFormat::PremultipliedRgba8,
        };
        let surface_changed = self
            .current_surface
            .is_some_and(|prior| prior != prepared.surface);
        let size_changed = self
            .current_size
            .is_some_and(|prior| prior != prepared.size);
        let scale_changed = self
            .current_scale
            .is_some_and(|prior| prior != prepared.scale);
        if surface_changed {
            if let Some(previous_surface) = self.current_surface {
                self.renderer.release_target(previous_surface);
            }
            self.renderer
                .create_target(prepared.surface, target)
                .map_err(runtime_backend_error)?;
        } else if !self.renderer.has_target(prepared.surface) {
            // Retained state may have advanced through a successful GPU
            // presentation before this presenter ever needed a CPU target.
            // Backend targets are intentionally independent from neutral
            // scene identity and must be created on the first CPU fallback.
            self.renderer
                .create_target(prepared.surface, target)
                .map_err(runtime_backend_error)?;
        } else if size_changed || scale_changed {
            self.renderer
                .resize_target(prepared.surface, target)
                .map_err(runtime_backend_error)?;
        }
        self.renderer
            .prepare(plan, prepared.prepared.clone())
            .map_err(runtime_backend_error)?;
        let result = self.renderer.render(plan, target).map_err(|error| {
            self.recovery_pending = error.recoverable;
            runtime_backend_error(error)
        })?;
        if result.scene_revision != plan.scene_revision
            || result.applied_damage != plan.damage
            || result.prepared_resources != prepared.scene.live_resources()
        {
            self.recovery_pending = true;
            return Err(RuntimeError::InvalidPackage(
                "renderer returned state that does not match the immutable frame plan".into(),
            ));
        }
        let physical_damage = logical_damage_to_physical(
            &plan.damage,
            plan.logical_width,
            plan.logical_height,
            plan.physical_width,
            plan.physical_height,
            plan.scale_numerator,
            plan.scale_denominator,
        );
        if !matches!(plan.damage, DamageRegion::Empty) && physical_damage.is_empty() {
            self.recovery_pending = true;
            return Err(RuntimeError::InvalidPackage(
                "nonempty logical damage converted to empty physical damage".into(),
            ));
        }
        let full_raster = result.full_raster;
        let pixels = self
            .renderer
            .readback(result)
            .map_err(runtime_backend_error)?;
        self.renderer
            .release_resources(&prepared.scene.live_resources())
            .map_err(runtime_backend_error)?;
        Ok(CpuFrame {
            plan: Arc::clone(plan),
            pixels,
            full_raster,
        })
    }

    pub(crate) fn accept_prepared(&mut self, prepared: &PreparedRender) {
        self.current_scene = Some(Arc::clone(&prepared.scene));
        self.current_surface = Some(prepared.surface);
        self.current_size = Some(prepared.size);
        self.current_scale = Some(prepared.scale);
        self.recovery_pending = false;
        self.full_repaint_pending = false;
    }

    #[cfg(feature = "gpu-renderer")]
    pub(crate) fn reject_prepared(&mut self, recoverable: bool) {
        self.recovery_pending |= recoverable;
    }

    pub(crate) fn request_full_repaint(&mut self) {
        self.full_repaint_pending = true;
    }

    #[cfg(feature = "gpu-renderer")]
    pub(crate) const fn diagnostic_scene_revision_sequence(&self) -> u64 {
        self.next_revision
    }

    #[cfg(test)]
    pub(crate) fn reset_backend(&mut self) -> Result<(), RuntimeError> {
        self.renderer.reset().map_err(runtime_backend_error)?;
        self.current_surface = None;
        self.current_size = None;
        self.current_scale = None;
        self.recovery_pending = true;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn current_scene(&self) -> Option<&Arc<RetainedScene>> {
        self.current_scene.as_ref()
    }
}

impl Drop for CpuRenderSession {
    fn drop(&mut self) {
        self.renderer.shutdown();
    }
}

pub(super) fn prepare_scene(
    document: &mut HtmlDocument,
    revision: SceneRevision,
    viewport: ViewportSpec,
) -> Result<CpuPreparedScene, RuntimeError> {
    let mut recording = Scene::new();
    let complete_source_graphic = crate::identity::author_slots(document)
        .into_iter()
        .filter_map(|slot| document.get_node(slot))
        .any(|node| {
            node.primary_styles()
                .is_some_and(|style| !style.get_effects().filter.0.is_empty())
        });
    // Blitz now records in viewport pixels. Keep the immutable recording
    // logical: the final target scale is applied exactly once at replay.
    let visual_zoom = document.viewport().scale_f64().recip();
    paint_scene_with_options(
        &mut recording,
        document,
        visual_zoom,
        viewport.logical_width,
        viewport.logical_height,
        0,
        0,
        PaintOptions {
            disable_culling: complete_source_graphic,
        },
    );
    if complete_source_graphic && visual_zoom != 1.0 {
        // Foreground effects recover the CSS transform from each pushed
        // layer. Blitz paints in viewport pixels, so factor the viewport
        // scale out of the layer's local geometry (and into its transform).
        // This leaves its painted clip unchanged and avoids mistaking the
        // recording zoom for a CSS scale when capturing SourceGraphic.
        for command in &mut recording.commands {
            if let anyrender::recording::RenderCommand::PushLayer(layer) = command
                && layer.filter.is_some()
            {
                layer.clip.apply_affine(Affine::scale(visual_zoom));
                layer.transform *= Affine::scale(document.viewport().scale_f64());
            }
        }
    }
    // Both ordinary and complete recordings can exhaust the pinned painter's
    // cumulative layer cap. It emits 1,025 managed pushes, then silently drops
    // later clips or effects. Reject at the sentinel push, conservatively
    // counting subdocument and direct mask/widget layers too. Short recordings
    // cannot overflow, so avoid scanning them altogether.
    const MAX_RECORDING_LAYERS: usize = 1_024;
    if recording.commands.len() > MAX_RECORDING_LAYERS
        && recording
            .commands
            .iter()
            .filter(|command| {
                matches!(
                    command,
                    anyrender::recording::RenderCommand::PushLayer(_)
                        | anyrender::recording::RenderCommand::PushClipLayer(_)
                        | anyrender::recording::RenderCommand::PushMaskLayer(_)
                )
            })
            .nth(MAX_RECORDING_LAYERS)
            .is_some()
    {
        let kind = if complete_source_graphic {
            "complete filter"
        } else {
            "paint"
        };
        return Err(RuntimeError::LimitExceeded(format!(
            "{kind} recording exceeds {MAX_RECORDING_LAYERS} layers"
        )));
    }
    Ok(CpuPreparedScene {
        revision,
        recording,
    })
}

fn runtime_backend_error(error: BackendError) -> RuntimeError {
    RuntimeError::InvalidPackage(format!("renderer backend failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    mod filter_bounds_tests {
        include!("cpu/filter_bounds_tests.rs");
    }
    use crate::identity::IdentityRegistry;
    use blitz_dom::{DocumentConfig, StyleThreading};
    use blitz_html::HtmlProvider;
    use blitz_traits::shell::{ColorScheme, Viewport};
    use std::time::Instant;

    fn document() -> HtmlDocument {
        test_document(
            "<!doctype html><html><head><style>body{margin:0}#box{width:40px;height:20px;background:#246}#copy{color:white}</style></head><body><div id=\"box\"><span id=\"copy\">hello</span></div></body></html>",
        )
    }

    fn test_document(html: &str) -> HtmlDocument {
        let mut document = HtmlDocument::from_html(
            html,
            DocumentConfig {
                viewport: Some(Viewport::new(100, 60, 1.0, ColorScheme::Dark)),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        document
    }

    fn render(
        session: &mut CpuRenderSession,
        document: &mut HtmlDocument,
        identities: &IdentityRegistry,
        force: bool,
    ) -> Result<Option<CpuFrame>, RuntimeError> {
        session.render_document(
            document,
            identities,
            ExperimentalDocumentIdentity { serial: 7 },
            ViewportSpec {
                logical_width: 100,
                logical_height: 60,
                ..ViewportSpec::default()
            },
            RenderSurfaceId {
                instance: 11,
                generation: 3,
            },
            100,
            60,
            120,
            120,
            FrameReasonSet::new(),
            force,
        )
    }

    #[test]
    fn cpu_fallback_target_never_narrows_an_out_of_range_dimension() {
        let surface = RenderSurfaceId {
            instance: 900,
            generation: 1,
        };
        let mut renderer = CpuReferenceRenderer::default();
        renderer
            .create_target(
                surface,
                RenderTarget {
                    width: 65_280,
                    height: 1,
                    pixel_format: PixelFormat::PremultipliedRgba8,
                },
            )
            .unwrap();
        for (width, height) in [(65_280, 1), (1, 65_532)] {
            let rect = kurbo::Rect::new(
                f64::from(width - 1),
                f64::from(height - 1),
                f64::from(width),
                f64::from(height),
            );
            let pixels = render_to_buffer::<VelloCpuImageRenderer, _>(
                |target| {
                    target.fill(
                        peniko::Fill::NonZero,
                        Affine::IDENTITY,
                        peniko::Color::from_rgb8(255, 0, 0),
                        None,
                        &rect,
                        anyrender::AntiAliasing::Enabled,
                    );
                },
                width,
                height,
            );
            assert_eq!(pixels.len(), width as usize * height as usize * 4);
            assert_eq!(
                &pixels[pixels.len() - 4..],
                &[255, 0, 0, 255],
                "fill {width}x{height}"
            );

            let image = peniko::ImageBrush::new(peniko::ImageData {
                data: peniko::Blob::from(vec![0, 255, 0, 255]),
                format: peniko::ImageFormat::Rgba8,
                alpha_type: peniko::ImageAlphaType::AlphaPremultiplied,
                width: 1,
                height: 1,
            });
            let pixels = render_to_buffer::<VelloCpuImageRenderer, _>(
                |target| {
                    target.draw_image(image.as_ref(), Affine::translate((rect.x0, rect.y0)));
                },
                width,
                height,
            );
            assert_eq!(
                &pixels[pixels.len() - 4..],
                &[0, 255, 0, 255],
                "raster {width}x{height}"
            );

            let pixels = render_to_buffer::<VelloCpuImageRenderer, _>(
                |target| {
                    target.draw_box_shadow(
                        Affine::IDENTITY,
                        &rect.into(),
                        kurbo::Vec2::ZERO,
                        0.0,
                        0.0,
                        peniko::Color::from_rgb8(0, 0, 255),
                        anyrender::BoxShadowKind::OutsetUnclipped,
                    );
                },
                width,
                height,
            );
            assert_eq!(
                &pixels[pixels.len() - 4..],
                &[0, 0, 255, 255],
                "rect/shadow {width}x{height}"
            );
        }
        for (width, height) in [
            (65_281, 1),
            (1, 65_533),
            (65_535, 1),
            (65_536, 1),
            (1, 65_536),
            (8_193, 8_193),
        ] {
            assert_eq!(
                renderer
                    .create_target(
                        surface,
                        RenderTarget {
                            width,
                            height,
                            pixel_format: PixelFormat::PremultipliedRgba8,
                        }
                    )
                    .unwrap_err()
                    .kind,
                BackendErrorKind::TargetAllocation
            );
            assert_eq!(renderer.targets[&surface].width, 65_280);
        }
    }

    #[test]
    fn invalid_physical_geometry_preserves_the_accepted_scene_and_revision_counter() {
        let mut document = document();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        let accepted = Arc::clone(session.current_scene().unwrap());
        let revision_counter = session.next_revision;
        assert!(matches!(
            session.prepare_document_with_resources(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 7 },
                ViewportSpec {
                    logical_width: 100,
                    logical_height: 60,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 11,
                    generation: 3
                },
                65_536,
                1,
                120,
                120,
                FrameReasonSet::new(),
                false,
                &[],
            ),
            Err(RuntimeError::LimitExceeded(_))
        ));
        assert!(Arc::ptr_eq(&accepted, session.current_scene().unwrap()));
        assert_eq!(session.next_revision, revision_counter);
    }

    fn render_html(html: &str, width: u32, height: u32) -> CpuFrame {
        render_html_scaled(html, width, height, width, height, 120, 120)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_html_scaled(
        html: &str,
        logical_width: u32,
        logical_height: u32,
        physical_width: u32,
        physical_height: u32,
        scale_numerator: u32,
        scale_denominator: u32,
    ) -> CpuFrame {
        let mut document = HtmlDocument::from_html(
            html,
            DocumentConfig {
                viewport: Some(Viewport::new(
                    logical_width,
                    logical_height,
                    1.0,
                    ColorScheme::Dark,
                )),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = IdentityRegistry::from_document(&document);
        CpuRenderSession::default()
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 19 },
                ViewportSpec {
                    logical_width,
                    logical_height,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 21,
                    generation: 1,
                },
                physical_width,
                physical_height,
                scale_numerator,
                scale_denominator,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap()
    }

    fn pixel(frame: &CpuFrame, width: usize, x: usize, y: usize) -> [u8; 4] {
        let offset = (y * width + x) * 4;
        frame.pixels[offset..offset + 4].try_into().unwrap()
    }

    // Compare every changed reference pixel against the same physical
    // damage supplied to partial replay and native presentation.
    fn assert_group_damage(initial: &str, selector: &str, style: &str) {
        let mut document = test_document(&format!(
            "<!doctype html><style>
                html,body{{margin:0}}
                section{{position:absolute;left:8px;top:8px;width:14px;height:20px}}
                div{{width:12px;height:12px;background:red}}
                {initial}
                </style><body><section><div></div></section></body>"
        ));
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        let first = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        let slot = document.query_selector(selector).unwrap().unwrap();
        document.mutate().set_attribute(
            slot,
            blitz_dom::QualName {
                prefix: None,
                ns: blitz_dom::Namespace::from(""),
                local: blitz_dom::LocalName::from("style"),
            },
            style,
        );
        document.resolve_at_time_origin();
        let second = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        let rects = logical_damage_to_physical(&second.plan.damage, 100, 60, 100, 60, 120, 120);
        assert!(first.pixels != second.pixels, "fixture did not change");
        assert_eq!(first.pixels.len(), 100 * 60 * 4);
        assert_eq!(second.pixels.len(), first.pixels.len());
        let before = first.pixels.as_chunks::<4>().0;
        let after = second.pixels.as_chunks::<4>().0;
        for (i, (before, after)) in before.iter().zip(after).enumerate() {
            if before != after {
                let x = i as u32 % 100;
                let y = i as u32 / 100;
                assert!(
                    rects.iter().any(|r| {
                        (r.x..r.x + r.width).contains(&x) && (r.y..r.y + r.height).contains(&y)
                    }),
                    "pixel ({x},{y}) outside damage {rects:?}"
                );
            }
        }
        assert!(!second.plan.full_repaint);
        assert!(
            render(&mut session, &mut document, &identities, false)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn hidpi_document_and_logical_recording_apply_surface_scale_only_once() {
        let html = "<!doctype html><style>html,body{margin:0;background:transparent}
            div{position:absolute;left:8px;top:8px;width:16px;height:12px;
                transform:translateX(8px);background:red;filter:brightness(0.5)}
            </style><div></div>";
        for (scale, numerator) in [(1.25, 150), (2.0, 240)] {
            let (width, height) = (100 * numerator / 120, 60 * numerator / 120);
            let control = render_html_scaled(html, 100, 60, width, height, numerator, 120);
            let mut document = test_document(html);
            document.set_viewport(Viewport::new(width, height, scale, ColorScheme::Dark));
            document.resolve_at_time_origin();
            let identities = IdentityRegistry::from_document(&document);
            let frame = CpuRenderSession::default()
                .render_document(
                    &mut document,
                    &identities,
                    ExperimentalDocumentIdentity { serial: 9 },
                    ViewportSpec {
                        logical_width: 100,
                        logical_height: 60,
                        scale_factor: scale,
                        ..ViewportSpec::default()
                    },
                    RenderSurfaceId {
                        instance: 1,
                        generation: 1,
                    },
                    width,
                    height,
                    numerator,
                    120,
                    FrameReasonSet::new(),
                    true,
                )
                .unwrap()
                .unwrap();
            assert_eq!(
                pixel(
                    &frame,
                    width as usize,
                    (20.0 * scale) as usize,
                    (12.0 * scale) as usize
                )[3],
                255
            );
            assert!(
                control.pixels == frame.pixels,
                "content must not be double-scaled at {scale}"
            );
        }
    }

    #[test]
    fn mask_only_style_change_damages_the_retained_group() {
        assert_group_damage(
            "section {mask-image:linear-gradient(black,black)}",
            "section",
            "mask-image:linear-gradient(transparent,transparent)",
        );
    }

    #[test]
    fn single_axis_overflow_clip_preserves_visible_orthogonal_content() {
        assert_group_damage(
            "section {overflow-x:clip;overflow-y:visible} div {position:relative;top:24px}",
            "div",
            "background:blue",
        );
    }

    #[test]
    fn hidden_paint_ancestor_does_not_expose_unpainted_control_hits() {
        let mut document = test_document(
            "<!doctype html><style>
            html,body{margin:0;background:black}
            section{visibility:hidden}
            button{visibility:visible;width:48px;height:24px;padding:0;border:0;background:red}
            </style><body><section><button></button></section></body>",
        );
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        let first = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        assert_eq!(pixel(&first, 100, 20, 12), [0, 0, 0, 255]);
        let button = document.query_selector("button").unwrap().unwrap();
        assert!(!crate::hit::control_hit_path(&document, 20.0, 12.0).contains(&button));
        let parent = document.query_selector("section").unwrap().unwrap();
        document.mutate().set_attribute(
            parent,
            blitz_dom::QualName {
                prefix: None,
                ns: blitz_dom::Namespace::from(""),
                local: blitz_dom::LocalName::from("style"),
            },
            "visibility:visible",
        );
        document.resolve_at_time_origin();
        let visible = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        assert_eq!(pixel(&visible, 100, 20, 12), [255, 0, 0, 255]);
        assert!(crate::hit::control_hit_path(&document, 20.0, 12.0).contains(&button));
    }

    #[test]
    fn hoisted_group_damage_follows_paint_parent_not_dom_overflow() {
        assert_group_damage(
            "section{position:relative;overflow:hidden}div{position:absolute;left:40px;z-index:1}",
            "div",
            "background:blue",
        );
    }

    #[test]
    fn transformed_group_damage_covers_changed_child() {
        assert_group_damage(
            "section{transform:translateX(64px);overflow:hidden}",
            "div",
            "background:blue",
        );
    }

    #[test]
    fn transformed_group_damage_covers_overflow_on_move() {
        assert_group_damage(
            "div{position:absolute;left:28px}",
            "section",
            "transform:translateX(40px)",
        );
        assert_group_damage(
            "section{transform:translateX(40px)}div{position:absolute;left:28px}",
            "section",
            "transform:none",
        );
    }

    #[test]
    fn transformed_group_damage_uses_local_outline_origin() {
        assert_group_damage(
            "section{left:40px;transform:scale(1.5);outline:3px solid red}",
            "section",
            "outline-color:blue",
        );
    }

    #[test]
    fn opacity_group_damage_covers_overflow_on_layer_change() {
        assert_group_damage("div{position:absolute;left:28px}", "section", "opacity:0.5");
        assert_group_damage(
            "section{opacity:0.5} div{position:absolute;left:28px}",
            "section",
            "opacity:1",
        );
    }

    #[test]
    fn reference_pixels_match_the_prior_direct_cpu_path() {
        let mut document = document();
        let identities = IdentityRegistry::from_document(&document);
        let expected = render_to_buffer::<VelloCpuImageRenderer, _>(
            |target| paint_scene(target, &mut document, 1.0, 100, 60, 0, 0),
            100,
            60,
        );
        let actual = render(
            &mut CpuRenderSession::default(),
            &mut document,
            &identities,
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(actual.pixels, expected);
        assert!(actual.full_raster);
        assert_eq!(actual.plan.damage, DamageRegion::Full);
    }

    #[test]
    fn cpu_color_filter_renders_the_recorded_source_graphic() {
        let mut document = HtmlDocument::from_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{width:20px;height:20px;background:rgb(64 128 192 / 50%);filter:brightness(2)}</style></head><body><div id=\"box\"></div></body></html>",
            DocumentConfig {
                viewport: Some(Viewport::new(40, 30, 1.0, ColorScheme::Dark)),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = IdentityRegistry::from_document(&document);
        let frame = CpuRenderSession::default()
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 9 },
                ViewportSpec {
                    logical_width: 40,
                    logical_height: 30,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 12,
                    generation: 1,
                },
                40,
                30,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap();
        let offset = (10 * 40 + 10) * 4;
        assert_eq!(&frame.pixels[offset..offset + 4], &[64, 128, 128, 128]);
    }

    #[test]
    fn ordered_repeated_nested_and_external_opacity_filters_are_distinct() {
        let prefix = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}";
        let suffix =
            "</style></head><body><div id=\"box\"><div id=\"child\"></div></div></body></html>";
        let forward = render_html(
            &format!(
                "{prefix}#box{{width:20px;height:20px;background:#4080c0;filter:brightness(2) contrast(.5)}}{suffix}"
            ),
            30,
            30,
        );
        let reverse = render_html(
            &format!(
                "{prefix}#box{{width:20px;height:20px;background:#4080c0;filter:contrast(.5) brightness(2)}}{suffix}"
            ),
            30,
            30,
        );
        assert_eq!(pixel(&forward, 30, 10, 10), [128, 191, 191, 255]);
        assert_eq!(pixel(&reverse, 30, 10, 10), [192, 255, 255, 255]);

        let repeated = render_html(
            &format!(
                "{prefix}#box{{width:20px;height:20px;background:#204060;filter:brightness(2) brightness(2)}}{suffix}"
            ),
            30,
            30,
        );
        assert_eq!(pixel(&repeated, 30, 10, 10), [128, 255, 255, 255]);

        let nested = render_html(
            &format!(
                "{prefix}#box{{width:20px;height:20px;filter:invert(1)}}#child{{width:20px;height:20px;background:#800000;filter:brightness(.5)}}{suffix}"
            ),
            30,
            30,
        );
        assert_eq!(pixel(&nested, 30, 10, 10), [191, 255, 255, 255]);

        let opacity = render_html(
            &format!(
                "{prefix}#box{{width:20px;height:20px;background:#ff0000;filter:opacity(.5);opacity:.5}}{suffix}"
            ),
            30,
            30,
        );
        assert_eq!(pixel(&opacity, 30, 10, 10), [64, 0, 0, 64]);
    }

    #[test]
    fn source_graphic_includes_box_shadow_and_excludes_parent_and_sibling_pixels() {
        let filtered = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#parent{width:30px;height:20px;background:#102030}#box{width:10px;height:10px;background:#ff0000;box-shadow:8px 0 0 rgb(0 0 0 / 50%);filter:invert(1)}#sibling{position:absolute;left:24px;top:0;width:6px;height:6px;background:#204060}</style></head><body><div id=\"parent\"><div id=\"box\"></div><div id=\"sibling\"></div></div></body></html>",
            40,
            30,
        );
        assert_eq!(pixel(&filtered, 40, 5, 5), [0, 255, 255, 255]);
        assert_eq!(pixel(&filtered, 40, 15, 5), [136, 144, 152, 255]);
        assert_eq!(pixel(&filtered, 40, 26, 3), [32, 64, 96, 255]);
        assert_eq!(pixel(&filtered, 40, 20, 15), [16, 32, 48, 255]);
    }

    #[test]
    fn external_clipping_and_transform_position_follow_color_filtering() {
        let frame = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#clip{position:absolute;left:2px;top:2px;width:10px;height:10px;overflow:hidden;border-radius:2px}#box{width:12px;height:12px;background:#204060;filter:invert(1);transform:translate(4px,3px)}</style></head><body><div id=\"clip\"><div id=\"box\"></div></div></body></html>",
            20,
            20,
        );
        assert_eq!(pixel(&frame, 20, 7, 7), [223, 191, 159, 255]);
        assert_eq!(pixel(&frame, 20, 3, 7), [0, 0, 0, 0]);
        assert_eq!(pixel(&frame, 20, 13, 7), [0, 0, 0, 0]);
        assert_eq!(pixel(&frame, 20, 7, 13), [0, 0, 0, 0]);
    }

    #[test]
    fn drop_shadow_uses_source_alpha_and_composites_below_the_source() {
        let frame = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:8px;top:8px;width:6px;height:6px;background:#ff0000;border-radius:3px;filter:drop-shadow(5px 0 0 rgb(0 0 255 / 50%))}</style></head><body><div id=\"box\"></div></body></html>",
            30,
            24,
        );
        assert_eq!(pixel(&frame, 30, 11, 11), [255, 0, 0, 255]);
        assert_eq!(pixel(&frame, 30, 16, 11), [0, 0, 128, 128]);
        assert_eq!(pixel(&frame, 30, 19, 8), [0, 0, 0, 0]);
    }

    #[test]
    fn drop_shadow_retains_off_target_source_samples_that_move_into_view() {
        let frame = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:-2px;top:6px;width:6px;height:6px;background:#ff0000;filter:drop-shadow(4px 0 0 black)}</style></head><body><div id=\"box\"></div></body></html>",
            20,
            18,
        );
        assert_eq!(pixel(&frame, 20, 5, 8), [0, 0, 0, 255]);
        assert_eq!(pixel(&frame, 20, 9, 8), [0, 0, 0, 0]);
    }

    #[test]
    fn drop_shadow_resolves_current_color_and_preserves_order_with_color_and_blur() {
        let prefix = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:10px;top:10px;width:8px;height:8px;background:#804020;color:#00ff00;filter:";
        let suffix = "}</style></head><body><div id=\"box\"></div></body></html>";
        let current_color = render_html(
            &format!("{prefix}drop-shadow(6px 0 0 currentColor){suffix}"),
            36,
            28,
        );
        assert_eq!(pixel(&current_color, 36, 21, 14), [0, 255, 0, 255]);

        for (left_filter, right_filter) in [
            (
                "opacity(.5) drop-shadow(6px 0 1px black)",
                "drop-shadow(6px 0 1px black) opacity(.5)",
            ),
            (
                "blur(1px) drop-shadow(6px 0 1px red)",
                "drop-shadow(6px 0 1px red) blur(1px)",
            ),
            (
                "brightness(2) drop-shadow(6px 0 1px rgb(32 64 96))",
                "drop-shadow(6px 0 1px rgb(32 64 96)) brightness(2)",
            ),
        ] {
            let left = render_html(&format!("{prefix}{left_filter}{suffix}"), 36, 28);
            let right = render_html(&format!("{prefix}{right_filter}{suffix}"), 36, 28);
            assert_ne!(
                left.pixels, right.pixels,
                "{left_filter} must differ from {right_filter}"
            );
        }
    }

    #[test]
    fn blur_renders_expanded_source_graphic_with_transparent_black_edges() {
        let frame = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:10px;top:10px;width:10px;height:10px;background:#ff0000;filter:blur(1px)}</style></head><body><div id=\"box\"></div></body></html>",
            30,
            30,
        );
        assert_eq!(pixel(&frame, 30, 6, 15), [0, 0, 0, 0]);
        let outside = pixel(&frame, 30, 8, 15);
        assert!(outside[0] > 0);
        assert_eq!(outside[1], 0);
        assert_eq!(outside[2], 0);
        assert_eq!(outside[0], outside[3]);
        assert_eq!(pixel(&frame, 30, 15, 15), [255, 0, 0, 255]);
        assert_eq!(pixel(&frame, 30, 23, 15), [0, 0, 0, 0]);
    }

    #[test]
    fn color_blur_order_and_repeated_blur_remain_observable() {
        let prefix = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:10px;top:10px;width:10px;height:10px;background:#c04020;filter:";
        let suffix = "}</style></head><body><div id=\"box\"></div></body></html>";
        let before = render_html(&format!("{prefix}brightness(2) blur(1px){suffix}"), 30, 30);
        let after = render_html(&format!("{prefix}blur(1px) brightness(2){suffix}"), 30, 30);
        let once = render_html(&format!("{prefix}blur(1px){suffix}"), 30, 30);
        let twice = render_html(&format!("{prefix}blur(1px) blur(1px){suffix}"), 30, 30);
        assert_ne!(before.pixels, after.pixels);
        assert_ne!(once.pixels, twice.pixels);
        assert!(pixel(&twice, 30, 7, 15)[3] > pixel(&once, 30, 7, 15)[3]);
    }

    #[test]
    fn nested_blur_executes_inside_out_and_reuses_spatial_scratch() {
        let html = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#parent{position:absolute;left:8px;top:8px;width:20px;height:20px;filter:blur(2px)}#child{margin:5px;width:10px;height:10px;background:#ff8040;filter:blur(1px)}</style></head><body><div id=\"parent\"><div id=\"child\"></div></div></body></html>";
        let mut document = HtmlDocument::from_html(
            html,
            DocumentConfig {
                viewport: Some(Viewport::new(40, 40, 1.0, ColorScheme::Dark)),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        let first = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 41 },
                ViewportSpec {
                    logical_width: 40,
                    logical_height: 40,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 42,
                    generation: 1,
                },
                40,
                40,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap();
        assert_eq!(session.renderer.last_effect_statistics.layer_creations, 2);
        assert_eq!(session.renderer.last_effect_statistics.blur_stages, 2);
        assert_eq!(
            session.renderer.last_effect_statistics.gaussian_blur_stages,
            1
        );
        assert_eq!(
            session
                .renderer
                .last_effect_statistics
                .three_box_blur_stages,
            1
        );
        assert!(session.renderer.last_effect_statistics.blur_scratch_bytes > 0);
        assert!(pixel(&first, 40, 12, 18)[3] > 0);

        let repeated = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 41 },
                ViewportSpec {
                    logical_width: 40,
                    logical_height: 40,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 42,
                    generation: 1,
                },
                40,
                40,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap();
        assert_eq!(first.pixels, repeated.pixels);
        assert!(
            session
                .renderer
                .last_effect_statistics
                .blur_scratch_replacements
                >= 2
        );
    }

    #[test]
    fn nested_drop_shadows_execute_inside_out_with_independent_layers() {
        let html = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#parent{position:absolute;left:8px;top:8px;width:24px;height:20px;filter:drop-shadow(4px 0 1px red)}#child{margin:5px;width:10px;height:10px;background:#80c040;filter:drop-shadow(-3px 0 1px blue)}</style></head><body><div id=\"parent\"><div id=\"child\"></div></div></body></html>";
        let mut document = HtmlDocument::from_html(
            html,
            DocumentConfig {
                viewport: Some(Viewport::new(44, 36, 1.0, ColorScheme::Dark)),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        let render = |session: &mut CpuRenderSession, document: &mut HtmlDocument| {
            session
                .render_document(
                    document,
                    &identities,
                    ExperimentalDocumentIdentity { serial: 47 },
                    ViewportSpec {
                        logical_width: 44,
                        logical_height: 36,
                        ..ViewportSpec::default()
                    },
                    RenderSurfaceId {
                        instance: 48,
                        generation: 1,
                    },
                    44,
                    36,
                    120,
                    120,
                    FrameReasonSet::new(),
                    true,
                )
                .unwrap()
                .unwrap()
        };
        let first = render(&mut session, &mut document);
        assert_eq!(
            session.renderer.last_effect_statistics.drop_shadow_stages,
            2
        );
        assert_eq!(
            session.renderer.last_effect_statistics.shadow_blur_stages,
            2
        );
        assert!(session.renderer.last_effect_statistics.shadow_mask_pixels > 0);
        assert!(session.renderer.last_effect_statistics.shadow_scratch_bytes > 0);
        assert!(
            first
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[0] > 0)
        );
        assert!(
            first
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[2] > 0)
        );

        let second = render(&mut session, &mut document);
        assert_eq!(first.pixels, second.pixels);
        assert!(
            session
                .renderer
                .last_effect_statistics
                .shadow_mask_replacements
                >= 2
        );
    }

    #[test]
    fn drop_shadow_precedes_external_clip_opacity_and_transform() {
        let clipped = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#clip{position:absolute;left:5px;top:5px;width:12px;height:12px;overflow:hidden;border-radius:2px}#box{margin:2px;width:6px;height:6px;background:#ff0000;filter:drop-shadow(8px 0 0 blue)}</style></head><body><div id=\"clip\"><div id=\"box\"></div></div></body></html>",
            28,
            24,
        );
        assert_eq!(pixel(&clipped, 28, 4, 10), [0, 0, 0, 0]);
        assert!(pixel(&clipped, 28, 15, 10)[2] > 0);
        assert_eq!(pixel(&clipped, 28, 18, 10), [0, 0, 0, 0]);

        let transformed = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:2px;top:8px;width:6px;height:6px;background:#4080c0;filter:drop-shadow(7px 0 0 red);opacity:.5;transform:translateX(10px)}</style></head><body><div id=\"box\"></div></body></html>",
            34,
            24,
        );
        assert_eq!(pixel(&transformed, 34, 9, 11), [0, 0, 0, 0]);
        let source = pixel(&transformed, 34, 15, 11);
        assert!(source[3] >= 126 && source[3] <= 128);
        let shadow = pixel(&transformed, 34, 22, 11);
        assert!(shadow[0] >= 126 && shadow[0] <= 128);
        assert_eq!(shadow[1], 0);
        assert_eq!(shadow[2], 0);
    }

    #[test]
    fn drop_shadow_is_deterministic_at_supported_fractional_scales() {
        let html = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:8px;top:8px;width:8px;height:8px;background:rgb(255 96 32 / 75%);filter:drop-shadow(3.5px -1.5px 1.25px rgb(32 128 255 / 60%))}</style></head><body><div id=\"box\"></div></body></html>";
        for (numerator, physical) in [(120_u32, 32_u32), (150, 40), (180, 48)] {
            let first = render_html_scaled(html, 32, 32, physical, physical, numerator, 120);
            let second = render_html_scaled(html, 32, 32, physical, physical, numerator, 120);
            assert_eq!(first.pixels, second.pixels);
            assert!(
                first
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[2] > pixel[0])
            );
            assert!(
                first
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[0] <= pixel[3]
                        && pixel[1] <= pixel[3]
                        && pixel[2] <= pixel[3])
            );
        }
    }

    #[test]
    fn equal_blur_layers_reuse_scratch_without_pixel_leakage() {
        let html = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}.box{position:absolute;top:10px;width:8px;height:8px;filter:blur(1px)}#red{left:8px;background:#ff0000}#blue{left:28px;background:#0000ff}</style></head><body><div id=\"red\" class=\"box\"></div><div id=\"blue\" class=\"box\"></div></body></html>";
        let mut document = HtmlDocument::from_html(
            html,
            DocumentConfig {
                viewport: Some(Viewport::new(48, 28, 1.0, ColorScheme::Dark)),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        let frame = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 43 },
                ViewportSpec {
                    logical_width: 48,
                    logical_height: 28,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 44,
                    generation: 1,
                },
                48,
                28,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap();
        assert_eq!(session.renderer.last_effect_statistics.blur_stages, 2);
        assert_eq!(
            session.renderer.last_effect_statistics.blur_scratch_reuses,
            1
        );
        let red = pixel(&frame, 48, 12, 14);
        let blue = pixel(&frame, 48, 32, 14);
        assert!(red[0] > 0 && red[2] == 0);
        assert!(blue[2] > 0 && blue[0] == 0);
    }

    #[test]
    fn blur_precedes_external_clip_opacity_and_transform() {
        let clipped = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#clip{position:absolute;left:5px;top:5px;width:10px;height:10px;overflow:hidden;border-radius:2px}#box{margin:2px;width:6px;height:6px;background:#ff0000;filter:blur(3px)}</style></head><body><div id=\"clip\"><div id=\"box\"></div></div></body></html>",
            24,
            24,
        );
        assert_eq!(pixel(&clipped, 24, 4, 10), [0, 0, 0, 0]);
        assert!(pixel(&clipped, 24, 5, 10)[3] > 0);
        assert_eq!(pixel(&clipped, 24, 15, 10), [0, 0, 0, 0]);

        let transformed = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:2px;top:8px;width:6px;height:6px;background:#4080c0;filter:blur(1px);opacity:.5;transform:translateX(10px)}</style></head><body><div id=\"box\"></div></body></html>",
            28,
            24,
        );
        assert_eq!(pixel(&transformed, 28, 5, 11), [0, 0, 0, 0]);
        let center = pixel(&transformed, 28, 15, 11);
        assert!(center[3] >= 126 && center[3] <= 128);
        assert!(center[0] <= center[3]);
        assert!(center[1] <= center[3]);
        assert!(center[2] <= center[3]);
    }

    #[test]
    fn blur_includes_existing_box_shadow_in_source_graphic() {
        let without_shadow = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:8px;top:8px;width:8px;height:8px;background:#ff0000;filter:blur(1px)}</style></head><body><div id=\"box\"></div></body></html>",
            32,
            24,
        );
        let with_shadow = render_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:8px;top:8px;width:8px;height:8px;background:#ff0000;box-shadow:8px 0 0 rgb(0 0 255 / 80%);filter:blur(1px)}</style></head><body><div id=\"box\"></div></body></html>",
            32,
            24,
        );
        assert_eq!(pixel(&without_shadow, 32, 20, 12), [0, 0, 0, 0]);
        let shadow = pixel(&with_shadow, 32, 20, 12);
        assert!(shadow[2] > 0);
        assert!(shadow[2] <= shadow[3]);
    }

    #[test]
    fn blur_is_deterministic_and_conservative_at_supported_fractional_scales() {
        let html = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{position:absolute;left:8px;top:8px;width:8px;height:8px;background:rgb(255 96 32 / 75%);filter:blur(1.25px)}</style></head><body><div id=\"box\"></div></body></html>";
        for (numerator, physical) in [(120_u32, 32_u32), (150, 40), (180, 48)] {
            let first = render_html_scaled(html, 32, 32, physical, physical, numerator, 120);
            let second = render_html_scaled(html, 32, 32, physical, physical, numerator, 120);
            assert_eq!(first.pixels, second.pixels);
            assert!(
                first
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[0] <= pixel[3]
                        && pixel[1] <= pixel[3]
                        && pixel[2] <= pixel[3])
            );
            let scale = f64::from(numerator) / 120.0;
            let fringe_x = (6.0 * scale).floor() as usize;
            let center_y = (12.0 * scale).floor() as usize;
            assert!(pixel(&first, physical as usize, fringe_x, center_y)[3] > 0);
        }
    }

    #[test]
    fn approved_blur_sigma_profile_is_byte_deterministic() {
        for sigma in [0.0_f64, 0.5, 1.0, 1.999, 2.0, 4.0, 8.0, 16.0, 64.0] {
            let dimension = if sigma == 64.0 { 160 } else { 48 };
            let box_size = if sigma == 64.0 { 80 } else { 8 };
            let position = dimension / 2 - box_size / 2;
            let html = format!(
                "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}#box{{position:absolute;left:{position}px;top:{position}px;width:{box_size}px;height:{box_size}px;background:rgb(255 128 64 / 75%);filter:blur({sigma}px)}}</style></head><body><div id=\"box\"></div></body></html>"
            );
            let first = render_html(&html, dimension, dimension);
            let second = render_html(&html, dimension, dimension);
            assert_eq!(first.pixels, second.pixels, "sigma={sigma}");
            assert!(
                first
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] > 0),
                "sigma={sigma}"
            );
            assert!(
                first
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[0] <= pixel[3]
                        && pixel[1] <= pixel[3]
                        && pixel[2] <= pixel[3]),
                "sigma={sigma}"
            );
        }
    }

    #[test]
    fn oversized_blur_layer_fails_instead_of_painting_unfiltered_content() {
        let mut document = HtmlDocument::from_html(
            "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{width:4097px;height:1px;background:#ff0000;filter:blur(1px)}</style></head><body><div id=\"box\"></div></body></html>",
            DocumentConfig {
                viewport: Some(Viewport::new(4097, 8, 1.0, ColorScheme::Dark)),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = IdentityRegistry::from_document(&document);
        let error = CpuRenderSession::default()
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 45 },
                ViewportSpec {
                    logical_width: 4097,
                    logical_height: 8,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 46,
                    generation: 1,
                },
                4097,
                8,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("CPU effect layer exceeds the dimension limit"),
            "{error}"
        );
    }

    #[test]
    fn identity_filters_skip_effect_images_and_scratch_is_reused_then_reset() {
        let html = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{width:20px;height:20px;background:#204060;filter:brightness(1)}</style></head><body><div id=\"box\"></div></body></html>";
        let mut document = HtmlDocument::from_html(
            html,
            DocumentConfig {
                viewport: Some(Viewport::new(30, 30, 1.0, ColorScheme::Dark)),
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        document.set_incremental_layout(true);
        document.resolve_at_time_origin();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        let identity_started = Instant::now();
        let frame = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 23 },
                ViewportSpec {
                    logical_width: 30,
                    logical_height: 30,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 24,
                    generation: 1,
                },
                30,
                30,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap();
        let identity_us = identity_started.elapsed().as_micros();
        assert_eq!(pixel(&frame, 30, 10, 10), [32, 64, 96, 255]);
        assert_eq!(
            session.renderer.last_effect_statistics.identity_fast_paths,
            1
        );
        assert_eq!(session.renderer.last_effect_statistics.layer_creations, 0);

        let box_node = document.query_selector("#box").unwrap().unwrap();
        document.mutate().set_attribute(
            box_node,
            blitz_dom::QualName {
                prefix: None,
                ns: blitz_dom::Namespace::from(""),
                local: blitz_dom::LocalName::from("style"),
            },
            "background:#402010;filter:invert(1)",
        );
        document.resolve_at_time_origin();
        let allocation_started = Instant::now();
        let changed = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 23 },
                ViewportSpec {
                    logical_width: 30,
                    logical_height: 30,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 24,
                    generation: 1,
                },
                30,
                30,
                120,
                120,
                FrameReasonSet::new(),
                false,
            )
            .unwrap()
            .unwrap();
        let allocation_us = allocation_started.elapsed().as_micros();
        assert_eq!(pixel(&changed, 30, 10, 10), [191, 223, 239, 255]);
        assert_eq!(session.renderer.last_effect_statistics.layer_creations, 1);
        assert_eq!(session.renderer.last_effect_statistics.layer_reuses, 0);

        let reuse_started = Instant::now();
        let repeated = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 23 },
                ViewportSpec {
                    logical_width: 30,
                    logical_height: 30,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 24,
                    generation: 1,
                },
                30,
                30,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap();
        let reuse_us = reuse_started.elapsed().as_micros();
        assert_eq!(repeated.pixels, changed.pixels);
        assert_eq!(session.renderer.last_effect_statistics.layer_reuses, 1);
        eprintln!(
            "cpu_color_filter_measurement identity_us={identity_us} allocation_us={allocation_us} reuse_us={reuse_us}"
        );

        session.reset_backend().unwrap();
        let reset = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 23 },
                ViewportSpec {
                    logical_width: 30,
                    logical_height: 30,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 24,
                    generation: 1,
                },
                30,
                30,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap();
        assert_eq!(reset.pixels, changed.pixels);
        assert_eq!(session.renderer.last_effect_statistics.layer_reuses, 0);
    }

    #[test]
    fn document_replacement_clears_a_reused_effect_target() {
        fn filtered_document(color: &str) -> HtmlDocument {
            let mut document = HtmlDocument::from_html(
                &format!(
                    "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}#box{{width:20px;height:20px;background:{color};filter:invert(1)}}</style></head><body><div id=\"box\"></div></body></html>"
                ),
                DocumentConfig {
                    viewport: Some(Viewport::new(30, 30, 1.0, ColorScheme::Dark)),
                    html_parser_provider: Some(Arc::new(HtmlProvider)),
                    style_threading: StyleThreading::Sequential,
                    ..Default::default()
                },
            );
            document.set_incremental_layout(true);
            document.resolve_at_time_origin();
            document
        }

        let mut first_document = filtered_document("#ff0000");
        let first_identities = IdentityRegistry::from_document(&first_document);
        let mut session = CpuRenderSession::default();
        let first = session
            .render_document(
                &mut first_document,
                &first_identities,
                ExperimentalDocumentIdentity { serial: 31 },
                ViewportSpec {
                    logical_width: 30,
                    logical_height: 30,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 26,
                    generation: 1,
                },
                30,
                30,
                120,
                120,
                FrameReasonSet::new(),
                true,
            )
            .unwrap()
            .unwrap();
        assert_eq!(pixel(&first, 30, 10, 10), [0, 255, 255, 255]);

        let mut second_document = filtered_document("#00ff00");
        let second_identities = IdentityRegistry::from_document(&second_document);
        let second = session
            .render_document(
                &mut second_document,
                &second_identities,
                ExperimentalDocumentIdentity { serial: 32 },
                ViewportSpec {
                    logical_width: 30,
                    logical_height: 30,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 26,
                    generation: 1,
                },
                30,
                30,
                120,
                120,
                FrameReasonSet::new(),
                false,
            )
            .unwrap()
            .unwrap();
        assert_eq!(pixel(&second, 30, 10, 10), [255, 0, 255, 255]);
        assert!(second.plan.delta.full_scene_replacement);
        assert_eq!(session.renderer.last_effect_statistics.layer_reuses, 1);
    }

    #[test]
    fn color_filters_preserve_pixels_at_supported_fractional_scales() {
        let html = "<!doctype html><html><head><style>html,body{margin:0;background:transparent}#box{width:20px;height:20px;background:#204060;filter:invert(1)}</style></head><body><div id=\"box\"></div></body></html>";
        for (numerator, physical) in [(120_u32, 30_u32), (150, 38), (180, 45)] {
            let mut document = HtmlDocument::from_html(
                html,
                DocumentConfig {
                    viewport: Some(Viewport::new(30, 30, 1.0, ColorScheme::Dark)),
                    html_parser_provider: Some(Arc::new(HtmlProvider)),
                    style_threading: StyleThreading::Sequential,
                    ..Default::default()
                },
            );
            document.set_incremental_layout(true);
            document.resolve_at_time_origin();
            let identities = IdentityRegistry::from_document(&document);
            let frame = CpuRenderSession::default()
                .render_document(
                    &mut document,
                    &identities,
                    ExperimentalDocumentIdentity {
                        serial: u64::from(numerator),
                    },
                    ViewportSpec {
                        logical_width: 30,
                        logical_height: 30,
                        ..ViewportSpec::default()
                    },
                    RenderSurfaceId {
                        instance: 25,
                        generation: u64::from(numerator),
                    },
                    physical,
                    physical,
                    numerator,
                    120,
                    FrameReasonSet::new(),
                    true,
                )
                .unwrap()
                .unwrap();
            assert_eq!(
                frame.pixels.len(),
                physical as usize * physical as usize * 4
            );
            assert_eq!(
                pixel(&frame, physical as usize, 10, 10),
                [223, 191, 159, 255]
            );
            assert_eq!(frame.plan.damage, DamageRegion::Full);
        }
    }

    #[test]
    fn no_op_is_suppressed_and_text_update_retains_scene_identity() {
        let mut document = document();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        let initial = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        assert!(
            render(&mut session, &mut document, &identities, false)
                .unwrap()
                .is_none()
        );

        let copy = document.query_selector("#copy").unwrap().unwrap();
        let text = document.get_node(copy).unwrap().children[0];
        let old_id = initial
            .plan
            .scene
            .nodes
            .iter()
            .find(|node| node.id.dom.is_some_and(|identity| identity.slot == text))
            .unwrap()
            .id;
        document.mutate().set_node_text(text, "updated");
        document.resolve_at_time_origin();
        let updated = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        let change = updated
            .plan
            .delta
            .changes
            .iter()
            .find(|change| change.id == old_id)
            .expect("retained text change");
        assert!(change.kinds.contains(&super::super::SceneChangeKind::Paint));
        assert_eq!(
            updated.plan.scene.node(old_id).map(|node| node.id),
            Some(old_id)
        );
        assert!(!updated.plan.delta.full_scene_replacement);
    }

    #[test]
    fn requested_full_repaint_does_not_enter_renderer_recovery() {
        let mut document = document();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();

        session.request_full_repaint();
        let repainted = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .expect("requested repaint");

        assert!(repainted.plan.delta.is_empty());
        assert_eq!(repainted.plan.damage, DamageRegion::Full);
        assert!(
            repainted
                .plan
                .reasons
                .contains(&FrameReason::ExplicitInvalidation)
        );
        assert!(
            !repainted
                .plan
                .reasons
                .contains(&FrameReason::RendererRecovery)
        );
    }

    #[test]
    fn scale_surface_and_recovery_changes_force_bounded_full_plans() {
        let mut document = document();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();
        render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        let scaled = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 7 },
                ViewportSpec {
                    logical_width: 100,
                    logical_height: 60,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 11,
                    generation: 4,
                },
                150,
                90,
                180,
                120,
                FrameReasonSet::new(),
                false,
            )
            .unwrap()
            .unwrap();
        assert_eq!(scaled.plan.damage, DamageRegion::Full);
        assert!(scaled.plan.reasons.contains(&FrameReason::ScaleChange));
        assert!(scaled.plan.reasons.contains(&FrameReason::MappedTransition));

        session.reset_backend().unwrap();
        let recovered = session
            .render_document(
                &mut document,
                &identities,
                ExperimentalDocumentIdentity { serial: 7 },
                ViewportSpec {
                    logical_width: 100,
                    logical_height: 60,
                    ..ViewportSpec::default()
                },
                RenderSurfaceId {
                    instance: 11,
                    generation: 4,
                },
                150,
                90,
                180,
                120,
                FrameReasonSet::new(),
                false,
            )
            .unwrap()
            .unwrap();
        assert!(
            recovered
                .plan
                .reasons
                .contains(&FrameReason::RendererRecovery)
        );
        assert_eq!(recovered.plan.damage, DamageRegion::Full);
    }

    #[test]
    fn frame_plan_diagnostics_are_deterministic_and_native_object_free() {
        let mut left_document = document();
        let mut right_document = document();
        let left_identities = IdentityRegistry::from_document(&left_document);
        let right_identities = IdentityRegistry::from_document(&right_document);
        let left = render(
            &mut CpuRenderSession::default(),
            &mut left_document,
            &left_identities,
            false,
        )
        .unwrap()
        .unwrap();
        let right = render(
            &mut CpuRenderSession::default(),
            &mut right_document,
            &right_identities,
            false,
        )
        .unwrap()
        .unwrap();
        let left_json = left.plan.deterministic_json().unwrap();
        assert_eq!(left_json, right.plan.deterministic_json().unwrap());
        let text = std::str::from_utf8(&left_json).unwrap();
        for forbidden in ["wl_surface", "PipeWire", "D-Bus", "0x"] {
            assert!(!text.contains(forbidden));
        }
    }

    #[test]
    fn retained_renderer_measurement_probe_is_bounded() {
        let mut document = document();
        let identities = IdentityRegistry::from_document(&document);
        let mut session = CpuRenderSession::default();

        let started = Instant::now();
        let initial = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        let initial_us = started.elapsed().as_micros();

        let started = Instant::now();
        for _ in 0..1_000 {
            assert!(
                render(&mut session, &mut document, &identities, false)
                    .unwrap()
                    .is_none()
            );
        }
        let noop_1000_us = started.elapsed().as_micros();

        let copy = document.query_selector("#copy").unwrap().unwrap();
        let text = document.get_node(copy).unwrap().children[0];
        document.mutate().set_node_text(text, "measurement");
        document.resolve_at_time_origin();
        let started = Instant::now();
        let update = render(&mut session, &mut document, &identities, false)
            .unwrap()
            .unwrap();
        let text_update_us = started.elapsed().as_micros();

        let started = Instant::now();
        let physical = logical_damage_to_physical(&update.plan.damage, 100, 60, 150, 90, 180, 120);
        let damage_us = started.elapsed().as_micros();

        assert!(!initial.plan.scene.nodes.is_empty());
        assert!(!update.plan.delta.changes.is_empty());
        assert!(!physical.is_empty());
        eprintln!(
            "renderer_r1_measurement initial_us={initial_us} noop_1000_us={noop_1000_us} text_update_us={text_update_us} damage_us={damage_us} nodes={} resources={} delta_changes={}",
            initial.plan.scene.nodes.len(),
            initial.plan.scene.resources.len(),
            update.plan.delta.changes.len(),
        );
    }
}
