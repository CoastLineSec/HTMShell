use super::{Fixture, dependency, v1, v2_library, v2_shell};
use crate::{PackageErrorKind, ValidatedManifest};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn watch_inputs_preserve_frozen_names_targets_and_missing_urls_without_rescanning() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    fixture.write_root(&v1("watch"));
    let dir = &fixture.root;
    let custom = dir.join("custom.json");
    fs::rename(fixture.manifest(), &custom).unwrap();
    fs::rename(dir.join("panel.html"), dir.join("content.html")).unwrap();
    symlink("content.html", dir.join("panel.html")).unwrap();
    fs::write(
        dir.join("content.html"),
        r#"<link rel="stylesheet" href="theme.css">
        <img src="logo.svg"><img src="https://invalid.example/ignored.png">"#,
    )
    .unwrap();
    fs::write(
        dir.join("theme.css"),
        "@import 'base.css'; .unused:hover { background: url(icons/missing.png) }",
    )
    .unwrap();
    fs::write(dir.join("base.css"), "body { color: red }").unwrap();
    fs::write(
        dir.join("picture.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#,
    )
    .unwrap();
    symlink("picture.svg", dir.join("logo.svg")).unwrap();
    fs::write(dir.join("overlay.html"), r#"<img src="logo.svg">"#).unwrap();

    let package = ValidatedManifest::load(&custom).unwrap();
    let before = package.deterministic_package_graph_json().unwrap();
    fs::remove_file(dir.join("logo.svg")).unwrap();
    symlink("changed.svg", dir.join("logo.svg")).unwrap();
    fs::remove_file(dir.join("theme.css")).unwrap();
    fs::remove_file(dir.join("panel.html")).unwrap();
    assert_eq!(
        package.watch_inputs(),
        BTreeSet::from(
            [
                "custom.json",
                "panel.html",
                "content.html",
                "overlay.html",
                "theme.css",
                "base.css",
                "icons/missing.png",
                "logo.svg",
                "picture.svg",
            ]
            .map(PathBuf::from)
        )
    );
    assert_eq!(package.snapshot().source_inventory().len(), 3);
    assert_eq!(package.deterministic_package_graph_json().unwrap(), before);
}

fn shell_with_library(path: &str) -> String {
    let deps = format!("[{}]", dependency("widgets", "org.example.widgets", path));
    v2_shell("org.example.watch", None, &deps)
}

#[test]
fn missing_dependencies_retry_only_the_deepest_validated_path() {
    let fixture = Fixture::new();
    fixture.write_root(&v2_shell("org.example.watch", None, "[]"));
    let original = ValidatedManifest::load(fixture.manifest()).unwrap();
    let inputs = original.watch_inputs();
    let check = |kind, expected: &str| {
        let error = original.prepare_replacement().unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
        assert_eq!(error.retry_input(), Some(Path::new(expected)));
        assert_eq!(original.watch_inputs(), inputs);
        assert!(!inputs.contains(Path::new(expected)));
        assert_eq!(original.snapshot().generation().get(), 1);
        error
    };
    fs::write(fixture.manifest(), shell_with_library("libs/widgets")).unwrap();
    check(
        PackageErrorKind::DependencyMissing,
        "libs/widgets/shell.json",
    );
    let deps = format!(
        "[{}]",
        dependency("theme", "org.example.theme", "nested/theme")
    );
    fixture.write_library(
        "libs/widgets",
        &v2_library("org.example.widgets", None, &deps),
    );
    let hint = "libs/widgets/nested/theme/shell.json";
    let missing = check(PackageErrorKind::DependencyMissing, hint);
    assert_eq!(missing.logical_path(), Some("nested/theme"));
    assert!(!format!("{missing:?}").contains(hint));
    assert!(!missing.to_string().contains(hint));
    fs::create_dir_all(fixture.root.join("libs/widgets/nested/theme")).unwrap();
    check(PackageErrorKind::DependencyMissing, hint);
    fs::write(fixture.root.join(hint), "{").unwrap();
    check(PackageErrorKind::MalformedJson, hint);
    fs::write(
        fixture.root.join(hint),
        v2_library("org.example.theme", None, "[]"),
    )
    .unwrap();
    let repaired = ValidatedManifest::load(fixture.manifest()).unwrap();
    assert_eq!(
        repaired.watch_inputs(),
        BTreeSet::from(
            [
                "shell.json",
                "panel.html",
                "overlay.html",
                "libs/widgets/shell.json",
                hint
            ]
            .map(PathBuf::from)
        )
    );
}

#[test]
fn retry_input_is_not_truncated_to_the_diagnostic_path_limit() {
    let fixture = Fixture::new();
    let path = vec!["x".repeat(170); 3].join("/");
    assert_eq!(path.len(), super::MAX_PACKAGE_PATH_BYTES);
    fixture.write_root(&shell_with_library(&path));
    fs::create_dir_all(fixture.root.join(&path)).unwrap();
    let err = ValidatedManifest::load(fixture.manifest()).unwrap_err();
    assert_eq!(err.kind(), PackageErrorKind::DependencyMissing);
    assert_eq!(err.logical_path(), Some(path.as_str()));
    assert_eq!(
        err.retry_input(),
        Some(Path::new(&path).join("shell.json").as_path())
    );
}

#[test]
fn no_retry_input_from_unvalidated_or_symlinked_paths() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    fixture.write_root(&shell_with_library("../outside"));
    let load_error = || ValidatedManifest::load(fixture.manifest()).unwrap_err();
    assert_eq!(load_error().retry_input(), None);
    symlink("elsewhere", fixture.root.join("alias")).unwrap();
    fs::write(fixture.manifest(), shell_with_library("alias")).unwrap();
    let error = load_error();
    assert_eq!(error.kind(), PackageErrorKind::DependencySymlink);
    assert_eq!(error.retry_input(), None);
    fs::write(fixture.manifest(), "{").unwrap();
    assert_eq!(load_error().retry_input(), None);
}
