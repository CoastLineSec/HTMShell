//! Dispatch real output metadata and registry events on the private test socket.
use super::*;

pub(super) fn announce_name(
    events: &LayerEventFixture,
    state: &mut State,
    key: OutputKey,
    name: &str,
) {
    let proxy = state.output_proxy(key).unwrap();
    <State as Dispatch<wl_output::WlOutput, OutputData>>::event(
        state,
        &proxy,
        wl_output::Event::Name { name: name.into() },
        &OutputData { key },
        &events.connection,
        &events.queue.handle(),
    );
}

pub(super) fn remove(events: &LayerEventFixture, state: &mut State, key: OutputKey) {
    events.registry_event(
        state,
        wl_registry::Event::GlobalRemove {
            name: key.global_name,
        },
    );
}

fn present_initial_frames(events: &LayerEventFixture, state: &mut State) {
    for i in 0..state.surfaces.len() {
        let surface = &state.surfaces[i];
        let role = surface.layer_surface.clone().unwrap();
        let height = surface.layer_placement().2;
        events.configure(state, &role, 1, 800, height);
    }
    state.maybe_render_all(&events.queue.handle()).unwrap();
    for i in 0..state.surfaces.len() {
        let surface = &state.surfaces[i];
        assert_eq!(surface.summary.frames_committed, 1);
        state.on_frame_done(surface.owner, surface.role_generation);
    }
}

#[test]
fn unmatched_selector_waits_without_clock_demand_and_never_uses_diagnostic_labels() {
    let html = HTML.replace(
        r#"id="bar""#,
        r#"id="bar" data-htm-output="output-global-41""#,
    );
    let (_fixture, events, mut state) = session_for(&html);
    let unnamed = events.advertise(&mut state, 41);
    let other = events.advertise(&mut state, 42);
    announce_name(&events, &mut state, other, "Output-global-41");
    state.finish_event_batch();
    assert!(state.running);
    assert!(state.output_instances.is_empty() && state.surfaces.is_empty());
    assert_eq!(state.clock.summary().maximum_subscribers, 0);
    assert!(state.clock.poll_fd().is_none());

    // It becomes an exact match only once the compositor supplies this name.
    announce_name(&events, &mut state, unnamed, "output-global-41");
    assert_eq!(state.surfaces.len(), 1);
    let surface = &state.surfaces[0];
    assert_eq!(surface.output_key, unnamed);
    let owner = surface.owner;
    let generation = surface.instance_generation;
    let role_generation = surface.role_generation;
    let role = surface.layer_surface.clone().unwrap();
    events.configure(&mut state, &role, 1, 800, 40);
    state.maybe_render_all(&events.queue.handle()).unwrap();
    assert!(state.surfaces[0].scheduler.frame_callback_outstanding());
    assert_eq!(state.clock.declaration_count(), 1);
    assert!(state.clock.poll_fd().is_some());
    remove(&events, &mut state, unnamed);
    assert!(state.running && state.output_instances.is_empty());
    assert!(state.surfaces.is_empty());
    assert_eq!(state.clock.declaration_count(), 0);
    assert!(state.clock.poll_fd().is_none());

    let restored = events.advertise(&mut state, unnamed.global_name);
    assert_ne!(unnamed, restored);
    assert!(state.surfaces.is_empty());
    announce_name(&events, &mut state, restored, "output-global-41");
    state.on_frame_done(owner, role_generation);
    assert_eq!(state.stale_callbacks_contained, 1);
    assert_eq!(state.surfaces.len(), 1);
    let replacement = &state.surfaces[0];
    assert_eq!(replacement.output_key, restored);
    assert_ne!(replacement.owner, owner);
    assert_ne!(replacement.instance_generation, generation);
    assert_eq!(replacement.summary.frame_callbacks, 0);
    assert_eq!(state.clock.subscriber_count(), 1);
}

#[test]
fn late_and_ambiguous_names_only_change_the_targeted_panel() {
    let html = r#"<!doctype html><body>
        <header id="bar" data-htm-surface="panel">Static</header>
        <footer id="status" data-htm-surface="panel" data-htm-edge="bottom" data-htm-output="Studio">
          <time id="clock" data-htm-element="clock-text" data-htm-format="%H:%M"></time>
        </footer>
    </body>"#;
    let (_fixture, events, mut state) = session_for(html);
    let [other, selected, duplicate] = [40, 41, 42].map(|name| events.advertise(&mut state, name));
    announce_name(&events, &mut state, other, "Elsewhere");
    assert_eq!(state.surfaces.len(), 3);
    present_initial_frames(&events, &mut state);
    let static_owners = state
        .surfaces
        .iter()
        .map(|s| (s.output_key, s.owner, s.instance_generation))
        .collect::<Vec<_>>();
    assert!(state.clock.poll_fd().is_none());

    let footer_owner = |state: &State| {
        let mut footers = state.surfaces.iter().filter(|s| s.template_id == "status");
        let footer = footers.next().unwrap();
        assert_eq!(footer.output_key, selected);
        assert!(footers.next().is_none());
        assert_eq!(state.clock.subscriber_count(), 1);
        footer.owner
    };
    announce_name(&events, &mut state, selected, "Studio");
    assert_eq!(state.surfaces.len(), 4);
    for surface in state.surfaces.iter().filter(|s| s.output_key == selected) {
        assert_eq!(surface.instance_context.as_ref().unwrap().1, "Studio");
    }
    let old = footer_owner(&state);
    announce_name(&events, &mut state, duplicate, "Studio");
    assert_eq!(state.surfaces.len(), 3);
    assert!(state.surfaces.iter().all(|s| s.template_id == "bar"));
    assert_eq!(state.clock.subscriber_count(), 0);
    assert!(state.clock.poll_fd().is_none());
    remove(&events, &mut state, duplicate);
    assert_eq!(state.surfaces.len(), 3);
    assert_ne!(footer_owner(&state), old);
    assert_eq!(state.clock.summary().maximum_subscribers, 1);

    // The remaining two headers must still be the original idle documents.
    state.maybe_render_all(&events.queue.handle()).unwrap();
    for (key, owner, generation) in static_owners {
        let index = state.surface_index_by_owner(owner);
        if key == duplicate {
            assert!(index.is_none());
            continue;
        }
        let header = &state.surfaces[index.unwrap()];
        assert_eq!(header.output_key, key);
        assert_eq!(header.instance_generation, generation);
        assert_eq!(header.summary.frames_committed, 1);
        assert_eq!(
            header.scheduler.decision(true, true),
            ScheduleDecision::Idle
        );
    }
}

#[test]
fn output_events_during_shutdown_cannot_recreate_a_role_or_clock_timer() {
    let html = DUO.replace(r#"id="status""#, r#"id="status" data-htm-output="Studio""#);
    let (_fixture, events, mut state) = session_for(&html);
    let [a, b] = [40, 41].map(|name| events.advertise(&mut state, name));
    assert_eq!(state.clock.declaration_count(), 2);
    let last_owner = state.next_surface_owner;
    state.begin_shutdown();
    announce_name(&events, &mut state, a, "Studio");
    remove(&events, &mut state, b);
    assert_eq!(state.next_surface_owner, last_owner);
    assert_eq!(state.clock.subscriber_count(), 0);
    assert!(state.clock.poll_fd().is_none());
    assert!(state.surfaces.iter().all(|s| !s.desired_mapped));
}

#[test]
fn startup_routes_disjoint_same_edge_panels_by_name_not_order() {
    let html = r#"<!doctype html><body>
        <header id="left" data-htm-surface="panel" data-htm-output="West">Left</header>
        <header id="right" data-htm-surface="panel" data-htm-output="East">Right</header>
    </body>"#;
    let (_fixture, events, mut state) = session_for(html);
    state.initial_discovery_complete = false;
    let [east, _other, west] = [40, 41, 42].map(|name| events.advertise(&mut state, name));
    announce_name(&events, &mut state, east, "East");
    announce_name(&events, &mut state, west, "West");
    assert!(state.surfaces.is_empty());
    state.start(&events.queue.handle()).unwrap();
    assert_eq!(state.output_instances.len(), 2);
    assert_eq!(state.surfaces.len(), 2);
    for (key, id) in [(east, "right"), (west, "left")] {
        assert!(
            state
                .surfaces
                .iter()
                .any(|s| s.output_key == key && s.template_id == id)
        );
    }
    let SessionOptions::Manifest(options) = &mut state.options else {
        unreachable!()
    };
    options.exit_after_initial_frames = true;
    present_initial_frames(&events, &mut state);
    state.finish_event_batch();
    assert!(!state.running, "do not wait for an unmatched output");
}

#[test]
fn failed_late_role_preserves_existing_owner_and_clock_demand() {
    let html = DUO.replace(r#"id="status""#, r#"id="status" data-htm-output="Studio""#);
    let (_fixture, events, mut state) = session_for(&html);
    let key = events.advertise(&mut state, 41);
    let header = state.output_instances[0].panel_owner();
    let mut attempted = false;
    state.output_catalog.set_name(key, "Studio".into());
    state.reconcile_output_with_role_creation(key, |state, owner| {
        assert_ne!(owner, header);
        attempted = true;
        model_role_creation(state, owner)?;
        Err(ShellHostError::Wayland("late role rejected".into()))
    });
    assert!(attempted);
    assert_eq!(state.output_instances.len(), 1);
    assert_eq!(state.output_instances[0].panel_owner(), header);
    assert_eq!(state.surfaces.len(), 1);
    assert_eq!(state.surfaces[0].owner, header);
    assert_eq!(state.clock.declaration_count(), 1);
    assert_eq!(state.clock.summary().maximum_subscribers, 1);
    state.reconcile_output(key);
    assert_eq!(state.surfaces.len(), 2);
    assert!(state.surface_index_by_owner(header).is_some());
    assert_eq!(state.clock.declaration_count(), 2);
}
