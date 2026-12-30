use crate::render::{
    DamageRegion, ForegroundEffect, FramePlan, PhysicalDamageRect, SceneEffect,
    logical_damage_to_physical,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const DAMAGE_TILE_SIZE: u32 = 64;
pub(super) const DAMAGE_TILE_GUARD: u32 = 2;
pub(super) const MAX_SELECTED_TILES: usize = 512;
pub(super) const MAX_PARTIAL_TILE_REPLAYS: usize = 16;
pub(super) const MAX_PARTIAL_AREA_PERCENT: u64 = 30;
pub(super) const MAX_WAYLAND_DAMAGE_RECTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveGpuFrameMode {
    NoFrame,
    Partial,
    FullGpu,
    CpuFallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FullRenderReason {
    Initial,
    AuthoritativeFullDamage,
    ForcedRecovery,
    Fragmentation,
    ReplayThreshold,
    AreaThreshold,
    SpatialGuard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DamageTile {
    pub core: PhysicalDamageRect,
    pub scratch_origin_x: u32,
    pub scratch_origin_y: u32,
    pub source_x: u32,
    pub source_y: u32,
    pub scratch_width: u32,
    pub scratch_height: u32,
}

impl DamageTile {
    /// Keep disjoint damage disjoint, even within a single replay tile.
    pub(super) fn damaged_core(self, damage: PhysicalDamageRect) -> Option<PhysicalDamageRect> {
        // Both rectangles were clipped to the physical target by the planner.
        let x = self.core.x.max(damage.x);
        let y = self.core.y.max(damage.y);
        let right = (self.core.x + self.core.width).min(damage.x + damage.width);
        let bottom = (self.core.y + self.core.height).min(damage.y + damage.height);
        (right > x && bottom > y).then(|| PhysicalDamageRect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }

    pub(super) fn core_pixels(self) -> u64 {
        u64::from(self.core.width) * u64::from(self.core.height)
    }

    pub(super) fn scratch_pixels(self) -> u64 {
        u64::from(self.scratch_width) * u64::from(self.scratch_height)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DamageRenderDecision {
    NoFrame,
    Partial {
        damage: Vec<PhysicalDamageRect>,
        tiles: Vec<DamageTile>,
        tile_pixels: u64,
        guarded_pixels: u64,
    },
    FullGpu {
        damage: Vec<PhysicalDamageRect>,
        reason: FullRenderReason,
    },
}

impl DamageRenderDecision {
    pub(super) fn mode(&self) -> LiveGpuFrameMode {
        match self {
            Self::NoFrame => LiveGpuFrameMode::NoFrame,
            Self::Partial { .. } => LiveGpuFrameMode::Partial,
            Self::FullGpu { .. } => LiveGpuFrameMode::FullGpu,
        }
    }

    pub(super) fn physical_damage(&self) -> &[PhysicalDamageRect] {
        match self {
            Self::NoFrame => &[],
            Self::Partial { damage, .. } | Self::FullGpu { damage, .. } => damage,
        }
    }
}

pub(super) fn select_damage_work(
    plan: &FramePlan,
    backing_initialized: bool,
    force_full: bool,
) -> DamageRenderDecision {
    if matches!(plan.damage, DamageRegion::Empty) {
        return DamageRenderDecision::NoFrame;
    }
    let mut damage = logical_damage_to_physical(
        &plan.damage,
        plan.logical_width,
        plan.logical_height,
        plan.physical_width,
        plan.physical_height,
        plan.scale_numerator,
        plan.scale_denominator,
    );
    normalize_physical_damage(&mut damage, plan.physical_width, plan.physical_height);
    if damage.is_empty() {
        return DamageRenderDecision::FullGpu {
            damage: full_damage(plan.physical_width, plan.physical_height),
            reason: FullRenderReason::ForcedRecovery,
        };
    }
    if !backing_initialized {
        return DamageRenderDecision::FullGpu {
            damage,
            reason: FullRenderReason::Initial,
        };
    }
    if matches!(plan.damage, DamageRegion::Full) {
        return DamageRenderDecision::FullGpu {
            damage,
            reason: FullRenderReason::AuthoritativeFullDamage,
        };
    }
    if force_full {
        return DamageRenderDecision::FullGpu {
            damage,
            reason: FullRenderReason::ForcedRecovery,
        };
    }
    let spatial_guard = spatial_replay_guard(plan);
    if !spatial_guard.partial_safe {
        return DamageRenderDecision::FullGpu {
            damage,
            reason: FullRenderReason::SpatialGuard,
        };
    }

    let mut coordinates = BTreeSet::new();
    for rect in &damage {
        let last_x = rect.x.saturating_add(rect.width).saturating_sub(1);
        let last_y = rect.y.saturating_add(rect.height).saturating_sub(1);
        let start_x = rect.x / DAMAGE_TILE_SIZE;
        let start_y = rect.y / DAMAGE_TILE_SIZE;
        let end_x = last_x / DAMAGE_TILE_SIZE;
        let end_y = last_y / DAMAGE_TILE_SIZE;
        for tile_y in start_y..=end_y {
            for tile_x in start_x..=end_x {
                coordinates.insert((tile_y, tile_x));
                if coordinates.len() > MAX_SELECTED_TILES {
                    return DamageRenderDecision::FullGpu {
                        damage,
                        reason: FullRenderReason::Fragmentation,
                    };
                }
            }
        }
    }

    let mut tiles = Vec::with_capacity(coordinates.len());
    let mut tile_pixels = 0u64;
    let mut guarded_pixels = 0u64;
    for (tile_y, tile_x) in coordinates {
        let x = tile_x.saturating_mul(DAMAGE_TILE_SIZE);
        let y = tile_y.saturating_mul(DAMAGE_TILE_SIZE);
        let width = DAMAGE_TILE_SIZE.min(plan.physical_width.saturating_sub(x));
        let height = DAMAGE_TILE_SIZE.min(plan.physical_height.saturating_sub(y));
        if width == 0 || height == 0 {
            continue;
        }
        let scratch_origin_x = x.saturating_sub(spatial_guard.pixels);
        let scratch_origin_y = y.saturating_sub(spatial_guard.pixels);
        let scratch_right = x
            .saturating_add(width)
            .saturating_add(spatial_guard.pixels)
            .min(plan.physical_width);
        let scratch_bottom = y
            .saturating_add(height)
            .saturating_add(spatial_guard.pixels)
            .min(plan.physical_height);
        let tile = DamageTile {
            core: PhysicalDamageRect {
                x,
                y,
                width,
                height,
            },
            scratch_origin_x,
            scratch_origin_y,
            source_x: x - scratch_origin_x,
            source_y: y - scratch_origin_y,
            scratch_width: scratch_right.saturating_sub(scratch_origin_x),
            scratch_height: scratch_bottom.saturating_sub(scratch_origin_y),
        };
        tile_pixels = tile_pixels.saturating_add(tile.core_pixels());
        guarded_pixels = guarded_pixels.saturating_add(tile.scratch_pixels());
        tiles.push(tile);
    }

    if tiles.len() > MAX_PARTIAL_TILE_REPLAYS {
        return DamageRenderDecision::FullGpu {
            damage,
            reason: FullRenderReason::ReplayThreshold,
        };
    }
    let target_pixels = u64::from(plan.physical_width) * u64::from(plan.physical_height);
    let text_changed = plan
        .delta
        .resource_changes
        .iter()
        .any(|change| change.id.kind == crate::render::ResourceKind::ShapedText)
        || plan
            .delta
            .changes
            .iter()
            .any(|change| change.id.subpart == crate::render::scene::SceneSubpart::Text);
    if text_changed && let Some(mut replay) = text_replay(&tiles) {
        // A single contiguous update can straddle a tile boundary. If
        // extending to y=0 would lose partial rendering, translate the
        // entire run together, never each half of a glyph independently.
        if damage.len() == 1 && !within_budget(replay.scratch_pixels(), target_pixels) {
            let top = tiles[0].scratch_origin_y & !15;
            let bottom = replay.scratch_origin_y + replay.scratch_height;
            replay.scratch_origin_y = top;
            replay.source_y = replay.core.y - top;
            replay.scratch_height = bottom - top;
        }
        // Translating compact tiles can change glyph coverage. Never fall
        // back to translated tiles when the phase-preserving replay is too
        // expensive. The original tile count and actual area both bound work.
        guarded_pixels = replay.scratch_pixels();
        tiles.clear();
        tiles.push(replay);
    }
    if !within_budget(guarded_pixels, target_pixels) {
        return DamageRenderDecision::FullGpu {
            damage,
            reason: FullRenderReason::AreaThreshold,
        };
    }

    DamageRenderDecision::Partial {
        damage,
        tiles,
        tile_pixels,
        guarded_pixels,
    }
}

fn within_budget(pixels: u64, target_pixels: u64) -> bool {
    pixels.saturating_mul(100) <= target_pixels.saturating_mul(MAX_PARTIAL_AREA_PERCENT)
        && pixels <= super::live::MAX_LIVE_SCRATCH_BYTES / 4
}

// Replay from absolute X. A single tile row can keep the guarded top
// aligned to Vello's 16px raster phase. Across rows even phase-aligned
// translations can give parts of one glyph different coverage. Use a
// common origin there, preferring y=0. Copy only damaged intersections:
// neither the prefix nor gaps between disjoint labels are backing writes.
fn text_replay(tiles: &[DamageTile]) -> Option<DamageTile> {
    let first = tiles.first()?;
    let last = tiles.last()?;
    let mut left = first.core.x;
    let mut right = left + first.core.width;
    let mut width = first.scratch_origin_x + first.scratch_width;
    for tile in &tiles[1..] {
        left = left.min(tile.core.x);
        right = right.max(tile.core.x + tile.core.width);
        width = width.max(tile.scratch_origin_x + tile.scratch_width);
    }
    let top = if first.core.y == last.core.y {
        first.scratch_origin_y & !15
    } else {
        0
    };
    Some(DamageTile {
        core: PhysicalDamageRect {
            x: left,
            y: first.core.y,
            width: right - left,
            height: last.core.y + last.core.height - first.core.y,
        },
        scratch_origin_x: 0,
        scratch_origin_y: top,
        source_x: left,
        source_y: first.core.y - top,
        scratch_width: width,
        scratch_height: last.scratch_origin_y + last.scratch_height - top,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SpatialReplayGuard {
    pixels: u32,
    partial_safe: bool,
}

fn spatial_replay_guard(plan: &FramePlan) -> SpatialReplayGuard {
    let scale = f64::from(plan.scale_numerator) / f64::from(plan.scale_denominator);
    if !scale.is_finite() || scale <= 0.0 {
        return SpatialReplayGuard {
            pixels: DAMAGE_TILE_GUARD,
            partial_safe: false,
        };
    }
    let mut nodes: Vec<_> = plan.scene.nodes.iter().collect();
    nodes.sort_by_key(|node| (node.tree_order, node.paint_order, node.id));
    let mut cumulative = BTreeMap::new();
    let mut transformed_ancestors = BTreeMap::new();
    let mut maximum = 0u32;
    let mut partial_safe = true;
    for node in nodes {
        let inherited_transform = node
            .parent
            .and_then(|parent| transformed_ancestors.get(&parent).copied())
            .unwrap_or(false);
        let local_transform = node.effects.iter().any(|effect| {
            matches!(
                effect,
                SceneEffect::Transform { coefficients }
                    if coefficients[0] != 1.0
                        || coefficients[1] != 0.0
                        || coefficients[2] != 0.0
                        || coefficients[3] != 1.0
            )
        });
        let has_spatial_transform = inherited_transform || local_transform;
        transformed_ancestors.insert(node.id, has_spatial_transform);
        let mut local = 0u32;
        for effect in &node.effects {
            let SceneEffect::ForegroundFilter { list, .. } = effect else {
                continue;
            };
            for function in &list.functions {
                match function {
                    ForegroundEffect::Blur(blur) if blur.sigma.get() > 0.0 => {
                        let reach = (3.0 * f64::from(blur.sigma.get()) * scale).ceil();
                        if !reach.is_finite() || reach > f64::from(u32::MAX) {
                            partial_safe = false;
                        } else {
                            local = local.saturating_add(reach as u32);
                        }
                    }
                    ForegroundEffect::DropShadow(shadow) if shadow.color.alpha.get() > 0.0 => {
                        let blur_reach = (3.0 * f64::from(shadow.sigma.get()) * scale).ceil();
                        let offset_reach = (f64::from(shadow.offset_x.get()).abs() * scale)
                            .max(f64::from(shadow.offset_y.get()).abs() * scale)
                            .ceil();
                        if !blur_reach.is_finite()
                            || !offset_reach.is_finite()
                            || blur_reach > f64::from(u32::MAX)
                            || offset_reach > f64::from(u32::MAX)
                        {
                            partial_safe = false;
                        } else {
                            local = local
                                .saturating_add(blur_reach as u32)
                                .saturating_add(offset_reach as u32);
                        }
                    }
                    ForegroundEffect::DropShadow(_) => {}
                    ForegroundEffect::Color(_) | ForegroundEffect::Blur(_) => {}
                }
            }
            if local > 0 && has_spatial_transform {
                partial_safe = false;
            }
        }
        let inherited = node
            .parent
            .and_then(|parent| cumulative.get(&parent).copied())
            .unwrap_or(0u32);
        let reach = inherited.saturating_add(local);
        maximum = maximum.max(reach);
        cumulative.insert(node.id, reach);
    }
    let pixels = maximum.saturating_add(DAMAGE_TILE_GUARD);
    if pixels >= plan.physical_width.max(plan.physical_height) {
        partial_safe = false;
    }
    SpatialReplayGuard {
        pixels,
        partial_safe,
    }
}

pub fn bounded_wayland_damage(
    damage: &[PhysicalDamageRect],
    width: u32,
    height: u32,
) -> Vec<PhysicalDamageRect> {
    let mut normalized = damage.to_vec();
    normalize_physical_damage(&mut normalized, width, height);
    if normalized.len() > MAX_WAYLAND_DAMAGE_RECTS {
        return full_damage(width, height);
    }
    normalized
}

fn normalize_physical_damage(rects: &mut Vec<PhysicalDamageRect>, width: u32, height: u32) {
    for rect in rects.iter_mut() {
        let right = rect.x.saturating_add(rect.width).min(width);
        let bottom = rect.y.saturating_add(rect.height).min(height);
        rect.x = rect.x.min(width);
        rect.y = rect.y.min(height);
        rect.width = right.saturating_sub(rect.x);
        rect.height = bottom.saturating_sub(rect.y);
    }
    rects.retain(|rect| rect.width > 0 && rect.height > 0);
    rects.sort_by_key(|rect| (rect.y, rect.x, rect.height, rect.width));
    rects.dedup();
}

fn full_damage(width: u32, height: u32) -> Vec<PhysicalDamageRect> {
    (width > 0 && height > 0)
        .then_some(PhysicalDamageRect {
            x: 0,
            y: 0,
            width,
            height,
        })
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{
        FrameReasonSet, PixelFormat, RenderSurfaceId, RetainedScene, SceneDelta, SceneNodeId,
        SceneRevision, SceneSubpart,
    };
    use crate::{ExperimentalDocumentIdentity, ViewportSpec};
    use std::sync::Arc;

    fn plan(damage: DamageRegion, width: u32, height: u32) -> FramePlan {
        let document = ExperimentalDocumentIdentity { serial: 1 };
        let scene = RetainedScene {
            document,
            revision: SceneRevision(2),
            viewport: ViewportSpec {
                logical_width: width,
                logical_height: height,
                ..ViewportSpec::default()
            },
            root: SceneNodeId {
                document,
                dom: None,
                subpart: SceneSubpart::Root,
                ordinal: 0,
            },
            nodes: Vec::new(),
            resources: Vec::new(),
            content_fingerprint: 1,
        };
        FramePlan {
            surface: RenderSurfaceId {
                instance: 1,
                generation: 1,
            },
            document,
            scene_revision: SceneRevision(2),
            prior_scene_revision: Some(SceneRevision(1)),
            logical_width: width,
            logical_height: height,
            physical_width: width,
            physical_height: height,
            scale_numerator: 120,
            scale_denominator: 120,
            pixel_format: PixelFormat::PremultipliedRgba8,
            clear: true,
            scene: Arc::new(scene),
            delta: SceneDelta {
                from_revision: Some(SceneRevision(1)),
                to_revision: SceneRevision(2),
                changes: Vec::new(),
                resource_changes: Vec::new(),
                full_scene_replacement: false,
                unchanged_nodes: 0,
            },
            damage,
            reasons: FrameReasonSet::new(),
            full_repaint: false,
            presentation_eligible: true,
        }
    }

    fn rect(x: f32, y: f32, width: f32, height: f32) -> crate::model::LogicalRect {
        crate::model::LogicalRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn text_strip_preserves_phase_guard_and_copy_bounds_within_budget() {
        use crate::render::{
            ResourceChange, ResourceKind, ResourceOwner, SceneResourceId, SceneResourceKey,
            SceneResourceVersion,
        };
        let mut frame = plan(
            DamageRegion::Rects(vec![rect(120.0, 140.0, 80.0, 12.0)]),
            800,
            600,
        );
        frame.delta.resource_changes.push(ResourceChange {
            id: SceneResourceId {
                kind: ResourceKind::ShapedText,
                owner: ResourceOwner::Process,
                key: SceneResourceKey::Process { name: "run".into() },
            },
            old_version: Some(SceneResourceVersion(1)),
            new_version: Some(SceneResourceVersion(2)),
        });
        let DamageRenderDecision::Partial {
            tiles,
            damage,
            guarded_pixels,
            tile_pixels,
        } = select_damage_work(&frame, true, false)
        else {
            panic!("expected partial update")
        };
        assert_eq!(tiles.len(), 1);
        let tile = tiles[0];
        assert_eq!((tile.scratch_origin_x, tile.scratch_origin_y), (0, 112));
        assert_eq!((tile.source_x, tile.source_y), (64, 16));
        assert_eq!(tile_pixels, 3 * 64 * 64);
        assert_eq!(guarded_pixels, 258 * 82);
        assert_eq!(tile.damaged_core(damage[0]), Some(damage[0]));
        frame.damage = DamageRegion::Rects(vec![rect(120.0, 127.0, 80.0, 12.0)]);
        let DamageRenderDecision::Partial {
            tiles,
            tile_pixels,
            guarded_pixels,
            ..
        } = select_damage_work(&frame, true, false)
        else {
            panic!("two rows should fit")
        };
        assert_eq!(tiles.len(), 1);
        assert_eq!(tile_pixels, 6 * 64 * 64);
        assert_eq!(guarded_pixels, 258 * 194);
        assert_eq!(
            (tiles[0].scratch_origin_x, tiles[0].scratch_origin_y),
            (0, 0)
        );
    }

    fn moved_text(
        damage: Vec<crate::model::LogicalRect>,
        width: u32,
        height: u32,
    ) -> DamageRenderDecision {
        let mut frame = plan(DamageRegion::Rects(damage), width, height);
        frame.delta.changes.push(crate::render::SceneNodeChange {
            id: SceneNodeId {
                subpart: SceneSubpart::Text,
                ..frame.scene.root
            },
            kinds: BTreeSet::new(),
            old_bounds: None,
            new_bounds: None,
        });
        select_damage_work(&frame, true, false)
    }

    #[test]
    fn disjoint_text_keeps_exact_copies_and_small_panel_work() {
        let DamageRenderDecision::Partial {
            tiles,
            damage,
            guarded_pixels,
            ..
        } = moved_text(
            vec![rect(8., 5., 20., 14.), rect(140., 5., 20., 14.)],
            768,
            32,
        )
        else {
            panic!("a bounded update should remain partial")
        };
        assert_eq!(tiles.len(), 1);
        assert_eq!(guarded_pixels, 194 * 32);
        assert_eq!(damage.len(), 2);
        for rect in damage {
            assert_eq!(tiles[0].damaged_core(rect), Some(rect));
        }
    }

    #[test]
    fn contiguous_text_across_rows_can_use_one_bounded_aligned_band() {
        let DamageRenderDecision::Partial {
            tiles,
            damage,
            guarded_pixels,
            ..
        } = moved_text(vec![rect(365., 246., 122., 28.)], 800, 450)
        else {
            panic!("one guarded band should fit")
        };
        assert_eq!(tiles.len(), 1);
        let tile = tiles[0];
        assert_eq!(tile.damaged_core(damage[0]), Some(damage[0]));
        assert_eq!((tile.scratch_origin_x, tile.scratch_origin_y), (0, 176));
        assert_eq!((tile.source_x, tile.source_y), (320, 16));
        assert_eq!(guarded_pixels, 514 * 146);
        assert!(!within_budget(514 * 322, 800 * 450));
    }

    #[test]
    fn over_budget_text_uses_full_render_not_compact_translation() {
        for (w, h, damage) in [
            (768, 32, vec![rect(610., 4., 40., 18.)]),
            // The two compact updates would fit separately. The absolute
            // replay exceeds 64 MiB but not the 30 percent area budget.
            (
                8192,
                8192,
                vec![rect(4500., 40., 12., 10.), rect(16., 4096., 14., 12.)],
            ),
        ] {
            assert!(matches!(
                moved_text(damage, w, h),
                DamageRenderDecision::FullGpu {
                    reason: FullRenderReason::AreaThreshold,
                    ..
                }
            ));
        }
    }

    #[test]
    fn empty_damage_selects_no_frame() {
        assert_eq!(
            select_damage_work(&plan(DamageRegion::Empty, 800, 600), true, false),
            DamageRenderDecision::NoFrame
        );
    }

    #[test]
    fn initial_and_full_damage_select_full_gpu() {
        assert!(matches!(
            select_damage_work(
                &plan(
                    DamageRegion::Rects(vec![rect(1.0, 1.0, 1.0, 1.0)]),
                    800,
                    600
                ),
                false,
                false
            ),
            DamageRenderDecision::FullGpu {
                reason: FullRenderReason::Initial,
                ..
            }
        ));
        assert!(matches!(
            select_damage_work(&plan(DamageRegion::Full, 800, 600), true, false),
            DamageRenderDecision::FullGpu {
                reason: FullRenderReason::AuthoritativeFullDamage,
                ..
            }
        ));
    }

    #[test]
    fn one_pixel_selects_one_guarded_tile() {
        let coordinate = DAMAGE_TILE_SIZE * 2 + 1;
        let decision = select_damage_work(
            &plan(
                DamageRegion::Rects(vec![rect(
                    coordinate as f32,
                    (coordinate + 1) as f32,
                    1.0,
                    1.0,
                )]),
                900,
                700,
            ),
            true,
            false,
        );
        let DamageRenderDecision::Partial {
            damage,
            tiles,
            tile_pixels,
            ..
        } = decision
        else {
            panic!("small damage should be partial");
        };
        assert_eq!(
            damage,
            vec![PhysicalDamageRect {
                x: coordinate,
                y: coordinate + 1,
                width: 1,
                height: 1,
            }]
        );
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].core.x, DAMAGE_TILE_SIZE * 2);
        assert_eq!(tiles[0].core.y, DAMAGE_TILE_SIZE * 2);
        assert_eq!(
            tiles[0].scratch_origin_x,
            DAMAGE_TILE_SIZE * 2 - DAMAGE_TILE_GUARD
        );
        assert_eq!(
            tiles[0].scratch_origin_y,
            DAMAGE_TILE_SIZE * 2 - DAMAGE_TILE_GUARD
        );
        assert_eq!(tiles[0].source_x, DAMAGE_TILE_GUARD);
        assert_eq!(tiles[0].damaged_core(damage[0]), Some(damage[0]));
        assert_eq!(
            tile_pixels,
            u64::from(DAMAGE_TILE_SIZE) * u64::from(DAMAGE_TILE_SIZE)
        );
    }

    #[test]
    fn crossing_a_boundary_selects_deterministic_distinct_tiles() {
        let boundary = DAMAGE_TILE_SIZE as f32;
        let decision = select_damage_work(
            &plan(
                DamageRegion::Rects(vec![
                    rect(boundary - 1.0, 20.0, 2.0, 2.0),
                    rect(boundary + 44.0, 20.0, 1.0, 1.0),
                ]),
                1024,
                768,
            ),
            true,
            false,
        );
        let DamageRenderDecision::Partial { damage, tiles, .. } = decision else {
            panic!("bounded boundary damage should be partial");
        };
        assert_eq!(
            tiles.iter().map(|tile| tile.core.x).collect::<Vec<_>>(),
            vec![0, DAMAGE_TILE_SIZE]
        );
        let mut copies = Vec::new();
        for tile in &tiles {
            for dirty in &damage {
                if let Some(area) = tile.damaged_core(*dirty) {
                    copies.push((area.x, area.y, area.width, area.height));
                }
            }
        }
        assert_eq!(
            copies,
            [
                (DAMAGE_TILE_SIZE - 1, 20, 1, 2),
                (DAMAGE_TILE_SIZE, 20, 1, 2),
                (DAMAGE_TILE_SIZE + 44, 20, 1, 1),
            ]
        );
    }

    #[test]
    fn negative_fractional_damage_is_clipped_outward() {
        let mut fractional = plan(
            DamageRegion::Rects(vec![rect(-0.25, -0.25, 2.0, 2.0)]),
            1_000,
            1_000,
        );
        fractional.physical_width = 1_250;
        fractional.physical_height = 1_250;
        fractional.scale_numerator = 150;
        let DamageRenderDecision::Partial { damage, tiles, .. } =
            select_damage_work(&fractional, true, false)
        else {
            panic!("fractional damage should be partial");
        };
        assert_eq!(
            damage,
            vec![PhysicalDamageRect {
                x: 0,
                y: 0,
                width: 3,
                height: 3,
            }]
        );
        assert_eq!(tiles.len(), 1);
    }

    #[test]
    fn replay_and_area_thresholds_collapse_to_full_gpu() {
        let rectangles = (0..17)
            .map(|index| {
                rect(
                    (index % 5) as f32 * DAMAGE_TILE_SIZE as f32,
                    (index / 5) as f32 * DAMAGE_TILE_SIZE as f32,
                    1.0,
                    1.0,
                )
            })
            .collect();
        assert!(matches!(
            select_damage_work(
                &plan(DamageRegion::Rects(rectangles), 1536, 1024),
                true,
                false
            ),
            DamageRenderDecision::FullGpu {
                reason: FullRenderReason::ReplayThreshold,
                ..
            }
        ));

        assert!(matches!(
            select_damage_work(
                &plan(
                    DamageRegion::Rects(vec![rect(0.0, 0.0, 129.0, 129.0)]),
                    300,
                    300
                ),
                true,
                false
            ),
            DamageRenderDecision::FullGpu {
                reason: FullRenderReason::AreaThreshold,
                ..
            }
        ));
    }

    #[test]
    fn excessive_selected_tiles_collapse_before_allocation() {
        let width = DAMAGE_TILE_SIZE.saturating_mul(513);
        assert!(matches!(
            select_damage_work(
                &plan(
                    DamageRegion::Rects(vec![rect(0.0, 0.0, width as f32, 1.0)]),
                    width,
                    512
                ),
                true,
                false
            ),
            DamageRenderDecision::FullGpu {
                reason: FullRenderReason::Fragmentation,
                ..
            }
        ));
    }

    #[test]
    fn right_and_bottom_edge_tiles_are_clipped() {
        let DamageRenderDecision::Partial { tiles, .. } = select_damage_work(
            &plan(
                DamageRegion::Rects(vec![rect(899.0, 699.0, 1.0, 1.0)]),
                900,
                700,
            ),
            true,
            false,
        ) else {
            panic!("edge damage should be partial");
        };
        assert_eq!(tiles[0].core.width, 900 % DAMAGE_TILE_SIZE);
        assert_eq!(tiles[0].core.height, 700 % DAMAGE_TILE_SIZE);
    }

    #[test]
    fn wayland_damage_is_clipped_deduplicated_and_bounded() {
        let damage = bounded_wayland_damage(
            &[
                PhysicalDamageRect {
                    x: 90,
                    y: 90,
                    width: 20,
                    height: 20,
                },
                PhysicalDamageRect {
                    x: 90,
                    y: 90,
                    width: 20,
                    height: 20,
                },
            ],
            100,
            100,
        );
        assert_eq!(
            damage,
            vec![PhysicalDamageRect {
                x: 90,
                y: 90,
                width: 10,
                height: 10,
            }]
        );
    }

    #[test]
    fn modeled_no_op_and_partial_damage_stress_remains_bounded() {
        let no_op = plan(DamageRegion::Empty, 1_920, 1_080);
        let partial = plan(
            DamageRegion::Rects(vec![rect(719.25, 19.25, 32.5, 24.5)]),
            1_920,
            1_080,
        );
        for _ in 0..1_000 {
            assert_eq!(
                select_damage_work(&no_op, true, false),
                DamageRenderDecision::NoFrame
            );
            let DamageRenderDecision::Partial { damage, tiles, .. } =
                select_damage_work(&partial, true, false)
            else {
                panic!("representative small damage should remain partial");
            };
            assert!(damage.len() <= MAX_WAYLAND_DAMAGE_RECTS);
            assert!(tiles.len() <= MAX_PARTIAL_TILE_REPLAYS);
        }
    }

    #[test]
    fn blur_replay_guard_scales_and_unsafe_spatial_transform_selects_full() {
        let (mut blurred, _) =
            super::super::tests::color_filter_document_proof("blur(4px)", None, 91_001, 150);
        blurred.logical_width = 256;
        blurred.logical_height = 192;
        blurred.physical_width = 320;
        blurred.physical_height = 240;
        blurred.prior_scene_revision = Some(SceneRevision(1));
        blurred.damage = DamageRegion::Rects(vec![rect(120.0, 120.0, 4.0, 4.0)]);
        blurred.full_repaint = false;
        let DamageRenderDecision::Partial { tiles, .. } = select_damage_work(&blurred, true, false)
        else {
            panic!("bounded blur should remain partial");
        };
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].source_x, 17);
        assert_eq!(tiles[0].source_y, 17);
        assert_eq!(tiles[0].scratch_width, DAMAGE_TILE_SIZE + 34);
        assert_eq!(tiles[0].scratch_height, DAMAGE_TILE_SIZE + 34);

        let (filtered_id, filtered_parent) = {
            let scene = Arc::make_mut(&mut blurred.scene);
            let filtered = scene
                .nodes
                .iter_mut()
                .find(|node| {
                    node.effects
                        .iter()
                        .any(|effect| matches!(effect, SceneEffect::ForegroundFilter { .. }))
                })
                .expect("filtered node");
            filtered.effects.push(SceneEffect::Transform {
                coefficients: [2.0, 0.0, 0.0, 2.0, 0.0, 0.0],
            });
            (filtered.id, filtered.parent.expect("filtered parent"))
        };
        assert!(matches!(
            select_damage_work(&blurred, true, false),
            DamageRenderDecision::FullGpu {
                reason: FullRenderReason::SpatialGuard,
                ..
            }
        ));

        {
            let scene = Arc::make_mut(&mut blurred.scene);
            scene
                .nodes
                .iter_mut()
                .find(|node| node.id == filtered_id)
                .expect("filtered node")
                .effects
                .pop();
            scene
                .nodes
                .iter_mut()
                .find(|node| node.id == filtered_parent)
                .expect("parent node")
                .effects
                .push(SceneEffect::Transform {
                    coefficients: [1.5, 0.0, 0.0, 1.5, 0.0, 0.0],
                });
        }
        assert!(matches!(
            select_damage_work(&blurred, true, false),
            DamageRenderDecision::FullGpu {
                reason: FullRenderReason::SpatialGuard,
                ..
            }
        ));
    }

    #[test]
    fn drop_shadow_replay_guard_covers_blur_offset_and_transparent_identity() {
        let (mut shadowed, _) = super::super::tests::color_filter_document_proof(
            "drop-shadow(8px -4px 2px black)",
            None,
            91_002,
            150,
        );
        shadowed.logical_width = 256;
        shadowed.logical_height = 192;
        shadowed.physical_width = 320;
        shadowed.physical_height = 240;
        shadowed.prior_scene_revision = Some(SceneRevision(1));
        shadowed.damage = DamageRegion::Rects(vec![rect(120.0, 120.0, 4.0, 4.0)]);
        shadowed.full_repaint = false;
        let DamageRenderDecision::Partial { tiles, .. } =
            select_damage_work(&shadowed, true, false)
        else {
            panic!("bounded drop shadow should remain partial");
        };
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].source_x, 20);
        assert_eq!(tiles[0].source_y, 20);
        assert_eq!(tiles[0].scratch_width, DAMAGE_TILE_SIZE + 40);
        assert_eq!(tiles[0].scratch_height, DAMAGE_TILE_SIZE + 40);

        let (mut transparent, _) = super::super::tests::color_filter_document_proof(
            "drop-shadow(8px -4px 2px transparent)",
            None,
            91_003,
            150,
        );
        transparent.logical_width = 256;
        transparent.logical_height = 192;
        transparent.physical_width = 320;
        transparent.physical_height = 240;
        transparent.prior_scene_revision = Some(SceneRevision(1));
        transparent.damage = DamageRegion::Rects(vec![rect(120.0, 120.0, 4.0, 4.0)]);
        transparent.full_repaint = false;
        let DamageRenderDecision::Partial { tiles, .. } =
            select_damage_work(&transparent, true, false)
        else {
            panic!("transparent drop shadow should remain a pointwise replay");
        };
        assert_eq!(tiles[0].source_x, DAMAGE_TILE_GUARD);
        assert_eq!(
            tiles[0].scratch_width,
            DAMAGE_TILE_SIZE + 2 * DAMAGE_TILE_GUARD
        );

        let scene = Arc::make_mut(&mut shadowed.scene);
        scene
            .nodes
            .iter_mut()
            .find(|node| {
                node.effects
                    .iter()
                    .any(|effect| matches!(effect, SceneEffect::ForegroundFilter { .. }))
            })
            .expect("filtered node")
            .effects
            .push(SceneEffect::Transform {
                coefficients: [1.5, 0.0, 0.0, 1.5, 0.0, 0.0],
            });
        assert!(matches!(
            select_damage_work(&shadowed, true, false),
            DamageRenderDecision::FullGpu {
                reason: FullRenderReason::SpatialGuard,
                ..
            }
        ));
    }
}
