use htm_runtime::{
    MAX_ACTION_REFERENCE_VALUES_PER_PREPARED_ROOT, PackageErrorKind, PackageSnapshotLoader,
};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir();
        for _ in 0..100 {
            let path = parent.join(format!(
                "htmshell-action-limits-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create fixture: {error}"),
            }
        }
        panic!("could not create unique fixture");
    }
    fn write(&self, path: &str, data: impl AsRef<[u8]>) {
        std::fs::write(self.0.join(path), data).unwrap();
    }
    fn package(&self, components: serde_json::Value, definitions: &str, body: &str) {
        self.write("shell.json", serde_json::to_vec(&json!({
            "version":2,"package":{"id":"org.example.action-limits","kind":"shell"},
            "components":components,
            "surfaces":[
                {"id":"panel","kind":"panel","document":"panel.html","outputs":"all","edge":"top","thickness":52,"reserveSpace":true,
                 "actionReferences":[{"name":"open-details","source":"overlay.toggle"}]},
                {"id":"overlay","kind":"overlay","document":"overlay.html","outputs":"all","initiallyOpen":false}
            ]
        })).unwrap());
        self.write("definitions.html", definitions);
        self.write(
            "panel.html",
            format!(
                "<!doctype html><html><body><main id=\"panel-root\">{body}</main></body></html>"
            ),
        );
        self.write(
            "overlay.html",
            "<!doctype html><html><body><main id=\"overlay-card\"></main></body></html>",
        );
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn input(name: &str) -> serde_json::Value {
    json!({"name":name,"type":"action-reference","required":true})
}

#[test]
fn concrete_action_value_limit_accepts_16384_and_rejects_one_over_atomically() {
    let fixture = Fixture::new();
    let exports = json!([
        {"name":"four-values","source":"definitions.html","inputs":[input("one"),input("two"),input("three"),input("four")]},
        {"name":"five-values","source":"definitions.html","inputs":[input("one"),input("two"),input("three"),input("four"),input("five")]}
    ]);
    let definitions = "<template data-htm-component=\"four-values\"><span></span></template><template data-htm-component=\"five-values\"><span></span></template>";
    let invocation = "<htm-use component=\"four-values\" input-one=\"action:open-details\" input-two=\"action:open-details\" input-three=\"action:open-details\" input-four=\"action:open-details\"></htm-use>";
    let mut body = invocation.repeat(4096);
    fixture.package(exports.clone(), definitions, &body);
    let mut loader = PackageSnapshotLoader::new();
    let snapshot = loader.load_manifest(fixture.0.join("shell.json")).unwrap();
    let panel = snapshot
        .root_manifest()
        .unwrap()
        .surfaces
        .iter()
        .find(|surface| surface.id() == "panel")
        .unwrap();
    assert_eq!(
        panel
            .prepared_document()
            .unwrap()
            .stats()
            .action_reference_values,
        MAX_ACTION_REFERENCE_VALUES_PER_PREPARED_ROOT
    );
    assert_eq!(
        panel
            .prepared_document()
            .unwrap()
            .stats()
            .action_event_bindings,
        0
    );
    body.truncate(body.len() - invocation.len());
    body.push_str("<htm-use component=\"five-values\" input-one=\"action:open-details\" input-two=\"action:open-details\" input-three=\"action:open-details\" input-four=\"action:open-details\" input-five=\"action:open-details\"></htm-use>");
    fixture.package(exports, definitions, &body);
    assert_eq!(
        loader
            .load_manifest(fixture.0.join("shell.json"))
            .unwrap_err()
            .kind(),
        PackageErrorKind::ComponentActionReferenceValueLimit
    );
    assert!(std::sync::Arc::ptr_eq(loader.current().unwrap(), &snapshot));
}

#[test]
fn action_forwarding_preserves_the_existing_32_component_depth_boundary() {
    for depth in [32, 33] {
        let fixture = Fixture::new();
        let mut definitions = String::new();
        let mut exports = Vec::new();
        for level in 0..depth {
            let name = format!("forward-{level}");
            exports
                .push(json!({"name":name,"source":"definitions.html","inputs":[input("invoke")]}));
            let child = if level + 1 == depth {
                "<button data-htm-element=\"action-button\" data-htm-action=\"input:invoke\">Open</button>".to_owned()
            } else {
                format!(
                    "<htm-use component=\"forward-{}\" input-invoke=\"input:invoke\"></htm-use>",
                    level + 1
                )
            };
            definitions.push_str(&format!(
                "<template data-htm-component=\"{name}\">{child}</template>"
            ));
        }
        fixture.package(
            json!(exports),
            &definitions,
            "<htm-use component=\"forward-0\" input-invoke=\"action:open-details\"></htm-use>",
        );
        let result = PackageSnapshotLoader::new().load_manifest(fixture.0.join("shell.json"));
        if depth == 32 {
            let snapshot = result.unwrap();
            let panel = snapshot
                .root_manifest()
                .unwrap()
                .surfaces
                .iter()
                .find(|s| s.id() == "panel")
                .unwrap();
            assert_eq!(
                panel
                    .prepared_document()
                    .unwrap()
                    .stats()
                    .action_reference_values,
                32
            );
            assert_eq!(
                panel
                    .prepared_document()
                    .unwrap()
                    .stats()
                    .action_event_bindings,
                1
            );
        } else {
            assert_eq!(
                result.unwrap_err().kind(),
                PackageErrorKind::ComponentNestingLimit
            );
        }
    }
}
