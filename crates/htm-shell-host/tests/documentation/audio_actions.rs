use super::{Scratch, snippet, widget_surface, workspace_root};
use htm_runtime::{
    LiveAction, LiveDocument, LiveRenderRequest, NumericValue, PipeWireAudioOperation,
    PipeWireAudioTarget, PipeWireControlState, ProviderUpdateBatch, StateBindingKey, StateToken,
};
use htm_shell_host::ValidatedManifest;
use std::fs;

// Exercise the actual HTML, routing and painted feedback without sending any
// request to a service. The two guards represent distinct eligible lifetimes.
fn project(doc: &mut LiveDocument, guards: [Option<u64>; 2]) {
    use StateBindingKey::{
        PipeWireDefaultSinkCanSetMute, PipeWireDefaultSinkMuteState, PipeWireDefaultSinkVolume,
        PipeWireDefaultSourceCanSetMute, PipeWireDefaultSourceMuteState,
        PipeWireDefaultSourceVolume,
    };
    let [speaker, mic] = guards.map(|guard| guard.is_some());
    let muted = if speaker { "Muted" } else { "Unavailable" };
    let unmuted = if mic { "Unmuted" } else { "Unavailable" };
    doc.apply_provider_batch(ProviderUpdateBatch {
        standalone_mute_guards: Some(guards),
        booleans: &[
            (PipeWireDefaultSinkCanSetMute, Some(speaker)),
            (PipeWireDefaultSourceCanSetMute, Some(mic)),
        ],
        text: &[
            (PipeWireDefaultSinkMuteState, muted.into()),
            (PipeWireDefaultSourceMuteState, unmuted.into()),
        ],
        tokens: &[
            (
                PipeWireDefaultSinkMuteState,
                if speaker {
                    StateToken::Muted
                } else {
                    StateToken::Unavailable
                },
            ),
            (
                PipeWireDefaultSourceMuteState,
                if mic {
                    StateToken::Unmuted
                } else {
                    StateToken::Unavailable
                },
            ),
        ],
        values: &[
            (
                PipeWireDefaultSinkVolume,
                if speaker {
                    NumericValue::Decimal(1.25)
                } else {
                    NumericValue::Unknown
                },
            ),
            (
                PipeWireDefaultSourceVolume,
                if mic {
                    NumericValue::Decimal(0.0)
                } else {
                    NumericValue::Unknown
                },
            ),
        ],
        ..Default::default()
    })
    .unwrap();
    doc.validate_standalone_input().unwrap();
    assert_eq!(doc.take_routed_action(), None);
}

#[test]
fn audio_walkthrough_runs_in_one_file_without_a_card_or_explicit_guards() {
    let root = workspace_root();
    let guide = fs::read_to_string(root.join("docs/guide/audio-actions.md")).unwrap();
    let html = snippet(&guide, "Start with two buttons", "html");
    assert_eq!(
        html,
        fs::read_to_string(root.join("examples/audio-actions/minimal.html"))
            .unwrap()
            .trim()
    );
    let scratch = Scratch::new("two-audio-buttons");
    let path = scratch.0.join("desktop.html");
    fs::write(&path, html).unwrap();
    let entry = ValidatedManifest::load_html(&path).unwrap();
    assert_eq!(entry.manifest().surfaces.len(), 1);
    let mut panel = widget_surface(&entry, "bar", 360);
    assert!(panel.render().unwrap().input_regions.is_empty());
    project(&mut panel, [Some(41), None]);
    assert_eq!(panel.render().unwrap().input_regions.len(), 1);
    project(&mut panel, [Some(41), Some(42)]);
    assert_eq!(panel.render().unwrap().input_regions.len(), 2);
    project(&mut panel, [None, None]);
    assert!(panel.render().unwrap().input_regions.is_empty());
}

#[test]
fn all_four_audio_panels_route_each_device_independently_at_both_widths() {
    use PipeWireAudioTarget::{DefaultSink, DefaultSource};
    let root = workspace_root().join("examples/audio-actions");
    for file in [
        "minimal.html",
        "reusable.html",
        "imported.html",
        "desktop.html",
    ] {
        let entry = ValidatedManifest::load_html(root.join(file)).unwrap();
        for width in [360, 960] {
            let mut bar = widget_surface(&entry, "bar", width);
            let details = usize::from(file == "desktop.html");
            assert_eq!(bar.render().unwrap().input_regions.len(), details, "{file}");
            project(&mut bar, [Some(41), Some(42)]);
            let frame = bar.render().unwrap();
            let mut buttons = frame.input_regions;
            buttons.sort_by(|a, b| a.x.total_cmp(&b.x));
            assert_eq!(buttons.len(), 2 + details, "{file} at {width}: {buttons:?}");
            assert!(buttons[0].x + buttons[0].width < buttons[1].x);
            for (i, target) in [DefaultSink, DefaultSource].into_iter().enumerate() {
                let r = &buttons[i];
                bar.pointer_move(
                    f64::from(r.x + r.width / 2.),
                    f64::from(r.y + r.height / 2.),
                )
                .unwrap();
                bar.pointer_primary(true).unwrap();
                bar.pointer_primary(false).unwrap();
                let Some(LiveAction::StandaloneMute { request, guard }) = bar.take_routed_action()
                else {
                    panic!("{file} at {width}: expected {target:?}");
                };
                assert_eq!(guard, [41, 42][i]);
                assert_eq!(request.operation, PipeWireAudioOperation::ToggleMute);
                assert_eq!(request.target, target);
                assert_eq!(bar.take_routed_action(), None);
                bar.apply_pipewire_control_state(&request.control, PipeWireControlState::Pending)
                    .unwrap();
                if matches!(file, "imported.html" | "desktop.html") {
                    let pending = bar.render().unwrap();
                    assert!(
                        pending
                            .premultiplied_rgba
                            .as_chunks::<4>()
                            .0
                            .contains(&[255, 202, 77, 255]),
                        "pending border"
                    );
                }
                bar.apply_pipewire_control_state(&request.control, PipeWireControlState::Idle)
                    .unwrap();
            }
            project(&mut bar, [None, None]);
            assert_eq!(bar.render().unwrap().input_regions.len(), details);
        }
    }
}

#[test]
fn imported_audio_buttons_restore_artwork_after_native_width_changes() {
    let root = workspace_root().join("examples/audio-actions");
    for file in ["desktop.html", "imported.html"] {
        let entry = ValidatedManifest::load_html(root.join(file)).unwrap();
        let height = entry.surface("bar").unwrap().panel().unwrap().thickness;
        // The initial document may be narrower than the first native configure.
        let mut bar = widget_surface(&entry, "bar", 360);
        project(&mut bar, [Some(41), Some(42)]);
        for (width, scale) in [(360, 120), (1080, 120), (360, 120), (960, 150)] {
            bar.set_viewport(width, height).unwrap();
            let frame = bar
                .render_for(LiveRenderRequest::new(width, height, scale).unwrap())
                .unwrap();
            bar.validate_standalone_input().unwrap();
            // Search above the midline: the status line below uses the
            // same color as the mic SVG and remains visible at both sizes.
            let upper = (frame.buffer_height / 2 * frame.buffer_width) as usize;
            let pixels = &frame.premultiplied_rgba.as_chunks::<4>().0[..upper];
            for color in [[124, 196, 255, 255], [255, 196, 159, 255]] {
                assert_eq!(
                    pixels.contains(&color),
                    width > 360,
                    "{file} at {width}: {color:?}"
                );
            }
        }
    }
}

#[test]
fn cadence_keeps_close_usable_and_keyboard_operations_in_device_order() {
    use PipeWireAudioOperation::{Mute, Unmute};
    use PipeWireAudioTarget::{DefaultSink, DefaultSource};
    let entry =
        ValidatedManifest::load_html(workspace_root().join("examples/audio-actions/desktop.html"))
            .unwrap();
    for width in [360, 960] {
        let mut card = widget_surface(&entry, "details", width);
        card.render().unwrap();
        let close = card.element_bounds("close").unwrap();
        project(&mut card, [Some(41), Some(42)]);
        card.render().unwrap();
        assert_eq!(card.element_text("out-mute").unwrap(), "Muted");
        assert_eq!(card.element_text("in-mute").unwrap(), "Unmuted");
        assert_eq!(card.element_text("out-volume").unwrap(), "125%");
        assert_eq!(card.element_text("in-volume").unwrap(), "0%");
        card.keyboard_traverse(false).unwrap(); // Close
        for (target, op) in [
            (DefaultSink, Mute),
            (DefaultSink, Unmute),
            (DefaultSource, Mute),
            (DefaultSource, Unmute),
        ] {
            card.keyboard_traverse(false).unwrap();
            card.keyboard_activate().unwrap();
            let Some(LiveAction::StandaloneMute { request, .. }) = card.take_routed_action() else {
                panic!("expected {op:?} on {target:?} at {width}");
            };
            assert_eq!(request.operation, op);
            assert_eq!(request.target, target);
        }
        project(&mut card, [None, None]);
        card.render().unwrap();
        assert_eq!(card.element_bounds("close").unwrap(), close);
        assert_eq!(card.element_text("in-mute").unwrap(), "Unavailable");
        card.keyboard_traverse(false).unwrap();
        card.keyboard_activate().unwrap();
        assert!(matches!(
            card.take_routed_action(),
            Some(LiveAction::StandaloneOverlay { target: None, .. })
        ));
    }
}
