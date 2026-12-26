//! The standalone profile has a closed request list. Validate every link
//! before reading any sheet; do not walk CSS imports as a manifest would.

use super::*;
use crate::resource::{LocalOnlyResourceProvider, RootFile, RootResources};
use url::Url;

pub(super) struct Link {
    pub(super) start: usize,
    path: String,
}

fn relation(value: &str) -> bool {
    let mut tokens = value.split_ascii_whitespace();
    tokens
        .next()
        .is_some_and(|t| t.eq_ignore_ascii_case("stylesheet"))
        && tokens.next().is_none()
}

impl Link {
    pub(super) fn parse(tag: &Tag, start: usize) -> Result<Self, PackageLoadError> {
        if tag.attrs.len() != 2 || !tag_attr(tag, "rel").is_some_and(relation) {
            return Err(invalid(
                "use only <link rel=\"stylesheet\" href=\"theme.css\"> in head, without extra attributes",
            ));
        }
        let href = tag_attr(tag, "href").unwrap_or_default();
        // Inspect the decoded spelling before URL resolution can discard
        // parent segments. Use the same key for file reads, watches and URLs.
        let path = href.strip_prefix("./").unwrap_or(href);
        if href.len() > MAX_COMPONENT_STYLESHEET_PATH_BYTES
            || path.split('/').any(|part| matches!(part, "" | "." | ".."))
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._~-/".contains(&b))
            || !Path::new(path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("css"))
        {
            return Err(invalid(format!(
                "use a relative .css href of at most {MAX_COMPONENT_STYLESHEET_PATH_BYTES} bytes, e.g. styles/theme.css; no parent segments, spaces or URL escapes"
            )));
        }
        Ok(Self {
            start,
            path: path.to_owned(),
        })
    }

    pub(super) fn check_head(
        &self,
        element: &blitz_dom::ElementData,
        in_head: bool,
        source: &str,
    ) -> Result<(), PackageLoadError> {
        if !in_head
            || !element
                .attr(blitz_dom::local_name!("rel"))
                .is_some_and(relation)
            || !element
                .attr(blitz_dom::local_name!("href"))
                .is_some_and(|href| href.strip_prefix("./").unwrap_or(href) == self.path)
        {
            return Err(located(
                source,
                self.start,
                invalid("place each stylesheet link directly inside head"),
            ));
        }
        Ok(())
    }

    fn read(
        &self,
        fs: &dyn ReadOnlyPackageFileSystem,
        root: &Path,
        budget: &mut ReadBudget,
    ) -> Result<RootFile, PackageLoadError> {
        let bytes = fs
            .read_regular_nofollow(root, &self.path, MAX_COMPONENT_STYLESHEET_BYTES)
            .map_err(|error| {
                let reason = match error {
                    SecureReadError::TooLarge => "exceeds the 1 MiB stylesheet limit",
                    SecureReadError::Symlink => "use a regular file without symlinks",
                    SecureReadError::Special => "expected a regular file",
                    SecureReadError::Missing(_) => "stylesheet not found relative to the HTML file",
                    SecureReadError::Mutation => "file changed during the read; save again",
                    SecureReadError::Io(_) => {
                        "could not read stylesheet; check the path and permissions"
                    }
                };
                PackageLoadError::new(
                    PackageErrorKind::RootResourceInvalid,
                    format!("{}: {reason}", self.path),
                )
            })?;
        budget.account(bytes.len())?;
        let css = std::str::from_utf8(&bytes)
            .map_err(|_| invalid(format!("{}: save the stylesheet as UTF-8", self.path)))?;
        check_css(css, &self.path)?;
        Ok(RootFile::stylesheet(&self.path, bytes))
    }
}

pub(super) fn capture(
    links: &[Link],
    source: &str,
    fs: &dyn ReadOnlyPackageFileSystem,
    root: &Path,
    budget: &mut ReadBudget,
) -> Result<Arc<RootResources>, PackageLoadError> {
    let mut sheets = RootResources::default();
    let base =
        Url::parse(LocalOnlyResourceProvider::virtual_document_url()).expect("static root URL");
    for link in links {
        let url = base
            .join(&link.path)
            .expect("validated relative stylesheet path");
        if let std::collections::btree_map::Entry::Vacant(entry) = sheets.0.entry(url) {
            let file = link.read(fs, root, budget).map_err(|error| {
                let mut error = located(source, link.start, error);
                error.standalone_retry_inputs = links
                    .iter()
                    .map(|item| PathBuf::from(&item.path))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                error
            })?;
            entry.insert(Ok(file));
        }
    }
    Ok(Arc::new(sheets))
}
