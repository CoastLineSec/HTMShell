//! Keep library reads in the same candidate budget as the HTML entry. The
//! equality key is the exact bytes read, not file metadata or timestamps.
use super::*;

#[derive(Default, PartialEq, Eq)]
pub(in crate::package) struct LibraryInputs(BTreeMap<PathBuf, Option<Vec<u8>>>);

impl fmt::Debug for LibraryInputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LibraryInputs")
            .field("files", &self.0.len())
            .finish()
    }
}

impl LibraryInputs {
    // A declared path belongs in the retry set even when reading it fails.
    pub(in crate::package) fn watch(&mut self, relative: PathBuf) {
        self.0.entry(relative).or_default();
    }

    pub(in crate::package) fn record(
        &mut self,
        relative: PathBuf,
        bytes: Vec<u8>,
    ) -> Result<(), PackageLoadError> {
        let captured = self.0.entry(relative).or_default();
        if captured.as_ref().is_some_and(|old| old != &bytes) {
            return Err(invalid(
                "a library file changed during validation; save again",
            ));
        }
        *captured = Some(bytes);
        Ok(())
    }

    pub(in crate::package) fn matches(&self, relative: &Path, bytes: &[u8]) -> bool {
        self.0.get(relative).and_then(Option::as_deref) == Some(bytes)
    }

    // A desktop may also reference a library file directly. Owners remain
    // distinct, but they must not see different revisions in one candidate.
    pub(super) fn check_shared_file(
        &self,
        path: &Path,
        bytes: &[u8],
    ) -> Result<(), PackageLoadError> {
        if self.0.contains_key(path) && !self.matches(path, bytes) {
            return Err(invalid(format!(
                "{} changed during validation; save again",
                path.display()
            )));
        }
        Ok(())
    }

    pub(super) fn retry(&self, mut error: PackageLoadError) -> PackageLoadError {
        error.standalone_retry_inputs = self.0.keys().cloned().collect();
        error
    }
}

impl GraphBuilder<'_> {
    // The HTML root has no manifest to read. Reserve its place before
    // descending so the package and depth limits include the desktop.
    pub(super) fn html_dependencies(
        &mut self,
        owner: &PackageId,
        declarations: &imports::Imports,
        source: &str,
    ) -> Result<Vec<ResolvedPackageDependency>, PackageLoadError> {
        let dependencies = declarations.dependencies();
        let root = self.composition_root.clone();
        self.locations.insert(
            root.clone(),
            SeenLocation {
                id: owner.clone(),
                state: VisitState::Visiting,
            },
        );
        self.ids.insert(owner.clone(), (root.clone(), None));
        let mut inputs = LibraryInputs::default();
        for declaration in &dependencies {
            inputs.watch(Path::new(&declaration.logical_path).join(PACKAGE_MANIFEST_FILE));
        }
        self.html_libraries = Some(inputs);
        let mut resolved = Vec::with_capacity(dependencies.len());
        for (index, dependency) in dependencies.iter().enumerate() {
            let (direct, _) = self
                .resolve_dependencies(owner, &root, std::slice::from_ref(dependency), 0)
                .map_err(|error| declarations.at_link(index, source, error))?;
            resolved.extend(direct);
        }
        Ok(resolved)
    }
}
