use super::{Scratch, snippet, widget_surface, workspace_root};
use htm_runtime::{
    LiveAction, LiveDocument, LiveRenderRequest, PipeWireControlState, ProviderUpdateBatch,
    ShellAction, StateBindingKey, StateToken,
};
use htm_shell_host::ValidatedManifest;
use std::fs;

const ALL: [Option<u64>; 3] = [Some(17), Some(23), Some(42)];
const CHOICES: [ShellAction; 3] = [
    ShellAction::PowerProfileSetPowerSaver,
    ShellAction::PowerProfileSetBalanced,
    ShellAction::PowerProfileSetPerformance,
];

// Render actual standalone documents with modeled readings. No service connection or Set.
fn project(doc: &mut LiveDocument, guards: [Option<u64>; 3]) {
    let available = guards.iter().any(Option::is_some);
    let (text, token) = if available {
        ("Balanced", StateToken::Balanced)
    } else {
        ("Power profiles unavailable", StateToken::Unavailable)
    };
    doc.apply_provider_batch(ProviderUpdateBatch {
        standalone_profile_guards: Some(guards),
        booleans: &[
            (
                StateBindingKey::PowerProfileAvailability,
                available.then_some(true),
            ),
            (
                StateBindingKey::PowerProfilePerformanceAvailable,
                available.then_some(guards[2].is_some()),
            ),
        ],
        text: &[(StateBindingKey::PowerProfileCurrent, text.into())],
        tokens: &[(StateBindingKey::PowerProfileCurrent, token)],
        ..Default::default()
    })
    .unwrap();
    doc.validate_standalone_input().unwrap();
    assert_eq!(doc.take_routed_action(), None);
}

#[test]
fn power_walkthrough_runs_standalone_even_with_only_one_supported_choice() {
    let root = workspace_root();
    let guide = fs::read_to_string(root.join("docs/guide/power-actions.md")).unwrap();
    let html = snippet(&guide, "Start with three choices", "html");
    assert_eq!(
        html,
        fs::read_to_string(root.join("examples/power-actions/minimal.html"))
            .unwrap()
            .trim()
    );
    let scratch = Scratch::new("profile-buttons");
    let path = scratch.0.join("desktop.html");
    fs::write(&path, html).unwrap();
    let entry = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(entry.manifest().surfaces.len(), 1);
    let mut panel = widget_surface(&entry, "bar", 360);
    for i in 0..3 {
        let mut guards = [None; 3];
        guards[i] = ALL[i];
        project(&mut panel, guards);
        assert_eq!(panel.render().unwrap().input_regions.len(), 1);
    }
    project(&mut panel, [None; 3]);
    assert!(panel.render().unwrap().input_regions.is_empty());
    assert_eq!(
        panel.element_text("current").unwrap(),
        "Power profiles unavailable"
    );
}

#[test]
fn reusable_walkthrough_combines_a_template_and_surface_grants() {
    let guide = fs::read_to_string(workspace_root().join("docs/guide/power-actions.md")).unwrap();
    let template = snippet(&guide, "Reuse one button", "html");
    let panel = snippet(&guide, "Give each instance one grant", "html");
    let scratch = Scratch::new("profile-template");
    let path = scratch.0.join("desktop.html");
    fs::write(
        &path,
        format!("<!doctype html><head>{template}</head><body>{panel}</body>"),
    )
    .unwrap();
    let entry = ValidatedManifest::load_html(&path).unwrap();
    let mut bar = widget_surface(&entry, "bar", 360);
    project(&mut bar, ALL);
    assert_eq!(bar.render().unwrap().input_regions.len(), 2);
}

#[test]
fn power_examples_route_direct_inline_and_forwarded_choices_after_resize() {
    let root = workspace_root().join("examples/power-actions");
    for file in [
        "minimal.html",
        "reusable.html",
        "imported.html",
        "desktop.html",
    ] {
        let entry = ValidatedManifest::load_html(root.join(file)).unwrap();
        let height = entry.surface("bar").unwrap().panel().unwrap().thickness;
        let mut bar = widget_surface(&entry, "bar", 360);
        let desktop = file == "desktop.html";
        assert_eq!(
            bar.render().unwrap().input_regions.len(),
            usize::from(desktop)
        );
        project(&mut bar, ALL);
        for (width, scale) in [(360, 120), (1280, 120), (360, 120), (1152, 150)] {
            bar.set_viewport(width, height).unwrap();
            let frame = bar
                .render_for(LiveRenderRequest::new(width, height, scale).unwrap())
                .unwrap();
            bar.validate_standalone_input().unwrap();
            let mut controls = frame.input_regions;
            controls.sort_by(|a, b| a.x.total_cmp(&b.x));
            let choices = if desktop && width < 1080 { 0 } else { 3 };
            if matches!(file, "imported.html" | "desktop.html") {
                let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
                for art in [[135, 231, 178, 255], [156, 216, 255, 255]] {
                    assert_eq!(pixels.contains(&art), choices != 0, "{file} at {width}");
                }
            }
            assert_eq!(
                controls.len(),
                choices + usize::from(desktop),
                "{file} at {width}: {controls:?}"
            );
            for (i, r) in controls.iter().take(choices).enumerate() {
                bar.pointer_move(
                    f64::from(r.x + r.width / 2.),
                    f64::from(r.y + r.height / 2.),
                )
                .unwrap();
                bar.pointer_primary(true).unwrap();
                bar.pointer_primary(false).unwrap();
                let Some(LiveAction::StandaloneProfile { action, guard, .. }) =
                    bar.take_routed_action()
                else {
                    panic!("{file}: expected {:?} at {width}", CHOICES[i])
                };
                assert_eq!(action, CHOICES[i]);
                assert_eq!(Some(guard), ALL[i]);
                assert_eq!(bar.take_routed_action(), None);
            }
        }
    }
}

#[test]
fn solstice_keeps_audio_and_details_usable_when_profiles_disappear() {
    let entry =
        ValidatedManifest::load_html(workspace_root().join("examples/power-actions/desktop.html"))
            .unwrap();
    let mut panel = widget_surface(&entry, "bar", 1440);
    panel
        .apply_provider_batch(ProviderUpdateBatch {
            standalone_mute_guards: Some([Some(52), Some(53)]),
            booleans: &[
                (StateBindingKey::PipeWireDefaultSinkCanSetMute, Some(true)),
                (StateBindingKey::PipeWireDefaultSourceCanSetMute, Some(true)),
            ],
            ..Default::default()
        })
        .unwrap();
    for guards in [ALL, [None; 3], ALL] {
        project(&mut panel, guards);
        let frame = panel.render().unwrap();
        assert_eq!(frame.input_regions.len(), if guards == ALL { 6 } else { 3 });
        let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
        assert!(pixels.contains(&[124, 196, 255, 255]), "speaker raster");
        for id in ["speaker", "microphone", "open"] {
            let r = panel.element_bounds(id).unwrap();
            panel
                .pointer_move(
                    f64::from(r.x + r.width / 2.),
                    f64::from(r.y + r.height / 2.),
                )
                .unwrap();
            panel.pointer_primary(true).unwrap();
            panel.pointer_primary(false).unwrap();
            let action = panel.take_routed_action().unwrap();
            match id {
                "speaker" => assert!(matches!(
                    action,
                    LiveAction::StandaloneMute { guard: 52, .. }
                )),
                "microphone" => assert!(matches!(
                    action,
                    LiveAction::StandaloneMute { guard: 53, .. }
                )),
                _ => assert!(
                    matches!(action,LiveAction::StandaloneOverlay {target:Some(ref t),..} if t.as_ref()=="details")
                ),
            }
        }
    }
}

#[test]
fn solstice_keeps_confirmed_selection_separate_from_feedback_and_close_in_reach() {
    let entry =
        ValidatedManifest::load_html(workspace_root().join("examples/power-actions/desktop.html"))
            .unwrap();
    for width in [360, 1280] {
        let mut card = widget_surface(&entry, "details", width);
        card.render().unwrap();
        let close = card.element_bounds("close").unwrap();
        project(&mut card, ALL);
        let frame = card.render().unwrap();
        let pixels = frame.premultiplied_rgba.as_chunks::<4>().0;
        assert!(
            pixels.contains(&[20, 95, 88, 255]),
            "confirmed tile at {width}"
        );
        card.keyboard_traverse(false).unwrap(); // Close
        for expected in CHOICES {
            card.keyboard_traverse(false).unwrap();
            card.keyboard_activate().unwrap();
            let Some(LiveAction::StandaloneProfile {
                action, control, ..
            }) = card.take_routed_action()
            else {
                panic!("expected {expected:?} at {width}")
            };
            assert_eq!(action, expected);
            for (state, color) in [
                (PipeWireControlState::Pending, [255, 193, 120, 255]),
                (PipeWireControlState::Failed, [255, 131, 157, 255]),
            ] {
                card.apply_profile_control_state(&control, state).unwrap();
                let result = card.render().unwrap();
                assert_eq!(card.element_text("profile").unwrap(), "Balanced");
                let count = |pixels: &[[u8; 4]]| pixels.iter().filter(|p| **p == color).count();
                assert!(
                    count(result.premultiplied_rgba.as_chunks::<4>().0) > count(pixels),
                    "{state:?} at {width}"
                );
            }
            card.apply_profile_control_state(&control, PipeWireControlState::Idle)
                .unwrap();
        }
        project(&mut card, [None; 3]);
        card.render().unwrap();
        assert_eq!(card.element_bounds("close").unwrap(), close);
        assert_eq!(
            card.element_text("profile").unwrap(),
            "Power profiles unavailable"
        );
        card.keyboard_traverse(false).unwrap();
        card.keyboard_activate().unwrap();
        assert!(matches!(
            card.take_routed_action(),
            Some(LiveAction::StandaloneOverlay { target: None, .. })
        ));
    }
}
