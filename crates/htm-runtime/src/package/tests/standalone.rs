use super::*;

const CLOCK: &str =
    r#"<time id="time" data-htm-element="clock-text" data-htm-format="%H:%M"></time>"#;

fn panel(attrs: &str, content: &str) -> String {
    format!(r#"<header id="bar" data-htm-surface="panel" {attrs}>{content}</header>"#)
}

fn read(html: &str) -> Result<ValidatedManifest, PackageLoadError> {
    let fixture = Fixture::new();
    let path = fixture.root.join("desktop.html");
    fs::write(&path, html).unwrap();
    ValidatedManifest::load_html(path)
}

#[test]
fn standalone_minimal_and_explicit_settings_share_the_existing_panel_domain() {
    for (attrs, edge, thickness, reserve_space) in [
        ("", PanelEdge::Top, 40, true),
        (
            "data-htm-edge=bottom data-htm-thickness=1 data-htm-reserve-space=false",
            PanelEdge::Bottom,
            1,
            false,
        ),
        (
            "data-htm-edge=top data-htm-thickness=512 data-htm-reserve-space=true",
            PanelEdge::Top,
            512,
            true,
        ),
    ] {
        let shell = read(&panel(attrs, CLOCK)).unwrap();
        let surface = shell.surface("bar").unwrap();
        assert!(surface.is_standalone());
        assert_eq!(
            surface.panel(),
            Some(&PanelTemplate {
                edge,
                thickness,
                reserve_space
            })
        );
        assert_eq!(surface.outputs(), OutputScope::All);
        assert!(surface.overlay().is_none());
        assert!(surface.resources().is_empty());
        assert!(surface.action_references().is_empty());
        assert!(surface.state_references().is_empty());
        assert!(
            surface
                .prepared_document()
                .unwrap()
                .root_resources
                .0
                .is_empty()
        );
        assert_eq!(shell.snapshot().source_inventory().len(), 1);
        assert_eq!(
            shell.snapshot().root_package().schema_source(),
            PackageSchemaSource::StandaloneHtml
        );
        assert!(shell.snapshot().root_package().manifest_source().is_none());
        shell.validate_for_live().unwrap();
    }
}

#[test]
fn standalone_rejects_ambiguous_or_unreachable_declarations() {
    let one = panel("", "ok");
    for html in [
        String::new(),
        "<div>plain</div>".into(),
        format!("{one}{one}"),
        format!("{one}extra"),
        format!("<main>{one}</main>"),
        panel("", "<div id=inner data-htm-surface=panel></div>"),
        panel("", "<span id=bar></span>"),
        panel("", "<span data-htm-edge=top></span>"),
        "<div data-htm-surface=panel></div>".into(),
        one.replace("bar", "Bad_ID"),
        one.replace("panel", "overlay"),
        panel("DATA-HTM-SURFACE=panel", "same"),
        panel("data-htm-edge=left", ""),
        panel("data-htm-thickness=0", ""),
        panel("data-htm-thickness=513", ""),
        panel("data-htm-thickness=40px", ""),
        panel("data-htm-thickness=+4", ""),
        panel("data-htm-reserve-space=yes", ""),
        panel("data-htm-reserve=true", ""),
        panel("", "<style>header{color:red}</style>"),
        panel("", "<htm-clock></htm-clock>"),
        panel("", "<time data-htm-format='%H'></time>"),
        panel("", &CLOCK.replace("%H:%M", "%")),
        panel("", &CLOCK.replace("clock-text", "state-text")),
        panel("", &CLOCK.replace("id=", "id='first' id=")),
    ] {
        let err = read(&html).unwrap_err();
        assert_eq!(err.logical_path(), Some("desktop.html"), "{html}: {err}");
    }
    let err = read(&panel("", "\n  <button>Update</button>"))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("2:3") && err.contains("click-through"),
        "{err}"
    );
}

#[test]
fn standalone_clock_errors_point_to_the_original_html_even_after_recovery() {
    let bad = CLOCK.replace("time\"", "second\"").replace("%H:%M", "%");
    let html = format!(
        "<!doctype html>\n{}",
        panel("", &format!("{CLOCK}\n  {bad}"))
    );
    let error = read(&html).unwrap_err().to_string();
    assert!(
        error.contains("desktop.html:3:3")
            && error.contains("#second")
            && error.contains("data-htm-format"),
        "{error}"
    );
}

#[test]
fn standalone_rejects_input_and_external_sources_without_scanning_plain_text() {
    for content in [
        "<button>Open</button>",
        "<input>",
        "<details>Text</details>",
        "<a href='next'>Next</a>",
        "<span role=button>Label</span>",
        "<div onclick='click()'></div>",
        "<div tabindex=0></div>",
        "<div contenteditable></div>",
        "<script></script>",
        "<span data-htm-action='overlay.open'></span>",
        "<img src=x.png>",
        "<div style='background:url(test.png)'></div>",
    ] {
        assert!(read(&panel("", content)).is_err(), "{content}");
    }
    for head in [
        "<link rel=stylesheet href='local.css'>",
        "<base href='/'>",
        r#"<style>@import "colors.css";</style>"#,
        r#"<style>header { --bg: u\72l(x.png); }</style>"#,
        r#"<style>@media print { #bar{ background:image-set("x.png" 1x) } }</style>"#,
        r#"<style>@font-face{font-family:test;src:local(test)}</style>"#,
    ] {
        assert!(
            read(&format!("{head}{}", panel("", CLOCK))).is_err(),
            "{head}"
        );
    }
    let ok = format!(
        r#"<!-- <button> --><style>#bar {{ color:#fff; }}</style><style>
        /* url() */ #bar::before {{ content: "<input>"; }}
        </style>{}<!--ok-->"#,
        panel("style='color: red'", "&lt;script&gt;")
    );
    read(&ok).unwrap();
}

#[test]
fn standalone_reload_preserves_entry_kind_and_native_settings() {
    let fixture = Fixture::new();
    fixture.write_root(&v1("unrelated"));
    let file = fixture.root.join("desktop.html");
    let original = panel("", CLOCK);
    fs::write(&file, &original).unwrap();
    let initial = ValidatedManifest::load_html(&file).unwrap();
    assert_eq!(
        initial.watch_inputs(),
        [PathBuf::from("desktop.html")].into()
    );
    assert!(initial.reload_live().unwrap().is_standalone());
    for next in [
        panel("data-htm-thickness=48", CLOCK),
        panel("data-htm-edge=bottom", CLOCK),
        panel("data-htm-reserve-space=false", CLOCK),
        original.replace("bar", "new-panel"),
    ] {
        fs::write(&file, next).unwrap();
        let error = initial.prepare_replacement().unwrap_err();
        assert!(error.to_string().contains("restart"), "{error}");
    }
    fs::remove_file(&file).unwrap();
    assert!(initial.reload_live().is_err());
    assert!(initial.prepare_replacement().is_err());
    std::os::unix::fs::symlink("panel.html", &file).unwrap();
    assert!(initial.prepare_replacement().is_err());
    fs::remove_file(&file).unwrap();
    fs::write(&file, [0xff]).unwrap();
    assert!(initial.prepare_replacement().is_err());
    fs::write(&file, vec![b' '; MAX_PACKAGE_HTML_BYTES as usize + 1]).unwrap();
    assert!(initial.prepare_replacement().is_err());
    fs::write(&file, original.replace("%H:%M", "%H")).unwrap();
    let next = initial.prepare_replacement().unwrap();
    assert_eq!(initial.snapshot().generation().get(), 1);
    assert_eq!(next.snapshot().generation().get(), 2);
    assert_eq!(initial.surface("bar").unwrap().html(), original);
}
