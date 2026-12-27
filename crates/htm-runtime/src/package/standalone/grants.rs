//! Nonvisual surface-local image and reading declarations. Require the same owner and
//! order in the authored tokens and in the HTML parser's recovered tree.
use super::*;

#[derive(Default)]
pub(super) enum Prelude {
    #[default]
    Outside,
    Start,
    Open(&'static str, usize),
}

impl Prelude {
    pub(super) fn inspect(
        &mut self,
        tag: &Tag,
        start: usize,
        surface: Option<&mut SurfaceDeclaration>,
        images: &mut images::Requests,
    ) -> Result<bool, PackageLoadError> {
        let name = tag.name.as_ref();
        if let Self::Open(open, _) = self {
            if name != *open
                || tag.kind != TagKind::EndTag
                || !tag.attrs.is_empty()
                || tag.self_closing
            {
                return Err(invalid(format!(
                    "keep {open} empty and close it with </{open}>"
                )));
            }
            *self = Self::Start;
            return Ok(true);
        }
        if !matches!(name, "htm-resource" | "htm-state") {
            *self = if tag.kind == TagKind::StartTag && tag_attr(tag, SURFACE).is_some() {
                Self::Start
            } else {
                Self::Outside
            };
            return Ok(false);
        }
        let Some(surface) = surface.filter(|_| matches!(self, Self::Start)) else {
            return Err(invalid(format!(
                "put {name} directly inside a panel or overlay before its content"
            )));
        };
        if name == "htm-state" {
            surface.grants.push_reading(tag, &surface.id, start)?;
            *self = Self::Open("htm-state", start);
            return Ok(true);
        }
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
        *self = Self::Open("htm-resource", start);
        Ok(true)
    }

    pub(super) fn finish(&self, source: &str) -> Result<(), PackageLoadError> {
        if let Self::Open(name, start) = self {
            return Err(located(
                source,
                *start,
                invalid(format!("missing </{name}>")),
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Grants {
    pub resources: Vec<ComponentResourceDeclaration>,
    starts: Vec<usize>,
    readings: Vec<Reading>,
}

struct Reading {
    start: usize,
    name: ComponentInputName,
    key: StateBindingKey,
    value_type: ComponentStateValueType,
    explicit: bool,
}

impl Grants {
    fn push_reading(&mut self, tag: &Tag, id: &str, start: usize) -> Result<(), PackageLoadError> {
        let explicit = tag_attr(tag, "value-type");
        if tag.kind != TagKind::StartTag
            || tag.self_closing
            || tag.had_duplicate_attributes
            || tag.attrs.len() != 2 + usize::from(explicit.is_some())
            || tag_attr(tag, "name").is_none()
            || tag_attr(tag, "source").is_none()
        {
            return Err(PackageLoadError::new(
                PackageErrorKind::InvalidSurfaceStateReferenceDeclaration,
                "use <htm-state name=\"charge\" source=\"battery.percentage\" value-type=\"number\"></htm-state> with only name, source and optional value-type",
            ));
        }
        if self.readings.len() == MAX_SURFACE_STATE_REFERENCES {
            return Err(PackageLoadError::new(
                PackageErrorKind::SurfaceStateReferenceAliasLimit,
                format!(
                    "surface #{id} allows at most {MAX_SURFACE_STATE_REFERENCES} htm-state declarations"
                ),
            ));
        }
        let name = ComponentInputName::parse(tag_attr(tag, "name").unwrap_or_default()).map_err(
            |error| {
                PackageLoadError::new(
                    PackageErrorKind::InvalidSurfaceStateReferenceDeclaration,
                    format!("surface #{id}: invalid htm-state name: {error}"),
                )
            },
        )?;
        if self.readings.iter().any(|r| r.name == name) {
            return Err(PackageLoadError::new(
                PackageErrorKind::DuplicateSurfaceStateReferenceAlias,
                format!(
                    "surface #{id} already declares state:{name}; give each htm-state a unique name"
                ),
            ));
        }
        let source = tag_attr(tag, "source").unwrap_or_default();
        let parsed = StateBindingKey::parse(source);
        let Some(key) = parsed.filter(|k| k.standalone_readable()) else {
            let kind = if parsed.is_some() || is_ineligible_contextual_state_source(source) {
                PackageErrorKind::SurfaceStateSourceIneligible
            } else {
                PackageErrorKind::SurfaceStateSourceUnknown
            };
            return Err(PackageLoadError::new(
                kind,
                format!(
                    "surface #{id}: state:{name} cannot use `{source}`; choose a supported Clock, battery, profile or audio reading"
                ),
            ));
        };
        // Never infer from the widget, the first assignment or a live value.
        let available = || {
            ComponentStateValueType::PASSIVE
                .into_iter()
                .filter(|t| key.supports(t.projection()))
        };
        let value_type = match explicit {
            None => available().next().filter(|_| available().nth(1).is_none()),
            Some(request) => available().find(|t| t.as_str() == request),
        }
        .ok_or_else(|| {
            let choices = available()
                .map(|t| format!("value-type=\"{}\"", t.as_str()))
                .collect::<Vec<_>>()
                .join(" or ");
            let (kind, reason) = match explicit {
                None => (
                    PackageErrorKind::ComponentStateReferenceValueTypeMissing,
                    "has several projections".to_string(),
                ),
                Some(value) => (
                    PackageErrorKind::SurfaceStateSourceTypeMismatch,
                    format!("cannot use value-type=\"{value}\""),
                ),
            };
            PackageLoadError::new(
                kind,
                format!("surface #{id}: state:{name} from `{source}` {reason}; choose {choices}"),
            )
        })?;
        self.readings.push(Reading {
            start,
            name,
            key,
            value_type,
            explicit: explicit.is_some(),
        });
        Ok(())
    }

    pub(super) fn authorizations(
        &self,
        owner: &SurfaceStateReferenceOwner,
    ) -> Arc<[Arc<SurfaceStateReferenceAuthorization>]> {
        self.readings
            .iter()
            .enumerate()
            .map(|(ordinal, r)| {
                Arc::new(SurfaceStateReferenceAuthorization::new(
                    owner.clone(),
                    r.name.clone(),
                    r.key,
                    r.value_type,
                    u16::try_from(ordinal).expect("at most 64 state declarations per surface"),
                ))
            })
            .collect()
    }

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
        // Keep both alias namespaces separate but compare against the DOM in
        // authored order, including mixed image and reading declarations.
        enum Entry<'a> {
            Image(&'a ComponentResourceDeclaration),
            State(&'a Reading),
        }
        let mut entries = self
            .starts
            .iter()
            .copied()
            .zip(self.resources.iter().map(Entry::Image))
            .chain(self.readings.iter().map(|r| (r.start, Entry::State(r))))
            .collect::<Vec<_>>();
        entries.sort_unstable_by_key(|(start, _)| *start);
        for (start, entry) in entries {
            let name = match entry {
                Entry::Image(_) => "htm-resource",
                Entry::State(_) => "htm-state",
            };
            let matches = children.next().is_some_and(|node| {
                let Some(e) = node
                    .element_data()
                    .filter(|e| e.name.local.as_ref() == name)
                else {
                    return false;
                };
                let alias = e.attr(blitz_dom::local_name!("name"));
                node.text_content().trim().is_empty()
                    && match entry {
                        Entry::Image(grant) => {
                            alias == Some(grant.name().as_str())
                                && e.attr(blitz_dom::local_name!("src"))
                                    .and_then(|s| local_path(s, MAX_COMPONENT_RESOURCE_PATH_BYTES))
                                    == Some(grant.source().as_str())
                        }
                        Entry::State(r) => {
                            alias == Some(r.name.as_str())
                                && e.attr(blitz_dom::LocalName::from("source"))
                                    == Some(r.key.as_str())
                                && e.attr(blitz_dom::LocalName::from("value-type"))
                                    == r.explicit.then_some(r.value_type.as_str())
                        }
                    }
            });
            if !matches {
                return Err(located(
                    source,
                    start,
                    invalid(format!(
                        "place an empty {name} before any visible content in its own surface"
                    )),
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
        if let Some(r) = error
            .state_grant
            .and_then(|grant| self.readings.get(usize::from(grant.ordinal)))
        {
            let (line, col) = location(source, r.start);
            error.message = bounded_message(format!(
                "surface #{id}: htm-state `{}` at {line}:{col} grants `{}`; choose a percentage source such as battery.percentage or a widget using raw. {}",
                r.name,
                r.key.as_str(),
                error.message
            ));
        } else if matches!(
            error.kind(),
            PackageErrorKind::ComponentStateReferenceAliasUnknown
                | PackageErrorKind::ComponentStateReferenceAssignmentTypeMismatch
                | PackageErrorKind::ComponentStateReferenceAssignmentMissing
                | PackageErrorKind::ComponentStateReferenceAssignmentMalformed
        ) {
            let hint = if self.readings.is_empty() {
                "declare an htm-state at the start of this surface".to_owned()
            } else {
                let names = self
                    .readings
                    .iter()
                    .map(|r| {
                        let (line, col) = location(source, r.start);
                        format!(
                            "`state:{}` ({} at {line}:{col})",
                            r.name,
                            r.value_type.as_str()
                        )
                    })
                    .collect::<Vec<_>>();
                format!("declared readings: {}", names.join(", "))
            };
            error.message = bounded_message(format!("{}; #{id}: {hint}", error.message));
        }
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
