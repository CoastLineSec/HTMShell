use htm_runtime::{LiveAction, LiveDocument, LiveDocumentKind};
use htm_shell_host::ValidatedManifest;
use std::path::Path;

#[test]
fn primary_controls_are_reachable_in_the_public_shells() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut manifests: Vec<_> = std::fs::read_dir(examples)
        .unwrap()
        .map(|entry| entry.unwrap().path().join("shell.json"))
        .filter(|path| path.is_file())
        .collect();
    manifests.sort();
    assert!(!manifests.is_empty());

    // Test the static shell before any service rows arrive. A document can emit
    // an action in memory without a host, compositor or service dispatch.
    let mut failures = Vec::new();
    for path in manifests {
        let package = ValidatedManifest::load_live(&path).unwrap();
        for surface in &package.manifest().surfaces {
            for (width, height) in [(1440, 960), (1280, 720), (1080, 1920), (800, 480)] {
                let (kind, height, expected) = match surface.panel() {
                    Some(panel) => (
                        LiveDocumentKind::Panel,
                        panel.thickness,
                        LiveAction::ToggleOverlay,
                    ),
                    None => (
                        LiveDocumentKind::TransientOverlay,
                        height,
                        LiveAction::ActivateOverlay,
                    ),
                };
                let mut document = LiveDocument::load_surface_snapshot(
                    package.snapshot().clone(),
                    surface,
                    kind,
                    width,
                    height,
                )
                .unwrap();
                let frame = document.render().unwrap();
                let bounds = document.snapshot().unwrap().action_bounds.unwrap();
                let x = bounds.x + bounds.width / 2.0;
                let y = bounds.y + bounds.height / 2.0;
                let visible = (0.0..width as f32).contains(&x) && (0.0..height as f32).contains(&y);
                let covered = frame.input_regions.iter().any(|region| {
                    (region.x..region.x + region.width).contains(&x)
                        && (region.y..region.y + region.height).contains(&y)
                });
                let action = if visible && covered {
                    document.pointer_move(f64::from(x), f64::from(y)).unwrap();
                    document.pointer_primary(true).unwrap();
                    document.pointer_primary(false).unwrap();
                    document.take_action()
                } else {
                    None
                };
                if action.as_ref() != Some(&expected) {
                    failures.push(format!(
                        "{} {kind:?} {width}x{height}: {bounds:?}, center in viewport={visible}, in input region={covered}, expected {expected:?}, got {action:?}",
                        path.display(),
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn inspector_scrolls_its_content_without_moving_the_primary_action() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/audio-inspector/shell.json");
    let package = ValidatedManifest::load_live(path).unwrap();
    let surface = package
        .manifest()
        .surfaces
        .iter()
        .find(|s| s.panel().is_none())
        .unwrap();
    let mut document = LiveDocument::load_surface_snapshot(
        package.snapshot().clone(),
        surface,
        LiveDocumentKind::TransientOverlay,
        800,
        480,
    )
    .unwrap();
    document.pointer_move(400., 240.).unwrap();
    let initial = document.render().unwrap();
    let action = document.snapshot().unwrap().action_bounds.unwrap();
    assert!(document.pointer_scroll_vertical(2000.).unwrap());
    assert!(!document.pointer_scroll_vertical(1.).unwrap());
    let last = document.render().unwrap();
    assert_eq!(last.input_regions, initial.input_regions);
    assert_eq!(
        document.snapshot().unwrap().action_bounds.as_ref(),
        Some(&action)
    );
    assert!(last.premultiplied_rgba != initial.premultiplied_rgba);
    assert_eq!(document.take_action(), None);
    document
        .pointer_move(
            f64::from(action.x + action.width / 2.),
            f64::from(action.y + action.height / 2.),
        )
        .unwrap();
    document.pointer_primary(true).unwrap();
    document.pointer_primary(false).unwrap();
    assert_eq!(document.take_action(), Some(LiveAction::ActivateOverlay));
}
