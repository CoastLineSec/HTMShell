use super::{Scratch, snippet, widget_surface, workspace_root};
use htm_runtime::{LiveAction, LiveDocument, NumericValue, StateBindingKey, StateToken};
use htm_shell_host::ValidatedManifest;
use std::fs;

fn check_percentages(bar: &mut LiveDocument) {
    use StateBindingKey::{
        BatteryPercentage, PipeWireDefaultSinkVolume, PipeWireDefaultSourceVolume,
    };
    bar.apply_bound_values(&[
        (BatteryPercentage, NumericValue::Integer(75)),
        (PipeWireDefaultSinkVolume, NumericValue::Decimal(1.25)),
        (PipeWireDefaultSourceVolume, NumericValue::Decimal(0.0)),
    ])
    .unwrap();
    let text = |panel: &LiveDocument, key| {
        let reader = panel
            .component_input_consumers()
            .iter()
            .find(|reader| {
                reader
                    .state_reference()
                    .is_some_and(|state| state.source() == key)
            })
            .unwrap();
        let id = reader.state_binding_id().unwrap();
        panel
            .element_text(&format!("\0component-state:{id}"))
            .unwrap()
    };
    assert_eq!(text(bar, BatteryPercentage), "75%");
    assert_eq!(text(bar, PipeWireDefaultSinkVolume), "125%");
    assert_eq!(text(bar, PipeWireDefaultSourceVolume), "0%");
    bar.apply_bound_values(&[(BatteryPercentage, NumericValue::Unknown)])
        .unwrap();
    assert_eq!(text(bar, BatteryPercentage), "\u{2014}");
    assert_eq!(text(bar, PipeWireDefaultSinkVolume), "125%");
    bar.render().unwrap();
}

#[test]
fn inline_and_imported_examples_preserve_units_and_independent_readings() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/widget-readings.md")).unwrap();
    let source = root.join("examples/widget-readings");
    let html = snippet(&page, "Start in one file", "html");
    assert_eq!(
        html,
        fs::read_to_string(source.join("minimal.html"))
            .unwrap()
            .trim()
    );
    let scratch = Scratch::new("inline-readings");
    let path = scratch.0.join("desktop.html");
    fs::write(&path, html).unwrap();
    for (file, values) in [(path, 3), (source.join("imported.html"), 6)] {
        let entry = ValidatedManifest::load_html(file).unwrap();
        let panel = entry.surface("bar").unwrap();
        assert_eq!(
            panel
                .prepared_document()
                .unwrap()
                .stats()
                .state_reference_values,
            values
        );
        check_percentages(&mut widget_surface(&entry, "bar", 800));
    }
}

#[test]
fn count_cannot_replace_a_percentage_in_the_guide_even_through_forwarding() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/widget-readings.md")).unwrap();
    let source = root.join("examples/widget-readings");
    let scratch = Scratch::new("incompatible-reading");
    for dir in ["art", "meters"] {
        fs::create_dir(scratch.0.join(dir)).unwrap();
        for item in fs::read_dir(source.join(dir)).unwrap() {
            let item = item.unwrap();
            fs::copy(item.path(), scratch.0.join(dir).join(item.file_name())).unwrap();
        }
    }
    let file = scratch.0.join("desktop.html");
    let alias = snippet(&page, "Recover from a wrong assignment", "html");
    let html = fs::read_to_string(source.join("imported.html"))
        .unwrap()
        .replacen("<htm-state ", &format!("{alias}\n    <htm-state "), 1);
    fs::write(&file, &html).unwrap();
    let initial = ValidatedManifest::load_html(&file).unwrap();
    let mut bar = widget_surface(&initial, "bar", 800);
    fs::write(&file, html.replace("state:sound", "state:devices")).unwrap();
    let error = initial
        .prepare_replacement()
        .expect_err("count is not a percentage")
        .to_string();
    assert!(
        error.contains("upower.device_count") && error.contains("percent"),
        "{error}"
    );
    check_percentages(&mut bar);
    fs::write(&file, html).unwrap();
    let restored = initial.prepare_replacement().unwrap();
    check_percentages(&mut widget_surface(&restored, "bar", 800));
}

#[test]
fn loft_keeps_artwork_and_controls_when_mute_and_device_names_change() {
    let path = workspace_root().join("examples/widget-readings/desktop.html");
    let entry = ValidatedManifest::load_html(path).unwrap();
    for width in [360, 960] {
        for (id, button, action) in [
            ("bar", "open-details", LiveAction::ToggleOverlay),
            ("details", "close-details", LiveAction::CloseOverlay),
        ] {
            let mut surface = widget_surface(&entry, id, width);
            surface.render().unwrap();
            let before = surface.element_bounds(button).unwrap();
            if id == "details" {
                surface
                    .apply_bound_state(
                        &[
                            (
                                StateBindingKey::PipeWireDefaultSinkDescription,
                                "Studio monitor ".repeat(16),
                            ),
                            (
                                StateBindingKey::PipeWireDefaultSourceDescription,
                                "a".repeat(255),
                            ),
                            (
                                StateBindingKey::PipeWireDefaultSinkMuteState,
                                "Muted".into(),
                            ),
                        ],
                        &[(
                            StateBindingKey::PipeWireDefaultSinkMuteState,
                            StateToken::Muted,
                        )],
                    )
                    .unwrap();
            }
            check_percentages(&mut surface);
            let frame = surface.render().unwrap();
            surface.validate_standalone_input().unwrap();
            assert_eq!(before, surface.element_bounds(button).unwrap());
            if width == 960 {
                let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
                assert!(pixels.contains(&[124, 196, 255, 255]), "{id}: speaker PNG");
                assert!(pixels.contains(&[148, 239, 210, 255]), "{id}: battery SVG");
                assert!(pixels.contains(&[255, 196, 159, 255]), "{id}: mic SVG");
                if id == "details" {
                    assert!(pixels.contains(&[255, 162, 136, 255]), "muted lamp");
                }
            }
            let x = before.x + before.width / 2.0;
            let y = before.y + before.height / 2.0;
            surface.pointer_move(f64::from(x), f64::from(y)).unwrap();
            surface.pointer_primary(true).unwrap();
            surface.pointer_primary(false).unwrap();
            assert_eq!(surface.take_action(), Some(action));
        }
    }
}
