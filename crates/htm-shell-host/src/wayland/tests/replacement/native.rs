//! Reload against the actual projections, before replacing any active surface.
use super::super::standalone::overlay;
use super::*;
use std::fs;

fn readings(html: &str) -> String {
    html.replace(
        r#"<div class="heading">"#,
        r#"<div class="heading" id="mute" data-htm-element="state-token" data-htm-bind="pipewire.default_sink.mute_state">"#,
    )
    .replace(
        "</aside>",
        r#"<span id="clock" data-htm-element="state-text" data-htm-bind="clock.time"></span>
        <span id="device" data-htm-element="state-text" data-htm-bind="pipewire.default_sink.description"></span>
        <data id="volume" data-htm-element="state-value" data-htm-bind="pipewire.default_sink.volume" data-htm-format="percent"></data>
        <data id="charge" data-htm-element="state-value" data-htm-bind="battery.percentage" data-htm-format="percent"></data>
        </aside>"#,
    )
    .replace(
        "</style>",
        r#"#mute[data-htm-state="muted"] button { display: none }</style>"#,
    )
}

#[test]
fn retained_card_and_active_panel_reject_inaccessible_controls_before_subscribing() {
    let (fixture, events, mut state) = overlay::start();
    let entry = fixture.0.join("desktop.html");
    let original = fs::read_to_string(&entry).unwrap();
    let panel = state.output_instances[1].panel_owner();
    let card = state.output_instances[1].overlay_owner();
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    overlay::present(&events, &mut state);
    state
        .handle_manifest_action(card, LiveAction::CloseOverlay)
        .unwrap();
    let index = state.surface_index_by_owner(card).unwrap();
    assert!(!state.surfaces[index].mapped);
    let ids = serials(&state);
    let snapshot = Arc::clone(state.active_manifest().unwrap().snapshot());
    let clock = state.clock.summary();
    for (binding, wrapper, error) in [
        ("battery.status", "controls", "overlay.toggle"),
        (
            "power_profile.current",
            "heading",
            "reachable overlay.close",
        ),
        (
            "pipewire.default_sink.mute_state",
            "heading",
            "reachable overlay.close",
        ),
    ] {
        let html = original.replace(
            &format!(r#"<div class="{wrapper}">"#),
            &format!(r#"<div class="{wrapper}" id="guard" data-htm-element="state-token" data-htm-bind="{binding}">"#),
        ).replace("</style>", r#"#guard[data-htm-state="unavailable"] button { display: none }</style>"#);
        fs::write(&entry, html).unwrap();
        let result = state
            .prepare_replacement()
            .err()
            .expect("unreachable control")
            .to_string();
        assert!(result.contains(error), "{binding}: {result}");
        assert!(Arc::ptr_eq(
            &snapshot,
            state.active_manifest().unwrap().snapshot()
        ));
        assert_eq!(serials(&state), ids);
        assert_eq!(state.battery.upower_subscriber_count(), 0);
        assert_eq!(state.battery.profile_subscriber_count(), 0);
        assert_eq!(
            state.pipewire.lifecycle(),
            crate::pipewire::PipeWireLifecycle::Dormant
        );
        assert_eq!(state.clock.summary().generation, clock.generation);
        assert_eq!(state.surfaces[index].summary.frames_committed, 1);
        assert!(!state.surfaces[index].scheduler.dirty());
    }
}

#[test]
fn version_change_before_commit_rechecks_open_card_and_recovers_as_one_generation() {
    let (fixture, events, mut state) = overlay::start();
    let entry = fixture.0.join("desktop.html");
    let original = fs::read_to_string(&entry).unwrap();
    let panel = state.output_instances[0].panel_owner();
    state
        .handle_manifest_action(panel, LiveAction::ToggleOverlay)
        .unwrap();
    overlay::present(&events, &mut state);
    let ids = serials(&state);
    state.battery.set_modeled_charge(Some(true), Some(0));
    state.pipewire = PipeWireSource::modeled_default_sink("Living room", 1.25, false);
    fs::write(&entry, readings(&original)).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.pipewire.update_modeled_sink("Desk", 1.25, true);
    let error = state.commit_replacement(next).unwrap_err().to_string();
    assert!(error.contains("reachable overlay.close"), "{error}");
    assert_eq!(generation(&state), 1);
    assert_eq!(serials(&state), ids);
    assert_eq!(state.battery.upower_subscriber_count(), 1);
    assert!(state.manifest_summary().active_outputs[0].overlay_open);

    state.pipewire.update_modeled_sink("Desk", 1.25, false);
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    assert_eq!(generation(&state), 2);
    assert!(serials(&state).iter().all(|id| !ids.contains(id)));
    assert_eq!(state.battery.upower_subscriber_count(), 2);
    assert_eq!(state.clock.summary().timer_descriptors, 1);
    for surface in state
        .surfaces
        .iter()
        .filter(|surface| surface.kind == SurfaceKind::Overlay)
    {
        let runtime = surface.runtime.as_ref().unwrap();
        assert_eq!(runtime.element_text("charge").unwrap(), "0%");
        assert_eq!(runtime.element_text("volume").unwrap(), "125%");
        assert_eq!(runtime.element_text("device").unwrap(), "Desk");
        assert_eq!(runtime.element_state_token("mute").unwrap(), "unmuted");
        assert_eq!(runtime.element_text("clock").unwrap().len(), 5);
        assert_eq!(runtime.element_text("details-time").unwrap().len(), 8);
        assert_eq!(surface.scheduler.dirty(), surface.mapped);
    }
    fs::write(&entry, original).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    assert_eq!(generation(&state), 3);
    assert_eq!(state.battery.upower_subscriber_count(), 0);
    assert_eq!(
        state.pipewire.lifecycle(),
        crate::pipewire::PipeWireLifecycle::Dormant
    );
}

#[test]
fn long_reading_covering_close_on_only_one_resized_output_blocks_the_entire_swap() {
    let (fixture, events, mut state) = overlay::start();
    for output in 0..2 {
        let panel = state.output_instances[output].panel_owner();
        state
            .handle_manifest_action(panel, LiveAction::ToggleOverlay)
            .unwrap();
    }
    overlay::present(&events, &mut state);
    let entry = fixture.0.join("desktop.html");
    let html = fs::read_to_string(&entry).unwrap().replace(
        "Close</button>",
        r#"Close</button>
        <span id="speaker" data-htm-element="state-text" data-htm-bind="pipewire.default_sink.description"></span>"#,
    ).replace("</style>", r#"
        .heading { position: relative }
        #speaker { position: absolute; left: 0; top: 0; height: 36px;
                   white-space: nowrap; font: 18px monospace; background: teal }
        </style>"#);
    fs::write(&entry, html).unwrap();
    state.pipewire = PipeWireSource::modeled_default_sink("Office speakers", 1., false);
    let ids = serials(&state);
    // At 800px both cards have room for the description next to Close.
    let next = state.prepare_replacement().unwrap();
    let card = state.output_instances[1].overlay_owner();
    let index = state.surface_index_by_owner(card).unwrap();
    let role = state.surfaces[index]
        .layer_surface
        .as_ref()
        .unwrap()
        .clone();
    events.configure(&mut state, &role, 2, 240, 480);
    let error = state.commit_replacement(next).unwrap_err().to_string();
    assert!(error.contains("reachable overlay.close"), "{error}");
    assert_eq!(generation(&state), 1);
    assert_eq!(serials(&state), ids);
    assert!(
        state
            .manifest_summary()
            .active_outputs
            .iter()
            .all(|output| output.overlay_open)
    );

    // The same edit fits the same two viewports with a shorter reading.
    state.pipewire.update_modeled_sink("Desk", 1., false);
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    assert_eq!(generation(&state), 2);
    assert!(
        state
            .manifest_summary()
            .active_outputs
            .iter()
            .all(|output| output.overlay_open)
    );
}
