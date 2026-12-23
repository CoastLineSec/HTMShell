use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn validate_only_accepts_a_bare_manifest_name_from_its_own_directory() {
    let example =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/static-panel");
    let validate = |name| {
        Command::new(env!("CARGO_BIN_EXE_htmshell-live"))
            .current_dir(&example)
            .args(["manifest", name, "--validate-only"])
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
}

#[test]
fn watch_rejects_duplicate_and_validation_flags_before_loading_a_package() {
    let conflict = "--watch cannot be combined with --validate-only";
    for (flags, expected) in [
        (["--watch", "--watch"], "--watch may only be specified once"),
        (["--watch", "--validate-only"], conflict),
        (["--validate-only", "--watch"], conflict),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_htmshell-live"))
            .args(["manifest", "Cargo.toml"])
            .args(flags)
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success());
        assert!(error.contains(expected), "{flags:?}: {error}");
    }
}

#[test]
fn live_manifest_rejects_missing_overlay_status_before_wayland_but_validate_only_accepts_it() {
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    let fixture = (0..1000)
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
        .expect("unique test package directory");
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

    // Even if preflight regresses, no child can reach the desktop.
    let run = |flag: &str| {
        Command::new(env!("CARGO_BIN_EXE_htmshell-live"))
            .current_dir(&fixture.0)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("WAYLAND_DISPLAY")
            .env("XDG_RUNTIME_DIR", &fixture.0)
            .args(["manifest", "shell.json", flag])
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

    for flag in ["--exit-after-initial-frames", "--watch"] {
        let live = run(flag);
        let error = String::from_utf8_lossy(&live.stderr);
        assert!(!live.status.success());
        assert!(error.contains("overlay.html"), "{flag}: {error}");
        assert!(error.contains("overlay-status"), "{flag}: {error}");
    }
}
