use super::*;

// The panel has no overlay bindings and no clock to wake an idle host.
fn session(limit: Option<u64>) -> (TestPackage, LayerEventFixture, State) {
    let (fixture, mut options) = recovery_options(true, 0, 0);
    options.exit_after_actions = limit;
    let mut state = State::new(
        SessionOptions::for_manifest(options).unwrap(),
        Instant::now(),
        0,
    );
    let events = LayerEventFixture::new(&mut state);
    events.advertise(&mut state, 42);
    events.advertise(&mut state, 43);
    for i in 0..state.surfaces.len() {
        let role = state.surfaces[i].layer_surface.clone().unwrap();
        events.configure(&mut state, &role, 1, 400, 300);
        let surface = &mut state.surfaces[i];
        surface.mapped = true;
        surface.map_state.mapped();
        surface.scheduler.mark_clean();
    }
    (fixture, events, state)
}

fn close(state: &mut State, output: usize) {
    let owner = state.output_instances[output].overlay_owner.unwrap();
    let index = state.surface_index_by_owner(owner).unwrap();
    state.dispatch_action(index, LiveAction::CloseOverlay, None);
    assert!(state.failure.is_none());
    assert!(!state.surfaces[index].desired_mapped);
    assert!(!state.surfaces[index].scheduler.frame_callback_outstanding());
}

#[test]
fn final_close_exits_without_a_new_frame_on_either_output() {
    let (_fixture, _events, mut state) = session(Some(2));
    close(&mut state, 0);
    state.finish_event_batch();
    assert!(state.running);
    close(&mut state, 1);
    state.finish_event_batch();
    assert_eq!(state.manifest_actions, 2);
    assert!(!state.running);
    assert!(state.surfaces.iter().all(|s| !s.scheduler.dirty()
        && !s.scheduler.frame_callback_outstanding()
        && s.summary.frame_callbacks == 0));
}

#[test]
fn final_close_waits_for_dirty_work_and_callbacks_on_another_output() {
    let (_fixture, _events, mut state) = session(Some(1));
    let owner = state.output_instances[1].panel_owner;
    let index = state.surface_index_by_owner(owner).unwrap();
    let role = state.surfaces[index].role_generation;
    state.surfaces[index].scheduler.mark_dirty();
    close(&mut state, 0);
    state.finish_event_batch();
    assert!(state.running);

    state.surfaces[index].scheduler.frame_committed();
    state.finish_event_batch();
    assert!(state.running);
    state.on_frame_done(owner, role);
    state.finish_event_batch();
    assert!(!state.running);
}

#[test]
fn action_limit_exits_when_a_repaint_needs_no_commit() {
    let (_fixture, _events, mut state) = session(Some(1));
    let owner = state.output_instances[0].panel_owner;
    let index = state.surface_index_by_owner(owner).unwrap();
    state.surfaces[index].scheduler.mark_dirty();
    close(&mut state, 0);
    state.finish_event_batch();
    assert!(state.running);

    state.surfaces[index].scheduler.mark_clean();
    state.finish_event_batch();
    assert!(!state.running);
}

#[test]
fn close_without_an_action_limit_keeps_the_session_running() {
    let (_fixture, _events, mut state) = session(None);
    close(&mut state, 0);
    state.finish_event_batch();
    assert!(state.running);
}

#[test]
fn scale_limit_exits_when_the_last_dirty_surface_needs_no_commit() {
    let (_fixture, events, mut state) = session(None);
    let SessionOptions::Manifest(options) = &mut state.options else {
        unreachable!()
    };
    options.exit_after_scale_changes = Some(2);
    for index in [0, 2] {
        let scale = state.surfaces[index].fractional_scale.clone().unwrap();
        events.preferred_scale(&mut state, &scale, 120);
        assert_eq!(state.surfaces[index].summary.preferred_scale_changes, 1);
        if index == 0 {
            state.surfaces[index].scheduler.mark_clean();
            state.finish_event_batch();
            assert!(state.running, "only one preferred scale received");
        }
    }

    let owner = state.surfaces[0].owner;
    let role = state.surfaces[0].role_generation;
    state.surfaces[0].scheduler.frame_committed();
    state.finish_event_batch();
    assert!(state.running);
    state.on_frame_done(owner, role);
    assert!(state.surfaces[2].scheduler.dirty());
    state.finish_event_batch();
    assert!(state.running);

    // The other output resolved without a commit. No callback can wake us.
    state.surfaces[2].scheduler.mark_clean();
    state.finish_event_batch();
    assert!(!state.running);
}

#[test]
fn clock_limit_waits_for_initial_mapping_and_callback_before_exit() {
    let (_fixture, _events, mut state) = session(None);
    let SessionOptions::Manifest(options) = &mut state.options else {
        unreachable!()
    };
    options.exit_after_clock_updates = Some(1);
    state.clock.reconcile(1, 1, Vec::new()).unwrap();
    assert_eq!(state.clock.summary().changed_values, 1);
    state.surfaces[0].mapped = false;
    state.finish_event_batch();
    assert!(state.running);
    state.surfaces[0].mapped = true;
    state.surfaces[0].scheduler.frame_committed();
    state.finish_event_batch();
    assert!(state.running);
    state.surfaces[1].scheduler.mark_dirty();
    state.on_frame_done(state.surfaces[0].owner, state.surfaces[0].role_generation);
    assert!(state.running);
    state.surfaces[1].scheduler.mark_clean();
    state.finish_event_batch();
    assert!(!state.running);
}

// Exercise the real presentation error path on a private Wayland socket. The
// scaled overlay fits one frame but not the host's two-buffer SHM budget.
fn reject_overlay_presentation(
    previously_mapped: bool,
    set_limit: impl FnOnce(&mut ManifestHostOptions),
) -> (TestPackage, LayerEventFixture, State) {
    let (fixture, mut options) = recovery_options(true, 0, 0);
    set_limit(&mut options);
    let mut state = State::new(
        SessionOptions::for_manifest(options).unwrap(),
        Instant::now(),
        0,
    );
    #[cfg(feature = "gpu-renderer")]
    {
        state.gpu_requested = false;
    }
    let events = LayerEventFixture::new(&mut state);
    let qh = events.queue.handle();
    state.shm = Some(events.registry.bind(5, 1, &qh, ()));
    events.advertise(&mut state, 42);
    let output = &state.output_instances[0];
    let panel = state.surface_index_by_owner(output.panel_owner).unwrap();
    let overlay = state
        .surface_index_by_owner(output.overlay_owner.unwrap())
        .unwrap();
    let panel_role = state.surfaces[panel].layer_surface.clone().unwrap();
    let role = state.surfaces[overlay].layer_surface.clone().unwrap();
    let scale = state.surfaces[overlay].fractional_scale.clone().unwrap();
    events.configure(&mut state, &panel_role, 1, 1280, 40);
    if previously_mapped {
        events.configure(&mut state, &role, 2, 400, 300);
    }
    state.maybe_render_all(&qh).unwrap();
    for index in [panel, overlay] {
        let surface = &state.surfaces[index];
        if surface.scheduler.frame_callback_outstanding() {
            state.on_frame_done(surface.owner, surface.role_generation);
        }
    }
    assert!(state.running && state.failure.is_none());
    assert!(state.surfaces[panel].mapped);
    assert_eq!(state.surfaces[overlay].mapped, previously_mapped);

    events.configure(&mut state, &role, 3, 3840, 2160);
    events.preferred_scale(&mut state, &scale, 300);
    state.maybe_render_all(&qh).unwrap();
    state.finish_event_batch();
    assert!(state.surfaces[overlay].presentation_failed);
    assert!(!state.surfaces[panel].presentation_failed);
    (fixture, events, state)
}

fn assert_presentation_failure(state: &State) {
    assert!(!state.running, "cannot wait for a failed presentation");
    let error = state.failure.as_deref().expect("must not report success");
    let owner = state.output_instances[0].overlay_owner.unwrap();
    assert!(
        error.contains(&format!("surface instance {owner}")),
        "{error}"
    );
    assert!(error.contains("SHM limit"), "{error}");
}

#[test]
fn scale_limit_does_not_wait_for_a_failed_first_map() {
    let (_fixture, _events, state) =
        reject_overlay_presentation(false, |options| options.exit_after_scale_changes = Some(1));
    assert!(state.manifest_limit_reached());
    assert_presentation_failure(&state);
}

#[test]
fn scale_limit_does_not_report_success_after_a_failed_resize() {
    let (_fixture, _events, state) =
        reject_overlay_presentation(true, |options| options.exit_after_scale_changes = Some(1));
    assert!(state.manifest_limit_reached());
    assert_presentation_failure(&state);
}

#[test]
fn failed_presentation_stops_even_before_the_exit_condition_is_met() {
    let limits: [fn(&mut ManifestHostOptions); 5] = [
        |options| options.exit_after_initial_frames = true,
        |options| options.exit_after_output_events = Some(2),
        |options| options.exit_after_actions = Some(1),
        |options| options.exit_after_clock_updates = Some(1),
        |options| options.exit_after_battery_updates = Some(1),
    ];
    for set_limit in limits {
        let (_fixture, _events, state) = reject_overlay_presentation(false, set_limit);
        assert_presentation_failure(&state);
    }
}

#[test]
fn unlimited_manifest_keeps_presenting_the_healthy_panel() {
    let (_fixture, events, mut state) = reject_overlay_presentation(false, |_| {});
    assert!(state.running && state.failure.is_none());
    let owner = state.output_instances[0].panel_owner;
    let index = state.surface_index_by_owner(owner).unwrap();
    let role = state.surfaces[index].layer_surface.clone().unwrap();
    events.configure(&mut state, &role, 4, 1440, 40);
    state.maybe_render_all(&events.queue.handle()).unwrap();
    assert!(state.surfaces[index].scheduler.frame_callback_outstanding());
    state.on_frame_done(owner, state.surfaces[index].role_generation);
    state.finish_event_batch();
    assert_eq!(state.surfaces[index].summary.frame_callbacks, 2);
    assert!(state.running && state.failure.is_none());
}
