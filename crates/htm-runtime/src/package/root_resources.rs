//! Candidate-only walk of ordinary root URLs. The file table is shared across
//! prepared documents, but each document receives only its own response map.
//! Nothing here instantiates a renderer, activates services or scans a directory.

mod css;

use super::{PackageErrorKind, PackageLoadError, ReadBudget, ReadOnlyPackageFileSystem};
use crate::local_file::SecureReadError;
use crate::resource::{self, LocalOnlyResourceProvider, Response, RootFile, RootResources};
use blitz_dom::{local_name, node::SpecialElementData};
use blitz_html::HtmlDocument;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use url::Url;

// Blitz parses imports per use, even when two edges share the same bytes.
// Bound expanded work independently of the candidate's unique file budget.
pub(super) const MAX_REQUESTS: usize = 16_384;
const MAX_URL_BYTES: usize = 4096;
const MAX_SHEET_DEPTH: usize = 16;
const MAX_SHEET_BYTES: usize = 256 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DOCUMENT_IMAGE_BYTES: u64 = 256 * 1024 * 1024;

fn invalid(message: &str) -> PackageLoadError {
    PackageLoadError::new(PackageErrorKind::RootResourceInvalid, message)
}

fn limit(message: &str) -> PackageLoadError {
    PackageLoadError::new(PackageErrorKind::RootResourceLimit, message)
}

enum Request {
    Asset(Url),
    Stylesheet(Url),
    Leave(Url),
}

#[derive(Default)]
struct Requests {
    pending: Vec<Request>,
    variables: BTreeSet<String>,
    definitions: BTreeSet<Url>,
    has_typed_properties: bool,
    bases: BTreeSet<Url>,
    count: usize,
}

impl Requests {
    fn charge(&mut self, len: usize) -> Result<(), PackageLoadError> {
        if len > MAX_URL_BYTES {
            return Err(limit("ordinary root URL exceeds 4096 bytes"));
        }
        if self.count >= MAX_REQUESTS {
            return Err(limit(
                "ordinary root dependency walk exceeds 16384 references",
            ));
        }
        self.count += 1;
        Ok(())
    }

    fn asset(&mut self, url: &Url) -> Result<(), PackageLoadError> {
        if resource::relative_path(url).is_ok() {
            self.charge(url.as_str().len())?;
            self.pending.push(Request::Asset(url.clone()));
        }
        Ok(())
    }

    fn stylesheet(&mut self, url: &Url) -> Result<(), PackageLoadError> {
        if resource::relative_path(url).is_ok() {
            self.charge(url.as_str().len())?;
            self.pending.push(Request::Stylesheet(url.clone()));
        }
        Ok(())
    }

    fn variable(&mut self, base: &Url, relative: &str) -> Result<(), PackageLoadError> {
        self.definitions.insert(base.clone());
        self.charge(relative.len())?;
        self.variables.insert(relative.to_owned());
        Ok(())
    }

    fn variable_base(&mut self, base: &Url) -> Result<(), PackageLoadError> {
        self.charge(base.as_str().len())?;
        self.bases.insert(base.clone());
        Ok(())
    }

    fn html(&mut self, document: &HtmlDocument) -> Result<(), PackageLoadError> {
        let base =
            Url::parse(LocalOnlyResourceProvider::virtual_document_url()).expect("static root URL");
        let resolve = |value: &str| base.join(value).map_err(|_| invalid("invalid root URL"));
        let mut stack = vec![document.root_node().id];
        while let Some(id) = stack.pop() {
            let node = document.get_node(id).expect("parsed document node");
            stack.extend(node.children.iter().copied());
            let Some(element) = node.element_data() else {
                continue;
            };
            if let Some(style) = element.attr(local_name!("style")) {
                css::inline(style, &base, self)?;
            }
            match element.name.local.as_str() {
                "img" => {
                    if let Some(src) = element.attr(local_name!("src")).filter(|s| !s.is_empty()) {
                        self.asset(&resolve(src)?)?;
                    }
                }
                "link" => {
                    if let Some(href) = element.attr(local_name!("href"))
                        && element.attr(local_name!("rel")).is_some_and(|rel| {
                            rel.split_ascii_whitespace()
                                .any(|token| token == "stylesheet")
                        })
                    {
                        self.stylesheet(&resolve(href)?)?;
                    }
                }
                "style" => {
                    // Reuse the HTML parser's decoded and parsed stylesheet.
                    if let SpecialElementData::Stylesheet(sheet) = &element.special_data {
                        css::embedded(sheet, &base, self)?;
                    } else {
                        css::external(&node.text_content(), &base, self)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

pub(crate) struct Capture<'a> {
    fs: &'a dyn ReadOnlyPackageFileSystem,
    root: &'a Path,
    budget: &'a mut ReadBudget,
    paths: BTreeMap<String, Response>,
    files: BTreeMap<PathBuf, Response>,
    image_sizes: BTreeMap<Arc<Path>, u64>,
}

impl<'a> Capture<'a> {
    pub(super) fn new(
        fs: &'a dyn ReadOnlyPackageFileSystem,
        root: &'a Path,
        budget: &'a mut ReadBudget,
    ) -> Self {
        Self {
            fs,
            root,
            budget,
            paths: BTreeMap::new(),
            files: BTreeMap::new(),
            image_sizes: BTreeMap::new(),
        }
    }

    // Freeze negative lookups too. A new file or a redirected symlink must
    // not repair an existing generation or differ between two of its roots.
    fn read(&mut self, url: &Url) -> Result<Response, PackageLoadError> {
        let relative = resource::relative_path(url).expect("only local URLs queued");
        if let Some(response) = self.paths.get(relative) {
            return Ok(response.clone());
        }
        let response =
            match resource::resolve(self.root, relative, |path| self.fs.canonicalize(path)) {
                Err(error) => Err(error),
                Ok(path) => self.file(path)?.and_then(|file| file.for_url(url)),
            };
        self.paths.insert(relative.to_owned(), response.clone());
        Ok(response)
    }

    fn file(&mut self, path: PathBuf) -> Result<Response, PackageLoadError> {
        if let Some(response) = self.files.get(&path) {
            return Ok(response.clone());
        }
        let response = match self
            .fs
            .read_root_resource(&path, resource::MAX_RESOURCE_BYTES)
        {
            Ok(bytes) => {
                self.budget.account(bytes.len())?;
                RootFile::checked(self.root, &path, bytes)
            }
            Err(SecureReadError::Mutation) => {
                return Err(invalid("root file changed during capture"));
            }
            Err(error) => Err(error.into()),
        };
        self.files.insert(path, response.clone());
        Ok(response)
    }

    pub(crate) fn document(
        &mut self,
        document: &HtmlDocument,
    ) -> Result<Arc<RootResources>, PackageLoadError> {
        let mut requests = Requests::default();
        requests.html(document)?;
        let mut resources = RootResources::default();
        let mut active = BTreeSet::new();
        let mut remaining_css = MAX_SHEET_BYTES;
        while let Some(request) = requests.pending.pop() {
            match request {
                Request::Leave(url) => {
                    active.remove(&url);
                }
                Request::Asset(url) => {
                    let response = self.read(&url)?;
                    resources.0.insert(url, response);
                }
                Request::Stylesheet(url) => {
                    if active.len() >= MAX_SHEET_DEPTH {
                        return Err(limit("ordinary stylesheet chain exceeds 16 files"));
                    }
                    if !active.insert(url.clone()) {
                        return Err(invalid("cyclic root stylesheet import"));
                    }
                    requests.pending.push(Request::Leave(url.clone()));
                    let response = self.read(&url)?;
                    if let Ok(file) = &response {
                        remaining_css =
                            remaining_css.checked_sub(file.bytes.len()).ok_or_else(|| {
                                limit("expanded root stylesheet reads exceed 256 MiB")
                            })?;
                        if let Ok(css) = std::str::from_utf8(&file.bytes) {
                            css::external(css, &url, &mut requests)?;
                        }
                    }
                    resources.0.insert(url, response);
                }
            }
        }

        // Stylo can substitute an inherited custom property into a declaration
        // from another sheet. Bound even combinations that turn out to be invalid.
        // A registered, typed custom property may have computed its URL
        // at the definition, before substitution into the consuming rule.
        if requests.has_typed_properties && !requests.bases.is_empty() {
            requests.bases.append(&mut requests.definitions);
        }
        let variables = std::mem::take(&mut requests.variables);
        for base in std::mem::take(&mut requests.bases) {
            for relative in &variables {
                let url = base.join(relative);
                requests.charge(url.as_ref().map_or(0, |url| url.as_str().len()))?;
                if let Ok(url) = url
                    && resource::relative_path(&url).is_ok()
                {
                    let response = self.read(&url)?;
                    resources.0.insert(url, response);
                }
            }
        }
        // Inspect each canonical header once per candidate, but charge each
        // distinct URL: the document image cache does not merge aliases.
        let mut remaining = MAX_DOCUMENT_IMAGE_BYTES;
        for file in resources.0.values().flatten() {
            let size = self
                .image_sizes
                .entry(file.relative_path.clone())
                .or_insert_with(|| rgba_size(file));
            if *size > MAX_IMAGE_BYTES {
                return Err(limit("ordinary root image exceeds 64 MiB RGBA8"));
            }
            remaining = remaining
                .checked_sub(*size)
                .ok_or_else(|| limit("ordinary root images exceed 256 MiB RGBA8"))?;
        }
        Ok(Arc::new(resources))
    }
}

// Use the same format sniffing as Blitz. Non-raster files have no RGBA
// charge. This is a pixel budget, not validation of the encoded payload.
fn rgba_size(file: &RootFile) -> u64 {
    let reader = image::ImageReader::new(std::io::Cursor::new(&file.bytes))
        .with_guessed_format()
        .expect("in-memory read");
    let Ok((width, height)) = reader.into_dimensions() else {
        return 0;
    };
    (u64::from(width) * u64::from(height)).saturating_mul(4)
}
