use std::sync::Arc;

use blitz_dom::{LocalName, ns};
use blitz_html::HtmlDocument;

use crate::ShellAction;
use crate::component::ComponentInputName;
use crate::package::{PackageId, PackageSnapshotGeneration};

/// A statically authorized target, never a registry query or an event argument.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ComponentActionTarget {
    None,
    /// Exact standalone overlay template, resolved on the invoking output.
    /// Manifest toggles continue to use the implicit pair (None).
    Overlay(Arc<str>),
    Clock(Arc<str>),
    PipeWireDefaultSink,
    PipeWireDefaultSource,
}

impl ComponentActionTarget {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Overlay(id) | Self::Clock(id) => Some(id),
            Self::PipeWireDefaultSink => Some("pipewire.default_sink"),
            Self::PipeWireDefaultSource => Some("pipewire.default_source"),
        }
    }

    pub const fn category(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Overlay(_) => "standalone-overlay",
            Self::Clock(_) => "root-clock",
            Self::PipeWireDefaultSink => "pipewire-default-sink",
            Self::PipeWireDefaultSource => "pipewire-default-source",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SurfaceActionReferenceOwner {
    package_id: PackageId,
    surface_id: Arc<str>,
}

impl SurfaceActionReferenceOwner {
    pub(crate) fn new(package_id: PackageId, surface_id: String) -> Self {
        Self {
            package_id,
            surface_id: surface_id.into(),
        }
    }

    pub fn package_id(&self) -> &PackageId {
        &self.package_id
    }
    pub fn surface_id(&self) -> &str {
        &self.surface_id
    }

    pub fn deterministic_string(&self) -> String {
        format!("{}:surface.{}", self.package_id, self.surface_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceActionReferenceAuthorization {
    owner: SurfaceActionReferenceOwner,
    name: ComponentInputName,
    action: ShellAction,
    target: ComponentActionTarget,
    standalone_profile_binding: Option<crate::StateBindingKey>,
    ordinal: u16,
}

impl SurfaceActionReferenceAuthorization {
    pub(crate) fn new(
        owner: SurfaceActionReferenceOwner,
        name: ComponentInputName,
        action: ShellAction,
        target: ComponentActionTarget,
        ordinal: u16,
    ) -> Self {
        Self {
            owner,
            name,
            action,
            target,
            standalone_profile_binding: None,
            ordinal,
        }
    }

    /// Manifest component actions keep their authored profile guards. Only a
    /// standalone surface derives one from its fixed choice at grant time.
    pub(crate) fn with_standalone_guards(mut self) -> Self {
        self.standalone_profile_binding = self.action.standalone_profile().map(|(_, key)| key);
        self
    }

    pub fn owner(&self) -> &SurfaceActionReferenceOwner {
        &self.owner
    }
    pub fn name(&self) -> &ComponentInputName {
        &self.name
    }
    pub const fn action(&self) -> ShellAction {
        self.action
    }
    pub fn target(&self) -> &ComponentActionTarget {
        &self.target
    }
    pub const fn ordinal(&self) -> u16 {
        self.ordinal
    }

    pub fn required_enabled_binding(&self) -> Option<crate::StateBindingKey> {
        match (self.action, &self.target) {
            (
                ShellAction::PipeWireAudioMute
                | ShellAction::PipeWireAudioUnmute
                | ShellAction::PipeWireAudioToggleMute,
                ComponentActionTarget::PipeWireDefaultSink,
            ) => Some(crate::StateBindingKey::PipeWireDefaultSinkCanSetMute),
            (
                ShellAction::PipeWireAudioMute
                | ShellAction::PipeWireAudioUnmute
                | ShellAction::PipeWireAudioToggleMute,
                ComponentActionTarget::PipeWireDefaultSource,
            ) => Some(crate::StateBindingKey::PipeWireDefaultSourceCanSetMute),
            (ShellAction::PipeWireDefaultsClearPreferredSink, _) => {
                Some(crate::StateBindingKey::PipeWireConfiguredSinkCanClear)
            }
            (ShellAction::PipeWireDefaultsClearPreferredSource, _) => {
                Some(crate::StateBindingKey::PipeWireConfiguredSourceCanClear)
            }
            _ => self.standalone_profile_binding,
        }
    }

    pub fn deterministic_id(&self, generation: PackageSnapshotGeneration) -> String {
        // Aliases and ordinals are unique within an immutable surface snapshot.
        // The exact target remains in the descriptor and semantic plan, not in
        // every recursively forwarded identity. Changing it creates a fresh
        // snapshot generation rather than mutating this authorization.
        format!(
            "{}@{}:action.{}:{}:{}:{}",
            self.owner.deterministic_string(),
            generation.get(),
            self.name,
            self.action.as_str(),
            self.target.category(),
            self.ordinal,
        )
    }
}

/// One immutable invocation capability. It exposes no service object or registry.
#[derive(Debug, Clone)]
pub struct ComponentActionReferenceValue {
    id: Arc<str>,
    authorization: Arc<SurfaceActionReferenceAuthorization>,
    forwarding: Arc<[Arc<str>]>,
}

impl ComponentActionReferenceValue {
    pub(crate) fn new(
        id: Arc<str>,
        authorization: Arc<SurfaceActionReferenceAuthorization>,
        forwarding: Arc<[Arc<str>]>,
    ) -> Self {
        Self {
            id,
            authorization,
            forwarding,
        }
    }

    pub fn deterministic_id(&self) -> &str {
        &self.id
    }
    pub fn authorization(&self) -> &Arc<SurfaceActionReferenceAuthorization> {
        &self.authorization
    }
    pub fn forwarding_provenance(&self) -> &[Arc<str>] {
        &self.forwarding
    }
    pub fn action(&self) -> ShellAction {
        self.authorization.action()
    }
    pub fn target(&self) -> &ComponentActionTarget {
        self.authorization.target()
    }
}

impl PartialEq for ComponentActionReferenceValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for ComponentActionReferenceValue {}
impl PartialOrd for ComponentActionReferenceValue {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ComponentActionReferenceValue {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.id.cmp(&other.id)
    }
}
impl std::hash::Hash for ComponentActionReferenceValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.id, state);
    }
}

/// The first component action profile excludes all contextual and numeric actions.
pub const COMPONENT_ACTION_REFERENCE_ACTIONS: [ShellAction; 14] = [
    ShellAction::OverlayToggle,
    ShellAction::OverlayClose,
    ShellAction::OverlayActivate,
    ShellAction::ClockEnable,
    ShellAction::ClockDisable,
    ShellAction::ClockToggle,
    ShellAction::PowerProfileSetPowerSaver,
    ShellAction::PowerProfileSetBalanced,
    ShellAction::PowerProfileSetPerformance,
    ShellAction::PipeWireAudioMute,
    ShellAction::PipeWireAudioUnmute,
    ShellAction::PipeWireAudioToggleMute,
    ShellAction::PipeWireDefaultsClearPreferredSink,
    ShellAction::PipeWireDefaultsClearPreferredSource,
];

/// Validate even unused Clock authorizations against the original root-owned
/// document. Component definitions and inert repeat templates cannot grant a
/// document-local target through their eventual generated node IDs.
pub(crate) fn validate_surface_action_targets(
    document: &HtmlDocument,
    authorizations: &[Arc<SurfaceActionReferenceAuthorization>],
    package: &PackageId,
    logical_source: &str,
) -> Result<(), crate::PackageLoadError> {
    let targets = authorizations
        .iter()
        .filter_map(|authorization| match authorization.target() {
            ComponentActionTarget::Clock(id) => Some((id.as_ref(), authorization)),
            _ => None,
        })
        .collect::<Vec<_>>();
    if targets.is_empty() {
        return Ok(());
    }
    let mut occurrences = std::collections::BTreeMap::<&str, Vec<bool>>::new();
    let mut pending = vec![document.root_node().id];
    while let Some(slot) = pending.pop() {
        let Some(node) = document.get_node(slot) else {
            continue;
        };
        if let Some(element) = node.element_data() {
            if element.name.ns == ns!(html) && element.name.local.as_str() == "template" {
                continue;
            }
            if let Some(id) = element.attr(LocalName::from("id"))
                && targets.iter().any(|(target, _)| *target == id)
            {
                let is_clock = element.name.ns == ns!(html)
                    && element.attr(LocalName::from("data-htm-element")) == Some("clock-text")
                    && element.name.local.as_str() == "time";
                occurrences.entry(id).or_default().push(is_clock);
            }
        }
        pending.extend(node.children.iter().copied());
    }
    for (target, authorization) in targets {
        if !matches!(occurrences.get(target).map(Vec::as_slice), Some([true])) {
            return Err(crate::PackageLoadError::new(
                crate::PackageErrorKind::SurfaceActionTargetInvalid,
                format!("surface `{}` action-reference alias `{}` target `#{target}` must identify exactly one root-owned clock-text declaration", authorization.owner().surface_id(), authorization.name()),
            ).in_package(package.to_string()).at(logical_source));
        }
    }
    Ok(())
}
