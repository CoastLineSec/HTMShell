//! The compositor admits pointer events before individual control hit tests.
//! Keep that gate rectangular, in logical coordinates, and independent of
//! expanded paint/damage bounds (outlines, filter effects and antialiasing).

use crate::model::LogicalRect;
use blitz_dom::Node;
use blitz_html::HtmlDocument;
use kurbo::{Affine, Rect, Vec2};

pub(super) fn overlay_card(
    document: &HtmlDocument,
    slot: usize,
    width: u32,
    height: u32,
) -> Option<LogicalRect> {
    let root = document.try_root_element()?;
    let mut node = document.get_node(slot)?;
    let size = node.final_layout.size;
    if size.width <= 0.0 || size.height <= 0.0 {
        return None;
    }

    // Trace only the card's ancestors. Hoisted children are painted directly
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

    // Match blitz-paint's render_element and draw_children. Layout uses
    // scale 1; the buffer's fractional output scale is applied separately.
    let scroll = document.as_ref().viewport_scroll();
    let mut transform = Affine::translate((-scroll.x, -scroll.y));
    for (node, offset) in path.into_iter().rev() {
        let location = node.final_layout.location;
        transform = transform.pre_translate(offset)
            * Affine::translate((f64::from(location.x), f64::from(location.y)))
            * node.transform.unwrap_or(Affine::IDENTITY);
        // A scroll moves the contents, never the card's own border box.
        if node.id != slot {
            transform =
                transform.then_translate((-node.scroll_offset.x, -node.scroll_offset.y).into());
        }
    }
    let determinant = transform.determinant();
    if !transform.is_finite() || !determinant.is_finite() || determinant == 0.0 {
        return None;
    }
    let bounds =
        transform.transform_rect_bbox(Rect::new(0.0, 0.0, size.width.into(), size.height.into()));
    if !bounds.is_finite() {
        return None;
    }
    let clipped = bounds.intersect(Rect::new(0.0, 0.0, width.into(), height.into()));
    (clipped.width() > 0.0 && clipped.height() > 0.0).then_some(LogicalRect {
        x: clipped.x0 as f32,
        y: clipped.y0 as f32,
        width: clipped.width() as f32,
        height: clipped.height() as f32,
    })
}
