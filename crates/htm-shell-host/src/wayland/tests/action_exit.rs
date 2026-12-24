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
    let owner = state.output_instances[output].overlay_owner;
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
