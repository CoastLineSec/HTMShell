//! Standalone HTML admission. This front end has no adjacent-file authority.
//! It produces the same surface templates and prepared documents as a package.

use super::*;
use crate::component::{parse_checked_html, prepare_parsed_root_document};
use blitz_dom::node::NodeData;
use blitz_html::HtmlDocument;
use html5ever::tokenizer::Tag;
use std::cell::RefCell;
use std::ops::Range;

const SURFACE: &str = "data-htm-surface";
const EDGE: &str = "data-htm-edge";
const THICKNESS: &str = "data-htm-thickness";
const RESERVE: &str = "data-htm-reserve-space";
const CLOCK: &str = "data-htm-element";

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

pub(super) fn candidate(path: &Path) -> Result<PackageSnapshotCandidate, PackageLoadError> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| n.len() <= MAX_DOCUMENT_PATH_BYTES && !n.chars().any(char::is_control))
        .ok_or_else(|| invalid("use a regular HTML file with a short UTF-8 name"))?;
    load(path, name).map_err(|e| e.at(name))
}

fn load(path: &Path, name: &str) -> Result<PackageSnapshotCandidate, PackageLoadError> {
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
    let mut budget = ReadBudget::new();
    budget.account(bytes.len())?;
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
                    .inspect(tag, span.clone())
                    .map_err(|error| located(&source, span.start, error))
            }),
        )
    }))
    .map_err(|_| invalid("could not prepare the markup or embedded CSS"))??;
    let parse_us = elapsed_us(started);
    let validation = Instant::now();
    let declarations = declarations.into_inner();
    let positions = declarations.clock_positions(&source);
    let (id, panel) = declarations.validate(&document, &source)?;
    let package_id = PackageId::compatibility("local.standalone".into())?;
    let package = Arc::new(ResolvedPackage {
        id: package_id.clone(),
        kind: PackageKind::Shell,
        version: None,
        schema: PackageSchemaSource::StandaloneHtml,
        compatibility_normalized: false,
        logical_location: ".".into(),
        canonical_root: root.clone(),
        manifest_source: None,
        dependencies: Vec::new(),
        components: Vec::new(),
    });
    let components = ComponentCatalog::empty();
    let component_resources = ComponentResourceCatalog::default();
    let component_styles = ComponentStyleCatalog::empty();
    let owner = SurfaceResourceOwner::new(package_id.clone(), id.clone());
    let prepared = prepare_parsed_root_document(
        &document,
        name,
        &package,
        &components,
        &component_resources,
        None,
        RootSurfaceAssignmentContext::new(&owner, &[], &[], &[]),
    )?;
    let surface = SurfaceTemplate {
        profile: SurfaceProfile::Standalone(Arc::new(positions)),
        resource_owner: owner,
        state_reference_owner: SurfaceStateReferenceOwner::new(package_id.clone(), id.clone()),
        action_reference_owner: SurfaceActionReferenceOwner::new(package_id, id.clone()),
        resources: Arc::default(),
        state_references: Arc::default(),
        action_references: Arc::default(),
        document: name.into(),
        canonical_document: root.join(name),
        html: source,
        prepared_document: Some(Arc::new(prepared)),
        outputs: OutputScope::All,
        preset: SurfacePreset::Panel(panel),
        namespace: format!("htmshell-standalone-{id}"),
        id,
    };
    let topology = ShellManifest {
        version: 1, // In-memory HTML profile revision, not a JSON schema.
        id: "standalone".into(),
        surfaces: vec![surface],
    };
    let source_inventory = collect_package_source_inventory(
        &root,
        std::slice::from_ref(&package),
        Some(&topology),
        None,
        &components,
        &component_styles,
        &component_resources,
    );
    Ok(PackageSnapshotCandidate {
        composition_root: root,
        packages: vec![package],
        root_index: 0,
        root_manifest: Some(topology),
        headless_entry: None,
        components,
        component_resources,
        component_styles,
        source_inventory,
        bytes_read: budget.bytes,
        measurements: ManifestMeasurements {
            parse_us,
            validation_us: elapsed_us(validation),
        },
    })
}

fn located(source: &str, byte: usize, mut error: PackageLoadError) -> PackageLoadError {
    let prefix = &source[..source.floor_char_boundary(byte)];
    let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
    let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    error.message = bounded_message(format!("{line}:{column}: {}", error.message));
    error
}

#[derive(Default)]
struct Declarations {
    ids: BTreeMap<String, Range<usize>>,
    panel: Option<(String, PanelTemplate)>,
    styles: Vec<Range<usize>>,
    clocks: BTreeSet<String>,
}

fn check_css(css: &str) -> Result<(), PackageLoadError> {
    if let Some(error) = crate::stylesheet::forbidden_component_css_token(css) {
        return Err(PackageLoadError::new(
            PackageErrorKind::RootResourceInvalid,
            format!(
                "embedded CSS {}:{}: {}. Use self-contained CSS or a manifest package for external files",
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
    // Walk in source order so a large file is never rescanned per clock.
    fn clock_positions(&self, source: &str) -> BTreeMap<String, (usize, usize)> {
        let mut entries: Vec<_> = self
            .clocks
            .iter()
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

    fn inspect(&mut self, tag: &Tag, span: Range<usize>) -> Result<(), PackageLoadError> {
        let name = tag.name.as_ref();
        if tag.had_duplicate_attributes {
            return Err(invalid(format!(
                "remove the duplicate attribute on <{name}>"
            )));
        }
        let attr = |key: &str| {
            tag.attrs
                .iter()
                .find(|a| a.name.local.as_ref() == key)
                .map(|a| a.value.as_ref())
        };
        let surface = attr(SURFACE);
        let clock = attr(CLOCK);
        let id = attr("id");
        if let Some(id) = id
            && (id.is_empty() || self.ids.insert(id.to_owned(), span.clone()).is_some())
        {
            return Err(invalid(format!(
                "give <{name}> a nonempty unique id; found `{id}`"
            )));
        }
        if name.starts_with("htm-") {
            return Err(invalid(
                "custom HTMShell elements are not supported here; use <time data-htm-element=\"clock-text\"> with id and data-htm-format",
            ));
        }
        if matches!(
            name,
            "button"
                | "a"
                | "area"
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
                | "link"
                | "script"
                | "template"
                | "iframe"
                | "embed"
                | "object"
                | "audio"
                | "video"
                | "img"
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
                "<{name}> is not supported in a self-contained panel; use static HTML and embedded CSS"
            )));
        }
        if name == "style" {
            self.styles.push(span.clone());
        }
        for attribute in &tag.attrs {
            let key = attribute.name.local.as_ref();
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
                        attribute.value.as_ref(),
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
                    "remove `{key}`: standalone panels do not load external resources or navigate"
                )));
            }
            if key == "style" {
                check_css(&attribute.value)?;
            }
            if key.starts_with("data-htm-")
                && !(surface.is_some() && matches!(key, SURFACE | EDGE | THICKNESS | RESERVE))
                && !(clock.is_some()
                    && matches!(
                        key,
                        CLOCK | "data-htm-format" | "data-htm-time-zone" | "data-htm-enabled"
                    ))
            {
                return Err(invalid(format!(
                    "unsupported `{key}` on <{name}>; put panel options on the surface and clock options on a clock-text time element"
                )));
            }
        }

        if let Some(role) = surface {
            if self.panel.is_some() {
                return Err(invalid(
                    "only one panel is supported per HTML file; remove the second data-htm-surface",
                ));
            }
            if role != "panel"
                || !matches!(
                    name,
                    "header" | "footer" | "div" | "section" | "main" | "aside" | "nav" | "article"
                )
            {
                return Err(invalid(
                    "use a direct body child such as <header id=\"bar\" data-htm-surface=\"panel\">",
                ));
            }
            let id = id.ok_or_else(|| invalid("panel needs an id, for example id=\"bar\""))?;
            validate_v1_id("surface id", id)?;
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
            self.panel = Some((
                id.to_owned(),
                PanelTemplate {
                    edge,
                    thickness,
                    reserve_space,
                },
            ));
        }
        if let Some(kind) = clock {
            if kind != "clock-text" || name != "time" {
                return Err(invalid(
                    "standalone panels support only <time data-htm-element=\"clock-text\">; use a manifest for other built-ins",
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

    // Check the actual recovered document as well as the original tokens. The
    // tree builder can move or drop misplaced markup; never admit a missing
    // or differently nested surface or discard a declared Clock silently.
    fn validate(
        mut self,
        document: &HtmlDocument,
        source: &str,
    ) -> Result<(String, PanelTemplate), PackageLoadError> {
        let panel = self.panel.take().ok_or_else(|| {
            invalid("missing panel; add <header id=\"bar\" data-htm-surface=\"panel\"> inside body")
        })?;
        let at_panel = |message: &str| located(source, self.ids[&panel.0].start, invalid(message));
        let body = document
            .query_selector("body")
            .ok()
            .flatten()
            .and_then(|slot| document.get_node(slot))
            .ok_or_else(|| at_panel("place the panel inside body"))?;
        let mut found = false;
        for &child in &body.children {
            let node = document.get_node(child).expect("parsed child");
            match &node.data {
                NodeData::Comment => (),
                NodeData::Text(t) if t.content.trim().is_empty() => (),
                NodeData::Element(e)
                    if e.attrs().iter().any(|a| a.name.local.as_ref() == SURFACE) =>
                {
                    if found {
                        return Err(at_panel("only one panel can be declared"));
                    }
                    found = true;
                }
                _ => {
                    return Err(at_panel(
                        "make the panel the only direct child of body; put all visible content inside it and styles in head",
                    ));
                }
            }
        }
        if !found {
            return Err(at_panel("panel must be a direct child of body"));
        }

        let mut styles = self.styles.iter();
        let mut stack = vec![(0, false)];
        while let Some((id, in_head)) = stack.pop() {
            let node = document.get_node(id).expect("parsed node");
            let mut head = false;
            if let Some(element) = node.element_data() {
                match element.name.local.as_ref() {
                    "head" => head = true,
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
                        check_css(&node.text_content())
                            .map_err(|err| located(source, span.start, err))?;
                    }
                    "time"
                        if element
                            .attrs()
                            .iter()
                            .any(|a| a.name.local.as_ref() == CLOCK) =>
                    {
                        if let Some(id) = element.attr(blitz_dom::local_name!("id")) {
                            self.clocks.remove(id);
                        }
                    }
                    _ => (),
                }
            }
            stack.extend(node.children.iter().rev().map(|s| (*s, head)));
        }
        if let Some(id) = self.clocks.first() {
            return Err(located(
                source,
                self.ids[id].start,
                invalid("place clock-text inside the panel"),
            ));
        }
        if let Some(span) = styles.next() {
            return Err(located(
                source,
                span.start,
                invalid("place style elements inside head"),
            ));
        }
        Ok(panel)
    }
}

fn interactive(feature: &str) -> PackageLoadError {
    invalid(format!(
        "`{feature}` is interactive; standalone panels are click-through. Remove the control or use a manifest with an action-button"
    ))
}
