//! Standalone HTML takes the normal admission, rendering and teardown paths,
//! with one real panel per output and no dependency on an input device.
use super::*;

pub(super) const HTML: &str = r#"<!doctype html><html><head>
<style>body { margin: 0; color: white; background: #162233 }</style>
</head><body><header id="bar" data-htm-surface="panel">
<time id="clock" data-htm-element="clock-text" data-htm-format="%H:%M"></time>
</header></body></html>"#;

pub(super) fn options() -> (TestPackage, ManifestHostOptions) {
    let fixture = TestPackage::new("standalone-panel");
    let path = fixture.0.join("desktop.html");
    std::fs::write(&path, HTML).unwrap();
    let manifest = ValidatedManifest::load_html(path).unwrap();
    assert!(manifest.is_standalone());
    (
        fixture,
        ManifestHostOptions {
            manifest,
            exit_after_initial_frames: false,
            exit_after_output_events: None,
            exit_after_actions: None,
            exit_after_scale_changes: None,
            exit_after_clock_updates: None,
            exit_after_battery_updates: None,
        },
    )
}

fn session() -> (TestPackage, LayerEventFixture, State) {
    let (fixture, options) = options();
    let session = SessionOptions::for_manifest(options).unwrap();
    assert!(!session.needs_input());
    let mut state = State::new(session, Instant::now(), 0);
    #[cfg(feature = "gpu-renderer")]
    {
        state.gpu_requested = false;
    }
    let events = LayerEventFixture::new(&mut state);
    state.shm = Some(events.registry.bind(5, 1, &events.queue.handle(), ()));
    state.shm_argb8888 = true;
    state.validate_globals().unwrap();
    (fixture, events, state)
}

#[test]
fn standalone_rejects_unreachable_service_or_action_exit_conditions() {
    let (_fixture, mut options) = options();
    options.exit_after_actions = Some(1);
    assert!(SessionOptions::for_manifest(options.clone()).is_err());
    options.exit_after_actions = None;
    options.exit_after_battery_updates = Some(1);
    assert!(SessionOptions::for_manifest(options).is_err());
}

#[test]
fn standalone_panel_ids_do_not_select_a_legacy_role_or_action() {
    let (fixture, mut options) = options();
    let path = fixture.0.join("desktop.html");
    for id in ["overlay", "overlay-toggle", "panel-root"] {
        let html = format!(
            r#"<!doctype html><header id="{id}" data-htm-surface="panel"><span id="panel-status">Static</span></header>"#
        );
        std::fs::write(&path, html).unwrap();
        options.manifest = ValidatedManifest::load_html(&path).unwrap();
        let mut state = State::new(
            SessionOptions::for_manifest(options.clone()).unwrap(),
            Instant::now(),
            0,
        );
        let key = add_test_output(&mut state, 41);
        state
            .create_manifest_output(key, model_role_creation)
            .unwrap();
        assert_eq!(state.surfaces.len(), 1);
        let panel = &mut state.surfaces[0];
        assert_eq!(panel.kind, SurfaceKind::Panel);
        assert_eq!(panel.template_id, id);
        let runtime = panel.runtime.as_mut().unwrap();
        runtime.set_viewport(800, 40).unwrap();
        assert!(runtime.render().unwrap().input_regions.is_empty());
        assert!(runtime.snapshot().unwrap().action_identity.is_none());
        assert!(
            !runtime
                .update_panel_state(true, "Not a legacy panel")
                .unwrap()
        );
        assert!(state.clock.poll_fd().is_none());
    }
}

#[test]
fn standalone_panel_tracks_only_declared_owners_through_scale_and_replug() {
    let (_fixture, events, mut state) = session();
    assert_eq!(state.clock.declaration_count(), 0);
    assert!(state.clock.poll_fd().is_none());
    events.registry_event(
        &mut state,
        wl_registry::Event::Global {
            name: 17,
            interface: "wl_seat".into(),
            version: 7,
        },
    );
    assert!(state.seat.is_none());
    let outputs = [40, 41, 42].map(|name| events.advertise(&mut state, name));
    let summary = state.manifest_summary();
    assert_eq!(summary.peak_runtime_documents, 3);
    assert_eq!(summary.active_outputs.len(), 3);
    assert!(summary.active_outputs.iter().all(|out| {
        out.panel
            .as_ref()
            .is_some_and(|panel| panel.template_id == "bar")
            && out.overlay.is_none()
            && !out.overlay_open
    }));
    assert_eq!(summary.clock.subscribers, 3);
    assert_eq!(summary.clock.declarations, 3);
    assert_eq!(summary.clock.timer_descriptors, 1);
    assert_eq!(summary.clock.mutation_failures_contained, 0);
    assert_eq!(state.surfaces.len(), 3);
    for surface in &state.surfaces {
        assert_eq!(
            surface.layer_placement(),
            (
                Layer::Top,
                Anchor::Top | Anchor::Left | Anchor::Right,
                40,
                40
            )
        );
        let runtime = surface.runtime.as_ref().unwrap();
        assert_eq!(runtime.element_text("clock").unwrap().len(), 5);
        assert_eq!(runtime.snapshot().unwrap().action_identity, None);
        assert_eq!(runtime.measurements().action_count, 0);
    }

    let survivor = state.surfaces[0].owner;
    let removed = state.surfaces[1].owner;
    let role = state.surfaces[1].layer_surface.clone().unwrap();
    let scale = state.surfaces[1].fractional_scale.clone().unwrap();
    events.configure(&mut state, &role, 1, 800, 40);
    events.preferred_scale(&mut state, &scale, 150);
    let qh = events.queue.handle();
    state.maybe_render_all(&qh).unwrap();
    assert_eq!(state.surfaces[1].summary.buffer_width, 1000);
    assert_eq!(state.surfaces[1].summary.buffer_height, 50);
    state.on_frame_done(removed, 1);
    state.maybe_render_all(&qh).unwrap();
    assert_eq!(state.surfaces[1].summary.frames_committed, 1);
    assert_eq!(state.surfaces[1].summary.frame_callbacks, 1);
    assert_eq!(
        state.surfaces[1].scheduler.decision(true, true),
        ScheduleDecision::Idle
    );

    events.registry_event(
        &mut state,
        wl_registry::Event::GlobalRemove {
            name: outputs[1].global_name,
        },
    );
    assert_eq!(state.clock.declaration_count(), 2);
    assert!(state.clock.poll_fd().is_some());
    assert!(state.surface_index_by_owner(removed).is_none());
    let restored = events.advertise(&mut state, outputs[1].global_name);
    assert_ne!(outputs[1], restored);
    state.on_frame_done(removed, 1);
    assert_eq!(state.stale_callbacks_contained, 1);
    assert_eq!(state.surfaces.len(), 3);
    assert_eq!(state.surfaces[0].owner, survivor);
    assert!(state.surfaces.iter().all(|s| s.owner != removed));
    assert_eq!(state.clock.declaration_count(), 3);
    for key in [restored, outputs[0], outputs[2]] {
        state.destroy_output_instance(key);
    }
    assert!(state.output_instances.is_empty() && state.surfaces.is_empty());
    assert_eq!(state.clock.subscriber_count(), 0);
    assert!(state.clock.poll_fd().is_none());
}

#[test]
fn standalone_role_failure_does_not_publish_clock_demand_or_partial_output() {
    let (_fixture, _events, mut state) = session();
    let key = add_test_output(&mut state, 19);
    state.reconcile_output_with_role_creation(key, |state, owner| {
        model_role_creation(state, owner)?;
        Err(ShellHostError::Wayland("role rejected".into()))
    });
    assert!(state.output_instances.is_empty() && state.surfaces.is_empty());
    assert_eq!(state.clock.summary().maximum_subscribers, 0);
    assert!(state.clock.poll_fd().is_none());
    state.reconcile_output_with_role_creation(key, model_role_creation);
    assert_eq!(state.clock.declaration_count(), 1);
    let panel = state.output_instances[0].panel_owner;
    assert!(
        state
            .handle_manifest_action(panel, LiveAction::ToggleOverlay)
            .is_err()
    );
    assert_eq!(state.manifest_actions, 0);
    assert_eq!(state.surfaces.len(), 1);
}

#[test]
#[ignore = "requires sendmsg on an isolated Unix socket pair; no compositor"]
fn standalone_panel_sets_an_explicit_empty_input_region_before_mapping() {
    let (_fixture, mut events, mut state) = session();
    events.advertise(&mut state, 42);
    let role = state.surfaces[0].layer_surface.clone().unwrap();
    let wl_id = state.surfaces[0]
        .surface
        .as_ref()
        .unwrap()
        .id()
        .protocol_id();
    events.configure(&mut state, &role, 1, 800, 40);
    state.maybe_render_all(&events.queue.handle()).unwrap();
    assert!(state.surfaces[0].mapped);

    let requests = events.requests();
    let mut region = None;
    let mut mapped_with_region = false;
    let mut keyboard_none = false;
    for (id, opcode, args) in &requests {
        if *id == role.id().protocol_id()
            && ZwlrLayerSurfaceV1::interface().requests[*opcode].name
                == "set_keyboard_interactivity"
        {
            assert_eq!(
                args.as_slice(),
                [zwlr_layer_surface_v1::KeyboardInteractivity::None as u32]
            );
            keyboard_none = true;
        } else if *id == wl_id {
            match wl_surface::WlSurface::interface().requests[*opcode].name {
                "set_input_region" => {
                    assert_ne!(args[0], 0, "null restores the whole surface as interactive");
                    region = Some(args[0]);
                }
                "commit" if region.is_some() => mapped_with_region = true,
                _ => {}
            }
        }
    }
    assert!(keyboard_none && mapped_with_region);
    assert!(requests.iter().all(|(id, opcode, _)| {
        Some(*id) != region || wl_region::WlRegion::interface().requests[*opcode].name != "add"
    }));
}
