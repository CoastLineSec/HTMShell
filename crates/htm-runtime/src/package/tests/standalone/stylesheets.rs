use super::*;

fn link(path: &str) -> String {
    format!(r#"<link rel="stylesheet" href="{path}">"#)
}

fn entry(fixture: &Fixture, head: &str) -> PathBuf {
    let file = fixture.root.join("desktop.html");
    let roots = panel("", CLOCK) + &footer("Ready");
    fs::write(
        &file,
        format!("<!doctype html>\n<head>\n  {head}</head><body>{roots}</body>"),
    )
    .unwrap();
    file
}

#[test]
fn linked_stylesheets_share_checked_bytes_and_distinguish_css_only_edits() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.root.join("styles")).unwrap();
    let sheet = fixture.root.join("styles/base~v1.CSS");
    let css = "header { color: red }";
    fs::write(&sheet, css).unwrap();
    let file = entry(
        &fixture,
        r#"<link href="./styles/base~v1.CSS" rel=" STYLESHEET ">
        <style>:root {color: gold}</style><link rel=stylesheet href=styles/base~v1.CSS>"#,
    );
    let shell = ValidatedManifest::load_html(&file).unwrap();
    let snapshot = shell.snapshot();
    assert_eq!(
        snapshot.bytes_read(),
        fs::metadata(&file).unwrap().len() + css.len() as u64
    );
    let sources = snapshot.source_inventory();
    assert_eq!(sources.len(), 2);
    assert_eq!(
        sources[1].roles(),
        &[PackageSourceRole::StandaloneStylesheet]
    );
    assert_eq!(
        shell.watch_inputs(),
        [
            PathBuf::from("desktop.html"),
            PathBuf::from("styles/base~v1.CSS")
        ]
        .into()
    );
    let resources = |id| {
        &shell
            .surface(id)
            .unwrap()
            .prepared_document()
            .unwrap()
            .root_resources
    };
    assert!(Arc::ptr_eq(resources("bar"), resources("status")));
    assert_eq!(resources("bar").0.len(), 1);
    assert!(shell.same_html_entry(&shell.prepare_replacement().unwrap()));
    fs::write(&sheet, "header { color: tan }").unwrap();
    assert!(!shell.same_html_entry(&shell.prepare_replacement().unwrap()));
    assert_eq!(
        resources("bar")
            .0
            .values()
            .next()
            .unwrap()
            .as_ref()
            .unwrap()
            .bytes
            .as_ref(),
        css.as_bytes()
    );
}

#[test]
fn stylesheet_admission_checks_structure_and_spelling_before_io() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("theme.css"), "").unwrap();
    for invalid in [
        "<link>",
        "<link href=theme.css>",
        "<link rel=stylesheet>",
        "<link rel=stylesheet href=theme.css href=theme.css>",
        "<link rel=stylesheet media=screen href=theme.css>",
        "<link rel=stylesheet disabled href=theme.css>",
        "<link rel='alternate stylesheet' href=theme.css>",
        "<link rel='stylesheet stylesheet' href=theme.css>",
        "<link rel=stylesheet data-htm-surface=panel href=theme.css>",
        "<link rel=stylesheet onclick=x href=theme.css>",
        "</head><body><link rel=stylesheet href=theme.css>",
    ] {
        assert!(
            ValidatedManifest::load_html(entry(&fixture, invalid)).is_err(),
            "{invalid}"
        );
    }
    for path in [
        "",
        "theme",
        "a.png",
        "/theme.css",
        "//host/theme.css",
        "file:theme.css",
        "https://host/theme.css",
        "../theme.css",
        "dir/../theme.css",
        "&#46;./theme.css",
        "styles//theme.css",
        "a/./theme.css",
        "././theme.css",
        "a\\theme.css",
        "theme.css?x.css",
        "theme.css#x.css",
        "%2etheme.css",
        "x y.css",
        "theme.css ",
    ] {
        let error = ValidatedManifest::load_html(entry(&fixture, &link(path))).unwrap_err();
        assert!(
            error.html_diagnostic().contains("relative .css href"),
            "{path}: {error}"
        );
        assert!(error.standalone_retry_inputs().is_empty());
    }
    let error = read(&panel("", &link("theme.css"))).unwrap_err();
    assert!(error.html_diagnostic().contains("directly inside head"));
}

#[test]
fn standalone_stylesheets_enforce_the_embedded_css_policy_and_report_locations() {
    let fixture = Fixture::new();
    let path = fixture.root.join("theme.css");
    let file = entry(&fixture, &link("theme.css"));
    for rule in [
        r#"@import "other.css";"#,
        r#"@font-face{font-family:test;src:local(test)}"#,
        r#"@media print { header{ background: image-set("test.png" 1x) } }"#,
        r#"header { --unused: u\72l(icon.png); }"#,
    ] {
        fs::write(&path, format!("/* line one */\n{rule}")).unwrap();
        let error = ValidatedManifest::load_html(&file).unwrap_err();
        let diagnostic = error.html_diagnostic();
        assert!(
            diagnostic.contains("desktop.html: 3:3: theme.css:2:"),
            "{diagnostic}"
        );
        assert!(read(&format!("<style>{rule}</style>{}", panel("", ""))).is_err());
    }
    fs::write(&path, [0xff]).unwrap();
    assert!(
        ValidatedManifest::load_html(&file)
            .unwrap_err()
            .html_diagnostic()
            .contains("UTF-8")
    );
    fs::write(&path, "/* url(x) */ header{color: gold; unknown:test}").unwrap();
    ValidatedManifest::load_html(&file).unwrap();
}

#[test]
fn stylesheet_read_rejects_links_and_non_files_and_preserves_all_retry_names() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let root = &fixture.root;
    fs::create_dir(root.join("styles")).unwrap();
    fs::write(root.join("styles/base.css"), "body{}").unwrap();
    symlink("styles", root.join("alias")).unwrap();
    symlink("styles/base.css", root.join("alias.css")).unwrap();
    fs::create_dir(root.join("dir.css")).unwrap();
    for (path, reason) in [
        ("alias/base.css", "symlinks"),
        ("alias.css", "symlinks"),
        ("dir.css", "regular file"),
        ("new.css", "not found"),
    ] {
        let file = entry(
            &fixture,
            &(link(path) + &link("styles/base.css") + &link(path)),
        );
        let err = ValidatedManifest::load_html(file).unwrap_err();
        assert!(err.html_diagnostic().contains(reason), "{err}");
        assert_eq!(
            err.standalone_retry_inputs(),
            &[PathBuf::from(path), PathBuf::from("styles/base.css")]
        );
    }
}

#[test]
fn stylesheet_bounds_include_repeats_and_the_original_href() {
    let fixture = Fixture::new();
    let dir = "x".repeat(170);
    let path = format!("{dir}/{dir}/{}.css", "z".repeat(164));
    let href = format!("./{path}");
    assert_eq!(href.len(), 512);
    let file = fixture.root.join(&path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, " ".repeat(1024 * 1024)).unwrap();
    let html = entry(&fixture, &link(&href).repeat(16));
    let valid = ValidatedManifest::load_html(&html).unwrap();
    assert_eq!(
        valid.snapshot().bytes_read(),
        fs::metadata(&html).unwrap().len() + 1024 * 1024
    );
    for (head, reason) in [
        (link(&href).repeat(17), "16 stylesheet links"),
        (link(&format!("./x{path}")), "512 bytes"),
    ] {
        let err = ValidatedManifest::load_html(entry(&fixture, &head)).unwrap_err();
        assert!(err.html_diagnostic().contains(reason), "{err}");
    }
    fs::write(file, " ".repeat(1024 * 1024 + 1)).unwrap();
    let err = ValidatedManifest::load_html(entry(&fixture, &link(&href))).unwrap_err();
    assert!(err.html_diagnostic().contains("1 MiB"), "{err}");
}
