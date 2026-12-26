use super::*;
use wayland_client::protocol::wl_keyboard::{self, Event, KeyState, WlKeyboard};
use zwlr_layer_surface_v1::KeyboardInteractivity;

// Deliberately put Tab at Wayland key 2 instead of its usual physical position.
// The host must honor the compositor's keymap, not evdev positions.
const MAP: &[u8] = b"xkb_keymap {
    xkb_keycodes \"test\" {
        minimum = 8; maximum = 255;
        <TAB> = 10; <RTRN> = 11; <SPCE> = 12; <ESC> = 13;
    };
    xkb_types \"test\" {
        type \"ONE_LEVEL\" { modifiers = None; map[None] = Level1; };
    };
    xkb_compatibility \"test\" {};
    xkb_symbols \"test\" {
        key <TAB> { [ Tab ] }; key <RTRN> { [ Return ] };
        key <SPCE> { [ space ] }; key <ESC> { [ Escape ] };
    };
};\0";

const TAB: u32 = 2;
const ENTER: u32 = 3;
const SPACE: u32 = 4;
const ESC: u32 = 5;

struct Keys {
    _fixture: TestPackage,
    state: State,
    events: LayerEventFixture,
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

    fn bind(fixture: TestPackage, events: LayerEventFixture, mut state: State) -> Self {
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

    fn enter(&mut self, index: usize, held: &[u32]) {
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

    fn tap(&mut self, key: u32) {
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
