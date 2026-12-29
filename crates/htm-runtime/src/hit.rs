//! Read-only control hit testing using the renderer's paint-child topology.
//! Blitz supplies inline glyph hits; HTMShell additionally enforces paint clips.

use blitz_dom::Node;
use blitz_html::HtmlDocument;
use kurbo::{Affine, Point, Shape, Vec2};
use std::collections::BTreeSet;
use stylo::computed_values::{pointer_events::T as PointerEvents, visibility::T as Visibility};
use stylo::values::computed::Overflow;
use stylo::values::specified::box_::DisplayOutside;

mod geometry;

pub(crate) fn control_hit_path(document: &HtmlDocument, x: f32, y: f32) -> Vec<usize> {
    let Some(mut slot) = hit_target(document, x, y) else {
        return Vec::new();
    };
    let mut path = Vec::new();
    loop {
        path.push(slot);
        let Some(parent) = document.get_node(slot).and_then(|node| node.parent) else {
            break;
        };
        if path.contains(&parent) {
            return Vec::new();
        }
        slot = parent;
    }
    path
}

pub(crate) fn hit_target(document: &HtmlDocument, x: f32, y: f32) -> Option<usize> {
    let viewport = document.viewport();
    let scale = viewport.scale_f64();
    if !x.is_finite()
        || !y.is_finite()
        || x < 0.0
        || y < 0.0
        || f64::from(x) >= f64::from(viewport.window_size.0) / scale
        || f64::from(y) >= f64::from(viewport.window_size.1) / scale
    {
        return None;
    }
    let root = document.try_root_element()?;
    hit_node(
        document,
        root,
        Point::new(x.into(), y.into()),
        root_transform(document),
        scale,
        &mut BTreeSet::new(),
    )
}

pub(crate) fn control_accepts_pointer(node: &Node) -> bool {
    node.primary_styles().is_none_or(|style| {
        style.clone_pointer_events() != PointerEvents::None
            && style.clone_visibility() == Visibility::Visible
    })
}

/// Match the painter's root viewport, layout placement and resolved CSS
/// transform (including its origin). Work in logical coordinates; Blitz
/// resolves CSS transform translations in scaled layout units.
pub(crate) fn root_transform(document: &HtmlDocument) -> Affine {
    let scroll = document.as_ref().viewport_scroll();
    Affine::translate((-scroll.x, -scroll.y))
}

pub(crate) fn box_transform(parent: Affine, node: &Node, scale: f64) -> Affine {
    let offset = node.final_layout.location;
    let placed = parent.pre_translate(Vec2::new(offset.x.into(), offset.y.into()));
    match node.transform {
        Some(t) if scale != 1.0 => placed * Affine::scale(1.0 / scale) * t * Affine::scale(scale),
        Some(t) => placed * t,
        None => placed,
    }
}

/// Scroll is a translation in surface axes *after* all ancestor and
/// local transforms. It moves descendants and glyphs, never the clip.
pub(crate) fn content_transform(bounds: Affine, node: &Node) -> Affine {
    bounds.then_translate(Vec2::new(-node.scroll_offset.x, -node.scroll_offset.y))
}

fn inverse(transform: Affine) -> Option<Affine> {
    let det = transform.determinant();
    if !transform.is_finite() || !det.is_finite() || det == 0.0 {
        return None;
    }
    let inverse = transform.inverse();
    inverse.is_finite().then_some(inverse)
}

pub(crate) fn paint_path(document: &HtmlDocument, slot: usize) -> Option<Vec<(&Node, Vec2)>> {
    let root = document.try_root_element()?;
    let mut node = document.get_node(slot)?;
    // Trace only the target's ancestors. Hoisted children are painted directly
    // by their stacking context with a precomputed offset, not via every
    // intermediate layout box. Do not count those positions twice.
    let mut path: Vec<(&Node, Vec2)> = Vec::new();
    let mut child_context: Option<usize> = None;
    let mut remaining = document.tree().len();
    loop {
        remaining = remaining.checked_sub(1)?;
        if let Some(stack) = &node.stacking_context {
            // Blitz hoists nonzero z-index stacking roots to their nearest
            // ancestor context. Only one such child can be on the card path.
            if let Some(index) = child_context
                && let Some(child) = stack
                    .children
                    .iter()
                    .find(|c| c.node_id == path[index].0.id)
            {
                path.truncate(index + 1);
                path[index].1 = Vec2::new(child.position.x.into(), child.position.y.into());
            }
            child_context = Some(path.len());
        }
        path.push((node, Vec2::ZERO));
        if node.id == root.id {
            break;
        }
        node = document.get_node(node.layout_parent.get()?)?;
    }
    Some(path)
}

/// A drag may leave the clip. Invert the captured control's current
/// stationary transform without re-hitting or changing the gesture owner.
pub(crate) fn captured_control_x(
    document: &HtmlDocument,
    slot: usize,
    x: f32,
    y: f32,
) -> Option<f32> {
    let mut transform = root_transform(document);
    let scale = document.viewport().scale_f64();
    for (node, offset) in paint_path(document, slot)?.into_iter().rev() {
        let bounds = box_transform(transform.pre_translate(offset), node, scale);
        if node.id == slot {
            let local = inverse(bounds)? * Point::new(x.into(), y.into());
            let x = local.x as f32;
            return (local.is_finite() && x.is_finite()).then_some(x);
        }
        transform = content_transform(bounds, node);
    }
    None
}

fn hit_node(
    document: &HtmlDocument,
    node: &Node,
    pointer: Point,
    parent: Affine,
    scale: f64,
    visited: &mut BTreeSet<usize>,
) -> Option<usize> {
    if !visited.insert(node.id) {
        return None;
    }
    // The pinned painter skips the entire paint subtree when it reaches a
    // hidden element. A descendant visibility override cannot make a control
    // in that skipped subtree clickable. Hoisted children are still visited
    // independently through their actual paint parent.
    let styles = node.primary_styles();
    if styles.as_ref().is_some_and(|style| {
        style.clone_display().outside() == DisplayOutside::None
            || style.clone_visibility() != Visibility::Visible
            || style.get_effects().opacity == 0.0
    }) {
        return None;
    }
    let bounds = box_transform(parent, node, scale);
    let inv = inverse(bounds)?;
    let box_point = inv * pointer;
    if !box_point.is_finite() {
        return None;
    }
    // Unlike overflow clipping, clip-path applies to the element itself and to
    // every painted descendant, even when overflow remains visible.
    if geometry::clip_path(node).is_some_and(|path| !path.contains(box_point)) {
        return None;
    }
    let width = node.final_layout.size.width;
    let height = node.final_layout.size.height;
    let inside = box_point.x >= 0.0
        && box_point.y >= 0.0
        && box_point.x <= f64::from(width)
        && box_point.y <= f64::from(height);
    let clips = styles.as_ref().is_some_and(|style| {
        style.clone_overflow_x() != Overflow::Visible
            || style.clone_overflow_y() != Overflow::Visible
    });
    let children_visible = !clips || geometry::inside_rounded_box(node, box_point, true);

    if children_visible {
        let content = content_transform(bounds, node);
        if let Some(stacking) = &node.stacking_context {
            for child in stacking.pos_z_hoisted_children().rev() {
                if let Some(hit) = document.get_node(child.node_id).and_then(|node| {
                    hit_node(
                        document,
                        node,
                        pointer,
                        content.pre_translate(Vec2::new(
                            child.position.x.into(),
                            child.position.y.into(),
                        )),
                        scale,
                        visited,
                    )
                }) {
                    return Some(hit);
                }
            }
        }
        for child in node.paint_children.borrow().iter().flatten().rev() {
            if let Some(hit) = document
                .get_node(*child)
                .and_then(|node| hit_node(document, node, pointer, content, scale, visited))
            {
                return Some(hit);
            }
        }
        if let Some(stacking) = &node.stacking_context {
            for child in stacking.neg_z_hoisted_children().rev() {
                if let Some(hit) = document.get_node(child.node_id).and_then(|node| {
                    hit_node(
                        document,
                        node,
                        pointer,
                        content.pre_translate(Vec2::new(
                            child.position.x.into(),
                            child.position.y.into(),
                        )),
                        scale,
                        visited,
                    )
                }) {
                    return Some(hit);
                }
            }
        }
        // Only glyphs use content-box coordinates. A recursive node.hit()
        // here could select text in a child we already rejected by its clip.
        if node.flags.is_inline_root() {
            let glyph = inv * (pointer + Vec2::new(node.scroll_offset.x, node.scroll_offset.y));
            if glyph.is_finite()
                && let Some(id) = node.hit_inline_text(
                    glyph.x as f32
                        - (node.final_layout.padding.left + node.final_layout.border.left),
                    glyph.y as f32 - (node.final_layout.padding.top + node.final_layout.border.top),
                )
            {
                return Some(id);
            }
        }
    }
    (inside
        && control_accepts_pointer(node)
        && geometry::inside_rounded_box(node, box_point, false))
    .then_some(node.id)
}
