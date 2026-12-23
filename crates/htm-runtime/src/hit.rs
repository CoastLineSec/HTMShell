//! Read-only control hit testing using the renderer's paint-child topology.
//! Blitz supplies inline glyph hits; HTMShell additionally enforces paint clips.

use blitz_dom::Node;
use blitz_html::HtmlDocument;
use kurbo::{Point, Shape};
use std::collections::BTreeSet;
use stylo::computed_values::{pointer_events::T as PointerEvents, visibility::T as Visibility};

mod geometry;

pub(crate) fn control_hit_path(document: &HtmlDocument, x: f32, y: f32) -> Vec<usize> {
    let viewport = document.viewport();
    let scale = viewport.scale_f64();
    if !x.is_finite()
        || !y.is_finite()
        || x < 0.0
        || y < 0.0
        || f64::from(x) >= f64::from(viewport.window_size.0) / scale
        || f64::from(y) >= f64::from(viewport.window_size.1) / scale
    {
        return Vec::new();
    }
    let Some(root) = document.try_root_element() else {
        return Vec::new();
    };
    let mut visited = BTreeSet::new();
    let Some(mut slot) = hit_node(document, root, x, y, scale, &mut visited) else {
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

pub(crate) fn control_accepts_pointer(node: &Node) -> bool {
    node.primary_styles().is_none_or(|style| {
        style.clone_pointer_events() != PointerEvents::None
            && style.clone_visibility() == Visibility::Visible
    })
}

fn local_point(node: &Node, parent_x: f32, parent_y: f32, scale: f64) -> Option<(f32, f32)> {
    let mut x = parent_x - node.final_layout.location.x + node.scroll_offset.x as f32;
    let mut y = parent_y - node.final_layout.location.y + node.scroll_offset.y as f32;
    if let Some(transform) = node.transform {
        let point = transform.inverse() * Point::new(f64::from(x) * scale, f64::from(y) * scale);
        x = (point.x / scale) as f32;
        y = (point.y / scale) as f32;
    }
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

/// Keep dragging in the captured control's coordinates even outside its
/// bounds. Recompute from current layout rather than caching a transform
/// across style updates or searching every control on each motion.
pub(crate) fn captured_control_x(
    document: &HtmlDocument,
    slot: usize,
    mut x: f32,
    mut y: f32,
) -> Option<f32> {
    let mut chain = Vec::new();
    let mut current = Some(slot);
    while let Some(id) = current {
        if chain.len() >= document.tree().len() {
            return None;
        }
        let node = document.get_node(id)?;
        chain.push(node);
        current = node.layout_parent.get();
    }
    let scale = document.viewport().scale_f64();
    for node in chain.into_iter().rev() {
        (x, y) = local_point(node, x, y, scale)?;
        if node.id == slot {
            return Some(x - node.scroll_offset.x as f32);
        }
        if node.flags.is_inline_root() {
            x -= node.final_layout.padding.left + node.final_layout.border.left;
            y -= node.final_layout.padding.top + node.final_layout.border.top;
        }
    }
    None
}

fn hit_node(
    document: &HtmlDocument,
    node: &Node,
    parent_x: f32,
    parent_y: f32,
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
    if format!("{:?}", node.style.display).eq_ignore_ascii_case("none")
        || node.primary_styles().is_some_and(|style| {
            style.clone_visibility() != Visibility::Visible || style.get_effects().opacity == 0.0
        })
    {
        return None;
    }
    let (mut x, mut y) = local_point(node, parent_x, parent_y, scale)?;
    let box_x = x - node.scroll_offset.x as f32;
    let box_y = y - node.scroll_offset.y as f32;
    let box_point = Point::new(f64::from(box_x), f64::from(box_y));
    // Unlike overflow clipping, clip-path applies to the element itself and to
    // every painted descendant, even when overflow remains visible.
    if geometry::clip_path(node).is_some_and(|path| !path.contains(box_point)) {
        return None;
    }
    let width = node.final_layout.size.width;
    let height = node.final_layout.size.height;
    let inside = box_x >= 0.0 && box_y >= 0.0 && box_x <= width && box_y <= height;
    let clips = format!("{:?}", node.style.overflow.x) != "Visible"
        || format!("{:?}", node.style.overflow.y) != "Visible";
    let children_visible = !clips || geometry::inside_rounded_box(node, box_point, true);

    if children_visible {
        if node.flags.is_inline_root() {
            x -= node.final_layout.padding.left + node.final_layout.border.left;
            y -= node.final_layout.padding.top + node.final_layout.border.top;
        }
        if let Some(stacking) = &node.stacking_context {
            for child in stacking.pos_z_hoisted_children().rev() {
                if let Some(hit) = document.get_node(child.node_id).and_then(|node| {
                    hit_node(
                        document,
                        node,
                        x - child.position.x,
                        y - child.position.y,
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
                .and_then(|node| hit_node(document, node, x, y, scale, visited))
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
                        x - child.position.x,
                        y - child.position.y,
                        scale,
                        visited,
                    )
                }) {
                    return Some(hit);
                }
            }
        }
        // Inline glyph topology is owned by Blitz, not approximated as boxes.
        if node.flags.is_inline_root()
            && let Some(hit) = node.hit(parent_x, parent_y, scale)
            && hit.is_text
        {
            return Some(hit.node_id);
        }
    }
    (inside
        && control_accepts_pointer(node)
        && geometry::inside_rounded_box(node, box_point, false))
    .then_some(node.id)
}
