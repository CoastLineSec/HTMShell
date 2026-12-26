use crate::local_file::{SecureReadError, read_regular_file};
use crate::model::ResourceRecord;
use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use url::Url;

const VIRTUAL_SCHEME: &str = "htm-local";
const VIRTUAL_HOST: &str = "package";
const VIRTUAL_PREFIX: &str = "/root/";
pub(crate) const MAX_RESOURCE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct ResourceAudit {
    records: Mutex<Vec<ResourceRecord>>,
    requests: AtomicUsize,
}

impl ResourceAudit {
    pub(crate) fn request_count(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }

    pub(crate) fn records(&self) -> Vec<ResourceRecord> {
        let mut records = self
            .records
            .lock()
            .expect("resource audit poisoned")
            .clone();
        records.sort();
        records
    }

    fn push(&self, record: ResourceRecord) {
        self.records
            .lock()
            .expect("resource audit poisoned")
            .push(record);
    }
}

enum Source {
    Directory(PathBuf),
    Snapshot(Arc<RootResources>),
}

pub(crate) struct LocalOnlyResourceProvider {
    source: Source,
    audit: Arc<ResourceAudit>,
}

// Only the requested URL is exposed to Blitz. The relative target is for the
// existing resource audit, never the base for resolving an imported sheet.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct RootFile {
    pub(crate) bytes: Bytes,
    pub(crate) relative_path: Arc<Path>,
    svg: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    decision: &'static str,
    detail: Arc<str>,
}

impl Failure {
    pub(crate) fn rejected(detail: impl Into<Arc<str>>) -> Self {
        Self {
            decision: "rejected",
            detail: detail.into(),
        }
    }

    fn missing(detail: String) -> Self {
        Self {
            decision: "missing",
            detail: detail.into(),
        }
    }
}

impl From<SecureReadError> for Failure {
    fn from(error: SecureReadError) -> Self {
        match error {
            SecureReadError::TooLarge => {
                Self::rejected(format!("resource exceeds {MAX_RESOURCE_BYTES} bytes"))
            }
            SecureReadError::Missing(e) | SecureReadError::Io(e) => {
                Self::missing(format!("could not read local resource: {e}"))
            }
            _ => Self::rejected(error.into_io().to_string()),
        }
    }
}

pub(crate) type Response = Result<RootFile, Failure>;

#[derive(Default, PartialEq, Eq)]
pub(crate) struct RootResources(pub(crate) BTreeMap<Url, Response>);

impl std::fmt::Debug for RootResources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RootResources")
            .field("requests", &self.0.len())
            .finish()
    }
}

pub(crate) fn relative_path(url: &Url) -> Result<&str, Failure> {
    if url.scheme() == "http" || url.scheme() == "https" {
        return Err(Failure::rejected("network URL rejected"));
    }
    if url.scheme() == "file" {
        return Err(Failure::rejected("absolute filesystem URL rejected"));
    }
    if url.scheme() != VIRTUAL_SCHEME {
        return Err(Failure::rejected(format!(
            "unsupported URL scheme `{}`",
            url.scheme()
        )));
    }
    if url.host_str() != Some(VIRTUAL_HOST) {
        return Err(Failure::rejected(
            "protocol-relative or foreign package host rejected",
        ));
    }
    if url.query().is_some() {
        return Err(Failure::rejected(
            "resource query strings are outside this spike's profile",
        ));
    }
    if url.path().contains('%') {
        return Err(Failure::rejected(
            "percent-encoded resource paths are outside this spike's profile",
        ));
    }

    let relative = url
        .path()
        .strip_prefix(VIRTUAL_PREFIX)
        .ok_or_else(|| Failure::rejected("path traversal or package-root escape rejected"))?;
    if relative.is_empty() {
        return Err(Failure::rejected(
            "resource path resolves to the package root",
        ));
    }
    if Path::new(relative).is_absolute() {
        return Err(Failure::rejected(
            "path traversal or package-root escape rejected",
        ));
    }
    Ok(relative)
}

pub(crate) fn resolve(
    root: &Path,
    relative: &str,
    canonicalize: impl FnOnce(&Path) -> std::io::Result<PathBuf>,
) -> Result<PathBuf, Failure> {
    let path = canonicalize(&root.join(relative)).map_err(|error| {
        Failure::missing(format!(
            "local resource is missing or inaccessible: {error}"
        ))
    })?;
    if !path.starts_with(root) {
        return Err(Failure::rejected(
            "symlink or canonical path escapes the package root",
        ));
    }
    Ok(path)
}

impl RootFile {
    /// A required standalone link has already been checked as local CSS.
    /// Unlike an ordinary image URL it cannot select the SVG decoder.
    pub(crate) fn stylesheet(path: &str, bytes: Vec<u8>) -> Self {
        Self {
            bytes: bytes.into(),
            relative_path: Path::new(path).into(),
            svg: false,
        }
    }

    pub(crate) fn checked(root: &Path, path: &Path, bytes: Vec<u8>) -> Response {
        // Blitz sniffs SVG after raster decoding fails, regardless of extension.
        if bytes.starts_with(&[0x1f, 0x8b]) {
            return Err(Failure::rejected("compressed SVG is unsupported"));
        }
        let svg = std::str::from_utf8(&bytes).is_ok_and(|text| {
            text.trim_start_matches('\u{feff}')
                .trim_start()
                .starts_with('<')
        });
        if svg {
            LocalOnlyResourceProvider::validate_svg(&bytes).map_err(Failure::rejected)?;
        }
        Ok(Self {
            bytes: Bytes::from(bytes),
            relative_path: path
                .strip_prefix(root)
                .expect("contained root resource")
                .into(),
            svg,
        })
    }

    pub(crate) fn for_url(self, url: &Url) -> Response {
        if !self.svg && LocalOnlyResourceProvider::resource_kind(url.path()) == "svg" {
            LocalOnlyResourceProvider::validate_svg(&self.bytes).map_err(Failure::rejected)?;
        }
        Ok(self)
    }
}

impl LocalOnlyResourceProvider {
    pub(crate) fn new(root: PathBuf, audit: Arc<ResourceAudit>) -> Self {
        Self {
            source: Source::Directory(root),
            audit,
        }
    }

    pub(crate) fn frozen(resources: &Arc<RootResources>, audit: Arc<ResourceAudit>) -> Self {
        Self {
            source: Source::Snapshot(resources.clone()),
            audit,
        }
    }

    fn response(&self, url: &Url) -> Response {
        let relative = relative_path(url)?;
        match &self.source {
            Source::Directory(root) => {
                let path = resolve(root, relative, Path::canonicalize)?;
                let bytes = read_regular_file(&path, MAX_RESOURCE_BYTES)?;
                RootFile::checked(root, &path, bytes)?.for_url(url)
            }
            Source::Snapshot(resources) => resources.0.get(url).cloned().unwrap_or_else(|| {
                Err(Failure::rejected(
                    "URL not captured for this package document",
                ))
            }),
        }
    }

    pub(crate) fn virtual_document_url() -> &'static str {
        "htm-local://package/root/index.html"
    }

    fn resource_kind(path: &str) -> &'static str {
        match Path::new(path)
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("css") => "stylesheet",
            Some("svg") => "svg",
            Some("png" | "jpg" | "jpeg" | "gif" | "webp") => "image",
            Some("ttf" | "otf") => "font",
            _ => "resource",
        }
    }

    fn validate_svg(bytes: &[u8]) -> Result<(), &'static str> {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return Err("SVG is not UTF-8");
        };
        let document = usvg::roxmltree::Document::parse_with_options(
            text,
            usvg::roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: 50_000,
                ..Default::default()
            },
        )
        .map_err(|_| "SVG XML is invalid or exceeds the structural limit")?;
        for node in document.descendants().filter(|node| node.is_element()) {
            validate_svg_element(
                node.tag_name().name(),
                node.attributes()
                    .map(|attribute| (attribute.name(), attribute.value())),
            )?;
        }
        Ok(())
    }
}
impl NetProvider for LocalOnlyResourceProvider {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        self.audit.requests.fetch_add(1, Ordering::SeqCst);
        let url = request.url.to_string();
        let response = if request
            .signal
            .as_ref()
            .is_some_and(|signal| signal.aborted())
        {
            Err(Failure::rejected("request was aborted"))
        } else {
            self.response(&request.url)
        };
        let (decision, detail, bytes) = match response {
            Ok(file) => (
                "loaded",
                file.relative_path.display().to_string(),
                Some(file.bytes),
            ),
            Err(failure) => (failure.decision, failure.detail.to_string(), None),
        };
        self.audit.push(ResourceRecord {
            url: url.clone(),
            resource_kind: Self::resource_kind(request.url.path()).to_owned(),
            decision: decision.to_owned(),
            detail,
            byte_count: bytes.as_ref().map(Bytes::len),
        });
        handler.bytes(url, bytes.unwrap_or_default());
    }
}

// This runs on decoded XML/HTML attributes, not substrings in authored source.
// Self-contained geometry and local fragment references remain supported.
pub(crate) fn validate_svg_element<'a>(
    name: &str,
    attributes: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<(), &'static str> {
    if ["image", "feImage", "script", "foreignObject"]
        .iter()
        .any(|tag| name.eq_ignore_ascii_case(tag))
    {
        return Err("SVG image and active subresources are unsupported");
    }
    for (name, value) in attributes {
        if name == "href" && !value.trim().starts_with('#') {
            return Err("SVG references must be local fragments");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_policy_rejects_secondary_reads_and_accepts_geometry() {
        let svg = |body: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">{body}</svg>"#
            )
        };
        assert!(
            LocalOnlyResourceProvider::validate_svg(
                svg("<rect width='16' height='16'/>").as_bytes()
            )
            .is_ok()
        );
        assert!(
            LocalOnlyResourceProvider::validate_svg(svg("<use href='#local'/>").as_bytes()).is_ok()
        );
        for body in [
            "<image href='/outside.png'/>",
            "<image href='../outside.png'/>",
            "<image href='&#47;outside.png'/>",
            "<feImage href='outside.png'/>",
            "<use href='outside.svg#local'/>",
            "<image href='data:image/svg+xml;base64,AAAA'/>",
        ] {
            assert!(
                LocalOnlyResourceProvider::validate_svg(svg(body).as_bytes()).is_err(),
                "{body}"
            );
        }
    }
}
