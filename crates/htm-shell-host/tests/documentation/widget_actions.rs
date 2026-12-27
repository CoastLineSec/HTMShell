use super::{Scratch, snippet, widget_surface, workspace_root};
use htm_runtime::{LiveAction, LiveDocument, NumericValue, OverlayKeyboard, StateBindingKey};
use htm_shell_host::ValidatedManifest;
use std::fs;

fn check_controls(entry: &ValidatedManifest, width: u32, buttons: usize) {
    let mut panel = widget_surface(entry, "bar", width);
    let mut regions = panel.render().unwrap().input_regions;
    panel.validate_standalone_input().unwrap();
    assert_eq!(regions.len(), buttons, "{width}: {regions:?}");
    assert_eq!(panel.take_routed_action(), None);
    assert!(!panel.keyboard_traverse(false).unwrap());
    regions.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut controls = Vec::new();
    for (i, region) in regions.iter().enumerate() {
        let x = f64::from(region.x + region.width / 2.);
        let y = f64::from(region.y + region.height / 2.);
        if let Some(next) = regions.get(i + 1) {
            assert!(region.x + region.width < next.x);
            panel.pointer_move(x, y).unwrap();
            panel.pointer_primary(true).unwrap();
            panel
                .pointer_move(f64::from(next.x + next.width / 2.), y)
                .unwrap();
            panel.pointer_primary(false).unwrap();
            assert_eq!(panel.take_routed_action(), None);
        }
        panel.pointer_move(x, y).unwrap();
        panel.pointer_primary(true).unwrap();
        assert_eq!(panel.take_routed_action(), None);
        panel.pointer_primary(false).unwrap();
        let Some(LiveAction::StandaloneOverlay { control, target }) = panel.take_routed_action()
        else {
            panic!("{width}: expected a toggle at {x}, {y}");
        };
        assert_eq!(target.as_deref(), Some("details"));
        assert!(!controls.contains(&control));
        controls.push(control);
        assert_eq!(panel.take_routed_action(), None);
    }

    let overlay = entry.surface("details").unwrap().overlay().unwrap();
    assert_eq!(overlay.keyboard_interactivity, OverlayKeyboard::OnDemand);
    let mut card = widget_surface(entry, "details", width);
    card.render().unwrap();
    card.validate_standalone_input().unwrap();
    assert_eq!(card.take_routed_action(), None);
    card.keyboard_traverse(true).unwrap();
    card.keyboard_activate().unwrap();
    assert!(matches!(
        card.take_routed_action(),
        Some(LiveAction::StandaloneOverlay { target: None, .. })
    ));
}

#[test]
fn action_walkthrough_runs_alone_and_accepts_a_direct_opener() {
    let root = workspace_root();
    let guide = fs::read_to_string(root.join("docs/guide/widget-actions.md")).unwrap();
    let html = snippet(&guide, "Try it in one file", "html");
    assert_eq!(
        html,
        fs::read_to_string(root.join("examples/widget-actions/minimal.html"))
            .unwrap()
            .trim()
    );
    let scratch = Scratch::new("one-widget-button");
    let path = scratch.0.join("desktop.html");
    fs::write(&path, html).unwrap();
    let initial = ValidatedManifest::load_html(&path).unwrap();
    check_controls(&initial, 360, 1);
    let direct = snippet(&guide, "When a direct button is simpler", "html");
    let mut edited = html.to_string();
    edited.replace_range(
        html.find("<htm-action").unwrap()..html.find("</header>").unwrap(),
        direct,
    );
    fs::write(&path, edited).unwrap();
    assert!(initial.prepare_replacement().is_err());
    check_controls(&ValidatedManifest::load_html(path).unwrap(), 360, 1);
}

#[test]
fn imported_buttons_and_beacon_keep_separate_hit_targets_at_both_widths() {
    let root = workspace_root().join("examples/widget-actions");
    for (file, count) in [("imported.html", 2), ("desktop.html", 3)] {
        let entry = ValidatedManifest::load_html(root.join(file)).unwrap();
        for width in [360, 960] {
            check_controls(&entry, width, count);
            let mut panel = widget_surface(&entry, "bar", width);
            check_art_and_levels(&mut panel);
            if file == "desktop.html" {
                check_art_and_levels(&mut widget_surface(&entry, "details", width));
            }
        }
    }
}

fn check_art_and_levels(doc: &mut LiveDocument) {
    use StateBindingKey::{PipeWireDefaultSinkVolume, PipeWireDefaultSourceVolume};
    let original = doc.render().unwrap().input_regions;
    for (speaker, microphone) in [
        (NumericValue::Decimal(1.25), NumericValue::Decimal(0.0)),
        (NumericValue::Unknown, NumericValue::Decimal(0.5)),
    ] {
        doc.apply_bound_values(&[
            (PipeWireDefaultSinkVolume, speaker),
            (PipeWireDefaultSourceVolume, microphone),
        ])
        .unwrap();
        let frame = doc.render().unwrap();
        doc.validate_standalone_input().unwrap();
        assert_eq!(original, frame.input_regions);
        let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
        assert!(pixels.contains(&[124, 196, 255, 255]), "speaker PNG");
        assert!(pixels.contains(&[255, 196, 159, 255]), "mic SVG");
    }
}
