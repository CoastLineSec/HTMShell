use super::*;
use wayland_client::protocol::wl_keyboard::{self, Event, KeyState, WlKeyboard};
use zwlr_layer_surface_v1::KeyboardInteractivity;

// Deliberately put Tab at Wayland key 2 instead of its usual physical position.
// The host must honor the compositor's keymap, not evdev positions.
const MAP: &[u8] = b"xkb_keymap {
    xkb_keycodes \"test\" {
        minimum = 8; maximum = 255;
        <TAB> = 10; <RTRN> = 11; <SPCE> = 12; <ESC> = 13; <KPEN> = 14;
    };
    xkb_types \"test\" {
        type \"ONE_LEVEL\" { modifiers = None; map[None] = Level1; };
    };
    xkb_compatibility \"test\" {};
    xkb_symbols \"test\" {
        key <TAB> { [ Tab ] }; key <RTRN> { [ Return ] };
        key <SPCE> { [ space ] }; key <ESC> { [ Escape ] };
        key <KPEN> { [ KP_Enter ] };
    };
};\0";

pub(super) const TAB: u32 = 2;
pub(super) const ENTER: u32 = 3;
const SPACE: u32 = 4;
const ESC: u32 = 5;
const KEYPAD_ENTER: u32 = 6;

pub(super) struct Keys {
    _fixture: TestPackage,
    pub(super) state: State,
    pub(super) events: LayerEventFixture,
    keyboard: WlKeyboard,
}

impl Keys {
    fn new() -> Self {
        let (fixture, mut options) = recovery_options(true, 0, 0);
        let path = fixture.0.join("shell.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        manifest["surfaces"][1]["keyboardInteractivity"] = "on-demand".into();
        std::fs::write(&path, manifest.to_string()).unwrap();
        options.manifest = ValidatedManifest::load_live(&path).unwrap();
        let mut state = State::new(
            SessionOptions::for_manifest(options).unwrap(),
            Instant::now(),
            0,
        );
        let events = LayerEventFixture::new(&mut state);
        for id in [42, 43] {
            events.advertise(&mut state, id);
        }
        for i in 0..state.surfaces.len() {
            let role = state.surfaces[i].layer_surface.clone().unwrap();
            events.configure(&mut state, &role, 1, 400, 300);
            let surface = &mut state.surfaces[i];
            surface
                .runtime
                .as_mut()
                .unwrap()
                .set_viewport(400, 300)
                .unwrap();
            surface.mapped = true;
            surface.map_state.mapped();
            surface.scheduler.mark_clean();
        }
        Self::bind(fixture, events, state)
    }

    pub(super) fn bind(fixture: TestPackage, events: LayerEventFixture, mut state: State) -> Self {
        let seat = events.registry.bind(12, 9, &events.queue.handle(), ());
        state.seat = Some(seat);
        capabilities(&mut state, &events, wl_seat::Capability::Keyboard);
        let keyboard = state
            .keyboard
            .proxy
            .clone()
            .expect("keyboard tests require libxkbcommon");
        let mut keys = Self {
            _fixture: fixture,
            state,
            events,
            keyboard,
        };
        keys.map(MAP);
        keys
    }

    fn send(&mut self, event: Event) {
        <State as Dispatch<WlKeyboard, ()>>::event(
            &mut self.state,
            &self.keyboard,
            event,
            &(),
            &self.events.connection,
            &self.events.queue.handle(),
        );
    }

    fn map(&mut self, bytes: &[u8]) {
        let path = self._fixture.0.join("test-keymap");
        std::fs::write(&path, bytes).unwrap();
        self.send(Event::Keymap {
            format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
            fd: std::fs::File::open(path).unwrap().into(),
            size: bytes.len() as u32,
        });
    }

    fn mods(&mut self, depressed: u32) {
        self.send(Event::Modifiers {
            serial: 1,
            mods_depressed: depressed,
            mods_latched: 0,
            mods_locked: 0,
            group: 0,
        });
    }

    pub(super) fn enter(&mut self, index: usize, held: &[u32]) {
        self.send(Event::Enter {
            serial: 1,
            surface: self.surface(index),
            keys: held.iter().flat_map(|key| key.to_ne_bytes()).collect(),
        });
        self.mods(0);
    }

    fn surface(&self, index: usize) -> wl_surface::WlSurface {
        self.state.surfaces[index].surface.clone().unwrap()
    }

    fn key(&mut self, key: u32, state: KeyState) {
        self.send(Event::Key {
            serial: 1,
            time: 1,
            key,
            state: WEnum::Value(state),
        });
    }

    pub(super) fn tap(&mut self, key: u32) {
        self.key(key, KeyState::Pressed);
        self.key(key, KeyState::Released);
    }

    fn counts(&self) -> [u64; 2] {
        std::array::from_fn(|i| {
            self.state.output_instances[i]
                .shared()
                .overlay_activation_count
        })
    }
}

fn capabilities(state: &mut State, events: &LayerEventFixture, caps: wl_seat::Capability) {
    let seat = state.seat.clone().unwrap();
    <State as Dispatch<wl_seat::WlSeat, ()>>::event(
        state,
        &seat,
        wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        },
        &(),
        &events.connection,
        &events.queue.handle(),
    );
}

#[test]
fn standalone_keyboard_only_closes_the_focused_card_and_does_not_follow_a_new_role() {
    let (fixture, events, mut state) = standalone::overlay::start();
    let owners: Vec<_> = state
        .output_instances
        .iter()
        .map(|g| {
            (
                g.unique_owner(TemplateKind::Panel).unwrap(),
                g.unique_owner(TemplateKind::Overlay).unwrap(),
            )
        })
        .collect();
    for (panel, _) in &owners {
        state
            .handle_manifest_action(*panel, LiveAction::ToggleOverlay)
            .unwrap();
    }
    standalone::overlay::present(&events, &mut state);
    let mut k = Keys::bind(fixture, events, state);
    let first = k.state.surface_index_by_owner(owners[0].1).unwrap();
    let second = k.state.surface_index_by_owner(owners[1].1).unwrap();
    k.tap(ESC);
    assert_eq!(k.state.manifest_actions, 2);
    k.enter(first, &[]);
    k.tap(TAB);
    k.enter(second, &[]);
    k.tap(ENTER);
    assert_eq!(k.state.manifest_actions, 2);
    k.tap(TAB);
    k.tap(ENTER);
    assert!(k.state.surfaces[first].mapped);
    assert!(!k.state.surfaces[second].mapped);
    k.state
        .handle_manifest_action(owners[1].0, LiveAction::ToggleOverlay)
        .unwrap();
    standalone::overlay::present(&k.events, &mut k.state);
    k.tap(ESC);
    assert!(k.state.surfaces[second].mapped);
    k.enter(first, &[]);
    k.tap(ESC);
    assert!(!k.state.surfaces[first].mapped);
    assert!(k.state.surfaces[second].mapped);
    assert_eq!(k.state.manifest_actions, 5);
}

#[test]
fn keyboard_closes_only_the_focused_deeply_scrolled_card() {
    let (fixture, events, state) = replacement::transformed_scroll::scrolled_cards();
    let [card, other] = [0, 1].map(|i| {
        state
            .surface_index_by_owner(state.output_instances[i].overlay_owner())
            .unwrap()
    });
    let mut k = Keys::bind(fixture, events, state);
    k.enter(card, &[]);
    k.tap(ENTER);
    assert_eq!(k.state.manifest_actions, 2);
    k.tap(TAB);
    k.tap(ENTER);
    assert_eq!(k.state.manifest_actions, 3);
    assert!(!k.state.surfaces[card].mapped && k.state.surfaces[other].mapped);
}

#[test]
fn widget_actions_keyboard_focus_is_local_and_each_new_press_closes_at_most_once() {
    let html = include_str!("../../../../../examples/widget-actions/minimal.html");
    let (fixture, events, mut state) =
        standalone::session_in(TestPackage::new("widget-keyboard"), html, true);
    for id in [41, 42] {
        events.advertise(&mut state, id);
    }
    standalone::overlay::present(&events, &mut state);
    let panels = [0, 1].map(|i| state.output_instances[i].panel_owner());
    let cards = [0, 1].map(|i| {
        state
            .surface_index_by_owner(state.output_instances[i].overlay_owner())
            .unwrap()
    });
    let show = |state: &mut State, owner| {
        state.clear_pointer_focus();
        state.pointer_focus = Some(owner);
        // Centered widget label in the 800x48 panel.
        state.pointer_move(owner, 400., 24.);
        state.pointer_button(owner, true);
        state.pointer_button(owner, false);
    };
    for panel in panels {
        show(&mut state, panel);
    }
    standalone::overlay::present(&events, &mut state);
    let mut k = Keys::bind(fixture, events, state);
    let [first, second] = cards;
    assert!(k.state.surfaces[first].mapped && k.state.surfaces[second].mapped);
    k.enter(k.state.surface_index_by_owner(panels[0]).unwrap(), &[]);
    k.tap(TAB);
    k.tap(ENTER); // Panel does not accept keyboard focus.
    k.enter(first, &[]);
    k.tap(TAB);
    k.enter(second, &[SPACE]); // Focus transfer clears the first selection.
    k.tap(ENTER);
    k.mods(1);
    k.tap(TAB);
    k.mods(0);
    k.tap(SPACE); // Already held on entry.
    assert_eq!(k.state.manifest_actions, 2);
    k.key(SPACE, KeyState::Pressed);
    k.key(SPACE, KeyState::Pressed);
    k.key(SPACE, KeyState::Released);
    assert_eq!(k.state.manifest_actions, 3);
    assert!(k.state.surfaces[first].mapped && !k.state.surfaces[second].mapped);
    k.enter(first, &[]);
    k.tap(ENTER);
    assert!(k.state.surfaces[first].mapped);
    k.tap(TAB);
    k.tap(ENTER);
    assert!(!k.state.surfaces[first].mapped);
    show(&mut k.state, panels[0]);
    standalone::overlay::present(&k.events, &mut k.state);
    k.tap(ESC);
    assert!(k.state.surfaces[first].mapped); // Released seat, new native role.
    k.enter(first, &[]);
    k.tap(ESC);
    assert!(!k.state.surfaces[first].mapped);
    assert_eq!(k.state.manifest_actions, 6);
    assert!(k.state.running);
}

#[test]
fn widget_traversal_follows_expanded_order_and_unmap_cancels_a_held_close() {
    let html = include_str!("../../../../../examples/widget-actions/minimal.html")
        .replace(
            "<p>Desktop details</p>",
            r#"<button type="button" id="first" data-htm-element="action-button"
                data-htm-action="overlay.close">First</button>
               <button type="button" id="skip" data-htm-element="action-button"
                data-htm-action="overlay.close" disabled>Skip</button>"#,
        )
        .replace(
            "</aside>",
            r#"<button type="button" id="last" data-htm-element="action-button"
                data-htm-action="overlay.close">Last</button></aside>"#,
        );
    let (fixture, events, mut state) =
        standalone::session_in(TestPackage::new("mixed-keyboard"), &html, true);
    events.advertise(&mut state, 41);
    standalone::overlay::present(&events, &mut state);
    let bar = state.output_instances[0].panel_owner();
    let card = state.output_instances[0].overlay_owner();
    let index = state.surface_index_by_owner(card).unwrap();
    let show = |state: &mut State, events: &LayerEventFixture| {
        state
            .handle_manifest_action(bar, LiveAction::ToggleOverlay)
            .unwrap();
        standalone::overlay::present(events, state);
        assert!(state.surfaces[index].mapped);
    };
    show(&mut state, &events);
    let doc = state.surfaces[index].runtime.as_ref().unwrap();
    let widget = doc
        .built_in_declarations()
        .into_iter()
        .find(|d| d.action.is_some() && !matches!(d.id.html_id.as_str(), "first" | "skip" | "last"))
        .unwrap()
        .id
        .html_id;
    let bounds = doc.element_bounds(&widget).unwrap();
    let mut k = Keys::bind(fixture, events, state);
    k.enter(index, &[]);
    // Inspect the selected route without dispatching it: every eligible
    // control would close the same card and obscure traversal order.
    for (shift, expected) in [
        (0, "first"),
        (0, widget.as_str()),
        (0, "last"),
        (0, "first"),
        (1, "last"),
        (1, widget.as_str()),
    ] {
        k.mods(shift);
        k.tap(TAB);
        let live = k.state.surfaces[index].runtime.as_mut().unwrap();
        live.keyboard_activate().unwrap();
        let Some(LiveAction::StandaloneOverlay {
            control,
            target: None,
        }) = live.take_routed_action()
        else {
            panic!("expected a local Close route");
        };
        assert_eq!(control.html_id, expected);
    }
    k.mods(0);
    let hover = |state: &mut State| {
        state.pointer_focus = Some(card);
        state.pointer_move(
            card,
            (bounds.x + bounds.width / 2.).into(),
            (bounds.y + bounds.height / 2.).into(),
        );
    };
    hover(&mut k.state);
    k.state.pointer_button(card, true);
    k.tap(ESC);
    assert!(k.state.pointer_focus.is_none());
    assert!(k.state.surfaces[index].surface.is_none());
    show(&mut k.state, &k.events);
    hover(&mut k.state);
    k.state.pointer_button(card, false);
    assert_eq!(k.state.manifest_actions, 3);
    assert!(k.state.surfaces[index].mapped);
    k.state.pointer_button(card, true);
    k.state.pointer_button(card, false);
    assert_eq!(k.state.manifest_actions, 4);
    assert!(!k.state.surfaces[index].mapped);
}

#[test]
fn keyboard_honors_opt_in_compositor_version_and_seat_capabilities() {
    let (_fixture, options) = recovery_options(true, 0, 0);
    let mut state = State::new(
        SessionOptions::for_manifest(options).unwrap(),
        Instant::now(),
        0,
    );
    let events = LayerEventFixture::new(&mut state);
    state.seat = Some(events.registry.bind(12, 9, &events.queue.handle(), ()));
    capabilities(&mut state, &events, wl_seat::Capability::Keyboard);
    assert!(state.keyboard.proxy.is_none());
    assert_eq!(
        state.keyboard_mode(SurfaceKind::Overlay, 5),
        KeyboardInteractivity::None
    );
    let k = Keys::new();
    assert_eq!(
        k.state.keyboard_mode(SurfaceKind::Panel, 5),
        KeyboardInteractivity::None
    );
    assert_eq!(
        k.state.keyboard_mode(SurfaceKind::Overlay, 3),
        KeyboardInteractivity::None
    );
    assert_eq!(
        k.state.keyboard_mode(SurfaceKind::Overlay, 4),
        KeyboardInteractivity::OnDemand
    );
}

#[test]
fn mapped_overlay_keys_use_xkb_and_one_press_per_action_on_the_focused_output() {
    let mut k = Keys::new();
    k.enter(0, &[]); // panel
    k.tap(TAB);
    k.tap(ENTER);
    assert!(k.state.surfaces.iter().all(|s| !s.scheduler.dirty()));
    k.enter(1, &[SPACE]);
    k.tap(ENTER); // no initial selection
    k.mods(1); // Shift+Tab selects last button (Update)
    k.tap(TAB);
    k.mods(0);
    assert!(k.state.surfaces[1].scheduler.dirty());
    k.tap(SPACE); // depressed before Enter
    k.mods(4); // Control
    k.tap(ENTER);
    k.mods(0);
    k.tap(15); // physical Tab is unassigned in this map
    assert_eq!(k.counts(), [0, 0]);
    k.tap(SPACE);
    k.send(Event::RepeatInfo {
        rate: 100,
        delay: 1,
    });
    k.key(ENTER, KeyState::Pressed);
    k.key(ENTER, KeyState::Pressed);
    assert_eq!(k.counts(), [2, 0]);
    k.enter(3, &[ENTER]);
    k.send(Event::Leave {
        serial: 2,
        surface: k.surface(1),
    });
    k.tap(TAB);
    k.tap(TAB);
    k.tap(ENTER);
    assert_eq!(k.counts(), [2, 0]);
    k.tap(ENTER);
    assert_eq!(k.counts(), [2, 1]);
    k.tap(ESC);
    assert!(k.state.output_instances[0].shared().overlay_open);
    assert!(!k.state.output_instances[1].shared().overlay_open);
    k.tap(TAB);
    k.tap(SPACE);
    let closed = &k.state.surfaces[3];
    assert!(!closed.mapped && closed.surface.is_none());
    assert_eq!(
        closed.scheduler.decision(true, true),
        ScheduleDecision::Idle
    );
    assert!(!closed.scheduler.frame_callback_outstanding());
    assert_eq!(k.counts(), [2, 1]);
    assert!(k.state.running);
}

#[test]
fn held_activation_never_transfers_to_a_new_selection_or_output() {
    let mut k = Keys::new();
    k.enter(1, &[]);
    k.tap(TAB); // Close
    for (key, count) in [(ENTER, 1), (KEYPAD_ENTER, 2), (SPACE, 3)] {
        k.tap(TAB); // Update
        k.key(key, KeyState::Pressed);
        assert_eq!(k.counts(), [count, 0]);
        k.tap(TAB); // Changed selection, same held key.
        k.key(key, KeyState::Pressed);
        k.key(key, KeyState::Released);
        assert_eq!(k.counts(), [count, 0]);
        assert!(k.state.surfaces[1].mapped);
    }
    k.tap(TAB);
    k.key(KEYPAD_ENTER, KeyState::Pressed);
    k.enter(3, &[KEYPAD_ENTER]);
    k.tap(TAB); // Close on the second output
    k.tap(KEYPAD_ENTER); // Spurious repeat and release
    assert_eq!(k.counts(), [4, 0]);
    assert!(k.state.surfaces[1].mapped && k.state.surfaces[3].mapped);
    k.tap(ESC);
    assert!(k.state.surfaces[1].mapped && !k.state.surfaces[3].mapped);
    k.enter(1, &[]);
    k.tap(ENTER); // Returning to the first output did not reselect Update.
    assert_eq!(k.counts(), [4, 0]);
    k.tap(ESC);
    assert!(!k.state.surfaces[1].mapped);
}

#[test]
fn leave_invalid_map_and_retired_keyboard_cannot_activate_a_selection() {
    let mut k = Keys::new();
    k.enter(1, &[]);
    k.tap(TAB);
    k.tap(TAB);
    k.map(b"not terminated");
    k.tap(ENTER);
    k.map(MAP);
    k.send(Event::Leave {
        serial: 3,
        surface: k.surface(1),
    });
    k.tap(ESC);
    k.enter(1, &[]);
    k.tap(ENTER);
    assert_eq!(k.counts(), [0, 0]);
    assert!(k.state.output_instances[0].shared().overlay_open);
    k.tap(TAB);
    k.tap(TAB);
    k.enter(0, &[]); // An ineligible surface must not retain the old focus.
    k.tap(ENTER);
    assert_eq!(k.counts(), [0, 0]);
    k.enter(1, &[]);
    k.tap(TAB);
    k.tap(TAB);
    capabilities(&mut k.state, &k.events, wl_seat::Capability::empty());
    capabilities(&mut k.state, &k.events, wl_seat::Capability::Keyboard);
    k.enter(1, &[]); // all events still use the old keyboard
    k.tap(TAB);
    k.tap(TAB);
    k.tap(ENTER);
    k.tap(ESC);
    assert_eq!(k.counts(), [0, 0]);
    assert!(k.state.output_instances[0].shared().overlay_open);
}

#[test]
fn replacement_and_output_retirement_do_not_inherit_the_keyboard_target() {
    let mut k = Keys::new();
    k.enter(1, &[]);
    k.tap(TAB);
    k.tap(TAB);
    let next = k.state.prepare_replacement().unwrap();
    k.state.commit_replacement(next).unwrap();
    k.tap(ESC); // still awaiting the first commit of the new document
    assert!(k.state.output_instances[0].shared().overlay_open);
    k.state.surfaces[1].awaiting_replacement_commit = false;
    k.tap(ENTER);
    assert_eq!(k.counts(), [0, 0]);
    k.tap(TAB);
    k.tap(TAB);
    k.tap(SPACE);
    assert_eq!(k.counts(), [1, 0]);
    k.events
        .registry_event(&mut k.state, wl_registry::Event::GlobalRemove { name: 42 });
    k.tap(ESC);
    assert_eq!(k.state.output_instances.len(), 1);
    assert!(k.state.output_instances[0].shared().overlay_open);
    assert_eq!(
        k.state.output_instances[0]
            .shared()
            .overlay_activation_count,
        0
    );
}

#[test]
#[ignore = "requires sendmsg on an isolated Unix socket pair; no compositor"]
fn keyboard_only_requests_on_demand_for_the_opted_in_overlay() {
    let mut k = Keys::new();
    let requests = k.events.requests();
    for surface in &k.state.surfaces {
        let role = surface.layer_surface.as_ref().unwrap().id().protocol_id();
        let modes: Vec<_> = requests
            .iter()
            .filter(|(id, op, _)| {
                *id == role
                    && ZwlrLayerSurfaceV1::interface().requests[*op].name
                        == "set_keyboard_interactivity"
            })
            .map(|(_, _, args)| args[0])
            .collect();
        let mode = if surface.kind == SurfaceKind::Overlay {
            KeyboardInteractivity::OnDemand
        } else {
            KeyboardInteractivity::None
        };
        assert_eq!(modes, [mode as u32]);
    }
}
