use crate::component_action::{ComponentActionReferenceValue, SurfaceActionReferenceAuthorization};
use crate::component_resource::{ResourceOriginAssociation, SurfaceResourceOwner};
use crate::package::{
    PackageAlias, PackageErrorKind, PackageId, PackageLoadError, PackageSchemaSource,
    PackageSnapshotGeneration, ResolvedPackage,
};
use crate::style_owner::{StyleActivationMode, StyleOwnedNodeKind, StyleOwnerId, StyleOwnership};
use crate::{
    ComponentResourceCatalog, ComponentResourceDeclaration, ComponentResourceKind,
    ComponentResourceName, ComponentResourceUsage, ComponentStylesheetPath,
};
use crate::{
    ExperimentalNodeIdentity, ItemBindingKey, NumericValue, StateBindingKey, StateBindingScope,
    StateToken, StateValueFormat, StateValueKind,
};
use blitz_dom::node::{ImageData, NodeData, RasterImageData, SpecialElementData, SvgImageData};
use blitz_dom::{Attribute, DocumentConfig, LocalName, QualName, ns};
use blitz_html::{DocumentHtmlParser, HtmlDocument};
use html5ever::TokenizerResult;
use html5ever::buffer_queue::BufferQueue;
use html5ever::tokenizer::{TagKind, TokenSink, TokenSinkResult, Tokenizer};
use html5ever::tree_builder::{TreeBuilder, TreeBuilderOpts};
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex, Weak};

mod literals;
mod semantic_version;
pub(crate) use literals::parse_component_input_default;
pub(crate) use literals::parse_component_input_literal;
use semantic_version::{SemanticVersionBuilder, SharedSemanticVersion};

pub const MAX_COMPONENT_NAME_BYTES: usize = 64;
pub const MAX_COMPONENT_EXPORTS_PER_PACKAGE: usize = 256;
pub const MAX_COMPONENT_EXPORTS_PER_GRAPH: usize = 4_096;
pub const MAX_COMPONENT_SOURCE_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_COMPONENT_SOURCE_NODES: usize = 10_000;
pub const MAX_COMPONENT_INSTANCES_PER_DOCUMENT: usize = 4_096;
pub const MAX_COMPONENT_REFERENCES_PER_DOCUMENT: usize = 256;
pub const MAX_COMPONENT_NESTING_DEPTH: usize = 32;
pub const MAX_COMPONENT_EXPANDED_NODES: usize = 50_000;
pub const MAX_COMPONENT_INPUTS: usize = 64;
pub const MAX_COMPONENT_INPUT_NAME_BYTES: usize = 64;
pub const MAX_COMPONENT_INPUT_STRING_BYTES: usize = 4_096;
pub const MAX_COMPONENT_INPUT_LITERAL_BYTES: usize = 16 * 1_024;
pub const MAX_COMPONENT_INPUT_ATTRIBUTES: usize = 64;
pub const MAX_RESOURCE_REFERENCE_VALUES_PER_PREPARED_ROOT: usize = 16_384;
pub const MAX_STATE_REFERENCE_VALUES_PER_PREPARED_ROOT: usize = 16_384;
pub const MAX_STATE_REFERENCE_CONSUMER_BINDINGS_PER_PREPARED_ROOT: usize = 50_000;
pub const MAX_ACTION_REFERENCE_VALUES_PER_PREPARED_ROOT: usize = 16_384;
pub const MAX_ACTION_EVENT_BINDINGS_PER_PREPARED_ROOT: usize = 50_000;

fn increment_action_count(count: &mut usize, binding: bool) -> Result<(), PackageLoadError> {
    let (limit, kind, label) = if binding {
        (
            MAX_ACTION_EVENT_BINDINGS_PER_PREPARED_ROOT,
            PackageErrorKind::ComponentActionReferenceConsumerBindingLimit,
            "event bindings",
        )
    } else {
        (
            MAX_ACTION_REFERENCE_VALUES_PER_PREPARED_ROOT,
            PackageErrorKind::ComponentActionReferenceValueLimit,
            "values",
        )
    };
    let next = count.checked_add(1).ok_or_else(|| {
        PackageLoadError::new(kind, format!("action-reference {label} count overflowed"))
    })?;
    if next > limit {
        return Err(PackageLoadError::new(
            kind,
            format!("prepared root exceeds {limit} action-reference {label}"),
        ));
    }
    *count = next;
    Ok(())
}

#[cfg(test)]
mod action_reference_limit_tests {
    use super::*;

    #[test]
    fn action_value_and_binding_counters_accept_exact_limits_and_reject_one_over() {
        for (binding, limit, kind) in [
            (
                false,
                MAX_ACTION_REFERENCE_VALUES_PER_PREPARED_ROOT,
                PackageErrorKind::ComponentActionReferenceValueLimit,
            ),
            (
                true,
                MAX_ACTION_EVENT_BINDINGS_PER_PREPARED_ROOT,
                PackageErrorKind::ComponentActionReferenceConsumerBindingLimit,
            ),
        ] {
            let mut count = limit - 1;
            increment_action_count(&mut count, binding).unwrap();
            assert_eq!(count, limit);
            assert_eq!(
                increment_action_count(&mut count, binding)
                    .unwrap_err()
                    .kind(),
                kind
            );
            assert_eq!(
                count, limit,
                "failed increments must not modify the counter"
            );
            let mut overflow = usize::MAX;
            assert_eq!(
                increment_action_count(&mut overflow, binding)
                    .unwrap_err()
                    .kind(),
                kind
            );
        }
    }
}

fn increment_state_consumer_binding_count(count: &mut usize) -> Result<(), PackageLoadError> {
    *count = count.checked_add(1).ok_or_else(|| {
        PackageLoadError::new(
            PackageErrorKind::ComponentStateReferenceConsumerBindingLimit,
            "state-reference consumer binding count overflowed",
        )
    })?;
    if *count > MAX_STATE_REFERENCE_CONSUMER_BINDINGS_PER_PREPARED_ROOT {
        return Err(PackageLoadError::new(
            PackageErrorKind::ComponentStateReferenceConsumerBindingLimit,
            format!(
                "prepared root exceeds {MAX_STATE_REFERENCE_CONSUMER_BINDINGS_PER_PREPARED_ROOT} state-reference consumer bindings"
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod state_reference_limit_tests {
    use super::*;

    #[test]
    fn state_consumer_binding_counter_accepts_exact_limit_and_rejects_one_over() {
        let mut count = MAX_STATE_REFERENCE_CONSUMER_BINDINGS_PER_PREPARED_ROOT - 1;
        increment_state_consumer_binding_count(&mut count).unwrap();
        assert_eq!(
            count,
            MAX_STATE_REFERENCE_CONSUMER_BINDINGS_PER_PREPARED_ROOT
        );
        assert_eq!(
            increment_state_consumer_binding_count(&mut count)
                .unwrap_err()
                .kind(),
            PackageErrorKind::ComponentStateReferenceConsumerBindingLimit
        );
    }
}

#[cfg(test)]
mod item_reference_tests {
    use super::*;

    #[test]
    fn only_item_prototypes_resolve_exact_typed_item_assignments() {
        let package = PackageId::parse("org.example.repeated").unwrap();
        let component = ComponentName::parse("device-row").unwrap();
        let input = ComponentInputName::parse("display").unwrap();
        let bind = |input_type, value_type, assignment: &str, item_source| {
            let declaration = ComponentInputDeclaration::new(
                input.clone(),
                input_type,
                true,
                None,
                None,
                value_type,
            );
            resolve_component_input_bindings(
                &[declaration],
                vec![(input.clone(), assignment.to_owned())],
                &package,
                &component,
                "panel.html",
                None,
                None,
                &[],
                &[],
                &[],
                &[],
                item_source,
            )
        };
        let devices = Some(ItemPrototypeSource::UPowerDevices);
        let channels = Some(ItemPrototypeSource::PipeWireChannels);
        for field in [
            ComponentRepeatItemField::Model,
            ComponentRepeatItemField::Percentage,
            ComponentRepeatItemField::State,
            ComponentRepeatItemField::PositionName,
            ComponentRepeatItemField::Volume,
            ComponentRepeatItemField::Status,
        ] {
            let (source, other) = match field {
                ComponentRepeatItemField::Model
                | ComponentRepeatItemField::Percentage
                | ComponentRepeatItemField::State => (devices, channels),
                _ => (channels, devices),
            };
            let bindings = bind(
                ComponentInputType::StateReference,
                Some(field.value_type()),
                field.assignment(),
                source,
            )
            .unwrap();
            assert_eq!(
                bindings.values()[0].value,
                ComponentInputBindingValue::ItemState(field)
            );
            for rejected in [None, other] {
                assert_eq!(
                    bind(
                        ComponentInputType::StateReference,
                        Some(field.value_type()),
                        field.assignment(),
                        rejected,
                    )
                    .unwrap_err()
                    .kind(),
                    PackageErrorKind::ComponentStateReferenceAssignmentMalformed
                );
            }
        }
        for assignment in [
            "item.native_path",
            "item:native_path",
            "item:Model",
            "item:model ",
            "state:device",
            "input:device",
        ] {
            assert_eq!(
                bind(
                    ComponentInputType::StateReference,
                    Some(ComponentStateValueType::String),
                    assignment,
                    devices,
                )
                .unwrap_err()
                .kind(),
                PackageErrorKind::ComponentStateReferenceAssignmentMalformed
            );
        }
        assert_eq!(
            bind(
                ComponentInputType::StateReference,
                Some(ComponentStateValueType::String),
                "item:percentage",
                devices,
            )
            .unwrap_err()
            .kind(),
            PackageErrorKind::ComponentStateReferenceAssignmentTypeMismatch
        );
        let literals = bind(ComponentInputType::String, None, "item:model", devices).unwrap();
        assert_eq!(
            literals.values()[0].value,
            ComponentInputBindingValue::Literal(Arc::new(ComponentInputValue::String(
                "item:model".to_owned()
            )))
        );
    }
}
pub const MAX_COMPONENT_SLOTS: usize = 32;
pub const MAX_COMPONENT_SLOT_NAME_BYTES: usize = 64;

const COMPONENT_ATTRIBUTE: &str = "data-htm-component";
const BUILTIN_ATTRIBUTE: &str = "data-htm-element";
const USE_ELEMENT: &str = "htm-use";
const TEMPLATE_ELEMENT: &str = "template";
const SLOT_ELEMENT: &str = "slot";
const BIND_ATTRIBUTE: &str = "data-htm-bind";
const FORMAT_ATTRIBUTE: &str = "data-htm-format";
const STATE_ATTRIBUTE: &str = "data-htm-state";
const ENABLED_BIND_ATTRIBUTE: &str = "data-htm-enabled-bind";

const RESERVED_COMPONENT_INPUT_NAMES: &[&str] = &[
    "component",
    "slot",
    "id",
    "class",
    "style",
    "input",
    "state",
    "action",
    "service",
    "resource",
    "repeat",
    "surface",
    "host",
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct ComponentInputName(String);

impl ComponentInputName {
    pub fn parse(value: &str) -> Result<Self, PackageLoadError> {
        if value.is_empty() || value.len() > MAX_COMPONENT_INPUT_NAME_BYTES || !value.is_ascii() {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentInputName,
                format!(
                    "component input name must contain 1..={MAX_COMPONENT_INPUT_NAME_BYTES} ASCII bytes"
                ),
            ));
        }
        let bytes = value.as_bytes();
        if !bytes[0].is_ascii_lowercase()
            || bytes.last() == Some(&b'-')
            || value.contains("--")
            || !bytes
                .iter()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
        {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentInputName,
                format!(
                    "component input name `{value}` must start with a lowercase letter and contain only lowercase letters, digits, and single interior hyphens"
                ),
            ));
        }
        if RESERVED_COMPONENT_INPUT_NAMES.contains(&value) {
            return Err(PackageLoadError::new(
                PackageErrorKind::ReservedComponentInputName,
                format!("component input name `{value}` is reserved"),
            ));
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ComponentInputName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentInputType {
    String,
    Number,
    Boolean,
    Token,
    Color,
    Length,
    #[serde(rename = "resource-reference")]
    ResourceReference,
    #[serde(rename = "state-reference")]
    StateReference,
    #[serde(rename = "action-reference")]
    ActionReference,
}

impl ComponentInputType {
    pub(crate) fn is_literal(self) -> bool {
        matches!(
            self,
            Self::String | Self::Number | Self::Boolean | Self::Token | Self::Color | Self::Length
        )
    }

    pub fn parse(value: &str) -> Result<Self, PackageLoadError> {
        match value {
            "string" => Ok(Self::String),
            "number" => Ok(Self::Number),
            "boolean" => Ok(Self::Boolean),
            "token" => Ok(Self::Token),
            "color" => Ok(Self::Color),
            "length" => Ok(Self::Length),
            "resource-reference" => Ok(Self::ResourceReference),
            "state-reference" => Ok(Self::StateReference),
            "action-reference" => Ok(Self::ActionReference),
            _ => Err(PackageLoadError::new(
                PackageErrorKind::UnsupportedComponentInputType,
                format!("unsupported component input type `{value}`"),
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Token => "token",
            Self::Color => "color",
            Self::Length => "length",
            Self::ResourceReference => "resource-reference",
            Self::StateReference => "state-reference",
            Self::ActionReference => "action-reference",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentStateValueType {
    String,
    Number,
    Boolean,
    Token,
}

impl ComponentStateValueType {
    /// Standalone grants and widgets share one profile. Boolean state feeds
    /// enabled controls, not passive display elements.
    pub(crate) const PASSIVE: [Self; 3] = [Self::String, Self::Number, Self::Token];

    pub fn parse(value: &str) -> Result<Self, PackageLoadError> {
        match value {
            "string" => Ok(Self::String),
            "number" => Ok(Self::Number),
            "boolean" => Ok(Self::Boolean),
            "token" => Ok(Self::Token),
            _ => Err(PackageLoadError::new(
                PackageErrorKind::ComponentStateReferenceValueTypeUnsupported,
                format!("unsupported state-reference value type `{value}`"),
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Token => "token",
        }
    }

    pub const fn projection(self) -> StateValueKind {
        match self {
            Self::String => StateValueKind::Text,
            Self::Number => StateValueKind::Value,
            Self::Boolean => StateValueKind::Boolean,
            Self::Token => StateValueKind::Token,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SurfaceStateReferenceOwner {
    package_id: PackageId,
    surface_id: Arc<str>,
}

impl SurfaceStateReferenceOwner {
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
pub struct SurfaceStateReferenceAuthorization {
    owner: SurfaceStateReferenceOwner,
    name: ComponentInputName,
    source: StateBindingKey,
    value_type: ComponentStateValueType,
    ordinal: u16,
}

impl SurfaceStateReferenceAuthorization {
    pub(crate) fn new(
        owner: SurfaceStateReferenceOwner,
        name: ComponentInputName,
        source: StateBindingKey,
        value_type: ComponentStateValueType,
        ordinal: u16,
    ) -> Self {
        Self {
            owner,
            name,
            source,
            value_type,
            ordinal,
        }
    }

    pub fn owner(&self) -> &SurfaceStateReferenceOwner {
        &self.owner
    }

    pub fn name(&self) -> &ComponentInputName {
        &self.name
    }

    pub const fn source(&self) -> StateBindingKey {
        self.source
    }

    pub const fn scope(&self) -> StateBindingScope {
        self.source.scope()
    }

    pub const fn value_type(&self) -> ComponentStateValueType {
        self.value_type
    }

    pub const fn ordinal(&self) -> u16 {
        self.ordinal
    }

    pub fn deterministic_id(&self, generation: PackageSnapshotGeneration) -> String {
        format!(
            "{}@{}:state.{}:{}:{}:{}",
            self.owner.deterministic_string(),
            generation.get(),
            self.name,
            self.source.as_str(),
            self.value_type.as_str(),
            self.ordinal
        )
    }
}

#[derive(Debug, Clone)]
pub struct ComponentStateReferenceValue {
    id: Arc<str>,
    source_route_identity: Arc<str>,
    authorization: Arc<SurfaceStateReferenceAuthorization>,
    forwarding: Arc<[Arc<str>]>,
}

impl ComponentStateReferenceValue {
    fn new(
        id: Arc<str>,
        source_route_identity: Arc<str>,
        authorization: Arc<SurfaceStateReferenceAuthorization>,
        forwarding: Arc<[Arc<str>]>,
    ) -> Self {
        Self {
            id,
            source_route_identity,
            authorization,
            forwarding,
        }
    }

    pub fn deterministic_id(&self) -> &str {
        &self.id
    }

    /// Definition-shared finite route, not a concrete provider incarnation.
    pub fn source_route_identity(&self) -> &str {
        &self.source_route_identity
    }

    pub fn source(&self) -> StateBindingKey {
        self.authorization.source()
    }

    pub fn scope(&self) -> StateBindingScope {
        self.authorization.scope()
    }

    pub fn value_type(&self) -> ComponentStateValueType {
        self.authorization.value_type()
    }

    pub fn authorization(&self) -> &Arc<SurfaceStateReferenceAuthorization> {
        &self.authorization
    }

    pub fn forwarding_provenance(&self) -> &[Arc<str>] {
        &self.forwarding
    }
}

impl PartialEq for ComponentStateReferenceValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for ComponentStateReferenceValue {}

impl PartialOrd for ComponentStateReferenceValue {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ComponentStateReferenceValue {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.id.cmp(&other.id)
    }
}

impl std::hash::Hash for ComponentStateReferenceValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.id, state);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentResourceKindSet(u8);

impl ComponentResourceKindSet {
    const RASTER: u8 = 1;
    const SVG: u8 = 2;

    pub fn new(kinds: impl IntoIterator<Item = ComponentResourceKind>) -> Self {
        let mut bits = 0;
        for kind in kinds {
            bits |= match kind {
                ComponentResourceKind::Raster => Self::RASTER,
                ComponentResourceKind::Svg => Self::SVG,
            };
        }
        Self(bits)
    }

    pub fn contains(self, kind: ComponentResourceKind) -> bool {
        self.0
            & match kind {
                ComponentResourceKind::Raster => Self::RASTER,
                ComponentResourceKind::Svg => Self::SVG,
            }
            != 0
    }

    pub fn is_subset_of(self, other: Self) -> bool {
        self.0 & !other.0 == 0
    }

    pub fn canonical_kinds(self) -> impl Iterator<Item = ComponentResourceKind> {
        [ComponentResourceKind::Raster, ComponentResourceKind::Svg]
            .into_iter()
            .filter(move |kind| self.contains(*kind))
    }

    pub fn canonical_string(self) -> String {
        self.canonical_kinds()
            .map(ComponentResourceKind::as_str)
            .collect::<Vec<_>>()
            .join(",")
    }
}

#[derive(Debug, Clone)]
pub struct ComponentResourceReferenceValue {
    id: Arc<str>,
    source: Arc<crate::ComponentResourceSource>,
    origin: ResourceOriginAssociation,
    forwarding: Arc<[Arc<str>]>,
}

impl ComponentResourceReferenceValue {
    fn new(
        id: Arc<str>,
        source: Arc<crate::ComponentResourceSource>,
        origin: ResourceOriginAssociation,
        forwarding: Arc<[Arc<str>]>,
    ) -> Self {
        Self {
            id,
            source,
            origin,
            forwarding,
        }
    }

    pub fn deterministic_id(&self) -> &str {
        &self.id
    }

    pub(crate) fn source(&self) -> &Arc<crate::ComponentResourceSource> {
        &self.source
    }

    pub(crate) fn origin(&self) -> &ResourceOriginAssociation {
        &self.origin
    }

    pub(crate) fn forwarding_provenance(&self) -> &[Arc<str>] {
        &self.forwarding
    }
}

impl PartialEq for ComponentResourceReferenceValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for ComponentResourceReferenceValue {}

impl PartialOrd for ComponentResourceReferenceValue {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ComponentResourceReferenceValue {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.id.cmp(&other.id)
    }
}

impl std::hash::Hash for ComponentResourceReferenceValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&self.id, state);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentNumber(u64);

impl ComponentNumber {
    fn parse(value: &str) -> Result<Self, String> {
        if value.is_empty() || value.len() > crate::MAX_RANGE_NUMBER_BYTES {
            return Err(format!(
                "number must contain 1..={} bytes",
                crate::MAX_RANGE_NUMBER_BYTES
            ));
        }
        let mut parsed = value
            .parse::<f64>()
            .map_err(|_| "number must be a complete decimal literal".to_owned())?;
        if !parsed.is_finite() {
            return Err("number must be finite".to_owned());
        }
        if parsed == 0.0 {
            parsed = 0.0;
        }
        Ok(Self(parsed.to_bits()))
    }

    pub fn get(self) -> f64 {
        f64::from_bits(self.0)
    }

    fn canonical(self) -> String {
        NumericValue::finite_decimal(self.get())
            .format(StateValueFormat::Raw)
            .expect("component numbers are finite")
            .display
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentColor([u8; 4]);

impl ComponentColor {
    pub fn rgba(self) -> [u8; 4] {
        self.0
    }

    fn canonical(self) -> String {
        let [red, green, blue, alpha] = self.0;
        if alpha == u8::MAX {
            format!("#{red:02x}{green:02x}{blue:02x}")
        } else {
            format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}")
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentLength(u32);

impl ComponentLength {
    pub fn logical_px(self) -> f32 {
        f32::from_bits(self.0)
    }

    fn canonical(self) -> String {
        if self.logical_px() == 0.0 {
            "0px".to_owned()
        } else {
            NumericValue::finite_decimal(self.logical_px() as f64)
                .format(StateValueFormat::Raw)
                .expect("component lengths are finite")
                .display
                + "px"
        }
    }
}

/// A finite, read-only projection passed by an authorized repeat prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ComponentRepeatItemField {
    Model,
    Percentage,
    State,
    PositionName,
    Volume,
    Status,
}

impl ComponentRepeatItemField {
    fn from_assignment(source: ItemPrototypeSource, assignment: &str) -> Option<Self> {
        match (source, assignment) {
            (ItemPrototypeSource::UPowerDevices, "item:model") => Some(Self::Model),
            (ItemPrototypeSource::UPowerDevices, "item:percentage") => Some(Self::Percentage),
            (ItemPrototypeSource::UPowerDevices, "item:state") => Some(Self::State),
            (ItemPrototypeSource::PipeWireChannels, "item:position_name") => {
                Some(Self::PositionName)
            }
            (ItemPrototypeSource::PipeWireChannels, "item:volume") => Some(Self::Volume),
            (ItemPrototypeSource::PipeWireChannels, "item:status") => Some(Self::Status),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Percentage => "percentage",
            Self::State => "state",
            Self::PositionName => "position_name",
            Self::Volume => "volume",
            Self::Status => "status",
        }
    }

    const fn assignment(self) -> &'static str {
        match self {
            Self::Model => "item:model",
            Self::Percentage => "item:percentage",
            Self::State => "item:state",
            Self::PositionName => "item:position_name",
            Self::Volume => "item:volume",
            Self::Status => "item:status",
        }
    }

    pub const fn value_type(self) -> ComponentStateValueType {
        match self {
            Self::Model | Self::PositionName => ComponentStateValueType::String,
            Self::Percentage | Self::Volume => ComponentStateValueType::Number,
            Self::State | Self::Status => ComponentStateValueType::Token,
        }
    }

    pub const fn binding_key(self) -> ItemBindingKey {
        match self {
            Self::Model => ItemBindingKey::Model,
            Self::Percentage => ItemBindingKey::Percentage,
            Self::State => ItemBindingKey::State,
            Self::PositionName => ItemBindingKey::PositionName,
            Self::Volume => ItemBindingKey::Volume,
            Self::Status => ItemBindingKey::Status,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ComponentInputValue {
    String(String),
    Number(ComponentNumber),
    Boolean(bool),
    Token(StateToken),
    Color(ComponentColor),
    Length(ComponentLength),
    ResourceReference(Arc<ComponentResourceReferenceValue>),
    StateReference(Arc<ComponentStateReferenceValue>),
    ItemStateReference(ComponentRepeatItemField),
    ActionReference(Arc<ComponentActionReferenceValue>),
}

impl ComponentInputValue {
    pub const fn input_type(&self) -> ComponentInputType {
        match self {
            Self::String(_) => ComponentInputType::String,
            Self::Number(_) => ComponentInputType::Number,
            Self::Boolean(_) => ComponentInputType::Boolean,
            Self::Token(_) => ComponentInputType::Token,
            Self::Color(_) => ComponentInputType::Color,
            Self::Length(_) => ComponentInputType::Length,
            Self::ResourceReference(_) => ComponentInputType::ResourceReference,
            Self::StateReference(_) | Self::ItemStateReference(_) => {
                ComponentInputType::StateReference
            }
            Self::ActionReference(_) => ComponentInputType::ActionReference,
        }
    }

    pub fn canonical_string(&self) -> String {
        self.canonical_value().into_owned()
    }

    pub(crate) fn canonical_value(&self) -> std::borrow::Cow<'_, str> {
        match self {
            Self::String(value) => std::borrow::Cow::Borrowed(value),
            Self::Number(value) => std::borrow::Cow::Owned(value.canonical()),
            Self::Boolean(value) => {
                std::borrow::Cow::Borrowed(if *value { "true" } else { "false" })
            }
            Self::Token(value) => std::borrow::Cow::Borrowed(value.as_str()),
            Self::Color(value) => std::borrow::Cow::Owned(value.canonical()),
            Self::Length(value) => std::borrow::Cow::Owned(value.canonical()),
            Self::ResourceReference(value) => std::borrow::Cow::Borrowed(value.deterministic_id()),
            Self::StateReference(value) => std::borrow::Cow::Borrowed(value.deterministic_id()),
            Self::ItemStateReference(field) => std::borrow::Cow::Borrowed(field.assignment()),
            Self::ActionReference(value) => std::borrow::Cow::Borrowed(value.deterministic_id()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ComponentInputDeclaration {
    data: Arc<ComponentInputDeclarationData>,
}

#[derive(Debug)]
struct ComponentInputDeclarationData {
    name: ComponentInputName,
    input_type: ComponentInputType,
    required: bool,
    default: Option<Arc<ComponentInputValue>>,
    resource_types: Option<ComponentResourceKindSet>,
    state_value_type: Option<ComponentStateValueType>,
    // Only an immutable literal plan is memoized. A weak back-reference avoids
    // a declaration -> plan -> declaration ownership cycle.
    default_bindings: Mutex<Weak<ComponentInputBindingsData>>,
}

impl PartialEq for ComponentInputDeclaration {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data)
            || (self.name() == other.name()
                && self.input_type() == other.input_type()
                && self.required() == other.required()
                && self.default() == other.default()
                && self.resource_types() == other.resource_types()
                && self.state_value_type() == other.state_value_type())
    }
}

impl Eq for ComponentInputDeclaration {}

impl ComponentInputDeclaration {
    pub(crate) fn new(
        name: ComponentInputName,
        input_type: ComponentInputType,
        required: bool,
        default: Option<ComponentInputValue>,
        resource_types: Option<ComponentResourceKindSet>,
        state_value_type: Option<ComponentStateValueType>,
    ) -> Self {
        Self {
            data: Arc::new(ComponentInputDeclarationData {
                name,
                input_type,
                required,
                default: default.map(Arc::new),
                resource_types,
                state_value_type,
                default_bindings: Mutex::new(Weak::new()),
            }),
        }
    }

    pub fn name(&self) -> &ComponentInputName {
        &self.data.name
    }

    pub fn input_type(&self) -> ComponentInputType {
        self.data.input_type
    }

    pub fn required(&self) -> bool {
        self.data.required
    }

    pub fn default(&self) -> Option<&ComponentInputValue> {
        self.data.default.as_deref()
    }

    pub fn resource_types(&self) -> Option<ComponentResourceKindSet> {
        self.data.resource_types
    }

    pub fn state_value_type(&self) -> Option<ComponentStateValueType> {
        self.data.state_value_type
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentInputProvenance {
    Supplied,
    Defaulted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedComponentInput {
    declaration: ComponentInputDeclaration,
    value: Arc<ComponentInputValue>,
    provenance: ComponentInputProvenance,
}

impl ResolvedComponentInput {
    pub fn declaration(&self) -> &ComponentInputDeclaration {
        &self.declaration
    }

    pub fn value(&self) -> &ComponentInputValue {
        &self.value
    }

    pub fn provenance(&self) -> ComponentInputProvenance {
        self.provenance
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentInputVersion(SharedSemanticVersion);

impl ComponentInputVersion {
    pub fn deterministic_string(&self) -> &str {
        self.0.as_str()
    }

    pub(crate) fn encoded_len(&self) -> usize {
        self.0.byte_len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedComponentInputs {
    values: Arc<[ResolvedComponentInput]>,
    version: ComponentInputVersion,
}

impl ResolvedComponentInputs {
    fn new(values: Vec<ResolvedComponentInput>) -> Result<Self, PackageLoadError> {
        let version = component_input_version(&values)?;
        Ok(Self {
            values: values.into(),
            version,
        })
    }

    pub fn values(&self) -> &[ResolvedComponentInput] {
        &self.values
    }

    pub fn version(&self) -> &ComponentInputVersion {
        &self.version
    }

    pub fn get(&self, name: &ComponentInputName) -> Option<&ComponentInputValue> {
        self.values
            .iter()
            .find(|value| value.declaration.name() == name)
            .map(ResolvedComponentInput::value)
    }

    /// Compare the ordered names and complete value/reference type signatures.
    /// Concrete values, source identities, defaults and supplied/defaulted
    /// provenance do not affect the shape of an already resolved input map.
    /// Requiredness is an assignment rule, not part of that resolved shape.
    pub fn is_structurally_compatible_with(&self, other: &Self) -> bool {
        self.values.len() == other.values.len()
            && self
                .values
                .iter()
                .zip(other.values.iter())
                .all(|(left, right)| {
                    left.declaration.name() == right.declaration.name()
                        && left.declaration.input_type() == right.declaration.input_type()
                        && left.declaration.state_value_type()
                            == right.declaration.state_value_type()
                        && left.declaration.resource_types() == right.declaration.resource_types()
                })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DirectResourceBindingOwner {
    Component(ComponentDefinitionKey),
    Surface(SurfaceResourceOwner),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ComponentInputBindingValue {
    Literal(Arc<ComponentInputValue>),
    DirectResource {
        owner: DirectResourceBindingOwner,
        name: ComponentResourceName,
        kind: ComponentResourceKind,
    },
    ForwardedResource {
        input: ComponentInputName,
    },
    DirectState {
        authorization: Arc<SurfaceStateReferenceAuthorization>,
    },
    ItemState(ComponentRepeatItemField),
    ForwardedState {
        input: ComponentInputName,
    },
    DirectAction {
        authorization: Arc<SurfaceActionReferenceAuthorization>,
    },
    ForwardedAction {
        input: ComponentInputName,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ComponentInputBinding {
    declaration: ComponentInputDeclaration,
    value: ComponentInputBindingValue,
    provenance: ComponentInputProvenance,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ComponentInputBindings {
    data: Arc<ComponentInputBindingsData>,
}

#[derive(Debug, PartialEq, Eq)]
struct ComponentInputBindingsData {
    values: Arc<[ComponentInputBinding]>,
    version: ComponentInputVersion,
    literal_inputs: Option<ResolvedComponentInputs>,
}

impl ComponentInputBindings {
    fn new(values: Vec<ComponentInputBinding>) -> Result<Self, PackageLoadError> {
        let mut serialized = SemanticVersionBuilder::new("component-input-bindings-v2;");
        let mut encoder = ComponentSemanticEncoder::shared(&mut serialized);
        encoder.count(values.len());
        for value in &values {
            encoder.input_signature(&value.declaration);
            match &value.value {
                ComponentInputBindingValue::Literal(literal) => {
                    encoder.field("literal");
                    encoder.literal(literal);
                }
                ComponentInputBindingValue::DirectResource { owner, name, kind } => {
                    encoder.field("direct-resource");
                    match owner {
                        DirectResourceBindingOwner::Component(definition) => {
                            encoder.field("component-owner");
                            encoder.field(&definition.deterministic_string());
                        }
                        DirectResourceBindingOwner::Surface(surface) => {
                            encoder.field("surface-owner");
                            encoder.field(&surface.deterministic_string());
                        }
                    }
                    encoder.field(name.as_str());
                    encoder.field(kind.as_str());
                }
                ComponentInputBindingValue::ForwardedResource { input } => {
                    encoder.field("forward-resource");
                    encoder.field(input.as_str());
                }
                ComponentInputBindingValue::DirectState { authorization } => {
                    encoder.field("direct-state");
                    encoder.field(&authorization.owner().deterministic_string());
                    encoder.field(authorization.name().as_str());
                    encoder.field(authorization.source().as_str());
                    encoder.field(authorization.value_type().as_str());
                }
                ComponentInputBindingValue::ItemState(field) => {
                    encoder.field("item-state");
                    encoder.field(field.as_str());
                }
                ComponentInputBindingValue::ForwardedState { input } => {
                    encoder.field("forward-state");
                    encoder.field(input.as_str());
                }
                ComponentInputBindingValue::DirectAction { authorization } => {
                    encoder.field("direct-action");
                    encoder.field(&authorization.owner().deterministic_string());
                    encoder.field(authorization.name().as_str());
                    encoder.field(authorization.action().as_str());
                    match authorization.target() {
                        crate::ComponentActionTarget::Clock(target) => {
                            encoder.shared_string(target)
                        }
                        target => encoder.field(target.as_str().unwrap_or("")),
                    }
                }
                ComponentInputBindingValue::ForwardedAction { input } => {
                    encoder.field("forward-action");
                    encoder.field(input.as_str());
                }
            }
        }
        let literal_values: Option<Vec<_>> = values
            .iter()
            .map(|binding| {
                let ComponentInputBindingValue::Literal(value) = &binding.value else {
                    return None;
                };
                if matches!(
                    value.as_ref(),
                    ComponentInputValue::ResourceReference(_)
                        | ComponentInputValue::StateReference(_)
                        | ComponentInputValue::ItemStateReference(_)
                        | ComponentInputValue::ActionReference(_)
                ) {
                    return None;
                }
                Some(ResolvedComponentInput {
                    declaration: binding.declaration.clone(),
                    value: Arc::clone(value),
                    provenance: binding.provenance,
                })
            })
            .collect();
        Ok(Self {
            data: Arc::new(ComponentInputBindingsData {
                values: values.into(),
                version: ComponentInputVersion(serialized.finish()?),
                literal_inputs: literal_values
                    .map(ResolvedComponentInputs::new)
                    .transpose()?,
            }),
        })
    }

    fn values(&self) -> &[ComponentInputBinding] {
        &self.data.values
    }

    fn version(&self) -> &ComponentInputVersion {
        &self.data.version
    }
}

fn component_input_version(
    values: &[ResolvedComponentInput],
) -> Result<ComponentInputVersion, PackageLoadError> {
    let mut serialized = SemanticVersionBuilder::new("component-inputs-v2;");
    let mut encoder = ComponentSemanticEncoder::shared(&mut serialized);
    encoder.count(values.len());
    for value in values {
        encoder.input_signature(&value.declaration);
        encoder.literal(&value.value);
    }
    Ok(ComponentInputVersion(serialized.finish()?))
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct ComponentName(String);

impl ComponentName {
    pub fn parse(value: &str) -> Result<Self, PackageLoadError> {
        if value.len() < 3 || value.len() > MAX_COMPONENT_NAME_BYTES || !value.is_ascii() {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentName,
                format!("component name must contain 3..={MAX_COMPONENT_NAME_BYTES} ASCII bytes"),
            ));
        }
        let bytes = value.as_bytes();
        if !bytes[0].is_ascii_lowercase()
            || !bytes
                .last()
                .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            || !value.contains('-')
            || value.contains("--")
            || !bytes
                .iter()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
        {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentName,
                format!(
                    "component name `{value}` must be lowercase, hyphenated, and contain only lowercase letters, digits, and single interior hyphens"
                ),
            ));
        }
        if value == USE_ELEMENT
            || value.starts_with("htm-")
            || value.starts_with("xml-")
            || value.starts_with("xlink-")
            || crate::built_in_registry_names().contains(&value)
        {
            return Err(PackageLoadError::new(
                PackageErrorKind::ReservedComponentName,
                format!("component name `{value}` is reserved"),
            ));
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ComponentName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ComponentSlotName {
    Default,
    Named(String),
}

impl ComponentSlotName {
    pub fn parse(value: &str) -> Result<Self, PackageLoadError> {
        if value == "default" {
            return Ok(Self::Default);
        }
        if value.is_empty() || value.len() > MAX_COMPONENT_SLOT_NAME_BYTES || !value.is_ascii() {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentSlotName,
                format!(
                    "component slot name must contain 1..={MAX_COMPONENT_SLOT_NAME_BYTES} ASCII bytes"
                ),
            ));
        }
        let bytes = value.as_bytes();
        if !bytes[0].is_ascii_lowercase()
            || bytes.last() == Some(&b'-')
            || value.contains("--")
            || !bytes
                .iter()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
        {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentSlotName,
                format!(
                    "component slot name `{value}` must start with a lowercase letter and contain only lowercase letters, digits, and single interior hyphens"
                ),
            ));
        }
        Ok(Self::Named(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Default => "default",
            Self::Named(value) => value,
        }
    }

    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Default)
    }
}

impl fmt::Display for ComponentSlotName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for ComponentSlotName {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentSlotDeclaration {
    name: ComponentSlotName,
    required: bool,
}

impl ComponentSlotDeclaration {
    pub(crate) const fn new(name: ComponentSlotName, required: bool) -> Self {
        Self { name, required }
    }

    pub const fn name(&self) -> &ComponentSlotName {
        &self.name
    }

    pub const fn required(&self) -> bool {
        self.required
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentReference {
    alias: Option<PackageAlias>,
    name: ComponentName,
}

impl ComponentReference {
    pub fn parse(value: &str) -> Result<Self, PackageLoadError> {
        if value.is_empty() || value.trim() != value || !value.is_ascii() {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentReference,
                "component reference must be nonempty ASCII without surrounding whitespace",
            ));
        }
        let mut parts = value.split('.');
        let first = parts.next().expect("nonempty split has one part");
        let second = parts.next();
        if parts.next().is_some() {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidComponentReference,
                "component reference contains more than one dot",
            ));
        }
        match second {
            Some(name) => Ok(Self {
                alias: Some(PackageAlias::parse(first).map_err(|_| {
                    PackageLoadError::new(
                        PackageErrorKind::InvalidComponentReference,
                        format!("invalid component dependency alias `{first}`"),
                    )
                })?),
                name: ComponentName::parse(name)?,
            }),
            None => Ok(Self {
                alias: None,
                name: ComponentName::parse(first)?,
            }),
        }
    }

    pub fn alias(&self) -> Option<&PackageAlias> {
        self.alias.as_ref()
    }

    pub fn name(&self) -> &ComponentName {
        &self.name
    }

    pub fn deterministic_string(&self) -> String {
        match &self.alias {
            Some(alias) => format!("{alias}.{}", self.name),
            None => self.name.to_string(),
        }
    }
}

impl fmt::Display for ComponentReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.deterministic_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentExport {
    name: ComponentName,
    source: String,
    inputs: Arc<[ComponentInputDeclaration]>,
    slots: Arc<[ComponentSlotDeclaration]>,
    styles: Arc<[ComponentStylesheetPath]>,
    resources: Arc<[ComponentResourceDeclaration]>,
}

impl ComponentExport {
    pub(crate) fn new(
        name: ComponentName,
        source: String,
        inputs: Vec<ComponentInputDeclaration>,
        slots: Vec<ComponentSlotDeclaration>,
        styles: Vec<ComponentStylesheetPath>,
        resources: Vec<ComponentResourceDeclaration>,
    ) -> Self {
        Self {
            name,
            source,
            inputs: inputs.into(),
            slots: slots.into(),
            styles: styles.into(),
            resources: resources.into(),
        }
    }

    pub fn name(&self) -> &ComponentName {
        &self.name
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn inputs(&self) -> &[ComponentInputDeclaration] {
        &self.inputs
    }

    pub fn slots(&self) -> &[ComponentSlotDeclaration] {
        &self.slots
    }

    pub fn styles(&self) -> &[ComponentStylesheetPath] {
        &self.styles
    }

    pub fn resources(&self) -> &[ComponentResourceDeclaration] {
        &self.resources
    }

    pub fn default_slot(&self) -> Option<&ComponentSlotDeclaration> {
        self.slots.iter().find(|slot| slot.name().is_default())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentDefinitionKey {
    package_id: PackageId,
    name: ComponentName,
}

impl ComponentDefinitionKey {
    pub(crate) fn new(package_id: PackageId, name: ComponentName) -> Self {
        Self { package_id, name }
    }

    pub fn package_id(&self) -> &PackageId {
        &self.package_id
    }

    pub fn name(&self) -> &ComponentName {
        &self.name
    }

    pub fn deterministic_string(&self) -> String {
        format!("{}:{}", self.package_id, self.name)
    }
}

impl fmt::Display for ComponentDefinitionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.package_id, self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComponentInputConsumerKind {
    StateText,
    StateToken,
    StateValue,
    BooleanEnabled,
}

impl ComponentInputConsumerKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StateText => "state-text",
            Self::StateToken => "state-token",
            Self::StateValue => "state-value",
            Self::BooleanEnabled => "boolean-enabled",
        }
    }

    const fn state_input_type(self) -> ComponentStateValueType {
        match self {
            Self::StateText => ComponentStateValueType::String,
            Self::StateToken => ComponentStateValueType::Token,
            Self::StateValue => ComponentStateValueType::Number,
            Self::BooleanEnabled => ComponentStateValueType::Boolean,
        }
    }

    pub const fn projection(self) -> StateValueKind {
        self.state_input_type().projection()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentDefinitionId {
    pub(crate) generation: PackageSnapshotGeneration,
    pub(crate) key: ComponentDefinitionKey,
}

impl ComponentDefinitionId {
    pub fn generation(&self) -> PackageSnapshotGeneration {
        self.generation
    }

    pub fn package_id(&self) -> &PackageId {
        self.key.package_id()
    }

    pub fn name(&self) -> &ComponentName {
        self.key.name()
    }

    pub fn key(&self) -> &ComponentDefinitionKey {
        &self.key
    }

    pub fn deterministic_string(&self) -> String {
        format!("{}@{}", self.key, self.generation.get())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentSlotDefinition {
    declaration: ComponentSlotDeclaration,
    source_ordinal: u32,
    fallback_node_count: usize,
    fallback_version: Arc<str>,
}

impl ComponentSlotDefinition {
    pub fn declaration(&self) -> &ComponentSlotDeclaration {
        &self.declaration
    }

    pub fn source_ordinal(&self) -> u32 {
        self.source_ordinal
    }

    pub fn fallback_node_count(&self) -> usize {
        self.fallback_node_count
    }

    pub fn fallback_version(&self) -> &str {
        &self.fallback_version
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentSlotDefinitionId {
    generation: PackageSnapshotGeneration,
    definition: ComponentDefinitionKey,
    name: ComponentSlotName,
}

impl ComponentSlotDefinitionId {
    pub fn generation(&self) -> PackageSnapshotGeneration {
        self.generation
    }

    pub fn definition(&self) -> &ComponentDefinitionKey {
        &self.definition
    }

    pub const fn name(&self) -> &ComponentSlotName {
        &self.name
    }

    pub fn deterministic_string(&self) -> String {
        format!(
            "{}@{}:slot.{}",
            self.definition,
            self.generation.get(),
            self.name
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComponentSlotProjectionOutcome {
    Assigned,
    Fallback,
    EmptyOptional,
}

impl ComponentSlotProjectionOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Assigned => "assigned",
            Self::Fallback => "fallback",
            Self::EmptyOptional => "empty-optional",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentSlotProjectionVersion(SharedSemanticVersion);

impl ComponentSlotProjectionVersion {
    pub fn deterministic_string(&self) -> &str {
        self.0.as_str()
    }

    pub(crate) fn encoded_len(&self) -> usize {
        self.0.byte_len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ComponentProjectionPlan {
    name: ComponentSlotName,
    outcome: ComponentSlotProjectionOutcome,
    assigned: Arc<[ComponentTemplateNode]>,
    version: ComponentSlotProjectionVersion,
}

impl ComponentProjectionPlan {
    pub(crate) fn assigned(&self) -> &[ComponentTemplateNode] {
        &self.assigned
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ComponentInvocationChild {
    slot: ComponentSlotName,
    node: ComponentTemplateNode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ComponentTemplateNode {
    ActionConsumer {
        name: QualName,
        attributes: Vec<Attribute>,
        children: Arc<[ComponentTemplateNode]>,
        input: ComponentInputName,
        enabled_input: Option<ComponentInputName>,
        source_ordinal: u32,
    },
    Element {
        name: QualName,
        attributes: Vec<Attribute>,
        children: Arc<[ComponentTemplateNode]>,
        source_ordinal: u32,
    },
    ResourceImage {
        name: ComponentResourceName,
        attributes: Vec<Attribute>,
        source_ordinal: u32,
    },
    InputResourceImage {
        input: ComponentInputName,
        attributes: Vec<Attribute>,
        source_ordinal: u32,
    },
    Text {
        value: String,
        source_ordinal: u32,
    },
    Comment {
        source_ordinal: u32,
    },
    Host {
        reference: ComponentReference,
        target: ComponentDefinitionKey,
        inputs: ComponentInputBindings,
        projections: Arc<[ComponentProjectionPlan]>,
        item_prototype: bool,
        source_ordinal: u32,
    },
    Slot {
        name: ComponentSlotName,
        fallback: Arc<[ComponentTemplateNode]>,
        source_ordinal: u32,
    },
    InputConsumer {
        name: QualName,
        attributes: Vec<Attribute>,
        children: Arc<[ComponentTemplateNode]>,
        consumer_kind: ComponentInputConsumerKind,
        input: ComponentInputName,
        value_format: StateValueFormat,
        source_ordinal: u32,
    },
}

#[derive(Debug, Clone)]
pub struct ComponentDefinition {
    key: ComponentDefinitionKey,
    logical_source: String,
    nodes: Arc<[ComponentTemplateNode]>,
    source_node_count: usize,
    dependencies: Arc<[ComponentDefinitionKey]>,
    resolved_references: Arc<[(ComponentReference, ComponentDefinitionKey)]>,
    inputs: Arc<[ComponentInputDeclaration]>,
    slots: Arc<[ComponentSlotDefinition]>,
    resources: Arc<[ComponentResourceDeclaration]>,
}

impl ComponentDefinition {
    pub(crate) fn nodes(&self) -> &[ComponentTemplateNode] {
        &self.nodes
    }

    pub fn key(&self) -> &ComponentDefinitionKey {
        &self.key
    }

    pub fn logical_source(&self) -> &str {
        &self.logical_source
    }

    pub fn source_node_count(&self) -> usize {
        self.source_node_count
    }

    pub fn dependencies(&self) -> &[ComponentDefinitionKey] {
        &self.dependencies
    }

    pub fn resolved_references(&self) -> &[(ComponentReference, ComponentDefinitionKey)] {
        &self.resolved_references
    }

    pub fn inputs(&self) -> &[ComponentInputDeclaration] {
        &self.inputs
    }

    pub fn slots(&self) -> &[ComponentSlotDefinition] {
        &self.slots
    }

    pub fn resources(&self) -> &[ComponentResourceDeclaration] {
        &self.resources
    }

    pub fn default_slot(&self) -> Option<&ComponentSlotDefinition> {
        self.slots
            .iter()
            .find(|slot| slot.declaration().name().is_default())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComponentValidationTotals {
    pub export_count: usize,
    pub source_document_count: usize,
    pub source_read_count: usize,
    pub source_parse_count: usize,
    pub source_node_count: usize,
}

#[derive(Debug, Clone)]
pub struct ComponentCatalog {
    definitions: Arc<[Arc<ComponentDefinition>]>,
    definition_indices: BTreeMap<ComponentDefinitionKey, usize>,
    dependency_first_order: Arc<[ComponentDefinitionKey]>,
    totals: ComponentValidationTotals,
}

impl ComponentCatalog {
    pub(crate) fn empty() -> Self {
        Self {
            definitions: Arc::from([]),
            definition_indices: BTreeMap::new(),
            dependency_first_order: Arc::from([]),
            totals: ComponentValidationTotals::default(),
        }
    }

    pub fn definitions(&self) -> &[Arc<ComponentDefinition>] {
        &self.definitions
    }

    pub fn dependency_first_order(&self) -> &[ComponentDefinitionKey] {
        &self.dependency_first_order
    }

    pub fn totals(&self) -> &ComponentValidationTotals {
        &self.totals
    }

    pub fn definition(&self, key: &ComponentDefinitionKey) -> Option<&ComponentDefinition> {
        self.definition_indices
            .get(key)
            .map(|index| self.definitions[*index].as_ref())
    }
}

#[derive(Debug)]
pub(crate) struct UnresolvedComponentDefinition {
    pub key: ComponentDefinitionKey,
    pub logical_source: String,
    pub nodes: Vec<UnresolvedTemplateNode>,
    pub source_node_count: usize,
    pub inputs: Arc<[ComponentInputDeclaration]>,
    pub slots: Arc<[ComponentSlotDeclaration]>,
    pub resources: Arc<[ComponentResourceDeclaration]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnresolvedInvocationChild {
    slot: ComponentSlotName,
    node: UnresolvedTemplateNode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnresolvedTemplateNode {
    ActionConsumer {
        name: QualName,
        attributes: Vec<Attribute>,
        children: Vec<UnresolvedTemplateNode>,
        input: ComponentInputName,
        enabled_input: Option<ComponentInputName>,
        source_ordinal: u32,
    },
    Element {
        name: QualName,
        attributes: Vec<Attribute>,
        children: Vec<UnresolvedTemplateNode>,
        source_ordinal: u32,
    },
    ResourceImage {
        name: ComponentResourceName,
        attributes: Vec<Attribute>,
        source_ordinal: u32,
    },
    InputResourceImage {
        input: ComponentInputName,
        attributes: Vec<Attribute>,
        source_ordinal: u32,
    },
    Text {
        value: String,
        source_ordinal: u32,
    },
    Comment {
        source_ordinal: u32,
    },
    Use {
        reference: ComponentReference,
        site: Option<crate::package::WidgetCallSite>,
        supplied_inputs: Vec<(ComponentInputName, String)>,
        children: Vec<UnresolvedInvocationChild>,
        source_ordinal: u32,
    },
    Slot {
        name: ComponentSlotName,
        fallback: Vec<UnresolvedTemplateNode>,
        source_ordinal: u32,
    },
    InputConsumer {
        name: QualName,
        attributes: Vec<Attribute>,
        children: Vec<UnresolvedTemplateNode>,
        consumer_kind: ComponentInputConsumerKind,
        input: ComponentInputName,
        value_format: StateValueFormat,
        source_ordinal: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedDocument {
    pub(crate) root_resources: Arc<crate::resource::RootResources>,
    pub(crate) standalone_images: crate::package::StandaloneImages,
    logical_path: String,
    nodes: Arc<[ComponentTemplateNode]>,
    resource_reference_origins:
        Arc<BTreeMap<PreparedResourceReferenceBindingKey, ResourceOriginAssociation>>,
    stats: PreparedDocumentStats,
    logical_instance_paths: Arc<[String]>,
    referenced_definition_keys: Arc<[ComponentDefinitionKey]>,
    ownership_aware_styles: bool,
    has_component_repeat_prototypes: bool,
}

impl PreparedDocument {
    pub fn logical_path(&self) -> &str {
        &self.logical_path
    }

    pub fn stats(&self) -> PreparedDocumentStats {
        self.stats
    }

    pub fn logical_instance_paths(&self) -> &[String] {
        &self.logical_instance_paths
    }

    pub fn referenced_definition_keys(&self) -> &[ComponentDefinitionKey] {
        &self.referenced_definition_keys
    }

    pub(crate) const fn ownership_aware_styles(&self) -> bool {
        self.ownership_aware_styles
    }

    pub(crate) const fn has_component_repeat_prototypes(&self) -> bool {
        self.has_component_repeat_prototypes
    }

    pub(crate) fn select_style_matching_mode(&mut self, ownership_aware: bool) {
        self.ownership_aware_styles = ownership_aware;
    }

    pub(crate) fn instantiate(
        &self,
        catalog: &ComponentCatalog,
        resources: &ComponentResourceCatalog,
        generation: PackageSnapshotGeneration,
        document_serial: u64,
        config: DocumentConfig,
    ) -> Result<InstantiatedDocument, PackageLoadError> {
        let base = config.base_url.clone();
        let mut document = HtmlDocument::from_html("", config);
        self.standalone_images
            .install(&mut document, base.as_deref())?;
        let root = document.root_node().id;
        document.mutate().remove_and_drop_all_children(root);
        let mut state = InstantiationState {
            catalog,
            resources,
            prepared_resource_origins: &self.resource_reference_origins,
            generation,
            document_serial,
            style_ownership: StyleOwnership::new(generation, document_serial, root),
            instances: Vec::with_capacity(self.stats.component_instances),
            descendants: Vec::new(),
            input_consumers: Vec::new(),
            action_consumers: Vec::new(),
            slot_projections: Vec::new(),
            projected_nodes: Vec::new(),
            fallback_nodes: Vec::new(),
            resource_usages: Vec::new(),
            resource_reference_values: 0,
            state_reference_values: 0,
            state_consumer_bindings: 0,
            action_reference_values: 0,
            action_event_bindings: 0,
            projection_node_ordinals: BTreeMap::new(),
        };
        let children = instantiate_nodes(
            &mut document,
            &self.nodes,
            ComponentInstantiationContext {
                instance: None,
                inputs: None,
            },
            None,
            None,
            &[],
            &mut state,
        )?;
        document.mutate().append_children(root, &children);
        // Insertion runs Blitz's image loader, which clears an image without a
        // URL. Attach the validated, caller-owned pixels only once the complete
        // subtree is connected. Never synthesize a URL for a capability.
        for usage in &state.resource_usages {
            let image_data = match usage.source().as_ref() {
                crate::ComponentResourceSource::Raster(source) => {
                    ImageData::Raster(RasterImageData::new(
                        source.width(),
                        source.height(),
                        Arc::clone(source.rgba8()),
                    ))
                }
                crate::ComponentResourceSource::Svg(source) => ImageData::Svg(SvgImageData {
                    tree: Arc::clone(source.tree()),
                    intrinsic_dimensions: source.intrinsic_dimensions(),
                }),
            };
            document
                .get_node_mut(usage.node_slot())
                .and_then(blitz_dom::node::Node::element_data_mut)
                .expect("created image node remains an element")
                .special_data = SpecialElementData::Image(Box::new(image_data));
        }
        state
            .style_ownership
            .validate_complete(&document)
            .map_err(|error| {
                PackageLoadError::new(
                    PackageErrorKind::ComponentSlotCallerScopeInvalid,
                    error.to_string(),
                )
            })?;
        Ok(InstantiatedDocument {
            document,
            instances: state.instances,
            descendants: state.descendants,
            input_consumers: state.input_consumers,
            action_consumers: state.action_consumers,
            slot_projections: state.slot_projections,
            projected_nodes: state.projected_nodes,
            fallback_nodes: state.fallback_nodes,
            style_ownership: state.style_ownership,
            style_activation: StyleActivationMode::LegacyDocumentGlobal,
            resource_usages: state.resource_usages,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct PreparedResourceReferenceBindingKey {
    invocation_path: Arc<[u32]>,
    input: ComponentInputName,
}

impl PreparedResourceReferenceBindingKey {
    fn new(invocation_path: &[u32], input: ComponentInputName) -> Self {
        Self {
            invocation_path: invocation_path.into(),
            input,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PreparedDocumentStats {
    pub component_instances: usize,
    pub referenced_definitions: usize,
    pub expanded_nodes: usize,
    pub maximum_nesting_depth: usize,
    pub resource_reference_values: usize,
    pub state_reference_values: usize,
    pub state_consumer_bindings: usize,
    pub action_reference_values: usize,
    pub action_event_bindings: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentInstanceId {
    snapshot_generation: PackageSnapshotGeneration,
    definition: ComponentDefinitionKey,
    document_serial: u64,
    invocation_path: Arc<[u32]>,
    item_row_root: Option<ExperimentalNodeIdentity>,
}

impl ComponentInstanceId {
    pub fn snapshot_generation(&self) -> PackageSnapshotGeneration {
        self.snapshot_generation
    }

    pub fn definition(&self) -> &ComponentDefinitionKey {
        &self.definition
    }

    pub fn document_serial(&self) -> u64 {
        self.document_serial
    }

    pub fn invocation_path(&self) -> &[u32] {
        &self.invocation_path
    }

    pub fn deterministic_string(&self) -> String {
        let path = self
            .invocation_path
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(".");
        let mut identity = format!(
            "{}@{}#{}:{path}",
            self.definition,
            self.snapshot_generation.get(),
            self.document_serial
        );
        if let Some(root) = self.item_row_root {
            use std::fmt::Write as _;
            write!(identity, ":item@{}.{}", root.slot, root.generation)
                .expect("writing to a string is infallible");
        }
        identity
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ComponentSlotProjectionId {
    instance: ComponentInstanceId,
    slot_definition: ComponentSlotDefinitionId,
    invocation_source_ordinal: u32,
}

impl ComponentSlotProjectionId {
    pub fn instance(&self) -> &ComponentInstanceId {
        &self.instance
    }

    pub fn slot_definition(&self) -> &ComponentSlotDefinitionId {
        &self.slot_definition
    }

    pub fn invocation_source_ordinal(&self) -> u32 {
        self.invocation_source_ordinal
    }

    pub fn deterministic_string(&self) -> String {
        format!(
            "{}:{}:projection@{}",
            self.instance.deterministic_string(),
            self.slot_definition.deterministic_string(),
            self.invocation_source_ordinal
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotProjectionSource {
    RootDocument { document_serial: u64 },
    ComponentInstance(ComponentInstanceId),
}

impl SlotProjectionSource {
    pub fn deterministic_string(&self) -> String {
        match self {
            Self::RootDocument { document_serial } => {
                format!("root-document#{document_serial}")
            }
            Self::ComponentInstance(instance) => instance.deterministic_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentSlotProjectionRecord {
    id: ComponentSlotProjectionId,
    outcome: ComponentSlotProjectionOutcome,
    source: SlotProjectionSource,
    assigned_node_count: usize,
    fallback_node_count: usize,
    version: ComponentSlotProjectionVersion,
}

impl ComponentSlotProjectionRecord {
    pub fn id(&self) -> &ComponentSlotProjectionId {
        &self.id
    }

    pub fn outcome(&self) -> ComponentSlotProjectionOutcome {
        self.outcome
    }

    pub fn source(&self) -> &SlotProjectionSource {
        &self.source
    }

    pub fn assigned_node_count(&self) -> usize {
        self.assigned_node_count
    }

    pub fn fallback_node_count(&self) -> usize {
        self.fallback_node_count
    }

    pub fn version(&self) -> &ComponentSlotProjectionVersion {
        &self.version
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedNodeProvenance {
    projection_id: ComponentSlotProjectionId,
    caller: SlotProjectionSource,
    caller_source_ordinal: u32,
    projected_node_ordinal: u32,
    dom_slot: blitz_dom::NodeId,
    dom_slot_generation: u64,
}

impl ProjectedNodeProvenance {
    pub fn projection_id(&self) -> &ComponentSlotProjectionId {
        &self.projection_id
    }

    pub fn caller(&self) -> &SlotProjectionSource {
        &self.caller
    }

    pub fn caller_source_ordinal(&self) -> u32 {
        self.caller_source_ordinal
    }

    pub fn projected_node_ordinal(&self) -> u32 {
        self.projected_node_ordinal
    }

    pub fn dom_slot(&self) -> blitz_dom::NodeId {
        self.dom_slot
    }

    pub fn dom_slot_generation(&self) -> u64 {
        self.dom_slot_generation
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentFallbackNodeProvenance {
    projection_id: ComponentSlotProjectionId,
    instance_id: ComponentInstanceId,
    fallback_source_ordinal: u32,
    dom_slot: blitz_dom::NodeId,
    dom_slot_generation: u64,
}

impl ComponentFallbackNodeProvenance {
    pub fn projection_id(&self) -> &ComponentSlotProjectionId {
        &self.projection_id
    }

    pub fn instance_id(&self) -> &ComponentInstanceId {
        &self.instance_id
    }

    pub fn fallback_source_ordinal(&self) -> u32 {
        self.fallback_source_ordinal
    }

    pub fn dom_slot(&self) -> blitz_dom::NodeId {
        self.dom_slot
    }

    pub fn dom_slot_generation(&self) -> u64 {
        self.dom_slot_generation
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentInstanceRecord {
    id: ComponentInstanceId,
    definition_id: ComponentDefinitionId,
    reference: ComponentReference,
    logical_path: String,
    top_level_slots: Arc<[blitz_dom::NodeId]>,
    inputs: ResolvedComponentInputs,
    item_prototype: bool,
}

impl ComponentInstanceRecord {
    pub fn id(&self) -> &ComponentInstanceId {
        &self.id
    }

    pub fn definition_id(&self) -> &ComponentDefinitionId {
        &self.definition_id
    }

    pub fn reference(&self) -> &ComponentReference {
        &self.reference
    }

    pub fn logical_path(&self) -> &str {
        &self.logical_path
    }

    pub fn top_level_slots(&self) -> &[blitz_dom::NodeId] {
        &self.top_level_slots
    }

    pub fn inputs(&self) -> &ResolvedComponentInputs {
        &self.inputs
    }

    pub const fn is_item_prototype(&self) -> bool {
        self.item_prototype
    }

    pub(crate) fn clone_item_row(&self, root: ExperimentalNodeIdentity) -> Self {
        debug_assert!(self.item_prototype);
        let mut row = self.clone();
        row.id.item_row_root = Some(root);
        row.top_level_slots = Arc::from([root.slot]);
        row.item_prototype = false;
        row
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentDescendantProvenance {
    instance_id: ComponentInstanceId,
    template_source_ordinal: u32,
    dom_slot: blitz_dom::NodeId,
    dom_slot_generation: u64,
}

impl ComponentDescendantProvenance {
    pub fn instance_id(&self) -> &ComponentInstanceId {
        &self.instance_id
    }

    pub fn template_source_ordinal(&self) -> u32 {
        self.template_source_ordinal
    }

    pub fn dom_slot(&self) -> blitz_dom::NodeId {
        self.dom_slot
    }

    pub fn dom_slot_generation(&self) -> u64 {
        self.dom_slot_generation
    }

    pub(crate) fn clone_item_row(
        &self,
        row: &ComponentInstanceId,
        node: ExperimentalNodeIdentity,
    ) -> Self {
        Self {
            instance_id: row.clone(),
            template_source_ordinal: self.template_source_ordinal,
            dom_slot: node.slot,
            dom_slot_generation: node.generation,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentInputConsumerRecord {
    instance_id: ComponentInstanceId,
    node_slot: blitz_dom::NodeId,
    template_source_ordinal: u32,
    kind: ComponentInputConsumerKind,
    input: ComponentInputName,
    state_reference: Option<Arc<ComponentStateReferenceValue>>,
    state_binding_id: Option<Arc<str>>,
    item_state_key: Option<ItemBindingKey>,
    value_format: StateValueFormat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentActionConsumerRecord {
    instance_id: ComponentInstanceId,
    node_slot: blitz_dom::NodeId,
    template_source_ordinal: u32,
    input: ComponentInputName,
    action_reference: Arc<ComponentActionReferenceValue>,
    binding_id: Arc<str>,
}

impl ComponentActionConsumerRecord {
    pub fn instance_id(&self) -> &ComponentInstanceId {
        &self.instance_id
    }
    pub fn node_slot(&self) -> blitz_dom::NodeId {
        self.node_slot
    }
    pub fn template_source_ordinal(&self) -> u32 {
        self.template_source_ordinal
    }
    pub fn input(&self) -> &ComponentInputName {
        &self.input
    }
    pub fn action_reference(&self) -> &Arc<ComponentActionReferenceValue> {
        &self.action_reference
    }
    pub fn binding_id(&self) -> &str {
        &self.binding_id
    }
}

impl ComponentInputConsumerRecord {
    pub fn instance_id(&self) -> &ComponentInstanceId {
        &self.instance_id
    }

    pub fn node_slot(&self) -> blitz_dom::NodeId {
        self.node_slot
    }

    pub fn template_source_ordinal(&self) -> u32 {
        self.template_source_ordinal
    }

    pub fn kind(&self) -> ComponentInputConsumerKind {
        self.kind
    }

    pub fn input(&self) -> &ComponentInputName {
        &self.input
    }

    pub fn state_reference(&self) -> Option<&Arc<ComponentStateReferenceValue>> {
        self.state_reference.as_ref()
    }

    pub fn state_binding_id(&self) -> Option<&str> {
        self.state_binding_id.as_deref()
    }

    pub fn is_live_state_reference(&self) -> bool {
        self.state_reference.is_some()
    }

    pub const fn item_state_binding(&self) -> Option<(ItemBindingKey, StateValueFormat)> {
        match self.item_state_key {
            Some(key) => Some((key, self.value_format)),
            None => None,
        }
    }

    pub(crate) const fn value_format(&self) -> StateValueFormat {
        self.value_format
    }

    pub(crate) fn clone_item_row(
        &self,
        row: &ComponentInstanceId,
        node: ExperimentalNodeIdentity,
    ) -> Self {
        debug_assert!(self.state_reference.is_none());
        let mut record = self.clone();
        record.instance_id = row.clone();
        record.node_slot = node.slot;
        record
    }
}

pub(crate) struct InstantiatedDocument {
    pub document: HtmlDocument,
    pub instances: Vec<ComponentInstanceRecord>,
    pub descendants: Vec<ComponentDescendantProvenance>,
    pub input_consumers: Vec<ComponentInputConsumerRecord>,
    pub action_consumers: Vec<ComponentActionConsumerRecord>,
    pub slot_projections: Vec<ComponentSlotProjectionRecord>,
    pub projected_nodes: Vec<ProjectedNodeProvenance>,
    pub fallback_nodes: Vec<ComponentFallbackNodeProvenance>,
    pub style_ownership: StyleOwnership,
    pub style_activation: StyleActivationMode,
    pub resource_usages: Vec<ComponentResourceUsage>,
}

struct InstantiationState<'a> {
    catalog: &'a ComponentCatalog,
    resources: &'a ComponentResourceCatalog,
    prepared_resource_origins:
        &'a BTreeMap<PreparedResourceReferenceBindingKey, ResourceOriginAssociation>,
    generation: PackageSnapshotGeneration,
    document_serial: u64,
    style_ownership: StyleOwnership,
    instances: Vec<ComponentInstanceRecord>,
    descendants: Vec<ComponentDescendantProvenance>,
    input_consumers: Vec<ComponentInputConsumerRecord>,
    action_consumers: Vec<ComponentActionConsumerRecord>,
    slot_projections: Vec<ComponentSlotProjectionRecord>,
    projected_nodes: Vec<ProjectedNodeProvenance>,
    fallback_nodes: Vec<ComponentFallbackNodeProvenance>,
    resource_usages: Vec<ComponentResourceUsage>,
    resource_reference_values: usize,
    state_reference_values: usize,
    state_consumer_bindings: usize,
    action_reference_values: usize,
    action_event_bindings: usize,
    projection_node_ordinals: BTreeMap<ComponentSlotProjectionId, u32>,
}

fn resolve_instance_input_bindings(
    bindings: &ComponentInputBindings,
    caller_inputs: Option<&ResolvedComponentInputs>,
    instance: &ComponentInstanceId,
    invocation_source_ordinal: u32,
    state: &mut InstantiationState<'_>,
) -> Result<ResolvedComponentInputs, PackageLoadError> {
    if let Some(literal_inputs) = &bindings.data.literal_inputs {
        return Ok(literal_inputs.clone());
    }
    let mut resolved = Vec::with_capacity(bindings.values().len());
    for binding in bindings.values() {
        let value = if let ComponentInputBindingValue::Literal(value) = &binding.value {
            Arc::clone(value)
        } else {
            Arc::new(match &binding.value {
                ComponentInputBindingValue::Literal(_) => unreachable!("literal handled above"),
                ComponentInputBindingValue::DirectResource { name, kind, .. } => {
                    let key = PreparedResourceReferenceBindingKey::new(
                        &instance.invocation_path,
                        binding.declaration.name().clone(),
                    );
                    let origin = state
                    .prepared_resource_origins
                    .get(&key)
                    .cloned()
                    .ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentResourceReferenceValueInvalid,
                        format!(
                            "resource-reference input `{}` has no prepared direct resource `{name}`",
                            binding.declaration.name()
                        ),
                    )
                })?;
                    if origin.source().kind() != *kind
                        || !binding
                            .declaration
                            .resource_types()
                            .is_some_and(|accepted| accepted.contains(*kind))
                    {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceDirectResourceWrongKind,
                            format!(
                                "resource-reference input `{}` direct resource kind changed during instantiation",
                                binding.declaration.name()
                            ),
                        ));
                    }
                    let id: Arc<str> = Arc::from(format!(
                        "resource-input-direct:{}:{}:{}:{}:{}@{}",
                        state.document_serial,
                        instance.deterministic_string(),
                        binding.declaration.name(),
                        origin.deterministic_id(state.generation),
                        invocation_source_ordinal,
                        state.generation.get()
                    ));
                    ComponentInputValue::ResourceReference(Arc::new(
                        ComponentResourceReferenceValue::new(
                            id,
                            Arc::clone(origin.source()),
                            origin,
                            Arc::from([]),
                        ),
                    ))
                }
                ComponentInputBindingValue::ForwardedResource { input } => {
                    let caller = caller_inputs
                    .and_then(|inputs| inputs.get(input))
                    .and_then(|value| match value {
                        ComponentInputValue::ResourceReference(value) => Some(Arc::clone(value)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceForwardingSourceUnknown,
                            format!(
                                "forwarded resource-reference input `{input}` has no concrete caller value"
                            ),
                        )
                    })?;
                    let actual_kind = caller.source().kind();
                    if !binding
                        .declaration
                        .resource_types()
                        .is_some_and(|accepted| accepted.contains(actual_kind))
                    {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceForwardingKindsIncompatible,
                            format!(
                                "forwarded resource kind `{}` is incompatible with input `{}`",
                                actual_kind.as_str(),
                                binding.declaration.name()
                            ),
                        ));
                    }
                    let id: Arc<str> = Arc::from(format!(
                        "resource-input-forward:{}:{}:{}:{}:{}@{}",
                        caller.deterministic_id(),
                        state.document_serial,
                        instance.deterministic_string(),
                        binding.declaration.name(),
                        invocation_source_ordinal,
                        state.generation.get()
                    ));
                    let mut forwarding = caller.forwarding_provenance().to_vec();
                    if forwarding.len() >= MAX_COMPONENT_NESTING_DEPTH {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceForwardingDepth,
                            format!(
                                "resource-reference forwarding exceeds {MAX_COMPONENT_NESTING_DEPTH} hops"
                            ),
                        ));
                    }
                    forwarding.push(Arc::clone(&id));
                    ComponentInputValue::ResourceReference(Arc::new(
                        ComponentResourceReferenceValue::new(
                            id,
                            Arc::clone(caller.source()),
                            caller.origin().clone(),
                            forwarding.into(),
                        ),
                    ))
                }
                ComponentInputBindingValue::DirectState { authorization } => {
                    if binding.declaration.state_value_type() != Some(authorization.value_type()) {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceAssignmentTypeMismatch,
                            format!(
                                "state-reference input `{}` direct source type changed during instantiation",
                                binding.declaration.name()
                            ),
                        ));
                    }
                    let source_route_identity: Arc<str> = Arc::from(format!(
                        "state-route:{}:{}",
                        authorization.source().as_str(),
                        authorization.scope().as_str(),
                    ));
                    let id: Arc<str> = Arc::from(format!(
                        "state-input-direct:{}:{}:{}:{}:{}@{}",
                        state.document_serial,
                        instance.deterministic_string(),
                        binding.declaration.name(),
                        authorization.deterministic_id(state.generation),
                        invocation_source_ordinal,
                        state.generation.get()
                    ));
                    ComponentInputValue::StateReference(Arc::new(
                        ComponentStateReferenceValue::new(
                            id,
                            source_route_identity,
                            Arc::clone(authorization),
                            Arc::from([]),
                        ),
                    ))
                }
                ComponentInputBindingValue::ItemState(field) => {
                    ComponentInputValue::ItemStateReference(*field)
                }
                ComponentInputBindingValue::ForwardedState { input } => {
                    let caller = caller_inputs
                    .and_then(|inputs| inputs.get(input))
                    .and_then(|value| match value {
                        ComponentInputValue::StateReference(value) => Some(Arc::clone(value)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceForwardingSourceUnknown,
                            format!(
                                "forwarded state-reference input `{input}` has no concrete caller value"
                            ),
                        )
                    })?;
                    if binding.declaration.state_value_type() != Some(caller.value_type()) {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceForwardingTypeMismatch,
                            format!(
                                "forwarded state type `{}` is incompatible with input `{}`",
                                caller.value_type().as_str(),
                                binding.declaration.name()
                            ),
                        ));
                    }
                    let id: Arc<str> = Arc::from(format!(
                        "state-input-forward:{}:{}:{}:{}:{}@{}",
                        caller.deterministic_id(),
                        state.document_serial,
                        instance.deterministic_string(),
                        binding.declaration.name(),
                        invocation_source_ordinal,
                        state.generation.get()
                    ));
                    let mut forwarding = caller.forwarding_provenance().to_vec();
                    if forwarding.len() >= MAX_COMPONENT_NESTING_DEPTH {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceForwardingDepth,
                            format!(
                                "state-reference forwarding exceeds {MAX_COMPONENT_NESTING_DEPTH} hops"
                            ),
                        ));
                    }
                    forwarding.push(Arc::clone(&id));
                    ComponentInputValue::StateReference(Arc::new(
                        ComponentStateReferenceValue::new(
                            id,
                            Arc::clone(&caller.source_route_identity),
                            Arc::clone(caller.authorization()),
                            forwarding.into(),
                        ),
                    ))
                }
                ComponentInputBindingValue::DirectAction { authorization } => {
                    let id = Arc::from(format!(
                        "action-input-direct:{}:{}:{}:{}:{}@{}",
                        state.document_serial,
                        instance.deterministic_string(),
                        binding.declaration.name(),
                        authorization.deterministic_id(state.generation),
                        invocation_source_ordinal,
                        state.generation.get()
                    ));
                    ComponentInputValue::ActionReference(Arc::new(
                        ComponentActionReferenceValue::new(
                            id,
                            Arc::clone(authorization),
                            Arc::from([]),
                        ),
                    ))
                }
                ComponentInputBindingValue::ForwardedAction { input } => {
                    let caller = caller_inputs
                        .and_then(|inputs| inputs.get(input))
                        .and_then(|value| match value {
                            ComponentInputValue::ActionReference(value) => Some(value),
                            _ => None,
                        })
                        .ok_or_else(|| {
                            PackageLoadError::new(
                                PackageErrorKind::ComponentActionReferenceForwardingSourceUnknown,
                                format!(
                                    "forwarded action input `{input}` has no concrete caller value"
                                ),
                            )
                        })?;
                    let id: Arc<str> = Arc::from(format!(
                        "action-input-forward:{}:{}:{}:{}:{}@{}",
                        caller.deterministic_id(),
                        state.document_serial,
                        instance.deterministic_string(),
                        binding.declaration.name(),
                        invocation_source_ordinal,
                        state.generation.get()
                    ));
                    let mut forwarding = caller.forwarding_provenance().to_vec();
                    if forwarding.len() >= MAX_COMPONENT_NESTING_DEPTH {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentActionReferenceForwardingDepth,
                            "action-reference forwarding exceeds the component nesting limit",
                        ));
                    }
                    forwarding.push(Arc::clone(&id));
                    ComponentInputValue::ActionReference(Arc::new(
                        ComponentActionReferenceValue::new(
                            id,
                            Arc::clone(caller.authorization()),
                            forwarding.into(),
                        ),
                    ))
                }
            })
        };
        if matches!(value.as_ref(), ComponentInputValue::ResourceReference(_)) {
            state.resource_reference_values = state
                .resource_reference_values
                .checked_add(1)
                .ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentResourceReferenceValueLimit,
                        "resource-reference value count overflowed",
                    )
                })?;
            if state.resource_reference_values > MAX_RESOURCE_REFERENCE_VALUES_PER_PREPARED_ROOT {
                return Err(PackageLoadError::new(
                    PackageErrorKind::ComponentResourceReferenceValueLimit,
                    format!(
                        "prepared root exceeds {MAX_RESOURCE_REFERENCE_VALUES_PER_PREPARED_ROOT} resource-reference values"
                    ),
                ));
            }
        }
        if matches!(
            value.as_ref(),
            ComponentInputValue::StateReference(_) | ComponentInputValue::ItemStateReference(_)
        ) {
            state.state_reference_values =
                state.state_reference_values.checked_add(1).ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentStateReferenceValueLimit,
                        "state-reference value count overflowed",
                    )
                })?;
            if state.state_reference_values > MAX_STATE_REFERENCE_VALUES_PER_PREPARED_ROOT {
                return Err(PackageLoadError::new(
                    PackageErrorKind::ComponentStateReferenceValueLimit,
                    format!(
                        "prepared root exceeds {MAX_STATE_REFERENCE_VALUES_PER_PREPARED_ROOT} state-reference values"
                    ),
                ));
            }
        }
        if matches!(value.as_ref(), ComponentInputValue::ActionReference(_)) {
            increment_action_count(&mut state.action_reference_values, false)?;
        }
        resolved.push(ResolvedComponentInput {
            declaration: binding.declaration.clone(),
            value,
            provenance: binding.provenance,
        });
    }
    ResolvedComponentInputs::new(resolved)
}

#[derive(Debug, Clone)]
pub(crate) struct ExpectedComponentDefinition {
    pub inputs: Arc<[ComponentInputDeclaration]>,
    pub slots: Arc<[ComponentSlotDeclaration]>,
    pub resources: Arc<[ComponentResourceDeclaration]>,
}

pub(crate) fn parse_component_source(
    html: &str,
    owner: &PackageId,
    logical_source: &str,
    expected: &BTreeMap<ComponentName, ExpectedComponentDefinition>,
    standalone: bool,
) -> Result<BTreeMap<ComponentName, UnresolvedComponentDefinition>, PackageLoadError> {
    // The HTML tree builder silently makes nested buttons siblings. Don't
    // admit the repaired markup as two independent standalone authorities.
    let open = Cell::new(false);
    let check = |tag: &html5ever::tokenizer::Tag, _: std::ops::Range<usize>| {
        if tag.name.as_str() == TEMPLATE_ELEMENT && open.get() {
            return Err(component_error(
                PackageErrorKind::ComponentActionReferenceConsumerMalformed,
                owner,
                logical_source,
                "close the library widget button before </template>",
            ));
        }
        if tag.name.as_str() == "button" {
            let opening = tag.kind == TagKind::StartTag;
            if open.replace(opening) == opening || tag.self_closing {
                return Err(component_error(
                    PackageErrorKind::ComponentActionReferenceConsumerMalformed,
                    owner,
                    logical_source,
                    "close each widget button with </button> before opening another",
                ));
            }
        }
        Ok(())
    };
    let document = parse_checked_html(
        html,
        logical_source,
        standalone.then_some(&check as &InspectTag<'_>),
    )?;
    validate_document_depth(&document, owner, logical_source)?;
    let body = find_html_element(&document, "body").ok_or_else(|| {
        component_error(
            PackageErrorKind::ComponentSourceParse,
            owner,
            logical_source,
            "component source did not produce an HTML body",
        )
    })?;
    let head = find_html_element(&document, "head").ok_or_else(|| {
        component_error(
            PackageErrorKind::ComponentSourceParse,
            owner,
            logical_source,
            "component source did not produce an HTML head",
        )
    })?;
    let head_children = document
        .get_node(head)
        .expect("located head node remains live")
        .children
        .clone();
    let body_children = document
        .get_node(body)
        .expect("located body node remains live")
        .children
        .clone();
    let mut definitions = BTreeMap::new();
    for (child, in_head) in head_children
        .into_iter()
        .map(|child| (child, true))
        .chain(body_children.into_iter().map(|child| (child, false)))
    {
        let node = document
            .get_node(child)
            .expect("body child remains live during source validation");
        match &node.data {
            NodeData::Comment { .. } => {}
            NodeData::Text(text) if text.content.chars().all(char::is_whitespace) => {}
            NodeData::Element(element)
                if in_head && matches!(element.name.local.as_str(), "meta" | "title") => {}
            NodeData::Element(element) if element.name.local.as_str() == TEMPLATE_ELEMENT => {
                if element.attrs().len() != 1 {
                    return Err(component_error(
                        PackageErrorKind::InvalidComponentExport,
                        owner,
                        logical_source,
                        "component template accepts only `data-htm-component`",
                    ));
                }
                let Some(value) = element_attr(element, COMPONENT_ATTRIBUTE) else {
                    return Err(component_error(
                        PackageErrorKind::InvalidComponentExport,
                        owner,
                        logical_source,
                        "top-level template is missing `data-htm-component`",
                    ));
                };
                let name = ComponentName::parse(value)
                    .map_err(|error| error.in_package(owner.to_string()).at(logical_source))?;
                if !expected.contains_key(&name) {
                    return Err(component_error(
                        PackageErrorKind::ComponentTemplateUnexported,
                        owner,
                        logical_source,
                        format!("template `{name}` is absent from the manifest export table"),
                    ));
                }
                if definitions.contains_key(&name) {
                    return Err(component_error(
                        PackageErrorKind::ComponentTemplateDuplicate,
                        owner,
                        logical_source,
                        format!("component template `{name}` is declared more than once"),
                    ));
                }
                let definition = normalize_definition(
                    &document,
                    &node.children,
                    owner,
                    logical_source,
                    &name,
                    &expected[&name],
                    None,
                )?;
                definitions.insert(name, definition);
            }
            _ => {
                return Err(component_error(
                    PackageErrorKind::ComponentSourceRenderedContent,
                    owner,
                    logical_source,
                    "component source contains renderable content outside declaration templates",
                ));
            }
        }
    }
    for name in expected.keys() {
        if !definitions.contains_key(name) {
            return Err(component_error(
                PackageErrorKind::ComponentTemplateMissing,
                owner,
                logical_source,
                format!("manifest export `{name}` has no matching template"),
            ));
        }
    }
    Ok(definitions)
}

/// Declarations are counted against the definition's source limit even
/// though they do not produce live nodes or take part in expansion.
pub(crate) struct InlineDefinitionMetadata<'a> {
    pub declaration_nodes: usize,
    pub sites: &'a WidgetSites,
}

pub(crate) fn normalize_definition(
    document: &HtmlDocument,
    children: &[blitz_dom::NodeId],
    owner: &PackageId,
    logical_source: &str,
    name: &ComponentName,
    expected_definition: &ExpectedComponentDefinition,
    inline: Option<InlineDefinitionMetadata<'_>>,
) -> Result<UnresolvedComponentDefinition, PackageLoadError> {
    let mut ordinal = 0u32;
    let mut source_node_count = inline.as_ref().map_or(0, |meta| meta.declaration_nodes);
    let context = ComponentNormalizationContext {
        owner,
        logical_source,
        definition_name: name,
        sites: inline.map(|meta| meta.sites),
        inputs: &expected_definition.inputs,
        slots: &expected_definition.slots,
        resources: &expected_definition.resources,
    };
    let mut located_slots = BTreeSet::new();
    let children = children
        .iter()
        .map(|child| {
            normalize_component_node(
                document,
                *child,
                context,
                &mut ordinal,
                &mut source_node_count,
                &mut located_slots,
                ComponentContentMode::Definition,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    for declaration in expected_definition.slots.iter() {
        if !located_slots.contains(declaration.name()) {
            return Err(component_error(
                PackageErrorKind::ComponentSlotDefinitionMissing,
                owner,
                logical_source,
                format!(
                    "component `{name}` declares slot `{}` but has no matching `<slot>`",
                    declaration.name()
                ),
            ));
        }
    }
    if source_node_count > MAX_COMPONENT_SOURCE_NODES {
        return Err(component_error(
            PackageErrorKind::ComponentSourceNodeLimit,
            owner,
            logical_source,
            format!(
                "component `{name}` contains {source_node_count} source nodes; limit is {MAX_COMPONENT_SOURCE_NODES}"
            ),
        ));
    }
    Ok(UnresolvedComponentDefinition {
        key: ComponentDefinitionKey::new(owner.clone(), name.clone()),
        logical_source: logical_source.to_owned(),
        nodes: children,
        source_node_count,
        inputs: Arc::clone(&expected_definition.inputs),
        slots: Arc::clone(&expected_definition.slots),
        resources: Arc::clone(&expected_definition.resources),
    })
}

pub(crate) fn build_component_catalog(
    packages: &[Arc<ResolvedPackage>],
    unresolved: Vec<UnresolvedComponentDefinition>,
    totals: ComponentValidationTotals,
) -> Result<ComponentCatalog, PackageLoadError> {
    if unresolved.len() > MAX_COMPONENT_EXPORTS_PER_GRAPH {
        return Err(PackageLoadError::new(
            PackageErrorKind::ComponentGraphExportLimit,
            format!(
                "component graph contains {} exports; limit is {MAX_COMPONENT_EXPORTS_PER_GRAPH}",
                unresolved.len()
            ),
        ));
    }
    let package_by_id: BTreeMap<_, _> = packages
        .iter()
        .map(|package| (package.id().clone(), Arc::clone(package)))
        .collect();
    let available: BTreeSet<_> = unresolved
        .iter()
        .map(|definition| definition.key.clone())
        .collect();
    let input_declarations: BTreeMap<_, _> = unresolved
        .iter()
        .map(|definition| (definition.key.clone(), Arc::clone(&definition.inputs)))
        .collect();
    let resource_declarations: BTreeMap<_, _> = unresolved
        .iter()
        .map(|definition| (definition.key.clone(), Arc::clone(&definition.resources)))
        .collect();
    let slot_definitions: BTreeMap<_, _> = unresolved
        .iter()
        .map(|definition| {
            let slots = definition
                .slots
                .iter()
                .map(|declaration| {
                    locate_unresolved_slot(&definition.nodes, declaration).ok_or_else(|| {
                        component_error(
                            PackageErrorKind::ComponentSlotDefinitionMissing,
                            definition.key.package_id(),
                            &definition.logical_source,
                            format!(
                                "component `{}` has no insertion point for slot `{}`",
                                definition.key,
                                declaration.name()
                            ),
                        )
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((
                definition.key.clone(),
                Arc::<[ComponentSlotDefinition]>::from(slots),
            ))
        })
        .collect::<Result<_, PackageLoadError>>()?;
    let mut definitions = Vec::with_capacity(unresolved.len());
    let mut indices = BTreeMap::new();
    for unresolved in unresolved {
        let mut dependencies = Vec::new();
        let mut dependency_set = BTreeSet::new();
        let mut references = Vec::new();
        let mut resolution = ComponentResolutionContext {
            packages: &package_by_id,
            available: &available,
            input_declarations: &input_declarations,
            resource_declarations: &resource_declarations,
            slot_definitions: &slot_definitions,
            dependencies: &mut dependencies,
            dependency_set: &mut dependency_set,
            references: &mut references,
        };
        let nodes = resolve_nodes(unresolved.nodes, &unresolved.key, &mut resolution)?;
        let slots = slot_definitions
            .get(&unresolved.key)
            .cloned()
            .unwrap_or_else(|| Arc::from([]));
        let index = definitions.len();
        indices.insert(unresolved.key.clone(), index);
        definitions.push(Arc::new(ComponentDefinition {
            key: unresolved.key,
            logical_source: unresolved.logical_source,
            nodes: nodes.into(),
            source_node_count: unresolved.source_node_count,
            dependencies: dependencies.into(),
            resolved_references: references.into(),
            inputs: unresolved.inputs,
            slots,
            resources: unresolved.resources,
        }));
    }
    let order = component_dependency_order(&definitions, &indices)?;
    Ok(ComponentCatalog {
        definitions: definitions.into(),
        definition_indices: indices,
        dependency_first_order: order.into(),
        totals,
    })
}

type WidgetSites = BTreeMap<blitz_dom::NodeId, crate::package::WidgetCallSite>;

pub(crate) struct RootSurfaceAssignmentContext<'a> {
    controls: Option<&'a mut crate::package::StandaloneControls>,
    sites: Option<&'a WidgetSites>,
    resource_owner: Option<&'a SurfaceResourceOwner>,
    resources: &'a [ComponentResourceDeclaration],
    state_references: &'a [Arc<SurfaceStateReferenceAuthorization>],
    action_references: &'a [Arc<SurfaceActionReferenceAuthorization>],
    body_child: Option<blitz_dom::NodeId>,
}

impl<'a> RootSurfaceAssignmentContext<'a> {
    pub(crate) fn new(
        resource_owner: &'a SurfaceResourceOwner,
        resources: &'a [ComponentResourceDeclaration],
        state_references: &'a [Arc<SurfaceStateReferenceAuthorization>],
        action_references: &'a [Arc<SurfaceActionReferenceAuthorization>],
    ) -> Self {
        Self {
            controls: None,
            sites: None,
            resource_owner: Some(resource_owner),
            resources,
            state_references,
            action_references,
            body_child: None,
        }
    }

    /// When surfaces share an entry, select the checked body child of this
    /// surface. Retain html, head (including CSS) and body in each document.
    pub(crate) const fn standalone(
        owner: &'a SurfaceResourceOwner,
        resources: &'a [ComponentResourceDeclaration],
        state_references: &'a [Arc<SurfaceStateReferenceAuthorization>],
        action_references: &'a [Arc<SurfaceActionReferenceAuthorization>],
        body_child: Option<blitz_dom::NodeId>,
        sites: &'a WidgetSites,
        controls: &'a mut crate::package::StandaloneControls,
    ) -> Self {
        Self {
            controls: Some(controls),
            sites: Some(sites),
            resource_owner: Some(owner),
            resources,
            state_references,
            action_references,
            body_child,
        }
    }

    pub(crate) const fn headless() -> Self {
        Self {
            controls: None,
            sites: None,
            resource_owner: None,
            resources: &[],
            state_references: &[],
            action_references: &[],
            body_child: None,
        }
    }
}

pub(crate) fn prepare_root_document(
    html: &str,
    logical_path: &str,
    owner: &ResolvedPackage,
    catalog: &ComponentCatalog,
    resources: &ComponentResourceCatalog,
    capture: &mut crate::package::root_resources::Capture<'_>,
    surface: RootSurfaceAssignmentContext<'_>,
) -> Result<PreparedDocument, PackageLoadError> {
    // Blitz processes embedded styles during the structural parse, before
    // we can inspect import rules. An invalid resolved URL (e.g. @import "")
    // can unwind inside its loader. Discard that isolated document, never a
    // partially built candidate or the previously published generation.
    let document =
        std::panic::catch_unwind(|| parse_component_html(html, logical_path)).map_err(|_| {
            component_error(
                PackageErrorKind::RootResourceInvalid,
                owner.id(),
                logical_path,
                "root markup or embedded stylesheet could not be resolved",
            )
        })??;
    prepare_parsed_root_document(
        &document,
        logical_path,
        owner,
        catalog,
        resources,
        |document| capture.document(document),
        surface,
    )
}

/// Both package roots and standalone panels lower the checked tree into the
/// same immutable nodes. The caller selects ordinary package capture or
/// the already validated, shared set of standalone head stylesheets.
pub(crate) fn prepare_parsed_root_document(
    document: &HtmlDocument,
    logical_path: &str,
    owner: &ResolvedPackage,
    catalog: &ComponentCatalog,
    resources: &ComponentResourceCatalog,
    capture: impl FnOnce(&HtmlDocument) -> Result<Arc<crate::resource::RootResources>, PackageLoadError>,
    surface: RootSurfaceAssignmentContext<'_>,
) -> Result<PreparedDocument, PackageLoadError> {
    validate_document_depth(document, owner.id(), logical_path)?;
    crate::component_action::validate_surface_action_targets(
        document,
        surface.action_references,
        owner.id(),
        logical_path,
    )?;
    let mut state = RootNormalizationState {
        state_sites: BTreeMap::new(),
        ordinal: 0,
        inside_template: false,
        inside_peak_monitor: false,
        pipewire_node_root: None,
        has_component_repeat_prototypes: false,
    };
    let context = RootNormalizationContext {
        sites: surface.sites,
        logical_path,
        owner,
        catalog,
        surface_owner: surface.resource_owner,
        surface_resources: surface.resources,
        surface_state_references: surface.state_references,
        surface_action_references: surface.action_references,
        body_child: surface.body_child,
    };
    let nodes = document
        .get_node(document.root_node().id)
        .expect("Blitz document root exists")
        .children
        .iter()
        .map(|child| {
            normalize_root_node(
                document,
                *child,
                context,
                &mut state,
                RootContentMode::Ordinary,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (stats, logical_instance_paths, referenced_definition_keys, resource_reference_origins) =
        validate_prepared_expansion(
            &nodes,
            catalog,
            resources,
            logical_path,
            &state.state_sites,
            surface.controls,
        )?;
    Ok(PreparedDocument {
        standalone_images: Default::default(),
        root_resources: capture(document)
            .map_err(|error| error.in_package(owner.id().to_string()).at(logical_path))?,
        logical_path: logical_path.to_owned(),
        nodes: nodes.into(),
        resource_reference_origins: Arc::new(resource_reference_origins),
        stats,
        logical_instance_paths: logical_instance_paths.into(),
        referenced_definition_keys: referenced_definition_keys.into(),
        ownership_aware_styles: false,
        has_component_repeat_prototypes: state.has_component_repeat_prototypes,
    })
}

struct RootNormalizationState {
    // Recovered DOM slots are not the ordinals used by the expansion walker.
    state_sites: BTreeMap<u32, crate::package::WidgetCallSite>,
    ordinal: u32,
    inside_template: bool,
    inside_peak_monitor: bool,
    pipewire_node_root: Option<blitz_dom::NodeId>,
    has_component_repeat_prototypes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemPrototypeSource {
    UPowerDevices,
    PipeWireChannels,
}

impl ItemPrototypeSource {
    const fn expected_assignments(self) -> &'static str {
        match self {
            Self::UPowerDevices => "`item:model`, `item:percentage`, or `item:state`",
            Self::PipeWireChannels => "`item:position_name`, `item:volume`, or `item:status`",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RootContentMode {
    Ordinary,
    InvocationDirect,
    InvocationNested,
    ItemPrototype(ItemPrototypeSource),
}

#[derive(Clone, Copy)]
struct RootNormalizationContext<'a> {
    sites: Option<&'a WidgetSites>,
    logical_path: &'a str,
    owner: &'a ResolvedPackage,
    catalog: &'a ComponentCatalog,
    surface_owner: Option<&'a SurfaceResourceOwner>,
    surface_resources: &'a [ComponentResourceDeclaration],
    surface_state_references: &'a [Arc<SurfaceStateReferenceAuthorization>],
    surface_action_references: &'a [Arc<SurfaceActionReferenceAuthorization>],
    body_child: Option<blitz_dom::NodeId>,
}

#[derive(Clone, Copy)]
struct ComponentNormalizationContext<'a> {
    owner: &'a PackageId,
    logical_source: &'a str,
    definition_name: &'a ComponentName,
    sites: Option<&'a WidgetSites>,
    inputs: &'a [ComponentInputDeclaration],
    slots: &'a [ComponentSlotDeclaration],
    resources: &'a [ComponentResourceDeclaration],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ComponentContentMode {
    Definition,
    InvocationDirect,
    InvocationNested,
    Fallback,
}

fn normalize_component_node(
    document: &HtmlDocument,
    slot: blitz_dom::NodeId,
    context: ComponentNormalizationContext<'_>,
    ordinal: &mut u32,
    count: &mut usize,
    located_slots: &mut BTreeSet<ComponentSlotName>,
    mode: ComponentContentMode,
) -> Result<UnresolvedTemplateNode, PackageLoadError> {
    let ComponentNormalizationContext {
        owner,
        logical_source,
        definition_name,
        sites,
        inputs,
        slots,
        resources,
    } = context;
    let inline = sites.is_some();
    *count = count.checked_add(1).ok_or_else(|| {
        component_error(
            PackageErrorKind::ComponentSourceNodeLimit,
            owner,
            logical_source,
            "component source node count overflowed",
        )
    })?;
    let source_ordinal = next_ordinal(ordinal, owner, logical_source)?;
    let node = document
        .get_node(slot)
        .expect("component source slot remains live");
    match &node.data {
        NodeData::Text(text) => Ok(UnresolvedTemplateNode::Text {
            value: text.content.clone(),
            source_ordinal,
        }),
        NodeData::Comment { .. } => Ok(UnresolvedTemplateNode::Comment { source_ordinal }),
        NodeData::Document(_) | NodeData::AnonymousBlock(_) => Err(component_error(
            PackageErrorKind::ComponentSourceParse,
            owner,
            logical_source,
            format!("component `{definition_name}` contains an unsupported parser node"),
        )),
        NodeData::Element(element) => {
            let tag = element.name.local.as_str();
            if matches!(
                mode,
                ComponentContentMode::InvocationDirect | ComponentContentMode::InvocationNested
            ) && (element_attr(element, BUILTIN_ATTRIBUTE) == Some("repeat")
                || (tag == TEMPLATE_ELEMENT && element_attr(element, "data-htm-source").is_some()))
            {
                return Err(component_error(
                    PackageErrorKind::ComponentProjectedRepeatNotSupported,
                    owner,
                    logical_source,
                    "repeat declarations are not supported in projected component content",
                ));
            }
            if tag == TEMPLATE_ELEMENT {
                return Err(component_error(
                    PackageErrorKind::ComponentFeatureNotSupported,
                    owner,
                    logical_source,
                    format!("component `{definition_name}` contains a nested template"),
                ));
            }
            if tag == SLOT_ELEMENT {
                if mode != ComponentContentMode::Definition {
                    return Err(component_error(
                        if mode == ComponentContentMode::Fallback {
                            PackageErrorKind::ComponentSlotNestedFallback
                        } else {
                            PackageErrorKind::ComponentSlotOutsideDefinition
                        },
                        owner,
                        logical_source,
                        format!(
                            "component `{definition_name}` contains `<slot>` outside its definition tree"
                        ),
                    ));
                }
                let name = parse_slot_element_name(element, owner, logical_source, inline)?;
                let declaration = slots
                    .iter()
                    .find(|declaration| declaration.name() == &name)
                    .ok_or_else(|| {
                        component_error(
                            PackageErrorKind::ComponentSlotDefinitionUndeclared,
                            owner,
                            logical_source,
                            format!(
                                "component `{definition_name}` contains undeclared slot `{name}`"
                            ),
                        )
                    })?;
                if !located_slots.insert(name.clone()) {
                    return Err(component_error(
                        PackageErrorKind::ComponentSlotDefinitionDuplicate,
                        owner,
                        logical_source,
                        format!(
                            "component `{definition_name}` contains more than one insertion point for slot `{name}`"
                        ),
                    ));
                }
                if located_slots.len() > MAX_COMPONENT_SLOTS {
                    return Err(component_error(
                        PackageErrorKind::ComponentSlotDeclarationLimit,
                        owner,
                        logical_source,
                        format!("component contains more than {MAX_COMPONENT_SLOTS} slots"),
                    ));
                }
                let fallback = node
                    .children
                    .iter()
                    .map(|child| {
                        normalize_component_node(
                            document,
                            *child,
                            context,
                            ordinal,
                            count,
                            located_slots,
                            ComponentContentMode::Fallback,
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let fallback = retain_assignable_nodes(fallback);
                if declaration.required() && !fallback.is_empty() {
                    return Err(component_error(
                        PackageErrorKind::ComponentRequiredSlotFallback,
                        owner,
                        logical_source,
                        format!(
                            "required slot in component `{definition_name}` cannot contain fallback content"
                        ),
                    ));
                }
                return Ok(UnresolvedTemplateNode::Slot {
                    name,
                    fallback,
                    source_ordinal,
                });
            }
            if tag == USE_ELEMENT {
                let supplied_inputs = validate_use_element(
                    element,
                    owner,
                    logical_source,
                    mode == ComponentContentMode::InvocationDirect,
                )?;
                let value = element_attr(element, "component")
                    .expect("validated htm-use has component attribute");
                let reference = ComponentReference::parse(value)
                    .map_err(|error| error.in_package(owner.to_string()).at(logical_source))?;
                let children = node
                    .children
                    .iter()
                    .map(|child| {
                        normalize_component_invocation_child(
                            document,
                            *child,
                            context,
                            ordinal,
                            count,
                            located_slots,
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                return Ok(UnresolvedTemplateNode::Use {
                    site: sites.and_then(|sites| sites.get(&slot)).cloned(),
                    reference,
                    supplied_inputs,
                    children,
                    source_ordinal,
                });
            }
            if tag == "img" {
                validate_static_component_element(
                    element,
                    owner,
                    logical_source,
                    mode == ComponentContentMode::InvocationDirect,
                    if inline { &["src"] } else { &[] },
                )?;
                if element_attr(element, "srcset").is_some() {
                    return Err(component_error(
                        PackageErrorKind::ComponentResourceReferenceMalformed,
                        owner,
                        logical_source,
                        "component raster images do not support `srcset`",
                    ));
                }
                let reference = element_attr(element, "src").ok_or_else(|| {
                    component_error(
                        PackageErrorKind::ComponentResourceReferenceMalformed,
                        owner,
                        logical_source,
                        "component image requires `src=\"resource:<name>\"` or `src=\"input:<name>\"`",
                    )
                })?;
                if inline && !reference.starts_with("input:") {
                    // Paths have already passed standalone admission. Keep the
                    // authored src for selectors; resolve only this owner's file.
                    let path = reference.strip_prefix("./").unwrap_or(reference);
                    let image = resources
                        .iter()
                        .find(|d| d.source().as_str() == path)
                        .ok_or_else(|| {
                            component_error(
                                PackageErrorKind::ComponentResourceReferenceUnknown,
                                owner,
                                logical_source,
                                format!("unknown image in widget `{definition_name}`"),
                            )
                        })?;
                    return Ok(UnresolvedTemplateNode::ResourceImage {
                        name: image.name().clone(),
                        attributes: attributes_without_slot(element),
                        source_ordinal,
                    });
                }
                if reference.starts_with("input:") {
                    let input = parse_component_input_reference(reference, owner, logical_source)
                        .map_err(|error| {
                        component_error(
                            PackageErrorKind::ComponentResourceReferenceConsumerMalformed,
                            owner,
                            logical_source,
                            error.to_string(),
                        )
                    })?;
                    let declaration = inputs
                        .iter()
                        .find(|declaration| declaration.name() == &input)
                        .ok_or_else(|| {
                            component_error(
                                PackageErrorKind::ComponentResourceReferenceConsumerUnknown,
                                owner,
                                logical_source,
                                format!(
                                    "component `{definition_name}` does not declare input `{input}`"
                                ),
                            )
                        })?;
                    if declaration.input_type() != ComponentInputType::ResourceReference {
                        return Err(component_error(
                            PackageErrorKind::ComponentResourceReferenceConsumerWrongType,
                            owner,
                            logical_source,
                            format!(
                                "component `{definition_name}` input `{input}` is not resource-reference typed"
                            ),
                        ));
                    }
                    return Ok(UnresolvedTemplateNode::InputResourceImage {
                        input,
                        attributes: attributes_without_slot_and_src(element),
                        source_ordinal,
                    });
                }
                let name = parse_component_resource_reference(reference, owner, logical_source)?;
                if !resources
                    .iter()
                    .any(|declaration| declaration.name() == &name)
                {
                    return Err(component_error(
                        PackageErrorKind::ComponentResourceReferenceUnknown,
                        owner,
                        logical_source,
                        format!("component `{definition_name}` does not declare resource `{name}`"),
                    ));
                }
                return Ok(UnresolvedTemplateNode::ResourceImage {
                    name,
                    attributes: attributes_without_slot_and_src(element),
                    source_ordinal,
                });
            }
            let child_mode = match mode {
                ComponentContentMode::InvocationDirect => ComponentContentMode::InvocationNested,
                other => other,
            };
            let children = node
                .children
                .iter()
                .map(|child| {
                    normalize_component_node(
                        document,
                        *child,
                        context,
                        ordinal,
                        count,
                        located_slots,
                        child_mode,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            if let Some((input, enabled_input)) = validate_component_action_consumer(
                element,
                inputs,
                owner,
                logical_source,
                mode == ComponentContentMode::InvocationDirect,
            )? {
                return Ok(UnresolvedTemplateNode::ActionConsumer {
                    name: element.name.clone(),
                    attributes: attributes_without_slot(element),
                    children,
                    input,
                    enabled_input,
                    source_ordinal,
                });
            }
            if let Some((consumer_kind, input, value_format)) = validate_component_input_consumer(
                element,
                &children,
                inputs,
                owner,
                logical_source,
                mode == ComponentContentMode::InvocationDirect,
            )? {
                return Ok(UnresolvedTemplateNode::InputConsumer {
                    name: element.name.clone(),
                    attributes: attributes_without_slot(element),
                    children: if consumer_kind == ComponentInputConsumerKind::BooleanEnabled {
                        children
                    } else {
                        children
                            .into_iter()
                            .filter(|child| matches!(child, UnresolvedTemplateNode::Comment { .. }))
                            .collect()
                    },
                    consumer_kind,
                    input,
                    value_format,
                    source_ordinal,
                });
            }
            validate_static_component_element(
                element,
                owner,
                logical_source,
                mode == ComponentContentMode::InvocationDirect,
                &[],
            )?;
            Ok(UnresolvedTemplateNode::Element {
                name: element.name.clone(),
                attributes: attributes_without_slot(element),
                children,
                source_ordinal,
            })
        }
    }
}

fn normalize_root_node(
    document: &HtmlDocument,
    slot: blitz_dom::NodeId,
    context: RootNormalizationContext<'_>,
    state: &mut RootNormalizationState,
    mode: RootContentMode,
) -> Result<ComponentTemplateNode, PackageLoadError> {
    let RootNormalizationContext {
        sites,
        logical_path,
        owner,
        catalog,
        surface_owner,
        surface_resources,
        surface_state_references,
        surface_action_references,
        body_child,
    } = context;
    let source_ordinal = next_ordinal(&mut state.ordinal, owner.id(), logical_path)?;
    let node = document
        .get_node(slot)
        .expect("root source slot remains live");
    match &node.data {
        NodeData::Text(text) => Ok(ComponentTemplateNode::Text {
            value: text.content.clone(),
            source_ordinal,
        }),
        NodeData::Comment { .. } => Ok(ComponentTemplateNode::Comment { source_ordinal }),
        NodeData::Document(_) | NodeData::AnonymousBlock(_) => Err(component_error(
            PackageErrorKind::EntryDocument,
            owner.id(),
            logical_path,
            "root document contains an unsupported parser node",
        )),
        NodeData::Element(element) => {
            let tag = element.name.local.as_str();
            if tag == SLOT_ELEMENT {
                return Err(component_error(
                    PackageErrorKind::ComponentSlotOutsideDefinition,
                    owner.id(),
                    logical_path,
                    "`slot` is valid only inside a manifest-declared component template",
                ));
            }
            if mode != RootContentMode::InvocationDirect && element_attr(element, "slot").is_some()
            {
                return Err(component_error(
                    PackageErrorKind::ComponentSlotAttributePlacement,
                    owner.id(),
                    logical_path,
                    "caller `slot` routing is accepted only on a direct child of `htm-use`",
                ));
            }
            if mode != RootContentMode::Ordinary
                && (element_attr(element, BUILTIN_ATTRIBUTE) == Some("repeat")
                    || (tag == TEMPLATE_ELEMENT
                        && element_attr(element, "data-htm-source").is_some()))
            {
                return Err(component_error(
                    PackageErrorKind::ComponentProjectedRepeatNotSupported,
                    owner.id(),
                    logical_path,
                    "repeat declarations are not supported in projected component content",
                ));
            }
            if element_attr(element, COMPONENT_ATTRIBUTE).is_some() {
                return Err(component_error(
                    PackageErrorKind::ComponentFeatureNotSupported,
                    owner.id(),
                    logical_path,
                    "root entry documents cannot declare component templates",
                ));
            }
            if tag == USE_ELEMENT {
                if !matches!(
                    owner.schema_source(),
                    PackageSchemaSource::SchemaV2 | PackageSchemaSource::StandaloneHtml
                ) {
                    return Err(component_error(
                        PackageErrorKind::ComponentFeatureNotSupported,
                        owner.id(),
                        logical_path,
                        "`htm-use` requires a schema-v2 shell package",
                    ));
                }
                let annotate = |error| match sites.and_then(|m| m.get(&slot)) {
                    Some(site) => site.annotate(
                        element_attr(element, "component").unwrap_or_default(),
                        error,
                    ),
                    None => error,
                };
                let item_source = match mode {
                    RootContentMode::ItemPrototype(source) => Some(source),
                    _ => None,
                };
                let item_prototype = item_source.is_some();
                if state.inside_template && !item_prototype {
                    return Err(component_error(
                        PackageErrorKind::ComponentRepeatNotSupported,
                        owner.id(),
                        logical_path,
                        "`htm-use` in a template must be the sole root of a supported device or channel repeat",
                    ));
                }
                let supplied_inputs = validate_use_element(
                    element,
                    owner.id(),
                    logical_path,
                    mode == RootContentMode::InvocationDirect,
                )
                .map_err(annotate)?;
                let reference = ComponentReference::parse(
                    element_attr(element, "component")
                        .expect("validated htm-use has component attribute"),
                )
                .map_err(|error| error.in_package(owner.id().to_string()).at(logical_path))?;
                let target =
                    resolve_reference_from_package(owner, &reference, catalog).map_err(annotate)?;
                let definition = catalog
                    .definition(&target)
                    .expect("resolved definition exists");
                if owner.schema_source() == PackageSchemaSource::StandaloneHtml {
                    validate_widget_inputs(&target, definition.inputs()).map_err(annotate)?;
                }
                if item_prototype {
                    validate_item_prototype(
                        document,
                        &node.children,
                        definition,
                        owner.id(),
                        logical_path,
                    )?;
                    state.has_component_repeat_prototypes = true;
                }
                let inputs = resolve_component_input_bindings(
                    definition.inputs(),
                    supplied_inputs,
                    owner.id(),
                    &target.name,
                    logical_path,
                    None,
                    surface_owner,
                    surface_resources,
                    &[],
                    surface_state_references,
                    surface_action_references,
                    item_source,
                )
                .map_err(annotate)?;
                if !surface_state_references.is_empty()
                    && let Some(site) = sites.and_then(|m| m.get(&slot))
                {
                    state.state_sites.insert(source_ordinal, site.clone());
                }
                let children = node
                    .children
                    .iter()
                    .filter(|slot| !item_prototype || !ignorable_root_repeat_node(document, **slot))
                    .map(|child| normalize_root_invocation_child(document, *child, context, state))
                    .collect::<Result<Vec<_>, _>>()?;
                let projections = build_projection_plans(
                    definition.slots(),
                    children,
                    owner.id(),
                    definition.key().name(),
                    logical_path,
                )
                .map_err(annotate)?;
                return Ok(ComponentTemplateNode::Host {
                    reference,
                    target,
                    inputs,
                    projections: projections.into(),
                    item_prototype,
                    source_ordinal,
                });
            }
            if tag == "img"
                && element_attr(element, "src").is_some_and(|value| value.starts_with("resource:"))
            {
                return Err(component_error(
                    PackageErrorKind::ComponentResourceReferenceWrongOwner,
                    owner.id(),
                    logical_path,
                    "`resource:` image references are available only in their declaring component definition",
                ));
            }
            if tag == "img"
                && element_attr(element, "src").is_some_and(|value| value.starts_with("input:"))
            {
                return Err(component_error(
                    PackageErrorKind::ComponentResourceReferenceConsumerWrongType,
                    owner.id(),
                    logical_path,
                    "`input:` image references are available only inside a component instance",
                ));
            }
            if element_attr(element, BIND_ATTRIBUTE)
                .is_some_and(|value| value.starts_with("input."))
            {
                return Err(component_error(
                    PackageErrorKind::ComponentInputNamespaceOutsideComponent,
                    owner.id(),
                    logical_path,
                    "`input.*` is available only inside a component instance",
                ));
            }
            if element_attr(element, "data-htm-action")
                .is_some_and(|value| value.starts_with("input:"))
            {
                return Err(component_error(
                    PackageErrorKind::ComponentActionReferenceConsumerWrongType,
                    owner.id(),
                    logical_path,
                    "root-owned markup cannot consume a component action input",
                ));
            }
            let previous = state.inside_template;
            let previous_peak_scope = state.inside_peak_monitor;
            let previous_pipewire_node_root = state.pipewire_node_root;
            let repeat = element_attr(element, BUILTIN_ATTRIBUTE) == Some("repeat");
            let repeat_root = if !previous_peak_scope
                && mode == RootContentMode::Ordinary
                && tag == TEMPLATE_ELEMENT
                && element.name.ns == ns!(html)
                && repeat
            {
                let source = element_attr(element, "data-htm-source");
                single_repeat_element_root(document, &node.children).map(|root| (root, source))
            } else {
                None
            };
            let item_root = repeat_root.and_then(|(root, source)| {
                let source = match source {
                    Some("upower.devices") if !previous => ItemPrototypeSource::UPowerDevices,
                    Some("item.channels")
                        if previous_pipewire_node_root
                            .is_some_and(|outer_root| outer_root != slot) =>
                    {
                        ItemPrototypeSource::PipeWireChannels
                    }
                    _ => return None,
                };
                let element = document.get_node(root)?.element_data()?;
                (element.name.local.as_str() == USE_ELEMENT).then_some((root, source))
            });
            if tag == TEMPLATE_ELEMENT || repeat {
                state.inside_template = true;
                state.pipewire_node_root = match repeat_root {
                    Some((root, Some("pipewire.nodes"))) if !previous => Some(root),
                    _ => None,
                };
            }
            if element_attr(element, BUILTIN_ATTRIBUTE) == Some("peak-monitor") {
                state.inside_peak_monitor = true;
            }
            let child_mode = match mode {
                RootContentMode::InvocationDirect => RootContentMode::InvocationNested,
                other => other,
            };
            // Project during normalization, before creating a live DOM. A
            // sibling surface must not participate in selectors or discovery.
            let slots = match (tag, &body_child) {
                ("body", Some(child)) => std::slice::from_ref(child),
                _ => node.children.as_slice(),
            };
            let children = slots
                .iter()
                .filter(|child| {
                    // Standalone metadata must not affect layout, selectors,
                    // projected children or element ordinals.
                    !(owner.schema_source() == PackageSchemaSource::StandaloneHtml
                        && (tag == "head" || element_attr(element, "data-htm-surface").is_some())
                        && document
                            .get_node(**child)
                            .and_then(|n| n.element_data())
                            .is_some_and(|el| {
                                matches!(
                                    el.name.local.as_str(),
                                    TEMPLATE_ELEMENT | "htm-resource" | "htm-state" | "htm-action"
                                ) || (el.name.local.as_str() == "link"
                                    && element_attr(el, "data-htm-alias").is_some())
                            }))
                })
                .map(|child| {
                    let mode = match item_root {
                        Some((root, source)) if root == *child => {
                            RootContentMode::ItemPrototype(source)
                        }
                        _ => child_mode,
                    };
                    normalize_root_node(document, *child, context, state, mode)
                })
                .collect::<Result<Vec<_>, _>>()?;
            state.inside_template = previous;
            state.inside_peak_monitor = previous_peak_scope;
            state.pipewire_node_root = previous_pipewire_node_root;
            Ok(ComponentTemplateNode::Element {
                name: element.name.clone(),
                attributes: if mode == RootContentMode::InvocationDirect {
                    attributes_without_slot(element)
                } else if tag == "link"
                    && owner.schema_source() == PackageSchemaSource::StandaloneHtml
                {
                    // The checked HTML relation is ASCII case-insensitive.
                    // Blitz's link loader recognizes only the lowercase token.
                    let mut attrs = element.attrs().to_vec();
                    set_template_attribute(&mut attrs, "rel", "stylesheet");
                    attrs
                } else {
                    element.attrs().to_vec()
                },
                children: children.into(),
                source_ordinal,
            })
        }
    }
}

fn single_repeat_element_root(
    document: &HtmlDocument,
    children: &[blitz_dom::NodeId],
) -> Option<blitz_dom::NodeId> {
    let mut roots = children
        .iter()
        .copied()
        .filter(|slot| !ignorable_root_repeat_node(document, *slot));
    let root = roots.next()?;
    (roots.next().is_none() && document.get_node(root)?.element_data()?.name.ns == ns!(html))
        .then_some(root)
}

fn ignorable_root_repeat_node(document: &HtmlDocument, slot: blitz_dom::NodeId) -> bool {
    match &document
        .get_node(slot)
        .expect("repeat source node exists")
        .data
    {
        NodeData::Comment { .. } => true,
        NodeData::Text(text) => text.content.trim().is_empty(),
        _ => false,
    }
}

fn ignorable_item_definition_node(node: &ComponentTemplateNode) -> bool {
    match node {
        ComponentTemplateNode::Comment { .. } => true,
        ComponentTemplateNode::Text { value, .. } => value.trim().is_empty(),
        _ => false,
    }
}

fn validate_item_prototype(
    document: &HtmlDocument,
    invocation_children: &[blitz_dom::NodeId],
    definition: &ComponentDefinition,
    owner: &PackageId,
    logical_path: &str,
) -> Result<(), PackageLoadError> {
    let reject = |reason: &str| {
        component_error(
            PackageErrorKind::ComponentRepeatNotSupported,
            owner,
            logical_path,
            format!("repeat row component `{}` {reason}", definition.key()),
        )
    };
    if invocation_children
        .iter()
        .any(|slot| !ignorable_root_repeat_node(document, *slot))
    {
        return Err(reject("cannot receive invocation children"));
    }
    if !definition.slots().is_empty() || !definition.dependencies().is_empty() {
        return Err(reject("cannot declare slots or invoke nested components"));
    }
    if !definition.resources().is_empty()
        || definition.inputs().iter().any(|input| {
            matches!(
                input.input_type(),
                ComponentInputType::ResourceReference | ComponentInputType::ActionReference
            )
        })
    {
        return Err(reject(
            "cannot declare resources or resource/action reference inputs",
        ));
    }
    let mut roots = definition
        .nodes
        .iter()
        .filter(|node| !ignorable_item_definition_node(node));
    if !matches!(
        roots.next(),
        Some(ComponentTemplateNode::Element { name, .. } | ComponentTemplateNode::InputConsumer { name, .. })
            if name.ns == ns!(html)
    ) || roots.next().is_some()
    {
        return Err(reject("must expand to one HTML element root"));
    }
    Ok(())
}

fn normalize_component_invocation_child(
    document: &HtmlDocument,
    slot: blitz_dom::NodeId,
    context: ComponentNormalizationContext<'_>,
    ordinal: &mut u32,
    count: &mut usize,
    located_slots: &mut BTreeSet<ComponentSlotName>,
) -> Result<UnresolvedInvocationChild, PackageLoadError> {
    let route = invocation_child_slot_name(document, slot, context.owner, context.logical_source)?;
    let node = normalize_component_node(
        document,
        slot,
        context,
        ordinal,
        count,
        located_slots,
        ComponentContentMode::InvocationDirect,
    )?;
    Ok(UnresolvedInvocationChild { slot: route, node })
}

fn normalize_root_invocation_child(
    document: &HtmlDocument,
    slot: blitz_dom::NodeId,
    context: RootNormalizationContext<'_>,
    state: &mut RootNormalizationState,
) -> Result<ComponentInvocationChild, PackageLoadError> {
    let RootNormalizationContext {
        logical_path,
        owner,
        ..
    } = context;
    let route = invocation_child_slot_name(document, slot, owner.id(), logical_path)?;
    let node = normalize_root_node(
        document,
        slot,
        context,
        state,
        RootContentMode::InvocationDirect,
    )?;
    Ok(ComponentInvocationChild { slot: route, node })
}

fn invocation_child_slot_name(
    document: &HtmlDocument,
    slot: blitz_dom::NodeId,
    owner: &PackageId,
    logical_source: &str,
) -> Result<ComponentSlotName, PackageLoadError> {
    let node = document
        .get_node(slot)
        .expect("invocation child remains live during normalization");
    let Some(element) = node.element_data() else {
        return Ok(ComponentSlotName::Default);
    };
    match element_attr(element, "slot") {
        Some(value) => {
            let name = ComponentSlotName::parse(value)
                .map_err(|error| error.in_package(owner.to_string()).at(logical_source))?;
            if name.is_default() {
                return Err(component_error(
                    PackageErrorKind::ComponentSlotAttributePlacement,
                    owner,
                    logical_source,
                    "default-slot content must be an unqualified direct child of `htm-use`",
                ));
            }
            Ok(name)
        }
        None => Ok(ComponentSlotName::Default),
    }
}

pub(crate) fn parse_slot_element_name(
    element: &blitz_dom::ElementData,
    owner: &PackageId,
    logical_source: &str,
    inline: bool,
) -> Result<ComponentSlotName, PackageLoadError> {
    let mut attrs = element.attrs().iter().filter(|a| {
        !(inline && a.name.local.as_str() == "data-htm-required" && a.value.is_empty())
    });
    let Some(attr) = attrs.next() else {
        return Ok(ComponentSlotName::Default);
    };
    if attrs.next().is_some() || attr.name.local.as_str() != "name" {
        return Err(component_error(
            PackageErrorKind::ComponentSlotAttributesUnsupported,
            owner,
            logical_source,
            "`slot` accepts only one `name` attribute for a named insertion point",
        ));
    }
    let name = ComponentSlotName::parse(attr.value.as_str())
        .map_err(|error| error.in_package(owner.to_string()).at(logical_source))?;
    if name.is_default() {
        return Err(component_error(
            PackageErrorKind::ComponentSlotAttributesUnsupported,
            owner,
            logical_source,
            "the default slot uses an unqualified `<slot>` insertion point",
        ));
    }
    Ok(name)
}

fn attributes_without_slot(element: &blitz_dom::ElementData) -> Vec<Attribute> {
    element
        .attrs()
        .iter()
        .filter(|attribute| attribute.name.local.as_str() != "slot")
        .cloned()
        .collect()
}

fn attributes_without_slot_and_src(element: &blitz_dom::ElementData) -> Vec<Attribute> {
    element
        .attrs()
        .iter()
        .filter(|attribute| !matches!(attribute.name.local.as_str(), "slot" | "src" | "srcset"))
        .cloned()
        .collect()
}

fn parse_component_resource_reference(
    value: &str,
    owner: &PackageId,
    logical_source: &str,
) -> Result<ComponentResourceName, PackageLoadError> {
    let Some(name) = value.strip_prefix("resource:") else {
        return Err(component_error(
            PackageErrorKind::ComponentResourceReferenceMalformed,
            owner,
            logical_source,
            "component raster image source must use `resource:<name>`",
        ));
    };
    if name.is_empty() || name.contains(['/', '?', '#', '%', ':']) || value.contains("//") {
        return Err(component_error(
            PackageErrorKind::ComponentResourceReferenceMalformed,
            owner,
            logical_source,
            "component raster reference must contain one unescaped logical resource name",
        ));
    }
    ComponentResourceName::parse(name).map_err(|_| {
        component_error(
            PackageErrorKind::ComponentResourceReferenceMalformed,
            owner,
            logical_source,
            "component raster reference contains an invalid logical resource name",
        )
    })
}

fn parse_component_input_reference(
    value: &str,
    owner: &PackageId,
    logical_source: &str,
) -> Result<ComponentInputName, PackageLoadError> {
    let Some(name) = value.strip_prefix("input:") else {
        return Err(component_error(
            PackageErrorKind::ComponentResourceReferenceAssignmentMalformed,
            owner,
            logical_source,
            "resource-reference forwarding must use `input:<name>`",
        ));
    };
    if name.is_empty() || name.contains(['/', '?', '#', '%', ':']) || value.contains("//") {
        return Err(component_error(
            PackageErrorKind::ComponentResourceReferenceAssignmentMalformed,
            owner,
            logical_source,
            "resource-reference input must contain one unescaped component input name",
        ));
    }
    ComponentInputName::parse(name).map_err(|_| {
        component_error(
            PackageErrorKind::ComponentResourceReferenceAssignmentMalformed,
            owner,
            logical_source,
            "resource-reference input contains an invalid component input name",
        )
    })
}

fn parse_surface_state_reference(
    value: &str,
    owner: &PackageId,
    logical_source: &str,
) -> Result<ComponentInputName, PackageLoadError> {
    let Some(name) = value.strip_prefix("state:") else {
        return Err(component_error(
            PackageErrorKind::ComponentStateReferenceAssignmentMalformed,
            owner,
            logical_source,
            "state-reference direct assignment must use `state:<alias>`",
        ));
    };
    if name.is_empty() || name.contains(['/', '?', '#', '%', ':']) || value.contains("//") {
        return Err(component_error(
            PackageErrorKind::ComponentStateReferenceAssignmentMalformed,
            owner,
            logical_source,
            "state-reference assignment must contain one unescaped surface alias name",
        ));
    }
    ComponentInputName::parse(name).map_err(|_| {
        component_error(
            PackageErrorKind::ComponentStateReferenceAssignmentMalformed,
            owner,
            logical_source,
            "state-reference assignment contains an invalid surface alias name",
        )
    })
}

fn validate_component_action_consumer(
    element: &blitz_dom::ElementData,
    inputs: &[ComponentInputDeclaration],
    owner: &PackageId,
    logical_source: &str,
    allow_slot_routing: bool,
) -> Result<Option<(ComponentInputName, Option<ComponentInputName>)>, PackageLoadError> {
    if element_attr(element, BUILTIN_ATTRIBUTE) != Some("action-button") {
        return Ok(None);
    }
    let error = |kind, message: String| component_error(kind, owner, logical_source, message);
    if element.name.ns != ns!(html) || element.name.local.as_str() != "button" {
        return Err(error(
            PackageErrorKind::ComponentActionReferenceConsumerMalformed,
            "component action-button requires an ordinary HTML button".into(),
        ));
    }
    validate_static_component_element(
        element,
        owner,
        logical_source,
        allow_slot_routing,
        &[BUILTIN_ATTRIBUTE, "data-htm-action", ENABLED_BIND_ATTRIBUTE],
    )?;
    let input = element_attr(element, "data-htm-action")
        .and_then(|value| value.strip_prefix("input:"))
        .and_then(|value| ComponentInputName::parse(value).ok())
        .ok_or_else(|| {
            error(
                PackageErrorKind::ComponentActionReferenceConsumerMalformed,
                "component action-button requires `data-htm-action=\"input:<name>\"`".into(),
            )
        })?;
    let declaration = inputs
        .iter()
        .find(|value| value.name() == &input)
        .ok_or_else(|| {
            error(
                PackageErrorKind::ComponentActionReferenceConsumerUnknown,
                format!("component action input `{input}` is not declared"),
            )
        })?;
    if declaration.input_type() != ComponentInputType::ActionReference {
        return Err(error(
            PackageErrorKind::ComponentActionReferenceConsumerWrongType,
            format!("input `{input}` is not action-reference typed"),
        ));
    }
    let enabled_input = element_attr(element, ENABLED_BIND_ATTRIBUTE)
        .map(|binding| {
            let name = binding
                .strip_prefix("input.")
                .and_then(|name| ComponentInputName::parse(name).ok())
                .ok_or_else(|| {
                    error(
                        PackageErrorKind::ComponentStateReferenceConsumerMalformed,
                        "component action enabled binding requires `input.<name>`".into(),
                    )
                })?;
            let declaration = inputs
                .iter()
                .find(|value| value.name() == &name)
                .ok_or_else(|| {
                    error(
                        PackageErrorKind::ComponentStateReferenceConsumerUnknown,
                        format!("enabled state input `{name}` is not declared"),
                    )
                })?;
            if declaration.input_type() != ComponentInputType::StateReference
                || declaration.state_value_type() != Some(ComponentStateValueType::Boolean)
            {
                return Err(error(
                    PackageErrorKind::ComponentStateReferenceConsumerWrongType,
                    format!("enabled input `{name}` requires a Boolean state-reference"),
                ));
            }
            Ok(name)
        })
        .transpose()?;
    Ok(Some((input, enabled_input)))
}

fn validate_component_input_consumer(
    element: &blitz_dom::ElementData,
    children: &[UnresolvedTemplateNode],
    inputs: &[ComponentInputDeclaration],
    owner: &PackageId,
    logical_source: &str,
    allow_slot_routing: bool,
) -> Result<
    Option<(
        ComponentInputConsumerKind,
        ComponentInputName,
        StateValueFormat,
    )>,
    PackageLoadError,
> {
    let state_kind =
        element_attr(element, BUILTIN_ATTRIBUTE).and_then(|kind_name| match kind_name {
            "state-text" => Some((
                ComponentInputConsumerKind::StateText,
                &["span", "p", "output"][..],
            )),
            "state-token" => Some((
                ComponentInputConsumerKind::StateToken,
                &["div", "span", "section"][..],
            )),
            "state-value" => Some((ComponentInputConsumerKind::StateValue, &["data"][..])),
            _ => None,
        });
    let enabled_binding = element_attr(element, ENABLED_BIND_ATTRIBUTE)
        .filter(|binding| binding.starts_with("input."));
    let (kind, allowed_tags, binding, kind_name) = match (state_kind, enabled_binding) {
        (Some((kind, allowed_tags)), None) => {
            let Some(binding) = element_attr(element, BIND_ATTRIBUTE)
                .filter(|binding| binding.starts_with("input."))
            else {
                return Ok(None);
            };
            (kind, allowed_tags, binding, kind.as_str())
        }
        (None, Some(binding)) if element_attr(element, BUILTIN_ATTRIBUTE).is_none() => (
            ComponentInputConsumerKind::BooleanEnabled,
            &["button"][..],
            binding,
            "boolean-enabled",
        ),
        (None, None) => return Ok(None),
        _ => {
            return Err(component_error(
                PackageErrorKind::ComponentStateReferenceConsumerMalformed,
                owner,
                logical_source,
                "a component state consumer must use exactly one input binding",
            ));
        }
    };
    let tag = element.name.local.as_str();
    if !allowed_tags.contains(&tag) {
        return Err(component_error(
            PackageErrorKind::ComponentInputConsumerTypeMismatch,
            owner,
            logical_source,
            format!("`{kind_name}` cannot use component element `<{tag}>`"),
        ));
    }
    if kind != ComponentInputConsumerKind::BooleanEnabled
        && children.iter().any(|node| {
            !matches!(
                node,
                UnresolvedTemplateNode::Text { .. } | UnresolvedTemplateNode::Comment { .. }
            )
        })
    {
        return Err(component_error(
            PackageErrorKind::ComponentInputConsumerTypeMismatch,
            owner,
            logical_source,
            format!("`{kind_name}` content must not contain child elements"),
        ));
    }
    for attribute in element.attrs() {
        let name = attribute.name.local.as_str();
        let allowed = match kind {
            ComponentInputConsumerKind::StateValue => {
                matches!(name, BUILTIN_ATTRIBUTE | BIND_ATTRIBUTE | FORMAT_ATTRIBUTE)
            }
            ComponentInputConsumerKind::StateText | ComponentInputConsumerKind::StateToken => {
                matches!(name, BUILTIN_ATTRIBUTE | BIND_ATTRIBUTE)
            }
            ComponentInputConsumerKind::BooleanEnabled => name == ENABLED_BIND_ATTRIBUTE,
        };
        if name.starts_with("data-htm-") && !allowed {
            return Err(component_error(
                PackageErrorKind::ComponentStateActionNotSupported,
                owner,
                logical_source,
                format!("unsupported component input consumer attribute `{name}`"),
            ));
        }
        if (name == "slot" && !allow_slot_routing)
            || matches!(
                name,
                "id" | "for"
                    | "value"
                    | "aria-labelledby"
                    | "aria-describedby"
                    | "aria-controls"
                    | "aria-owns"
                    | "aria-activedescendant"
                    | "list"
                    | "form"
                    | "headers"
            )
            || (name == "href" && attribute.value.starts_with('#'))
        {
            return Err(component_error(
                PackageErrorKind::ComponentFeatureNotSupported,
                owner,
                logical_source,
                format!("component-local attribute `{name}` is not supported"),
            ));
        }
        if matches!(
            name,
            "src"
                | "srcset"
                | "href"
                | "xlink:href"
                | "poster"
                | "data"
                | "background"
                | "action"
                | "formaction"
        ) {
            return Err(component_error(
                PackageErrorKind::ComponentResourceNotSupported,
                owner,
                logical_source,
                format!("component resource attribute `{name}` is not supported"),
            ));
        }
        if name == "style" {
            let lowercase = attribute.value.to_ascii_lowercase();
            if lowercase.contains("url")
                || lowercase.contains("@import")
                || attribute.value.contains('\\')
                || crate::stylesheet::component_inline_style_is_forbidden(&attribute.value)
            {
                return Err(component_error(
                    PackageErrorKind::ComponentResourceNotSupported,
                    owner,
                    logical_source,
                    "component inline style must not load external resources",
                ));
            }
        }
    }
    let input_name = binding
        .strip_prefix("input.")
        .expect("component input binding prefix was checked");
    let input = ComponentInputName::parse(input_name)
        .map_err(|error| error.in_package(owner.to_string()).at(logical_source))?;
    let declaration = inputs
        .iter()
        .find(|declaration| declaration.name() == &input)
        .ok_or_else(|| {
            component_error(
                PackageErrorKind::ComponentInputNamespaceUnknown,
                owner,
                logical_source,
                format!("component input `{input}` is not declared"),
            )
        })?;
    if declaration.input_type() == ComponentInputType::StateReference {
        let expected = kind.state_input_type();
        if declaration.state_value_type() != Some(expected) {
            return Err(component_error(
                PackageErrorKind::ComponentStateReferenceConsumerWrongType,
                owner,
                logical_source,
                format!(
                    "`{kind_name}` needs a `{}` state-reference, but input `{input}` declares `{}`",
                    expected.as_str(),
                    declaration
                        .state_value_type()
                        .map_or("missing", ComponentStateValueType::as_str),
                ),
            ));
        }
    } else {
        let compatible = match kind {
            ComponentInputConsumerKind::StateText => declaration.input_type().is_literal(),
            ComponentInputConsumerKind::StateToken => matches!(
                declaration.input_type(),
                ComponentInputType::Token | ComponentInputType::Boolean
            ),
            ComponentInputConsumerKind::StateValue => {
                declaration.input_type() == ComponentInputType::Number
            }
            ComponentInputConsumerKind::BooleanEnabled => false,
        };
        if !compatible {
            return Err(component_error(
                PackageErrorKind::ComponentInputConsumerTypeMismatch,
                owner,
                logical_source,
                format!(
                    "`{kind_name}` cannot consume component input `{input}` of type `{}`",
                    declaration.input_type().as_str()
                ),
            ));
        }
    }
    let value_format = match element_attr(element, FORMAT_ATTRIBUTE) {
        None | Some("raw") => StateValueFormat::Raw,
        Some("percent")
            if kind == ComponentInputConsumerKind::StateValue
                && declaration.input_type() == ComponentInputType::StateReference =>
        {
            // Only the prepared invocation knows the source behind a forwarded input.
            StateValueFormat::Percent
        }
        Some(value) => {
            return Err(component_error(
                PackageErrorKind::ComponentInputConsumerTypeMismatch,
                owner,
                logical_source,
                format!("unsupported format `{value}` for component input `{input}`"),
            ));
        }
    };
    Ok(Some((kind, input, value_format)))
}

fn validate_static_component_element(
    element: &blitz_dom::ElementData,
    owner: &PackageId,
    logical_source: &str,
    allow_slot_routing: bool,
    allowed_attributes: &[&str],
) -> Result<(), PackageLoadError> {
    let tag = element.name.local.as_str();
    if matches!(
        tag,
        "script"
            | "style"
            | "link"
            | "image"
            | "iframe"
            | "object"
            | "embed"
            | "audio"
            | "video"
            | "source"
            | "track"
            | "canvas"
    ) {
        let kind = if matches!(tag, "style" | "link") {
            PackageErrorKind::ComponentResourceNotSupported
        } else if tag == "script" {
            PackageErrorKind::ComponentFeatureNotSupported
        } else {
            PackageErrorKind::ComponentResourceNotSupported
        };
        return Err(component_error(
            kind,
            owner,
            logical_source,
            format!("component element `<{tag}>` is not supported in the static profile"),
        ));
    }
    if tag == "slot" {
        return Err(component_error(
            PackageErrorKind::ComponentFeatureNotSupported,
            owner,
            logical_source,
            "component slots are not supported",
        ));
    }
    for attribute in element.attrs() {
        let name = attribute.name.local.as_str();
        let value = attribute.value.as_str();
        if name == "slot" && !allow_slot_routing {
            return Err(component_error(
                PackageErrorKind::ComponentSlotAttributePlacement,
                owner,
                logical_source,
                "caller `slot` routing is accepted only on a direct child of `htm-use`",
            ));
        }
        if name == "id"
            || name == "for"
            || matches!(
                name,
                "aria-labelledby"
                    | "aria-describedby"
                    | "aria-controls"
                    | "aria-owns"
                    | "aria-activedescendant"
                    | "list"
                    | "form"
                    | "headers"
            )
            || (name == "href" && value.starts_with('#'))
        {
            return Err(component_error(
                PackageErrorKind::ComponentFeatureNotSupported,
                owner,
                logical_source,
                format!("component-local reference attribute `{name}` is not supported"),
            ));
        }
        if name.starts_with("data-htm-") {
            if allowed_attributes.contains(&name) {
                continue;
            }
            let kind = if name == BUILTIN_ATTRIBUTE
                || name.contains("bind")
                || name.contains("action")
                || name.contains("state")
                || name.contains("source")
            {
                PackageErrorKind::ComponentStateActionNotSupported
            } else {
                PackageErrorKind::ComponentFeatureNotSupported
            };
            return Err(component_error(
                kind,
                owner,
                logical_source,
                format!("component runtime attribute `{name}` is not supported"),
            ));
        }
        if matches!(
            name,
            "src"
                | "srcset"
                | "href"
                | "xlink:href"
                | "poster"
                | "data"
                | "background"
                | "action"
                | "formaction"
        ) && !(tag == "img"
            && name == "src"
            && (allowed_attributes.contains(&"src")
                || value.starts_with("resource:")
                || value.starts_with("input:")))
        {
            return Err(component_error(
                PackageErrorKind::ComponentResourceNotSupported,
                owner,
                logical_source,
                format!("component resource attribute `{name}` is not supported"),
            ));
        }
        if name == "style" {
            let lowercase = value.to_ascii_lowercase();
            if lowercase.contains("url")
                || lowercase.contains("@import")
                || value.contains('\\')
                || crate::stylesheet::component_inline_style_is_forbidden(value)
            {
                return Err(component_error(
                    PackageErrorKind::ComponentResourceNotSupported,
                    owner,
                    logical_source,
                    "component inline style must not load external resources",
                ));
            }
        }
        if name.starts_with("input.") {
            return Err(component_error(
                PackageErrorKind::ComponentFeatureNotSupported,
                owner,
                logical_source,
                "component input placeholder attributes are not supported",
            ));
        }
    }
    Ok(())
}

fn validate_use_element(
    element: &blitz_dom::ElementData,
    owner: &PackageId,
    logical_source: &str,
    allow_slot_routing: bool,
) -> Result<Vec<(ComponentInputName, String)>, PackageLoadError> {
    if element_attr(element, "component").is_none() {
        return Err(component_error(
            PackageErrorKind::ComponentInvocationAttributes,
            owner,
            logical_source,
            "`htm-use` requires one `component` attribute",
        ));
    }
    if element_attr(element, "component").is_some_and(str::is_empty) {
        return Err(component_error(
            PackageErrorKind::InvalidComponentReference,
            owner,
            logical_source,
            "`htm-use` component reference must not be empty",
        ));
    }
    let supplied_count = element
        .attrs()
        .iter()
        .filter(|attribute| {
            let name = attribute.name.local.as_str();
            name != "component" && !(allow_slot_routing && name == "slot")
        })
        .count();
    if supplied_count > MAX_COMPONENT_INPUT_ATTRIBUTES {
        return Err(component_error(
            PackageErrorKind::ComponentInputCountLimit,
            owner,
            logical_source,
            format!(
                "`htm-use` supplies {supplied_count} inputs; limit is {MAX_COMPONENT_INPUT_ATTRIBUTES}"
            ),
        ));
    }
    let mut supplied = Vec::with_capacity(supplied_count);
    let mut supplied_names = BTreeSet::new();
    let mut literal_bytes = 0usize;
    for attribute in element.attrs() {
        let attribute_name = attribute.name.local.as_str();
        if attribute_name == "component" || (allow_slot_routing && attribute_name == "slot") {
            continue;
        }
        let Some(suffix) = attribute_name.strip_prefix("input-") else {
            return Err(component_error(
                PackageErrorKind::ComponentInvocationAttributes,
                owner,
                logical_source,
                format!("unsupported `htm-use` attribute `{attribute_name}`"),
            ));
        };
        let input = ComponentInputName::parse(suffix)
            .map_err(|error| error.in_package(owner.to_string()).at(logical_source))?;
        if !supplied_names.insert(input.clone()) {
            return Err(component_error(
                PackageErrorKind::ComponentInputDuplicate,
                owner,
                logical_source,
                format!("`htm-use` repeats input `{input}`"),
            ));
        }
        literal_bytes = literal_bytes
            .checked_add(attribute.value.len())
            .ok_or_else(|| {
                component_error(
                    PackageErrorKind::ComponentInputLiteralByteLimit,
                    owner,
                    logical_source,
                    "component input literal byte count overflowed",
                )
            })?;
        if literal_bytes > MAX_COMPONENT_INPUT_LITERAL_BYTES {
            return Err(component_error(
                PackageErrorKind::ComponentInputLiteralByteLimit,
                owner,
                logical_source,
                format!(
                    "`htm-use` literal inputs exceed {MAX_COMPONENT_INPUT_LITERAL_BYTES} UTF-8 bytes"
                ),
            ));
        }
        supplied.push((input, attribute.value.to_string()));
    }
    Ok(supplied)
}

fn retain_assignable_nodes<T>(nodes: Vec<T>) -> Vec<T>
where
    T: AssignableComponentNode,
{
    nodes
        .into_iter()
        .filter(AssignableComponentNode::is_assignable)
        .collect()
}

trait AssignableComponentNode {
    fn is_assignable(&self) -> bool;
}

impl AssignableComponentNode for UnresolvedTemplateNode {
    fn is_assignable(&self) -> bool {
        match self {
            Self::Text { value, .. } => !value.chars().all(char::is_whitespace),
            Self::Comment { .. } => false,
            _ => true,
        }
    }
}

impl AssignableComponentNode for ComponentTemplateNode {
    fn is_assignable(&self) -> bool {
        match self {
            Self::Text { value, .. } => !value.chars().all(char::is_whitespace),
            Self::Comment { .. } => false,
            _ => true,
        }
    }
}

fn locate_unresolved_slot(
    nodes: &[UnresolvedTemplateNode],
    declaration: &ComponentSlotDeclaration,
) -> Option<ComponentSlotDefinition> {
    for node in nodes {
        match node {
            UnresolvedTemplateNode::Slot {
                name,
                fallback,
                source_ordinal,
            } if name == declaration.name() => {
                let mut version = String::from("component-slot-fallback-v3;");
                let mut encoder = ComponentSemanticEncoder::new(&mut version);
                encoder.field(name.as_str());
                serialize_unresolved_nodes(fallback, &mut encoder);
                return Some(ComponentSlotDefinition {
                    declaration: declaration.clone(),
                    source_ordinal: *source_ordinal,
                    fallback_node_count: fallback.len(),
                    fallback_version: version.into(),
                });
            }
            UnresolvedTemplateNode::Slot { .. } => {}
            UnresolvedTemplateNode::Element { children, .. }
            | UnresolvedTemplateNode::InputConsumer { children, .. }
            | UnresolvedTemplateNode::ActionConsumer { children, .. } => {
                if let Some(found) = locate_unresolved_slot(children, declaration) {
                    return Some(found);
                }
            }
            // Invocation children are caller-owned and cannot define the callee slot.
            UnresolvedTemplateNode::Use { .. } => {}
            UnresolvedTemplateNode::Text { .. } | UnresolvedTemplateNode::Comment { .. } => {}
            UnresolvedTemplateNode::ResourceImage { .. }
            | UnresolvedTemplateNode::InputResourceImage { .. } => {}
        }
    }
    None
}

/// One length-framed encoder for component content and input signatures. Every
/// field is UTF-8 byte-counted, and lists carry their element count. Authored
/// delimiters can therefore never be mistaken for a structural boundary.
struct ComponentSemanticEncoder<'a> {
    output: ComponentSemanticOutput<'a>,
}

enum ComponentSemanticOutput<'a> {
    Flat(&'a mut String),
    Shared(&'a mut SemanticVersionBuilder),
}

impl<'a> ComponentSemanticEncoder<'a> {
    fn new(output: &'a mut String) -> Self {
        Self {
            output: ComponentSemanticOutput::Flat(output),
        }
    }

    fn shared(output: &'a mut SemanticVersionBuilder) -> Self {
        Self {
            output: ComponentSemanticOutput::Shared(output),
        }
    }

    fn field(&mut self, value: &str) {
        match &mut self.output {
            ComponentSemanticOutput::Flat(output) => {
                output.push_str(&value.len().to_string());
                output.push(':');
                output.push_str(value);
            }
            ComponentSemanticOutput::Shared(output) => output.field(value),
        }
    }

    fn literal(&mut self, value: &Arc<ComponentInputValue>) {
        match &mut self.output {
            ComponentSemanticOutput::Flat(_) => self.field(&value.canonical_value()),
            ComponentSemanticOutput::Shared(output) => output.value(value),
        }
    }

    fn version(&mut self, value: &SharedSemanticVersion) {
        match &mut self.output {
            ComponentSemanticOutput::Flat(_) => self.field(value.as_str()),
            ComponentSemanticOutput::Shared(output) => output.version(value),
        }
    }

    fn shared_string(&mut self, value: &Arc<str>) {
        match &mut self.output {
            ComponentSemanticOutput::Flat(_) => self.field(value),
            ComponentSemanticOutput::Shared(output) => output.shared_string(value),
        }
    }

    fn count(&mut self, count: usize) {
        self.field(&count.to_string());
    }

    fn qualified_name(&mut self, name: &QualName) {
        self.field(name.ns.as_ref());
        self.field(name.local.as_str());
        self.field(name.prefix.as_ref().map_or("", |prefix| prefix.as_ref()));
    }

    fn attributes(&mut self, attributes: &[Attribute]) {
        let mut attributes: Vec<_> = attributes.iter().collect();
        attributes.sort_by(|left, right| {
            (
                &left.name.ns,
                &left.name.local,
                &left.name.prefix,
                &left.value,
            )
                .cmp(&(
                    &right.name.ns,
                    &right.name.local,
                    &right.name.prefix,
                    &right.value,
                ))
        });
        self.count(attributes.len());
        for attribute in attributes {
            self.qualified_name(&attribute.name);
            self.field(attribute.value.as_str());
        }
    }

    fn consumer(
        &mut self,
        name: &QualName,
        attributes: &[Attribute],
        kind: ComponentInputConsumerKind,
        input: &ComponentInputName,
        format: StateValueFormat,
    ) {
        self.field("consumer");
        self.qualified_name(name);
        self.attributes(attributes);
        self.field(kind.as_str());
        self.field(input.as_str());
        self.field(format.as_str());
    }

    fn input_signature(&mut self, declaration: &ComponentInputDeclaration) {
        self.field(declaration.name().as_str());
        self.field(declaration.input_type().as_str());
        self.field(if declaration.required() {
            "required"
        } else {
            "defaulted"
        });
        match declaration.resource_types() {
            Some(kinds) => {
                self.field("resource-kinds");
                self.field(&kinds.canonical_string());
            }
            None => self.field("no-resource-kinds"),
        }
        match declaration.state_value_type() {
            Some(value_type) => {
                self.field("state-value-type");
                self.field(value_type.as_str());
            }
            None => self.field("no-state-value-type"),
        }
        // The resolved value, not the declaration's unused default or the
        // supplied/defaulted provenance, determines value semantics.
    }
}

fn serialize_unresolved_nodes(
    nodes: &[UnresolvedTemplateNode],
    encoder: &mut ComponentSemanticEncoder<'_>,
) {
    encoder.count(
        nodes
            .iter()
            .filter(|node| !matches!(node, UnresolvedTemplateNode::Comment { .. }))
            .count(),
    );
    for node in nodes {
        match node {
            UnresolvedTemplateNode::Element {
                name,
                attributes,
                children,
                ..
            } => {
                encoder.field("element");
                encoder.qualified_name(name);
                encoder.attributes(attributes);
                serialize_unresolved_nodes(children, encoder);
            }
            UnresolvedTemplateNode::ResourceImage {
                name, attributes, ..
            } => {
                encoder.field("resource-image");
                encoder.field(name.as_str());
                encoder.attributes(attributes);
            }
            UnresolvedTemplateNode::InputResourceImage {
                input, attributes, ..
            } => {
                encoder.field("input-resource-image");
                encoder.field(input.as_str());
                encoder.attributes(attributes);
            }
            UnresolvedTemplateNode::Text { value, .. } => {
                encoder.field("text");
                encoder.field(value);
            }
            UnresolvedTemplateNode::Comment { .. } => {}
            UnresolvedTemplateNode::Use {
                reference,
                supplied_inputs,
                children,
                ..
            } => {
                encoder.field("unresolved-use");
                encoder.field(&reference.deterministic_string());
                let mut supplied: Vec<_> = supplied_inputs.iter().collect();
                supplied.sort_by(|left, right| left.0.cmp(&right.0));
                encoder.count(supplied.len());
                for (name, value) in supplied {
                    encoder.field(name.as_str());
                    encoder.field(value);
                }
                encoder.count(children.len());
                for child in children {
                    encoder.field(child.slot.as_str());
                    serialize_unresolved_nodes(std::slice::from_ref(&child.node), encoder);
                }
            }
            UnresolvedTemplateNode::Slot { name, fallback, .. } => {
                encoder.field("slot");
                encoder.field(name.as_str());
                serialize_unresolved_nodes(fallback, encoder);
            }
            UnresolvedTemplateNode::InputConsumer {
                name,
                attributes,
                consumer_kind,
                input,
                value_format,
                children,
                ..
            } => {
                encoder.consumer(name, attributes, *consumer_kind, input, *value_format);
                serialize_unresolved_nodes(children, encoder);
            }
            UnresolvedTemplateNode::ActionConsumer {
                name,
                attributes,
                children,
                input,
                enabled_input,
                ..
            } => {
                encoder.field("action-consumer");
                encoder.qualified_name(name);
                encoder.attributes(attributes);
                encoder.field(input.as_str());
                encoder.field(
                    enabled_input
                        .as_ref()
                        .map(ComponentInputName::as_str)
                        .unwrap_or(""),
                );
                serialize_unresolved_nodes(children, encoder);
            }
        }
    }
}

fn build_projection_plans(
    slots: &[ComponentSlotDefinition],
    children: Vec<ComponentInvocationChild>,
    owner: &PackageId,
    component: &ComponentName,
    logical_source: &str,
) -> Result<Vec<ComponentProjectionPlan>, PackageLoadError> {
    let declarations: BTreeMap<_, _> = slots
        .iter()
        .map(|slot| (slot.declaration().name().clone(), slot))
        .collect();
    let mut assignments: BTreeMap<ComponentSlotName, Vec<ComponentTemplateNode>> = BTreeMap::new();
    for child in children {
        if !child.node.is_assignable() {
            continue;
        }
        if !declarations.contains_key(&child.slot) {
            return Err(component_error(
                if child.slot.is_default() {
                    PackageErrorKind::ComponentInvocationContentWithoutSlot
                } else {
                    PackageErrorKind::ComponentSlotAssignmentUnknown
                },
                owner,
                logical_source,
                format!(
                    "component `{component}` does not declare slot `{}`",
                    child.slot
                ),
            ));
        }
        assignments.entry(child.slot).or_default().push(child.node);
    }
    let mut plans = Vec::with_capacity(slots.len());
    for slot in slots {
        let assigned = assignments
            .remove(slot.declaration().name())
            .unwrap_or_default();
        if slot.declaration.required() && assigned.is_empty() {
            return Err(component_error(
                PackageErrorKind::ComponentRequiredSlotContentMissing,
                owner,
                logical_source,
                format!(
                    "component `{component}` requires content for slot `{}`",
                    slot.declaration().name()
                ),
            ));
        }
        let outcome = if !assigned.is_empty() {
            ComponentSlotProjectionOutcome::Assigned
        } else if slot.fallback_node_count > 0 {
            ComponentSlotProjectionOutcome::Fallback
        } else {
            ComponentSlotProjectionOutcome::EmptyOptional
        };
        let version = component_projection_version(outcome, &assigned, slot).map_err(|error| {
            component_error(
                error.kind(),
                owner,
                logical_source,
                format!(
                    "component `{component}` slot `{}`: {error}",
                    slot.declaration().name()
                ),
            )
        })?;
        plans.push(ComponentProjectionPlan {
            name: slot.declaration().name().clone(),
            outcome,
            assigned: assigned.into(),
            version,
        });
    }
    debug_assert!(assignments.is_empty());
    Ok(plans)
}

fn component_projection_version(
    outcome: ComponentSlotProjectionOutcome,
    assigned: &[ComponentTemplateNode],
    slot: &ComponentSlotDefinition,
) -> Result<ComponentSlotProjectionVersion, PackageLoadError> {
    let mut value = SemanticVersionBuilder::new("component-slot-projection-v3;");
    let mut encoder = ComponentSemanticEncoder::shared(&mut value);
    encoder.field(slot.declaration().name().as_str());
    encoder.field(outcome.as_str());
    match outcome {
        ComponentSlotProjectionOutcome::Assigned => {
            serialize_component_nodes(assigned, &mut encoder)
        }
        ComponentSlotProjectionOutcome::Fallback => encoder.shared_string(&slot.fallback_version),
        ComponentSlotProjectionOutcome::EmptyOptional => {}
    }
    Ok(ComponentSlotProjectionVersion(value.finish()?))
}

fn serialize_component_nodes(
    nodes: &[ComponentTemplateNode],
    encoder: &mut ComponentSemanticEncoder<'_>,
) {
    encoder.count(
        nodes
            .iter()
            .filter(|node| !matches!(node, ComponentTemplateNode::Comment { .. }))
            .count(),
    );
    for node in nodes {
        match node {
            ComponentTemplateNode::Element {
                name,
                attributes,
                children,
                ..
            } => {
                encoder.field("element");
                encoder.qualified_name(name);
                encoder.attributes(attributes);
                serialize_component_nodes(children, encoder);
            }
            ComponentTemplateNode::ResourceImage {
                name, attributes, ..
            } => {
                encoder.field("resource-image");
                encoder.field(name.as_str());
                encoder.attributes(attributes);
            }
            ComponentTemplateNode::InputResourceImage {
                input, attributes, ..
            } => {
                encoder.field("input-resource-image");
                encoder.field(input.as_str());
                encoder.attributes(attributes);
            }
            ComponentTemplateNode::Text { value, .. } => {
                encoder.field("text");
                encoder.field(value);
            }
            ComponentTemplateNode::Comment { .. } => {}
            ComponentTemplateNode::Host {
                target,
                inputs,
                projections,
                item_prototype,
                ..
            } => {
                encoder.field(if *item_prototype {
                    "resolved-repeat-item-host"
                } else {
                    "resolved-host"
                });
                encoder.field(&target.deterministic_string());
                encoder.version(&inputs.version().0);
                encoder.count(projections.len());
                for projection in projections.iter() {
                    encoder.field(projection.name.as_str());
                    encoder.field(projection.outcome.as_str());
                    encoder.version(&projection.version.0);
                }
            }
            ComponentTemplateNode::Slot { name, fallback, .. } => {
                encoder.field("slot");
                encoder.field(name.as_str());
                serialize_component_nodes(fallback, encoder);
            }
            ComponentTemplateNode::InputConsumer {
                name,
                attributes,
                consumer_kind,
                input,
                value_format,
                children,
                ..
            } => {
                encoder.consumer(name, attributes, *consumer_kind, input, *value_format);
                serialize_component_nodes(children, encoder);
            }
            ComponentTemplateNode::ActionConsumer {
                name,
                attributes,
                children,
                input,
                enabled_input,
                ..
            } => {
                encoder.field("action-consumer");
                encoder.qualified_name(name);
                encoder.attributes(attributes);
                encoder.field(input.as_str());
                encoder.field(
                    enabled_input
                        .as_ref()
                        .map(ComponentInputName::as_str)
                        .unwrap_or(""),
                );
                serialize_component_nodes(children, encoder);
            }
        }
    }
}

#[cfg(test)]
#[path = "component/semantic_tests.rs"]
mod semantic_version_tests;

#[cfg(test)]
#[path = "component/sharing_tests.rs"]
mod sharing_tests;

struct ComponentResolutionContext<'a> {
    packages: &'a BTreeMap<PackageId, Arc<ResolvedPackage>>,
    available: &'a BTreeSet<ComponentDefinitionKey>,
    input_declarations: &'a BTreeMap<ComponentDefinitionKey, Arc<[ComponentInputDeclaration]>>,
    resource_declarations:
        &'a BTreeMap<ComponentDefinitionKey, Arc<[ComponentResourceDeclaration]>>,
    slot_definitions: &'a BTreeMap<ComponentDefinitionKey, Arc<[ComponentSlotDefinition]>>,
    dependencies: &'a mut Vec<ComponentDefinitionKey>,
    dependency_set: &'a mut BTreeSet<ComponentDefinitionKey>,
    references: &'a mut Vec<(ComponentReference, ComponentDefinitionKey)>,
}

fn resolve_nodes(
    nodes: Vec<UnresolvedTemplateNode>,
    owner: &ComponentDefinitionKey,
    context: &mut ComponentResolutionContext<'_>,
) -> Result<Vec<ComponentTemplateNode>, PackageLoadError> {
    nodes
        .into_iter()
        .map(|node| match node {
            UnresolvedTemplateNode::Text {
                value,
                source_ordinal,
            } => Ok(ComponentTemplateNode::Text {
                value,
                source_ordinal,
            }),
            UnresolvedTemplateNode::Comment { source_ordinal } => {
                Ok(ComponentTemplateNode::Comment { source_ordinal })
            }
            UnresolvedTemplateNode::Element {
                name,
                attributes,
                children,
                source_ordinal,
            } => Ok(ComponentTemplateNode::Element {
                name,
                attributes,
                children: resolve_nodes(children, owner, context)?.into(),
                source_ordinal,
            }),
            UnresolvedTemplateNode::ResourceImage {
                name,
                attributes,
                source_ordinal,
            } => Ok(ComponentTemplateNode::ResourceImage {
                name,
                attributes,
                source_ordinal,
            }),
            UnresolvedTemplateNode::InputResourceImage {
                input,
                attributes,
                source_ordinal,
            } => Ok(ComponentTemplateNode::InputResourceImage {
                input,
                attributes,
                source_ordinal,
            }),
            UnresolvedTemplateNode::Use {
                reference,
                supplied_inputs,
                children,
                source_ordinal,
                site,
            } => {
                let annotate = |error| match &site {
                    Some(site) => site.annotate(&reference.to_string(), error),
                    None => error,
                };
                let package = context.packages.get(owner.package_id()).ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentExportUnknown,
                        format!("component owner package `{}` is absent", owner.package_id()),
                    )
                })?;
                let target = resolve_reference_key(package, &reference).map_err(annotate)?;
                if !context.available.contains(&target) {
                    return Err(annotate(
                        PackageLoadError::new(
                            PackageErrorKind::ComponentExportUnknown,
                            format!(
                                "component reference `{reference}` resolves to missing `{target}`"
                            ),
                        )
                        .in_package(owner.package_id().to_string()),
                    ));
                }
                let declarations = context.input_declarations.get(&target).ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentExportUnknown,
                        format!("component input declarations for `{target}` are absent"),
                    )
                })?;
                if package.schema_source() == PackageSchemaSource::StandaloneHtml {
                    validate_widget_inputs(&target, declarations).map_err(annotate)?;
                }
                let inputs = resolve_component_input_bindings(
                    declarations,
                    supplied_inputs,
                    owner.package_id(),
                    &target.name,
                    "component template",
                    Some(owner),
                    None,
                    if package.schema_source() == PackageSchemaSource::StandaloneHtml {
                        // Inline img paths have private generated names. Only
                        // a received input may be delegated by this widget.
                        &[]
                    } else {
                        context
                            .resource_declarations
                            .get(owner)
                            .map(Arc::as_ref)
                            .unwrap_or(&[])
                    },
                    context
                        .input_declarations
                        .get(owner)
                        .map(Arc::as_ref)
                        .unwrap_or(&[]),
                    &[],
                    &[],
                    None,
                )
                .map_err(annotate)?;
                let children = children
                    .into_iter()
                    .map(|child| {
                        let mut nodes = resolve_nodes(vec![child.node], owner, context)?;
                        Ok(ComponentInvocationChild {
                            slot: child.slot,
                            node: nodes
                                .pop()
                                .expect("one unresolved invocation child resolves to one node"),
                        })
                    })
                    .collect::<Result<Vec<_>, PackageLoadError>>()?;
                let projections = build_projection_plans(
                    context
                        .slot_definitions
                        .get(&target)
                        .map(Arc::as_ref)
                        .unwrap_or(&[]),
                    children,
                    owner.package_id(),
                    &target.name,
                    "component template",
                )
                .map_err(annotate)?;
                if context.dependency_set.insert(target.clone()) {
                    context.dependencies.push(target.clone());
                }
                context.references.push((reference.clone(), target.clone()));
                Ok(ComponentTemplateNode::Host {
                    reference,
                    target,
                    inputs,
                    projections: projections.into(),
                    item_prototype: false,
                    source_ordinal,
                })
            }
            UnresolvedTemplateNode::Slot {
                name,
                fallback,
                source_ordinal,
            } => Ok(ComponentTemplateNode::Slot {
                name,
                fallback: resolve_nodes(fallback, owner, context)?.into(),
                source_ordinal,
            }),
            UnresolvedTemplateNode::ActionConsumer {
                name,
                attributes,
                children,
                input,
                enabled_input,
                source_ordinal,
            } => Ok(ComponentTemplateNode::ActionConsumer {
                name,
                attributes,
                children: resolve_nodes(children, owner, context)?.into(),
                input,
                enabled_input,
                source_ordinal,
            }),
            UnresolvedTemplateNode::InputConsumer {
                name,
                attributes,
                children,
                consumer_kind,
                input,
                value_format,
                source_ordinal,
            } => Ok(ComponentTemplateNode::InputConsumer {
                name,
                attributes,
                children: resolve_nodes(children, owner, context)?.into(),
                consumer_kind,
                input,
                value_format,
                source_ordinal,
            }),
        })
        .collect()
}

/// Check the declared inputs of every imported widget reached by standalone
/// HTML, including unused inputs. This does not restrict the v2 package itself.
pub(crate) fn validate_widget_inputs(
    target: &ComponentDefinitionKey,
    declarations: &[ComponentInputDeclaration],
) -> Result<(), PackageLoadError> {
    for input in declarations {
        let unsupported = match input.input_type() {
            ty if ty.is_literal() => continue,
            ComponentInputType::ResourceReference | ComponentInputType::ActionReference => continue,
            ComponentInputType::StateReference
                if input
                    .state_value_type()
                    .is_some_and(|ty| ComponentStateValueType::PASSIVE.contains(&ty)) =>
            {
                continue;
            }
            ComponentInputType::StateReference => "boolean state-reference",
            ty => ty.as_str(),
        };
        return Err(PackageLoadError::new(
            PackageErrorKind::ComponentFeatureNotSupported,
            format!(
                "standalone widgets cannot use the {unsupported} input `{}` of `{target}`. Choose another export or use a manifest",
                input.name()
            ),
        ).in_package(target.package_id().to_string()));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn resolve_component_input_bindings(
    declarations: &[ComponentInputDeclaration],
    supplied: Vec<(ComponentInputName, String)>,
    owner: &PackageId,
    component: &ComponentName,
    logical_source: &str,
    caller_definition: Option<&ComponentDefinitionKey>,
    caller_surface: Option<&SurfaceResourceOwner>,
    caller_resources: &[ComponentResourceDeclaration],
    caller_inputs: &[ComponentInputDeclaration],
    caller_state_references: &[Arc<SurfaceStateReferenceAuthorization>],
    caller_action_references: &[Arc<SurfaceActionReferenceAuthorization>],
    caller_item_source: Option<ItemPrototypeSource>,
) -> Result<ComponentInputBindings, PackageLoadError> {
    let all_defaults = supplied.is_empty()
        && declarations.iter().all(|declaration| {
            declaration.default().is_some()
                && !matches!(
                    declaration.input_type(),
                    ComponentInputType::ResourceReference
                        | ComponentInputType::StateReference
                        | ComponentInputType::ActionReference
                )
        });
    if all_defaults
        && let Some(cached) = declarations
            .first()
            .and_then(|declaration| declaration.data.default_bindings.lock().ok()?.upgrade())
        && cached.values.len() == declarations.len()
        && cached
            .values
            .iter()
            .zip(declarations)
            .all(|(value, declaration)| value.declaration == *declaration)
    {
        return Ok(ComponentInputBindings { data: cached });
    }
    let supplied: BTreeMap<_, _> = supplied.into_iter().collect();
    for name in supplied.keys() {
        if !declarations
            .iter()
            .any(|declaration| declaration.name() == name)
        {
            return Err(component_error(
                PackageErrorKind::ComponentInputUnknown,
                owner,
                logical_source,
                format!("component `{component}` does not declare input `{name}`"),
            ));
        }
    }
    let mut values = Vec::with_capacity(declarations.len());
    for declaration in declarations {
        let (value, provenance) = match supplied.get(declaration.name()) {
            Some(literal) if declaration.input_type() == ComponentInputType::ResourceReference => {
                let accepted = declaration.resource_types().ok_or_else(|| {
                    component_error(
                        PackageErrorKind::InvalidComponentResourceReferenceInputDeclaration,
                        owner,
                        logical_source,
                        format!(
                            "component `{component}` resource-reference input `{}` has no accepted kinds",
                            declaration.name()
                        ),
                    )
                })?;
                let value = if literal.starts_with("resource:") {
                    let name = parse_component_resource_reference(literal, owner, logical_source)
                        .map_err(|error| {
                        component_error(
                            PackageErrorKind::ComponentResourceReferenceAssignmentMalformed,
                            owner,
                            logical_source,
                            error.to_string(),
                        )
                    })?;
                    let resource = caller_resources
                        .iter()
                        .find(|resource| resource.name() == &name)
                        .ok_or_else(|| {
                            component_error(
                                PackageErrorKind::ComponentResourceReferenceDirectResourceUnknown,
                                owner,
                                logical_source,
                                format!(
                                    "component `{component}` input `{}` references unknown caller resource `{name}`",
                                    declaration.name()
                                ),
                            )
                        })?;
                    if !accepted.contains(resource.kind()) {
                        return Err(component_error(
                            PackageErrorKind::ComponentResourceReferenceDirectResourceWrongKind,
                            owner,
                            logical_source,
                            format!(
                                "component `{component}` input `{}` accepts [{}], but caller resource `{name}` is `{}`",
                                declaration.name(),
                                accepted.canonical_string(),
                                resource.kind().as_str()
                            ),
                        ));
                    }
                    let binding_owner = match (caller_definition, caller_surface) {
                        (Some(definition), None) => {
                            DirectResourceBindingOwner::Component(definition.clone())
                        }
                        (None, Some(surface)) => {
                            DirectResourceBindingOwner::Surface(surface.clone())
                        }
                        _ => {
                            return Err(component_error(
                                PackageErrorKind::ComponentResourceReferenceDirectResourceWrongOwner,
                                owner,
                                logical_source,
                                "resource-reference direct assignment has no single caller resource scope",
                            ));
                        }
                    };
                    ComponentInputBindingValue::DirectResource {
                        owner: binding_owner,
                        name,
                        kind: resource.kind(),
                    }
                } else if literal.starts_with("input:") {
                    let name = parse_component_input_reference(literal, owner, logical_source)
                        .map_err(|error| {
                            component_error(
                                PackageErrorKind::ComponentResourceReferenceAssignmentMalformed,
                                owner,
                                logical_source,
                                error.to_string(),
                            )
                        })?;
                    if caller_definition.is_none() {
                        return Err(component_error(
                            PackageErrorKind::ComponentResourceReferenceForwardingSourceWrongType,
                            owner,
                            logical_source,
                            "surface roots cannot forward a component input",
                        ));
                    }
                    let source = caller_inputs
                        .iter()
                        .find(|input| input.name() == &name)
                        .ok_or_else(|| {
                            component_error(
                                PackageErrorKind::ComponentResourceReferenceForwardingSourceUnknown,
                                owner,
                                logical_source,
                                format!("forwarded component input `{name}` is not declared"),
                            )
                        })?;
                    if source.input_type() != ComponentInputType::ResourceReference {
                        return Err(component_error(
                            PackageErrorKind::ComponentResourceReferenceForwardingSourceWrongType,
                            owner,
                            logical_source,
                            format!("component input `{name}` is not resource-reference typed"),
                        ));
                    }
                    let source_kinds = source.resource_types().ok_or_else(|| {
                        component_error(
                            PackageErrorKind::InvalidComponentResourceReferenceInputDeclaration,
                            owner,
                            logical_source,
                            format!("component input `{name}` has no accepted resource kinds"),
                        )
                    })?;
                    if !source_kinds.is_subset_of(accepted) {
                        return Err(component_error(
                            PackageErrorKind::ComponentResourceReferenceForwardingKindsIncompatible,
                            owner,
                            logical_source,
                            format!(
                                "forwarded input `{name}` accepts [{}], which is not a subset of target input `{}` kinds [{}]",
                                source_kinds.canonical_string(),
                                declaration.name(),
                                accepted.canonical_string()
                            ),
                        ));
                    }
                    ComponentInputBindingValue::ForwardedResource { input: name }
                } else {
                    return Err(component_error(
                        PackageErrorKind::ComponentResourceReferenceAssignmentMalformed,
                        owner,
                        logical_source,
                        format!(
                            "component `{component}` input `{}` requires `resource:<name>` or `input:<name>`",
                            declaration.name()
                        ),
                    ));
                };
                (value, ComponentInputProvenance::Supplied)
            }
            Some(literal) if declaration.input_type() == ComponentInputType::StateReference => {
                let expected = declaration.state_value_type().ok_or_else(|| {
                    component_error(
                        PackageErrorKind::InvalidComponentStateReferenceInputDeclaration,
                        owner,
                        logical_source,
                        format!(
                            "component `{component}` state-reference input `{}` has no value type",
                            declaration.name()
                        ),
                    )
                })?;
                let value = if let Some(source) = caller_item_source {
                    let field = ComponentRepeatItemField::from_assignment(source, literal)
                        .ok_or_else(|| {
                            component_error(
                                PackageErrorKind::ComponentStateReferenceAssignmentMalformed,
                                owner,
                                logical_source,
                                format!(
                                    "repeat component `{component}` input `{}` requires {}",
                                    declaration.name(),
                                    source.expected_assignments()
                                ),
                            )
                        })?;
                    if field.value_type() != expected {
                        return Err(component_error(
                            PackageErrorKind::ComponentStateReferenceAssignmentTypeMismatch,
                            owner,
                            logical_source,
                            format!(
                                "repeat component `{component}` input `{}` requires `{}`, but `{}` is `{}`",
                                declaration.name(),
                                expected.as_str(),
                                field.assignment(),
                                field.value_type().as_str()
                            ),
                        ));
                    }
                    ComponentInputBindingValue::ItemState(field)
                } else if literal.starts_with("state:") {
                    if caller_definition.is_some() || caller_surface.is_none() {
                        return Err(component_error(
                            PackageErrorKind::ComponentStateReferenceAliasWrongSurface,
                            owner,
                            logical_source,
                            "only a surface root may establish a direct state-reference assignment",
                        ));
                    }
                    let alias = parse_surface_state_reference(literal, owner, logical_source)?;
                    let authorization = caller_state_references
                        .iter()
                        .find(|authorization| authorization.name() == &alias)
                        .cloned()
                        .ok_or_else(|| {
                            component_error(
                                PackageErrorKind::ComponentStateReferenceAliasUnknown,
                                owner,
                                logical_source,
                                format!(
                                    "component `{component}` input `{}` references unknown surface state alias `{alias}`",
                                    declaration.name()
                                ),
                            )
                        })?;
                    if authorization.value_type() != expected {
                        return Err(component_error(
                            PackageErrorKind::ComponentStateReferenceAssignmentTypeMismatch,
                            owner,
                            logical_source,
                            format!(
                                "component `{component}` input `{}` requires `{}`, but surface state alias `{alias}` is `{}`",
                                declaration.name(),
                                expected.as_str(),
                                authorization.value_type().as_str()
                            ),
                        ));
                    }
                    ComponentInputBindingValue::DirectState { authorization }
                } else if literal.starts_with("input:") {
                    let name = parse_component_input_reference(literal, owner, logical_source)
                        .map_err(|_| {
                            component_error(
                                PackageErrorKind::ComponentStateReferenceAssignmentMalformed,
                                owner,
                                logical_source,
                                "state-reference forwarding must use `input:<name>`",
                            )
                        })?;
                    if caller_definition.is_none() {
                        return Err(component_error(
                            PackageErrorKind::ComponentStateReferenceForwardingSourceWrongType,
                            owner,
                            logical_source,
                            "surface roots cannot forward a component state input",
                        ));
                    }
                    let source = caller_inputs
                        .iter()
                        .find(|input| input.name() == &name)
                        .ok_or_else(|| {
                            component_error(
                                PackageErrorKind::ComponentStateReferenceForwardingSourceUnknown,
                                owner,
                                logical_source,
                                format!("forwarded component input `{name}` is not declared"),
                            )
                        })?;
                    if source.input_type() != ComponentInputType::StateReference {
                        return Err(component_error(
                            PackageErrorKind::ComponentStateReferenceForwardingSourceWrongType,
                            owner,
                            logical_source,
                            format!("component input `{name}` is not state-reference typed"),
                        ));
                    }
                    if source.state_value_type() != Some(expected) {
                        return Err(component_error(
                            PackageErrorKind::ComponentStateReferenceForwardingTypeMismatch,
                            owner,
                            logical_source,
                            format!(
                                "forwarded state input `{name}` has type `{}`, but target input `{}` requires `{}`",
                                source
                                    .state_value_type()
                                    .map(ComponentStateValueType::as_str)
                                    .unwrap_or("missing"),
                                declaration.name(),
                                expected.as_str()
                            ),
                        ));
                    }
                    ComponentInputBindingValue::ForwardedState { input: name }
                } else {
                    return Err(component_error(
                        PackageErrorKind::ComponentStateReferenceAssignmentMalformed,
                        owner,
                        logical_source,
                        format!(
                            "component `{component}` input `{}` requires `state:<alias>` or `input:<name>`",
                            declaration.name()
                        ),
                    ));
                };
                (value, ComponentInputProvenance::Supplied)
            }
            Some(literal) if declaration.input_type() == ComponentInputType::ActionReference => {
                let value = if let Some(alias) = literal.strip_prefix("action:") {
                    if caller_definition.is_some() || caller_surface.is_none() {
                        return Err(component_error(
                            PackageErrorKind::ComponentActionReferenceAliasWrongSurface,
                            owner,
                            logical_source,
                            "only a surface root may establish an action-reference assignment",
                        ));
                    }
                    let alias = ComponentInputName::parse(alias).map_err(|_| {
                        component_error(
                            PackageErrorKind::ComponentActionReferenceAssignmentMalformed,
                            owner,
                            logical_source,
                            format!("component `{component}` input `{}` (action-reference): `{literal}` requires one exact surface alias", declaration.name()),
                        )
                    })?;
                    let authorization = caller_action_references.iter()
                        .find(|authorization| authorization.name() == &alias).cloned()
                        .ok_or_else(|| component_error(
                            PackageErrorKind::ComponentActionReferenceAliasUnknown,
                            owner, logical_source,
                            format!("component `{component}` input `{}` (action-reference) assigned `{literal}` references unknown surface action alias `{alias}`", declaration.name()),
                        ))?;
                    ComponentInputBindingValue::DirectAction { authorization }
                } else if literal.starts_with("input:") {
                    let input = parse_component_input_reference(literal, owner, logical_source)
                        .map_err(|_| {
                            component_error(
                                PackageErrorKind::ComponentActionReferenceAssignmentMalformed,
                                owner,
                                logical_source,
                                format!("component `{component}` input `{}` (action-reference): invalid `{literal}`; forwarding requires `input:<name>`", declaration.name()),
                            )
                        })?;
                    if caller_definition.is_none() {
                        return Err(component_error(
                            PackageErrorKind::ComponentActionReferenceForwardingSourceWrongType,
                            owner,
                            logical_source,
                            format!(
                                "component `{component}` input `{}` (action-reference) received `{literal}`; surface roots cannot forward a component input. Use `action:<alias>`",
                                declaration.name()
                            ),
                        ));
                    }
                    let source = caller_inputs
                        .iter()
                        .find(|value| value.name() == &input)
                        .ok_or_else(|| {
                            component_error(
                                PackageErrorKind::ComponentActionReferenceForwardingSourceUnknown,
                                owner,
                                logical_source,
                                format!("component `{component}` input `{}` (action-reference) received `{literal}`; forwarded input `{input}` is not declared", declaration.name()),
                            )
                        })?;
                    if source.input_type() != ComponentInputType::ActionReference {
                        return Err(component_error(
                            PackageErrorKind::ComponentActionReferenceForwardingSourceWrongType,
                            owner,
                            logical_source,
                            format!(
                                "component `{component}` input `{}` received `{literal}`; input `{input}` is not action-reference typed",
                                declaration.name()
                            ),
                        ));
                    }
                    ComponentInputBindingValue::ForwardedAction { input }
                } else {
                    return Err(component_error(
                        PackageErrorKind::ComponentActionReferenceAssignmentMalformed,
                        owner,
                        logical_source,
                        format!(
                            "component `{component}` input `{}` (action-reference) received `{literal}`. {}",
                            declaration.name(),
                            if literal.starts_with("state:") {
                                "A read-only state reference cannot authorize an action. Pass an authorized action instead."
                            } else if caller_definition.is_some() {
                                "Forward a declared action-reference with `input:<name>`."
                            } else {
                                "Use `action:<alias>` from this surface."
                            }
                        ),
                    ));
                };
                (value, ComponentInputProvenance::Supplied)
            }
            Some(literal) => (
                ComponentInputBindingValue::Literal(Arc::new(
                    parse_component_input_literal(declaration.input_type(), literal).map_err(
                        |error| {
                            component_error(
                                error.kind(),
                                owner,
                                logical_source,
                                format!(
                                    "component `{component}` input `{}`: {error}",
                                    declaration.name()
                                ),
                            )
                        },
                    )?,
                )),
                ComponentInputProvenance::Supplied,
            ),
            None => match declaration.data.default.as_ref() {
                Some(value) => (
                    ComponentInputBindingValue::Literal(Arc::clone(value)),
                    ComponentInputProvenance::Defaulted,
                ),
                None => {
                    return Err(component_error(
                        if declaration.input_type() == ComponentInputType::ResourceReference {
                            PackageErrorKind::ComponentResourceReferenceAssignmentMissing
                        } else if declaration.input_type() == ComponentInputType::StateReference {
                            PackageErrorKind::ComponentStateReferenceAssignmentMissing
                        } else if declaration.input_type() == ComponentInputType::ActionReference {
                            PackageErrorKind::ComponentActionReferenceAssignmentMissing
                        } else {
                            PackageErrorKind::ComponentInputMissingRequired
                        },
                        owner,
                        logical_source,
                        format!(
                            "component `{component}` is missing required input `{}` ({})",
                            declaration.name(),
                            declaration.input_type().as_str()
                        ),
                    ));
                }
            },
        };
        values.push(ComponentInputBinding {
            declaration: declaration.clone(),
            value,
            provenance,
        });
    }
    let bindings = ComponentInputBindings::new(values).map_err(|error| {
        component_error(
            error.kind(),
            owner,
            logical_source,
            format!("component `{component}`: {error}"),
        )
    })?;
    if all_defaults
        && let Some(first) = declarations.first()
        && let Ok(mut cached) = first.data.default_bindings.lock()
    {
        *cached = Arc::downgrade(&bindings.data);
    }
    Ok(bindings)
}

fn resolve_reference_key(
    owner: &ResolvedPackage,
    reference: &ComponentReference,
) -> Result<ComponentDefinitionKey, PackageLoadError> {
    let package_id = match reference.alias() {
        None => owner.id().clone(),
        Some(alias) => owner
            .dependencies()
            .iter()
            .find(|dependency| dependency.alias() == alias)
            .map(|dependency| dependency.target().clone())
            .ok_or_else(|| {
                PackageLoadError::new(
                    PackageErrorKind::ComponentAliasUnknown,
                    format!(
                        "component reference `{reference}` uses unknown direct dependency alias `{alias}`"
                    ),
                )
                .in_package(owner.id().to_string())
            })?,
    };
    Ok(ComponentDefinitionKey::new(
        package_id,
        reference.name().clone(),
    ))
}

fn resolve_reference_from_package(
    owner: &ResolvedPackage,
    reference: &ComponentReference,
    catalog: &ComponentCatalog,
) -> Result<ComponentDefinitionKey, PackageLoadError> {
    let key = resolve_reference_key(owner, reference)?;
    if catalog.definition(&key).is_none() {
        return Err(PackageLoadError::new(
            PackageErrorKind::ComponentExportUnknown,
            format!("component reference `{reference}` resolves to missing `{key}`"),
        )
        .in_package(owner.id().to_string()));
    }
    Ok(key)
}

fn component_dependency_order(
    definitions: &[Arc<ComponentDefinition>],
    indices: &BTreeMap<ComponentDefinitionKey, usize>,
) -> Result<Vec<ComponentDefinitionKey>, PackageLoadError> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        Visiting,
        // Longest remaining dependency path, in edges. A shared definition
        // may later be reached with less depth left than on its first visit.
        Resolved(usize),
    }
    fn visit(
        key: &ComponentDefinitionKey,
        definitions: &[Arc<ComponentDefinition>],
        indices: &BTreeMap<ComponentDefinitionKey, usize>,
        states: &mut BTreeMap<ComponentDefinitionKey, State>,
        stack: &mut Vec<ComponentDefinitionKey>,
        order: &mut Vec<ComponentDefinitionKey>,
        depth: usize,
    ) -> Result<usize, PackageLoadError> {
        let depth_error = || {
            PackageLoadError::new(
                PackageErrorKind::ComponentNestingLimit,
                format!("component dependency depth exceeds {MAX_COMPONENT_NESTING_DEPTH}"),
            )
        };
        let remaining = MAX_COMPONENT_NESTING_DEPTH
            .checked_sub(depth)
            .ok_or_else(depth_error)?;
        match states.get(key) {
            Some(State::Resolved(height)) if *height > remaining => return Err(depth_error()),
            Some(State::Resolved(height)) => return Ok(*height),
            Some(State::Visiting) => {
                let start = stack.iter().position(|item| item == key).unwrap_or(0);
                let mut cycle = stack[start..]
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>();
                cycle.push(key.to_string());
                return Err(PackageLoadError::new(
                    PackageErrorKind::ComponentDependencyCycle,
                    format!("component dependency cycle: {}", cycle.join(" -> ")),
                ));
            }
            None => {}
        }
        states.insert(key.clone(), State::Visiting);
        stack.push(key.clone());
        let index = indices.get(key).ok_or_else(|| {
            PackageLoadError::new(
                PackageErrorKind::ComponentExportUnknown,
                format!("component definition `{key}` is absent"),
            )
        })?;
        let mut height = 0;
        for dependency in definitions[*index].dependencies() {
            let child_height = visit(
                dependency,
                definitions,
                indices,
                states,
                stack,
                order,
                depth + 1,
            )?;
            height = height.max(child_height + 1);
        }
        stack.pop();
        states.insert(key.clone(), State::Resolved(height));
        order.push(key.clone());
        Ok(height)
    }

    let mut states = BTreeMap::new();
    let mut stack = Vec::new();
    let mut order = Vec::with_capacity(definitions.len());
    for definition in definitions {
        visit(
            definition.key(),
            definitions,
            indices,
            &mut states,
            &mut stack,
            &mut order,
            1,
        )?;
    }
    Ok(order)
}

// Occurrences are counted per definition, not per DOM node. A stylesheet,
// whitespace or a changed label must not renumber a control on reload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WidgetActionStep {
    definition: ComponentDefinitionKey,
    occurrence: usize,
    input: ComponentInputName,
}

type PreparedExpansionValidation = (
    PreparedDocumentStats,
    Vec<String>,
    Vec<ComponentDefinitionKey>,
    BTreeMap<PreparedResourceReferenceBindingKey, ResourceOriginAssociation>,
);

fn validate_prepared_expansion(
    nodes: &[ComponentTemplateNode],
    catalog: &ComponentCatalog,
    resources: &ComponentResourceCatalog,
    logical_path: &str,
    state_sites: &BTreeMap<u32, crate::package::WidgetCallSite>,
    controls: Option<&mut crate::package::StandaloneControls>,
) -> Result<PreparedExpansionValidation, PackageLoadError> {
    #[derive(Clone)]
    struct ValidationResourceValue {
        source: Arc<crate::ComponentResourceSource>,
    }

    #[derive(Clone)]
    enum ValidationInputValue {
        Resource(ValidationResourceValue),
        State(Arc<SurfaceStateReferenceAuthorization>),
        ItemState(ComponentRepeatItemField),
        Action(
            Arc<SurfaceActionReferenceAuthorization>,
            Vec<WidgetActionStep>,
        ),
    }

    type ValidationInputs = BTreeMap<ComponentInputName, ValidationInputValue>;

    struct ValidationProjections<'a> {
        plans: &'a [ComponentProjectionPlan],
        caller_inputs: ValidationInputs,
    }

    struct Expansion<'a> {
        controls: Option<&'a mut crate::package::StandaloneControls>,
        action_occurrences: BTreeMap<ComponentDefinitionKey, usize>,
        fallback_slots: Vec<ComponentSlotName>,
        state_sites: &'a BTreeMap<u32, crate::package::WidgetCallSite>,
        catalog: &'a ComponentCatalog,
        resources: &'a ComponentResourceCatalog,
        instances: usize,
        referenced: BTreeSet<ComponentDefinitionKey>,
        expanded: usize,
        maximum_depth: usize,
        paths: Vec<String>,
        resource_reference_values: usize,
        state_reference_values: usize,
        state_consumer_bindings: usize,
        action_reference_values: usize,
        action_event_bindings: usize,
        resource_reference_origins:
            BTreeMap<PreparedResourceReferenceBindingKey, ResourceOriginAssociation>,
    }

    fn resolve_validation_inputs(
        definition: &ComponentDefinitionKey,
        bindings: &ComponentInputBindings,
        caller_inputs: &ValidationInputs,
        invocation_path: &[u32],
        state: &mut Expansion<'_>,
    ) -> Result<ValidationInputs, PackageLoadError> {
        let mut values = ValidationInputs::new();
        let mut occurrence = None;
        for binding in bindings.values() {
            let value = match &binding.value {
                ComponentInputBindingValue::Literal(_) => continue,
                ComponentInputBindingValue::DirectResource { owner, name, kind } => {
                    let origin = match owner {
                        DirectResourceBindingOwner::Component(definition) => state
                            .resources
                            .association(definition, name)
                            .cloned()
                            .map(ResourceOriginAssociation::Component),
                        DirectResourceBindingOwner::Surface(surface) => state
                            .resources
                            .surface_association(surface, name)
                            .cloned()
                            .map(ResourceOriginAssociation::Surface),
                    }
                    .ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceDirectResourceUnknown,
                            format!(
                                "resource-reference input `{}` has no caller-owned resource `{name}`",
                                binding.declaration.name()
                            ),
                        )
                    })?;
                    if origin.source().kind() != *kind
                        || !binding
                            .declaration
                            .resource_types()
                            .is_some_and(|accepted| accepted.contains(*kind))
                    {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceDirectResourceWrongKind,
                            format!(
                                "resource-reference input `{}` rejects direct resource kind `{}`",
                                binding.declaration.name(),
                                kind.as_str()
                            ),
                        ));
                    }
                    let key = PreparedResourceReferenceBindingKey::new(
                        invocation_path,
                        binding.declaration.name().clone(),
                    );
                    if state
                        .resource_reference_origins
                        .insert(key, origin.clone())
                        .is_some()
                    {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceValueInvalid,
                            format!(
                                "prepared resource-reference input `{}` has a duplicate direct assignment identity",
                                binding.declaration.name()
                            ),
                        ));
                    }
                    ValidationInputValue::Resource(ValidationResourceValue {
                        source: Arc::clone(origin.source()),
                    })
                }
                ComponentInputBindingValue::ForwardedResource { input } => {
                    let value = caller_inputs.get(input).cloned().ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceForwardingSourceUnknown,
                            format!("forwarded resource-reference input `{input}` has no value"),
                        )
                    })?;
                    let ValidationInputValue::Resource(resource) = &value else {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceForwardingSourceWrongType,
                            format!("forwarded input `{input}` is not a resource reference"),
                        ));
                    };
                    if !binding
                        .declaration
                        .resource_types()
                        .is_some_and(|accepted| accepted.contains(resource.source.kind()))
                    {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceForwardingKindsIncompatible,
                            format!(
                                "forwarded resource-reference input `{input}` has incompatible kind `{}`",
                                resource.source.kind().as_str()
                            ),
                        ));
                    }
                    value
                }
                ComponentInputBindingValue::DirectState { authorization } => {
                    if binding.declaration.state_value_type() != Some(authorization.value_type()) {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceAssignmentTypeMismatch,
                            format!(
                                "state-reference input `{}` rejects source `{}` type `{}`",
                                binding.declaration.name(),
                                authorization.source().as_str(),
                                authorization.value_type().as_str()
                            ),
                        ));
                    }
                    ValidationInputValue::State(Arc::clone(authorization))
                }
                ComponentInputBindingValue::ItemState(field) => {
                    ValidationInputValue::ItemState(*field)
                }
                ComponentInputBindingValue::ForwardedState { input } => {
                    let value = caller_inputs.get(input).cloned().ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceForwardingSourceUnknown,
                            format!("forwarded state-reference input `{input}` has no value"),
                        )
                    })?;
                    let ValidationInputValue::State(authorization) = &value else {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceForwardingSourceWrongType,
                            format!("forwarded input `{input}` is not a state reference"),
                        ));
                    };
                    if binding.declaration.state_value_type() != Some(authorization.value_type()) {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceForwardingTypeMismatch,
                            format!(
                                "forwarded state-reference input `{input}` has incompatible type `{}`",
                                authorization.value_type().as_str()
                            ),
                        ));
                    }
                    value
                }
                ComponentInputBindingValue::DirectAction { authorization } => {
                    ValidationInputValue::Action(Arc::clone(authorization), Vec::new())
                }
                ComponentInputBindingValue::ForwardedAction { input } => {
                    let value = caller_inputs.get(input).cloned().ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentActionReferenceForwardingSourceUnknown,
                            format!("forwarded action input `{input}` has no value"),
                        )
                    })?;
                    if !matches!(value, ValidationInputValue::Action(..)) {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentActionReferenceForwardingSourceWrongType,
                            format!("forwarded input `{input}` is not an action reference"),
                        ));
                    }
                    value
                }
            };
            let mut value = value;
            match &mut value {
                ValidationInputValue::Action(_, chain) => {
                    increment_action_count(&mut state.action_reference_values, false)?;
                    if state.controls.is_some() {
                        let occurrence = *occurrence.get_or_insert_with(|| {
                            let count = state
                                .action_occurrences
                                .entry(definition.clone())
                                .or_default();
                            *count += 1; // bounded by the instance limit
                            *count
                        });
                        chain.push(WidgetActionStep {
                            definition: definition.clone(),
                            occurrence,
                            input: binding.declaration.name().clone(),
                        });
                    }
                }
                ValidationInputValue::Resource(_) => {
                    state.resource_reference_values = state
                        .resource_reference_values
                        .checked_add(1)
                        .ok_or_else(|| {
                            PackageLoadError::new(
                                PackageErrorKind::ComponentResourceReferenceValueLimit,
                                "prepared resource-reference value count overflowed",
                            )
                        })?;
                    if state.resource_reference_values
                        > MAX_RESOURCE_REFERENCE_VALUES_PER_PREPARED_ROOT
                    {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceValueLimit,
                            format!(
                                "prepared root exceeds {MAX_RESOURCE_REFERENCE_VALUES_PER_PREPARED_ROOT} resource-reference values"
                            ),
                        ));
                    }
                }
                ValidationInputValue::State(_) | ValidationInputValue::ItemState(_) => {
                    state.state_reference_values =
                        state.state_reference_values.checked_add(1).ok_or_else(|| {
                            PackageLoadError::new(
                                PackageErrorKind::ComponentStateReferenceValueLimit,
                                "prepared state-reference value count overflowed",
                            )
                        })?;
                    if state.state_reference_values > MAX_STATE_REFERENCE_VALUES_PER_PREPARED_ROOT {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentStateReferenceValueLimit,
                            format!(
                                "prepared root exceeds {MAX_STATE_REFERENCE_VALUES_PER_PREPARED_ROOT} state-reference values"
                            ),
                        ));
                    }
                }
            }
            values.insert(binding.declaration.name().clone(), value);
        }
        Ok(values)
    }

    #[derive(Clone, Copy, Default)]
    struct Context {
        inactive: bool,
        inside_button: bool,
        projected: bool,
    }

    fn visit(
        nodes: &[ComponentTemplateNode],
        state: &mut Expansion<'_>,
        parent_depth: usize,
        path: &mut Vec<u32>,
        current_inputs: &ValidationInputs,
        active_projections: Option<&ValidationProjections<'_>>,
        context: Context,
    ) -> Result<(), PackageLoadError> {
        fn add_expanded(state: &mut Expansion<'_>, depth: usize) -> Result<(), PackageLoadError> {
            if depth > crate::adapter::MAX_DOM_DEPTH {
                return Err(PackageLoadError::new(
                    PackageErrorKind::DocumentDepthLimit,
                    format!(
                        "expanded document nesting exceeds {} levels",
                        crate::adapter::MAX_DOM_DEPTH
                    ),
                ));
            }
            state.expanded = state.expanded.checked_add(1).ok_or_else(|| {
                PackageLoadError::new(
                    PackageErrorKind::ComponentExpandedNodeLimit,
                    "expanded component node count overflowed",
                )
            })?;
            if state.expanded > MAX_COMPONENT_EXPANDED_NODES {
                return Err(PackageLoadError::new(
                    PackageErrorKind::ComponentExpandedNodeLimit,
                    format!("expanded document exceeds {MAX_COMPONENT_EXPANDED_NODES} nodes"),
                ));
            }
            Ok(())
        }

        // Walk ordinary DOM children iteratively. Only host and slot boundaries
        // switch input scopes, and neither materializes an extra DOM level.
        let mut pending = vec![(nodes, parent_depth, context)];
        while let Some((siblings, parent_depth, mut context)) = pending.pop() {
            let Some((node, rest)) = siblings.split_first() else {
                continue;
            };
            if !rest.is_empty() {
                pending.push((rest, parent_depth, context));
            }
            let depth = match node {
                ComponentTemplateNode::Host { .. } | ComponentTemplateNode::Slot { .. } => {
                    parent_depth
                }
                _ => parent_depth + 1,
            };
            add_expanded(state, depth)?;
            // Follow the selected slot branch, not the number of declarations
            // in the source. A component host and a slot create no DOM boxes.
            if state.controls.is_some() {
                match node {
                    ComponentTemplateNode::ActionConsumer {
                        attributes, name, ..
                    }
                    | ComponentTemplateNode::Element {
                        attributes, name, ..
                    }
                    | ComponentTemplateNode::InputConsumer {
                        attributes, name, ..
                    } => {
                        let button = name.local.as_str() == "button";
                        if button && (context.inside_button || context.projected) {
                            return Err(PackageLoadError::new(
                                PackageErrorKind::ComponentActionReferenceConsumerMalformed,
                                "button labels and projected content must be passive; do not nest buttons or pass controls through a slot. Pass an action-reference to the widget instead",
                            ));
                        }
                        context.inside_button |= button;
                        context.inactive |=
                            attributes.iter().any(|a| match a.name.local.as_str() {
                                "hidden" | "inert" => true,
                                "disabled" => button,
                                _ => false,
                            });
                    }
                    _ => {}
                }
            }
            match node {
                ComponentTemplateNode::ActionConsumer {
                    children,
                    input,
                    enabled_input,
                    ..
                } => {
                    let Some(ValidationInputValue::Action(authorization, chain)) =
                        current_inputs.get(input)
                    else {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentActionReferenceConsumerWrongType,
                            format!("action consumer `{input}` has no action reference"),
                        ));
                    };
                    increment_action_count(&mut state.action_event_bindings, true)?;
                    if let Some(controls) = &mut state.controls {
                        controls.register_widget(
                            chain,
                            &state.fallback_slots,
                            authorization,
                            !context.inactive,
                        )?;
                    }
                    if let Some(enabled) = enabled_input {
                        let Some(ValidationInputValue::State(state_authorization)) =
                            current_inputs.get(enabled)
                        else {
                            return Err(PackageLoadError::new(
                                PackageErrorKind::ComponentStateReferenceConsumerWrongType,
                                format!(
                                    "enabled consumer `{enabled}` has no Boolean state reference"
                                ),
                            ));
                        };
                        if state_authorization.value_type() != ComponentStateValueType::Boolean
                            || authorization
                                .required_enabled_binding()
                                .is_some_and(|required| required != state_authorization.source())
                        {
                            return Err(PackageLoadError::new(
                                PackageErrorKind::ComponentActionReferenceConsumerBindingInvalid,
                                format!(
                                    "action input `{input}` enabled input `{enabled}` does not match its required Boolean source"
                                ),
                            ));
                        }
                        increment_state_consumer_binding_count(&mut state.state_consumer_bindings)?;
                    }
                    pending.push((children, depth, context));
                }
                ComponentTemplateNode::Element { children, .. } => {
                    pending.push((children, depth, context));
                }
                ComponentTemplateNode::ResourceImage { .. }
                | ComponentTemplateNode::InputResourceImage { .. } => {}
                ComponentTemplateNode::InputConsumer {
                    children,
                    consumer_kind,
                    input,
                    value_format,
                    ..
                } => {
                    let assigned = current_inputs.get(input);
                    if *value_format != StateValueFormat::Raw {
                        let (source, allowed) = match assigned {
                            Some(ValidationInputValue::State(auth)) => (
                                auth.source().as_str(),
                                auth.source().allowed_value_formats(),
                            ),
                            Some(ValidationInputValue::ItemState(field)) => (
                                field.assignment(),
                                crate::builtin::item_value_formats(field.binding_key()),
                            ),
                            _ => ("unresolved", &[][..]),
                        };
                        if !allowed.contains(value_format) {
                            let mut error = PackageLoadError::new(
                                PackageErrorKind::ComponentInputConsumerTypeMismatch,
                                format!(
                                    "component input `{input}` cannot use format `{}` with source `{source}`",
                                    value_format.as_str()
                                ),
                            );
                            if let Some(ValidationInputValue::State(auth)) = assigned
                                && !state.state_sites.is_empty()
                            {
                                error.state_grant = Some(crate::package::StateGrantDiagnostic {
                                    ordinal: auth.ordinal(),
                                    invocation_located: false,
                                });
                            }
                            return Err(error);
                        }
                    }
                    let live_type = match assigned {
                        Some(ValidationInputValue::State(authorization)) => {
                            Some(authorization.value_type())
                        }
                        Some(ValidationInputValue::ItemState(field)) => Some(field.value_type()),
                        _ => None,
                    };
                    if let Some(live_type) = live_type {
                        if live_type.projection() != consumer_kind.projection() {
                            return Err(PackageLoadError::new(
                                PackageErrorKind::ComponentStateReferenceConsumerWrongType,
                                format!(
                                    "state-reference input `{input}` type `{}` is incompatible with `{}`",
                                    live_type.as_str(),
                                    consumer_kind.as_str()
                                ),
                            ));
                        }
                        increment_state_consumer_binding_count(&mut state.state_consumer_bindings)?;
                    }
                    // Both literal and live consumers materialize a text child.
                    if *consumer_kind != ComponentInputConsumerKind::BooleanEnabled {
                        add_expanded(state, depth + 1)?;
                    }
                    pending.push((children, depth, context));
                }
                ComponentTemplateNode::Host {
                    reference,
                    target,
                    inputs,
                    projections,
                    source_ordinal,
                    ..
                } => {
                    let component_depth = path.len().checked_add(1).ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentNestingLimit,
                            "component nesting depth overflowed",
                        )
                    })?;
                    if component_depth > MAX_COMPONENT_NESTING_DEPTH {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentNestingLimit,
                            format!(
                                "component nesting depth exceeds {MAX_COMPONENT_NESTING_DEPTH}"
                            ),
                        ));
                    }
                    state.maximum_depth = state.maximum_depth.max(component_depth);
                    state.instances = state.instances.checked_add(1).ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentInstanceLimit,
                            "component instance count overflowed",
                        )
                    })?;
                    if state.instances > MAX_COMPONENT_INSTANCES_PER_DOCUMENT {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentInstanceLimit,
                            format!(
                                "document exceeds {MAX_COMPONENT_INSTANCES_PER_DOCUMENT} component instances"
                            ),
                        ));
                    }
                    state.referenced.insert(target.clone());
                    if state.referenced.len() > MAX_COMPONENT_REFERENCES_PER_DOCUMENT {
                        return Err(PackageLoadError::new(
                            PackageErrorKind::ComponentReferencedDefinitionLimit,
                            format!(
                                "document references more than {MAX_COMPONENT_REFERENCES_PER_DOCUMENT} component definitions"
                            ),
                        ));
                    }
                    path.push(*source_ordinal);
                    state.paths.push(format!(
                        "{}[{}]",
                        reference,
                        path.iter()
                            .map(u32::to_string)
                            .collect::<Vec<_>>()
                            .join(".")
                    ));
                    let definition = state.catalog.definition(target).ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentExportUnknown,
                            format!("prepared component target `{target}` is absent"),
                        )
                    })?;
                    let child_inputs =
                        resolve_validation_inputs(target, inputs, current_inputs, path, state)?;
                    let projection_context = ValidationProjections {
                        plans: projections,
                        caller_inputs: current_inputs.clone(),
                    };
                    visit(
                        &definition.nodes,
                        state,
                        depth,
                        path,
                        &child_inputs,
                        Some(&projection_context),
                        context,
                    )
                    .map_err(|mut error| {
                        let Some(grant) = error.state_grant.as_mut() else {
                            return error;
                        };
                        // A projected use belongs to its caller. Once located,
                        // outer slot hosts must not obscure it, even if they
                        // independently received the very same grant.
                        if grant.invocation_located {
                            return error;
                        }
                        // Only surface-authored uses can establish state. Library
                        // ordinals are local and can coincide with root ordinals.
                        if inputs.values().iter().any(|binding| {
                            matches!(
                                &binding.value,
                                ComponentInputBindingValue::DirectState { authorization }
                                    if authorization.ordinal() == grant.ordinal
                            )
                        }) && let Some(site) = state.state_sites.get(source_ordinal)
                        {
                            grant.invocation_located = true;
                            return site.annotate(&reference.to_string(), error);
                        }
                        error.in_widget(target, definition.logical_source())
                    })?;
                    path.pop();
                }
                ComponentTemplateNode::Slot { name, fallback, .. } => {
                    let projections = active_projections.ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentSlotProjectionUnresolved,
                            format!("prepared component slot `{name}` has no projection plans"),
                        )
                    })?;
                    let projection = projections
                        .plans
                        .iter()
                        .find(|projection| &projection.name == name)
                        .ok_or_else(|| {
                            PackageLoadError::new(
                                PackageErrorKind::ComponentSlotProjectionUnresolved,
                                format!("prepared component slot `{name}` has no projection plan"),
                            )
                        })?;
                    match projection.outcome {
                        ComponentSlotProjectionOutcome::Assigned => {
                            visit(
                                &projection.assigned,
                                state,
                                depth,
                                path,
                                &projections.caller_inputs,
                                None,
                                Context {
                                    projected: true,
                                    ..context
                                },
                            )?;
                        }
                        ComponentSlotProjectionOutcome::Fallback => {
                            if state.controls.is_some() {
                                state.fallback_slots.push(name.clone());
                            }
                            visit(fallback, state, depth, path, current_inputs, None, context)?;
                            if state.controls.is_some() {
                                state.fallback_slots.pop();
                            }
                        }
                        ComponentSlotProjectionOutcome::EmptyOptional => {}
                    }
                }
                ComponentTemplateNode::Text { .. } | ComponentTemplateNode::Comment { .. } => {}
            }
        }
        Ok(())
    }

    let mut state = Expansion {
        controls,
        action_occurrences: BTreeMap::new(),
        fallback_slots: Vec::new(),
        state_sites,
        catalog,
        resources,
        instances: 0,
        referenced: BTreeSet::new(),
        // The DOM document node is present even though it has no template node.
        expanded: 1,
        maximum_depth: 0,
        paths: Vec::new(),
        resource_reference_values: 0,
        state_reference_values: 0,
        state_consumer_bindings: 0,
        action_reference_values: 0,
        action_event_bindings: 0,
        resource_reference_origins: BTreeMap::new(),
    };
    visit(
        nodes,
        &mut state,
        0,
        &mut Vec::new(),
        &ValidationInputs::new(),
        None,
        Context::default(),
    )
    .map_err(|error| error.at(logical_path))?;
    let stats = PreparedDocumentStats {
        component_instances: state.instances,
        referenced_definitions: state.referenced.len(),
        expanded_nodes: state.expanded,
        maximum_nesting_depth: state.maximum_depth,
        resource_reference_values: state.resource_reference_values,
        state_reference_values: state.state_reference_values,
        state_consumer_bindings: state.state_consumer_bindings,
        action_reference_values: state.action_reference_values,
        action_event_bindings: state.action_event_bindings,
    };
    Ok((
        stats,
        state.paths,
        state.referenced.into_iter().collect(),
        state.resource_reference_origins,
    ))
}

struct ActiveProjection<'a> {
    id: ComponentSlotProjectionId,
    plan: &'a ComponentProjectionPlan,
    caller_instance: Option<&'a ComponentInstanceId>,
    caller_inputs: Option<&'a ResolvedComponentInputs>,
    caller: SlotProjectionSource,
}

#[derive(Clone, Copy)]
enum ProjectionPlacement<'a> {
    Assigned(&'a ActiveProjection<'a>),
    Fallback(&'a ActiveProjection<'a>),
}

#[derive(Clone, Copy)]
struct ComponentInstantiationContext<'a> {
    instance: Option<&'a ComponentInstanceId>,
    inputs: Option<&'a ResolvedComponentInputs>,
}

fn instantiate_nodes(
    document: &mut HtmlDocument,
    nodes: &[ComponentTemplateNode],
    context: ComponentInstantiationContext<'_>,
    active_projections: Option<&[ActiveProjection<'_>]>,
    placement: Option<ProjectionPlacement<'_>>,
    invocation_path: &[u32],
    state: &mut InstantiationState<'_>,
) -> Result<Vec<blitz_dom::NodeId>, PackageLoadError> {
    let mut created = Vec::new();
    for node in nodes {
        match node {
            ComponentTemplateNode::ActionConsumer {
                name,
                attributes,
                children,
                input,
                enabled_input,
                source_ordinal,
            } => {
                let instance = context.instance.ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentActionReferenceConsumerBindingInvalid,
                        "action consumer has no owning component instance",
                    )
                })?;
                let inputs = context.inputs.ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentActionReferenceConsumerBindingInvalid,
                        "action consumer has no component input map",
                    )
                })?;
                let reference = inputs
                    .get(input)
                    .and_then(|value| match value {
                        ComponentInputValue::ActionReference(value) => Some(Arc::clone(value)),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentActionReferenceConsumerWrongType,
                            format!(
                                "component action input `{input}` has no resolved action value"
                            ),
                        )
                    })?;
                let slot = document
                    .mutate()
                    .create_element(name.clone(), attributes.clone());
                record_descendant(context.instance, *source_ordinal, slot, placement, state);
                let child_slots = instantiate_nodes(
                    document,
                    children,
                    context,
                    active_projections,
                    placement,
                    invocation_path,
                    state,
                )?;
                document.mutate().append_children(slot, &child_slots);
                increment_action_count(&mut state.action_event_bindings, true)?;
                let binding_id = Arc::from(format!(
                    "action-consumer:{}:{}:{}:{}:primary-activation:{}",
                    state.document_serial,
                    instance.deterministic_string(),
                    slot,
                    reference.deterministic_id(),
                    source_ordinal
                ));
                state.action_consumers.push(ComponentActionConsumerRecord {
                    instance_id: instance.clone(),
                    node_slot: slot,
                    template_source_ordinal: *source_ordinal,
                    input: input.clone(),
                    action_reference: reference,
                    binding_id,
                });
                if let Some(enabled) = enabled_input {
                    let reference = inputs
                        .get(enabled)
                        .and_then(|value| match value {
                            ComponentInputValue::StateReference(value) => Some(Arc::clone(value)),
                            _ => None,
                        })
                        .ok_or_else(|| {
                            PackageLoadError::new(
                                PackageErrorKind::ComponentStateReferenceConsumerWrongType,
                                format!(
                                    "action enabled input `{enabled}` has no Boolean state value"
                                ),
                            )
                        })?;
                    increment_state_consumer_binding_count(&mut state.state_consumer_bindings)?;
                    state.input_consumers.push(ComponentInputConsumerRecord {
                        instance_id: instance.clone(),
                        node_slot: slot,
                        template_source_ordinal: *source_ordinal,
                        kind: ComponentInputConsumerKind::BooleanEnabled,
                        input: enabled.clone(),
                        state_binding_id: Some(Arc::from(format!(
                            "state-consumer:{}:{}:{}:{}:boolean-enabled:{}",
                            state.document_serial,
                            instance.deterministic_string(),
                            slot,
                            reference.deterministic_id(),
                            source_ordinal
                        ))),
                        state_reference: Some(reference),
                        item_state_key: None,
                        value_format: StateValueFormat::Raw,
                    });
                }
                created.push(slot);
            }
            ComponentTemplateNode::Text {
                value,
                source_ordinal,
            } => {
                let slot = document.mutate().create_text_node(value);
                record_descendant(context.instance, *source_ordinal, slot, placement, state);
                created.push(slot);
            }
            ComponentTemplateNode::Comment { source_ordinal } => {
                let slot = document.mutate().create_comment_node("");
                record_descendant(context.instance, *source_ordinal, slot, placement, state);
                created.push(slot);
            }
            ComponentTemplateNode::Element {
                name,
                attributes,
                children,
                source_ordinal,
            } => {
                let slot = document
                    .mutate()
                    .create_element(name.clone(), attributes.clone());
                record_descendant(context.instance, *source_ordinal, slot, placement, state);
                let child_slots = instantiate_nodes(
                    document,
                    children,
                    context,
                    active_projections,
                    placement,
                    invocation_path,
                    state,
                )?;
                document.mutate().append_children(slot, &child_slots);
                created.push(slot);
            }
            ComponentTemplateNode::ResourceImage {
                name,
                attributes,
                source_ordinal,
            } => {
                let instance = context.instance.ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentResourceUsageInvalid,
                        "component resource usage has no component instance",
                    )
                })?;
                let association = state
                    .resources
                    .association(instance.definition(), name)
                    .cloned()
                    .ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceUnknown,
                            format!(
                                "component definition `{}` lost resource `{name}` during instantiation",
                                instance.definition()
                            ),
                        )
                    })?;
                let slot = document.mutate().create_element(
                    QualName::new(None, ns!(html), LocalName::from("img")),
                    attributes.clone(),
                );
                record_descendant(context.instance, *source_ordinal, slot, placement, state);
                state.resource_usages.push(ComponentResourceUsage::new(
                    state.generation,
                    state.document_serial,
                    instance.clone(),
                    slot,
                    association,
                    *source_ordinal,
                ));
                created.push(slot);
            }
            ComponentTemplateNode::InputResourceImage {
                input,
                attributes,
                source_ordinal,
            } => {
                let instance = context.instance.ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentResourceReferenceUsageInvalid,
                        "resource-reference image usage has no component instance",
                    )
                })?;
                let inputs = context.inputs.ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentResourceReferenceUsageInvalid,
                        "resource-reference image usage has no component input map",
                    )
                })?;
                let value = inputs
                    .get(input)
                    .and_then(|value| match value {
                        ComponentInputValue::ResourceReference(value) => Some(value),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentResourceReferenceConsumerWrongType,
                            format!(
                                "component image input `{input}` has no resource-reference value"
                            ),
                        )
                    })?;
                let slot = document.mutate().create_element(
                    QualName::new(None, ns!(html), LocalName::from("img")),
                    attributes.clone(),
                );
                record_descendant(context.instance, *source_ordinal, slot, placement, state);
                state
                    .resource_usages
                    .push(ComponentResourceUsage::from_input(
                        state.generation,
                        state.document_serial,
                        instance.clone(),
                        slot,
                        value.origin().clone(),
                        Arc::clone(&value.id),
                        *source_ordinal,
                    ));
                created.push(slot);
            }
            ComponentTemplateNode::InputConsumer {
                name,
                attributes,
                children,
                consumer_kind,
                input,
                value_format,
                source_ordinal,
            } => {
                let instance_id = context.instance.ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentInputNamespaceOutsideComponent,
                        "component input consumer has no component instance",
                    )
                })?;
                let inputs = context.inputs.ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentInputNamespaceOutsideComponent,
                        "component input consumer has no input map",
                    )
                })?;
                let value = inputs.get(input).ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentInputNamespaceUnknown,
                        format!("component input `{input}` disappeared during instantiation"),
                    )
                })?;
                let mut attributes = attributes.clone();
                let state_reference = match value {
                    ComponentInputValue::StateReference(value) => Some(Arc::clone(value)),
                    _ => None,
                };
                let item_state_key = match value {
                    ComponentInputValue::ItemStateReference(field) => Some(field.binding_key()),
                    _ => None,
                };
                let materialized = if state_reference.is_none() && item_state_key.is_none() {
                    Some(materialize_component_input(
                        *consumer_kind,
                        value,
                        *value_format,
                    )?)
                } else {
                    None
                };
                if let Some((_, Some((name, value)))) = &materialized {
                    set_template_attribute(&mut attributes, name, value);
                }
                let slot = document.mutate().create_element(name.clone(), attributes);
                record_descendant(context.instance, *source_ordinal, slot, placement, state);
                let mut child_slots = instantiate_nodes(
                    document,
                    children,
                    context,
                    active_projections,
                    placement,
                    invocation_path,
                    state,
                )?;
                if *consumer_kind != ComponentInputConsumerKind::BooleanEnabled {
                    let display = materialized
                        .as_ref()
                        .map(|(display, _)| display.as_str())
                        .unwrap_or("");
                    let text = document.mutate().create_text_node(display);
                    record_descendant(context.instance, *source_ordinal, text, placement, state);
                    child_slots.push(text);
                }
                document.mutate().append_children(slot, &child_slots);
                let state_binding_id = state_reference.as_ref().map(|value| {
                    Arc::from(format!(
                        "state-consumer:{}:{}:{}:{}:{}:{}",
                        state.document_serial,
                        instance_id.deterministic_string(),
                        slot,
                        value.deterministic_id(),
                        consumer_kind.as_str(),
                        source_ordinal
                    ))
                });
                if state_reference.is_some() || item_state_key.is_some() {
                    increment_state_consumer_binding_count(&mut state.state_consumer_bindings)?;
                }
                state.input_consumers.push(ComponentInputConsumerRecord {
                    instance_id: instance_id.clone(),
                    node_slot: slot,
                    template_source_ordinal: *source_ordinal,
                    kind: *consumer_kind,
                    input: input.clone(),
                    state_reference,
                    state_binding_id,
                    item_state_key,
                    value_format: *value_format,
                });
                created.push(slot);
            }
            ComponentTemplateNode::Host {
                reference,
                target,
                inputs,
                projections,
                item_prototype,
                source_ordinal,
            } => {
                let mut path = invocation_path.to_vec();
                path.push(*source_ordinal);
                let instance_id = ComponentInstanceId {
                    snapshot_generation: state.generation,
                    definition: target.clone(),
                    document_serial: state.document_serial,
                    invocation_path: path.clone().into(),
                    item_row_root: None,
                };
                let definition = state.catalog.definition(target).ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentExportUnknown,
                        format!("component target `{target}` disappeared during instantiation"),
                    )
                })?;
                let instance_inputs = resolve_instance_input_bindings(
                    inputs,
                    context.inputs,
                    &instance_id,
                    *source_ordinal,
                    state,
                )?;
                let record_index = state.instances.len();
                state.instances.push(ComponentInstanceRecord {
                    id: instance_id.clone(),
                    definition_id: ComponentDefinitionId {
                        generation: state.generation,
                        key: target.clone(),
                    },
                    reference: reference.clone(),
                    logical_path: format!(
                        "{}[{}]",
                        reference,
                        path.iter()
                            .map(u32::to_string)
                            .collect::<Vec<_>>()
                            .join(".")
                    ),
                    top_level_slots: Arc::from([]),
                    inputs: instance_inputs.clone(),
                    item_prototype: *item_prototype,
                });
                let active = projections
                    .iter()
                    .map(|plan| {
                        let slot = definition
                            .slots()
                            .iter()
                            .find(|slot| slot.declaration().name() == &plan.name)
                            .ok_or_else(|| {
                                PackageLoadError::new(
                                    PackageErrorKind::ComponentSlotProjectionUnresolved,
                                    format!(
                                        "component target `{target}` lost slot `{}` during instantiation",
                                        plan.name
                                    ),
                                )
                            })?;
                        let slot_definition = ComponentSlotDefinitionId {
                            generation: state.generation,
                            definition: target.clone(),
                            name: plan.name.clone(),
                        };
                        let id = ComponentSlotProjectionId {
                            instance: instance_id.clone(),
                            slot_definition,
                            invocation_source_ordinal: *source_ordinal,
                        };
                        let caller = context
                            .instance
                            .cloned()
                            .map(SlotProjectionSource::ComponentInstance)
                            .unwrap_or(SlotProjectionSource::RootDocument {
                                document_serial: state.document_serial,
                            });
                        let fallback_node_count = slot.fallback_node_count();
                        state
                            .slot_projections
                            .push(ComponentSlotProjectionRecord {
                                id: id.clone(),
                                outcome: plan.outcome,
                                source: caller.clone(),
                                assigned_node_count: plan.assigned.len(),
                                fallback_node_count: if plan.outcome
                                    == ComponentSlotProjectionOutcome::Fallback
                                {
                                    fallback_node_count
                                } else {
                                    0
                                },
                                version: plan.version.clone(),
                            });
                        Ok(ActiveProjection {
                            id,
                            plan,
                            caller_instance: context.instance,
                            caller_inputs: context.inputs,
                            caller,
                        })
                    })
                    .collect::<Result<Vec<_>, PackageLoadError>>()?;
                let definition_nodes = if *item_prototype {
                    let root = definition
                        .nodes
                        .iter()
                        .find(|node| !ignorable_item_definition_node(node))
                        .expect("validated item prototype has one element root");
                    std::slice::from_ref(root)
                } else {
                    &definition.nodes
                };
                let child_slots = instantiate_nodes(
                    document,
                    definition_nodes,
                    ComponentInstantiationContext {
                        instance: Some(&instance_id),
                        inputs: Some(&instance_inputs),
                    },
                    Some(&active),
                    None,
                    &path,
                    state,
                )?;
                state.instances[record_index].top_level_slots = child_slots.clone().into();
                created.extend(child_slots);
            }
            ComponentTemplateNode::Slot {
                name,
                fallback,
                source_ordinal: _,
            } => {
                let projections = active_projections.ok_or_else(|| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentSlotProjectionUnresolved,
                        format!("component slot `{name}` has no invocation projection plans"),
                    )
                })?;
                let projection = projections
                    .iter()
                    .find(|projection| &projection.plan.name == name)
                    .ok_or_else(|| {
                        PackageLoadError::new(
                            PackageErrorKind::ComponentSlotProjectionUnresolved,
                            format!("component slot `{name}` has no invocation projection plan"),
                        )
                    })?;
                let slot_children = match projection.plan.outcome {
                    ComponentSlotProjectionOutcome::Assigned => instantiate_nodes(
                        document,
                        &projection.plan.assigned,
                        ComponentInstantiationContext {
                            instance: projection.caller_instance,
                            inputs: projection.caller_inputs,
                        },
                        None,
                        Some(ProjectionPlacement::Assigned(projection)),
                        invocation_path,
                        state,
                    )?,
                    ComponentSlotProjectionOutcome::Fallback => instantiate_nodes(
                        document,
                        fallback,
                        context,
                        None,
                        Some(ProjectionPlacement::Fallback(projection)),
                        invocation_path,
                        state,
                    )?,
                    ComponentSlotProjectionOutcome::EmptyOptional => Vec::new(),
                };
                created.extend(slot_children);
            }
        }
    }
    Ok(created)
}

type MaterializedComponentInput = (String, Option<(&'static str, String)>);

fn materialize_component_input(
    kind: ComponentInputConsumerKind,
    value: &ComponentInputValue,
    value_format: StateValueFormat,
) -> Result<MaterializedComponentInput, PackageLoadError> {
    match kind {
        ComponentInputConsumerKind::StateText => {
            if matches!(
                value,
                ComponentInputValue::ResourceReference(_)
                    | ComponentInputValue::StateReference(_)
                    | ComponentInputValue::ItemStateReference(_)
            ) {
                return Err(PackageLoadError::new(
                    PackageErrorKind::ComponentInputConsumerTypeMismatch,
                    "state-text cannot consume a resource-reference component input",
                ));
            }
            Ok((value.canonical_string(), None))
        }
        ComponentInputConsumerKind::StateToken => {
            let token = match value {
                ComponentInputValue::Token(value) => value.as_str(),
                ComponentInputValue::Boolean(true) => "true",
                ComponentInputValue::Boolean(false) => "false",
                _ => {
                    return Err(PackageLoadError::new(
                        PackageErrorKind::ComponentInputConsumerTypeMismatch,
                        "state-token received a non-token component input",
                    ));
                }
            };
            Ok((String::new(), Some((STATE_ATTRIBUTE, token.to_owned()))))
        }
        ComponentInputConsumerKind::StateValue => {
            if value_format != StateValueFormat::Raw {
                return Err(PackageLoadError::new(
                    PackageErrorKind::ComponentInputConsumerTypeMismatch,
                    "component state-value supports only raw numeric formatting",
                ));
            }
            let ComponentInputValue::Number(number) = value else {
                return Err(PackageLoadError::new(
                    PackageErrorKind::ComponentInputConsumerTypeMismatch,
                    "state-value received a non-number component input",
                ));
            };
            let formatted = NumericValue::finite_decimal(number.get())
                .format(value_format)
                .map_err(|error| {
                    PackageLoadError::new(
                        PackageErrorKind::ComponentInputConsumerTypeMismatch,
                        format!("component number formatting failed: {error}"),
                    )
                })?;
            Ok((
                formatted.display,
                formatted.value.map(|value| ("value", value)),
            ))
        }
        ComponentInputConsumerKind::BooleanEnabled => Err(PackageLoadError::new(
            PackageErrorKind::ComponentStateReferenceConsumerWrongType,
            "Boolean enabled consumers require a state-reference component input",
        )),
    }
}

fn set_template_attribute(attributes: &mut Vec<Attribute>, name: &str, value: &str) {
    if let Some(attribute) = attributes
        .iter_mut()
        .find(|attribute| attribute.name.local.as_str() == name)
    {
        attribute.value = value.into();
        return;
    }
    attributes.push(Attribute {
        name: QualName {
            prefix: None,
            ns: ns!(),
            local: LocalName::from(name),
        },
        value: value.into(),
    });
}

fn record_descendant(
    current_instance: Option<&ComponentInstanceId>,
    source_ordinal: u32,
    slot: blitz_dom::NodeId,
    placement: Option<ProjectionPlacement<'_>>,
    state: &mut InstantiationState<'_>,
) {
    let owner = current_instance
        .map(StyleOwnerId::component)
        .unwrap_or_else(|| state.style_ownership.root_owner().clone());
    let kind = match placement {
        Some(ProjectionPlacement::Assigned(_)) => StyleOwnedNodeKind::CallerProjected,
        Some(ProjectionPlacement::Fallback(_)) => StyleOwnedNodeKind::ComponentFallback,
        None if current_instance.is_none() => StyleOwnedNodeKind::RootDocument,
        None if current_instance.is_some_and(|instance| instance.invocation_path.len() > 1) => {
            StyleOwnedNodeKind::NestedComponent
        }
        None => StyleOwnedNodeKind::ComponentDefinition,
    };
    state.style_ownership.record(slot, owner, kind);
    if let Some(instance_id) = current_instance {
        state.descendants.push(ComponentDescendantProvenance {
            instance_id: instance_id.clone(),
            template_source_ordinal: source_ordinal,
            dom_slot: slot,
            dom_slot_generation: 0,
        });
    }
    match placement {
        Some(ProjectionPlacement::Assigned(projection)) => {
            let ordinal = state
                .projection_node_ordinals
                .entry(projection.id.clone())
                .or_insert(0);
            state.projected_nodes.push(ProjectedNodeProvenance {
                projection_id: projection.id.clone(),
                caller: projection.caller.clone(),
                caller_source_ordinal: source_ordinal,
                projected_node_ordinal: *ordinal,
                dom_slot: slot,
                dom_slot_generation: 0,
            });
            *ordinal = ordinal
                .checked_add(1)
                .expect("expanded-node validation bounds projection ordinals");
        }
        Some(ProjectionPlacement::Fallback(projection)) => {
            if let Some(instance_id) = current_instance {
                state.fallback_nodes.push(ComponentFallbackNodeProvenance {
                    projection_id: projection.id.clone(),
                    instance_id: instance_id.clone(),
                    fallback_source_ordinal: source_ordinal,
                    dom_slot: slot,
                    dom_slot_generation: 0,
                });
            }
        }
        None => {}
    }
}

fn find_html_element(document: &HtmlDocument, local: &str) -> Option<blitz_dom::NodeId> {
    let mut stack = vec![document.root_node().id];
    while let Some(slot) = stack.pop() {
        let node = document.get_node(slot)?;
        if node
            .element_data()
            .is_some_and(|element| element.name.local.as_str() == local)
        {
            return Some(slot);
        }
        stack.extend(node.children.iter().rev().copied());
    }
    None
}

/// Temporary trees used only to inspect structure. They never compute styles
/// or shape text. Skip parsing the UA stylesheet and discovering system fonts
/// on every parse. Do not use this for layout, painting or a retained surface.
pub(crate) fn structural_document_config(base_url: &str) -> DocumentConfig {
    DocumentConfig {
        base_url: Some(base_url.to_owned()),
        ua_stylesheets: Vec::new(),
        font_ctx: Some(blitz_dom::build_single_font_ctx(blitz_dom::BULLET_FONT)),
        style_threading: blitz_dom::StyleThreading::Sequential,
        ..Default::default()
    }
}

pub(crate) fn validate_document_depth(
    document: &HtmlDocument,
    owner: &PackageId,
    logical_source: &str,
) -> Result<(), PackageLoadError> {
    let mut stack = vec![(document.root_node().id, 0usize)];
    while let Some((slot, depth)) = stack.pop() {
        if depth > crate::adapter::MAX_DOM_DEPTH {
            return Err(component_error(
                PackageErrorKind::DocumentDepthLimit,
                owner,
                logical_source,
                format!(
                    "document nesting exceeds {} levels",
                    crate::adapter::MAX_DOM_DEPTH
                ),
            ));
        }
        if let Some(node) = document.get_node(slot) {
            stack.extend(node.children.iter().rev().map(|child| (*child, depth + 1)));
        }
    }
    Ok(())
}

fn element_attr<'a>(element: &'a blitz_dom::ElementData, name: &str) -> Option<&'a str> {
    element
        .attrs()
        .iter()
        .find(|attribute| attribute.name.local.as_str() == name)
        .map(|attribute| attribute.value.as_str())
}

fn next_ordinal(
    ordinal: &mut u32,
    owner: &PackageId,
    logical_source: &str,
) -> Result<u32, PackageLoadError> {
    let current = *ordinal;
    *ordinal = ordinal.checked_add(1).ok_or_else(|| {
        component_error(
            PackageErrorKind::ComponentSourceNodeLimit,
            owner,
            logical_source,
            "component source ordinal overflowed",
        )
    })?;
    Ok(current)
}

/// Parse with the same tree-builder options as Blitz, inspecting attributes before
/// HTML recovery discards duplicates. The tree builder, not a substring search,
/// determines comment, raw-text, script and foreign-content tokenization contexts.
fn parse_component_html(
    source: &str,
    logical_source: &str,
) -> Result<HtmlDocument, PackageLoadError> {
    parse_checked_html(source, logical_source, None)
}

type InspectTag<'a> =
    dyn Fn(&html5ever::tokenizer::Tag, std::ops::Range<usize>) -> Result<(), PackageLoadError> + 'a;

pub(crate) fn parse_checked_html(
    source: &str,
    logical_source: &str,
    inspect: Option<&InspectTag<'_>>,
) -> Result<HtmlDocument, PackageLoadError> {
    if source.contains('\0') {
        return Err(PackageLoadError::new(
            PackageErrorKind::InvalidComponentInputLiteral,
            "component documents must not contain NUL",
        )
        .at(logical_source));
    }

    struct CheckedSink<'a, S> {
        inner: S,
        inspect: Option<&'a InspectTag<'a>>,
        source: &'a str,
        input: &'a BufferQueue,
        logical_source: &'a str,
        previous_token_end: Cell<usize>,
        error: RefCell<Option<PackageLoadError>>,
    }

    impl<S: TokenSink> TokenSink for CheckedSink<'_, S> {
        type Handle = S::Handle;

        fn process_token(
            &self,
            token: html5ever::tokenizer::Token,
            line_number: u64,
        ) -> TokenSinkResult<Self::Handle> {
            // The tokenizer may push character-reference lookahead back into an
            // extra queue chunk. Count all remaining chunks without consuming input.
            let pending = self.input.clone();
            let remaining: usize = std::iter::from_fn(|| pending.pop_front())
                .map(|chunk| chunk.len())
                .sum();
            let end = self.source.len().saturating_sub(remaining);
            if let html5ever::tokenizer::Token::TagToken(tag) = &token
                && tag.kind == TagKind::StartTag
                && self.error.borrow().is_none()
            {
                let names: Vec<String> = if tag.had_duplicate_attributes {
                    // Character-reference recovery can emit the preceding text
                    // after looking at '<'. Include that one byte of lookahead.
                    let search_start = self.previous_token_end.get().saturating_sub(1).min(end);
                    let fragment = &self.source.as_bytes()[search_start..end];
                    let start = fragment
                        .iter()
                        .position(|byte| *byte == b'<')
                        .map(|offset| search_start + offset);
                    start
                        .map(|start| raw_attribute_names(&self.source[start..end]))
                        .unwrap_or_default()
                } else {
                    tag.attrs
                        .iter()
                        .map(|attribute| attribute.name.local.to_string())
                        .collect()
                };
                if let Err(error) = self
                    .inspect
                    .map_or(Ok(()), |inspect| {
                        let from = self.previous_token_end.get().saturating_sub(1).min(end);
                        let start = self.source.as_bytes()[from..end]
                            .iter()
                            .position(|b| *b == b'<')
                            .map_or(from, |offset| from + offset);
                        inspect(tag, start..end)
                    })
                    .and_then(|()| validate_control_attribute_names(tag.name.as_str(), &names))
                {
                    *self.error.borrow_mut() = Some(error.at(self.logical_source));
                }
            }
            if let html5ever::tokenizer::Token::TagToken(tag) = &token
                && tag.kind == TagKind::EndTag
                && self.error.borrow().is_none()
                && let Some(inspect) = self.inspect
                && let Err(error) = inspect(tag, self.previous_token_end.get().min(end)..end)
            {
                *self.error.borrow_mut() = Some(error.at(self.logical_source));
            }
            if matches!(token, html5ever::tokenizer::Token::EOFToken)
                && self.error.borrow().is_none()
            {
                let start = self.previous_token_end.get().saturating_sub(1).min(end);
                let trailing = &self.source.as_bytes()[start..end];
                if let Some(open) = trailing.iter().position(|byte| *byte == b'<')
                    && trailing.get(open + 1).is_some_and(u8::is_ascii_alphabetic)
                {
                    *self.error.borrow_mut() = Some(
                        PackageLoadError::new(
                            PackageErrorKind::ComponentSourceParse,
                            "unterminated HTML start tag",
                        )
                        .at(self.logical_source),
                    );
                }
            }
            if !matches!(token, html5ever::tokenizer::Token::ParseError(_)) {
                self.previous_token_end.set(end);
            }
            self.inner.process_token(token, line_number)
        }

        fn end(&self) {
            self.inner.end();
        }

        fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
            self.inner
                .adjusted_current_node_present_but_not_in_html_namespace()
        }
    }

    let input = BufferQueue::default();
    input.push_back(source.into());
    let parse_base = crate::resource::LocalOnlyResourceProvider::virtual_document_url();
    let mut document = HtmlDocument::from_html("", structural_document_config(parse_base));
    {
        let root = document.root_node().id;
        let mut mutator = document.mutate();
        mutator.remove_and_drop_all_children(root);
        let builder = TreeBuilder::new(
            DocumentHtmlParser::new(&mut mutator),
            TreeBuilderOpts {
                exact_errors: false,
                scripting_enabled: false,
                iframe_srcdoc: false,
                drop_doctype: true,
                quirks_mode: html5ever::tree_builder::QuirksMode::NoQuirks,
            },
        );
        let tokenizer = Tokenizer::new(
            CheckedSink {
                inner: builder,
                inspect,
                source,
                input: &input,
                logical_source,
                previous_token_end: Cell::new(0),
                error: RefCell::new(None),
            },
            Default::default(),
        );
        while !matches!(tokenizer.feed(&input), TokenizerResult::Done) {}
        tokenizer.end();
        if let Some(error) = tokenizer.sink.error.borrow_mut().take() {
            return Err(error);
        }
    }

    // Preserve Blitz's existing XHTML entry-point selection. Normal HTML takes
    // the single checked parse above; XHTML retains the existing XML parser.
    let is_xhtml = source.starts_with("<?xml")
        || source.starts_with("<!DOCTYPE")
            && source
                .lines()
                .next()
                .is_some_and(|line| line.contains("XHTML") || line.contains("xhtml"));
    if is_xhtml {
        return Ok(HtmlDocument::from_html(
            source,
            structural_document_config(parse_base),
        ));
    }
    attach_template_contents(&mut document);
    Ok(document)
}

pub(crate) fn attach_template_contents(document: &mut HtmlDocument) {
    // html5ever now parses template contents into detached fragments. In HTMShell
    // templates contain inert declarations or repeat prototypes, not shadow hosts.
    // Restore lexical parentage here so token provenance, nesting limits and
    // owner checks visit nested definitions too. Live trees use expansion.
    let fragments: Vec<_> = document
        .tree()
        .iter()
        .filter_map(|(id, node)| {
            node.element_data()?
                .template_contents
                .map(|contents| (id, contents))
        })
        .collect();
    for (template, contents) in fragments {
        document.mutate().reparent_children(contents, template);
    }
}

/// Read only a tokenizer-confirmed start tag. Attribute values are never
/// searched for markup, and quotes are special only immediately after '='.
fn raw_attribute_names(fragment: &str) -> Vec<String> {
    let bytes = fragment.as_bytes();
    let mut index = 1;
    while index < bytes.len()
        && !bytes[index].is_ascii_whitespace()
        && !matches!(bytes[index], b'/' | b'>')
    {
        index += 1;
    }
    let mut names = Vec::new();
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b'>' {
            break;
        }
        let start = index;
        // HTML allows '=' as the first character of a malformed attribute name.
        index += 1;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && !matches!(bytes[index], b'=' | b'>' | b'/')
        {
            index += 1;
        }
        names.push(fragment[start..index].to_ascii_lowercase());
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'=' {
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        if matches!(bytes[index], b'\'' | b'"') {
            let quote = bytes[index];
            index += 1;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            index = index.saturating_add(1);
        } else {
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>'
            {
                index += 1;
            }
        }
    }
    names
}

fn validate_control_attribute_names(tag: &str, names: &[String]) -> Result<(), PackageLoadError> {
    let count = |name: &str| {
        names
            .iter()
            .filter(|candidate| candidate.as_str() == name)
            .count()
    };
    let failure = |kind, message| Err(PackageLoadError::new(kind, message));
    let control_attribute = match tag {
        TEMPLATE_ELEMENT => Some((
            COMPONENT_ATTRIBUTE,
            PackageErrorKind::InvalidComponentExport,
        )),
        USE_ELEMENT => Some(("component", PackageErrorKind::ComponentInvocationAttributes)),
        _ => None,
    };
    if let Some((attribute, kind)) = control_attribute
        && count(attribute) > 1
    {
        return failure(
            kind,
            format!("`<{tag}>` repeats the `{attribute}` attribute"),
        );
    }
    if tag == USE_ELEMENT {
        let mut inputs = BTreeSet::new();
        let mut input_count = 0usize;
        for name in names.iter().filter(|name| name.starts_with("input-")) {
            input_count += 1;
            if !inputs.insert(name) {
                return failure(
                    PackageErrorKind::ComponentInputDuplicate,
                    format!("`<htm-use>` repeats the `{name}` attribute"),
                );
            }
        }
        if input_count > MAX_COMPONENT_INPUT_ATTRIBUTES {
            return failure(
                PackageErrorKind::ComponentInputCountLimit,
                format!(
                    "`<htm-use>` supplies {input_count} inputs; limit is {MAX_COMPONENT_INPUT_ATTRIBUTES}"
                ),
            );
        }
    }
    if count("slot") > 1 {
        return failure(
            PackageErrorKind::ComponentSlotAssignmentDuplicate,
            format!("`<{tag}>` repeats the `slot` routing attribute"),
        );
    }
    if tag == SLOT_ELEMENT && count("name") > 1 {
        return failure(
            PackageErrorKind::ComponentSlotAttributesUnsupported,
            "`<slot>` repeats the `name` attribute".to_owned(),
        );
    }
    Ok(())
}

fn component_error(
    kind: PackageErrorKind,
    owner: &PackageId,
    logical_source: &str,
    message: impl Into<String>,
) -> PackageLoadError {
    PackageLoadError::new(kind, message)
        .in_package(owner.to_string())
        .at(logical_source)
}
