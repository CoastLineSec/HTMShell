use super::{Scratch, snippet, widget_surface, workspace_root};
use htm_runtime::{
    LiveAction, LiveDocument, LiveDocumentKind, NumericValue, StateBindingKey, StateBindingScope,
    StateToken, StateValueKind,
};
use htm_shell_host::ValidatedManifest;
use std::fs;
use std::path::PathBuf;

#[test]
fn reading_reference_matches_every_process_key_element_and_format() {
    let reference =
        fs::read_to_string(workspace_root().join("docs/types/HTMShell/HtmlReading.md")).unwrap();
    let mut rows: Vec<_> = reference
        .lines()
        .filter(|row| row.starts_with("| `"))
        .collect();
    let mut expected = Vec::new();
    for key in StateBindingKey::ALL {
        if key.scope() != StateBindingScope::Process {
            continue;
        }
        let elements = [
            (StateValueKind::Text, "`state-text`"),
            (StateValueKind::Value, "`state-value`"),
            (StateValueKind::Token, "`state-token`"),
        ]
        .into_iter()
        .filter_map(|(kind, name)| key.supports(kind).then_some(name))
        .collect::<Vec<_>>()
        .join(", ");
        let formats = key
            .allowed_value_formats()
            .iter()
            .map(|format| format!("`{}`", format.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
        expected.push(format!("| `{}` | {elements} | {formats} |", key.as_str()));
    }
    assert_eq!(rows.len(), 80);
    rows.sort_unstable();
    expected.sort_unstable();
    assert_eq!(rows, expected);
}

#[test]
fn battery_walkthrough_distinguishes_zero_from_unknown_and_recovers() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/native-readings.md")).unwrap();
    let html = snippet(&page, "Battery indicator", "html");
    assert_eq!(
        html,
        fs::read_to_string(root.join("examples/native-readings/battery.html"))
            .unwrap()
            .trim()
    );
    let scratch = Scratch::new("readings");
    let path = scratch.0.join("battery.html");
    fs::write(&path, html).unwrap();
    let original = ValidatedManifest::load_html(&path).unwrap();
    let mut panel = widget_surface(&original, "bar", 480);
    let changed = html.replace("#102b33", "#452545");
    fs::write(
        &path,
        changed.replace("battery.percentage", "upower.device_count"),
    )
    .unwrap();
    assert!(original.prepare_replacement().is_err());
    for (value, text) in [
        (NumericValue::Integer(75), "75%"),
        (NumericValue::Unknown, "\u{2014}"),
        (NumericValue::Integer(0), "0%"),
    ] {
        panel
            .apply_bound_values(&[(StateBindingKey::BatteryPercentage, value)])
            .unwrap();
        assert_eq!(panel.element_text("charge").unwrap(), text);
        let frame = panel.render().unwrap();
        let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
        assert_eq!(pixels[0], [16, 43, 51, 255]);
        // Only the unknown marker uses the warm data:not([value]) color.
        assert_eq!(
            pixels.iter().any(|[r, _, b, _]| r > b),
            value == NumericValue::Unknown
        );
    }
    fs::write(&path, changed).unwrap();
    let mut recovered = widget_surface(&original.prepare_replacement().unwrap(), "bar", 480);
    assert_eq!(
        &recovered.render().unwrap().premultiplied_rgba[..4],
        &[69, 37, 69, 255]
    );
}

#[test]
fn audio_and_profile_snippets_display_independent_readings() {
    let root = workspace_root();
    let page = fs::read_to_string(root.join("docs/guide/native-readings.md")).unwrap();
    let panel = |name, section| {
        let path = root.join("examples/native-readings").join(name);
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains(snippet(&page, section, "html"))
        );
        widget_surface(&ValidatedManifest::load_html(&path).unwrap(), "bar", 720)
    };
    let mut audio = panel("audio.html", "Speaker and microphone");
    audio
        .apply_bound_values(&[
            (
                StateBindingKey::PipeWireDefaultSinkVolume,
                NumericValue::Decimal(1.25),
            ),
            (
                StateBindingKey::PipeWireDefaultSourceVolume,
                NumericValue::Decimal(0.0),
            ),
        ])
        .unwrap();
    audio
        .apply_bound_state(
            &[(
                StateBindingKey::PipeWireDefaultSinkMuteState,
                "Muted".into(),
            )],
            &[(
                StateBindingKey::PipeWireDefaultSinkMuteState,
                StateToken::Muted,
            )],
        )
        .unwrap();
    assert_eq!(audio.element_text("speaker").unwrap(), "125%");
    assert_eq!(audio.element_text("speaker-mute").unwrap(), "Muted");
    assert_eq!(audio.element_state_token("output").unwrap(), "muted");
    assert_eq!(audio.element_text("mic").unwrap(), "0%");
    audio.render().unwrap();

    let mut profile = panel("profile.html", "Power profile and time");
    profile
        .apply_bound_state(
            &[(StateBindingKey::PowerProfileCurrent, "Power saver".into())],
            &[(StateBindingKey::PowerProfileCurrent, StateToken::PowerSaver)],
        )
        .unwrap();
    assert_eq!(profile.element_text("profile").unwrap(), "Power saver");
    assert_eq!(profile.element_state_token("mode").unwrap(), "power-saver");
    assert_eq!(profile.clock_declarations()[0].format.source(), "%H:%M");
    profile.render().unwrap();
}

#[test]
fn tide_displays_both_mute_labels_beside_their_levels() {
    let entry = ValidatedManifest::load_html(
        workspace_root().join("examples/native-readings/desktop.html"),
    )
    .unwrap();
    let mut card = LiveDocument::load_surface_snapshot(
        entry.snapshot().clone(),
        entry.surface("details").unwrap(),
        LiveDocumentKind::TransientOverlay,
        3440,
        1314,
    )
    .unwrap();
    card.apply_bound_values(&[
        (
            StateBindingKey::PipeWireDefaultSinkVolume,
            NumericValue::Decimal(0.55),
        ),
        (
            StateBindingKey::PipeWireDefaultSourceVolume,
            NumericValue::Decimal(0.70),
        ),
    ])
    .unwrap();
    card.apply_bound_state(
        &[
            (
                StateBindingKey::PipeWireDefaultSinkMuteState,
                "Unmuted".into(),
            ),
            (
                StateBindingKey::PipeWireDefaultSourceMuteState,
                "Muted".into(),
            ),
        ],
        &[
            (
                StateBindingKey::PipeWireDefaultSinkMuteState,
                StateToken::Unmuted,
            ),
            (
                StateBindingKey::PipeWireDefaultSourceMuteState,
                StateToken::Muted,
            ),
        ],
    )
    .unwrap();
    let frame = card.render().unwrap();
    for (id, row) in [("speaker-mute", "speaker"), ("mic-mute", "microphone")] {
        let label = card.element_bounds(id).unwrap();
        let bounds = card.element_bounds(row).unwrap();
        assert!(
            label.width > 30. && label.x + label.width <= bounds.x + bounds.width,
            "{id} {label:?} outside {bounds:?}"
        );
        assert!(
            (label.y as usize..(label.y + label.height) as usize).any(|y| {
                (label.x as usize..(label.x + label.width) as usize)
                    .any(|x| frame.premultiplied_rgba[4 * (y * 3440 + x)] > 90)
            }),
            "{id} {label:?} did not paint"
        );
    }
}

#[test]
fn tide_keeps_controls_reachable_with_long_device_names_on_a_short_display() {
    let path = workspace_root().join("examples/native-readings/desktop.html");
    let entry = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(entry.watch_inputs(), [PathBuf::from("desktop.html")].into());
    for width in [360, 1920] {
        let mut bar = widget_surface(&entry, "bar", width);
        let clock = &bar.clock_declarations()[0];
        assert_eq!(clock.format.source(), "%H:%M:%S");
        bar.apply_clock_output(&clock.id, "23:59:59", "2026-09-30T23:59:59+00:00", true)
            .unwrap();
        bar.apply_bound_values(&[(
            StateBindingKey::PipeWireDefaultSinkVolume,
            NumericValue::Decimal(1.25),
        )])
        .unwrap();
        check_control(&mut bar, "open-details", LiveAction::ToggleOverlay);
        assert_eq!(
            bar.element_bounds("output").unwrap().width > 0.0,
            width > 560
        );
        let mut card = LiveDocument::load_surface_snapshot(
            entry.snapshot().clone(),
            entry.surface("details").unwrap(),
            LiveDocumentKind::TransientOverlay,
            width,
            240,
        )
        .unwrap();
        card.render().unwrap();
        let before = card.element_bounds("close-details").unwrap();
        card.apply_bound_text(&[
            (
                StateBindingKey::PipeWireDefaultSinkDescription,
                "Studio monitor ".repeat(16),
            ),
            (
                StateBindingKey::PipeWireDefaultSourceDescription,
                "a".repeat(255),
            ),
            (StateBindingKey::BatteryStatus, "Battery unavailable".into()),
        ])
        .unwrap();
        check_control(&mut card, "close-details", LiveAction::CloseOverlay);
        assert_eq!(before, card.element_bounds("close-details").unwrap());
    }
}

fn check_control(doc: &mut LiveDocument, id: &str, action: LiveAction) {
    doc.render().unwrap();
    doc.validate_standalone_input().unwrap();
    let button = doc.element_bounds(id).unwrap();
    let x = button.x + button.width / 2.0;
    let y = button.y + button.height / 2.0;
    doc.pointer_move(f64::from(x), f64::from(y)).unwrap();
    doc.pointer_primary(true).unwrap();
    doc.pointer_primary(false).unwrap();
    assert_eq!(doc.take_action(), Some(action));
}
