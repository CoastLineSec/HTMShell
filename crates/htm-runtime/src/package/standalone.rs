//! Standalone HTML admission. Read only the entry and declared local dependencies.
//! It produces the same surface templates and prepared documents as a package.

mod grants;
mod images;
mod imports;
mod libraries;
mod stylesheets;
mod widgets;

pub(crate) use images::StandaloneImages;
pub(super) use libraries::LibraryInputs;
pub(crate) use widgets::CallSite as WidgetCallSite;

use super::*;
use crate::builtin::{BuiltInElementKind, StateBindingKey, allowed_behavior_attributes};
use crate::component::{parse_checked_html, prepare_parsed_root_document};
use blitz_dom::node::NodeData;
use blitz_html::HtmlDocument;
use html5ever::tokenizer::{Tag, TagKind};
use std::cell::RefCell;
use std::ops::Range;

const SURFACE: &str = "data-htm-surface";
const EDGE: &str = "data-htm-edge";
const OUTPUT: &str = "data-htm-output";
const THICKNESS: &str = "data-htm-thickness";
const RESERVE: &str = "data-htm-reserve-space";
const KEYBOARD: &str = "data-htm-keyboard-interactivity";
const ELEMENT: &str = "data-htm-element";
const ACTION: &str = "data-htm-action";
const TARGET: &str = "data-htm-target";
const MAX_PANELS: usize = 2;
const MAX_BUTTONS: usize = 64;
const MAX_OUTPUT_NAME_BYTES: usize = 255;

impl PackageLoadError {
    /// Report the file the author can edit, not the internal package identity.
    pub fn html_diagnostic(&self) -> String {
        let Some(path) = self.logical_path() else {
            return self.message.clone();
        };
        // Built-in diagnostics already carry the authored filename and span.
        if self.message.starts_with(path) {
            self.message.clone()
        } else {
            format!("{path}: {}", self.message)
        }
    }
}

fn invalid(message: impl Into<String>) -> PackageLoadError {
    PackageLoadError::new(PackageErrorKind::LiveDocumentInvalid, message)
}

pub(super) fn candidate(
    path: &Path,
    previous: Option<&ValidatedManifest>,
) -> Result<PackageSnapshotCandidate, PackageLoadError> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| n.len() <= MAX_DOCUMENT_PATH_BYTES && !n.chars().any(char::is_control))
        .ok_or_else(|| invalid("use a regular HTML file with a short UTF-8 name"))?;
    load(path, name, previous).map_err(|mut e| {
        if let Some(owner) = e.package_id()
            && owner != "local.standalone"
        {
            let path = e.logical_path().unwrap_or(PACKAGE_MANIFEST_FILE);
            e.message = bounded_message(format!("library `{owner}`, {path}: {}", e.message));
        }
        e.at(name)
    })
}

fn load(
    path: &Path,
    name: &str,
    previous: Option<&ValidatedManifest>,
) -> Result<PackageSnapshotCandidate, PackageLoadError> {
    let fs = LocalPackageFileSystem;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    ensure_existing_path_has_no_symlink(&fs, parent, false)?;
    let root = fs.canonicalize(parent).map_err(|e| {
        io_package_error(
            PackageErrorKind::MissingRoot,
            "resolve HTML directory",
            Path::new(name),
            e,
        )
    })?;
    let bytes = fs
        .read_regular_nofollow(&root, name, MAX_PACKAGE_HTML_BYTES)
        .map_err(|err| {
            if matches!(err, SecureReadError::TooLarge) {
                invalid("HTML exceeds the 2 MiB entry limit")
            } else {
                io_package_error(
                    PackageErrorKind::EntryDocument,
                    "read standalone HTML",
                    Path::new(name),
                    err.into_io(),
                )
            }
        })?;
    let mut graph = GraphBuilder::new(&fs, root.clone());
    graph.budget.account(bytes.len())?;
    let source: Arc<str> = String::from_utf8(bytes)
        .map_err(|_| invalid("save the HTML document as UTF-8"))?
        .into();
    let started = Instant::now();
    let declarations = RefCell::new(Declarations::default());
    let document = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        parse_checked_html(
            &source,
            name,
            Some(&|tag, span| {
                declarations
                    .borrow_mut()
                    .inspect(tag, span.clone(), &source)
                    .map_err(|error| located(&source, span.start, error))
            }),
        )
    }))
    .map_err(|_| invalid("could not prepare the markup or embedded CSS"))??;
    let parse_us = elapsed_us(started);
    let validation = Instant::now();
    let mut declarations = declarations.into_inner();
    let package_id = PackageId::compatibility("local.standalone".into())?;
    let mut widgets = declarations.widgets.collect(
        &document,
        &source,
        name,
        &package_id,
        &mut declarations.images,
    )?;
    let positions = Arc::new(declarations.builtin_positions(&source));
    let roots = declarations.validate(&document, &source)?;
    // Only a structurally valid document can extend the retry set. Keep
    // both kinds of dependency covered even if the first file fails.
    let retry = |mut error: PackageLoadError| {
        error.standalone_retry_inputs = declarations
            .links
            .iter()
            .map(|link| PathBuf::from(&link.path))
            .chain(declarations.images.paths().map(PathBuf::from))
            .chain(error.standalone_retry_inputs.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        error
    };
    let sheets = stylesheets::capture(&declarations.links, &source, &fs, &root, &mut graph.budget)
        .map_err(retry)?;
    let images = Arc::new(
        declarations
            .images
            .capture(&source, &root, &package_id, &mut graph.budget, previous)
            .map_err(retry)?,
    );
    let catalogs = (|| {
        let dependencies = graph.html_dependencies(&package_id, &declarations.imports, &source)?;
        let package = Arc::new(ResolvedPackage {
            id: package_id.clone(),
            kind: PackageKind::Shell,
            version: None,
            schema: PackageSchemaSource::StandaloneHtml,
            compatibility_normalized: false,
            logical_location: ".".into(),
            canonical_root: root.clone(),
            manifest_source: None,
            dependencies,
            components: std::mem::take(&mut widgets.exports),
        });
        graph.ordered.push(Arc::clone(&package));
        let components = graph.load_component_catalog(std::mem::take(&mut widgets.definitions))?;
        let resources = graph.load_component_resource_catalog(
            &components,
            images.remaining_decoded_bytes(),
            previous,
        )?;
        let styles = graph.load_component_style_catalog(&components)?;
        Ok((package, components, resources, styles))
    })();
    let libraries = Arc::new(graph.html_libraries.take().unwrap_or_default());
    let retry_all = |error| retry(libraries.retry(error));
    let (package, components, resources, styles) = catalogs.map_err(retry_all)?;
    for (path, bytes) in images.files().chain(
        sheets
            .0
            .values()
            .flatten()
            .map(|file| (file.relative_path.as_ref(), file.bytes.as_ref())),
    ) {
        libraries
            .check_shared_file(path, bytes)
            .map_err(retry_all)?;
    }
    let old_images = previous.and_then(|entry| entry.manifest.surfaces.first()?.entry_images());
    let component_resources = images
        .widget_catalog(&package, &roots, resources, old_images)
        .map_err(retry_all)?;
    let sites = std::mem::take(&mut widgets.sites);
    let component_styles = widgets.styles(styles);
    let mut surfaces = Vec::with_capacity(roots.len());
    // A single panel already owns the entire document, including body
    // whitespace that can be significant under white-space: pre.
    let project = roots.len() > 1;
    let mut remaining_nodes = crate::MAX_COMPONENT_EXPANDED_NODES;
    let mut remaining_buttons = MAX_BUTTONS;
    for SurfaceRoot {
        declaration,
        child,
        mut controls,
        mut image_paths,
    } in roots
    {
        let SurfaceDeclaration {
            id,
            preset,
            outputs,
            grants,
        } = declaration;
        let owner = SurfaceResourceOwner::new(package_id.clone(), id.clone());
        let state_owner = SurfaceStateReferenceOwner::new(package_id.clone(), id.clone());
        let states = grants.authorizations(&state_owner);
        let action_owner = SurfaceActionReferenceOwner::new(package_id.clone(), id.clone());
        let actions = grants.action_authorizations(&action_owner);
        let mut prepared = prepare_parsed_root_document(
            &document,
            name,
            &package,
            &components,
            &component_resources,
            |_| Ok(Arc::clone(&sheets)),
            RootSurfaceAssignmentContext::standalone(
                &owner,
                &grants.resources,
                &states,
                &actions,
                project.then_some(child),
                &sites,
                &mut controls,
            ),
        )
        .map_err(|e| grants.annotate(&source, &id, e))
        .map_err(retry_all)?;
        imports::validate_widgets(&components, &package, &prepared).map_err(retry_all)?;
        remaining_buttons = remaining_buttons.checked_sub(controls.count()).ok_or_else(|| {
            retry_all(invalid(format!("at most {MAX_BUTTONS} action buttons are allowed per file after widget expansion, including disabled buttons")))
        })?;
        let reachable = prepared.referenced_definition_keys();
        for key in reachable {
            // Library images are already bound to their owning package.
            if key.package_id() == &package_id
                && let Some(definition) = components.definition(key)
            {
                image_paths.extend(
                    definition
                        .resources()
                        .iter()
                        .map(|r| r.source().as_str().to_owned()),
                );
            }
        }
        prepared.select_style_matching_mode(!reachable.is_empty());
        prepared.standalone_images = images.project(image_paths);
        // The shared head, including styles, is instantiated in each DOM.
        // Account for those nodes each time, but read the source only once.
        remaining_nodes = remaining_nodes
            .checked_sub(prepared.stats().expanded_nodes)
            .ok_or_else(|| {
                PackageLoadError::new(
                    PackageErrorKind::ComponentExpandedNodeLimit,
                    format!(
                        "surfaces exceed {} nodes in total; shared head and document nodes count once per surface",
                        crate::MAX_COMPONENT_EXPANDED_NODES
                    ),
                )
            }).map_err(retry_all)?;
        surfaces.push(SurfaceTemplate {
            profile: SurfaceProfile::Standalone {
                images: Arc::clone(&images),
                libraries: Arc::clone(&libraries),
                positions: Arc::clone(&positions),
                controls: Arc::new(controls),
            },
            resource_owner: owner,
            state_reference_owner: state_owner,
            action_reference_owner: action_owner,
            resources: grants.resources.into(),
            state_references: states,
            action_references: actions,
            document: name.into(),
            canonical_document: root.join(name),
            html: Arc::clone(&source),
            prepared_document: Some(Arc::new(prepared)),
            outputs,
            preset,
            namespace: format!("htmshell-standalone-{id}"),
            id,
        });
    }
    if let Some(card) = surfaces.iter().find(|s| s.overlay().is_some()) {
        let id = card.id();
        let missing = |message| {
            retry_all(located(
                &source,
                declarations.ids[id].start,
                invalid(message),
            ))
        };
        if !surfaces
            .iter()
            .any(|surface| surface.panel().is_some() && surface.has_standalone_overlay_controls())
        {
            return Err(missing(format!(
                "overlay #{id} needs an enabled panel action-button with data-htm-action=\"overlay.toggle\" data-htm-target=\"{id}\" or a widget with that action"
            )));
        }
        if !card.has_standalone_overlay_controls() {
            return Err(missing(format!(
                "overlay #{id} needs an enabled action-button inside it with data-htm-action=\"overlay.close\" or a widget with that action"
            )));
        }
    }
    let topology = ShellManifest {
        version: 1, // In-memory HTML profile revision, not a JSON schema.
        id: "standalone".into(),
        surfaces,
    };
    let source_inventory = collect_package_source_inventory(
        &root,
        &graph.ordered,
        Some(&topology),
        None,
        &components,
        &component_styles,
        &component_resources,
    );
    Ok(PackageSnapshotCandidate {
        composition_root: root,
        root_index: graph.ordered.len() - 1,
        packages: graph.ordered,
        root_manifest: Some(topology),
        headless_entry: None,
        components,
        component_resources,
        component_styles,
        source_inventory,
        bytes_read: graph.budget.bytes,
        measurements: ManifestMeasurements {
            parse_us,
            validation_us: elapsed_us(validation),
        },
    })
}

fn location(source: &str, byte: usize) -> (usize, usize) {
    let prefix = &source[..source.floor_char_boundary(byte)];
    let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
    let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

fn located(source: &str, byte: usize, mut error: PackageLoadError) -> PackageLoadError {
    let (line, column) = location(source, byte);
    error.message = bounded_message(format!("{line}:{column}: {}", error.message));
    error
}

// Check the HTML-decoded spelling before URL resolution can discard parent
// segments. The same relative key identifies the file, watch and cached URL.
fn local_path(value: &str, max_bytes: usize) -> Option<&str> {
    let path = value.strip_prefix("./").unwrap_or(value);
    (value.len() <= max_bytes
        && !path.split('/').any(|part| matches!(part, "" | "." | ".."))
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._~-/".contains(&b)))
    .then_some(path)
}

#[derive(Default)]
struct Declarations {
    prelude: grants::Prelude,
    widgets: widgets::Markup,
    imports: imports::Imports,
    ids: BTreeMap<String, Range<usize>>,
    surfaces: Vec<SurfaceDeclaration>,
    styles: Vec<Range<usize>>,
    links: Vec<stylesheets::Link>,
    images: images::Requests,
    readings: BTreeMap<String, (BuiltInElementKind, StateBindingKey)>,
    clocks: BTreeSet<String>,
    buttons: BTreeSet<String>,
}

struct SurfaceDeclaration {
    id: String,
    grants: grants::Grants,
    preset: SurfacePreset,
    outputs: OutputScope,
}

struct SurfaceRoot {
    declaration: SurfaceDeclaration,
    child: blitz_dom::NodeId,
    controls: Controls,
    image_paths: BTreeSet<String>,
}

/// Compare the authorized operation and role, not the device currently
/// assigned to it. Only the provider knows about concrete device lifetimes.
#[derive(Debug, PartialEq, Eq)]
struct ControlRoute {
    action: crate::ShellAction,
    target: ComponentActionTarget,
}

/// Root buttons have authored IDs. Widget controls have a logical path
/// through typed inputs and an occurrence in expanded control order.
/// Neither generation-bearing binding IDs nor mutable content are keys.
#[derive(Debug, PartialEq, Eq)]
struct WidgetButton {
    path: Vec<crate::component::WidgetActionStep>,
    fallback_slots: Vec<crate::component::ComponentSlotName>,
    grant: ComponentInputName,
    route: ControlRoute,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Controls {
    direct: BTreeMap<String, ControlRoute>,
    widgets: Vec<WidgetButton>,
    pub(super) overlay_enabled: bool,
}

impl Controls {
    pub(super) fn count(&self) -> usize {
        self.direct.len() + self.widgets.len()
    }

    pub(super) fn compatible_with(&self, next: &Self) -> bool {
        self.direct == next.direct && self.widgets == next.widgets
    }

    fn record_eligibility(&mut self, route: &ControlRoute, enabled: bool) {
        self.overlay_enabled |= enabled
            && matches!(
                route.action,
                crate::ShellAction::OverlayToggle | crate::ShellAction::OverlayClose
            );
    }

    pub(crate) fn register_widget(
        &mut self,
        path: &[crate::component::WidgetActionStep],
        fallback_slots: &[crate::component::ComponentSlotName],
        grant: &SurfaceActionReferenceAuthorization,
        enabled: bool,
    ) -> Result<(), PackageLoadError> {
        if self.count() >= MAX_BUTTONS {
            return Err(invalid(format!(
                "at most {MAX_BUTTONS} action buttons are allowed per file after widget expansion, including disabled buttons"
            )));
        }
        // Only surface grants checked by push_action can reach this point.
        let route = ControlRoute {
            action: grant.action(),
            target: grant.target().clone(),
        };
        self.record_eligibility(&route, enabled);
        self.widgets.push(WidgetButton {
            path: path.to_vec(),
            fallback_slots: fallback_slots.to_vec(),
            grant: grant.name().clone(),
            route,
        });
        Ok(())
    }

    pub(super) fn overlay_target(&self) -> Option<&str> {
        self.direct
            .values()
            .chain(self.widgets.iter().map(|w| &w.route))
            .find_map(|route| match &route.target {
                ComponentActionTarget::Overlay(id) => Some(id.as_ref()),
                _ => None,
            })
    }
}

fn tag_attr<'a>(tag: &'a Tag, key: &str) -> Option<&'a str> {
    tag.attrs
        .iter()
        .find(|a| a.name.local.as_str() == key)
        .map(|a| a.value.as_ref())
}

fn link_relation(value: &str, expected: &str) -> bool {
    value.trim_ascii().eq_ignore_ascii_case(expected)
}

fn surface_outputs(value: Option<&str>) -> Result<OutputScope, PackageLoadError> {
    let Some(name) = value else {
        return Ok(OutputScope::All);
    };
    if !(1..=MAX_OUTPUT_NAME_BYTES).contains(&name.len())
        || name.trim() != name
        || name.chars().any(char::is_control)
    {
        return Err(invalid(format!(
            "data-htm-output must be an exact display name (1 to {MAX_OUTPUT_NAME_BYTES} UTF-8 bytes, no controls or surrounding whitespace); omit it for all displays"
        )));
    }
    Ok(OutputScope::Named(name.to_owned()))
}

fn check_css(css: &str, origin: &str) -> Result<(), PackageLoadError> {
    if let Some(error) = crate::stylesheet::forbidden_component_css_token(css) {
        return Err(PackageLoadError::new(
            PackageErrorKind::RootResourceInvalid,
            format!(
                "{origin}:{}:{}: {}. Use self-contained CSS rules or a manifest package for external assets",
                error.line + 1,
                error.column,
                error
                    .message
                    .replace("component stylesheets", "standalone HTML")
            ),
        ));
    }
    Ok(())
}

impl Declarations {
    // Only registered elements need a position during built-in preflight.
    // Walk in source order so a large file is never rescanned per control.
    fn builtin_positions(&self, source: &str) -> BTreeMap<String, (usize, usize)> {
        let mut entries: Vec<_> = self
            .clocks
            .iter()
            .chain(self.readings.keys())
            .chain(&self.buttons)
            .map(|id| (self.ids[id].start, id))
            .collect();
        entries.sort_unstable();
        let mut previous = 0;
        let (mut line, mut column) = (1, 1);
        entries
            .into_iter()
            .map(|(start, id)| {
                for ch in source[previous..start].chars() {
                    if ch == '\n' {
                        line += 1;
                        column = 1;
                    } else {
                        column += 1;
                    }
                }
                previous = start;
                (id.clone(), (line, column))
            })
            .collect()
    }

    fn inspect(
        &mut self,
        tag: &Tag,
        span: Range<usize>,
        source: &str,
    ) -> Result<(), PackageLoadError> {
        let name = tag.name.as_str();
        if self
            .prelude
            .inspect(tag, span.start, self.surfaces.last_mut(), &mut self.images)?
        {
            return Ok(());
        }
        if tag.kind == TagKind::EndTag {
            return self.widgets.end(name);
        }
        if tag.had_duplicate_attributes {
            return Err(invalid(format!(
                "remove the duplicate attribute on <{name}>"
            )));
        }
        self.widgets.start(tag, span.start)?;
        let widget = self.widgets.in_template();
        if matches!(name, "template" | "htm-input" | "htm-use" | "slot") {
            // Each of these has its own strict attribute schema.
            return Ok(());
        }
        if widget && matches!(name, "head" | "body" | "html" | "link" | "title" | "meta") {
            return Err(invalid(format!("a widget cannot contain <{name}>")));
        }
        if name == "link" {
            if tag_attr(tag, "rel").is_some_and(imports::relation) {
                return self.imports.push(tag, span.start);
            }
            if self.links.len() == MAX_COMPONENT_STYLESHEETS {
                return Err(invalid(format!(
                    "at most {MAX_COMPONENT_STYLESHEETS} stylesheet links are allowed per HTML entry"
                )));
            }
            self.links.push(stylesheets::Link::parse(tag, span.start)?);
            return Ok(());
        }
        let attr = |key: &str| tag_attr(tag, key);
        let surface = match attr(SURFACE) {
            Some("panel") => Some(SurfaceKind::Panel),
            Some("overlay") => Some(SurfaceKind::Overlay),
            None => None,
            Some(_) => return Err(invalid("data-htm-surface must be panel or overlay")),
        };
        let builtin = attr(ELEMENT);
        let reading = builtin.and_then(BuiltInElementKind::parse).filter(|kind| {
            matches!(
                kind,
                BuiltInElementKind::StateText
                    | BuiltInElementKind::StateToken
                    | BuiltInElementKind::StateValue
            )
        });
        if widget {
            if surface.is_some() || attr("id").is_some() {
                return Err(invalid(
                    "keep IDs and native surfaces outside widget definitions",
                ));
            }
            if builtin.is_some() && reading.is_none() && builtin != Some("action-button") {
                return Err(invalid(
                    "widgets can display inputs or use an action input; keep Clock declarations on the surface",
                ));
            }
        } else if reading.is_none()
            && !matches!(builtin, None | Some("clock-text" | "action-button"))
        {
            return Err(invalid(
                "use clock-text, state-text, state-token, state-value or an action-button; other built-ins require a manifest",
            ));
        }
        let id = attr("id");
        if let Some(id) = id {
            if id.is_empty() {
                return Err(invalid(format!("give <{name}> a nonempty unique id")));
            }
            if let Some(first) = self.ids.insert(id.to_owned(), span.clone()) {
                let (line, column) = location(source, first.start);
                return Err(invalid(format!(
                    "give <{name}> a unique id; `{id}` was already declared at {line}:{column}"
                )));
            }
        }
        if name.starts_with("htm-") {
            return Err(invalid(
                "custom HTMShell elements are not supported here; use <time data-htm-element=\"clock-text\"> with id and data-htm-format",
            ));
        }
        if name == "button" && builtin != Some("action-button") {
            return Err(interactive(name));
        }
        validate_static_tag(name)?;
        if name == "style" && !widget {
            self.styles.push(span.clone());
        }
        if name == "img" {
            self.images.inspect(tag, span.start, widget)?;
        }
        for attribute in &tag.attrs {
            let key = attribute.name.local.as_str();
            if name == "img" && key == "src" {
                continue;
            }
            validate_static_attribute(key, &attribute.value)?;
            if !key.starts_with("data-htm-") {
                continue;
            }
            let supported = match (surface, builtin) {
                (Some(SurfaceKind::Panel), None) => {
                    matches!(key, SURFACE | EDGE | OUTPUT | THICKNESS | RESERVE)
                }
                (Some(SurfaceKind::Overlay), None) => matches!(key, SURFACE | OUTPUT | KEYBOARD),
                (None, Some("clock-text")) => matches!(
                    key,
                    ELEMENT | "data-htm-format" | "data-htm-time-zone" | "data-htm-enabled"
                ),
                (None, Some("action-button")) => {
                    matches!(key, ELEMENT | ACTION) || (!widget && key == TARGET)
                }
                (None, _) => {
                    reading.is_some_and(|kind| allowed_behavior_attributes(kind).contains(&key))
                }
                _ => false,
            };
            if !supported {
                if builtin == Some("action-button") {
                    let hint = match key {
                        TARGET => {
                            "the calling surface supplies the target through the action input"
                        }
                        "data-htm-enabled-bind" => {
                            "service availability is automatic; use disabled for a permanently inactive control"
                        }
                        _ => {
                            "standalone buttons take only an action and a target where required, without parameters"
                        }
                    };
                    return Err(invalid(format!(
                        "unsupported `{key}` on action-button; {hint}"
                    )));
                }
                return Err(invalid(format!(
                    "unsupported `{key}` on <{name}>; keep panel geometry on panels, keyboard settings on overlays and built-ins inside their surface"
                )));
            }
        }

        if let Some(role) = surface {
            return self.declare_surface(tag, role, source);
        }
        if let Some(kind) = reading.filter(|_| !widget) {
            let id = id.ok_or_else(|| invalid(format!("{} needs a unique id", kind.as_str())))?;
            let binding = attr("data-htm-bind")
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    invalid(format!(
                        "{} #{id} needs data-htm-bind naming a native reading",
                        kind.as_str()
                    ))
                })?;
            let key = binding.parse::<StateBindingKey>().map_err(|_| {
                invalid(format!("unknown native reading `{binding}` on #{id}; use a supported Clock, battery, power profile or PipeWire key"))
            })?;
            if !key.standalone_readable() {
                return Err(invalid(format!(
                    "`{binding}` on #{id} requires a manifest; standalone HTML supports only approved process readings"
                )));
            }
            self.readings.insert(id.to_owned(), (kind, key));
        } else if builtin == Some("action-button") {
            if name != "button" || attr("type") != Some("button") {
                return Err(invalid(
                    "use <button type=\"button\" data-htm-element=\"action-button\"> for an overlay, audio or power profile control",
                ));
            }
            if widget {
                // The final expanded button gets a document-local binding,
                // not a public ID. Charge it only if its slot branch is used.
                return Ok(());
            }
            let id = id.ok_or_else(|| invalid("action-button needs a unique id"))?;
            self.buttons.insert(id.to_owned());
            if self.buttons.len() > MAX_BUTTONS {
                return Err(invalid(format!(
                    "at most {MAX_BUTTONS} action buttons are allowed per file"
                )));
            }
        } else if builtin == Some("clock-text") {
            if name != "time" {
                return Err(invalid(
                    "clock-text requires <time data-htm-element=\"clock-text\">",
                ));
            }
            let id = id.ok_or_else(|| {
                invalid("clock-text needs a unique id, for example id=\"local-time\"")
            })?;
            self.clocks.insert(id.to_owned());
            if self.clocks.len() > crate::MAX_CLOCK_DECLARATIONS_PER_DOCUMENT {
                return Err(invalid(format!(
                    "at most {} clocks are allowed per document",
                    crate::MAX_CLOCK_DECLARATIONS_PER_DOCUMENT
                )));
            }
        }
        Ok(())
    }

    fn declare_surface(
        &mut self,
        tag: &Tag,
        role: SurfaceKind,
        source: &str,
    ) -> Result<(), PackageLoadError> {
        let name = tag.name.as_str();
        let attr = |key: &str| tag_attr(tag, key);
        let id = attr("id").ok_or_else(|| invalid("each surface needs a unique id"))?;
        validate_v1_id("surface id", id)?;
        let outputs = surface_outputs(attr(OUTPUT))?;
        if role == SurfaceKind::Overlay {
            if name != "aside" {
                return Err(invalid(
                    "use <aside id=\"details\" data-htm-surface=\"overlay\"> for the overlay card",
                ));
            }
            if let Some(other) = self
                .surfaces
                .iter()
                .find(|s| matches!(s.preset, SurfacePreset::Overlay(_)))
            {
                let (line, column) = location(source, self.ids[&other.id].start);
                return Err(invalid(format!(
                    "only one overlay is supported; #{id} conflicts with #{} at {line}:{column}",
                    other.id
                )));
            }
            let keyboard_interactivity = match attr(KEYBOARD).unwrap_or("none") {
                "none" => OverlayKeyboard::None,
                "on-demand" => OverlayKeyboard::OnDemand,
                _ => {
                    return Err(invalid(
                        "data-htm-keyboard-interactivity must be none or on-demand",
                    ));
                }
            };
            self.surfaces.push(SurfaceDeclaration {
                id: id.to_owned(),
                grants: grants::Grants::default(),
                outputs,
                preset: SurfacePreset::Overlay(OverlayTemplate {
                    initially_open: false,
                    keyboard_interactivity,
                }),
            });
            return Ok(());
        }
        if !matches!(
            name,
            "header" | "footer" | "div" | "section" | "main" | "aside" | "nav" | "article"
        ) {
            return Err(invalid(
                "use a direct body child such as <header id=\"bar\" data-htm-surface=\"panel\">",
            ));
        }
        let edge = match attr(EDGE).unwrap_or("top") {
            "top" => PanelEdge::Top,
            "bottom" => PanelEdge::Bottom,
            _ => return Err(invalid("data-htm-edge must be top or bottom")),
        };
        let thickness = match attr(THICKNESS) {
            None => 40,
            Some(value) => value.parse::<u32>().ok()
                .filter(|n| (1..=MAX_PANEL_THICKNESS).contains(n) && value.bytes().all(|b| b.is_ascii_digit()))
                .ok_or_else(|| invalid("data-htm-thickness must be an integer from 1 to 512 (logical pixels, no units)"))?,
        };
        let reserve_space = attr(RESERVE)
            .unwrap_or("true")
            .parse::<bool>()
            .map_err(|_| invalid("data-htm-reserve-space must be true or false"))?;
        // File-wide admission is independent of the connected displays:
        // even currently inactive panels must fit when hotplugged.
        if self
            .surfaces
            .iter()
            .filter(|s| matches!(s.preset, SurfacePreset::Panel(_)))
            .count()
            >= MAX_PANELS
        {
            return Err(invalid(format!(
                "at most {MAX_PANELS} panels are supported per file, even on different displays; remove panel #{id} or another panel"
            )));
        }
        if let Some(other) = self.surfaces.iter().find(|p| {
            matches!(&p.preset, SurfacePreset::Panel(panel) if panel.edge == edge)
                && p.outputs.intersects(&outputs)
        }) {
            let (line, column) = location(source, self.ids[&other.id].start);
            let (edge_name, opposite) = match edge {
                PanelEdge::Top => ("top", "bottom"),
                PanelEdge::Bottom => ("bottom", "top"),
            };
            return Err(invalid(format!(
                "panel #{id} conflicts with #{} at {line}:{column} on the {edge_name} edge; set data-htm-edge=\"{opposite}\" on one panel or give both different data-htm-output names",
                other.id
            )));
        }
        self.surfaces.push(SurfaceDeclaration {
            id: id.to_owned(),
            grants: grants::Grants::default(),
            outputs,
            preset: SurfacePreset::Panel(PanelTemplate {
                edge,
                thickness,
                reserve_space,
            }),
        });
        Ok(())
    }

    // Check the actual recovered document as well as the original tokens. The
    // tree builder can move or drop misplaced markup; never admit a missing
    // or differently nested surface or discard a declared built-in silently.
    fn surface_roots(
        &mut self,
        document: &HtmlDocument,
        source: &str,
    ) -> Result<Vec<SurfaceRoot>, PackageLoadError> {
        if !self
            .surfaces
            .iter()
            .any(|s| matches!(s.preset, SurfacePreset::Panel(_)))
        {
            return Err(invalid(
                "missing panel; add <header id=\"bar\" data-htm-surface=\"panel\"> inside body",
            ));
        }
        // Bound the whole parsed source, not just each projected document.
        crate::adapter::validate_document_limits(document)
            .map_err(|error| invalid(error.to_string()))?;
        let body = document
            .query_selector("body")
            .ok()
            .flatten()
            .and_then(|slot| document.get_node(slot))
            .ok_or_else(|| invalid("place surfaces inside body"))?;
        let mut roots = Vec::with_capacity(self.surfaces.len());
        let mut declarations = self.surfaces.drain(..);
        let misplaced = |id: &str| {
            located(
                source,
                self.ids[id].start,
                invalid(format!(
                    "make surface #{id} a direct child of body; do not nest surfaces"
                )),
            )
        };
        for &child in &body.children {
            let node = document.get_node(child).expect("parsed child");
            match &node.data {
                NodeData::Comment { .. } => (),
                NodeData::Text(t) if t.content.trim().is_empty() => (),
                NodeData::Element(e)
                    if e.attrs().iter().any(|a| a.name.local.as_str() == SURFACE) =>
                {
                    let declaration = declarations
                        .next()
                        .ok_or_else(|| invalid("unexpected surface after HTML recovery"))?;
                    if e.attr(blitz_dom::local_name!("id")) != Some(declaration.id.as_str()) {
                        return Err(misplaced(&declaration.id));
                    }
                    roots.push(SurfaceRoot {
                        declaration,
                        child,
                        controls: Controls::default(),
                        image_paths: BTreeSet::new(),
                    });
                }
                _ => {
                    return Err(invalid(
                        "only surfaces can be direct children of body; put visible content inside a surface and styles in head",
                    ));
                }
            }
        }
        if let Some(declaration) = declarations.next() {
            return Err(misplaced(&declaration.id));
        }

        Ok(roots)
    }

    fn validate(
        &mut self,
        document: &HtmlDocument,
        source: &str,
    ) -> Result<Vec<SurfaceRoot>, PackageLoadError> {
        let mut roots = self.surface_roots(document, source)?;
        self.prelude.finish(source)?;
        for root in &roots {
            root.declaration
                .grants
                .check(document, root.child, source)?;
        }
        let overlay = roots
            .iter()
            .position(|root| matches!(root.declaration.preset, SurfacePreset::Overlay(_)));
        for root in &roots {
            root.declaration.grants.check_action_targets(
                &root.declaration,
                overlay.map(|i| &roots[i].declaration),
                source,
            )?;
        }
        let mut styles = self.styles.iter();
        let mut links = self.links.iter();
        let mut imports = self.imports.links.iter();
        let mut recovered_ids = BTreeSet::new();
        let mut stack = vec![(document.root_node().id, false, None, false)];
        while let Some((id, in_head, owner, mut unavailable)) = stack.pop() {
            let node = document.get_node(id).expect("parsed node");
            let owner = owner.or_else(|| roots.iter().position(|root| root.child == id));
            let mut head = false;
            if let Some(element) = node.element_data() {
                unavailable |= element.has_attr(blitz_dom::LocalName::from("hidden"))
                    || element.has_attr(blitz_dom::LocalName::from("inert"));
                // The tree builder can clone a formatting element while
                // repairing crossed tags, even with unique authored IDs.
                if let Some(id) = element.attr(blitz_dom::local_name!("id")) {
                    if !recovered_ids.insert(id) {
                        return Err(located(
                            source,
                            self.ids[id].start,
                            invalid(format!(
                                "HTML recovery duplicated id `{id}`; check for misnested tags"
                            )),
                        ));
                    }
                    if let Some((kind, key)) = self.readings.remove(id)
                        && (owner.is_none()
                            || element.attr(blitz_dom::LocalName::from(ELEMENT))
                                != Some(kind.as_str())
                            || element.attr(blitz_dom::LocalName::from("data-htm-bind"))
                                != Some(key.as_str()))
                    {
                        return Err(located(
                            source,
                            self.ids[id].start,
                            invalid(format!(
                                "place {} #{id} inside its surface and check for misnested tags",
                                kind.as_str()
                            )),
                        ));
                    }
                }
                match element.name.local.as_str() {
                    "head" => head = true,
                    "template" => {
                        if !in_head {
                            return Err(invalid("place widget templates directly inside head"));
                        }
                        // Widget inputs, styles and images are checked separately.
                        continue;
                    }
                    "htm-use" if owner.is_none() => {
                        return Err(invalid(
                            "place htm-use inside a surface or widget definition",
                        ));
                    }
                    "img" => {
                        let index =
                            owner.ok_or_else(|| invalid("place img inside a panel or overlay"))?;
                        let path = self.images.claim(element)?;
                        roots[index].image_paths.insert(path.to_owned());
                    }
                    "link"
                        if element
                            .attr(blitz_dom::local_name!("rel"))
                            .is_some_and(imports::relation) =>
                    {
                        let link = imports
                            .next()
                            .ok_or_else(|| invalid("unexpected widget library link"))?;
                        link.check_head(element, in_head, source)?;
                    }
                    "link" => {
                        let link = links
                            .next()
                            .ok_or_else(|| invalid("unexpected stylesheet link"))?;
                        link.check_head(element, in_head, source)?;
                    }
                    "style" => {
                        let span = styles
                            .next()
                            .ok_or_else(|| invalid("unexpected style element"))?;
                        if !in_head {
                            return Err(located(
                                source,
                                span.start,
                                invalid("place style elements inside head"),
                            ));
                        }
                        check_css(&node.text_content(), "embedded CSS")
                            .map_err(|err| located(source, span.start, err))?;
                    }
                    "time"
                        if owner.is_some()
                            && element.has_attr(blitz_dom::LocalName::from(ELEMENT)) =>
                    {
                        if let Some(id) = element.attr(blitz_dom::local_name!("id")) {
                            self.clocks.remove(id);
                        }
                    }
                    "button" => {
                        let Some(button) = element.attr(blitz_dom::local_name!("id")) else {
                            return Err(invalid("action-button needs a unique id"));
                        };
                        let Some(index) = owner else {
                            return Err(located(
                                source,
                                self.ids[button].start,
                                invalid("place action-button inside a surface"),
                            ));
                        };
                        self.buttons.remove(button);
                        let route = validate_button(
                            element,
                            &roots[index].declaration,
                            overlay.map(|i| &roots[i].declaration),
                            &self.ids,
                            source,
                        )
                        .map_err(|err| located(source, self.ids[button].start, err))?;
                        let enabled =
                            !unavailable && !element.has_attr(blitz_dom::local_name!("disabled"));
                        let controls = &mut roots[index].controls;
                        controls.record_eligibility(&route, enabled);
                        controls.direct.insert(button.to_owned(), route);
                    }
                    _ => (),
                }
            }
            stack.extend(
                node.children
                    .iter()
                    .rev()
                    .map(|s| (*s, head, owner, unavailable)),
            );
        }
        if let Some((id, (kind, _))) = self.readings.first_key_value() {
            return Err(located(
                source,
                self.ids[id].start,
                invalid(format!("place {} #{id} inside a surface", kind.as_str())),
            ));
        }
        if let Some(id) = self.clocks.first() {
            return Err(located(
                source,
                self.ids[id].start,
                invalid("place clock-text inside a surface"),
            ));
        }
        if let Some(id) = self.buttons.first() {
            return Err(located(
                source,
                self.ids[id].start,
                invalid("place action-button inside a surface"),
            ));
        }
        if let Some(span) = styles.next() {
            return Err(located(
                source,
                span.start,
                invalid("place style elements inside head"),
            ));
        }
        if let Some(link) = links.next() {
            return Err(located(
                source,
                link.start,
                invalid("place stylesheet links inside head"),
            ));
        }
        if let Some(link) = imports.next() {
            return Err(located(
                source,
                link.start,
                invalid("place library links directly inside head"),
            ));
        }
        self.images.check_complete(source)?;
        Ok(roots)
    }
}

const STANDALONE_ACTIONS: &str = "overlay.toggle, overlay.close, pipewire.audio.mute, pipewire.audio.unmute, pipewire.audio.toggle_mute, power_profile.set_power_saver, power_profile.set_balanced or power_profile.set_performance";

fn profile_target(target: Option<&str>, attribute: &str) -> Result<ComponentActionTarget, String> {
    if let Some(target) = target {
        let hint = match target {
            "pipewire.default_sink" | "pipewire.default_source" => {
                "; for this audio target use a mute action such as pipewire.audio.toggle_mute"
            }
            _ => "",
        };
        return Err(format!(
            "remove {attribute}=\"{target}\"; the profile choice is fixed by the action name{hint}"
        ));
    }
    Ok(ComponentActionTarget::None)
}

fn is_mute_action(action: crate::ShellAction) -> bool {
    matches!(
        action,
        crate::ShellAction::PipeWireAudioMute
            | crate::ShellAction::PipeWireAudioUnmute
            | crate::ShellAction::PipeWireAudioToggleMute
    )
}

/// Shared by root buttons and widget grants. Never accept configured
/// preferences, concrete device identifiers or a role inferred from a reading.
fn mute_target(target: Option<&str>, attribute: &str) -> Result<ComponentActionTarget, String> {
    match target {
        Some("pipewire.default_sink") => Ok(ComponentActionTarget::PipeWireDefaultSink),
        Some("pipewire.default_source") => Ok(ComponentActionTarget::PipeWireDefaultSource),
        _ => Err(format!(
            "invalid {attribute} `{}`; mute actions require {attribute}=\"pipewire.default_sink\" (speaker) or {attribute}=\"pipewire.default_source\" (microphone)",
            target.unwrap_or("(missing)")
        )),
    }
}

fn validate_button(
    element: &blitz_dom::ElementData,
    owner: &SurfaceDeclaration,
    overlay: Option<&SurfaceDeclaration>,
    ids: &BTreeMap<String, Range<usize>>,
    source: &str,
) -> Result<ControlRoute, PackageLoadError> {
    use crate::ShellAction::{OverlayClose, OverlayToggle};
    let raw = element
        .attr(blitz_dom::LocalName::from(ACTION))
        .unwrap_or_default();
    let target = element.attr(blitz_dom::LocalName::from(TARGET));
    let unsupported = || {
        invalid(format!(
            "surface #{}: unsupported {ACTION} `{raw}`; use {STANDALONE_ACTIONS}",
            owner.id
        ))
    };
    let action = raw
        .parse::<crate::ShellAction>()
        .map_err(|()| unsupported())?;
    let target = match (action, &owner.preset) {
        (action, _) if action.standalone_profile().is_some() => profile_target(target, TARGET)
            .map_err(|detail| invalid(format!("surface #{}: {raw}: {detail}", owner.id)))?,
        (action, _) if is_mute_action(action) => mute_target(target, TARGET)
            .map_err(|detail| invalid(format!("surface #{}: {raw}: {detail}", owner.id)))?,
        (OverlayClose, SurfacePreset::Overlay(_)) => {
            if target.is_some() {
                return Err(invalid(
                    "remove data-htm-target; overlay.close closes its own card",
                ));
            }
            ComponentActionTarget::None
        }
        (OverlayToggle, SurfacePreset::Panel(_)) => {
            let Some(card) = overlay else {
                return Err(invalid(
                    "overlay.toggle needs a matching <aside data-htm-surface=\"overlay\"> inside body",
                ));
            };
            if target != Some(&card.id) {
                return Err(invalid(format!(
                    "use data-htm-target=\"{}\" to name the overlay by exact ID",
                    card.id
                )));
            }
            if owner.outputs != card.outputs {
                let (panel_line, panel_column) = location(source, ids[&owner.id].start);
                let (card_line, card_column) = location(source, ids[&card.id].start);
                return Err(invalid(format!(
                    "panel #{} at {panel_line}:{panel_column} and overlay #{} at {card_line}:{card_column} must use the same data-htm-output name or both omit it",
                    owner.id, card.id,
                )));
            }
            ComponentActionTarget::Overlay(Arc::from(card.id.as_str()))
        }
        (OverlayClose | OverlayToggle, _) => {
            return Err(invalid(
                "use overlay.toggle on a panel and overlay.close on the overlay",
            ));
        }
        _ => return Err(unsupported()),
    };
    Ok(ControlRoute { action, target })
}

fn validate_static_tag(name: &str) -> Result<(), PackageLoadError> {
    if matches!(
        name,
        "a" | "area"
            | "input"
            | "select"
            | "textarea"
            | "form"
            | "label"
            | "details"
            | "summary"
            | "dialog"
            | "option"
            | "fieldset"
            | "menu"
    ) {
        return Err(interactive(name));
    }
    if matches!(
        name,
        "base"
            | "script"
            | "iframe"
            | "embed"
            | "object"
            | "audio"
            | "video"
            | "image"
            | "picture"
            | "source"
            | "track"
            | "svg"
            | "math"
            | "canvas"
            | "noscript"
            | "frame"
            | "frameset"
            | "portal"
    ) {
        return Err(invalid(format!(
            "<{name}> is not supported in standalone HTML; use static HTML and local CSS"
        )));
    }
    Ok(())
}

fn validate_static_attribute(key: &str, value: &str) -> Result<(), PackageLoadError> {
    if key.starts_with("on")
        || matches!(
            key,
            "tabindex"
                | "autofocus"
                | "draggable"
                | "contenteditable"
                | "accesskey"
                | "popover"
                | "popovertarget"
        )
        || (key == "role"
            && matches!(
                value,
                "button" | "link" | "slider" | "switch" | "checkbox" | "textbox"
            ))
    {
        return Err(interactive(key));
    }
    if matches!(
        key,
        "src"
            | "srcset"
            | "href"
            | "srcdoc"
            | "poster"
            | "action"
            | "formaction"
            | "background"
            | "http-equiv"
    ) {
        return Err(invalid(format!(
            "remove `{key}`: use a local img src inside a surface or a local link in head"
        )));
    }
    if key == "style" {
        check_css(value, "embedded CSS")?;
    }
    Ok(())
}

fn interactive(feature: &str) -> PackageLoadError {
    invalid(format!(
        "unsupported interaction `{feature}`; standalone panels are click-through except for eligible overlay, mute and power profile action-buttons. Remove it or use a manifest for other controls"
    ))
}
