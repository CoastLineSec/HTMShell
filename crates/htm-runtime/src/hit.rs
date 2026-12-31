//! Read-only control hit testing using the renderer's paint-child topology.
//! Blitz supplies inline glyph hits; HTMShell additionally enforces paint clips.

use blitz_dom::Node;
use blitz_html::HtmlDocument;
use kurbo::{Affine, Point, Rect, Shape, Vec2};
use std::collections::BTreeSet;
use stylo::computed_values::{pointer_events::T as PointerEvents, visibility::T as Visibility};
use stylo::values::computed::Overflow;
use stylo::values::specified::box_::DisplayOutside;

mod geometry;

/// A keyboard visibility bound, not a pointer hit test. An empty path
/// clips everything, while the absence of a path imposes no restriction.
pub(crate) fn clip_path_bounds(node: &Node) -> Option<Rect> {
    geometry::clip_path(node).map(|path| path.bounding_box())
}

pub(crate) fn control_hit_path(document: &HtmlDocument, x: f32, y: f32) -> Vec<blitz_dom::NodeId> {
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

pub(crate) fn hit_target(document: &HtmlDocument, x: f32, y: f32) -> Option<blitz_dom::NodeId> {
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
        style.slow_clone_pointer_events() != PointerEvents::None
            && style.slow_clone_visibility() == Visibility::Visible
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
    let offset = node.final_layout().location;
    let placed = parent.pre_translate(Vec2::new(offset.x.into(), offset.y.into()));
    match node.transform().as_deref().copied() {
        Some(t) if scale != 1.0 => placed * Affine::scale(1.0 / scale) * t * Affine::scale(scale),
        Some(t) => placed * t,
        None => placed,
    }
}

/// Match Blitz's local scroll translation inside the transformed box. It moves descendants and glyphs, never the clip.
pub(crate) fn content_transform(bounds: Affine, node: &Node) -> Affine {
    bounds.pre_translate(Vec2::new(-node.scroll_offset().x, -node.scroll_offset().y))
}

pub(crate) struct OverflowClip {
    pub(crate) bounds: Rect,
    both_axes: bool,
}

/// Match Blitz's overflow_clip_shape: a single clipped axis uses a straight
/// edge and opens the other axis before applying the box transform. Only
/// two-axis clips follow the rounded padding edge.
pub(crate) fn overflow_clip(node: &Node, padding: bool) -> Option<OverflowClip> {
    let styles = node.primary_styles()?;
    let x = styles.get_box().overflow_x != Overflow::Visible;
    let y = styles.get_box().overflow_y != Overflow::Visible;
    if !x && !y {
        return None;
    }
    let layout = node.final_layout();
    let border = if padding {
        layout.border
    } else {
        Default::default()
    };
    const UNCLIPPED_REACH: f64 = 1.0e6;
    let dx = if x { 0.0 } else { UNCLIPPED_REACH };
    let dy = if y { 0.0 } else { UNCLIPPED_REACH };
    Some(OverflowClip {
        both_axes: x && y,
        bounds: Rect::new(
            f64::from(border.left) - dx,
            f64::from(border.top) - dy,
            f64::from(layout.size.width - border.right) + dx,
            f64::from(layout.size.height - border.bottom) + dy,
        ),
    })
}

fn inverse(transform: Affine) -> Option<Affine> {
    let det = transform.determinant();
    if !transform.is_finite() || !det.is_finite() || det == 0.0 {
        return None;
    }
    let inverse = transform.inverse();
    inverse.is_finite().then_some(inverse)
}

// Mirror Blitz's regular-child placement. Positioned descendants can be
// lifted out of static ancestors even with z-index:auto; their containing
// block need not be the box that paints them.
fn paint_offset(document: &HtmlDocument, painter: &Node, child: &Node) -> Vec2 {
    if child.position() == stylo::computed_values::position::T::Fixed
        && document
            .try_root_element()
            .is_some_and(|root| root.id == painter.id)
    {
        let scroll = document.as_ref().viewport_scroll();
        Vec2::new(scroll.x, scroll.y)
    } else {
        child
            .lifted_paint_offset(painter.id)
            .map_or(Vec2::ZERO, |p| Vec2::new(p.x.into(), p.y.into()))
    }
}

pub(crate) fn paint_path(
    document: &HtmlDocument,
    slot: blitz_dom::NodeId,
) -> Option<Vec<(&Node, Vec2)>> {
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
        if let Some(children) = node.paint_children.borrow().as_ref()
            && let Some(index) = path
                .iter()
                .position(|(child, _)| children.contains(&child.id))
        {
            path.truncate(index + 1);
            path[index].1 = paint_offset(document, node, path[index].0);
        }
        if let Some(stack) = &node.stacking_context {
            // Blitz hoists nonzero z-index stacking roots to their nearest
            // ancestor context. Only one such child can be on the card path.
            if let Some(index) = child_context
                && let Some((context, _)) = path.get(index)
                && let Some(child) = stack.children.iter().find(|c| c.node_id == context.id)
            {
                path.truncate(index + 1);
                let p = child.position(document.tree(), node.id);
                path[index].1 = Vec2::new(p.x.into(), p.y.into());
            }
            child_context = Some(path.len());
        }
        path.push((node, Vec2::ZERO));
        if node.id == root.id {
            break;
        }
        node = document.get_node(node.containing_block()?)?;
    }
    Some(path)
}

/// Ellipsed glyphs still hit their underlying content. The narrower exception
/// for native actions is an atomic box that Paint completely skips. Its old
/// layout rectangle may intersect the clip even though it cannot be seen.
pub(crate) fn suppressed_by_marker(document: &HtmlDocument, path: &[(&Node, Vec2)]) -> bool {
    path.windows(2).any(|edge| {
        let (child, root) = (edge[0].0, edge[1].0);
        if !root.flags.is_inline_root() {
            return false;
        }
        let Some(layout) = root
            .element_data()
            .and_then(|e| e.inline_layout_data.as_deref())
        else {
            return false;
        };
        let Some(overflow) = layout.text_overflow.as_deref() else {
            return false;
        };
        // Only regular paint children, never hoisted stacking roots.
        if layout.inline_box_char_index(child.id).is_none()
            || !root
                .paint_children
                .borrow()
                .as_ref()
                .is_some_and(|ids| ids.contains(&child.id))
        {
            return false;
        }
        let block = if root.is_anonymous() {
            root.parent
                .and_then(|id| document.get_node(id))
                .unwrap_or(root)
        } else {
            root
        };
        if document.get_focussed_node_id() == Some(block.id)
            && block
                .attr(blitz_dom::local_name!("contenteditable"))
                .is_some_and(|value| !value.eq_ignore_ascii_case("false"))
        {
            return false;
        }
        let scroll = (block.scroll_offset().x * document.viewport().scale_f64()) as f32;
        overflow.lines.iter().any(|line| {
            overflow
                .resolve(&layout.layout, line, scroll)
                .is_some_and(|cut| {
                    layout
                        .hidden_inline_boxes(line.line_index, cut)
                        .any(|id| id == child.id)
                })
        })
    })
}

/// A drag may leave the clip. Invert the captured control's current
/// stationary transform without re-hitting or changing the gesture owner.
pub(crate) fn captured_control_x(
    document: &HtmlDocument,
    slot: blitz_dom::NodeId,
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
    visited: &mut BTreeSet<blitz_dom::NodeId>,
) -> Option<blitz_dom::NodeId> {
    if node.try_layout_data().is_none() || !visited.insert(node.id) {
        return None;
    }
    // The pinned painter skips the entire paint subtree when it reaches a
    // hidden element. A descendant visibility override cannot make a control
    // in that skipped subtree clickable. Hoisted children are still visited
    // independently through their actual paint parent.
    let styles = node.primary_styles();
    if styles.as_ref().is_some_and(|style| {
        style.slow_clone_display().outside() == DisplayOutside::None
            || style.slow_clone_visibility() != Visibility::Visible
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
    let width = node.final_layout().size.width;
    let height = node.final_layout().size.height;
    let inside = box_point.x >= 0.0
        && box_point.y >= 0.0
        && box_point.x <= f64::from(width)
        && box_point.y <= f64::from(height);
    let children_visible = overflow_clip(node, true).is_none_or(|clip| {
        if clip.both_axes {
            geometry::inside_rounded_box(node, box_point, true)
        } else {
            clip.bounds.contains(box_point)
        }
    });

    if children_visible {
        let content = content_transform(bounds, node);
        if let Some(stacking) = &node.stacking_context {
            for child in stacking.pos_z_hoisted_children().rev() {
                let p = child.position(document.tree(), node.id);
                if let Some(hit) = document.get_node(child.node_id).and_then(|node| {
                    hit_node(
                        document,
                        node,
                        pointer,
                        content.pre_translate(Vec2::new(p.x.into(), p.y.into())),
                        scale,
                        visited,
                    )
                }) {
                    return Some(hit);
                }
            }
        }
        for child in node.paint_children.borrow().iter().flatten().rev() {
            if let Some(hit) = document.get_node(*child).and_then(|child| {
                hit_node(
                    document,
                    child,
                    pointer,
                    content.pre_translate(paint_offset(document, node, child)),
                    scale,
                    visited,
                )
            }) {
                return Some(hit);
            }
        }
        if let Some(stacking) = &node.stacking_context {
            for child in stacking.neg_z_hoisted_children().rev() {
                let p = child.position(document.tree(), node.id);
                if let Some(hit) = document.get_node(child.node_id).and_then(|node| {
                    hit_node(
                        document,
                        node,
                        pointer,
                        content.pre_translate(Vec2::new(p.x.into(), p.y.into())),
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
            let glyph = box_point + Vec2::new(node.scroll_offset().x, node.scroll_offset().y);
            if glyph.is_finite()
                && let Some(id) = node.hit_inline_text(
                    glyph.x as f32
                        - (node.final_layout().padding.left + node.final_layout().border.left),
                    glyph.y as f32
                        - (node.final_layout().padding.top + node.final_layout().border.top),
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

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_dom::{DocumentConfig, StyleThreading};
    use blitz_traits::shell::{ColorScheme, Viewport};

    #[test]
    fn lifted_relative_boxes_and_hoisted_children_apply_static_offsets_once() {
        // A positioned heading can be painted by a distant ancestor. The
        // action may in turn be hoisted out of the static wrapper inside it.
        for (heading, button) in [("auto", "auto"), ("auto", "1"), ("0", "auto"), ("2", "1")] {
            let html = format!(
                "<!doctype html><style>body{{margin:0}}
                main{{padding:40px 80px}}
                section{{position:relative;left:4px;top:6px;z-index:{heading}}}
                button{{position:absolute;left:16px;top:8px;z-index:{button};
                    box-sizing:border-box;width:40px;height:20px}}
                </style><main><section><div><button></button></div></section></main>"
            );
            let mut doc = HtmlDocument::from_html(
                &html,
                DocumentConfig {
                    viewport: Some(Viewport::new(400, 240, 1.25, ColorScheme::Dark)),
                    style_threading: StyleThreading::Sequential,
                    ..Default::default()
                },
            );
            doc.resolve_at_time_origin();
            let id = doc.query_selector("button").unwrap().unwrap();
            let (x, y) = (120.0, 64.0); // padding + relative + absolute + half size
            assert_eq!(hit_target(&doc, x, y), Some(id), "{heading}/{button}");
            assert_eq!(captured_control_x(&doc, id, x, y), Some(20.0));
            assert_ne!(hit_target(&doc, x - 80.0, y - 40.0), Some(id));
        }
    }
}
