//! Local library declarations become ordinary direct dependencies of the
//! standalone entry. They are metadata, never live DOM links.
use super::*;
use crate::component::{ComponentTemplateNode, validate_widget_inputs};

const ALIAS: &str = "data-htm-alias";
const PACKAGE: &str = "data-htm-package";

pub(super) fn relation(value: &str) -> bool {
    link_relation(value, "htm-library")
}

pub(super) struct Link {
    pub(super) start: usize,
    dependency: PackageDependency,
}

impl Link {
    pub(super) fn check_head(
        &self,
        element: &blitz_dom::ElementData,
        in_head: bool,
        source: &str,
    ) -> Result<(), PackageLoadError> {
        if !in_head
            || element.attr(blitz_dom::LocalName::from(ALIAS))
                != Some(self.dependency.alias.as_str())
            || element.attr(blitz_dom::LocalName::from(PACKAGE))
                != Some(self.dependency.expected_id.as_str())
            || element
                .attr(blitz_dom::local_name!("href"))
                .and_then(|value| local_path(value, MAX_PACKAGE_PATH_BYTES))
                != Some(&self.dependency.logical_path)
        {
            return Err(located(
                source,
                self.start,
                invalid("place each library link directly inside head"),
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Imports {
    pub(super) links: Vec<Link>,
}

impl Imports {
    pub(super) fn push(&mut self, tag: &Tag, start: usize) -> Result<(), PackageLoadError> {
        if self.links.len() >= MAX_DIRECT_DEPENDENCIES {
            return Err(PackageLoadError::new(
                PackageErrorKind::DirectDependencyLimit,
                format!("at most {MAX_DIRECT_DEPENDENCIES} direct library imports per entry"),
            ));
        }
        let (Some(href), Some(alias), Some(id)) = (
            tag_attr(tag, "href"),
            tag_attr(tag, ALIAS),
            tag_attr(tag, PACKAGE),
        ) else {
            return Err(invalid(
                "htm-library needs href, data-htm-alias and data-htm-package",
            ));
        };
        if tag.attrs.len() != 4 {
            return Err(invalid(
                "htm-library accepts only rel, href, data-htm-alias and data-htm-package",
            ));
        }
        let path = local_path(href, MAX_PACKAGE_PATH_BYTES).ok_or_else(|| {
            PackageLoadError::new(
                PackageErrorKind::InvalidDependencyPath,
                format!(
                    "use a relative library directory of at most {MAX_PACKAGE_PATH_BYTES} bytes, e.g. href=\"widgets\"; no parent segments, spaces or URL escapes"
                ),
            )
        })?;
        let alias = PackageAlias::parse(alias)?;
        if self.links.iter().any(|link| link.dependency.alias == alias) {
            return Err(PackageLoadError::new(
                PackageErrorKind::DuplicateAlias,
                format!(
                    "duplicate library alias `{alias}`; give each link a distinct data-htm-alias"
                ),
            ));
        }
        let dependency = PackageDependency {
            alias,
            expected_id: PackageId::parse(id)?,
            logical_path: validate_dependency_path(path)?,
        };
        self.links.push(Link { start, dependency });
        Ok(())
    }

    pub(super) fn dependencies(&self) -> Vec<PackageDependency> {
        self.links
            .iter()
            .map(|link| link.dependency.clone())
            .collect()
    }

    pub(super) fn at_link(
        &self,
        index: usize,
        source: &str,
        error: PackageLoadError,
    ) -> PackageLoadError {
        located(source, self.links[index].start, error)
    }
}

/// Package validation checks all exports against the package profile. Check
/// the narrower standalone contract only where a library is actually used.
/// Follow the definition graph, not just expanded nodes: an inactive slot
/// fallback and a call in an unused inline definition must be safe too.
pub(super) fn validate_widgets(
    catalog: &ComponentCatalog,
    entry: &ResolvedPackage,
    prepared: &PreparedDocument,
) -> Result<(), PackageLoadError> {
    if entry.dependencies().is_empty() {
        return Ok(());
    }
    let mut pending = prepared
        .referenced_definition_keys()
        .iter()
        .collect::<Vec<_>>();
    pending.extend(
        catalog
            .definitions()
            .iter()
            .filter(|d| d.key().package_id() == entry.id())
            .map(|d| d.key()),
    );
    let mut seen = BTreeSet::new();
    while let Some(key) = pending.pop() {
        if !seen.insert(key) {
            continue;
        }
        let definition = catalog
            .definition(key)
            .expect("catalog references were resolved");
        pending.extend(definition.dependencies());
        if key.package_id() == entry.id() {
            continue; // Its own markup was already checked by HTML admission.
        }
        validate_widget_inputs(key, definition.inputs())?;
        check_markup(definition.nodes(), Content::Ordinary).map_err(|mut error| {
            error.message = bounded_message(format!(
                "library widget `{key}`: content other than authorized action-buttons must be passive: {}",
                error.message
            ));
            error
                .in_package(key.package_id().to_string())
                .at(definition.logical_source())
        })?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Content {
    Ordinary,
    Projection,
    ButtonLabel,
}

fn check_markup(nodes: &[ComponentTemplateNode], content: Content) -> Result<(), PackageLoadError> {
    for node in nodes {
        let attributes = match node {
            ComponentTemplateNode::Text { .. } | ComponentTemplateNode::Comment { .. } => continue,
            ComponentTemplateNode::Slot { fallback, .. } => {
                check_markup(fallback, content)?;
                continue;
            }
            ComponentTemplateNode::Host { projections, .. } => {
                if matches!(content, Content::ButtonLabel) {
                    return Err(invalid("keep widgets outside button labels"));
                }
                // The callee is visited via definition.dependencies(). The
                // projections are still authored by this library.
                for projection in projections.iter() {
                    check_markup(projection.assigned(), Content::Projection)?;
                }
                continue;
            }
            ComponentTemplateNode::ResourceImage { attributes, .. }
            | ComponentTemplateNode::InputResourceImage { attributes, .. } => attributes,
            ComponentTemplateNode::ActionConsumer {
                attributes,
                children,
                enabled_input,
                ..
            } => {
                if !matches!(content, Content::Ordinary) {
                    return Err(invalid(
                        "keep controls outside projected content and button labels",
                    ));
                }
                if enabled_input.is_some() {
                    return Err(invalid(
                        "standalone widget buttons cannot bind enabled state",
                    ));
                }
                if !attributes
                    .iter()
                    .any(|a| a.name.local.as_str() == "type" && a.value.as_str() == "button")
                {
                    return Err(invalid("use type=\"button\" on a widget action-button"));
                }
                check_markup(children, Content::ButtonLabel)?;
                attributes
            }
            ComponentTemplateNode::Element {
                name,
                attributes,
                children,
                ..
            }
            | ComponentTemplateNode::InputConsumer {
                name,
                attributes,
                children,
                ..
            } => {
                let tag = name.local.as_str();
                if matches!(
                    tag,
                    "button" | "html" | "head" | "body" | "meta" | "title" | "template"
                ) || tag.starts_with("htm-")
                {
                    return Err(invalid(format!("unsupported <{tag}> inside a widget")));
                }
                validate_static_tag(tag)?;
                check_markup(children, content)?;
                attributes
            }
        };
        for attribute in attributes {
            validate_static_attribute(attribute.name.local.as_str(), &attribute.value)?;
        }
    }
    Ok(())
}
