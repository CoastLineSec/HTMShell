//! Nonvisual surface-local image declarations. Require the same owner and
//! order in the authored tokens and in the HTML parser's recovered tree.
use super::*;

#[derive(Default)]
pub(super) enum Prelude {
    #[default]
    Outside,
    Start,
    Open(usize),
}

impl Prelude {
    pub(super) fn inspect(
        &mut self,
        tag: &Tag,
        start: usize,
        surface: Option<&mut SurfaceDeclaration>,
        images: &mut images::Requests,
    ) -> Result<bool, PackageLoadError> {
        let resource = tag.name.as_ref() == "htm-resource";
        if matches!(self, Self::Open(_)) {
            if !resource || tag.kind != TagKind::EndTag {
                return Err(invalid(
                    "keep htm-resource empty and close it with </htm-resource>",
                ));
            }
            *self = Self::Start;
            return Ok(true);
        }
        if !resource {
            *self = if tag.kind == TagKind::StartTag && tag_attr(tag, SURFACE).is_some() {
                Self::Start
            } else {
                Self::Outside
            };
            return Ok(false);
        }
        let Some(surface) = surface.filter(|_| matches!(self, Self::Start)) else {
            return Err(invalid(
                "put htm-resource directly inside a panel or overlay before its content",
            ));
        };
        if tag.kind != TagKind::StartTag
            || tag.self_closing
            || tag.had_duplicate_attributes
            || tag.attrs.len() != 2
            || tag_attr(tag, "src").is_none()
            || tag_attr(tag, "name").is_none()
        {
            return Err(invalid(
                "use <htm-resource name=\"mark\" src=\"assets/mark.svg\"></htm-resource> with only name and src",
            ));
        }
        let grants = &mut surface.grants;
        if grants.resources.len() == MAX_COMPONENT_RESOURCE_DECLARATIONS {
            return Err(PackageLoadError::new(
                PackageErrorKind::SurfaceResourceDeclarationLimit,
                format!(
                    "surface #{} allows at most {MAX_COMPONENT_RESOURCE_DECLARATIONS} htm-resource declarations",
                    surface.id
                ),
            ));
        }
        let name = ComponentResourceName::parse(tag_attr(tag, "name").unwrap_or_default())?;
        if grants.resources.iter().any(|r| r.name() == &name) {
            return Err(PackageLoadError::new(
                PackageErrorKind::DuplicateSurfaceResourceName,
                format!(
                    "surface #{} already declares image `{name}`; give each htm-resource a unique name",
                    surface.id
                ),
            ));
        }
        let path = images.register(tag, start)?;
        grants.resources.push(ComponentResourceDeclaration::new(
            name,
            images.kind(path),
            ComponentResourcePath::new(path.to_owned()),
        ));
        grants.starts.push(start);
        *self = Self::Open(start);
        Ok(true)
    }

    pub(super) fn finish(&self, source: &str) -> Result<(), PackageLoadError> {
        if let Self::Open(start) = self {
            return Err(located(source, *start, invalid("missing </htm-resource>")));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Grants {
    pub resources: Vec<ComponentResourceDeclaration>,
    starts: Vec<usize>,
}

impl Grants {
    pub(super) fn check(
        &self,
        document: &HtmlDocument,
        root: usize,
        source: &str,
    ) -> Result<(), PackageLoadError> {
        let mut children = document
            .get_node(root)
            .expect("checked surface")
            .children
            .iter()
            .map(|slot| document.get_node(*slot).expect("parsed child"))
            .filter(|node| match &node.data {
                NodeData::Comment => false,
                NodeData::Text(t) => !t.content.trim().is_empty(),
                _ => true,
            });
        for (grant, start) in self.resources.iter().zip(&self.starts) {
            if !children.next().is_some_and(|node| {
                node.element_data().is_some_and(|e| {
                    e.name.local.as_ref() == "htm-resource"
                        && e.attr(blitz_dom::local_name!("name")) == Some(grant.name().as_str())
                        && e.attr(blitz_dom::local_name!("src"))
                            .and_then(|s| local_path(s, MAX_COMPONENT_RESOURCE_PATH_BYTES))
                            == Some(grant.source().as_str())
                }) && node.text_content().trim().is_empty()
            }) {
                return Err(located(
                    source,
                    *start,
                    invalid(
                        "place an empty htm-resource before any visible content in its own surface",
                    ),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn annotate(
        &self,
        source: &str,
        id: &str,
        mut error: PackageLoadError,
    ) -> PackageLoadError {
        if matches!(
            error.kind(),
            PackageErrorKind::ComponentResourceReferenceDirectResourceUnknown
                | PackageErrorKind::ComponentResourceReferenceDirectResourceWrongKind
                | PackageErrorKind::ComponentResourceReferenceAssignmentMissing
                | PackageErrorKind::ComponentResourceReferenceAssignmentMalformed
        ) {
            let names = self
                .resources
                .iter()
                .zip(&self.starts)
                .map(|(r, start)| {
                    let (line, col) = location(source, *start);
                    format!(
                        "`resource:{}` ({} at {line}:{col})",
                        r.name(),
                        r.kind().as_str()
                    )
                })
                .collect::<Vec<_>>();
            let hint = if names.is_empty() {
                "declare an htm-resource at the start of this surface".to_owned()
            } else {
                format!("declared images: {}", names.join(", "))
            };
            error.message = bounded_message(format!("{}; #{id}: {hint}", error.message));
        }
        error
    }
}
