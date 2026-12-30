//! Deterministic package reports. Diagnostic budgets apply to the whole
//! report, independently of the read budget used when loading the package.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::{
    MAX_CANDIDATE_BYTES, PackageEntryDocument, PackageErrorKind, PackageKind, PackageLoadError,
    PackageSchemaSource, PackageSnapshot, PackageSnapshotGeneration, SurfaceTemplate,
};
use crate::component::{
    ComponentInputDeclaration, ComponentResourceKindSet, ComponentStateValueType, PreparedDocument,
    structural_document_config,
};
use crate::component_resource::ComponentResourceKind;
use crate::component_style::ComponentStylesheetPath;

pub(super) fn deterministic_json(snapshot: &PackageSnapshot) -> Result<String, serde_json::Error> {
    let diagnostic = PackageGraphDiagnostic::from_snapshot(snapshot)?;
    let mut json = serde_json::to_string_pretty(&diagnostic)?;
    json.push('\n');
    Ok(json)
}

#[derive(Debug, Serialize)]
struct PackageGraphDiagnostic<'a> {
    snapshot_generation: u64,
    root_package_id: &'a str,
    package_count: usize,
    dependency_first_packages: Vec<PackageDiagnostic<'a>>,
    component_definition_count: usize,
    dependency_first_components: Vec<ComponentDefinitionDiagnostic>,
    component_stylesheet_sources: Vec<ComponentStylesheetSourceDiagnostic>,
    component_raster_sources: Vec<ComponentRasterSourceDiagnostic>,
    component_svg_sources: Vec<ComponentSvgSourceDiagnostic>,
    surface_resource_associations: Vec<SurfaceResourceAssociationDiagnostic>,
    surface_state_reference_authorizations: Vec<SurfaceStateReferenceAuthorizationDiagnostic>,
    surface_action_reference_authorizations: Vec<SurfaceActionReferenceAuthorizationDiagnostic>,
    component_resource_totals: ComponentResourceTotalsDiagnostic,
    prepared_root_documents: Vec<PreparedDocumentDiagnostic<'a>>,
}

#[derive(Debug, Serialize)]
struct PackageDiagnostic<'a> {
    id: &'a str,
    kind: PackageKind,
    version: Option<String>,
    logical_location: &'a str,
    source_schema: PackageSchemaSource,
    compatibility_normalized: bool,
    dependencies: Vec<DependencyDiagnostic<'a>>,
    component_exports: Vec<ComponentExportDiagnostic<'a>>,
}

#[derive(Debug, Serialize)]
struct DependencyDiagnostic<'a> {
    alias: &'a str,
    target: &'a str,
}

#[derive(Debug, Serialize)]
struct ComponentExportDiagnostic<'a> {
    name: &'a str,
    source: &'a str,
    inputs: Vec<ComponentInputDeclarationDiagnostic>,
    slots: Vec<ComponentSlotDeclarationDiagnostic>,
    styles: Vec<&'a str>,
    resources: Vec<ComponentResourceDeclarationDiagnostic<'a>>,
}

#[derive(Debug, Serialize)]
struct ComponentInputDeclarationDiagnostic {
    name: String,
    input_type: &'static str,
    required: bool,
    default: Option<String>,
    resource_types: Vec<&'static str>,
    state_value_type: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct ComponentDefinitionDiagnostic {
    identity: String,
    source: String,
    source_nodes: usize,
    inputs: Vec<ComponentInputDeclarationDiagnostic>,
    slots: Vec<ComponentSlotDefinitionDiagnostic>,
    resolved_references: Vec<ComponentReferenceDiagnostic>,
    stylesheets: Vec<ComponentStylesheetAssociationDiagnostic>,
    resources: Vec<ComponentResourceAssociationDiagnostic>,
}

#[derive(Debug, Serialize)]
struct ComponentResourceDeclarationDiagnostic<'a> {
    name: &'a str,
    resource_type: &'static str,
    source: &'a str,
}

#[derive(Debug, Serialize)]
struct ComponentRasterSourceDiagnostic {
    identity: String,
    package_id: String,
    path: String,
    semantic_version: String,
    format: &'static str,
    encoded_bytes: u64,
    width: u32,
    height: u32,
    decoded_bytes: u64,
}

#[derive(Debug, Serialize)]
struct ComponentSvgSourceDiagnostic {
    identity: String,
    package_id: String,
    path: String,
    semantic_version: String,
    encoded_bytes: u64,
    intrinsic_width: f32,
    intrinsic_height: f32,
    view_box: [f32; 4],
    node_count: usize,
    maximum_depth: usize,
    path_segment_count: usize,
}

#[derive(Debug, Serialize)]
struct ComponentResourceAssociationDiagnostic {
    identity: String,
    source_identity: String,
    name: String,
    resource_type: &'static str,
    path: String,
    ordinal: u16,
}

#[derive(Debug, Serialize)]
struct SurfaceResourceAssociationDiagnostic {
    identity: String,
    owner: String,
    source_identity: String,
    name: String,
    resource_type: &'static str,
    path: String,
    ordinal: u16,
}

#[derive(Debug, Serialize)]
struct SurfaceStateReferenceAuthorizationDiagnostic {
    identity: String,
    owner: String,
    name: String,
    source: &'static str,
    scope: &'static str,
    value_type: &'static str,
    ordinal: u16,
}

#[derive(Debug, Serialize)]
struct SurfaceActionReferenceAuthorizationDiagnostic {
    identity: String,
    owner: String,
    name: String,
    source: &'static str,
    target: Option<String>,
    target_category: &'static str,
    ordinal: u16,
}

#[derive(Debug, Serialize)]
struct ComponentResourceTotalsDiagnostic {
    sources: usize,
    reads: usize,
    decodes: usize,
    svg_parses: usize,
    associations: usize,
    encoded_bytes: u64,
    decoded_bytes: u64,
    svg_nodes: usize,
    svg_path_segments: usize,
    secondary_filesystem_reads: usize,
    data_image_decodes: usize,
    font_queries: usize,
    network_attempts: usize,
}

#[derive(Debug, Serialize)]
struct ComponentStylesheetSourceDiagnostic {
    identity: String,
    package_id: String,
    path: String,
    semantic_version: String,
    bytes: u64,
    parsed_rules: usize,
    selectors: usize,
}

#[derive(Debug, Serialize)]
struct ComponentStylesheetAssociationDiagnostic {
    identity: String,
    source_identity: String,
    path: String,
    ordinal: u16,
}

#[derive(Debug, Serialize)]
struct ComponentSlotDeclarationDiagnostic {
    name: String,
    required: bool,
}

#[derive(Debug, Serialize)]
struct ComponentSlotDefinitionDiagnostic {
    name: String,
    required: bool,
    source_ordinal: u32,
    fallback_nodes: usize,
    fallback_version: String,
}

#[derive(Debug, Serialize)]
struct ComponentReferenceDiagnostic {
    reference: String,
    target: String,
}

#[derive(Debug, Serialize)]
struct PreparedDocumentDiagnostic<'a> {
    logical_path: &'a str,
    component_instances: usize,
    referenced_definitions: usize,
    expanded_nodes: usize,
    maximum_nesting_depth: usize,
    resource_reference_values: usize,
    state_reference_values: usize,
    state_consumer_bindings: usize,
    action_reference_values: usize,
    action_event_bindings: usize,
    instance_paths: &'a [String],
    inputs: Vec<ComponentInstanceInputDiagnostic>,
    consumers: Vec<ComponentInputConsumerDiagnostic>,
    action_consumers: Vec<ComponentActionConsumerDiagnostic>,
    projections: Vec<ComponentSlotProjectionDiagnostic>,
    projected_nodes: Vec<ProjectedNodeDiagnostic>,
    fallback_nodes: Vec<FallbackNodeDiagnostic>,
    matching_mode: &'static str,
    root_style_owner: String,
    style_scope_definitions: Vec<String>,
    style_scope_instances: Vec<String>,
    style_owned_nodes: Vec<StyleOwnedNodeDiagnostic>,
    resource_usages: Vec<ComponentResourceUsageDiagnostic>,
}

#[derive(Debug, Serialize)]
struct ComponentResourceUsageDiagnostic {
    identity: String,
    instance: String,
    dom_slot: u64,
    association: String,
    name: String,
    resource_type: &'static str,
    source: String,
    source_ordinal: u32,
    original_owner: String,
    input_value: Option<String>,
}

#[derive(Debug, Serialize)]
struct StyleOwnedNodeDiagnostic {
    dom_slot: u64,
    dom_slot_generation: u64,
    owner: String,
    category: &'static str,
}

#[derive(Debug, Serialize)]
struct ComponentSlotProjectionDiagnostic {
    identity: String,
    slot_definition: String,
    outcome: &'static str,
    caller: String,
    assigned_nodes: usize,
    fallback_nodes: usize,
    semantic_version: String,
}

#[derive(Debug, Serialize)]
struct ProjectedNodeDiagnostic {
    projection: String,
    caller: String,
    caller_source_ordinal: u32,
    projected_node_ordinal: u32,
    dom_slot: u64,
    dom_slot_generation: u64,
}

#[derive(Debug, Serialize)]
struct FallbackNodeDiagnostic {
    projection: String,
    instance: String,
    fallback_source_ordinal: u32,
    dom_slot: u64,
    dom_slot_generation: u64,
}

#[derive(Debug, Serialize)]
struct ComponentInstanceInputDiagnostic {
    instance_path: String,
    semantic_version: String,
    values: Vec<ComponentInputValueDiagnostic>,
}

#[derive(Debug, Serialize)]
struct ComponentInputValueDiagnostic {
    name: String,
    input_type: &'static str,
    value: String,
    provenance: crate::ComponentInputProvenance,
    resource_source_identity: Option<String>,
    resource_semantic_version: Option<String>,
    resource_owner: Option<String>,
    state_source_route_identity: Option<String>,
    state_source: Option<&'static str>,
    state_scope: Option<&'static str>,
    state_authorization: Option<String>,
    action_source: Option<&'static str>,
    action_target: Option<String>,
    action_authorization: Option<String>,
    forwarding: Vec<String>,
}

#[derive(Debug, Serialize)]
struct ComponentInputConsumerDiagnostic {
    instance_path: String,
    input: String,
    kind: &'static str,
    source_ordinal: u32,
    state_binding_identity: Option<String>,
    state_source_route_identity: Option<String>,
    state_source: Option<&'static str>,
    state_projection: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct ComponentActionConsumerDiagnostic {
    instance_path: String,
    input: String,
    source_ordinal: u32,
    binding_identity: String,
    value_identity: String,
    authorization_identity: String,
    source: &'static str,
    target: Option<String>,
    event: &'static str,
}

fn prepared_root_diagnostics<'a>(
    snapshot: &'a PackageSnapshot,
    input_budget: &mut ComponentInputDiagnosticBudget,
) -> Result<Vec<PreparedDocumentDiagnostic<'a>>, serde_json::Error> {
    let mut roots = Vec::new();
    if let Some(manifest) = snapshot.root_manifest() {
        for surface in &manifest.surfaces {
            if let Some(prepared) = surface.prepared_document() {
                roots.push(PreparedDocumentDiagnostic::from_prepared(
                    snapshot,
                    prepared,
                    input_budget,
                )?);
            }
        }
    }
    // Surface roles stay distinct even when they share a document. Only
    // skip a redundant headless entry, before instantiation and charging.
    if let Some(prepared) = snapshot
        .headless_entry()
        .and_then(PackageEntryDocument::prepared_document)
        && !roots
            .iter()
            .any(|root| root.logical_path == prepared.logical_path())
    {
        roots.push(PreparedDocumentDiagnostic::from_prepared(
            snapshot,
            prepared,
            input_budget,
        )?);
    }
    Ok(roots)
}

impl<'a> PreparedDocumentDiagnostic<'a> {
    fn from_prepared(
        snapshot: &PackageSnapshot,
        prepared: &'a PreparedDocument,
        input_budget: &mut ComponentInputDiagnosticBudget,
    ) -> Result<Self, serde_json::Error> {
        let stats = prepared.stats();
        let diagnostics = prepared_component_diagnostics(snapshot, prepared, input_budget)?;
        Ok(Self {
            logical_path: prepared.logical_path(),
            component_instances: stats.component_instances,
            referenced_definitions: stats.referenced_definitions,
            expanded_nodes: stats.expanded_nodes,
            maximum_nesting_depth: stats.maximum_nesting_depth,
            resource_reference_values: stats.resource_reference_values,
            state_reference_values: stats.state_reference_values,
            state_consumer_bindings: stats.state_consumer_bindings,
            action_reference_values: stats.action_reference_values,
            action_event_bindings: stats.action_event_bindings,
            instance_paths: prepared.logical_instance_paths(),
            inputs: diagnostics.inputs,
            consumers: diagnostics.consumers,
            action_consumers: diagnostics.action_consumers,
            projections: diagnostics.projections,
            projected_nodes: diagnostics.projected_nodes,
            fallback_nodes: diagnostics.fallback_nodes,
            matching_mode: diagnostics.matching_mode,
            root_style_owner: diagnostics.root_style_owner,
            style_scope_definitions: diagnostics.style_scope_definitions,
            style_scope_instances: diagnostics.style_scope_instances,
            style_owned_nodes: diagnostics.style_owned_nodes,
            resource_usages: diagnostics.resource_usages,
        })
    }
}

impl<'a> PackageGraphDiagnostic<'a> {
    fn from_snapshot(snapshot: &'a PackageSnapshot) -> Result<Self, serde_json::Error> {
        let mut input_budget = ComponentInputDiagnosticBudget::default();
        for package in snapshot.packages() {
            for component in package.components() {
                input_budget
                    .declarations(component.inputs())
                    .map_err(diagnostic_budget_json_error)?;
            }
        }
        for definition in snapshot.components().definitions() {
            input_budget
                .declarations(definition.inputs())
                .map_err(diagnostic_budget_json_error)?;
            for slot in definition.slots() {
                input_budget
                    .add(512)
                    .map_err(diagnostic_budget_json_error)?;
                input_budget
                    .string_len(slot.fallback_version().len())
                    .map_err(diagnostic_budget_json_error)?;
            }
        }
        let prepared_root_documents = prepared_root_diagnostics(snapshot, &mut input_budget)?;
        Ok(Self {
            snapshot_generation: snapshot.generation.get(),
            root_package_id: snapshot.root_package().id.as_str(),
            package_count: snapshot.packages.len(),
            dependency_first_packages: snapshot
                .packages
                .iter()
                .map(|package| PackageDiagnostic {
                    id: package.id.as_str(),
                    kind: package.kind,
                    version: package.version.as_ref().map(ToString::to_string),
                    logical_location: &package.logical_location,
                    source_schema: package.schema,
                    compatibility_normalized: package.compatibility_normalized,
                    dependencies: package
                        .dependencies
                        .iter()
                        .map(|dependency| DependencyDiagnostic {
                            alias: dependency.alias.as_str(),
                            target: dependency.target.as_str(),
                        })
                        .collect(),
                    component_exports: package
                        .components
                        .iter()
                        .map(|export| ComponentExportDiagnostic {
                            name: export.name().as_str(),
                            source: export.source(),
                            inputs: input_declaration_diagnostics(export.inputs()),
                            slots: export
                                .slots()
                                .iter()
                                .map(|slot| ComponentSlotDeclarationDiagnostic {
                                    name: slot.name().as_str().to_owned(),
                                    required: slot.required(),
                                })
                                .collect(),
                            styles: export
                                .styles()
                                .iter()
                                .map(ComponentStylesheetPath::as_str)
                                .collect(),
                            resources: export
                                .resources()
                                .iter()
                                .map(|resource| ComponentResourceDeclarationDiagnostic {
                                    name: resource.name().as_str(),
                                    resource_type: resource.kind().as_str(),
                                    source: resource.source().as_str(),
                                })
                                .collect(),
                        })
                        .collect(),
                })
                .collect(),
            component_definition_count: snapshot.components.definitions().len(),
            dependency_first_components: snapshot
                .components
                .dependency_first_order()
                .iter()
                .filter_map(|key| {
                    let definition = snapshot.components.definition(key)?;
                    let identity = snapshot.component_definition_id(key)?;
                    Some(ComponentDefinitionDiagnostic {
                        identity: identity.deterministic_string(),
                        source: definition.logical_source().to_owned(),
                        source_nodes: definition.source_node_count(),
                        inputs: input_declaration_diagnostics(definition.inputs()),
                        slots: definition
                            .slots()
                            .iter()
                            .map(|slot| ComponentSlotDefinitionDiagnostic {
                                name: slot.declaration().name().as_str().to_owned(),
                                required: slot.declaration().required(),
                                source_ordinal: slot.source_ordinal(),
                                fallback_nodes: slot.fallback_node_count(),
                                fallback_version: slot.fallback_version().to_owned(),
                            })
                            .collect(),
                        resolved_references: definition
                            .resolved_references()
                            .iter()
                            .map(|(reference, target)| ComponentReferenceDiagnostic {
                                reference: reference.deterministic_string(),
                                target: target.deterministic_string(),
                            })
                            .collect(),
                        stylesheets: snapshot
                            .component_styles()
                            .associations_for(key)
                            .iter()
                            .map(|association| ComponentStylesheetAssociationDiagnostic {
                                identity: association.deterministic_id(snapshot.generation()),
                                source_identity: association
                                    .source()
                                    .deterministic_id(snapshot.generation()),
                                path: association.source().path().to_string(),
                                ordinal: association.ordinal(),
                            })
                            .collect(),
                        resources: snapshot
                            .component_resources()
                            .associations()
                            .iter()
                            .filter(|association| association.definition() == key)
                            .map(|association| ComponentResourceAssociationDiagnostic {
                                identity: association.deterministic_id(snapshot.generation()),
                                source_identity: association
                                    .source()
                                    .id()
                                    .deterministic_string(snapshot.generation()),
                                name: association.name().to_string(),
                                resource_type: association.source().kind().as_str(),
                                path: association.source().path().to_string(),
                                ordinal: association.ordinal(),
                            })
                            .collect(),
                    })
                })
                .collect(),
            component_stylesheet_sources: snapshot
                .component_styles()
                .sources()
                .iter()
                .map(|source| ComponentStylesheetSourceDiagnostic {
                    identity: source.deterministic_id(snapshot.generation()),
                    package_id: source.package_id().to_string(),
                    path: source.path().to_string(),
                    semantic_version: source.semantic_version().deterministic_string().to_owned(),
                    bytes: source.bytes(),
                    parsed_rules: source.parsed_rule_count(),
                    selectors: source.selector_count(),
                })
                .collect(),
            component_raster_sources: snapshot
                .component_resources()
                .sources()
                .iter()
                .filter_map(|source| {
                    source
                        .raster()
                        .map(|raster| ComponentRasterSourceDiagnostic {
                            identity: raster.id().deterministic_string(snapshot.generation()),
                            package_id: raster.package_id().to_string(),
                            path: raster.path().to_string(),
                            semantic_version: raster
                                .semantic_version()
                                .deterministic_string()
                                .to_owned(),
                            format: raster.format().as_str(),
                            encoded_bytes: raster.encoded_bytes(),
                            width: raster.width(),
                            height: raster.height(),
                            decoded_bytes: raster.decoded_bytes(),
                        })
                })
                .collect(),
            component_svg_sources: snapshot
                .component_resources()
                .sources()
                .iter()
                .filter_map(|source| {
                    source.svg().map(|svg| {
                        let view_box = svg.view_box();
                        let statistics = svg.statistics();
                        ComponentSvgSourceDiagnostic {
                            identity: svg.id().deterministic_string(snapshot.generation()),
                            package_id: svg.package_id().to_string(),
                            path: svg.path().to_string(),
                            semantic_version: svg
                                .semantic_version()
                                .deterministic_string()
                                .to_owned(),
                            encoded_bytes: svg.encoded_bytes(),
                            intrinsic_width: svg.width(),
                            intrinsic_height: svg.height(),
                            view_box: [view_box.x, view_box.y, view_box.width, view_box.height],
                            node_count: statistics.node_count,
                            maximum_depth: statistics.maximum_depth,
                            path_segment_count: statistics.path_segment_count,
                        }
                    })
                })
                .collect(),
            surface_resource_associations: snapshot
                .component_resources()
                .surface_associations()
                .iter()
                .map(|association| SurfaceResourceAssociationDiagnostic {
                    identity: association.deterministic_id(snapshot.generation()),
                    owner: association.owner().deterministic_string(),
                    source_identity: association
                        .source()
                        .id()
                        .deterministic_string(snapshot.generation()),
                    name: association.name().to_string(),
                    resource_type: association.source().kind().as_str(),
                    path: association.source().path().to_string(),
                    ordinal: association.ordinal(),
                })
                .collect(),
            surface_state_reference_authorizations: snapshot
                .root_manifest()
                .into_iter()
                .flat_map(|manifest| manifest.surfaces.iter())
                .flat_map(SurfaceTemplate::state_references)
                .map(
                    |authorization| SurfaceStateReferenceAuthorizationDiagnostic {
                        identity: authorization.deterministic_id(snapshot.generation()),
                        owner: authorization.owner().deterministic_string(),
                        name: authorization.name().to_string(),
                        source: authorization.source().as_str(),
                        scope: authorization.scope().as_str(),
                        value_type: authorization.value_type().as_str(),
                        ordinal: authorization.ordinal(),
                    },
                )
                .collect(),
            surface_action_reference_authorizations: snapshot
                .root_manifest()
                .into_iter()
                .flat_map(|manifest| manifest.surfaces.iter())
                .flat_map(SurfaceTemplate::action_references)
                .map(
                    |authorization| SurfaceActionReferenceAuthorizationDiagnostic {
                        identity: authorization.deterministic_id(snapshot.generation()),
                        owner: authorization.owner().deterministic_string(),
                        name: authorization.name().to_string(),
                        source: authorization.action().as_str(),
                        target: authorization.target().as_str().map(ToOwned::to_owned),
                        target_category: authorization.target().category(),
                        ordinal: authorization.ordinal(),
                    },
                )
                .collect(),
            component_resource_totals: {
                let totals = snapshot.component_resources().totals();
                ComponentResourceTotalsDiagnostic {
                    sources: totals.source_count,
                    reads: totals.source_read_count,
                    decodes: totals.source_decode_count,
                    svg_parses: totals.source_parse_count,
                    associations: totals.association_count,
                    encoded_bytes: totals.encoded_bytes,
                    decoded_bytes: totals.decoded_bytes,
                    svg_nodes: totals.svg_node_count,
                    svg_path_segments: totals.svg_path_segment_count,
                    secondary_filesystem_reads: totals
                        .svg_resolver_statistics
                        .secondary_filesystem_reads,
                    data_image_decodes: totals.svg_resolver_statistics.data_image_decodes,
                    font_queries: totals
                        .svg_resolver_statistics
                        .font_selection_calls
                        .saturating_add(totals.svg_resolver_statistics.font_fallback_calls),
                    network_attempts: totals.svg_resolver_statistics.network_attempts,
                }
            },
            prepared_root_documents,
        })
    }
}

#[derive(Default)]
struct ComponentInputDiagnosticBudget {
    bytes: u64,
}

impl ComponentInputDiagnosticBudget {
    fn failure() -> PackageLoadError {
        PackageLoadError::new(
            PackageErrorKind::ComponentInputDiagnosticLimit,
            format!(
                "component input diagnostics exceed the {MAX_CANDIDATE_BYTES}-byte conservative payload budget"
            ),
        )
    }

    fn add(&mut self, bytes: u64) -> Result<(), PackageLoadError> {
        let next = self
            .bytes
            .checked_add(bytes)
            .filter(|next| *next <= MAX_CANDIDATE_BYTES)
            .ok_or_else(Self::failure)?;
        self.bytes = next;
        Ok(())
    }

    fn string_len(&mut self, bytes: usize) -> Result<(), PackageLoadError> {
        // One input byte may become a six-byte JSON Unicode escape. Include
        // quotes and charge repeated values/versions on every emitted record.
        let escaped = u64::try_from(bytes)
            .ok()
            .and_then(|bytes| bytes.checked_mul(6))
            .and_then(|bytes| bytes.checked_add(2))
            .ok_or_else(Self::failure)?;
        self.add(escaped)
    }

    fn declarations(
        &mut self,
        inputs: &[ComponentInputDeclaration],
    ) -> Result<(), PackageLoadError> {
        for input in inputs {
            self.add(512)?;
            self.string_len(input.name().as_str().len())?;
            if let Some(value) = input.default() {
                self.string_len(value.canonical_value().len())?;
            }
        }
        Ok(())
    }

    fn consumer_fields(
        &mut self,
        instance_path: &str,
        input: &str,
        state_binding_identity: Option<&str>,
        state_source_route_identity: Option<&str>,
    ) -> Result<(), PackageLoadError> {
        self.add(512)?;
        self.string_len(instance_path.len())?;
        self.string_len(input.len())?;
        if let Some(identity) = state_binding_identity {
            self.string_len(identity.len())?;
        }
        if let Some(identity) = state_source_route_identity {
            self.string_len(identity.len())?;
        }
        Ok(())
    }

    fn instantiated(
        &mut self,
        document: &crate::component::InstantiatedDocument,
        generation: PackageSnapshotGeneration,
    ) -> Result<(), PackageLoadError> {
        for instance in &document.instances {
            self.add(512)?;
            self.string_len(instance.logical_path().len())?;
            self.string_len(instance.inputs().version().encoded_len())?;
            for input in instance.inputs().values() {
                self.add(1024)?;
                self.string_len(input.declaration().name().as_str().len())?;
                self.string_len(input.value().canonical_value().len())?;
                match input.value() {
                    crate::ComponentInputValue::StateReference(value) => {
                        self.string_len(value.source_route_identity().len())?;
                        self.string_len(value.authorization().deterministic_id(generation).len())?;
                        for hop in value.forwarding_provenance() {
                            self.string_len(hop.len())?;
                        }
                    }
                    crate::ComponentInputValue::ResourceReference(value) => {
                        self.string_len(
                            value.source().id().deterministic_string(generation).len(),
                        )?;
                        self.string_len(
                            value
                                .source()
                                .semantic_version()
                                .deterministic_string()
                                .len(),
                        )?;
                        self.string_len(value.origin().owner_diagnostic().len())?;
                        for hop in value.forwarding_provenance() {
                            self.string_len(hop.len())?;
                        }
                    }
                    crate::ComponentInputValue::ActionReference(value) => {
                        self.string_len(value.authorization().deterministic_id(generation).len())?;
                        if let Some(target) = value.target().as_str() {
                            self.string_len(target.len())?;
                        }
                        for hop in value.forwarding_provenance() {
                            self.string_len(hop.len())?;
                        }
                    }
                    _ => {}
                }
            }
        }
        let instance_paths: BTreeMap<_, _> = document
            .instances
            .iter()
            .map(|instance| (instance.id(), instance.logical_path()))
            .collect();
        for consumer in &document.input_consumers {
            self.consumer_fields(
                instance_paths
                    .get(consumer.instance_id())
                    .copied()
                    .unwrap_or("unknown-component-instance"),
                consumer.input().as_str(),
                consumer.state_binding_id(),
                consumer
                    .state_reference()
                    .map(|reference| reference.source_route_identity()),
            )?;
        }
        for consumer in &document.action_consumers {
            self.add(1024)?;
            self.string_len(
                instance_paths
                    .get(consumer.instance_id())
                    .copied()
                    .unwrap_or("unknown-component-instance")
                    .len(),
            )?;
            self.string_len(consumer.input().as_str().len())?;
            self.string_len(consumer.binding_id().len())?;
            self.string_len(consumer.action_reference().deterministic_id().len())?;
            self.string_len(
                consumer
                    .action_reference()
                    .authorization()
                    .deterministic_id(generation)
                    .len(),
            )?;
            if let Some(target) = consumer.action_reference().target().as_str() {
                self.string_len(target.len())?;
            }
        }
        for usage in &document.resource_usages {
            self.add(512)?;
            self.string_len(usage.id().deterministic_string().len())?;
            self.string_len(usage.instance().deterministic_string().len())?;
            self.string_len(usage.origin().deterministic_id(generation).len())?;
            self.string_len(usage.origin().name().as_str().len())?;
            self.string_len(usage.source().path().as_str().len())?;
            self.string_len(usage.origin().owner_diagnostic().len())?;
            if let Some(identity) = usage.input_value_id() {
                self.string_len(identity.len())?;
            }
        }
        for projection in &document.slot_projections {
            self.add(512)?;
            self.string_len(projection.version().encoded_len())?;
            self.string_len(projection.id().deterministic_string().len())?;
            self.string_len(
                projection
                    .id()
                    .slot_definition()
                    .deterministic_string()
                    .len(),
            )?;
            self.string_len(projection.source().deterministic_string().len())?;
        }
        for node in &document.projected_nodes {
            self.add(256)?;
            self.string_len(node.projection_id().deterministic_string().len())?;
            self.string_len(node.caller().deterministic_string().len())?;
        }
        for node in &document.fallback_nodes {
            self.add(256)?;
            self.string_len(node.projection_id().deterministic_string().len())?;
            self.string_len(node.instance_id().deterministic_string().len())?;
        }
        Ok(())
    }
}

fn diagnostic_budget_json_error(error: PackageLoadError) -> serde_json::Error {
    serde_json::Error::io(std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

fn input_declaration_diagnostics(
    declarations: &[ComponentInputDeclaration],
) -> Vec<ComponentInputDeclarationDiagnostic> {
    declarations
        .iter()
        .map(|declaration| ComponentInputDeclarationDiagnostic {
            name: declaration.name().to_string(),
            input_type: declaration.input_type().as_str(),
            required: declaration.required(),
            default: declaration
                .default()
                .map(crate::ComponentInputValue::canonical_string),
            resource_types: declaration
                .resource_types()
                .into_iter()
                .flat_map(ComponentResourceKindSet::canonical_kinds)
                .map(ComponentResourceKind::as_str)
                .collect(),
            state_value_type: declaration
                .state_value_type()
                .map(ComponentStateValueType::as_str),
        })
        .collect()
}

struct PreparedComponentDiagnostics {
    inputs: Vec<ComponentInstanceInputDiagnostic>,
    consumers: Vec<ComponentInputConsumerDiagnostic>,
    action_consumers: Vec<ComponentActionConsumerDiagnostic>,
    projections: Vec<ComponentSlotProjectionDiagnostic>,
    projected_nodes: Vec<ProjectedNodeDiagnostic>,
    fallback_nodes: Vec<FallbackNodeDiagnostic>,
    matching_mode: &'static str,
    root_style_owner: String,
    style_scope_definitions: Vec<String>,
    style_scope_instances: Vec<String>,
    style_owned_nodes: Vec<StyleOwnedNodeDiagnostic>,
    resource_usages: Vec<ComponentResourceUsageDiagnostic>,
}

fn prepared_component_diagnostics(
    snapshot: &PackageSnapshot,
    prepared: &PreparedDocument,
    input_budget: &mut ComponentInputDiagnosticBudget,
) -> Result<PreparedComponentDiagnostics, serde_json::Error> {
    let Ok(instantiated) = snapshot.instantiate_document(
        prepared,
        0,
        structural_document_config("htm-local://diagnostic/root.html"),
    ) else {
        return Ok(PreparedComponentDiagnostics {
            inputs: Vec::new(),
            consumers: Vec::new(),
            action_consumers: Vec::new(),
            projections: Vec::new(),
            projected_nodes: Vec::new(),
            fallback_nodes: Vec::new(),
            matching_mode: "invalid",
            root_style_owner: "invalid".to_owned(),
            style_scope_definitions: Vec::new(),
            style_scope_instances: Vec::new(),
            style_owned_nodes: Vec::new(),
            resource_usages: Vec::new(),
        });
    };
    input_budget
        .instantiated(&instantiated, snapshot.generation())
        .map_err(diagnostic_budget_json_error)?;
    let matching_mode = instantiated.style_activation.as_str();
    let root_style_owner = instantiated
        .style_ownership
        .root_owner()
        .deterministic_string();
    let style_owned_nodes = instantiated
        .style_ownership
        .nodes()
        .map(|node| StyleOwnedNodeDiagnostic {
            dom_slot: node.dom_slot().as_u64(),
            dom_slot_generation: node.dom_slot_generation(),
            owner: node.owner().deterministic_string(),
            category: node.kind().as_str(),
        })
        .collect::<Vec<_>>();
    let style_scope_instances = instantiated
        .style_ownership
        .nodes()
        .filter_map(|node| match node.owner() {
            crate::style_owner::StyleOwnerId::RootDocument { .. } => None,
            owner => Some(format!(
                "selector-scope-instance:{}",
                owner.deterministic_string()
            )),
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let style_scope_definitions = instantiated
        .style_ownership
        .nodes()
        .filter_map(|node| match node.owner().definition() {
            crate::style_owner::StylesheetOwnerId::RootDocument => None,
            crate::style_owner::StylesheetOwnerId::ComponentDefinition(definition) => {
                Some(format!(
                    "selector-scope-definition:{}",
                    definition.deterministic_string()
                ))
            }
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let instance_paths: BTreeMap<_, _> = instantiated
        .instances
        .iter()
        .map(|instance| (instance.id().clone(), instance.logical_path().to_owned()))
        .collect();
    let inputs = instantiated
        .instances
        .iter()
        .map(|instance| ComponentInstanceInputDiagnostic {
            instance_path: instance.logical_path().to_owned(),
            semantic_version: instance
                .inputs()
                .version()
                .deterministic_string()
                .to_owned(),
            values: instance
                .inputs()
                .values()
                .iter()
                .map(|input| {
                    let resource = match input.value() {
                        crate::ComponentInputValue::ResourceReference(resource) => Some(resource),
                        _ => None,
                    };
                    let state_reference = match input.value() {
                        crate::ComponentInputValue::StateReference(reference) => Some(reference),
                        _ => None,
                    };
                    let action_reference = match input.value() {
                        crate::ComponentInputValue::ActionReference(reference) => Some(reference),
                        _ => None,
                    };
                    ComponentInputValueDiagnostic {
                        name: input.declaration().name().to_string(),
                        input_type: input.declaration().input_type().as_str(),
                        value: input.value().canonical_string(),
                        provenance: input.provenance(),
                        resource_source_identity: resource.map(|resource| {
                            resource
                                .source()
                                .id()
                                .deterministic_string(snapshot.generation())
                        }),
                        resource_semantic_version: resource.map(|resource| {
                            resource
                                .source()
                                .semantic_version()
                                .deterministic_string()
                                .to_owned()
                        }),
                        resource_owner: resource
                            .map(|resource| resource.origin().owner_diagnostic()),
                        state_source_route_identity: state_reference
                            .map(|reference| reference.source_route_identity().to_owned()),
                        state_source: state_reference.map(|reference| reference.source().as_str()),
                        state_scope: state_reference.map(|reference| reference.scope().as_str()),
                        state_authorization: state_reference.map(|reference| {
                            reference
                                .authorization()
                                .deterministic_id(snapshot.generation())
                        }),
                        action_source: action_reference
                            .map(|reference| reference.action().as_str()),
                        action_target: action_reference.and_then(|reference| {
                            reference.target().as_str().map(ToOwned::to_owned)
                        }),
                        action_authorization: action_reference.map(|reference| {
                            reference
                                .authorization()
                                .deterministic_id(snapshot.generation())
                        }),
                        forwarding: resource
                            .map(|resource| {
                                resource
                                    .forwarding_provenance()
                                    .iter()
                                    .map(ToString::to_string)
                                    .collect()
                            })
                            .or_else(|| {
                                state_reference.map(|reference| {
                                    reference
                                        .forwarding_provenance()
                                        .iter()
                                        .map(ToString::to_string)
                                        .collect()
                                })
                            })
                            .or_else(|| {
                                action_reference.map(|reference| {
                                    reference
                                        .forwarding_provenance()
                                        .iter()
                                        .map(ToString::to_string)
                                        .collect()
                                })
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect(),
        })
        .collect();
    let consumers = instantiated
        .input_consumers
        .iter()
        .map(|consumer| ComponentInputConsumerDiagnostic {
            instance_path: instance_paths
                .get(consumer.instance_id())
                .cloned()
                .unwrap_or_else(|| "unknown-component-instance".to_owned()),
            input: consumer.input().to_string(),
            kind: consumer.kind().as_str(),
            source_ordinal: consumer.template_source_ordinal(),
            state_binding_identity: consumer.state_binding_id().map(str::to_owned),
            state_source_route_identity: consumer
                .state_reference()
                .map(|reference| reference.source_route_identity().to_owned()),
            state_source: consumer
                .state_reference()
                .map(|reference| reference.source().as_str()),
            state_projection: consumer
                .state_reference()
                .map(|reference| reference.value_type().as_str()),
        })
        .collect();
    let action_consumers = instantiated
        .action_consumers
        .iter()
        .map(|consumer| {
            let reference = consumer.action_reference();
            ComponentActionConsumerDiagnostic {
                instance_path: instance_paths
                    .get(consumer.instance_id())
                    .cloned()
                    .unwrap_or_else(|| "unknown-component-instance".to_owned()),
                input: consumer.input().to_string(),
                source_ordinal: consumer.template_source_ordinal(),
                binding_identity: consumer.binding_id().to_owned(),
                value_identity: reference.deterministic_id().to_owned(),
                authorization_identity: reference
                    .authorization()
                    .deterministic_id(snapshot.generation()),
                source: reference.action().as_str(),
                target: reference.target().as_str().map(ToOwned::to_owned),
                event: "primary-pointer-activation",
            }
        })
        .collect();
    let resource_usages = instantiated
        .resource_usages
        .iter()
        .map(|usage| ComponentResourceUsageDiagnostic {
            identity: usage.id().deterministic_string().to_owned(),
            instance: usage.instance().deterministic_string(),
            dom_slot: usage.node_slot().as_u64(),
            association: usage.origin().deterministic_id(snapshot.generation()),
            name: usage.origin().name().to_string(),
            resource_type: usage.source().kind().as_str(),
            source: usage.source().path().to_string(),
            source_ordinal: usage.template_source_ordinal(),
            original_owner: usage.origin().owner_diagnostic(),
            input_value: usage.input_value_id().map(str::to_owned),
        })
        .collect();
    let projections = instantiated
        .slot_projections
        .iter()
        .map(|projection| ComponentSlotProjectionDiagnostic {
            identity: projection.id().deterministic_string(),
            slot_definition: projection.id().slot_definition().deterministic_string(),
            outcome: projection.outcome().as_str(),
            caller: projection.source().deterministic_string(),
            assigned_nodes: projection.assigned_node_count(),
            fallback_nodes: projection.fallback_node_count(),
            semantic_version: projection.version().deterministic_string().to_owned(),
        })
        .collect();
    let projected_nodes = instantiated
        .projected_nodes
        .iter()
        .map(|node| ProjectedNodeDiagnostic {
            projection: node.projection_id().deterministic_string(),
            caller: node.caller().deterministic_string(),
            caller_source_ordinal: node.caller_source_ordinal(),
            projected_node_ordinal: node.projected_node_ordinal(),
            dom_slot: node.dom_slot().as_u64(),
            dom_slot_generation: node.dom_slot_generation(),
        })
        .collect();
    let fallback_nodes = instantiated
        .fallback_nodes
        .iter()
        .map(|node| FallbackNodeDiagnostic {
            projection: node.projection_id().deterministic_string(),
            instance: node.instance_id().deterministic_string(),
            fallback_source_ordinal: node.fallback_source_ordinal(),
            dom_slot: node.dom_slot().as_u64(),
            dom_slot_generation: node.dom_slot_generation(),
        })
        .collect();
    Ok(PreparedComponentDiagnostics {
        inputs,
        consumers,
        action_consumers,
        projections,
        projected_nodes,
        fallback_nodes,
        matching_mode,
        root_style_owner,
        style_scope_definitions,
        style_scope_instances,
        style_owned_nodes,
        resource_usages,
    })
}

#[cfg(test)]
mod input_diagnostic_budget_tests;
