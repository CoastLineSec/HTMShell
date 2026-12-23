use super::*;

fn output(state: &mut State, name: u32) -> OutputKey {
    let key = add_test_output(state, name);
    state.reconcile_output_with_role_creation(key, model_role_creation);
    assert!(state.running && state.failure.is_none());
    key
}

fn generation(state: &State) -> u64 {
    let SessionOptions::Manifest(options) = &state.options else {
        unreachable!()
    };
    options.manifest.snapshot().generation().get()
}

fn serials(state: &State) -> Vec<u64> {
    state
        .surfaces
        .iter()
        .map(|s| s.runtime.as_ref().unwrap().document_identity().serial)
        .collect()
}

#[test]
fn replacement_rejects_last_pair_without_touching_first_then_recovers() {
    let (fixture, mut state) = recovery_fixture(false, 1, 1);
    for id in 41..44 {
        output(&mut state, id);
    }
    let initial = serials(&state);
    let initial_clock = state.clock.summary().generation;
    let initial_instances = state.next_instance_generation;
    let first = Arc::downgrade(state.surfaces[0].package_snapshot.as_ref().unwrap());
    state.surfaces[0].scheduler.frame_committed();
    let (too_many, _) = recovery_fixture(false, 64, 40);
    for doc in ["panel.html", "overlay.html"] {
        std::fs::copy(too_many.0.join(doc), fixture.0.join(doc)).unwrap();
    }
    assert!(
        matches!(state.prepare_replacement(), Err(ShellHostError::Clock(msg)) if msg.contains("process limit"))
    );
    assert_eq!(serials(&state), initial);
    assert_eq!(generation(&state), 1);
    assert_eq!(state.clock.summary().generation, initial_clock);
    assert_eq!(state.next_instance_generation, initial_instances);
    assert_eq!(state.clock.declaration_count(), 6);
    assert!(state.surfaces[0].scheduler.frame_callback_outstanding());

    let (fixed, _) = recovery_fixture(false, 1, 1);
    for doc in ["panel.html", "overlay.html"] {
        std::fs::copy(fixed.0.join(doc), fixture.0.join(doc)).unwrap();
    }
    let next = state.prepare_replacement().unwrap();
    assert_eq!(serials(&state), initial);
    state.commit_replacement(next).unwrap();
    assert!(first.upgrade().is_none());
    assert_eq!(generation(&state), 2);
    assert!(serials(&state).iter().all(|id| !initial.contains(id)));
    assert_eq!(state.clock.summary().generation, initial_clock + 1);
    assert_eq!(state.clock.declaration_count(), 6);
    for surface in &state.surfaces {
        assert_eq!(
            surface
                .package_snapshot
                .as_ref()
                .unwrap()
                .generation()
                .get(),
            2
        );
        assert!(surface.instance_generation > initial_instances);
        assert_eq!(
            surface.scheduler.dirty(),
            surface.kind == SurfaceKind::Panel
        );
        assert_eq!(surface.summary.frames_committed, 0);
        assert!(
            surface
                .runtime
                .as_ref()
                .unwrap()
                .measurements()
                .resolve_count
                > 0
        );
    }
    let owner = state.surfaces[0].owner;
    assert!(state.surfaces[0].scheduler.frame_callback_outstanding());
    state.on_frame_done(owner, 1);
    assert!(!state.surfaces[0].scheduler.frame_callback_outstanding());
    assert!(state.surfaces[0].scheduler.dirty());
}

#[test]
fn replacement_rejects_removed_output_and_retired_snapshot() {
    let (_fixture, mut state) = recovery_fixture(true, 1, 1);
    output(&mut state, 10);
    let lost = output(&mut state, 11);
    let next = state.prepare_replacement().unwrap();
    state.destroy_output_instance(lost);
    let survivor = serials(&state);
    assert!(state.commit_replacement(next).is_err());
    assert_eq!(serials(&state), survivor);
    assert_eq!(state.clock.declaration_count(), 2);
    assert_eq!(generation(&state), 1);
    let next = state.prepare_replacement().unwrap();
    let stale = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    assert!(state.commit_replacement(stale).is_err());
    assert_eq!(generation(&state), 2);
    output(&mut state, 12);
    assert!(
        state
            .surfaces
            .iter()
            .all(|s| s.package_snapshot.as_ref().unwrap().generation().get() == 2)
    );
}

#[test]
fn replacement_preserves_open_state_and_activations_but_drops_a_press() {
    let (fixture, mut state) = recovery_fixture(true, 0, 0);
    output(&mut state, 11);
    let overlay = state.output_instances[0].overlay_owner;
    let index = state.surface_index_by_owner(overlay).unwrap();
    state.output_instances[0].shared.overlay_activation_count = 7;
    state.pointer_focus = Some(overlay);
    state.surfaces[index].configures.receive(620, 480);
    state.surfaces[index].mapped = true;
    let runtime = state.surfaces[index].runtime.as_mut().unwrap();
    runtime.set_viewport(620, 480).unwrap();
    let rect = runtime.snapshot().unwrap().action_bounds;
    assert!(rect.width > 0. && rect.height > 0.);
    runtime
        .pointer_move(
            f64::from(rect.x + rect.width * 0.5),
            f64::from(rect.y + rect.height * 0.5),
        )
        .unwrap();
    assert!(
        runtime.pointer_primary(true).unwrap(),
        "press within {rect:?}"
    );
    let path = fixture.0.join("overlay.html");
    let good = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, good.replace("overlay-card", "missing")).unwrap();
    assert!(state.prepare_replacement().is_err());
    assert_eq!(generation(&state), 1);
    std::fs::write(&path, good.replace("Update", "Apply")).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    state.pointer_button(overlay, false);
    assert_eq!(state.pointer_focus, Some(overlay));
    assert_eq!(state.output_instances[0].shared.overlay_activation_count, 7);
    assert!(state.output_instances[0].shared.overlay_open);
    assert!(state.surfaces[index].mapped && state.surfaces[index].scheduler.dirty());
    let runtime = state.surfaces[index].runtime.as_mut().unwrap();
    assert_eq!(runtime.snapshot().unwrap().interaction.click_count, 0);
    let frame = runtime.render().unwrap();
    assert_eq!((frame.logical_width, frame.logical_height), (620, 480));
}
