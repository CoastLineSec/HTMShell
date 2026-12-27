//! Required HTML images use the existing bounded decoders, not the optional
//! manifest URL walk. Sharing the decoded payload does not share DOM nodes.

use super::*;
use blitz_dom::net::{Resource, ResourceLoadResponse};
use blitz_dom::node::SvgImageData;
use blitz_dom::util::ImageType;
use url::Url;

struct Request {
    start: usize,
    kind: ComponentResourceKind,
    unclaimed: usize,
}

#[derive(Default)]
pub(super) struct Requests {
    files: BTreeMap<String, Request>,
    count: usize,
}

fn image_error(message: impl Into<String>) -> PackageLoadError {
    PackageLoadError::new(PackageErrorKind::RootResourceInvalid, message)
}

impl Requests {
    pub(super) fn inspect(
        &mut self,
        tag: &Tag,
        start: usize,
        widget: bool,
    ) -> Result<(), PackageLoadError> {
        if self.count == super::super::root_resources::MAX_REQUESTS {
            return Err(image_error(
                "at most 16384 img elements are allowed per HTML entry",
            ));
        }
        for attr in &tag.attrs {
            let key = attr.name.local.as_ref();
            match key {
                "width" | "height" => {
                    if !attr.value.bytes().all(|b| b.is_ascii_digit())
                        || attr.value.parse::<u32>().is_err()
                    {
                        return Err(image_error(format!(
                            "use whole pixels without units for img {key}, or size the image in CSS"
                        )));
                    }
                }
                "srcset" | "sizes" | "loading" | "decoding" | "fetchpriority"
                | "referrerpolicy" | "crossorigin" | "usemap" | "ismap" | "longdesc" => {
                    return Err(image_error(format!(
                        "remove unsupported img attribute `{key}`; use one local src"
                    )));
                }
                _ => {}
            }
        }
        self.count += 1;
        if widget && tag_attr(tag, "src").is_some_and(|s| s.starts_with("input:")) {
            // The typed component consumer resolves this, never the URL loader.
            return Ok(());
        }
        let path = self.register(tag, start)?;
        self.files.get_mut(path).expect("registered path").unclaimed += 1;
        Ok(())
    }

    /// A declaration and an ordinary image use the same normalized file,
    /// but only the latter needs to be claimed by an img in the parsed DOM.
    pub(super) fn register<'a>(
        &mut self,
        tag: &'a Tag,
        start: usize,
    ) -> Result<&'a str, PackageLoadError> {
        let path = tag_attr(tag, "src")
            .and_then(|value| local_path(value, MAX_COMPONENT_RESOURCE_PATH_BYTES))
            .filter(|path| path.split('/').count() <= MAX_COMPONENT_RESOURCE_PATH_COMPONENTS)
            .ok_or_else(|| image_error("use a local relative img src such as assets/logo.png (up to 512 bytes and 32 path components); no parent segments, spaces or URLs"))?;
        let extension = Path::new(path)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let kind = match extension.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "webp" => ComponentResourceKind::Raster,
            "svg" => ComponentResourceKind::Svg,
            _ => {
                return Err(image_error(
                    "img src must end in .png, .jpg, .jpeg, .webp or .svg",
                ));
            }
        };
        self.files.entry(path.to_owned()).or_insert(Request {
            start,
            kind,
            unclaimed: 0,
        });
        if self.files.len() > MAX_COMPONENT_RESOURCE_SOURCES_PER_PACKAGE {
            return Err(image_error(
                "at most 256 distinct local images are allowed per HTML entry",
            ));
        }
        Ok(path)
    }

    // Reconcile against the recovered DOM, which can reorder or discard tags.
    pub(super) fn claim<'a>(
        &mut self,
        element: &'a blitz_dom::ElementData,
    ) -> Result<&'a str, PackageLoadError> {
        let path = element
            .attr(blitz_dom::local_name!("src"))
            .unwrap_or_default();
        let path = path.strip_prefix("./").unwrap_or(path);
        let request = self
            .files
            .get_mut(path)
            .filter(|f| f.unclaimed != 0)
            .ok_or_else(|| {
                image_error("unexpected img after HTML recovery; check the surrounding markup")
            })?;
        request.unclaimed -= 1;
        Ok(path)
    }

    pub(super) fn check_complete(&self, source: &str) -> Result<(), PackageLoadError> {
        if let Some(file) = self.files.values().find(|f| f.unclaimed != 0) {
            return Err(located(
                source,
                file.start,
                image_error("place img inside a surface; check the surrounding markup"),
            ));
        }
        Ok(())
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub(super) fn kind(&self, claimed: &str) -> ComponentResourceKind {
        self.files[claimed].kind
    }

    pub(super) fn capture(
        &self,
        source: &str,
        root: &Path,
        owner: &PackageId,
        budget: &mut ReadBudget,
        previous: Option<&ValidatedManifest>,
    ) -> Result<StandaloneImages, PackageLoadError> {
        let mut images = StandaloneImages::default();
        let mut remaining = MAX_COMPONENT_RESOURCE_SNAPSHOT_DECODED_BYTES;
        for (path, request) in &self.files {
            let old = previous.and_then(|entry| {
                entry
                    .manifest
                    .surfaces
                    .first()
                    .and_then(SurfaceTemplate::entry_images)
                    .and_then(|images| images.0.get(path))
            });
            let image = request
                .read(root, path, owner, budget, remaining, old)
                .map_err(|e| located(source, request.start, e))?;
            remaining = remaining
                .checked_sub(image.decoded.decoded_bytes())
                .ok_or_else(|| {
                    located(
                        source,
                        request.start,
                        image_error(format!("{path}: decoded images exceed 256 MiB")),
                    )
                })?;
            images.0.insert(path.clone(), image);
        }
        Ok(images)
    }
}

impl Request {
    fn read(
        &self,
        root: &Path,
        path: &str,
        owner: &PackageId,
        budget: &mut ReadBudget,
        remaining: u64,
        previous: Option<&Arc<Image>>,
    ) -> Result<Arc<Image>, PackageLoadError> {
        let limit = match self.kind {
            ComponentResourceKind::Raster => MAX_COMPONENT_RASTER_SOURCE_BYTES,
            ComponentResourceKind::Svg => MAX_COMPONENT_SVG_SOURCE_BYTES,
        };
        let encoded = LocalPackageFileSystem
            .read_regular_nofollow(root, path, limit)
            .map_err(|error| {
                let reason = match error {
                    SecureReadError::TooLarge => {
                        "image exceeds the file limit (8 MiB raster, 2 MiB SVG)"
                    }
                    SecureReadError::Symlink => "use a regular image file without symlinks",
                    SecureReadError::Special => "expected a regular image file",
                    SecureReadError::Missing(_) => "image not found relative to the HTML file",
                    SecureReadError::Mutation => "image changed during the read; save again",
                    SecureReadError::Io(_) => {
                        "could not read image; check the path and permissions"
                    }
                };
                image_error(format!("{path}: {reason}"))
            })?;
        budget.account(encoded.len())?;
        // Always reopen under the same rules. Reuse is by exact input bytes,
        // not timestamps, metadata, a digest or a device-generation handle.
        if let Some(old) = previous.filter(|image| image.encoded == encoded) {
            return Ok(Arc::clone(old));
        }
        let id = ComponentResourceSourceId::new(
            owner.clone(),
            ComponentResourcePath::new(path.to_owned()),
            self.kind,
        );
        let decoded = match self.kind {
            ComponentResourceKind::Raster => {
                ComponentResourceSource::decode_raster(id, &encoded, remaining).map_err(|e| {
                    image_error(format!("{path}: {}", e.message.replace("component ", "")))
                })?
            }
            ComponentResourceKind::Svg => {
                ComponentResourceSource::parse_svg(id, &encoded)
                    .map_err(|e| {
                        image_error(format!(
                            "{path}:{}:{}: {}",
                            e.line,
                            e.column,
                            e.message.replace("component SVG", "simple SVG")
                        ))
                    })?
                    .0
            }
        };
        Ok(Arc::new(Image {
            encoded,
            decoded: Arc::new(decoded),
        }))
    }
}

struct Image {
    encoded: Vec<u8>,
    decoded: Arc<ComponentResourceSource>,
}

impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        self.encoded == other.encoded
    }
}
impl Eq for Image {}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct StandaloneImages(BTreeMap<String, Arc<Image>>);

impl fmt::Debug for StandaloneImages {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.paths()).finish()
    }
}

impl StandaloneImages {
    pub(super) fn files(&self) -> impl Iterator<Item = (&Path, &[u8])> {
        self.0
            .iter()
            .map(|(path, image)| (Path::new(path), image.encoded.as_slice()))
    }

    pub(super) fn remaining_decoded_bytes(&self) -> u64 {
        // capture() has already checked the sum, including non-widget images.
        MAX_COMPONENT_RESOURCE_SNAPSHOT_DECODED_BYTES
            - self
                .0
                .values()
                .map(|image| image.decoded.decoded_bytes())
                .sum::<u64>()
    }

    /// Definition-local associations share the captured source with ordinary
    /// images. Nothing is re-read or decoded during catalog construction.
    pub(super) fn widget_catalog(
        &self,
        package: &ResolvedPackage,
        roots: &[SurfaceRoot],
        dependencies: ComponentResourceCatalog,
        previous: Option<&Self>,
    ) -> Result<ComponentResourceCatalog, PackageLoadError> {
        if self.0.is_empty() {
            return Ok(dependencies);
        }
        let mut sources = BTreeMap::new();
        let mut associations = Vec::new();
        for export in package.components() {
            let key =
                crate::ComponentDefinitionKey::new(package.id().clone(), export.name().clone());
            for (ordinal, declaration) in export.resources().iter().enumerate() {
                let path = declaration.source().as_str();
                let image = &self.0[path].decoded;
                sources.entry(path).or_insert_with(|| Arc::clone(image));
                associations.push(ComponentResourceAssociation::new(
                    key.clone(),
                    declaration.name().clone(),
                    Arc::clone(image),
                    ordinal as u16,
                ));
            }
        }
        let mut surface_associations = Vec::new();
        for root in roots {
            let owner =
                SurfaceResourceOwner::new(package.id().clone(), root.declaration.id.clone());
            for (ordinal, declaration) in root.declaration.grants.resources.iter().enumerate() {
                let path = declaration.source().as_str();
                let image = &self.0[path].decoded;
                sources.entry(path).or_insert_with(|| Arc::clone(image));
                surface_associations.push(SurfaceResourceAssociation::new(
                    owner.clone(),
                    declaration.name().clone(),
                    Arc::clone(image),
                    ordinal as u16,
                ));
            }
        }
        let local_count = associations.len().checked_add(surface_associations.len())
            .filter(|&count| count <= MAX_COMPONENT_RESOURCE_ASSOCIATIONS_PER_PACKAGE)
            .ok_or_else(|| PackageLoadError::new(PackageErrorKind::ComponentResourceAssociationLimit,
                format!("widgets and surfaces share a limit of {MAX_COMPONENT_RESOURCE_ASSOCIATIONS_PER_PACKAGE} image associations per entry")))?;
        let mut totals = ComponentResourceValidationTotals {
            source_count: dependencies.totals().source_count + sources.len(),
            source_read_count: dependencies.totals().source_read_count + sources.len(),
            association_count: dependencies.totals().association_count + local_count,
            ..dependencies.totals().clone()
        };
        for (path, image) in &sources {
            let reused = previous
                .and_then(|old| old.0.get(*path))
                .is_some_and(|old| Arc::ptr_eq(&old.decoded, image));
            totals.encoded_bytes += image.encoded_bytes();
            totals.decoded_bytes += image.decoded_bytes();
            match image.as_ref() {
                ComponentResourceSource::Raster(_) => {
                    totals.source_decode_count += usize::from(!reused)
                }
                ComponentResourceSource::Svg(svg) => {
                    totals.source_parse_count += usize::from(!reused);
                    totals.svg_node_count += svg.statistics().node_count;
                    totals.svg_path_segment_count += svg.statistics().path_segment_count;
                }
            }
        }
        Ok(ComponentResourceCatalog::new(
            dependencies
                .sources()
                .iter()
                .cloned()
                .chain(sources.into_values())
                .collect(),
            dependencies
                .associations()
                .iter()
                .cloned()
                .chain(associations)
                .collect(),
            surface_associations,
            totals,
        ))
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    pub(super) fn project(&self, paths: BTreeSet<String>) -> Self {
        Self(
            paths
                .into_iter()
                .map(|path| {
                    let image = Arc::clone(&self.0[&path]);
                    (path, image)
                })
                .collect(),
        )
    }

    /// Prime Blitz's ordinary image cache before attaching any elements.
    /// This preserves authored src selectors, intrinsic sizing and the usual
    /// paint path without issuing a URL request or decoding per output.
    pub(crate) fn install(
        &self,
        document: &mut HtmlDocument,
        base: Option<&str>,
    ) -> Result<(), PackageLoadError> {
        if self.0.is_empty() {
            return Ok(());
        }
        let base = base
            .and_then(|s| Url::parse(s).ok())
            .ok_or_else(|| image_error("missing document base for local images"))?;
        for (path, image) in &self.0 {
            let url = base
                .join(path)
                .map_err(|_| image_error("invalid prepared image path"))?;
            let resource = match image.decoded.as_ref() {
                ComponentResourceSource::Raster(raster) => Resource::Image(
                    ImageType::Image,
                    raster.width(),
                    raster.height(),
                    Arc::clone(raster.rgba8()),
                ),
                ComponentResourceSource::Svg(svg) => Resource::Svg(
                    ImageType::Image,
                    SvgImageData {
                        tree: Arc::clone(svg.tree()),
                        intrinsic_width: Some(svg.width()),
                        intrinsic_height: Some(svg.height()),
                    },
                ),
            };
            document.load_resource(ResourceLoadResponse {
                request_id: 0, // No requests exist in the empty document.
                node_id: None,
                resolved_url: Some(url.into()),
                result: Ok(resource),
            });
        }
        Ok(())
    }
}
