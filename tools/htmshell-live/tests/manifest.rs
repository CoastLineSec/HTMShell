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
