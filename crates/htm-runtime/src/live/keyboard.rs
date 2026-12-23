//! Button-only keyboard focus in one transient overlay. The host owns the
//! opt-in, mapped seat focus and key transitions; this never sends a key or a
//! synthetic pointer event to the document.

use super::{ExperimentalNodeIdentity, LiveDocument, LiveDocumentKind, RuntimeError, input_region};
use blitz_dom::{LocalName, local_name};
use std::collections::BTreeMap;
use stylo::computed_values::visibility::T as Visibility;
use stylo::values::specified::box_::DisplayOutside;

#[cfg(test)]
mod tests;

impl LiveDocument {
    /// Cycle through enabled action buttons in the current expanded DOM order.
    /// The first traversal starts at the first (reverse: last) eligible button.
    pub fn keyboard_traverse(&mut self, reverse: bool) -> Result<bool, RuntimeError> {
        if !self.accepts_keyboard_input() {
            return Ok(false);
        }

        // Registry order is not document order: component consumers are
        // registered separately, and keyed rows can move without new slots.
        // Collect identities only, never queued or cached actions.
        let mut enabled = BTreeMap::new();
        self.find_enabled_action(|node| {
            enabled.insert(node.slot, node);
            false
        })?;
        let mut slots = crate::identity::author_slots(&self.document);
        if reverse {
            slots.reverse();
        }
        let mut first = None;
        let mut next = None;
        let mut after_focus = self.keyboard_focus.is_none();
        for slot in slots {
            let Some(&node) = enabled.get(&slot) else {
                continue;
            };
            if !self.keyboard_button_eligible(node) {
                continue;
            }
            first.get_or_insert(node);
            if after_focus {
                next = Some(node);
                break;
            }
            after_focus = self.keyboard_focus == Some(node);
        }
        let Some(node) = next.or(first) else {
            return Ok(self.keyboard_blur());
        };
        self.keyboard_focus = Some(node);
        let changed = self.document.set_focus_to(node.slot);
        if changed {
            self.resolve();
        }
        Ok(changed)
    }

    /// Resolve a fresh activation against the live guards. Always drain
    /// `take_action` after this: the result reports redraw, not dispatch.
    pub fn keyboard_activate(&mut self) -> Result<bool, RuntimeError> {
        if !self.accepts_keyboard_input() {
            return Ok(false);
        }
        let Some(focus) = self.keyboard_focus else {
            return Ok(false);
        };
        if !self.keyboard_focus_valid(focus) {
            return Ok(self.keyboard_blur());
        }
        let Some(activation) = self.find_enabled_action(|node| node == focus)? else {
            return Ok(self.keyboard_blur());
        };
        self.pending_action = Some(activation.action);
        Ok(false)
    }

    /// Forget focus on keyboard leave or unmap without invoking the button.
    pub fn keyboard_blur(&mut self) -> bool {
        if !self.clear_keyboard_focus() {
            return false;
        }
        self.resolve();
        true
    }

    fn accepts_keyboard_input(&self) -> bool {
        self.kind == LiveDocumentKind::TransientOverlay
            && self.pressed_action.is_none()
            && self.pressed_range.is_none()
    }

    pub(super) fn clear_keyboard_focus(&mut self) -> bool {
        if self.keyboard_focus.take().is_none() {
            return false;
        }
        self.document.clear_focus();
        true
    }

    pub(super) fn reconcile_keyboard_focus(&mut self) -> bool {
        self.keyboard_focus
            .is_some_and(|node| !self.keyboard_focus_valid(node))
            && self.clear_keyboard_focus()
    }

    fn keyboard_focus_valid(&self, node: ExperimentalNodeIdentity) -> bool {
        self.document.get_focussed_node_id() == Some(node.slot)
            && self.identities.resolve(&self.document, node).is_ok()
            && self.keyboard_button_eligible(node)
    }

    fn keyboard_button_eligible(&self, node: ExperimentalNodeIdentity) -> bool {
        let Some(button) = self.document.get_node(node.slot) else {
            return false;
        };
        if !button.element_data().is_some_and(|element| {
            element.name.local == local_name!("button")
                && !element.has_attr(local_name!("disabled"))
                && element
                    .attr_parsed::<i32>(local_name!("tabindex"))
                    .is_none_or(|index| index >= 0)
        }) {
            return false;
        }
        // The painter skips hidden ancestors as well as hidden buttons.
        // Pointer hit testing is deliberately not a keyboard selection rule.
        let mut current = Some(button);
        while let Some(ancestor) = current {
            if ancestor.element_data().is_some_and(|element| {
                element.has_attr(local_name!("hidden"))
                    || element.has_attr(LocalName::from("inert"))
            }) || ancestor.primary_styles().is_some_and(|style| {
                style.clone_display().outside() == DisplayOutside::None
                    || style.clone_visibility() != Visibility::Visible
                    || style.get_effects().opacity == 0.0
            }) {
                return false;
            }
            current = ancestor.parent.and_then(|id| self.document.get_node(id));
        }
        input_region::viewport_box(
            &self.document,
            node.slot,
            self.viewport.logical_width,
            self.viewport.logical_height,
            true,
        )
        .is_some()
    }
}
