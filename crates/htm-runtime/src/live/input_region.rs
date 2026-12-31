//! The compositor admits pointer events before individual control hit tests.
//! Keep that gate rectangular, in logical coordinates, and independent of
//! expanded paint/damage bounds (outlines, filter effects and antialiasing).

use super::{LiveDocument, LiveDocumentKind, MarkupProfile, RuntimeError, required_selector};
use crate::model::LogicalRect;
use blitz_dom::{LocalName, Node, local_name};
use blitz_html::HtmlDocument;
use kurbo::Rect;
use stylo::computed_values::filter::single_value::T as Filter;
use stylo::computed_values::visibility::T as Visibility;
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
            let Some(bounds) = self.pointer_button_box(slot) else {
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

    pub(super) fn pointer_button_box(&self, slot: blitz_dom::NodeId) -> Option<LogicalRect> {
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

    fn validate_opener_shape(&self, slot: blitz_dom::NodeId, id: &str) -> Result<(), RuntimeError> {
        let mut current = self.document.get_node(slot);
        while let Some(node) = current {
            if node.transform().as_deref().is_some_and(|transform| {
                let [_, yx, xy, _, _, _] = transform.as_coeffs();
                yx != 0.0 || xy != 0.0
            }) || node
                .primary_styles()
                .is_some_and(|style| !matches!(style.slow_clone_clip_path(), ClipPath::None))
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
                    style.slow_clone_display().outside() == DisplayOutside::None
                        || style.slow_clone_visibility() != Visibility::Visible
                        || style.get_effects().opacity == 0.0
                        // A filter group now also contains raised descendants.
                        // A fully transparent button cannot be a reachable Close.
                        || style.get_effects().filter.0.iter().any(
                            |filter| matches!(filter, Filter::Opacity(amount) if amount.0 == 0.0),
                        )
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
    slot: blitz_dom::NodeId,
    width: u32,
    height: u32,
    clipping: Clip,
) -> Option<LogicalRect> {
    let size = document.get_node(slot)?.final_layout().size;
    if size.width <= 0.0 || size.height <= 0.0 {
        return None;
    }

    let path = crate::hit::paint_path(document, slot)?;
    if clipping != Clip::Viewport && crate::hit::suppressed_by_marker(document, &path) {
        return None;
    }
    let scale = document.viewport().scale_f64();
    let mut transform = crate::hit::root_transform(document);
    let mut clip = Rect::new(0.0, 0.0, width.into(), height.into());
    for (node, offset) in path.into_iter().rev() {
        transform = crate::hit::box_transform(transform.pre_translate(offset), node, scale);
        if clipping == Clip::ScrollBounds
            && let Some(bounds) = crate::hit::clip_path_bounds(node)
        {
            if bounds.is_zero_area() {
                return None;
            }
            clip = clip.intersect(transform.transform_rect_bbox(bounds));
        }
        // A scroll moves the contents, never the target's own border box.
        if node.id != slot {
            // Keep keyboard traversal's bounds policy, but clip the pointer
            // mask to the same padding edge as painting and hit testing.
            if clipping != Clip::Viewport
                && let Some(overflow) =
                    crate::hit::overflow_clip(node, clipping == Clip::ScrollPadding)
            {
                let bounds = transform.transform_rect_bbox(overflow.bounds);
                clip = clip.intersect(bounds);
            }
            transform = crate::hit::content_transform(transform, node);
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

#[test]
fn single_axis_overflow_matches_painted_pixels_pointer_hits_and_button_regions() {
    use anyrender_vello_cpu::VelloCpuImageRenderer;
    use blitz_dom::{DocumentConfig, StyleThreading};
    use blitz_traits::shell::{ColorScheme, Viewport};

    for (axis, open, clipped) in [("x", (36, 64), (64, 36)), ("y", (64, 36), (36, 64))] {
        let html = format!(
            "<!doctype html><style>body{{margin:0}}
            div{{position:absolute;left:16px;top:16px;width:40px;height:40px;
                box-sizing:border-box;border:4px solid transparent;border-radius:16px;
                overflow-{axis}:clip}}
            button{{position:absolute;left:-12px;top:-12px;width:64px;height:64px;
                border:0;padding:0;background:red}}
            </style><div><button></button></div>"
        );
        let mut doc = HtmlDocument::from_html(
            &html,
            DocumentConfig {
                viewport: Some(Viewport::new(100, 100, 1.25, ColorScheme::Dark)),
                style_threading: StyleThreading::Sequential,
                ..Default::default()
            },
        );
        doc.resolve_at_time_origin();
        let id = doc.query_selector("button").unwrap().unwrap();
        let pixels = anyrender::render_to_buffer::<VelloCpuImageRenderer, _>(
            |target| blitz_paint::paint_scene(target, &mut doc, 1.0, 100, 100, 0, 0),
            100,
            100,
        );
        let region = viewport_box(&doc, id, 80, 80, Clip::ScrollPadding).unwrap();
        for ((x, y), visible) in [(open, true), (clipped, false), ((22, 22), true)] {
            let offset = (y * 5 / 4 * 100 + x * 5 / 4) * 4;
            let sample = &pixels[offset..offset + 4];
            let expected = if visible { [255, 0, 0, 255] } else { [0; 4] };
            assert_eq!(sample, expected, "{axis}: paint ({x}, {y})");
            let painted = sample[3] != 0;
            assert_eq!(
                crate::hit::hit_target(&doc, x as f32, y as f32) == Some(id),
                painted,
                "{axis}: hit ({x},{y})"
            );
            assert_eq!(
                rect(&region).contains((x as f64, y as f64)),
                painted,
                "{axis}: bounds {region:?}"
            );
        }
    }
}
