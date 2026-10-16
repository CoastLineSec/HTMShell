//! Physical-GPU pixel checks for complete, bounded foreground filter inputs.
//!
//! Padded-viewport controls use the same Vello execution path, so these compare
//! clipping/replay boundaries without introducing CPU rasterizer differences.

use super::{GpuCoverage, GpuPreparedScene, VelloOffscreenRenderer, collect_effect_plans, wgpu};
use crate::ExperimentalDocumentIdentity;
use crate::identity::IdentityRegistry;
use crate::model::ViewportSpec;
use crate::render::{
    DamageRegion, FramePlan, FrameReason, FrameReasonSet, PixelFormat, RenderSurfaceId,
    RenderTarget, Renderer, SceneDelta, SceneRevision, build_retained_scene,
};
use blitz_dom::{DocumentConfig, StyleThreading};
use blitz_html::{HtmlDocument, HtmlProvider};
use blitz_traits::shell::{ColorScheme, Viewport};
use kurbo::Affine;
use std::sync::Arc;

fn subject_html(left: i32, top: i32, filter: &str, child_filter: Option<&str>) -> String {
    let content = child_filter.map_or_else(String::new, |child_filter| {
        format!("<div style=\"width:16px;height:16px;background:red;filter:{child_filter}\"></div>")
    });
    let background = if child_filter.is_some() {
        "transparent"
    } else {
        "red"
    };
    format!(
        "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}#subject{{position:absolute;left:{left}px;top:{top}px;width:16px;height:16px;background:{background};filter:{filter}}}</style></head><body><div id=\"subject\">{content}</div></body></html>"
    )
}

fn fixture(html: &str, logical: u32, numerator: u32) -> (FramePlan, GpuPreparedScene) {
    let viewport = ViewportSpec {
        logical_width: logical,
        logical_height: logical,
        ..ViewportSpec::default()
    };
    let mut document = HtmlDocument::from_html(
        html,
        DocumentConfig {
            viewport: Some(Viewport::new(logical, logical, 1.0, ColorScheme::Dark)),
            html_parser_provider: Some(Arc::new(HtmlProvider)),
            style_threading: StyleThreading::Sequential,
            ..DocumentConfig::default()
        },
    );
    document.set_incremental_layout(true);
    document.resolve(0.0);
    let identity = ExperimentalDocumentIdentity { serial: 98_601 };
    let revision = SceneRevision(1);
    let identities = IdentityRegistry::from_document(&document);
    let scene = build_retained_scene(&document, &identities, identity, revision, viewport).unwrap();
    let effect_plans = collect_effect_plans(&scene);
    assert!(!effect_plans.is_empty(), "a foreground filter is required");
    let recording = crate::render::cpu::prepare_scene(&mut document, revision, viewport).unwrap();
    let prepared =
        GpuPreparedScene::from_cpu(identity, recording, scene.live_resources(), effect_plans);
    let physical = logical * numerator / 120;
    let plan = FramePlan {
        surface: RenderSurfaceId {
            instance: 98_601,
            generation: 1,
        },
        document: identity,
        scene_revision: revision,
        prior_scene_revision: None,
        logical_width: logical,
        logical_height: logical,
        physical_width: physical,
        physical_height: physical,
        scale_numerator: numerator,
        scale_denominator: 120,
        pixel_format: PixelFormat::PremultipliedRgba8,
        clear: true,
        scene: Arc::new(scene),
        delta: SceneDelta {
            from_revision: None,
            to_revision: revision,
            changes: Vec::new(),
            resource_changes: Vec::new(),
            full_scene_replacement: true,
            unchanged_nodes: 0,
        },
        damage: DamageRegion::Full,
        reasons: FrameReasonSet::from([FrameReason::InitialPresentation]),
        full_repaint: true,
        presentation_eligible: true,
    };
    assert_eq!(
        VelloOffscreenRenderer::coverage(&plan).unwrap(),
        GpuCoverage::Native
    );
    (plan, prepared)
}

fn render(
    renderer: &mut VelloOffscreenRenderer,
    plan: &FramePlan,
    prepared: GpuPreparedScene,
) -> Vec<u8> {
    let target = RenderTarget {
        width: plan.physical_width,
        height: plan.physical_height,
        pixel_format: plan.pixel_format,
    };
    renderer.create_target(plan.surface, target).unwrap();
    renderer.prepare(plan, prepared).unwrap();
    let result = renderer.render(plan, target).unwrap();
    let pixels = renderer.readback(result).unwrap();
    renderer.release_target(plan.surface);
    assert_eq!(renderer.statistics().fallback_requests, 0);
    pixels
}

fn render_html(
    renderer: &mut VelloOffscreenRenderer,
    html: &str,
    logical: u32,
    numerator: u32,
) -> Vec<u8> {
    let (plan, prepared) = fixture(html, logical, numerator);
    render(renderer, &plan, prepared)
}

fn pixel(pixels: &[u8], width: usize, x: usize, y: usize) -> &[u8] {
    let start = (y * width + x) * 4;
    &pixels[start..start + 4]
}

fn assert_translated_crop(
    actual: &[u8],
    control: &[u8],
    numerator: u32,
    delta_x: i32,
    delta_y: i32,
    label: &str,
) {
    let width = (64 * numerator / 120) as usize;
    let control_width = (128 * numerator / 120) as usize;
    let delta_x = delta_x * numerator as i32 / 120;
    let delta_y = delta_y * numerator as i32 / 120;
    let mut contributing_pixels = 0;
    for y in 0..width {
        for x in 0..width {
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
                &[0; 4]
            };
            assert_eq!(
                pixel(actual, width, x, y),
                expected,
                "{label}: crop at ({x},{y}), scale={numerator}/120"
            );
            contributing_pixels += usize::from(expected[3] != 0);
        }
    }
    assert!(
        contributing_pixels > 0,
        "{label}: control must spill into view"
    );
}

fn physical_renderer() -> VelloOffscreenRenderer {
    let renderer = VelloOffscreenRenderer::new(false).expect("compatible physical GPU adapter");
    assert_ne!(renderer.info().device_type, "Cpu", "physical GPU required");
    eprintln!("complete filter bounds adapter={:?}", renderer.info());
    renderer
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_offscreen_filter_inputs_match_padded_viewport_crop() {
    let mut renderer = physical_renderer();
    let cases = [
        (-8, 24, "blur(4px)", None),
        (56, 24, "blur(4px)", None),
        (-24, 24, "blur(8px)", None),
        (24, -24, "blur(8px)", None),
        (-40, 24, "drop-shadow(48px 0 0 blue)", Some("blur(1px)")),
        (-24, 24, "blur(8px)", Some("blur(2px)")),
    ];
    for numerator in [120, 150, 180] {
        for (left, top, filter, child_filter) in cases {
            let control = render_html(
                &mut renderer,
                &subject_html(48, 48, filter, child_filter),
                128,
                numerator,
            );
            let actual = render_html(
                &mut renderer,
                &subject_html(left, top, filter, child_filter),
                64,
                numerator,
            );
            assert_translated_crop(&actual, &control, numerator, 48 - left, 48 - top, filter);
        }
    }
    let statistics = renderer.statistics();
    assert!(statistics.gpu_blur_gaussian_passes > 0);
    assert!(statistics.gpu_blur_box_passes > 0);
    assert!(statistics.gpu_shadow_composition_passes > 0);
    assert_eq!(statistics.gpu_shadow_cpu_fallbacks, 0);
    assert_eq!(statistics.fallback_requests, 0);
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_filter_inputs_preserve_own_and_ancestor_scale() {
    let mut renderer = physical_renderer();
    let html = |left, top, ancestor| {
        let subject = "width:16px;height:16px;background:red;filter:blur(4px)";
        let transform = "transform:scale(2);transform-origin:0 0";
        let content = if ancestor {
            format!(
                "<div style=\"position:absolute;left:{left}px;top:{top}px;width:16px;height:16px;{transform}\"><div style=\"{subject}\"></div></div>"
            )
        } else {
            format!(
                "<div style=\"position:absolute;left:{left}px;top:{top}px;{subject};{transform}\"></div>"
            )
        };
        format!(
            "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}</style></head><body>{content}</body></html>"
        )
    };
    for ancestor in [false, true] {
        for numerator in [120, 150, 180] {
            let control = render_html(&mut renderer, &html(48, 48, ancestor), 128, numerator);
            for left in [-16, -40] {
                let actual = render_html(&mut renderer, &html(left, 16, ancestor), 64, numerator);
                assert_translated_crop(
                    &actual,
                    &control,
                    numerator,
                    48 - left,
                    32,
                    if ancestor {
                        "ancestor scale"
                    } else {
                        "own scale"
                    },
                );
            }
        }
    }
    assert_eq!(renderer.statistics().fallback_requests, 0);
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_ancestor_clip_applies_after_complete_filter_input() {
    let mut renderer = physical_renderer();
    let html = |overflow| {
        format!(
            "<!doctype html><html><head><style>html,body{{margin:0;background:transparent}}#clip{{position:absolute;left:16px;top:16px;width:16px;height:16px;overflow:{overflow}}}#subject{{position:absolute;left:-8px;top:4px;width:20px;height:16px;background:red;filter:blur(4px)}}</style></head><body><div id=\"clip\"><div id=\"subject\"></div></div></body></html>"
        )
    };
    for numerator in [120, 150, 180] {
        let control = render_html(&mut renderer, &html("visible"), 64, numerator);
        let clipped = render_html(&mut renderer, &html("hidden"), 64, numerator);
        let width = (64 * numerator / 120) as usize;
        let start = (16 * numerator / 120) as usize;
        let end = (32 * numerator / 120) as usize;
        let mut contributing_pixels = 0;
        for y in 0..width {
            for x in 0..width {
                let expected = if (start..end).contains(&x) && (start..end).contains(&y) {
                    pixel(&control, width, x, y)
                } else {
                    &[0; 4]
                };
                assert_eq!(
                    pixel(&clipped, width, x, y),
                    expected,
                    "external ancestor clip at ({x},{y}), scale={numerator}/120"
                );
                contributing_pixels += usize::from(expected[3] != 0);
            }
        }
        assert!(contributing_pixels > 0);
    }
    assert_eq!(renderer.statistics().fallback_requests, 0);
}

fn render_offset_tile(
    renderer: &mut VelloOffscreenRenderer,
    prepared: &GpuPreparedScene,
    numerator: u32,
) -> Vec<u8> {
    let target = renderer
        .allocate_target(RenderTarget {
            width: 64,
            height: 64,
            pixel_format: PixelFormat::PremultipliedRgba8,
        })
        .unwrap();
    let scale = f64::from(numerator) / 120.0;
    // This is the same offset and scale composition used by native damage-tile
    // replay, but targets an offscreen texture rather than a Wayland surface.
    super::color_effects::render_prepared_scene(
        &renderer.device,
        &renderer.queue,
        &mut renderer.renderer,
        &mut renderer.effect_image_cache,
        &mut renderer.color_effect_pipeline,
        &mut renderer.blur_effect_pipelines,
        &mut renderer.shadow_effect_pipelines,
        prepared,
        Affine::translate((-64.0, -64.0)) * Affine::scale(scale),
        scale,
        &target.view,
        64,
        64,
        &mut renderer.statistics,
    )
    .unwrap();
    let mut encoder = renderer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        target.texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &target.readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(target.padded_bytes_per_row),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: 64,
            height: 64,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue.submit([encoder.finish()]);
    VelloOffscreenRenderer::read_target(&renderer.device, &target).unwrap()
}

#[test]
#[ignore = "requires a physical Vulkan or GLES adapter; run serially"]
fn hardware_nested_offscreen_filter_source_survives_offset_tile_replay() {
    let mut renderer = physical_renderer();
    for numerator in [120, 150, 180] {
        let (plan, prepared) = fixture(
            &subject_html(-40, 56, "drop-shadow(96px 0 0 blue)", Some("blur(2px)")),
            128,
            numerator,
        );
        let full = render(&mut renderer, &plan, prepared.clone());
        let tile = render_offset_tile(&mut renderer, &prepared, numerator);
        let mut contributing_pixels = 0;
        for y in 0..64 {
            for x in 0..64 {
                let expected = pixel(&full, plan.physical_width as usize, x + 64, y + 64);
                assert_eq!(
                    pixel(&tile, 64, x, y),
                    expected,
                    "offset tile at ({x},{y}), scale={numerator}/120"
                );
                contributing_pixels += usize::from(expected[3] != 0);
            }
        }
        assert!(contributing_pixels > 0, "nested shadow must enter the tile");
    }
    let statistics = renderer.statistics();
    assert!(statistics.gpu_shadow_composition_passes >= 6);
    assert_eq!(statistics.gpu_shadow_cpu_fallbacks, 0);
    assert_eq!(statistics.fallback_requests, 0);
}
