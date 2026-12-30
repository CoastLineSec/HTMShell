//! Structural requirements shared by live document loading and package preflight.

use super::{
    BuiltInElementIndex, HtmlDocument, LiveDocumentKind, NodeData, RuntimeError, ShellAction,
};
use crate::component::InstantiatedDocument;

/// Native placement and author markup are independent. Only an admitted
/// standalone entry can opt out of the existing required control contract.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MarkupProfile {
    RequiredControls,
    Standalone,
}

impl MarkupProfile {
    pub(super) fn for_surface(
        surface: Option<&crate::SurfaceTemplate>,
        kind: LiveDocumentKind,
    ) -> Result<Self, RuntimeError> {
        let Some(surface) = surface.filter(|surface| surface.is_standalone()) else {
            return Ok(Self::RequiredControls);
        };
        match (surface.kind(), kind) {
            (crate::SurfaceKind::Panel, LiveDocumentKind::Panel)
            | (crate::SurfaceKind::Overlay, LiveDocumentKind::TransientOverlay) => {
                Ok(Self::Standalone)
            }
            _ => Err(RuntimeError::InvalidPackage(format!(
                "standalone surface #{} cannot be instantiated as {kind:?}",
                surface.id()
            ))),
        }
    }

    pub(super) fn primary_action_slot(
        self,
        kind: LiveDocumentKind,
        document: &HtmlDocument,
        component_actions: &[crate::ComponentActionConsumerRecord],
    ) -> Result<Option<blitz_dom::NodeId>, RuntimeError> {
        if self == Self::Standalone {
            // Standalone actions are registered buttons, never legacy ID shortcuts.
            return Ok(None);
        }
        let mut primary = None;
        for &(selector, action) in kind.required_selectors() {
            let slot = required_live_selector(document, selector, action, component_actions)?;
            if selector == kind.primary_action_selector() {
                primary = Some(slot);
            }
        }
        let slot = primary.ok_or_else(|| missing_selector(kind.primary_action_selector()))?;
        Ok(Some(slot))
    }

    pub(super) fn region_selector(self, kind: LiveDocumentKind) -> &'static str {
        match self {
            Self::RequiredControls => kind.region_selector(),
            // Projection leaves exactly one declared root. On an overlay
            // this element is the card, not a wrapper around another ID.
            Self::Standalone => "[data-htm-surface]",
        }
    }
}

impl LiveDocumentKind {
    // Only the three named overlay controls may be provided by an
    // action-reference consumer instead of an explicit root ID.
    pub(super) fn required_selectors(self) -> &'static [(&'static str, Option<ShellAction>)] {
        match self {
            Self::SingleOverlay => &[
                ("#shell-card", None),
                ("#primary-action", None),
                ("#status-label", None),
            ],
            Self::Panel => &[
                ("#panel-root", None),
                ("#overlay-toggle", Some(ShellAction::OverlayToggle)),
            ],
            Self::TransientOverlay => &[
                ("#overlay-card", None),
                ("#overlay-close", Some(ShellAction::OverlayClose)),
                ("#overlay-action", Some(ShellAction::OverlayActivate)),
                ("#overlay-status", None),
            ],
        }
    }

    pub(crate) fn preflight_markup(
        self,
        root: &InstantiatedDocument,
        builtins: &BuiltInElementIndex,
    ) -> Result<(), RuntimeError> {
        let document = &root.document;
        for &(selector, action) in self.required_selectors() {
            let slot = required_live_selector(document, selector, action, &root.action_consumers)?;
            validate_host_slot(document, selector, slot)?;
            let Some(expected) = action else { continue };
            // Pointer dispatch uses ID shortcuts only for documents without
            // built-ins. Test registration, not current enabled/visible state.
            let matches = if builtins.is_empty() {
                document
                    .get_node(slot)
                    .and_then(|node| node.element_data())
                    .is_some_and(|element| element.name.local.as_str() == "button")
            } else {
                builtins.action_candidates().any(|id| {
                    builtins
                        .indexed_node(id)
                        .is_some_and(|node| node.slot == slot)
                        && builtins
                            .element(id)
                            .is_some_and(|element| element.action == Some(expected))
                })
            };
            if !matches {
                return Err(RuntimeError::InvalidMutationTarget(format!(
                    "{selector} requires a button for `{}`",
                    expected.as_str()
                )));
            }
        }

        // The legacy host mutates these direct text nodes during admission,
        // even on an initially closed overlay. It never writes to built-ins.
        if builtins.is_empty() {
            let status = match self {
                Self::Panel => "#panel-status",
                Self::TransientOverlay => "#overlay-status",
                Self::SingleOverlay => "#status-label",
            };
            for selector in [status, "#surface-id-label", "#output-label"] {
                let slot = document
                    .query_selector(selector)
                    .map_err(|error| RuntimeError::InvalidMutationTarget(format!("{error:?}")))?;
                let Some(slot) = slot else {
                    if selector == status {
                        return Err(missing_selector(selector));
                    }
                    continue;
                };
                validate_host_slot(document, selector, slot)?;
                text_target(document, slot, selector)?;
            }
        }
        Ok(())
    }
}

pub(super) fn required_live_selector(
    document: &HtmlDocument,
    selector: &str,
    replacement_action: Option<ShellAction>,
    component_actions: &[crate::ComponentActionConsumerRecord],
) -> Result<blitz_dom::NodeId, RuntimeError> {
    if let Some(slot) = document
        .query_selector(selector)
        .map_err(|error| RuntimeError::InvalidMutationTarget(format!("{error:?}")))?
    {
        return Ok(slot);
    }
    if let Some(action) = replacement_action
        && let Some(consumer) = component_actions
            .iter()
            .find(|consumer| consumer.action_reference().action() == action)
    {
        return Ok(consumer.node_slot());
    }
    Err(missing_selector(selector))
}

fn missing_selector(selector: &str) -> RuntimeError {
    RuntimeError::InvalidMutationTarget(format!("selector `{selector}` did not match"))
}

pub(super) fn text_target(
    document: &HtmlDocument,
    parent: blitz_dom::NodeId,
    selector: &str,
) -> Result<blitz_dom::NodeId, RuntimeError> {
    document
        .get_node(parent)
        .and_then(|node| {
            node.children.iter().copied().find(|child| {
                document
                    .get_node(*child)
                    .is_some_and(|node| matches!(node.data, NodeData::Text(_)))
            })
        })
        .ok_or_else(|| {
            RuntimeError::InvalidMutationTarget(format!("{selector} does not contain a text node"))
        })
}

fn validate_host_slot(
    document: &HtmlDocument,
    selector: &str,
    slot: blitz_dom::NodeId,
) -> Result<(), RuntimeError> {
    if document
        .query_selector_all(selector)
        .map_err(|error| RuntimeError::InvalidMutationTarget(format!("{error:?}")))?
        .len()
        > 1
    {
        return Err(RuntimeError::InvalidMutationTarget(format!(
            "{selector} is not unique"
        )));
    }
    let mut current = Some(slot);
    while let Some(node) = current.and_then(|id| document.get_node(id)) {
        if node
            .element_data()
            .is_some_and(|element| element.name.local.as_str() == "template")
        {
            return Err(RuntimeError::InvalidMutationTarget(format!(
                "{selector} cannot be supplied by an inert template"
            )));
        }
        current = node.parent;
    }
    Ok(())
}
