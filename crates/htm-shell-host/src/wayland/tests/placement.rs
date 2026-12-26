use super::*;

fn role_fixture(edge: &str, reserve: bool) -> (TestPackage, State) {
    let (fixture, options) = recovery_options_for_panel(true, 0, 0, edge, reserve);
    let state = State::new(
        SessionOptions::for_manifest(options).unwrap(),
        Instant::now(),
        0,
    );
    (fixture, state)
}

#[test]
fn horizontal_edges_keep_panel_layer_and_overlay_placement() {
    let horizontal = Anchor::Left | Anchor::Right;
    for (name, edge) in [("top", Anchor::Top), ("bottom", Anchor::Bottom)] {
        for reserve in [false, true] {
            let (_fixture, mut state) = role_fixture(name, reserve);
            let output = add_test_output(&mut state, 42);
            state.reconcile_output_with_role_creation(output, model_role_creation);
            let [panel, overlay] = state.surfaces.as_slice() else {
                panic!("expected exactly one panel and one overlay")
            };
            assert_eq!(
                panel.layer_placement(),
                (
                    Layer::Top,
                    horizontal | edge,
                    40,
                    if reserve { 40 } else { 0 }
                )
            );
            assert_eq!(
                overlay.layer_placement(),
                (
                    Layer::Overlay,
                    horizontal | Anchor::Top | Anchor::Bottom,
                    0,
                    0
                )
            );
        }
    }
}

#[test]
fn bottom_panel_survives_scale_and_replug_without_cross_output_changes() {
    let (_fixture, mut state) = role_fixture("bottom", true);
    let events = LayerEventFixture::new(&mut state);
    let stable = events.advertise(&mut state, 41);
    let removed = events.advertise(&mut state, 42);
    let stable_owner = state.output_instances[0].panel_owner();
    let owner = state.output_instances[1].panel_owner();
    let index = state.surface_index_by_owner(owner).unwrap();
    let role = state.surfaces[index].layer_surface.clone().unwrap();
    let scale = state.surfaces[index].fractional_scale.clone().unwrap();
    let placement = (
        Layer::Top,
        Anchor::Bottom | Anchor::Left | Anchor::Right,
        40,
        40,
    );
    events.configure(&mut state, &role, 1, 800, 40);
    events.preferred_scale(&mut state, &scale, 150);
    let panel = &mut state.surfaces[index];
    let request = panel.scale_state.render_request().unwrap().unwrap();
    assert_eq!((request.buffer_width, request.buffer_height), (1000, 50));
    assert_eq!(panel.layer_placement(), placement);
    let old_instance = panel.instance_generation;
    panel.scheduler.frame_committed();
    state.on_frame_done(owner, 1);
    assert_eq!(
        state.surfaces[index].scheduler.decision(true, true),
        ScheduleDecision::Idle
    );

    events.registry_event(
        &mut state,
        wl_registry::Event::GlobalRemove {
            name: removed.global_name,
        },
    );
    let restored = events.advertise(&mut state, removed.global_name);
    assert_ne!(removed, restored);
    assert_eq!(state.surfaces.len(), 4);
    let next = state.output_instances[1].panel_owner();
    assert_ne!(next, owner);
    // Late notifications belong to the old output, even with the same global name.
    events.preferred_scale(&mut state, &scale, 180);
    state.on_frame_done(owner, 1);
    let fresh = &state.surfaces[state.surface_index_by_owner(next).unwrap()];
    assert_ne!(fresh.instance_generation, old_instance);
    assert_eq!(fresh.layer_placement(), placement);
    assert_eq!(fresh.summary.frame_callbacks, 0);
    assert_eq!(
        fresh.scale_state.effective_numerator(),
        LIVE_SCALE_DENOMINATOR
    );
    assert_eq!(state.output_instances[0].key, stable);
    assert_eq!(state.output_instances[0].panel_owner(), stable_owner);
    assert_eq!(state.stale_callbacks_contained, 1);
    assert_eq!(state.stale_scale_events_contained, 1);
}

#[test]
#[ignore = "requires sendmsg on an isolated Unix socket pair; no compositor"]
fn horizontal_panel_requests_reach_the_layer_shell_peer() {
    for (name, edge) in [("top", Anchor::Top), ("bottom", Anchor::Bottom)] {
        for reserve in [false, true] {
            let (_fixture, mut state) = role_fixture(name, reserve);
            let mut events = LayerEventFixture::new(&mut state);
            events.advertise(&mut state, 42);
            assert_eq!(state.surfaces.len(), 2);
            let shell = state.layer_shell.as_ref().unwrap().id().protocol_id();
            let requests = events.requests();
            for surface in &state.surfaces {
                let role = surface.layer_surface.as_ref().unwrap().id().protocol_id();
                let wl_id = surface.surface.as_ref().unwrap().id().protocol_id();
                let panel = surface.kind == SurfaceKind::Panel;
                let horizontal = Anchor::Left | Anchor::Right;
                let (layer, anchors, height) = if panel {
                    (Layer::Top, horizontal | edge, 40)
                } else {
                    (Layer::Overlay, horizontal | Anchor::Top | Anchor::Bottom, 0)
                };
                // get_layer_surface(new_id, surface, output, layer, namespace)
                let mut seen = Vec::new();
                for (id, opcode, args) in &requests {
                    if *id == shell
                        && ZwlrLayerShellV1::interface().requests[*opcode].name
                            == "get_layer_surface"
                        && args[0] == role
                    {
                        assert_eq!(args[3], layer as u32);
                        assert_eq!(args[1], wl_id);
                        seen.push("get_layer_surface");
                    } else if *id == wl_id
                        && wl_surface::WlSurface::interface().requests[*opcode].name == "commit"
                    {
                        assert_eq!(
                            seen.len(),
                            5,
                            "incomplete placement before commit: {seen:?}"
                        );
                        seen.push("commit");
                    } else if *id == role {
                        let method = ZwlrLayerSurfaceV1::interface().requests[*opcode].name;
                        match method {
                            "set_anchor" => assert_eq!(args.as_slice(), [anchors.bits()]),
                            "set_size" => assert_eq!(args.as_slice(), [0, height]),
                            "set_exclusive_zone" => {
                                assert_eq!(args.as_slice(), [if reserve { height } else { 0 }])
                            }
                            "set_keyboard_interactivity" => assert_eq!(
                                args.as_slice(),
                                [zwlr_layer_surface_v1::KeyboardInteractivity::None as u32]
                            ),
                            _ => continue,
                        }
                        seen.push(method);
                    }
                }
                seen.sort_unstable();
                assert_eq!(
                    seen,
                    [
                        "commit",
                        "get_layer_surface",
                        "set_anchor",
                        "set_exclusive_zone",
                        "set_keyboard_interactivity",
                        "set_size"
                    ]
                );
            }
        }
    }
}
