use super::*;

mod action_grants;
mod audio_actions;
mod grants;
mod images;
mod imports;
mod libraries;
mod power_actions;
mod readings;
mod state_grants;
mod state_widgets;
mod stylesheets;
mod widgets;

const CLOCK: &str =
    r#"<time id="time" data-htm-element="clock-text" data-htm-format="%H:%M"></time>"#;
const TOGGLE: &str = r#"<button id="show" type="button" data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="details"><span>Show</span></button>"#;
const CLOSE: &str = r#"<button id="dismiss" type="button" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>"#;

fn overlay(attrs: &str, content: &str) -> String {
    format!(r#"<aside id="details" data-htm-surface="overlay" {attrs}>{content}</aside>"#)
}

fn panel(attrs: &str, content: &str) -> String {
    format!(r#"<header id="bar" data-htm-surface="panel" {attrs}>{content}</header>"#)
}

fn footer(content: &str) -> String {
    format!(
        r#"<footer id="status" data-htm-surface="panel" data-htm-edge="bottom" data-htm-thickness="32" data-htm-reserve-space="false">{content}</footer>"#
    )
}

fn read(html: &str) -> Result<ValidatedManifest, PackageLoadError> {
    let fixture = Fixture::new();
    let path = fixture.root.join("desktop.html");
    fs::write(&path, html).unwrap();
    ValidatedManifest::load_html(path)
}

fn live(shell: &ValidatedManifest, surface: &str) -> crate::LiveDocument {
    let config = shell.surface(surface).unwrap();
    let kind = if config.overlay().is_some() {
        crate::LiveDocumentKind::TransientOverlay
    } else {
        crate::LiveDocumentKind::Panel
    };
    crate::LiveDocument::load_surface_snapshot(Arc::clone(shell.snapshot()), config, kind, 800, 40)
        .unwrap()
}

#[test]
fn standalone_overlay_routes_only_declared_openers_regardless_of_order() {
    let top = panel("", TOGGLE);
    let bottom = footer(CLOCK);
    let card = overlay(
        "data-htm-keyboard-interactivity=on-demand",
        &format!("{}{CLOSE}", CLOCK.replace("id=\"time\"", "id=utc")),
    );
    for html in [
        format!("{card}{top}{bottom}"),
        format!("{bottom}{top}{card}"),
    ] {
        let shell = read(&html).unwrap();
        assert_eq!(shell.manifest().surfaces.len(), 3);
        let overlay = shell.surface("details").unwrap();
        assert!(overlay.is_standalone());
        assert_eq!(
            overlay.overlay(),
            Some(&OverlayTemplate {
                initially_open: false,
                keyboard_interactivity: OverlayKeyboard::OnDemand,
            })
        );
        assert_eq!(overlay.standalone_overlay_target(), None);
        assert_eq!(
            shell.surface("status").unwrap().standalone_overlay_target(),
            None
        );
        assert_eq!(
            shell.surface("bar").unwrap().standalone_overlay_target(),
            Some("details")
        );
        assert_eq!(shell.snapshot().source_inventory().len(), 1);
    }
    let both = read(&format!(
        "{top}{}{}",
        footer(&TOGGLE.replace("show", "more")),
        overlay("", CLOSE)
    ))
    .unwrap();
    for id in ["bar", "status"] {
        assert_eq!(
            both.surface(id).unwrap().standalone_overlay_target(),
            Some("details")
        );
    }
    assert_eq!(
        both.surface("details")
            .unwrap()
            .overlay()
            .unwrap()
            .keyboard_interactivity,
        OverlayKeyboard::None
    );
}

#[test]
fn standalone_overlay_requires_one_named_card_and_no_panel_geometry() {
    let top = panel("", TOGGLE);
    let card = overlay("", CLOSE);
    for html in [
        top.clone(),
        card.clone(),
        format!("{top}{}", card.replace("aside", "div")),
        format!("{top}{}", card.replace("id=\"details\"", "")),
        format!("{top}{}", card.replace("details", "Bad_ID")),
        format!("{top}{}", card.replace("dismiss", "show")),
        format!("{top}{card}{}", overlay("", "").replace("details", "other")),
        format!(
            "{}{card}",
            panel("data-htm-keyboard-interactivity=none", TOGGLE)
        ),
        panel("", &format!("{TOGGLE}{card}")),
    ] {
        assert!(read(&html).is_err(), "{html}");
    }
    for attrs in [
        "data-htm-edge=top",
        "data-htm-thickness=40",
        "data-htm-reserve-space=false",
        "data-htm-initially-open=false",
        "data-htm-keyboard-interactivity=exclusive",
        "data-htm-keyboard-interactivity",
    ] {
        let error = read(&format!("{top}\n  {}", overlay(attrs, CLOSE)))
            .unwrap_err()
            .html_diagnostic();
        assert!(
            error.contains("desktop.html: 2:3:")
                && error.contains(attrs.split('=').next().unwrap()),
            "{error}"
        );
    }
}

#[test]
fn standalone_overlay_checks_each_exact_output_even_when_disconnected() {
    let named = "data-htm-output=Studio";
    let pair = |a, b| {
        format!(
            "\n  {}\n    {}",
            panel(a, &format!("\n      {TOGGLE}")),
            overlay(b, CLOSE)
        )
    };
    let shell = read(&format!("{}{}", pair(named, named), footer("Everywhere"))).unwrap();
    assert_eq!(
        shell.surface("details").unwrap().outputs(),
        OutputScope::Named("Studio".into())
    );
    for (a, b) in [(named, ""), ("", named), (named, "data-htm-output=studio")] {
        let error = read(&pair(a, b)).unwrap_err().html_diagnostic();
        for detail in [
            "desktop.html: 3:7:",
            "#bar at 2:3",
            "#details at 4:5",
            "data-htm-output",
        ] {
            assert!(error.contains(detail), "{error}");
        }
    }
    let second = footer(&TOGGLE.replace("show", "another"));
    assert!(read(&format!("{}{second}", pair(named, named))).is_err());
    let inactive =
        pair(named, named).replace(CLOSE, &format!("{CLOSE}{}", CLOCK.replace("%H:%M", "%")));
    assert!(
        read(&inactive)
            .unwrap_err()
            .html_diagnostic()
            .contains("data-htm-format")
    );
}

#[test]
fn standalone_overlay_checks_roles_target_and_control_reachability() {
    let top = panel("", TOGGLE);
    let card = overlay("", CLOSE);
    for content in [
        String::new(),
        TOGGLE.replace("id=\"show\"", ""),
        TOGGLE.replace("type=\"button\"", ""),
        TOGGLE.replace("type=\"button\"", "type=submit"),
        TOGGLE.replace("type=", "disabled=false type="),
        TOGGLE.replace("type=", "data-htm-enabled-bind=clock.enabled type="),
        TOGGLE.replace("overlay.toggle", "overlay.close"),
        TOGGLE.replace("overlay.toggle", "overlay.activate"),
        TOGGLE.replace("overlay.toggle", "clock.enable"),
        TOGGLE.replace("data-htm-target=\"details\"", ""),
        TOGGLE.replace("details", "bar"),
        TOGGLE.replace("details", "#details"),
        TOGGLE.replace("details", "Details"),
        TOGGLE.replace("details", ""),
        format!("<div hidden>{TOGGLE}</div>"),
    ] {
        assert!(
            read(&format!("{}{card}", panel("", &content))).is_err(),
            "{content}"
        );
    }
    for content in [
        String::new(),
        CLOSE.replace("overlay.close", "overlay.toggle"),
        CLOSE.replace("overlay.close", "overlay.activate"),
        CLOSE.replace("type=", "data-htm-target=details type="),
        CLOSE.replace("type=", "disabled type="),
        format!("<div inert>{CLOSE}</div>"),
    ] {
        assert!(
            read(&format!("{top}{}", overlay("", &content))).is_err(),
            "{content}"
        );
    }
    let extra = CLOSE
        .replace("dismiss", "secondary")
        .replace("type=", "disabled type=");
    read(&format!("{top}{}", overlay("", &format!("{extra}{CLOSE}")))).unwrap();
}

#[test]
fn standalone_action_button_budget_includes_all_surfaces_and_disabled_controls() {
    let card = overlay("", CLOSE);
    let toggles = (0..63)
        .map(|n| TOGGLE.replace("show", &format!("show-{n}")))
        .collect::<String>();
    let full = format!("{}{card}", panel("", &toggles));
    read(&full).unwrap();
    let extra = footer(&TOGGLE.replace("type=", "disabled type="));
    let error = read(&format!("{full}{extra}")).unwrap_err();
    assert!(
        error
            .html_diagnostic()
            .contains("at most 64 action buttons")
    );
}

#[test]
fn standalone_overlay_watch_matches_control_sets_by_owner_not_source_order() {
    let fixture = Fixture::new();
    let file = fixture.root.join("desktop.html");
    let card = overlay("", CLOSE);
    let second = TOGGLE.replace("show", "second");
    let top = panel("", &format!("{TOGGLE}{second}"));
    let html = format!("{top}{}{card}", footer("Status"));
    fs::write(&file, &html).unwrap();
    let first = ValidatedManifest::load_html(&file).unwrap();
    for changed in [
        html.replace("show", "more"),
        html.replace("dismiss", "close"),
        html.replace(&second, ""),
        html.replace(&second, "").replace("Status", &second),
        html.replace(
            &card,
            &overlay("data-htm-keyboard-interactivity=on-demand", CLOSE),
        ),
    ] {
        fs::write(&file, changed).unwrap();
        let error = first.prepare_replacement().unwrap_err();
        assert_eq!(error.kind(), PackageErrorKind::RootTopologyFailure);
        assert!(error.html_diagnostic().contains("restart"), "{error}");
        assert_eq!(first.snapshot().generation().get(), 1);
    }
    let updated = panel("", &format!("{second}{TOGGLE}").replace("Show", "Details"));
    fs::write(&file, format!("{card}{updated}{}", footer("Ready"))).unwrap();
    let next = first.prepare_replacement().unwrap();
    assert_eq!(next.snapshot().generation().get(), 2);
    assert_eq!(
        next.surface("bar").unwrap().standalone_overlay_target(),
        Some("details")
    );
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
fn standalone_panels_share_one_source_but_only_instantiate_their_own_subtrees() {
    let html = format!(
        r#"<!doctype html><html lang="en">
           <head><style>:root {{ --ink: white }}</style><style>.label {{ color: var(--ink) }}</style></head>
           <body class="theme">{}<!-- separate native surfaces -->{}</body></html>"#,
        footer("<span id=label class=label>Status</span>"),
        panel("", CLOCK),
    );
    let shell = read(&html).unwrap();
    let [bottom, top] = shell.manifest().surfaces.as_slice() else {
        panic!("expected one template per panel");
    };
    assert_eq!((bottom.id(), top.id()), ("status", "bar"));
    assert_eq!(bottom.panel().unwrap().edge, PanelEdge::Bottom);
    assert_eq!(bottom.panel().unwrap().thickness, 32);
    assert!(!bottom.panel().unwrap().reserve_space);
    assert_eq!(top.panel().unwrap().edge, PanelEdge::Top);
    assert!(top.panel().unwrap().reserve_space);
    assert_ne!(bottom.namespace(), top.namespace());
    assert_ne!(bottom.resource_owner(), top.resource_owner());
    assert_eq!(shell.parse_count(), 1);
    assert_eq!(shell.snapshot().source_inventory().len(), 1);
    assert_eq!(shell.watch_inputs(), [PathBuf::from("desktop.html")].into());
    assert!(Arc::ptr_eq(&bottom.html, &top.html));
    assert_eq!(top.html(), html);

    for (serial, selected, expected, excluded) in [
        (
            1,
            bottom,
            "body.theme > #status:only-child > #label",
            "#time",
        ),
        (2, top, "body.theme > #bar:only-child > #time", "#label"),
    ] {
        let document = shell
            .snapshot()
            .instantiate_document(
                selected.prepared_document().unwrap(),
                serial,
                structural_document_config("htm-package://candidate/desktop.html"),
            )
            .unwrap()
            .document;
        assert!(
            document.query_selector(expected).unwrap().is_some(),
            "{expected}"
        );
        assert!(
            document.query_selector(excluded).unwrap().is_none(),
            "{excluded}"
        );
        assert!(
            document
                .query_selector("html[lang=en] > head > style + style")
                .unwrap()
                .is_some()
        );
    }
}

#[test]
fn standalone_panels_reject_ambiguous_edges_and_duplicate_ids_with_both_locations() {
    let first = panel("", "<span id=common>label</span>");
    for (second, detail) in [
        (footer("").replace("bottom", "top"), "top edge"),
        (
            footer("").replace(r#" data-htm-edge="bottom""#, ""),
            "top edge",
        ),
        (footer("").replace("status", "bar"), "unique id"),
    ] {
        let error = read(&format!("\n  {first}\n    {second}"))
            .unwrap_err()
            .html_diagnostic();
        assert!(
            error.contains("desktop.html: 3:5:") && error.contains("2:3") && error.contains(detail),
            "{error}"
        );
    }
    let error = read(&format!("{first}{}", footer("<span id=common></span>"))).unwrap_err();
    assert!(error.html_diagnostic().contains("unique id"));
    let error = read(&format!(
        "{}{}",
        footer(""),
        panel("data-htm-edge=bottom", "")
    ))
    .unwrap_err();
    assert!(error.html_diagnostic().contains("bottom edge"));
    let error = read(&format!(
        "{first}{}<div id=extra data-htm-surface=panel></div>",
        footer("")
    ))
    .unwrap_err();
    assert!(error.html_diagnostic().contains("at most 2 panels"));
}

#[test]
fn standalone_output_names_are_exact_decoded_strings_not_patterns_or_keywords() {
    let max = format!("{}a", "é".repeat(127));
    for name in ["DP-4", "all", "*", "1", "Dock α", &max] {
        let shell = read(&panel(&format!("data-htm-output='{name}'"), CLOCK)).unwrap();
        assert_eq!(
            shell.surface("bar").unwrap().outputs(),
            OutputScope::Named(name.into())
        );
    }
    let shell = read(&panel("data-htm-output='DP&#45;4'", CLOCK)).unwrap();
    assert_eq!(
        shell.surface("bar").unwrap().outputs(),
        OutputScope::Named("DP-4".into())
    );
}

#[test]
fn standalone_invalid_output_names_report_the_panel_location() {
    for name in [
        "",
        " DP-4",
        "DP-4 ",
        "\u{2003}DP-4",
        "D\tP",
        "DP&#10;4",
        "DP\u{7f}4",
        "DP\u{9f}4",
        &"é".repeat(128),
    ] {
        let html = panel(&format!("data-htm-output='{name}'"), "");
        let error = read(&format!("\n  {html}")).unwrap_err().html_diagnostic();
        assert!(
            error.contains("desktop.html: 2:3: data-htm-output"),
            "{error}"
        );
        assert!(error.contains("omit it"), "{error}");
    }
    for html in [
        panel("data-htm-output", ""),
        panel("data-htm-output=a DATA-HTM-OUTPUT=b", ""),
        panel("", "<span data-htm-output=a></span>"),
        panel("", &CLOCK.replace("<time ", "<time data-htm-output=a ")),
    ] {
        assert!(read(&html).is_err(), "{html}");
    }
}

#[test]
fn standalone_edge_conflicts_depend_on_scope_not_connected_outputs() {
    let upper = "data-htm-output=DP-4";
    let lower = "data-htm-output=dp-4";
    let pair = |a, b| {
        format!(
            "\n  {}\n    {}",
            panel(a, ""),
            panel(b, "").replace("id=\"bar\"", "id=\"other\"")
        )
    };
    for (a, b) in [("", upper), (upper, ""), (upper, upper)] {
        let error = read(&pair(a, b)).unwrap_err().html_diagnostic();
        for detail in [
            "desktop.html: 3:5:",
            "#other",
            "#bar at 2:3",
            "top edge",
            "data-htm-output",
        ] {
            assert!(error.contains(detail), "{error}");
        }
    }
    let disjoint = pair(upper, lower);
    let shell = read(&disjoint).unwrap();
    for (id, name) in [("bar", "DP-4"), ("other", "dp-4")] {
        let surface = shell.surface(id).unwrap();
        assert_eq!(surface.outputs(), OutputScope::Named(name.into()));
        assert_eq!(surface.panel().unwrap().edge, PanelEdge::Top);
    }
    let third = "<div id=extra data-htm-surface=panel data-htm-output=third></div>";
    let error = read(&format!("{disjoint}{third}")).unwrap_err();
    assert!(error.html_diagnostic().contains("at most 2 panels"));
    read(&pair(upper, "data-htm-output=DP-4 data-htm-edge=bottom")).unwrap();
}

#[test]
fn standalone_output_target_does_not_bypass_clock_preflight_or_extend_json() {
    let inactive = panel(
        "data-htm-output=Absent",
        &format!("\n  {}", CLOCK.replace("%H:%M", "%")),
    );
    let error = read(&format!("{}\n{inactive}", footer("ok")))
        .unwrap_err()
        .html_diagnostic();
    assert!(
        error.contains("desktop.html:3:3") && error.contains("data-htm-format"),
        "{error}"
    );

    let fixture = Fixture::new();
    for json in [v1("original"), v2_shell("org.example.shell", None, "[]")] {
        fixture.write_root(&json);
        ValidatedManifest::load(fixture.manifest()).unwrap();
        fixture.write_root(&json.replacen("\"all\"", "\"DP-4\"", 1));
        let error = ValidatedManifest::load(fixture.manifest()).unwrap_err();
        assert_eq!(error.kind(), PackageErrorKind::MalformedJson);
    }
}

#[test]
fn standalone_reload_matches_targets_by_panel_id_and_requires_restart_to_retarget() {
    let fixture = Fixture::new();
    let file = fixture.root.join("desktop.html");
    let targeted = panel("data-htm-output=DP-4", CLOCK);
    let other = footer("ok");
    fs::write(&file, format!("{targeted}{other}")).unwrap();
    let initial = ValidatedManifest::load_html(&file).unwrap();
    for attrs in ["", "data-htm-output=dp-4", "data-htm-output=DP-1"] {
        fs::write(&file, format!("{other}{}", panel(attrs, CLOCK))).unwrap();
        let error = initial.prepare_replacement().unwrap_err();
        assert_eq!(error.kind(), PackageErrorKind::RootTopologyFailure);
        let diagnostic = error.html_diagnostic();
        for detail in ["restart", "#bar", "data-htm-output"] {
            assert!(diagnostic.contains(detail), "{diagnostic}");
        }
        assert_eq!(initial.snapshot().generation().get(), 1);
    }
    fs::write(&file, format!("{other}{targeted}")).unwrap();
    let next = initial.prepare_replacement().unwrap();
    assert_eq!(next.snapshot().generation().get(), 2);
    assert_eq!(
        next.surface("bar").unwrap().outputs(),
        OutputScope::Named("DP-4".into())
    );
}

#[test]
fn standalone_panels_must_remain_direct_siblings_in_the_recovered_tree() {
    let top = panel("", "");
    let bottom = footer("");
    for html in [
        panel("", &bottom),
        format!("{top}<div>{bottom}</div>"),
        format!("{top}stray text{bottom}"),
        format!("{top}<p>{bottom}</p>"),
        format!("{top}<table>{bottom}</table>"),
        format!("{top}{}<div>other</div>", footer("")),
        format!("{top}{}", footer("<b id=ink><p>nested</b>text</p>")),
    ] {
        assert!(read(&html).is_err(), "{html}");
    }
}

#[test]
fn standalone_shared_head_counts_against_the_aggregate_projection_limit() {
    // Each projection contains document, html, head, body, the panel and
    // shared head comments. A single new text node affects only the footer.
    let limit = crate::MAX_COMPONENT_EXPANDED_NODES;
    let common = "<!---->".repeat(limit / 2 - 5);
    let document = |text: &str| {
        format!(
            "<head>{common}</head><body>{}{}</body>",
            panel("", ""),
            footer(text)
        )
    };
    let shell = read(&document("")).unwrap();
    assert_eq!(
        shell
            .manifest()
            .surfaces
            .iter()
            .map(|s| s.prepared_document().unwrap().stats().expanded_nodes)
            .sum::<usize>(),
        limit,
    );
    let error = read(&document("x")).unwrap_err();
    assert_eq!(error.kind(), PackageErrorKind::ComponentExpandedNodeLimit);
    assert!(error.html_diagnostic().contains("in total"));
}

#[test]
fn standalone_clock_budget_and_error_positions_are_file_wide() {
    let clocks = (0..crate::MAX_CLOCK_DECLARATIONS_PER_DOCUMENT)
        .map(|index| CLOCK.replace("id=\"time\"", &format!("id=\"clock-{index}\"")))
        .collect::<Vec<_>>();
    let split = clocks.len() / 2;
    let top = panel("", &clocks[..split].concat());
    let bottom = clocks[split..].concat();
    read(&format!("{top}{}", footer(&bottom))).unwrap();
    let error = read(&format!("{top}{}", footer(&format!("{bottom}{CLOCK}")))).unwrap_err();
    assert!(error.html_diagnostic().contains("at most 64 clocks"));
    let bad = CLOCK.replace("%H:%M", "%");
    let error = read(&format!("{top}\n{}", footer(&format!("\n  {bad}")))).unwrap_err();
    assert!(
        error.html_diagnostic().contains("desktop.html:3:3"),
        "{error}"
    );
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
        "<img src='https://example.invalid/x.png'>",
        "<div style='background:url(test.png)'></div>",
    ] {
        assert!(read(&panel("", content)).is_err(), "{content}");
    }
    for head in [
        "<link rel=preload href='local.css'>",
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
        panel("data-htm-output=DP-4", CLOCK),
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
