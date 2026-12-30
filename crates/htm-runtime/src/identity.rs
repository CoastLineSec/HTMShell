use crate::{ExperimentalNodeIdentity, RuntimeError};
use blitz_html::HtmlDocument;
use std::collections::{BTreeMap, BTreeSet};

/// Wire diagnostics preserve both parts of Blitz's opaque versioned key.
pub(crate) mod wire {
    use blitz_dom::NodeId;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(id: &NodeId, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u64(id.as_u64())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NodeId, D::Error> {
        u64::deserialize(d).map(NodeId::from_u64)
    }
}

/// Live keys retain the engine generation. A separate document-local counter
/// distinguishes dynamically materialized identities, even across slot reuse.
#[derive(Debug, Clone)]
pub(crate) struct IdentityRegistry {
    slots: BTreeMap<blitz_dom::NodeId, u64>,
    last_generation: u64,
}

impl IdentityRegistry {
    pub(crate) fn from_document(document: &HtmlDocument) -> Self {
        Self {
            slots: author_slots(document)
                .into_iter()
                .map(|slot| (slot, 0))
                .collect(),
            last_generation: 0,
        }
    }

    pub(crate) fn identity_for_slot(
        &self,
        document: &HtmlDocument,
        slot: blitz_dom::NodeId,
    ) -> Result<ExperimentalNodeIdentity, RuntimeError> {
        let Some(state) = self.slots.get(&slot) else {
            return Err(RuntimeError::InvalidMutationTarget(format!(
                "Blitz slot {slot} has not been registered"
            )));
        };
        let identity = ExperimentalNodeIdentity {
            slot,
            generation: *state,
        };
        if document.get_node(slot).is_none() {
            return Err(RuntimeError::StaleIdentity {
                slot,
                generation: *state,
            });
        }
        Ok(identity)
    }

    pub(crate) fn activate_created(
        &mut self,
        document: &HtmlDocument,
        slot: blitz_dom::NodeId,
    ) -> Result<ExperimentalNodeIdentity, RuntimeError> {
        if document.get_node(slot).is_none() {
            return Err(RuntimeError::InvalidMutationTarget(format!(
                "new Blitz slot {slot} is not live"
            )));
        }
        if self.slots.contains_key(&slot) {
            return Err(RuntimeError::InvalidMutationTarget(format!(
                "Blitz node {slot} is already live"
            )));
        }
        self.last_generation = self
            .last_generation
            .checked_add(1)
            .ok_or_else(|| RuntimeError::LimitExceeded("identity generation exhausted".into()))?;
        let generation = self.last_generation;
        self.slots.insert(slot, generation);
        Ok(ExperimentalNodeIdentity { slot, generation })
    }

    pub(crate) fn subtree_slots(
        &self,
        document: &HtmlDocument,
        root: ExperimentalNodeIdentity,
    ) -> Result<Vec<blitz_dom::NodeId>, RuntimeError> {
        let root_slot = self.resolve(document, root)?;
        let mut slots = Vec::new();
        let mut stack = vec![root_slot];
        while let Some(slot) = stack.pop() {
            let node = document.get_node(slot).ok_or(RuntimeError::StaleIdentity {
                slot: root.slot,
                generation: root.generation,
            })?;
            slots.push(slot);
            stack.extend(node.children.iter().rev().copied());
        }
        Ok(slots)
    }

    pub(crate) fn retire_removed(
        &mut self,
        document: &HtmlDocument,
        removed_slots: &[blitz_dom::NodeId],
    ) -> Result<Vec<ExperimentalNodeIdentity>, RuntimeError> {
        let mut removed = Vec::with_capacity(removed_slots.len());
        for slot in removed_slots {
            if document.get_node(*slot).is_some() {
                return Err(RuntimeError::InvalidMutationTarget(format!(
                    "removed Blitz slot {slot} is still live"
                )));
            }
            let state = self.slots.remove(slot).ok_or_else(|| {
                RuntimeError::InvalidMutationTarget(format!(
                    "removed Blitz slot {slot} was never registered"
                ))
            })?;
            removed.push(ExperimentalNodeIdentity {
                slot: *slot,
                generation: state,
            });
        }
        Ok(removed)
    }

    pub(crate) fn resolve(
        &self,
        document: &HtmlDocument,
        identity: ExperimentalNodeIdentity,
    ) -> Result<blitz_dom::NodeId, RuntimeError> {
        let Some(state) = self.slots.get(&identity.slot) else {
            return Err(RuntimeError::StaleIdentity {
                slot: identity.slot,
                generation: identity.generation,
            });
        };
        if *state != identity.generation || document.get_node(identity.slot).is_none() {
            return Err(RuntimeError::StaleIdentity {
                slot: identity.slot,
                generation: identity.generation,
            });
        }
        Ok(identity.slot)
    }

    pub(crate) fn live_identities(
        &self,
        document: &HtmlDocument,
    ) -> Result<BTreeMap<blitz_dom::NodeId, ExperimentalNodeIdentity>, RuntimeError> {
        author_slots(document)
            .into_iter()
            .map(|slot| self.identity_for_slot(document, slot).map(|id| (slot, id)))
            .collect()
    }
}

pub(crate) fn author_slots(document: &HtmlDocument) -> Vec<blitz_dom::NodeId> {
    let mut slots = Vec::new();
    let mut seen = BTreeSet::new();
    let mut stack = vec![document.root_node().id];
    while let Some(slot) = stack.pop() {
        if !seen.insert(slot) {
            continue;
        }
        let Some(node) = document.get_node(slot) else {
            continue;
        };
        slots.push(slot);
        stack.extend(node.children.iter().rev().copied());
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_dom::{DocumentConfig, LocalName, QualName, ns};
    use blitz_html::HtmlProvider;
    use std::sync::Arc;

    fn element_name(local: &str) -> QualName {
        QualName {
            prefix: None,
            ns: ns!(html),
            local: LocalName::from(local),
        }
    }

    fn document() -> HtmlDocument {
        let mut document = HtmlDocument::from_html(
            "<!doctype html><html><head></head><body><main id=\"root\"></main></body></html>",
            DocumentConfig {
                html_parser_provider: Some(Arc::new(HtmlProvider)),
                ..Default::default()
            },
        );

        document.resolve_frame(blitz_traits::time::Timestamp::from_duration(
            std::time::Duration::from_secs_f64(0.0),
        ));
        document
    }

    #[test]
    fn removed_identity_is_stale_after_slot_reuse() {
        let mut document = document();
        let parent = document.query_selector("#root").unwrap().unwrap();
        let mut registry = IdentityRegistry::from_document(&document);
        let first_slot = document
            .mutate()
            .create_element(element_name("div"), Vec::new());
        document.mutate().append_children(parent, &[first_slot]);
        let first = registry.activate_created(&document, first_slot).unwrap();
        let subtree = registry.subtree_slots(&document, first).unwrap();
        assert!(document.mutate().remove_and_drop_node(first_slot).is_some());
        registry.retire_removed(&document, &subtree).unwrap();
        assert!(matches!(
            registry.resolve(&document, first),
            Err(RuntimeError::StaleIdentity { .. })
        ));

        let second_slot = document
            .mutate()
            .create_element(element_name("div"), Vec::new());
        document.mutate().append_children(parent, &[second_slot]);
        let second = registry.activate_created(&document, second_slot).unwrap();
        assert_eq!(
            first.slot.as_u64() as u32,
            second.slot.as_u64() as u32,
            "Blitz should reuse the vacant slab slot"
        );
        assert_ne!(first.slot, second.slot);
        assert!(document.get_node(first.slot).is_none());
        assert!(second.generation > first.generation);
        assert!(matches!(
            registry.resolve(&document, first),
            Err(RuntimeError::StaleIdentity { .. })
        ));
        assert_eq!(registry.resolve(&document, second).unwrap(), second_slot);
    }

    #[test]
    fn repeated_reuse_never_aliases_an_old_identity() {
        let mut document = document();
        let parent = document.query_selector("#root").unwrap().unwrap();
        let mut registry = IdentityRegistry::from_document(&document);
        let mut stale = Vec::new();
        for _ in 0..32 {
            let slot = document
                .mutate()
                .create_element(element_name("div"), Vec::new());
            document.mutate().append_children(parent, &[slot]);
            let identity = registry.activate_created(&document, slot).unwrap();
            assert!(
                stale
                    .iter()
                    .all(|old| registry.resolve(&document, *old).is_err())
            );
            let subtree = registry.subtree_slots(&document, identity).unwrap();
            assert!(document.mutate().remove_and_drop_node(slot).is_some());
            registry.retire_removed(&document, &subtree).unwrap();
            stale.push(identity);
        }
        assert!(stale.windows(2).all(|pair| pair[0] != pair[1]));
    }
}
