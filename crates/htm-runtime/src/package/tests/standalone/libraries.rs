//! Standalone library graphs share the manifest loader and its limits.
use super::*;

fn link(alias: &str, id: &str, dir: &str) -> String {
    format!(
        r#"<link rel="htm-library" href="{dir}" data-htm-alias="{alias}" data-htm-package="{id}">"#
    )
}

fn desktop(
    fixture: &Fixture,
    imports: &str,
    content: &str,
) -> Result<ValidatedManifest, PackageLoadError> {
    let path = fixture.root.join("desktop.html");
    fs::write(
        &path,
        format!(
            "<head>{imports}</head><body>{}{}</body>",
            panel("", content),
            footer(content)
        ),
    )
    .unwrap();
    ValidatedManifest::load_html(path)
}

#[test]
fn standalone_library_depth_counts_the_entry_and_each_shared_route() {
    let f = Fixture::new();
    let a = link("chain", "org.example.d0", "d0");
    let b = link("shortcut", "org.example.d1", "d0/d1");
    for count in [MAX_DEPENDENCY_DEPTH, MAX_DEPENDENCY_DEPTH + 1] {
        write_chain(&f, count);
        for imports in [format!("{a}{b}"), format!("{b}{a}")] {
            let entry = desktop(&f, &imports, "ok");
            if count == MAX_DEPENDENCY_DEPTH {
                assert_eq!(entry.unwrap().snapshot().packages().len(), count + 1);
            } else {
                assert_eq!(
                    entry.unwrap_err().kind(),
                    PackageErrorKind::DependencyDepthLimit
                );
            }
        }
    }
}

#[test]
fn standalone_library_graph_counts_the_html_root_once() {
    let f = Fixture::new();
    let imports = (0..MAX_DIRECT_DEPENDENCIES)
        .map(|n| {
            link(
                &format!("p{n}"),
                &format!("org.example.p{n}"),
                &format!("packages/p{n}"),
            )
        })
        .collect::<String>();
    let nested = MAX_PACKAGES_PER_GRAPH - MAX_DIRECT_DEPENDENCIES - 1;
    write_wide_graph(&f, nested);
    let shell = desktop(&f, &imports, "ok").unwrap();
    assert_eq!(shell.snapshot().packages().len(), MAX_PACKAGES_PER_GRAPH);
    assert_eq!(
        shell.snapshot().root_package().dependencies().len(),
        MAX_DIRECT_DEPENDENCIES
    );
    write_wide_graph(&f, nested + 1);
    assert_eq!(
        shell.prepare_replacement().unwrap_err().kind(),
        PackageErrorKind::PackageCountLimit
    );
}

#[test]
fn standalone_library_does_not_open_an_imported_shells_documents() {
    let f = Fixture::new();
    for manifest in [v1("wrong"), v2_shell("org.example.wrong", None, "[]")] {
        f.write_library("wrong", &manifest);
        let error = desktop(&f, &link("bad", "org.example.wrong", "wrong"), "oops").unwrap_err();
        assert_eq!(error.kind(), PackageErrorKind::ImportedShellPackage);
        assert!(
            error.html_diagnostic().contains("wrong/shell.json"),
            "{error}"
        );
        assert_eq!(
            error.standalone_retry_inputs(),
            [PathBuf::from("wrong/shell.json")]
        );
    }
}

#[test]
fn standalone_library_distinguishes_package_identity_from_alias_or_folder() {
    let f = Fixture::new();
    let id = "org.example.lamp";
    let a = link("one", id, "lamps");
    let b = link("two", id, "lamps");
    let c = link("three", id, "second");
    f.write_library("lamps", &v2_library(id, Some("1.0.0"), "[]"));
    let shared = desktop(&f, &format!("{a}{b}"), "ok").unwrap();
    assert_eq!(shared.snapshot().packages().len(), 2);
    let deps = shared.snapshot().root_package().dependencies();
    assert_eq!(deps[0].target, deps[1].target);
    for (version, kind) in [
        ("1.0.0", PackageErrorKind::DuplicatePackageId),
        ("2.0.0", PackageErrorKind::PackageVersionConflict),
    ] {
        f.write_library("second", &v2_library(id, Some(version), "[]"));
        assert_eq!(
            desktop(&f, &format!("{a}{c}"), "ok").unwrap_err().kind(),
            kind
        );
    }
}

#[test]
fn standalone_library_shares_by_package_and_reuses_only_unchanged_bytes() {
    let f = Fixture::new();
    let mut links = String::new();
    let mut content = String::new();
    for (alias, dir) in [("one", "first"), ("two", "first"), ("three", "other")] {
        let id = format!("org.example.{dir}");
        links.push_str(&link(alias, &id, dir));
        content.push_str(&format!(
            "<htm-use component={alias}.little-star></htm-use>"
        ));
        f.write_library(
            dir,
            &r#"{"version":2,"package":{"id":"ID","kind":"library"},
            "components":[{"name":"little-star","source":"star.html","styles":["star.css"],
            "resources":[{"name":"icon","type":"svg","source":"icon.svg"}]}]}"#
                .replace("ID", &id),
        );
        fs::write(f.root.join(dir).join("star.html"),r#"<template data-htm-component="little-star"><img src="resource:icon" alt=""></template>"#).unwrap();
        fs::write(f.root.join(dir).join("star.css"), "img { width: 10px }").unwrap();
    }
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect width="16" height="16" fill="#abc123"/></svg>"##;
    let first = f.root.join("first/icon.svg");
    fs::write(&first, svg).unwrap();
    fs::write(f.root.join("other/icon.svg"), svg).unwrap();
    let original = desktop(&f, &links, &content).unwrap();
    let a = original.snapshot().component_resources().sources();
    assert_eq!(a.len(), 2);
    assert!(!Arc::ptr_eq(&a[0], &a[1]));
    assert_eq!(original.snapshot().component_styles().sources().len(), 2);
    let unchanged = original.prepare_replacement().unwrap();
    assert!(original.same_html_entry(&unchanged));
    let b = unchanged.snapshot().component_resources().sources();
    assert!(a.iter().zip(b).all(|(x, y)| Arc::ptr_eq(x, y)));

    fs::write(&first, svg.replace("abc123", "abc124")).unwrap();
    let changed = original.prepare_replacement().unwrap();
    assert!(!original.same_html_entry(&changed));
    let c = changed.snapshot().component_resources().sources();
    assert!(!Arc::ptr_eq(&a[0], &c[0]));
    assert!(Arc::ptr_eq(&a[1], &c[1]));
    assert_eq!(
        changed
            .snapshot()
            .component_resources()
            .totals()
            .source_parse_count,
        1
    );

    // Swapping package IDs without moving the files must never attach a
    // previously decoded source to the wrong directory.
    for (dir, other) in [("first", "other"), ("other", "first")] {
        let file = f.root.join(dir).join("shell.json");
        let manifest = fs::read_to_string(&file).unwrap();
        fs::write(file, manifest.replace(dir, other)).unwrap();
    }
    let path = f.root.join("desktop.html");
    let html = fs::read_to_string(&path).unwrap();
    fs::write(
        path,
        html.replace("example.first", "example.swap")
            .replace("example.other", "example.first")
            .replace("example.swap", "example.other"),
    )
    .unwrap();
    let swapped = changed.prepare_replacement().unwrap();
    assert_eq!(
        swapped
            .snapshot()
            .component_resources()
            .totals()
            .source_parse_count,
        2
    );
    assert!(
        swapped
            .snapshot()
            .component_resources()
            .sources()
            .iter()
            .all(|new| c.iter().all(|old| !Arc::ptr_eq(new, old)))
    );
}
