use htm_runtime::{PackageErrorKind, PackageSnapshotLoader};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "htmshell-color-nesting-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("color.html"),
            r#"<template data-htm-component="color-card"><p>color</p></template>"#,
        )
        .unwrap();
        for document in ["index.html", "panel.html", "overlay.html"] {
            fs::write(root.join(document), r#"<!doctype html><html><body><htm-use component="color-card"></htm-use></body></html>"#).unwrap();
        }
        let fixture = Self(root);
        fixture.write_default("red");
        fixture
    }

    fn write_default(&self, color: &str) {
        let manifest = serde_json::json!({
            "version": 2,
            "package": {"id":"org.example.color-nesting","kind":"shell","version":"1.0.0"},
            "dependencies": [],
            "components": [{"name":"color-card","source":"color.html","inputs":[
                {"name":"accent","type":"color","default":color}
            ]}],
            "surfaces": [
                {"id":"panel","kind":"panel","document":"panel.html","outputs":"all","edge":"top","thickness":52,"reserveSpace":true},
                {"id":"overlay","kind":"overlay","document":"overlay.html","outputs":"all","initiallyOpen":false}
            ]
        });
        let bytes = serde_json::to_vec(&manifest).unwrap();
        assert!(
            bytes.len() < 256 * 1024,
            "probe must fit the manifest byte limit"
        );
        fs::write(self.0.join("shell.json"), bytes).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn nested_color(depth: usize) -> String {
    format!(
        "{}red{}",
        "color-mix(in srgb, ".repeat(depth),
        ", blue)".repeat(depth)
    )
}

#[test]
fn over_nested_color_defaults_and_literals_preserve_last_known_good() {
    let fixture = Fixture::new();
    let mut loader = PackageSnapshotLoader::new();
    let first = loader.load_headless(&fixture.0).unwrap();
    for depth in [65, 512] {
        fixture.write_default(&nested_color(depth));
        let error = loader.build_headless_candidate(&fixture.0).unwrap_err();
        assert_eq!(error.kind(), PackageErrorKind::InvalidComponentInputDefault);
        assert!(error.to_string().contains("nesting exceeds 64"));
        assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
        assert_eq!(loader.current().unwrap().generation(), first.generation());

        fixture.write_default("red");
        fs::write(
            fixture.0.join("index.html"),
            format!(
                r#"<htm-use component="color-card" input-accent="{}"></htm-use>"#,
                nested_color(depth),
            ),
        )
        .unwrap();
        let error = loader.build_headless_candidate(&fixture.0).unwrap_err();
        assert_eq!(error.kind(), PackageErrorKind::InvalidComponentInputLiteral);
        assert!(error.to_string().contains("nesting exceeds 64"));
        assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
        assert_eq!(loader.current().unwrap().generation(), first.generation());
        fs::write(
            fixture.0.join("index.html"),
            r#"<htm-use component="color-card"></htm-use>"#,
        )
        .unwrap();
    }
    let replacement = loader.load_headless(&fixture.0).unwrap();
    assert_ne!(replacement.generation(), first.generation());
}

#[test]
fn deep_color_default_rejects_in_a_bounded_subprocess_without_aborting() {
    const CHILD_MARKER: &str = "HTMSHELL_COLOR_NESTING_SUBPROCESS";
    if std::env::var_os(CHILD_MARKER).is_some() {
        let fixture = Fixture::new();
        let mut loader = PackageSnapshotLoader::new();
        let first = loader.load_headless(&fixture.0).unwrap();
        // At the exact structural bound semantic validation still owns the
        // rejection: color-mix is not an accepted context-free literal.
        fixture.write_default(&nested_color(64));
        let error = loader.build_headless_candidate(&fixture.0).unwrap_err();
        assert_eq!(error.kind(), PackageErrorKind::InvalidComponentInputDefault);
        assert!(!error.to_string().contains("nesting exceeds"));
        for depth in [65, 8_192] {
            fixture.write_default(&nested_color(depth));
            let error = loader.build_headless_candidate(&fixture.0).unwrap_err();
            assert_eq!(error.kind(), PackageErrorKind::InvalidComponentInputDefault);
            assert!(error.to_string().contains("nesting exceeds 64"));
            assert!(Arc::ptr_eq(loader.current().unwrap(), &first));
            assert_eq!(loader.current().unwrap().generation(), first.generation());
        }
        return;
    }

    // Linux is the native target. Keep the historical abort probe bounded even
    // if a future regression removes the preflight: no core dump, 2 GiB address
    // space, 8 MiB stack, and a ten-second watchdog.
    let output = Command::new("bash")
        .args(["-c", r#"ulimit -c 0; ulimit -v 2097152; ulimit -s 8192; exec timeout 10s "$1" --exact deep_color_default_rejects_in_a_bounded_subprocess_without_aborting --nocapture"#, "--"])
        .arg(std::env::current_exe().unwrap())
        .env(CHILD_MARKER, "1")
        .env("RUST_MIN_STACK", "8388608")
        .output()
        .expect("bounded color-parser child must start");
    assert!(
        output.status.success(),
        "child exited {:?}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
