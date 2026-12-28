use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn offline_manifest() -> Command {
    let mut command = offline_command();
    command.arg("manifest");
    command
}

fn offline_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_htmshell-live"));
    // A regression into host startup must never connect to the user's desktop.
    command
        .env_remove("WAYLAND_SOCKET")
        .env_remove("WAYLAND_DISPLAY")
        .env("XDG_RUNTIME_DIR", "/dev/null")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/dev/null")
        .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/dev/null")
        .env("PIPEWIRE_RUNTIME_DIR", "/dev/null")
        .env_remove("PIPEWIRE_REMOTE");
    command
}

#[test]
fn standalone_files_validate_in_isolation_under_arbitrary_names() {
    let fixture = fixture();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/single-file");
    for (file, thickness) in [("clock.html", 40), ("polished-clock.html", 52)] {
        fs::copy(examples.join(file), fixture.0.join("My desktop.HTML")).unwrap();
        let output = offline_command()
            .current_dir(&fixture.0)
            .args(["My desktop.HTML", "--validate-live"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!(
                "html_result=valid\nsurface_templates=1\nsurface=bar kind=Panel edge=Top thickness={thickness} reserve_space=true input=passive\n"
            )
        );
    }
}

#[test]
fn standalone_output_validation_reports_the_selector_without_a_compositor() {
    let fixture = fixture();
    fs::write(
        fixture.0.join("desktop.html"),
        r#"<header id="bar" data-htm-surface="panel"></header>
           <footer id="status" data-htm-surface="panel" data-htm-edge="bottom"
                   data-htm-output="Studio 2"></footer>"#,
    )
    .unwrap();
    let output = offline_command()
        .current_dir(&fixture.0)
        .args(["desktop.html", "--validate-live"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("surface_templates=2"));
    let targets: Vec<_> = report
        .lines()
        .filter(|line| line.contains(" output="))
        .collect();
    assert_eq!(targets.len(), 1);
    assert!(targets[0].starts_with("surface=status "));
    assert!(targets[0].ends_with(r#"output="Studio 2""#));
}

#[test]
fn standalone_errors_precede_desktop_startup_and_never_fall_back_to_a_package() {
    let fixture = fixture();
    fs::write(fixture.0.join("shell.json"), "not a manifest").unwrap();
    fs::write(fixture.0.join("index.html"), "not a panel").unwrap();
    let check = |args: &[&str], expected| {
        let output = offline_command()
            .current_dir(&fixture.0)
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(expected), "{args:?}: {stderr}");
        assert!(!stderr.contains("shell.json"), "{stderr}");
        assert!(!stderr.contains("local.standalone"), "{stderr}");
        assert!(!stderr.contains("package load error"), "{stderr}");
    };
    check(&["desktop.html"], "desktop.html");
    fs::write(
        fixture.0.join("desktop.html"),
        "<header id=bar data-htm-surface=panel>\n<button>Update</button></header>",
    )
    .unwrap();
    for flags in [vec![], vec!["--validate-live"], vec!["--watch"]] {
        check(&[vec!["desktop.html"], flags].concat(), "click-through");
    }
    fs::write(
        fixture.0.join("desktop.html"),
        "<header id=bar data-htm-surface=panel>\n  <time id=t data-htm-element=clock-text data-htm-format='%'></time></header>",
    )
    .unwrap();
    check(
        &["desktop.html", "--validate-live"],
        "desktop.html:2:3 element `#t`: invalid `data-htm-format`",
    );
    check(
        &["desktop.html", "--watch", "--validate-live"],
        "only option",
    );
    fs::write(
        fixture.0.join("desktop.html"),
        "<header id=bar data-htm-surface=panel></header>",
    )
    .unwrap();
    check(&["desktop.html", "--exit-after-actions", "1"], "passive");
    check(
        &["desktop.html", "--exit-after-battery-updates", "1"],
        "battery",
    );
    check(&["desktop.html", "--validate-only"], "use --validate-live");
    fs::create_dir(fixture.0.join("folder.html")).unwrap();
    check(&["folder.html", "--validate-live"], "unknown argument");
}

#[test]
fn standalone_stylesheets_follow_the_entry_not_the_working_directory() {
    let fixture = fixture();
    let entry = fixture.0.join("nested");
    fs::create_dir(&entry).unwrap();
    fs::write(fixture.0.join("theme.css"), "body { color: red }").unwrap();
    fs::write(
        entry.join("desktop.html"),
        concat!(
            "<!doctype html>\n<head>\n  <link rel=stylesheet href=theme.css>",
            "<link rel=stylesheet href=./theme.css></head>",
            "<header id=bar data-htm-surface=panel>Clock</header>"
        ),
    )
    .unwrap();
    let validate = || {
        offline_command()
            .current_dir(&fixture.0)
            .args(["nested/desktop.html", "--validate-live"])
            .output()
            .unwrap()
    };
    let missing = validate();
    assert!(!missing.status.success());
    let error = String::from_utf8(missing.stderr).unwrap();
    assert!(
        error.contains("desktop.html: 3:3: theme.css: stylesheet not found"),
        "{error}"
    );
    fs::write(
        entry.join("theme.css"),
        "body {\n color: red;\n background: url(icon.png) }",
    )
    .unwrap();
    let invalid = validate();
    assert!(!invalid.status.success());
    let diagnostic = String::from_utf8(invalid.stderr).unwrap();
    assert!(
        diagnostic.contains("theme.css:3:") && diagnostic.contains("URL"),
        "{diagnostic}"
    );
    fs::write(entry.join("theme.css"), "body { color: green }").unwrap();
    let ok = validate();
    assert!(ok.status.success(), "{ok:?}");
    let report = String::from_utf8(ok.stdout).unwrap();
    assert_eq!(
        report
            .lines()
            .filter(|l| l.starts_with("stylesheet="))
            .collect::<Vec<_>>(),
        ["stylesheet=theme.css"]
    );
}

#[test]
fn standalone_library_validation_reports_only_direct_aliases_and_matches_identity() {
    let fixture = fixture();
    let entry = fixture.0.join("desk");
    let library = entry.join("widgets");
    let dependency = library.join("icons");
    fs::create_dir_all(&dependency).unwrap();
    fs::write(entry.join("shell.json"), "not an entry manifest").unwrap();
    fs::write(
        entry.join("desktop.html"),
        r#"<!doctype html><head>
          <link rel="htm-library" href="widgets" data-htm-alias="ui" data-htm-package="test.widgets">
        </head><header id="bar" data-htm-surface="panel">
          <htm-use component="ui.time-chip"></htm-use>
        </header>"#,
    )
    .unwrap();
    let validate = || {
        offline_command()
            .current_dir(&fixture.0)
            .args(["desk/desktop.html", "--validate-live"])
            .output()
            .unwrap()
    };
    let missing = validate();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("widgets"));
    let manifest = r#"{"version":2,"package":{"kind":"library","id":"test.widgets"},
        "dependencies":[{"alias":"icons","id":"test.icons","path":"icons"}],
        "components":[{"name":"time-chip","source":"chip.html"}]}"#;
    fs::write(
        library.join("shell.json"),
        manifest.replace("test.widgets", "test.other"),
    )
    .unwrap();
    let wrong = validate();
    assert!(!wrong.status.success());
    let diagnostic = String::from_utf8_lossy(&wrong.stderr);
    assert!(
        diagnostic.contains("test.widgets") && diagnostic.contains("test.other"),
        "{diagnostic}"
    );
    fs::write(library.join("shell.json"), manifest).unwrap();
    fs::write(
        library.join("chip.html"),
        r#"<template data-htm-component="time-chip"><strong>Ready</strong></template>"#,
    )
    .unwrap();
    fs::write(
        dependency.join("shell.json"),
        r#"{"version":2,"package":{"kind":"library","id":"test.icons"}}"#,
    )
    .unwrap();
    let valid = validate();
    assert!(valid.status.success(), "{valid:?}");
    assert_eq!(
        String::from_utf8_lossy(&valid.stdout)
            .lines()
            .filter(|l| l.starts_with("library="))
            .collect::<Vec<_>>(),
        ["library=ui package=test.widgets"]
    );
}

#[test]
fn standalone_images_are_required_relative_to_the_entry_and_reported_once() {
    let fixture = fixture();
    let folder = fixture.0.join("shell");
    std::fs::create_dir(&folder).unwrap();
    fs::write(
        folder.join("clock.html"),
        concat!(
            "<!doctype html>\n<header id=bar data-htm-surface=panel>\n",
            "  <img src=icon.png alt=Logo><img src=./icon.png alt=''></header>"
        ),
    )
    .unwrap();
    let mark = include_bytes!("../../../examples/images/assets/mark.png");
    fs::write(fixture.0.join("icon.png"), mark).unwrap();
    let validate = || {
        offline_command()
            .current_dir(&fixture.0)
            .args(["shell/clock.html", "--validate-live"])
            .output()
            .unwrap()
    };
    let missing = validate();
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr)
            .contains("clock.html: 3:3: icon.png: image not found")
    );
    fs::write(folder.join("icon.png"), &mark[..36]).unwrap();
    let broken = validate();
    assert!(!broken.status.success());
    assert!(
        String::from_utf8_lossy(&broken.stderr).contains("icon.png: raster could not be decoded")
    );
    fs::write(folder.join("icon.png"), mark).unwrap();
    let valid = validate();
    assert!(valid.status.success());
    assert_eq!(
        String::from_utf8_lossy(&valid.stdout)
            .lines()
            .filter(|s| s.starts_with("image="))
            .collect::<Vec<_>>(),
        ["image=icon.png"]
    );
}

#[test]
fn standalone_service_buttons_report_input_without_an_overlay_or_running_provider() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for file in [
        "power-actions/minimal.html",
        "power-actions/reusable.html",
        "power-actions/imported.html",
        "audio-actions/minimal.html",
    ] {
        let output = offline_command()
            .current_dir(&examples)
            .args([file, "--validate-live"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{file}: {output:?}");
        let report = String::from_utf8(output.stdout).unwrap();
        assert!(report.ends_with(" input=buttons\n"), "{file}: {report}");
    }
}

#[test]
fn standalone_overlay_reports_named_route_and_keyboard_without_a_seat() {
    let fixture = fixture();
    let example =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/single-file/details.html");
    fs::copy(example, fixture.0.join("desk.html")).unwrap();
    let output = offline_command()
        .current_dir(&fixture.0)
        .args(["desk.html", "--validate-live"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("surface_templates=2"));
    assert!(report.contains("input=buttons target=details"));
    assert!(report.contains("surface=details kind=Overlay input=card keyboard=on-demand"));
}

#[test]
fn validate_only_accepts_a_bare_manifest_name_from_its_own_directory() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/static-panel");
    let validate = |name| {
        offline_manifest()
            .current_dir(&example)
            .args([name, "--validate-only"])
            .output()
            .unwrap()
    };
    let bare = validate("shell.json");
    let relative = validate("./shell.json");
    assert!(
        bare.status.success(),
        "{}",
        String::from_utf8_lossy(&bare.stderr)
    );
    assert!(relative.status.success());
    assert_eq!(bare.stdout, relative.stdout);
    let report = String::from_utf8(bare.stdout).unwrap();
    assert!(report.starts_with("manifest_result=valid\nmanifest_id=static-panel-demo\n"));
    assert!(report.contains("\n{"));
}

#[test]
fn validate_live_checks_all_example_shells_without_a_desktop_or_services() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut shells: Vec<_> = fs::read_dir(examples)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|dir| dir.join("shell.json").is_file())
        .collect();
    shells.sort();
    assert!(shells.iter().any(|dir| dir.ends_with("package-graph")));
    for dir in shells {
        let output = offline_manifest()
            .current_dir(&dir)
            .args(["shell.json", "--validate-live"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}: {}",
            dir.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        let report = String::from_utf8(output.stdout).unwrap();
        for line in [
            "manifest_result=valid",
            "manifest_validation=live",
            "manifest_parse_count=1",
            "surface_templates=2",
        ] {
            assert!(
                report.lines().any(|s| s == line),
                "{}: {report}",
                dir.display()
            );
        }
        assert_eq!(report.matches("surface=").count(), 2);
        assert!(!report.contains("manifest_live_result="));
        assert!(!report.contains("\n{"));
    }
}

#[test]
fn watch_rejects_duplicate_and_validation_flags_before_loading_a_package() {
    let conflict = "--watch cannot be combined with --validate-only";
    for (flags, expected) in [
        (["--watch", "--watch"], "--watch may only be specified once"),
        (["--watch", "--validate-only"], conflict),
        (["--validate-only", "--watch"], conflict),
    ] {
        let output = offline_manifest()
            .arg("Cargo.toml")
            .args(flags)
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success());
        assert!(error.contains(expected), "{flags:?}: {error}");
    }
}

#[test]
fn validate_live_requires_a_manifest_path() {
    let output = offline_manifest().arg("--validate-live").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires a path to shell.json"));
}

#[test]
fn validate_live_is_a_standalone_check_in_either_argument_order() {
    for other in [
        &["--validate-only"][..],
        &["--validate-live"],
        &["--watch"],
        &["--exit-after-initial-frames"],
        &["--exit-after-output-events", "1"],
        &["--exit-after-actions", "1"],
        &["--exit-after-scale-changes", "1"],
        &["--exit-after-clock-updates", "1"],
        &["--exit-after-battery-updates", "1"],
    ] {
        let check = &["--validate-live"][..];
        for flags in [[check, other].concat(), [other, check].concat()] {
            let output = offline_manifest()
                .arg("does-not-exist.json")
                .args(&flags)
                .output()
                .unwrap();
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(!output.status.success());
            assert!(output.stdout.is_empty());
            assert!(
                error.contains("--validate-live must be the only option"),
                "{flags:?}: {error}"
            );
        }
    }
}

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> Fixture {
    (0..1000)
        .find_map(|ordinal| {
            let path = std::env::temp_dir().join(format!(
                "htmshell-live-preflight-{}-{ordinal}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => Some(Fixture(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(error) => panic!("create test package: {error}"),
            }
        })
        .expect("unique test package directory")
}

#[test]
fn live_manifest_rejects_missing_overlay_status_before_wayland_but_validate_only_accepts_it() {
    let fixture = fixture();
    fs::write(
        fixture.0.join("shell.json"),
        r#"{"version":1,"id":"live-preflight","surfaces":[
            {"id":"panel","kind":"panel","document":"panel.html","outputs":"all",
             "edge":"top","thickness":40,"reserveSpace":true},
            {"id":"overlay","kind":"overlay","document":"overlay.html","outputs":"all",
             "initiallyOpen":false}
        ]}"#,
    )
    .unwrap();
    fs::write(
        fixture.0.join("panel.html"),
        r#"<main id="panel-root">
            <button id="overlay-toggle" data-htm-element="action-button" data-htm-action="overlay.toggle">Details</button>
        </main>"#,
    )
    .unwrap();
    fs::write(
        fixture.0.join("overlay.html"),
        r#"<main id="overlay-card">
            <button id="overlay-close" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
            <button id="overlay-action" data-htm-element="action-button" data-htm-action="overlay.activate">Update</button>
        </main>"#,
    )
    .unwrap();

    let run = |flag: &str| {
        offline_manifest()
            .current_dir(&fixture.0)
            .args(["shell.json", flag])
            .output()
            .unwrap()
    };
    let package = run("--validate-only");
    assert!(
        package.status.success(),
        "{}",
        String::from_utf8_lossy(&package.stderr)
    );
    assert!(String::from_utf8_lossy(&package.stdout).contains("manifest_result=valid"));

    for flag in ["--exit-after-initial-frames", "--watch", "--validate-live"] {
        let live = run(flag);
        let error = String::from_utf8_lossy(&live.stderr);
        assert!(!live.status.success());
        assert!(live.stdout.is_empty());
        assert!(error.contains("overlay.html"), "{flag}: {error}");
        assert!(error.contains("overlay-status"), "{flag}: {error}");
    }
}

#[test]
fn live_validation_requires_a_panel_button_not_just_an_action_alias() {
    let fixture = fixture();
    fs::write(
        fixture.0.join("shell.json"),
        r#"{"version":2,"package":{"id":"org.example.preflight","kind":"shell"},"dependencies":[],
          "surfaces":[
            {"id":"panel","kind":"panel","document":"bar.html","outputs":"all",
             "edge":"top","thickness":40,"reserveSpace":true,
             "actionReferences":[{"name":"details","source":"overlay.toggle"}]},
            {"id":"overlay","kind":"overlay","document":"overlay.html","outputs":"all",
             "initiallyOpen":false}
        ]}"#,
    )
    .unwrap();
    fs::write(
        fixture.0.join("bar.html"),
        r#"<main id="panel-root"><p id="panel-status">Ready</p></main>"#,
    )
    .unwrap();
    fs::write(
        fixture.0.join("overlay.html"),
        r#"<main id="overlay-card">
            <p id="overlay-status">Closed</p>
            <button id="overlay-close">Close</button>
            <button id="overlay-action">Update</button>
        </main>"#,
    )
    .unwrap();

    let run = |flag| {
        offline_manifest()
            .current_dir(&fixture.0)
            .args(["./shell.json", flag])
            .output()
            .unwrap()
    };
    let package = run("--validate-only");
    assert!(
        package.status.success(),
        "{}",
        String::from_utf8_lossy(&package.stderr)
    );
    let live = run("--validate-live");
    assert!(!live.status.success());
    assert!(live.stdout.is_empty());
    let error = String::from_utf8_lossy(&live.stderr);
    assert!(
        error.contains("bar.html") && error.contains("overlay-toggle"),
        "{error}"
    );
}
