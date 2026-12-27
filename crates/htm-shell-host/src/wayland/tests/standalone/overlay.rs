//! Real document layouts and Wayland proxy lifetimes on a private socket.
use super::output_selection::{announce_name, remove};
use super::*;

mod readings;

const DETAILS: &str = include_str!("../../../../../../examples/single-file/details.html");

pub(in crate::wayland::tests) fn start() -> (TestPackage, LayerEventFixture, State) {
    let (fixture, events, mut state) = session_with_controls(DETAILS, true);
    assert!(state.validate_globals().is_err(), "a pointer is required");
    for name in [41, 42] {
        events.advertise(&mut state, name);
    }
    present(&events, &mut state);
    (fixture, events, state)
}

pub(in crate::wayland::tests) fn present(events: &LayerEventFixture, state: &mut State) {
    for index in 0..state.surfaces.len() {
        let surface = &state.surfaces[index];
        if surface.desired_mapped && surface.configures.latest().is_none() {
            let role = surface.layer_surface.as_ref().unwrap().clone();
            let height = surface.panel.as_ref().map_or(480, |p| p.thickness);
            events.configure(state, &role, 1, 800, height);
        }
    }
    state.maybe_render_all(&events.queue.handle()).unwrap();
    for index in 0..state.surfaces.len() {
        let s = &state.surfaces[index];
        assert!(!s.presentation_failed, "{}", s.template_id);
        if s.scheduler.frame_callback_outstanding() {
            assert!(s.desired_mapped && s.mapped);
            state.on_frame_done(s.owner, s.role_generation);
        }
    }
}

fn owner(state: &State, key: OutputKey, id: &str) -> u64 {
    state
        .surfaces
        .iter()
        .find(|s| s.output_key == key && s.template_id == id)
        .unwrap()
        .owner
}

fn surface(state: &State, id: u64) -> &ShellSurfaceState {
    &state.surfaces[state.surface_index_by_owner(id).unwrap()]
}

fn press(state: &mut State, id: u64, button: &str) {
    let rect = surface(state, id)
        .runtime
        .as_ref()
        .unwrap()
        .element_bounds(button)
        .unwrap();
    state.pointer_focus = Some(id);
    state.pointer_move(
        id,
        (rect.x + rect.width / 2.0).into(),
        (rect.y + rect.height / 2.0).into(),
    );
    state.pointer_button(id, true);
}

fn click(state: &mut State, id: u64, button: &str) {
    press(state, id, button);
    state.pointer_button(id, false);
    assert!(state.running);
}

#[test]
fn closed_card_receives_clock_without_presentation_and_reopens_with_a_fresh_role() {
    let (_fixture, events, mut state) = start();
    let key = state.output_instances[1].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "details");
    let other = owner(&state, state.output_instances[0].key, "details");
    assert_eq!(state.clock.summary().declarations, 4);
    assert_eq!(state.clock.summary().timer_descriptors, 1);
    assert!(
        state
            .surfaces
            .iter()
            .filter(|s| s.kind == SurfaceKind::Overlay)
            .all(|s| s.surface.is_none() && !s.desired_mapped && s.summary.frames_committed == 0)
    );
    assert!(
        state
            .handle_manifest_action(card, LiveAction::CloseOverlay)
            .is_err()
    );
    assert!(
        state
            .handle_manifest_action(bar, LiveAction::CloseOverlay)
            .is_err()
    );
    click(&mut state, bar, "open-details");
    present(&events, &mut state);
    let summary = state.manifest_summary();
    assert!(!summary.active_outputs[0].overlay_open);
    assert!(summary.active_outputs[1].overlay_open);
    assert_eq!(surface(&state, card).summary.frames_committed, 1);
    assert!(!surface(&state, other).mapped);
    let generation = surface(&state, card).role_generation;
    let role = surface(&state, card).layer_surface.clone().unwrap();
    click(&mut state, card, "close-details");
    assert!(surface(&state, card).surface.is_none());
    let before = surface(&state, card).summary.frames_committed;
    let clock = surface(&state, card)
        .runtime
        .as_ref()
        .unwrap()
        .clock_declarations()
        .remove(0);
    let update = ClockUpdate {
        legacy: None,
        sequence: 100,
        declarations: vec![crate::clock::ClockDeclarationUpdate {
            id: clock.id,
            display_text: "Fresh".into(),
            datetime: "2026-10-15T12:34:56Z".into(),
            enabled: true,
            sequence: 100,
        }],
    };
    state.fanout_clock_update(&update);
    present(&events, &mut state);
    let closed = surface(&state, card);
    assert_eq!(closed.summary.frames_committed, before);
    assert_eq!(closed.summary.frame_callbacks, before);
    assert!(!closed.scheduler.dirty());
    assert!(!closed.scheduler.frame_callback_outstanding());
    assert_eq!(
        closed
            .runtime
            .as_ref()
            .unwrap()
            .element_text("details-time")
            .unwrap(),
        "Fresh"
    );
    click(&mut state, bar, "open-details");
    events.configure(&mut state, &role, 2, 123, 99);
    assert!(surface(&state, card).configures.latest().is_none());
    present(&events, &mut state);
    let reopened = surface(&state, card);
    assert!(reopened.role_generation > generation);
    assert_eq!(reopened.summary.frames_committed, before + 1);
    assert_eq!(
        reopened
            .runtime
            .as_ref()
            .unwrap()
            .element_text("details-time")
            .unwrap(),
        "Fresh"
    );
    assert_eq!(state.clock.summary().declarations, 4);
    click(&mut state, bar, "open-details");
    assert!(!surface(&state, card).desired_mapped);
    assert_eq!(state.manifest_actions, 4);
}

#[test]
fn late_named_pair_retires_together_and_cannot_inherit_a_press() {
    let html = DETAILS
        .replace(
            "data-htm-surface=",
            "data-htm-output='East' data-htm-surface=",
        )
        .replace(
            "</body>",
            "<footer id=extra data-htm-surface=panel data-htm-edge=bottom></footer></body>",
        );
    let (_fixture, events, mut state) = session_with_controls(&html, true);
    let key = events.advertise(&mut state, 41);
    let extra = owner(&state, key, "extra");
    assert_eq!(state.surfaces.len(), 1);
    announce_name(&events, &mut state, key, "East");
    present(&events, &mut state);
    assert_eq!(state.surfaces.len(), 3);
    assert!(
        state
            .handle_manifest_action(extra, LiveAction::ToggleOverlay)
            .is_err()
    );
    let old = owner(&state, key, "bar");
    press(&mut state, old, "open-details");
    remove(&events, &mut state, key);
    assert!(state.surfaces.is_empty() && state.pointer_focus.is_none());
    assert_eq!(state.clock.declaration_count(), 0);
    let fresh = events.advertise(&mut state, 41);
    announce_name(&events, &mut state, fresh, "East");
    present(&events, &mut state);
    let bar = owner(&state, fresh, "bar");
    assert_ne!(old, bar);
    state.pointer_button(old, false);
    state.pointer_button(bar, false);
    assert!(
        state
            .handle_manifest_action(old, LiveAction::ToggleOverlay)
            .is_err()
    );
    assert_eq!(state.manifest_actions, 0);
    click(&mut state, bar, "open-details");
    present(&events, &mut state);
    assert!(surface(&state, owner(&state, fresh, "details")).mapped);
}

#[test]
fn watch_rejects_a_hidden_close_open_or_retained_and_cancels_captured_input_on_success() {
    let (fixture, events, mut state) = start();
    let path = fixture.0.join("desktop.html");
    let key = state.output_instances[0].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "details");
    click(&mut state, bar, "open-details");
    present(&events, &mut state);
    let snapshots: Vec<_> = state
        .surfaces
        .iter()
        .map(|s| s.instance_generation)
        .collect();
    let hidden = DETAILS.replace("</style>", "#close-details {display:none}</style>");
    std::fs::write(&path, hidden).unwrap();
    for open in [true, false] {
        assert!(state.prepare_replacement().is_err());
        assert_eq!(surface(&state, card).mapped, open);
        assert_eq!(state.clock.summary().declarations, 4);
        assert!(
            state
                .surfaces
                .iter()
                .map(|s| s.instance_generation)
                .eq(snapshots.iter().copied())
        );
        if open {
            click(&mut state, card, "close-details");
        }
    }
    click(&mut state, bar, "open-details");
    present(&events, &mut state);
    press(&mut state, card, "close-details");
    std::fs::write(&path, DETAILS.replace("#ffcf84", "#abc123")).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    state.pointer_button(card, false);
    present(&events, &mut state);
    state.pointer_button(card, false);
    assert_eq!(state.manifest_actions, 3);
    assert!(surface(&state, card).mapped);
    assert_eq!(state.clock.summary().declarations, 4);
    click(&mut state, card, "close-details");
    assert!(!surface(&state, card).mapped);
}

#[test]
fn a_configure_that_hides_close_dismisses_only_the_card_and_allows_retry() {
    let (_fixture, events, mut state) = start();
    let key = state.output_instances[0].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "details");
    for initial in [true, false] {
        click(&mut state, bar, "open-details");
        if !initial {
            present(&events, &mut state);
            assert!(surface(&state, card).mapped);
        }
        let role = surface(&state, card).layer_surface.clone().unwrap();
        let before = surface(&state, card).summary.frames_committed;
        events.configure(&mut state, &role, 2, 800, 75);
        present(&events, &mut state);
        let closed = surface(&state, card);
        assert!(!closed.mapped && !closed.desired_mapped && closed.surface.is_none());
        assert_eq!(closed.summary.frames_committed, before);
        assert!(
            state
                .surfaces
                .iter()
                .filter(|s| s.kind == SurfaceKind::Panel)
                .all(|s| s.mapped)
        );
    }
    click(&mut state, bar, "open-details");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
}

#[test]
fn overlay_limits_drain_open_and_close_and_ignore_an_unconfigured_closed_card() {
    let (fixture, mut options) = options_for(DETAILS);
    options.exit_after_actions = Some(2);
    let session = SessionOptions::for_manifest(options).unwrap();
    let mut state = State::new(session, Instant::now(), 0);
    #[cfg(feature = "gpu-renderer")]
    {
        state.gpu_requested = false;
    }
    let events = LayerEventFixture::new(&mut state);
    state.shm = Some(events.registry.bind(5, 1, &events.queue.handle(), ()));
    state.shm_argb8888 = true;
    let key = events.advertise(&mut state, 42);
    present(&events, &mut state);
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "details");
    click(&mut state, bar, "open-details");
    state.finish_event_batch();
    assert!(state.running);
    present(&events, &mut state);
    click(&mut state, card, "close-details");
    state.finish_event_batch();
    assert!(!state.running);
    assert_eq!(state.manifest_actions, 2);
    drop(fixture);
}

#[test]
#[ignore = "requires sendmsg on an isolated Unix socket pair; no compositor"]
fn standalone_emits_separate_logical_button_rectangles_and_one_card_at_fractional_scale() {
    let html = DETAILS
        .replace("</style>", "#details { height: 200px; }</style>")
        .replace(
            "</header>",
            r#"<button id="second" type="button"
        style="position:absolute; top:10px; left:150px"
        data-htm-element="action-button" data-htm-action="overlay.toggle"
        data-htm-target="details">Second</button></header>"#,
        );
    let (_fixture, mut events, mut state) = session_with_controls(&html, true);
    let key = events.advertise(&mut state, 41);
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "details");
    for id in [bar, card] {
        if id == card {
            click(&mut state, bar, "second");
        }
        let scale = surface(&state, id).fractional_scale.clone().unwrap();
        events.preferred_scale(&mut state, &scale, 150);
        present(&events, &mut state);
        let s = surface(&state, id);
        assert_eq!(s.summary.buffer_width, 1000);
        let surface_id = s.surface.as_ref().unwrap().id().protocol_id();
        let requests = events.requests();
        let region = requests
            .iter()
            .find_map(|(id, opcode, args)| {
                (*id == surface_id
                    && wl_surface::WlSurface::interface().requests[*opcode].name
                        == "set_input_region")
                    .then(|| args[0])
            })
            .unwrap();
        let mut regions: Vec<_> = requests
            .iter()
            .filter(|(id, opcode, _)| {
                *id == region && wl_region::WlRegion::interface().requests[*opcode].name == "add"
            })
            .map(|(_, _, args)| args.clone())
            .collect();
        regions.sort();
        if id == card {
            // Centered 320 x 200 border box on an 800-wide logical surface.
            assert_eq!(regions, [vec![240, 140, 320, 200]]);
            continue;
        }
        let runtime = s.runtime.as_ref().unwrap();
        let expected: Vec<_> = ["second", "open-details"]
            .iter()
            .map(|name| {
                let bounds = runtime.element_bounds(name).unwrap();
                let (x, y, width, height) =
                    rounded_region(&bounds, 800, s.summary.logical_height).unwrap();
                vec![x as u32, y as u32, width as u32, height as u32]
            })
            .collect();
        assert_eq!(regions, expected);
    }
}
