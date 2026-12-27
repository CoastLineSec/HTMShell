use super::*;

const ICON: &str = r#"<template data-htm-component="one-icon">
  <htm-input name="icon" type="resource-reference" resource-types="svg" required></htm-input>
  <img src="input:icon" alt="">
</template>"#;
const ART: &str = r#"<htm-resource name="orbit" src="./mark.svg"></htm-resource>"#;
const SHOW: &str = r#"<htm-use component="one-icon" input-icon="resource:orbit"></htm-use>"#;
const SVG: &[u8] = include_bytes!("../../../../../../examples/images/assets/compass.svg");

#[test]
fn resource_limits_are_per_surface_and_shared_with_template_images() {
    let grants = |n| {
        (0..n)
            .map(|i| ART.replace("orbit", &format!("icon-{i}")))
            .collect::<String>()
    };
    let entry = load(&(panel("", &grants(32)) + &footer(&grants(32)))).unwrap();
    assert_eq!(
        entry
            .snapshot()
            .component_resources()
            .totals()
            .association_count,
        64
    );
    assert_eq!(
        load(&panel("", &grants(33))).unwrap_err().kind(),
        PackageErrorKind::SurfaceResourceDeclarationLimit
    );

    // 127 definitions x 32 paths + one surface's 32 aliases = 4096.
    let fixture = Fixture::new();
    fs::write(fixture.root.join("mark.svg"), SVG).unwrap();
    let mut icons = String::new();
    for i in 0..32 {
        fs::write(fixture.root.join(format!("m{i}.svg")), SVG).unwrap();
        icons.push_str(&format!("<img src=m{i}.svg alt=''>"));
    }
    let head = (0..127)
        .map(|i| format!("<template data-htm-component=row-{i}>{icons}</template>"))
        .collect::<String>();
    let path = fixture.root.join("desktop.html");
    let html = head + &panel("", &grants(32));
    fs::write(&path, &html).unwrap();
    let exact = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(
        exact
            .snapshot()
            .component_resources()
            .totals()
            .association_count,
        4096
    );
    fs::write(path, html + &footer(ART)).unwrap();
    assert_eq!(
        exact.prepare_replacement().unwrap_err().kind(),
        PackageErrorKind::ComponentResourceAssociationLimit
    );

    // The 256-source ledger is shared by ordinary img and grants too.
    let many = (0..256)
        .map(|i| format!("<img src=icon-{i}.png alt=''>"))
        .collect::<String>();
    let error = read(&panel("", &format!("{ART}{many}"))).unwrap_err();
    assert!(error.html_diagnostic().contains("256 distinct"), "{error}");
}

fn load(html: &str) -> Result<ValidatedManifest, PackageLoadError> {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("mark.svg"), SVG).unwrap();
    let path = fixture.root.join("desktop.html");
    fs::write(&path, html).unwrap();
    ValidatedManifest::load_html(&path)
}

#[test]
fn grant_requires_a_direct_empty_explicitly_closed_declaration_before_content() {
    for html in [
        panel("", &format!("visible{ART}")),
        panel("", &format!("<div>{ART}</div>")),
        panel("", &format!("{SHOW}{ART}")),
        panel("", &format!("{ART}{ART}")),
        panel("", &ART.replace("></", ">hidden</")),
        panel("", &ART.replace("></", "><span></span></")),
        panel("", &ART.replace("></htm-resource>", "/>")),
        panel("", &ART.replace("</htm-resource>", "")),
        panel("", &ART.replace("name=", "name=other name=")),
        panel("", &ART.replace("name=", "id=meta name=")),
        panel("", &ART.replace("orbit", "Danger")),
        panel("", &ART.replace("orbit", "htm-bad")),
        panel("", &ART.replace("orbit", "a--b")),
        panel("", "<htm-resource name=mark></htm-resource>"),
        panel("", "<htm-resource src=mark.svg></htm-resource>"),
        format!("{ART}{}", panel("", "")),
        format!(
            "<template data-htm-component=one-icon>{ART}</template>{}",
            panel("", "")
        ),
        format!("{}{ART}", panel("", "")),
    ] {
        assert!(load(&html).is_err(), "unexpectedly accepted {html}");
    }
    let entry = load(&panel(
        "",
        &format!(" <!-- prelude -->\n {ART}\n <span>Ready</span>"),
    ))
    .unwrap();
    let doc = widgets::instantiate(&entry);
    assert!(
        doc.document
            .query_selector("htm-resource")
            .unwrap()
            .is_none()
    );
    assert!(
        doc.document
            .query_selector("header > span:first-child")
            .unwrap()
            .is_some()
    );
    assert!(doc.instances.is_empty() && doc.resource_usages.is_empty());
    let root = entry.surface("bar").unwrap().prepared_document().unwrap();
    assert_eq!(root.stats().resource_reference_values, 0);
    assert_eq!(root.standalone_images.paths().count(), 0);
}

#[test]
fn direct_grant_reports_use_and_definition_and_only_its_own_surface_aliases() {
    let wrong = SHOW.replace("orbit", "oribt");
    let html = format!(
        "{ICON}\n{}{}",
        panel("", &format!("\n{ART}\n{wrong}")),
        footer(&ART.replace("orbit", "other"))
    );
    let err = load(&html).unwrap_err();
    assert_eq!(
        err.kind(),
        PackageErrorKind::ComponentResourceReferenceDirectResourceUnknown
    );
    let text = err.html_diagnostic();
    for hint in [
        "7:1",
        "one-icon",
        "defined at 1:1",
        "icon",
        "oribt",
        "#bar",
        "resource:orbit",
        "6:1",
    ] {
        assert!(text.contains(hint), "{text}");
    }
    assert!(!text.contains("other"), "{text}");
    let without = format!("{ICON}{}{}", panel("", SHOW), footer(ART));
    let err = load(&without).unwrap_err().html_diagnostic();
    assert!(
        err.contains("declare an htm-resource") && err.contains("#bar"),
        "{err}"
    );
    let mismatch = load(
        &html
            .replace("oribt", "orbit")
            .replace("resource-types=\"svg\"", "resource-types=\"raster\""),
    )
    .unwrap_err();
    assert_eq!(
        mismatch.kind(),
        PackageErrorKind::ComponentResourceReferenceDirectResourceWrongKind
    );
    for hint in ["raster", "svg", "6:1"] {
        assert!(mismatch.html_diagnostic().contains(hint), "{mismatch}");
    }
}

#[test]
fn surface_grants_share_decoding_with_ordinary_and_definition_local_images_not_authority() {
    let head = ICON.replace("</template>", "<img src=mark.svg alt=''></template>");
    let html = format!(
        "{head}{}{}",
        panel("", &format!("{ART}{SHOW}<img src=mark.svg alt=''>")),
        footer(&format!("{ART}{SHOW}"))
    );
    let entry = load(&html).unwrap();
    assert_eq!(
        entry.snapshot().bytes_read(),
        (html.len() + SVG.len()) as u64
    );
    let catalog = entry.snapshot().component_resources();
    assert_eq!(catalog.totals().source_count, 1);
    assert_eq!(catalog.totals().source_parse_count, 1);
    assert_eq!(catalog.totals().association_count, 3);
    let [top, bottom] = catalog.surface_associations() else {
        panic!()
    };
    assert_ne!(top.owner(), bottom.owner());
    assert!(Arc::ptr_eq(top.source(), bottom.source()));
    assert!(Arc::ptr_eq(
        top.source(),
        catalog.associations()[0].source()
    ));
    let doc = widgets::instantiate(&entry);
    assert_eq!(doc.resource_usages.len(), 2);
    assert!(doc.resource_usages[0].input_value_id().is_some());
    assert!(doc.resource_usages[1].input_value_id().is_none());
    for src in ["resource:orbit", "input:icon"] {
        assert!(load(&panel("", &format!("{ART}<img src={src} alt=''>"))).is_err());
    }
}

#[test]
fn surface_grants_validate_even_unused_paths_files_and_retry_dependencies() {
    for invalid in [
        "../mark.svg",
        "./../mark.svg",
        "././mark.svg",
        "/mark.svg",
        "mark.svg#x",
        "mark.svg?x",
        "a%2fmark.svg",
        "file:mark.svg",
        "https://example.com/img.png",
        "mark.gif",
    ] {
        let err = load(&panel("", &ART.replace("./mark.svg", invalid))).unwrap_err();
        assert_eq!(
            err.kind(),
            PackageErrorKind::RootResourceInvalid,
            "{invalid}: {err}"
        );
        assert!(err.html_diagnostic().contains("1:"), "{err}");
    }
    let fixture = Fixture::new();
    let path = fixture.root.join("desktop.html");
    let src = fixture.root.join("mark.svg");
    fs::write(&path, panel("data-htm-output=DP-12", &format!("\n{ART}"))).unwrap();
    let fail = || {
        ValidatedManifest::load_html(&path)
            .unwrap_err()
            .html_diagnostic()
    };
    for expected in ["image not found", "simple SVG"] {
        let error = fail();
        for hint in ["2:1", "mark.svg", expected] {
            assert!(error.contains(hint), "{error}");
        }
        fs::write(&src, "bad data").unwrap();
    }
    fs::write(&src, SVG).unwrap();
    let shell = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(
        shell.watch_inputs(),
        ["desktop.html", "mark.svg"].map(PathBuf::from).into()
    );
    let same = shell.prepare_replacement().unwrap();
    assert_eq!(
        same.snapshot()
            .component_resources()
            .totals()
            .source_parse_count,
        0
    );
    fs::rename(&src, fixture.root.join("good.svg")).unwrap();
    std::os::unix::fs::symlink("good.svg", src).unwrap();
    assert!(fail().contains("symlink"));
}
