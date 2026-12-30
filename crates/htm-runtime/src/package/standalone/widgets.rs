//! Inline definitions are metadata in the checked HTML tree. Only normalized
//! component nodes, never declarations, are copied into a live document.
use super::*;
use crate::component::{
    ComponentDefinitionKey, ComponentReference, InlineDefinitionMetadata,
    UnresolvedComponentDefinition, normalize_definition, parse_component_input_literal,
    parse_slot_element_name,
};
use blitz_dom::ElementData;

const TEMPLATE: &str = "data-htm-component";
const REQUIRED: &str = "data-htm-required";

fn attr<'a>(e: &'a ElementData, name: &str) -> Option<&'a str> {
    e.attr(blitz_dom::LocalName::from(name))
}

fn typed_image_src(e: &ElementData) -> Option<&str> {
    attr(e, "src").filter(|src| src.starts_with("input:"))
}

struct AuthoredTag {
    kind: &'static str,
    start: usize,
    // Unlike local images, these are not tracked by the file request ledger.
    input_src: Option<Box<str>>,
}

#[derive(Default)]
pub(super) struct Markup {
    // Track directives rather than trying to reimplement HTML's element stack.
    open: Vec<(&'static str, usize)>,
    button_open: bool,
    tags: Vec<AuthoredTag>,
    definitions: BTreeMap<ComponentName, usize>,
}

fn directive(name: &str) -> Option<&'static str> {
    ["template", "htm-input", "htm-use", "slot"]
        .into_iter()
        .find(|s| *s == name)
}

impl Markup {
    pub(super) fn in_template(&self) -> bool {
        matches!(self.open.first(), Some(("template", _)))
    }

    pub(super) fn start(&mut self, tag: &Tag, start: usize) -> Result<(), PackageLoadError> {
        let name = tag.name.as_str();
        let Some(kind) = directive(name) else {
            if name == "style" && self.in_template() {
                self.tags.push(AuthoredTag {
                    kind: "style",
                    start,
                    input_src: None,
                });
            }
            if name == "img"
                && self.in_template()
                && let Some(src) = tag_attr(tag, "src").filter(|src| src.starts_with("input:"))
            {
                self.tags.push(AuthoredTag {
                    kind: "img",
                    start,
                    input_src: Some(src.into()),
                });
            }
            if name == "button" {
                // The HTML parser silently auto-closes a button when the next
                // one starts. Reject that ambiguity before checking the DOM.
                if self.button_open || tag.self_closing {
                    return Err(invalid(
                        "close each button with </button> before opening another",
                    ));
                }
                if self.open.iter().any(|(tag, _)| *tag == "htm-use") {
                    return Err(invalid(
                        "do not project buttons into a widget; pass an action-reference input instead",
                    ));
                }
                self.button_open = true;
            }
            return Ok(());
        };
        if tag.self_closing {
            return Err(invalid(format!("close <{kind}> explicitly with </{kind}>")));
        }
        if self.open.len() >= crate::adapter::MAX_DOM_DEPTH {
            return Err(invalid("widget markup exceeds the document nesting limit"));
        }
        match kind {
            "template" => {
                if !self.open.is_empty() || tag.attrs.len() != 1 {
                    return Err(invalid(
                        "use a top-level <template data-htm-component=\"name-here\"> in head",
                    ));
                }
                let name = ComponentName::parse(
                    tag_attr(tag, TEMPLATE)
                        .ok_or_else(|| invalid("template needs data-htm-component"))?,
                )?;
                if self.definitions.insert(name.clone(), start).is_some() {
                    return Err(invalid(format!("duplicate widget definition `{name}`")));
                }
                if self.definitions.len() > MAX_COMPONENT_EXPORTS_PER_PACKAGE {
                    return Err(invalid("at most 256 widget definitions per entry"));
                }
            }
            "htm-input" | "slot" if !self.in_template() => {
                return Err(invalid(format!("place <{kind}> in a widget definition")));
            }
            "htm-use" => {
                for attribute in &tag.attrs {
                    let key = attribute.name.local.as_str();
                    if !matches!(key, "component" | "slot") && !key.starts_with("input-") {
                        return Err(invalid(format!(
                            "remove `{key}`: htm-use accepts component, input-* and slot; style an enclosing element instead"
                        )));
                    }
                }
                let target = tag_attr(tag, "component")
                    .ok_or_else(|| invalid("htm-use needs a component name"))?;
                ComponentReference::parse(target)?;
            }
            _ => {}
        }
        self.tags.push(AuthoredTag {
            kind,
            start,
            input_src: None,
        });
        self.open.push((kind, start));
        Ok(())
    }

    pub(super) fn end(&mut self, name: &str) -> Result<(), PackageLoadError> {
        if name == "button" {
            self.button_open = false;
        }
        if name == "template" && self.button_open {
            return Err(invalid("close the widget's button with </button>"));
        }
        if let Some(kind) = directive(name)
            && self.open.pop().map(|s| s.0) != Some(kind)
        {
            return Err(invalid(format!(
                "unexpected </{kind}>; check widget nesting"
            )));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CallSite {
    line: usize,
    column: usize,
    // External definitions carry their package identity, not a location
    // relative to the desktop HTML.
    definition: Option<(usize, usize)>,
}

impl CallSite {
    pub(crate) fn annotate(&self, name: &str, mut error: PackageLoadError) -> PackageLoadError {
        let definition = self.definition.map_or_else(String::new, |(line, column)| {
            format!(" (defined at {line}:{column})")
        });
        error.message = bounded_message(format!(
            "{}:{}: htm-use `{name}`{definition}: {}",
            self.line, self.column, error.message
        ));
        error
    }
}

#[derive(Default)]
pub(super) struct Widgets {
    pub exports: Vec<ComponentExport>,
    pub definitions: Vec<UnresolvedComponentDefinition>,
    pub sites: BTreeMap<blitz_dom::NodeId, CallSite>,
    sheets: Vec<Arc<ComponentStylesheetSource>>,
    associations: Vec<ComponentStylesheetAssociation>,
    image_count: usize,
}

impl Widgets {
    pub fn styles(self, dependencies: ComponentStyleCatalog) -> ComponentStyleCatalog {
        if self.sheets.is_empty() {
            return dependencies;
        }
        let totals = ComponentStyleValidationTotals {
            source_count: dependencies.totals().source_count + self.sheets.len(),
            source_parse_count: dependencies.totals().source_parse_count + self.sheets.len(),
            association_count: dependencies.totals().association_count + self.associations.len(),
            // The HTML entry has already been charged once.
            ..dependencies.totals().clone()
        };
        ComponentStyleCatalog::new(
            dependencies
                .sources()
                .iter()
                .cloned()
                .chain(self.sheets)
                .collect(),
            dependencies
                .associations()
                .iter()
                .cloned()
                .chain(self.associations)
                .collect(),
            totals,
        )
    }
}

// Reconcile authored directives with the recovered tree before reading files.
// Source positions are calculated in one forward pass even for repeated uses.
impl Markup {
    pub(super) fn collect(
        &self,
        document: &HtmlDocument,
        source: &str,
        path: &str,
        owner: &PackageId,
        images: &mut images::Requests,
    ) -> Result<Widgets, PackageLoadError> {
        let mut widgets = Widgets::default();
        if let Some((kind, start)) = self.open.last() {
            return Err(located(
                source,
                *start,
                invalid(format!("missing </{kind}>")),
            ));
        }
        if self.tags.is_empty() {
            return Ok(widgets);
        }
        crate::component::validate_document_depth(document, owner, path)?;
        let mut tags = self.tags.iter();
        let mut templates = Vec::new();
        let mut pos = BTreeMap::new();
        let mut offsets = BTreeMap::new();
        let mut calls = Vec::new();
        let mut previous = 0;
        let (mut line, mut column) = (1, 1);
        let mut stack = vec![(document.root_node().id, false, false, false)];
        while let Some((id, mut definition, mut button, mut projected)) = stack.pop() {
            let node = document.get_node(id).expect("parsed node");
            if let Some(e) = node.element_data() {
                let tag = e.name.local.as_str();
                let input_src = if definition && tag == "img" {
                    typed_image_src(e)
                } else {
                    None
                };
                if directive(tag).is_some() || (definition && tag == "style") || input_src.is_some()
                {
                    let Some(authored) = tags.next().filter(|item| item.kind == tag) else {
                        return Err(invalid(
                            "HTML recovery moved a widget declaration; check the nesting",
                        ));
                    };
                    let start = authored.start;
                    if authored.input_src.as_deref() != input_src {
                        return Err(located(
                            source,
                            start,
                            invalid("HTML recovery moved a widget image; check the nesting"),
                        ));
                    }
                    let span = source
                        .get(previous..start)
                        .ok_or_else(|| invalid("invalid widget source range"))?;
                    for ch in span.chars() {
                        if ch == '\n' {
                            line += 1;
                            column = 1;
                        } else {
                            column += 1;
                        }
                    }
                    previous = start;
                    offsets.insert(id, start);
                    match tag {
                        "template" => {
                            let name = ComponentName::parse(attr(e, TEMPLATE).unwrap_or_default())?;
                            if self.definitions.get(&name) != Some(&start) || definition {
                                return Err(located(
                                    source,
                                    start,
                                    invalid("misplaced widget template"),
                                ));
                            }
                            pos.insert(name.clone(), (line, column));
                            templates.push((id, name));
                            definition = true;
                        }
                        "htm-use" => {
                            if button {
                                return Err(located(
                                    source,
                                    start,
                                    invalid("keep widgets outside button labels"),
                                ));
                            }
                            let reference = ComponentReference::parse(
                                attr(e, "component").unwrap_or_default(),
                            )?;
                            calls.push((id, reference, line, column));
                            projected = true;
                        }
                        "htm-input" | "style"
                            if !templates.last().is_some_and(|(slot, _)| {
                                definition && node.parent == Some(*slot)
                            }) =>
                        {
                            return Err(located(
                                source,
                                start,
                                invalid(
                                    "place inputs and styles directly at the start of a widget template",
                                ),
                            ));
                        }
                        _ => {}
                    }
                }
                if tag == "button" {
                    if projected || button {
                        return Err(invalid(
                            "keep controls outside projected content and button labels",
                        ));
                    }
                    button = true;
                }
            }
            stack.extend(
                node.children
                    .iter()
                    .rev()
                    .map(|child| (*child, definition, button, projected)),
            );
        }
        if let Some(AuthoredTag { kind, start, .. }) = tags.next() {
            return Err(located(
                source,
                *start,
                invalid(format!("HTML recovery discarded <{kind}>; check nesting")),
            ));
        }
        for (id, reference, line, column) in calls {
            let definition = if reference.alias().is_some() {
                None
            } else {
                Some(*pos.get(reference.name()).ok_or_else(|| {
                    invalid(format!(
                        "{line}:{column}: unknown widget `{reference}`; declare its template in head"
                    ))
                })?)
            };
            widgets.sites.insert(
                id,
                CallSite {
                    line,
                    column,
                    definition,
                },
            );
        }
        let context = Entry {
            document,
            source,
            path,
            owner,
            offsets,
        };
        for (id, name) in templates {
            widgets
                .declare(&context, id, &name, images)
                .map_err(|mut e| {
                    let (line, column) = pos[&name];
                    e.message = bounded_message(format!(
                        "widget `{name}` defined at {line}:{column}: {}",
                        e.message
                    ));
                    e
                })?;
        }
        Ok(widgets)
    }
}

struct Entry<'a> {
    document: &'a HtmlDocument,
    source: &'a str,
    path: &'a str,
    owner: &'a PackageId,
    offsets: BTreeMap<blitz_dom::NodeId, usize>,
}

fn input(e: &ElementData) -> Result<ComponentInputDeclaration, PackageLoadError> {
    let name = ComponentInputName::parse(
        attr(e, "name").ok_or_else(|| invalid("htm-input needs a name"))?,
    )?;
    let ty = ComponentInputType::parse(attr(e, "type").unwrap_or("string"))?;
    for attribute in e.attrs() {
        let key = attribute.name.local.as_str();
        if !matches!(
            key,
            "name" | "type" | "required" | "default" | "resource-types" | "value-type"
        ) {
            return Err(invalid(format!(
                "remove unsupported `{key}` on input `{name}`"
            )));
        }
    }
    if ty != ComponentInputType::StateReference && attr(e, "value-type").is_some() {
        return Err(invalid(format!(
            "remove value-type on input `{name}`; only state-reference inputs accept it"
        )));
    }
    if ty == ComponentInputType::ResourceReference {
        return declare_image_input(e, name);
    }
    if attr(e, "resource-types").is_some() {
        return Err(invalid(format!(
            "remove resource-types on input `{name}`; only resource-reference inputs accept it"
        )));
    }
    if ty == ComponentInputType::StateReference {
        if attr(e, "required") != Some("") || attr(e, "default").is_some() {
            return Err(invalid(format!(
                "state input `{name}` needs bare required and cannot have a default"
            )));
        }
        let requested = attr(e, "value-type");
        let value_type = ComponentStateValueType::PASSIVE
            .into_iter()
            .find(|ty| Some(ty.as_str()) == requested)
            .ok_or_else(|| {
                invalid(format!(
                    "state input `{name}` needs value-type=\"string\", \"number\" or \"token\""
                ))
            })?;
        return Ok(ComponentInputDeclaration::new(
            name,
            ty,
            true,
            None,
            None,
            Some(value_type),
        ));
    }
    if ty == ComponentInputType::ActionReference {
        if attr(e, "required") != Some("") || attr(e, "default").is_some() {
            return Err(invalid(format!(
                "action-reference input `{name}` needs bare required and cannot have a default"
            )));
        }
        return Ok(ComponentInputDeclaration::new(
            name, ty, true, None, None, None,
        ));
    }
    let default = match (attr(e, "required"), attr(e, "default")) {
        (Some(""), None) => None,
        (None, Some(text)) => Some(parse_component_input_literal(ty, text)?),
        _ => {
            return Err(invalid(format!(
                "input `{name}` needs exactly one of bare required or default=\"...\""
            )));
        }
    };
    Ok(ComponentInputDeclaration::new(
        name,
        ty,
        default.is_none(),
        default,
        None,
        None,
    ))
}

fn declare_image_input(
    e: &ElementData,
    name: ComponentInputName,
) -> Result<ComponentInputDeclaration, PackageLoadError> {
    if attr(e, "required") != Some("") || attr(e, "default").is_some() {
        return Err(invalid(format!(
            "image input `{name}` needs bare required and cannot have a default"
        )));
    }
    let mut kinds = BTreeSet::new();
    for word in attr(e, "resource-types")
        .unwrap_or_default()
        .split_ascii_whitespace()
    {
        let kind = match word {
            "raster" => ComponentResourceKind::Raster,
            "svg" => ComponentResourceKind::Svg,
            _ => {
                return Err(invalid(format!(
                    "image input `{name}`: unsupported resource type `{word}`; use raster or svg"
                )));
            }
        };
        if !kinds.insert(kind) {
            return Err(invalid(format!(
                "image input `{name}`: list `{word}` only once in resource-types"
            )));
        }
    }
    if kinds.is_empty() {
        return Err(invalid(format!(
            "image input `{name}` needs resource-types=\"raster\", \"svg\" or \"raster svg\""
        )));
    }
    Ok(ComponentInputDeclaration::new(
        name,
        ComponentInputType::ResourceReference,
        true,
        None,
        Some(ComponentResourceKindSet::new(kinds)),
        None,
    ))
}

impl Widgets {
    fn declare(
        &mut self,
        entry: &Entry<'_>,
        template: blitz_dom::NodeId,
        name: &ComponentName,
        images: &mut images::Requests,
    ) -> Result<(), PackageLoadError> {
        let document = entry.document;
        let mut inputs = Vec::new();
        let mut styles = Vec::new();
        let mut children = Vec::new();
        let mut prelude = true;
        let mut declaration_nodes = 0;
        for &id in &document.get_node(template).unwrap().children {
            let node = document.get_node(id).unwrap();
            let tag = node.element_data().map(|e| e.name.local.as_str());
            let here = |e| located(entry.source, entry.offsets[&id], e);
            match tag {
                Some("htm-input") => {
                    if !prelude || !styles.is_empty() || !node.children.is_empty() {
                        return Err(here(invalid(
                            "place empty htm-input declarations before styles and content",
                        )));
                    }
                    if inputs.len() == MAX_COMPONENT_INPUTS {
                        return Err(here(invalid("at most 64 inputs per widget")));
                    }
                    let declaration = input(node.element_data().unwrap()).map_err(here)?;
                    if inputs
                        .iter()
                        .any(|i: &ComponentInputDeclaration| i.name() == declaration.name())
                    {
                        return Err(here(invalid(format!(
                            "duplicate input `{}`",
                            declaration.name()
                        ))));
                    }
                    declaration_nodes += 1;
                    inputs.push(declaration);
                }
                Some("style") => {
                    if !prelude || !node.element_data().unwrap().attrs().is_empty() {
                        return Err(here(invalid(
                            "use plain widget style blocks before content",
                        )));
                    }
                    let path = self
                        .add_style(entry, name, styles.len(), &node.text_content())
                        .map_err(here)?;
                    // A style element can only have raw text children.
                    declaration_nodes += 1 + node.children.len();
                    styles.push(path);
                }
                _ => {
                    let ignorable = matches!(&node.data, NodeData::Comment { .. })
                        || matches!(&node.data, NodeData::Text(t) if t.content.trim().is_empty());
                    prelude &= ignorable;
                    children.push(id);
                }
            }
        }
        let mut slots = Vec::new();
        let mut resources = Vec::new();
        let mut stack: Vec<_> = children.iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            let node = document.get_node(id).unwrap();
            if let Some(e) = node.element_data() {
                match e.name.local.as_str() {
                    "slot" => {
                        let slot = parse_slot_element_name(e, entry.owner, entry.path, true)?;
                        if slots.len() == MAX_COMPONENT_SLOTS {
                            return Err(invalid("at most 32 slots per widget"));
                        }
                        if slots
                            .iter()
                            .any(|s: &ComponentSlotDeclaration| s.name() == &slot)
                        {
                            return Err(invalid(format!("duplicate widget slot `{slot}`")));
                        }
                        slots.push(ComponentSlotDeclaration::new(
                            slot,
                            attr(e, REQUIRED).is_some(),
                        ));
                    }
                    "img" => {
                        // A typed input belongs to the caller, not this definition's
                        // local files. normalize_definition checks the name and type.
                        if typed_image_src(e).is_some() {
                            continue;
                        }
                        let path = images.claim(e)?;
                        if !resources
                            .iter()
                            .any(|r: &ComponentResourceDeclaration| r.source().as_str() == path)
                        {
                            if resources.len() == MAX_COMPONENT_RESOURCE_DECLARATIONS
                                || self.image_count
                                    == MAX_COMPONENT_RESOURCE_ASSOCIATIONS_PER_PACKAGE
                            {
                                return Err(invalid(
                                    "at most 32 distinct images per widget and 4096 widget associations per entry",
                                ));
                            }
                            resources.push(ComponentResourceDeclaration::new(
                                ComponentResourceName::parse(&format!(
                                    "image-{}",
                                    resources.len()
                                ))?,
                                images.kind(path),
                                ComponentResourcePath::new(path.to_owned()),
                            ));
                            self.image_count += 1;
                        }
                    }
                    _ => {}
                }
            }
            stack.extend(node.children.iter().rev().copied());
        }
        let export = ComponentExport::new(
            name.clone(),
            entry.path.to_owned(),
            inputs,
            slots,
            styles,
            resources,
        );
        let expected = ExpectedComponentDefinition {
            inputs: export.inputs().into(),
            slots: export.slots().into(),
            resources: export.resources().into(),
        };
        let definition = normalize_definition(
            document,
            &children,
            entry.owner,
            entry.path,
            name,
            &expected,
            Some(InlineDefinitionMetadata {
                declaration_nodes,
                sites: &self.sites,
            }),
        )?;
        self.exports.push(export);
        self.definitions.push(definition);
        Ok(())
    }

    fn add_style(
        &mut self,
        entry: &Entry<'_>,
        name: &ComponentName,
        ordinal: usize,
        css: &str,
    ) -> Result<ComponentStylesheetPath, PackageLoadError> {
        if ordinal == MAX_COMPONENT_STYLESHEETS
            || self.sheets.len() == MAX_COMPONENT_STYLESHEET_FILES_PER_PACKAGE
        {
            return Err(invalid(
                "at most 16 scoped styles per widget and 64 per entry",
            ));
        }
        if css.len() as u64 > MAX_COMPONENT_STYLESHEET_BYTES {
            return Err(invalid("widget stylesheet exceeds 1 MiB"));
        }
        check_css(css, "widget CSS")?;
        // A logical source identity, never opened or watched as a file.
        let path = ComponentStylesheetPath::new(format!("{}#{name}:{ordinal}", entry.path));
        let parsed = prepare_component_author_stylesheet(css, path.as_str()).map_err(|e| {
            invalid(format!(
                "widget CSS {}:{}: {}",
                e.line + 1,
                e.column,
                e.message
            ))
        })?;
        let sheet = Arc::new(ComponentStylesheetSource::new(
            ComponentStylesheetSourceKey::new(entry.owner.clone(), path.clone()),
            ComponentStylesheetSemanticVersion::new(parsed.semantic_version()),
            parsed,
            css.len() as u64,
        ));
        self.associations.push(ComponentStylesheetAssociation::new(
            ComponentDefinitionKey::new(entry.owner.clone(), name.clone()),
            Arc::clone(&sheet),
            ordinal as u16,
        ));
        self.sheets.push(sheet);
        Ok(path)
    }
}
