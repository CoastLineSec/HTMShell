//! Vertical wheel and touchpad input for authored overflow containers.

use super::{LiveDocument, RuntimeError};
use blitz_dom::Node;
use stylo::values::computed::Overflow;

fn vertical_extent(node: &Node) -> f64 {
    let scrollable = node.primary_styles().is_some_and(|style| {
        matches!(
            style.slow_clone_overflow_y(),
            Overflow::Auto | Overflow::Scroll
        )
    });
    let extent = node.final_layout().scroll_height();
    if scrollable && extent.is_finite() && extent > 0.0 {
        f64::from(extent)
    } else {
        0.0
    }
}

impl LiveDocument {
    /// Move the innermost vertical scroll container under the current pointer.
    /// Positive deltas move down in logical pixels. A press owns its gesture;
    /// this never adjusts a range or transfers excess motion to another box.
    pub fn pointer_scroll_vertical(&mut self, delta: f64) -> Result<bool, RuntimeError> {
        if !delta.is_finite() {
            return Err(RuntimeError::InvalidMutationTarget(
                "vertical scroll delta must be finite".into(),
            ));
        }
        let Some(point) = self.last_pointer else {
            return Ok(false);
        };
        if delta == 0.0 || self.pressed_range.is_some() || self.pressed_action.is_some() {
            return Ok(false);
        }
        let root = self.document.try_root_element().map(|node| node.id);
        for slot in crate::hit::control_hit_path(&self.document, point.x, point.y) {
            let Some(node) = self.document.get_node(slot) else {
                continue;
            };
            if Some(slot) == root || !crate::hit::control_accepts_pointer(node) {
                continue;
            }
            let extent = vertical_extent(node);
            if extent == 0.0 {
                continue;
            }
            let next = (node.scroll_offset().y + delta).clamp(0.0, extent);
            if next == node.scroll_offset().y {
                return Ok(false);
            }
            let identity = self.identities.identity_for_slot(&self.document, slot)?;
            // Blitz's wheel dispatcher chains to ancestors and the viewport.
            // Change only the selected layout offset read by paint and hit tests.
            let node = self
                .document
                .get_node_mut(slot)
                .ok_or(RuntimeError::StaleIdentity {
                    slot,
                    generation: identity.generation,
                })?;
            node.scroll_offset_mut().y = next;
            if next > 0.0 {
                self.scrolled_nodes.insert(identity);
            } else {
                self.scrolled_nodes.remove(&identity);
            }
            self.refresh_hover(point);
            self.resolve();
            return Ok(true);
        }
        Ok(false)
    }

    /// Content can shrink after a provider batch or viewport change. Inspect
    /// only boxes with an offset, never the full tree or a reused row's slot.
    pub(in crate::live) fn clamp_scrolled_nodes(&mut self) -> bool {
        let mut changed = false;
        self.scrolled_nodes.retain(|&identity| {
            let Ok(slot) = self.identities.resolve(&self.document, identity) else {
                return false;
            };
            let Some(node) = self.document.get_node_mut(slot) else {
                return false;
            };
            let extent = vertical_extent(node);
            if node.scroll_offset().y > extent {
                node.scroll_offset_mut().y = extent;
                changed = true;
            }
            node.scroll_offset().y > 0.0
        });
        if changed
            && self.pressed_range.is_none()
            && self.pressed_action.is_none()
            && let Some(point) = self.last_pointer
        {
            self.refresh_hover(point);
        }
        changed
    }
}

#[cfg(test)]
mod tests;
