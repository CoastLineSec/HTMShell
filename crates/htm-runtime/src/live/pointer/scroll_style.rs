//! Blitz's coordinate-based pointer events do their own hit test. They
//! cannot be given the clipped target, and disagree with painting for
//! nested transformed scrollports. For these hits apply only the visual
//! pseudo-states through Blitz's snapshot API. This never selects an action.

use super::LiveDocument;
use blitz_dom::Node;
use blitz_traits::events::Point;
use stylo::values::computed::Overflow;

impl LiveDocument {
    // Even at offset zero, Blitz can pick a descendant past a scroll clip.
    // Switch before resolving styles. Stay on the clipped path until leave,
    // so crossing a clip edge on the same oversized child is observable.
    fn hover_in_transformed_scrollport(&self) -> bool {
        let mut scrollport = false;
        let mut next = self.document.get_hover_node_id();
        while let Some(node) = next.and_then(|id| self.document.get_node(id)) {
            scrollport |= node.primary_styles().is_some_and(|s| {
                matches!(s.slow_clone_overflow_y(), Overflow::Auto | Overflow::Scroll)
                    || matches!(s.slow_clone_overflow_x(), Overflow::Auto | Overflow::Scroll)
            });
            if scrollport && node.transform().is_some() {
                return true;
            }
            next = node.layout_parent.get();
        }
        false
    }

    pub(in crate::live) fn refresh_hover(&mut self, point: Point<f32>) -> bool {
        if self.scrolled_nodes.is_empty() && self.scroll_hover.is_none() {
            let changed = self.document.set_hover_to(point.x, point.y);
            if !changed || !self.hover_in_transformed_scrollport() {
                return changed;
            }
        }
        let hit = crate::hit::hit_target(&self.document, point.x, point.y);
        let cleared = self.document.clear_hover();
        if self.scroll_hover == hit {
            return cleared;
        }
        let old = self
            .document
            .maybe_node_element_ancestors(self.scroll_hover);
        let new = self.document.maybe_node_element_ancestors(hit);
        let common = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        for &id in &old[common..] {
            self.document
                .snapshot_node_and(id, stylo_dom::ElementState::HOVER, Node::unhover);
        }
        for &id in &new[common..] {
            self.document
                .snapshot_node_and(id, stylo_dom::ElementState::HOVER, Node::hover);
        }
        self.scroll_hover = hit;
        true
    }

    pub(super) fn clear_scroll_hover(&mut self) -> bool {
        let Some(slot) = self.scroll_hover.take() else {
            return false;
        };
        for id in self.document.node_element_ancestors(slot) {
            self.document
                .snapshot_node_and(id, stylo_dom::ElementState::HOVER, Node::unhover);
        }
        true
    }

    pub(super) fn press_scroll_target(&mut self, point: Point<f32>) {
        self.refresh_hover(point);
        self.scroll_active = self.scroll_hover;
        if let Some(slot) = self.scroll_active {
            for id in self.document.node_element_ancestors(slot) {
                self.document
                    .snapshot_node_and(id, stylo_dom::ElementState::ACTIVE, Node::active);
            }
        }
    }

    pub(super) fn clear_scroll_active(&mut self) -> bool {
        let Some(slot) = self.scroll_active.take() else {
            return false;
        };
        for id in self.document.node_element_ancestors(slot) {
            self.document
                .snapshot_node_and(id, stylo_dom::ElementState::ACTIVE, Node::unactive);
        }
        true
    }
}
