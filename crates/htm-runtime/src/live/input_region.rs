//! The compositor admits pointer events before individual control hit tests.
//! Keep that gate rectangular, in logical coordinates, and independent of
//! expanded paint/damage bounds (outlines, filter effects and antialiasing).

use super::{LiveDocument, LiveDocumentKind, MarkupProfile, RuntimeError, required_selector};
use crate::model::LogicalRect;
use blitz_dom::{LocalName, Node, local_name};
use blitz_html::HtmlDocument;
use kurbo::{Affine, Rect, Vec2};
use stylo::computed_values::visibility::T as Visibility;
use stylo::values::computed::Overflow;
use stylo::values::computed::basic_shape::ClipPath;
use stylo::values::specified::box_::DisplayOutside;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Clip {
    Viewport,
    ScrollBounds,
    ScrollPadding,
}

impl LiveDocument {
    /// Standalone controls may change reachability on hover even without
    /// native readings. No provider lookup or layout resolve.
    pub fn has_standalone_controls(&self) -> bool {
        self.markup == MarkupProfile::Standalone && self.measurements.action_count != 0
    }

    pub fn has_interactive_readings(&self) -> bool {
        self.has_standalone_controls() && self.measurements.binding_count != 0
    }

    pub(super) fn panel_input_suspended(&self) -> bool {
        self.reading_panel_mask.as_ref().is_some_and(Vec::is_empty)
    }

    /// Live only. A candidate must instead pass validate_standalone_input
    /// strictly. Report a panel failure once per outage; cards must unmap.
    pub fn reconcile_reading_input(&mut self) -> Result<(), RuntimeError> {
        if !self.has_standalone_controls() {
            return Ok(());
        }
        if self.kind != LiveDocumentKind::Panel {
            return self.validate_standalone_input();
        }
        let (mask, result) = match self.standalone_input_regions() {
            Ok(regions) => (regions, Ok(())),
            Err(error) => (Vec::new(), Err(error)),
        };
        if self.reading_panel_mask.as_ref() == Some(&mask) {
            return Ok(());
        }
        // A pointer-events change alone has no pixels in the scene diff.
        // The native mask is submitted with a frame, so explicitly request
        // one only when the set of reachable buttons changes.
        if self.reading_panel_mask.is_some() {
            self.render_session.request_full_repaint();
        }
        self.reading_panel_mask = Some(mask);
        if result.is_err() {
            self.pointer_leave();
        }
        result
    }

    /// Validate a staged standalone document at its actual logical viewport,
    /// not at the temporary size used while waiting for Wayland configure.
    /// This is read-only; a closed card needs no frame or renderer to check it.
    pub fn validate_standalone_input(&self) -> Result<(), RuntimeError> {
        if self.markup == MarkupProfile::Standalone {
            self.standalone_input_regions()?;
        }
        Ok(())
    }

    pub(super) fn standalone_card(&self) -> Result<Option<LogicalRect>, RuntimeError> {
        if self.markup != MarkupProfile::Standalone
            || self.kind != LiveDocumentKind::TransientOverlay
        {
            return Ok(None);
        }
        let slot = required_selector(&self.document, self.markup.region_selector(self.kind))?;
        viewport_box(
            &self.document,
            slot,
            self.viewport.logical_width,
            self.viewport.logical_height,
            Clip::Viewport,
        )
        .map(Some)
        .ok_or_else(unreachable_close)
    }

    pub(super) fn standalone_input_regions(&self) -> Result<Vec<LogicalRect>, RuntimeError> {
        let card = self.standalone_card()?;
        let mut regions = Vec::new();
        let mut needs_opener = false;
        let mut found_opener = false;
        for id in self.builtins.action_candidates() {
            let Some(target) = self
                .builtins
                .action_target(id, &self.document, &self.identities)?
            else {
                continue;
            };
            let slot = target.node.slot;
            let routes_overlay = matches!(
                (
                    card.is_some(),
                    target.action,
                    target.overlay_target.as_deref()
                ),
                (true, crate::ShellAction::OverlayClose, None)
                    | (false, crate::ShellAction::OverlayToggle, Some(_))
            );
            // Service buttons can contribute panel input, never a way into
            // or out of a card. A card already owns its entire input box.
            if !routes_overlay
                && (card.is_some()
                    || (target.pipewire_target.is_none()
                        && target.action.standalone_profile().is_none()))
            {
                continue;
            }
            // Match the file's enabled-toggle rule. action_target skips
            // disabled buttons. Hidden/inert markup cannot open the card
            // either, but losing an enabled opener to CSS is a layout error.
            let Some(bounds) = self.standalone_button_box(slot) else {
                if routes_overlay && card.is_none() && !needs_opener {
                    needs_opener = self
                        .document
                        .get_node(slot)
                        .is_some_and(|button| !self.button_ancestors(button).any(hidden_or_inert));
                }
                continue;
            };
            if let Some(card) = &card {
                // Only the authorized self-close can dismiss. Use the real
                // hit path, not a positive layout size: a covering sibling
                // or a clip can make a button impossible to reach.
                let visible = rect(card).intersect(rect(&bounds));
                if visible.width() > 0.0 && visible.height() > 0.0 {
                    let center = visible.center();
                    let path = crate::hit::control_hit_path(
                        &self.document,
                        center.x as f32,
                        center.y as f32,
                    );
                    if self.control_is_hit(slot, &path) {
                        return Ok(vec![card.clone()]);
                    }
                }
            } else {
                self.validate_opener_shape(slot, id)?;
                needs_opener |= routes_overlay;
                let center = rect(&bounds).center();
                let path =
                    crate::hit::control_hit_path(&self.document, center.x as f32, center.y as f32);
                if !self.control_is_hit(slot, &path) {
                    continue;
                }
                found_opener |= routes_overlay;
                // Separate regions, never a bounding union across button gaps.
                regions.push(bounds);
            }
        }
        if card.is_some() {
            return Err(unreachable_close());
        }
        if needs_opener && !found_opener {
            return Err(RuntimeError::InvalidMutationTarget(
                "keep an enabled overlay.toggle button visible and unobstructed when readings change".into(),
            ));
        }
        Ok(regions)
    }

    pub(super) fn standalone_button_box(&self, slot: usize) -> Option<LogicalRect> {
        let button = self.document.get_node(slot)?;
        if !self.button_visible(button) || !crate::hit::control_accepts_pointer(button) {
            return None;
        }
        viewport_box(
            &self.document,
            slot,
            self.viewport.logical_width,
            self.viewport.logical_height,
            Clip::ScrollPadding,
        )
    }

    fn validate_opener_shape(&self, slot: usize, id: &str) -> Result<(), RuntimeError> {
        let mut current = self.document.get_node(slot);
        while let Some(node) = current {
            if node.transform.is_some_and(|transform| {
                let [_, yx, xy, _, _, _] = transform.as_coeffs();
                yx != 0.0 || xy != 0.0
            }) || node
                .primary_styles()
                .is_some_and(|style| !matches!(style.clone_clip_path(), ClipPath::None))
            {
                return Err(RuntimeError::InvalidMutationTarget(format!(
                    "panel button #{id} needs a rectangular input region; remove rotation, skew or clip-path from the button and its ancestors"
                )));
            }
            current = node
                .layout_parent
                .get()
                .and_then(|id| self.document.get_node(id));
        }
        Ok(())
    }

    fn button_ancestors<'a>(&'a self, button: &'a Node) -> impl Iterator<Item = &'a Node> {
        std::iter::successors(Some(button), |n| self.document.get_node(n.parent?))
    }

    // The painter skips hidden ancestors as well as hidden buttons. Pointer
    // and keyboard admission differ, but neither should activate inert content.
    pub(super) fn button_visible(&self, button: &Node) -> bool {
        !self.button_ancestors(button).any(|ancestor| {
            hidden_or_inert(ancestor)
                || ancestor.primary_styles().is_some_and(|style| {
                    style.clone_display().outside() == DisplayOutside::None
                        || style.clone_visibility() != Visibility::Visible
                        || style.get_effects().opacity == 0.0
                })
        })
    }
}

fn hidden_or_inert(node: &Node) -> bool {
    node.element_data().is_some_and(|element| {
        element.has_attr(local_name!("hidden")) || element.has_attr(LocalName::from("inert"))
    })
}

fn unreachable_close() -> RuntimeError {
    RuntimeError::InvalidMutationTarget(
        "standalone overlay requires a reachable overlay.close button; keep its center visible, enabled and uncovered inside the card".into(),
    )
}

fn rect(bounds: &LogicalRect) -> Rect {
    Rect::new(
        bounds.x.into(),
        bounds.y.into(),
        (bounds.x + bounds.width).into(),
        (bounds.y + bounds.height).into(),
    )
}

/// The role uses the card's full transformed rectangle. Keyboard traversal
/// additionally excludes buttons wholly outside a scrolling ancestor.
pub(super) fn viewport_box(
    document: &HtmlDocument,
    slot: usize,
    width: u32,
    height: u32,
    clipping: Clip,
) -> Option<LogicalRect> {
    let root = document.try_root_element()?;
    let mut node = document.get_node(slot)?;
    let size = node.final_layout.size;
    if size.width <= 0.0 || size.height <= 0.0 {
        return None;
    }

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

    // Match blitz-paint's render_element and draw_children. Layout uses
    // scale 1; the buffer's fractional output scale is applied separately.
    let scroll = document.as_ref().viewport_scroll();
    let mut transform = Affine::translate((-scroll.x, -scroll.y));
    let mut clip = Rect::new(0.0, 0.0, width.into(), height.into());
    for (node, offset) in path.into_iter().rev() {
        let location = node.final_layout.location;
        transform = transform.pre_translate(offset)
            * Affine::translate((f64::from(location.x), f64::from(location.y)))
            * node.transform.unwrap_or(Affine::IDENTITY);
        // A scroll moves the contents, never the target's own border box.
        if node.id != slot {
            if clipping != Clip::Viewport
                && node.primary_styles().is_some_and(|style| {
                    style.clone_overflow_x() != Overflow::Visible
                        || style.clone_overflow_y() != Overflow::Visible
                })
            {
                let layout = node.final_layout;
                // For precise button masks the painter and hit test clip to
                // the padding edge. Keep keyboard traversal's bounds policy.
                let border = if clipping == Clip::ScrollPadding {
                    layout.border
                } else {
                    Default::default()
                };
                let bounds = transform.transform_rect_bbox(Rect::new(
                    border.left.into(),
                    border.top.into(),
                    (layout.size.width - border.right).into(),
                    (layout.size.height - border.bottom).into(),
                ));
                clip = clip.intersect(bounds);
            }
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
    let clipped = bounds.intersect(clip);
    (clipped.width() > 0.0 && clipped.height() > 0.0).then_some(LogicalRect {
        x: clipped.x0 as f32,
        y: clipped.y0 as f32,
        width: clipped.width() as f32,
        height: clipped.height() as f32,
    })
}
