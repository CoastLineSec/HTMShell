use super::*;

// A real client proxy on a private socket, with two independently mapped
// documents. The action is one viewport below the pointer at startup.
fn setup(version: u32) -> (TestPackage, State, LayerEventFixture, usize) {
    let (fixture, mut options) = recovery_options(true, 0, 0);
    let path = fixture.0.join("overlay.html");
    let html = std::fs::read_to_string(&path).unwrap().replace("<body>", r#"<style>
        body { margin: 0 }
        main { width: 200px; height: 80px; overflow-y: auto }
        span, button { display: block; width: 100px; height: 40px; margin: 0; padding: 0; border: 0 }
    </style><body>"#).replace("</main>", r#"<div style="height:80px"></div></main>"#);
    std::fs::write(path, html).unwrap();
    options.manifest = ValidatedManifest::load(fixture.0.join("shell.json")).unwrap();
    let mut state = State::new(
        SessionOptions::for_manifest(options).unwrap(),
        Instant::now(),
        0,
    );
    let events = LayerEventFixture::new(&mut state);
    for id in [42, 43] {
        events.advertise(&mut state, id);
    }
    let seat: wl_seat::WlSeat = events
        .registry
        .bind(12, version, &events.queue.handle(), ());
    state.pointer = Some(seat.get_pointer(&events.queue.handle(), ()));
    state.seat = Some(seat);
    let owner = state.output_instances[0].overlay_owner();
    let index = state.surface_index_by_owner(owner).unwrap();
    for surface in &mut state.surfaces {
        surface.mapped = true;
        surface.configures.receive(400, 300);
        surface
            .runtime
            .as_mut()
            .unwrap()
            .set_viewport(400, 300)
            .unwrap();
    }
    state.pointer_focus = Some(owner);
    state.pointer_move(owner, 50.0, 20.0);
    for surface in &mut state.surfaces {
        surface.scheduler.mark_clean();
    }
    (fixture, state, events, index)
}

fn send(state: &mut State, events: &LayerEventFixture, event: wl_pointer::Event) {
    let pointer = state.pointer.clone().unwrap();
    <State as Dispatch<wl_pointer::WlPointer, ()>>::event(
        state,
        &pointer,
        event,
        &(),
        &events.connection,
        &events.queue.handle(),
    );
}

fn vertical(value: f64) -> wl_pointer::Event {
    wl_pointer::Event::Axis {
        axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
        time: 12,
        value,
    }
}

#[test]
fn one_logical_displacement_per_frame_only_on_the_focused_output() {
    let (_fixture, mut state, events, index) = setup(9);
    send(
        &mut state,
        &events,
        wl_pointer::Event::Axis {
            axis: WEnum::Value(wl_pointer::Axis::HorizontalScroll),
            time: 12,
            value: 123.0,
        },
    );
    send(&mut state, &events, wl_pointer::Event::Frame);
    for event in [
        wl_pointer::Event::AxisValue120 {
            axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
            value120: 120,
        },
        vertical(24.5),
        vertical(55.5),
    ] {
        send(&mut state, &events, event);
    }
    assert!(state.surfaces.iter().all(|s| !s.scheduler.dirty()));
    send(&mut state, &events, wl_pointer::Event::Frame);
    for (i, s) in state.surfaces.iter().enumerate() {
        assert_eq!(s.scheduler.dirty(), i == index);
        assert_eq!(s.summary.action_count, 0);
    }
    let owner = state.surfaces[index].owner;
    state.pointer_button(owner, true);
    state.pointer_button(owner, false);
    assert_eq!(
        state.output_instances[0].shared().overlay_activation_count,
        1
    );
    assert_eq!(
        state.output_instances[1].shared().overlay_activation_count,
        0
    );
}

#[test]
fn old_pointers_scroll_immediately_and_wait_for_just_one_callback() {
    let (_fixture, mut state, events, index) = setup(4);
    send(&mut state, &events, vertical(-5.0));
    assert!(!state.surfaces[index].scheduler.dirty());
    send(&mut state, &events, vertical(1.0));
    assert!(state.surfaces[index].scheduler.dirty());
    state.surfaces[index].scheduler.frame_committed();
    for _ in 0..3 {
        send(&mut state, &events, vertical(100.0));
    }
    let scheduler = &mut state.surfaces[index].scheduler;
    assert_eq!(
        scheduler.decision(true, true),
        ScheduleDecision::WaitForFrameCallback
    );
    scheduler.frame_callback_done();
    assert_eq!(scheduler.decision(true, true), ScheduleDecision::Render);
    scheduler.frame_committed();
    scheduler.frame_callback_done();
    send(&mut state, &events, vertical(5.0));
    assert_eq!(
        state.surfaces[index].scheduler.decision(true, true),
        ScheduleDecision::Idle
    );
}

#[test]
fn buffered_motion_does_not_cross_focus_role_document_or_mapping_changes() {
    let (_fixture, mut state, events, index) = setup(8);
    let owner = state.surfaces[index].owner;
    for change in [
        "leave", "role", "reload", "unmapped", "closing", "gated", "removed",
    ] {
        send(&mut state, &events, vertical(20.0));
        assert!(state.pending_scroll.is_some(), "{change}");
        match change {
            "leave" => {
                state.clear_pointer_focus();
                state.pointer_focus = Some(owner);
                state.pointer_move(owner, 50.0, 20.0);
            }
            "role" => state.surfaces[index].role_generation += 1,
            "reload" => {
                let next = state.prepare_replacement().unwrap();
                state.commit_replacement(next).unwrap();
                state.surfaces[index].awaiting_replacement_commit = false;
            }
            "unmapped" => state.surfaces[index].mapped = false,
            "closing" => state.surfaces[index].desired_mapped = false,
            "gated" => state.surfaces[index].awaiting_replacement_commit = true,
            "removed" => state.destroy_output_instance(state.output_instances[0].key),
            _ => unreachable!(),
        }
        for surface in &mut state.surfaces {
            surface.scheduler.mark_clean();
        }
        send(&mut state, &events, wl_pointer::Event::Frame);
        assert!(
            state.surfaces.iter().all(|s| !s.scheduler.dirty()),
            "{change}"
        );
        assert!(state.pending_scroll.is_none());
        if change != "removed" {
            let surface = &mut state.surfaces[index];
            surface.mapped = true;
            surface.desired_mapped = true;
            surface.awaiting_replacement_commit = false;
        }
    }
}
