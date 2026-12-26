use super::*;
use std::os::unix::fs::symlink;

const MARK: &[u8] = include_bytes!("../../../../../../examples/images/assets/mark.png");
const SVG: &[u8] = include_bytes!("../../../../../../examples/images/assets/compass.svg");

fn entry(fixture: &Fixture, body: &str) -> PathBuf {
    let path = fixture.root.join("desktop.html");
    fs::write(&path, format!("<!doctype html>\n<body>\n  {body}</body>")).unwrap();
    path
}

#[test]
fn standalone_images_are_shared_but_scoped_to_the_recovered_surface() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("icon.png"), MARK).unwrap();
    fs::write(fixture.root.join("logo.svg"), SVG).unwrap();
    let img = r#"<img src="./icon.png" alt="Logo">"#;
    let body = panel("", &format!("{img}<img src=icon.png alt=''>"))
        + &footer(&format!("{img}<img src=logo.svg alt=''>"));
    let path = entry(&fixture, &body);
    let shell = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(
        shell.snapshot().bytes_read(),
        fs::metadata(&path).unwrap().len() + (MARK.len() + SVG.len()) as u64
    );
    assert_eq!(
        shell.watch_inputs(),
        ["desktop.html", "icon.png", "logo.svg"]
            .map(PathBuf::from)
            .into()
    );
    let paths = |id| {
        shell
            .surface(id)
            .unwrap()
            .prepared_document()
            .unwrap()
            .standalone_images
            .paths()
            .collect::<Vec<_>>()
    };
    assert_eq!(paths("bar"), ["icon.png"]);
    assert_eq!(paths("status"), ["icon.png", "logo.svg"]);
    let then = shell.prepare_replacement().unwrap();
    assert!(shell.same_html_entry(&then));
    fs::remove_file(fixture.root.join("icon.png")).unwrap();
    fs::remove_file(fixture.root.join("logo.svg")).unwrap();
    let instantiate = |shell: &ValidatedManifest, id, serial| {
        shell
            .snapshot()
            .instantiate_document(
                shell.surface(id).unwrap().prepared_document().unwrap(),
                serial,
                structural_document_config(
                    crate::resource::LocalOnlyResourceProvider::virtual_document_url(),
                ),
            )
            .unwrap()
            .document
    };
    let panel = instantiate(&shell, "bar", 1);
    let footer = instantiate(&shell, "status", 2);
    let later = instantiate(&then, "bar", 3);
    fn pixels<'a>(doc: &'a blitz_html::HtmlDocument, selector: &str) -> &'a [u8] {
        let slot = doc.query_selector(selector).unwrap().unwrap();
        doc.get_node(slot)
            .unwrap()
            .element_data()
            .unwrap()
            .raster_image_data()
            .unwrap()
            .data
            .as_ref()
    }
    let first = pixels(&panel, "img[src='./icon.png']");
    for other in [
        pixels(&panel, "img[src='icon.png']"),
        pixels(&footer, "img"),
        pixels(&later, "img"),
    ] {
        assert!(std::ptr::eq(first, other), "decoded pixels were not shared");
    }
}

#[test]
fn standalone_images_decode_png_jpeg_webp_and_simple_svg() {
    let fixture = Fixture::new();
    for (path, bytes) in [
        ("mark.PNG", MARK),
        ("compass.svg", SVG),
        (
            "icon.webp",
            include_bytes!(
                "../../../../../../examples/package-graph/packages/controls/assets/alpha-chip.webp"
            )
            .as_slice(),
        ),
        (
            "photo.jpeg",
            include_bytes!(
                "../../../../../../examples/package-graph/packages/controls/assets/photo-swatch.jpg"
            )
            .as_slice(),
        ),
    ] {
        fs::write(fixture.root.join(path), bytes).unwrap();
        let shell = ValidatedManifest::load_html(entry(
            &fixture,
            &panel("", &format!("<img class=icon src={path} alt=''>")),
        ))
        .unwrap();
        assert!(
            shell
                .snapshot()
                .source_inventory()
                .iter()
                .any(|input| input.logical_path() == Path::new(path)
                    && input.roles() == [PackageSourceRole::StandaloneImage])
        );
    }
}

#[test]
fn standalone_images_require_explicit_local_paths_before_any_reads() {
    for src in [
        "",
        "a",
        "a.css",
        "a.gif",
        "/a.png",
        "../a.png",
        "././a.png",
        "a//b.png",
        "a/../b.png",
        "&#46;&#46;/b.png",
        "a\\b.png",
        "a%20b.png",
        "a b.jpg",
        "x?y.png",
        "a#x.svg",
        "data:image/png,x.png",
        "file:a.png",
        "https://example.invalid/a.png",
        "//host/a.svg",
        "resource:a.png",
        "input:a.png",
    ] {
        let error = read(&panel("", &format!(r#"<img src="{src}" alt="">"#))).unwrap_err();
        assert!(
            error.html_diagnostic().contains("img src"),
            "{src}: {error}"
        );
        assert!(error.standalone_retry_inputs().is_empty());
    }
    for attr in [
        "srcset='b.png 2x'",
        "sizes=auto",
        "onload=x",
        "usemap=x",
        "loading=lazy",
        "src=b.png",
        "width=-1",
        "width=auto",
        "height=1.5",
        "height=2px",
        "data-htm-bind=test",
    ] {
        let error = read(&panel("", &format!("<img src=a.png {attr}>"))).unwrap_err();
        assert!(error.standalone_retry_inputs().is_empty(), "{attr}");
    }
    for invalid in [
        "<img>",
        "<image src=a.png>",
        "<div src=a.png></div>",
        "<picture><img src=a.png></picture>",
        "<svg></svg>",
    ] {
        assert!(
            read(&panel("", invalid))
                .unwrap_err()
                .standalone_retry_inputs()
                .is_empty()
        );
    }
}

#[test]
fn standalone_images_reject_unreadable_or_undecodable_content_even_on_inactive_outputs() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    fs::create_dir(root.join("dir.png")).unwrap();
    fs::write(root.join("mark.png"), MARK).unwrap();
    symlink("mark.png", root.join("alias.png")).unwrap();
    symlink(".", root.join("other")).unwrap();
    fs::write(root.join("corrupt.png"), &MARK[..36]).unwrap();
    fs::write(root.join("vector.png"), SVG).unwrap();
    fs::write(
        root.join("bad.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'><image href='mark.png'/></svg>",
    )
    .unwrap();
    fs::File::create(root.join("large.svg"))
        .unwrap()
        .set_len(MAX_COMPONENT_SVG_SOURCE_BYTES + 1)
        .unwrap();
    fs::File::create(root.join("large.png"))
        .unwrap()
        .set_len(MAX_COMPONENT_RASTER_SOURCE_BYTES + 1)
        .unwrap();
    for (src, reason) in [
        ("absent.png", "not found"),
        ("alias.png", "symlink"),
        ("other/mark.png", "symlink"),
        ("dir.png", "regular"),
        ("corrupt.png", "decoded"),
        ("vector.png", "PNG"),
        ("bad.svg", "bad.svg:1:"),
        ("large.svg", "limit"),
        ("large.png", "limit"),
    ] {
        let path = entry(
            &fixture,
            &panel(
                "data-htm-output=not-connected",
                &format!("\n  <img src={src}>"),
            ),
        );
        let error = ValidatedManifest::load_html(path).unwrap_err();
        let message = error.html_diagnostic();
        assert!(
            message.contains("desktop.html: 4:3:")
                && message.contains(src)
                && message.contains(reason),
            "{message}"
        );
        assert_eq!(error.standalone_retry_inputs(), [PathBuf::from(src)]);
    }
}

#[test]
fn standalone_image_counts_and_paths_are_bounded_independently() {
    let fixture = Fixture::new();
    let root = &fixture.root;
    let dir = "x".repeat(170);
    let path = format!("{dir}/{dir}/{}.png", "z".repeat(164));
    let href = format!("./{path}");
    assert_eq!(href.len(), 512);
    fs::create_dir_all(root.join(&dir).join(&dir)).unwrap();
    fs::write(root.join(&path), MARK).unwrap();
    let deep = "a/".repeat(31);
    fs::create_dir_all(root.join(&deep)).unwrap();
    fs::write(root.join(&deep).join("a.png"), MARK).unwrap();
    let load = |html: &str| ValidatedManifest::load_html(entry(&fixture, &panel("", html)));
    load(&format!("<img src={href}><img src={deep}a.png>")).unwrap();
    for bad in [format!("./x{path}"), format!("{deep}a/a.png")] {
        assert!(
            load(&format!("<img src={bad}>"))
                .unwrap_err()
                .standalone_retry_inputs()
                .is_empty()
        );
    }
    let mut many = String::new();
    for n in 0..256 {
        fs::write(root.join(format!("{n}.png")), MARK).unwrap();
        many.push_str(&format!("<img src={n}.png>"));
    }
    assert_eq!(load(&many).unwrap().watch_inputs().len(), 257);
    many.push_str("<img src=overflow.png>");
    assert!(
        load(&many)
            .unwrap_err()
            .html_diagnostic()
            .contains("256 distinct")
    );
    let repeated = "<img src=0.png>".repeat(16_384);
    assert_eq!(load(&repeated).unwrap().watch_inputs().len(), 2);
    assert!(
        load(&(repeated + "<img src=0.png>"))
            .unwrap_err()
            .html_diagnostic()
            .contains("16384")
    );
}
