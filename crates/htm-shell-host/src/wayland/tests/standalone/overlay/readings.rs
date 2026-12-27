//! The only real connection here is the fixture's isolated Wayland socket.
//! Both service sources are seeded before admitting any output.
use super::*;

const SHELL: &str = r#"<!doctype html><style>
body {margin:0}
header {height:48px}
button {display:block; width:90px; height:32px}
aside {width:310px;height:200px;overflow:hidden; background:navy}
#charge, #power, #output, #muted {display:block; height:22px}
</style>
<header id="bar" data-htm-surface="panel" data-htm-thickness="48">
  <div id="indicator" data-htm-element="state-token" data-htm-bind="battery.status">
    <button id="open" type="button" data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="card">Show</button>
  </div>
</header>
<footer id="stable" data-htm-surface="panel" data-htm-edge="bottom">Unaffected</footer>
<aside id="card" data-htm-surface="overlay">
  <div id="battery" data-htm-element="state-token" data-htm-bind="battery.status">
    <span id="power" data-htm-element="state-text" data-htm-bind="battery.status"></span>
    <data id="charge" data-htm-element="state-value" data-htm-bind="battery.percentage" data-htm-format="percent"></data>
    <data id="output" data-htm-element="state-value" data-htm-bind="pipewire.default_sink.volume" data-htm-format="percent"></data>
    <span id="muted" data-htm-element="state-token" data-htm-bind="pipewire.default_sink.mute_state"></span>
    <p id="device" data-htm-element="state-text" data-htm-bind="pipewire.default_sink.description"></p>
    <button id="close" type="button" data-htm-element="action-button" data-htm-action="overlay.close">Close</button>
  </div>
</aside>"#;

fn start_readings(css: &str) -> (TestPackage, LayerEventFixture, State) {
    let html = SHELL.replace("</style>", &format!("{css}</style>"));
    start_html(&html)
}

fn start_html(html: &str) -> (TestPackage, LayerEventFixture, State) {
    let (fixture, events, mut state) = session_with_controls(html, true);
    state.battery.set_modeled_charge(Some(true), Some(55));
    state.pipewire = PipeWireSource::modeled_default_sink("Speakers", 1.25, false);
    events.advertise(&mut state, 41);
    events.advertise(&mut state, 42);
    present(&events, &mut state);
    (fixture, events, state)
}

fn change(state: &mut State, present: Option<bool>, percentage: Option<u8>) {
    state.battery.set_modeled_charge(present, percentage);
    state.fanout_battery_snapshot(&state.battery.current_snapshot().clone());
}

fn live(state: &State, owner: u64) -> &LiveDocument {
    surface(state, owner).runtime.as_ref().unwrap()
}

#[test]
fn disabled_secondary_toggle_allows_widget_reload_but_css_hidden_enabled_toggle_rejects() {
    let html = SHELL
        .replace(
            "</style>",
            r#"</style>
        <template data-htm-component="sound-level">
          <htm-input name="level" type="state-reference" value-type="number" required></htm-input>
          <data data-htm-element="state-value" data-htm-bind="input.level"></data>
        </template>"#,
        )
        .replace(
            "Unaffected",
            r#"<htm-state name="vol" source="pipewire.default_sink.volume"></htm-state>
        <htm-use component="sound-level" input-level="state:vol"></htm-use>
        <button disabled id="secondary" type="button" data-htm-element="action-button"
          data-htm-action="overlay.toggle" data-htm-target="card">Details</button>"#,
        );
    let (fixture, events, mut state) = start_html(&html);
    let key = state.output_instances[0].key;
    let card = owner(&state, key, "card");
    let footer = owner(&state, key, "stable");
    let bar = owner(&state, key, "bar");
    click(&mut state, bar, "open");
    present(&events, &mut state);
    let entry = fixture.0.join("desktop.html");
    let edited = html.replace(">Details<", ">Show<");
    std::fs::write(&entry, &edited).unwrap();
    let next = state.prepare_replacement().unwrap();
    state.commit_replacement(next).unwrap();
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    assert_eq!(
        live(&state, footer).element_text("secondary").unwrap(),
        "Show"
    );
    let retained = live(&state, footer).document_identity();
    std::fs::write(
        entry,
        edited.replace("button disabled", "button style=\"display:none\""),
    )
    .unwrap();
    let Err(error) = state.prepare_replacement() else {
        panic!("an enabled but unreachable opener must still reject");
    };
    assert!(
        error.to_string().contains("enabled overlay.toggle"),
        "{error}"
    );
    assert_eq!(live(&state, footer).document_identity(), retained);
    assert!(surface(&state, card).mapped);
}

#[test]
fn zero_unknown_disconnection_and_reconnection_preserve_documents_and_independent_demand() {
    let (_fixture, events, mut state) = start_readings("");
    let key = state.output_instances[0].key;
    let other = state.output_instances[1].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "card");
    let retained = owner(&state, other, "card");
    let stable = owner(&state, key, "stable");
    let identity = live(&state, card).document_identity();
    assert_eq!(state.battery.upower_subscriber_count(), 4);
    assert_eq!(state.battery.profile_subscriber_count(), 0);
    assert_eq!(live(&state, card).element_text("output").unwrap(), "125%");
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    let old = state.battery.current_snapshot().clone();
    for (present_device, level, label, status) in [
        (Some(true), Some(0), "0%", "Discharging"),
        (Some(true), None, "—", "Discharging"),
        (Some(false), Some(0), "—", "No battery"),
        (None, None, "—", "Battery unavailable"),
        (Some(true), Some(76), "76%", "Discharging"),
    ] {
        change(&mut state, present_device, level);
        for owner in [card, retained] {
            assert_eq!(live(&state, owner).element_text("charge").unwrap(), label);
            assert_eq!(live(&state, owner).element_text("power").unwrap(), status);
        }
        assert!(!surface(&state, stable).scheduler.dirty());
        assert!(!surface(&state, retained).scheduler.dirty());
        // The private socket has no compositor to issue wl_buffer.release.
        for s in &mut state.surfaces {
            s.pool.release(1);
        }
        present(&events, &mut state);
        assert!(!surface(&state, card).scheduler.dirty());
        assert!(surface(&state, card).mapped);
        assert_eq!(live(&state, card).document_identity(), identity);
    }
    let before = live(&state, card).measurements().resolve_count;
    change(&mut state, Some(true), Some(76));
    state.fanout_battery_snapshot(&old);
    assert!(!surface(&state, card).scheduler.dirty());
    assert_eq!(live(&state, card).measurements().resolve_count, before);
    assert_eq!(live(&state, card).element_text("charge").unwrap(), "76%");
    state.pipewire.update_modeled_sink("Speakers", 0., true);
    state.fanout_current_pipewire_snapshot();
    assert_eq!(live(&state, card).element_text("output").unwrap(), "0%");
    assert_eq!(
        live(&state, card).element_state_token("muted").unwrap(),
        "muted"
    );
    assert!(!surface(&state, bar).scheduler.dirty());
    assert_eq!(surface(&state, stable).summary.frames_committed, 1);
    assert_eq!(surface(&state, retained).summary.frames_committed, 0);
    assert!(surface(&state, retained).surface.is_none());
    remove(&events, &mut state, other);
    assert_eq!(state.battery.upower_subscriber_count(), 2);
    remove(&events, &mut state, key);
    assert_eq!(state.battery.upower_subscriber_count(), 0);
    assert!(state.surfaces.is_empty());
}

#[test]
fn long_device_name_dismisses_only_the_open_card_and_rechecks_on_reopen() {
    let (_fixture, events, mut state) = start_readings("");
    let key = state.output_instances[0].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "card");
    let other = owner(&state, state.output_instances[1].key, "card");
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    let generation = surface(&state, card).role_generation;
    press(&mut state, card, "close");
    let description = "A very long multi-channel device name ".repeat(6);
    state
        .pipewire
        .update_modeled_sink(&description, 1.25, false);
    state.fanout_current_pipewire_snapshot();
    assert_eq!(
        live(&state, card).element_text("device").unwrap(),
        description
    );
    assert!(!surface(&state, card).desired_mapped);
    assert!(surface(&state, card).surface.is_none());
    assert!(state.pointer_focus.is_none());
    assert_eq!(state.manifest_actions, 1);
    assert_eq!(surface(&state, other).summary.frames_committed, 0);
    // A failed re-open cannot present the too-tall layout.
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).surface.is_none());
    assert_eq!(surface(&state, card).summary.frames_committed, 1);
    state.pipewire.update_modeled_sink("OK", 0.4, false);
    state.fanout_current_pipewire_snapshot();
    assert!(!surface(&state, card).scheduler.dirty());
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    assert!(surface(&state, card).role_generation > generation);
    assert_eq!(live(&state, card).element_text("device").unwrap(), "OK");
    state.pointer_button(card, false);
    assert!(surface(&state, card).mapped);
    click(&mut state, card, "close");
    assert!(surface(&state, card).surface.is_none());
}

#[test]
fn token_css_can_suspend_a_pressed_opener_then_recover_without_activating_it() {
    let (_fixture, events, mut state) =
        start_readings(r#"#indicator[data-htm-state="absent"] button{display:none}"#);
    let key = state.output_instances[0].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "card");
    press(&mut state, bar, "open");
    change(&mut state, Some(false), None);
    assert!(live(&state, bar).validate_standalone_input().is_err());
    assert!(live(&state, bar).pointer_position().is_none());
    present(&events, &mut state);
    assert!(state.running);
    assert!(!surface(&state, bar).presentation_failed);
    change(&mut state, Some(true), Some(31));
    assert!(live(&state, bar).validate_standalone_input().is_ok());
    state.pointer_button(bar, false);
    assert_eq!(state.manifest_actions, 0);
    assert!(!surface(&state, card).desired_mapped);
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    assert_eq!(live(&state, card).element_text("charge").unwrap(), "31%");
}

#[test]
fn pointer_only_token_changes_publish_suspended_and_restored_panel_masks() {
    // The bar has only a token, no changing text or paint. Its compositor
    // region must still change in both directions, even at a stationary pointer.
    let (_fixture, events, mut state) = start_readings(
        r#"#indicator[data-htm-state="absent"] button,
           #indicator[data-htm-state="unavailable"] button {pointer-events:none}"#,
    );
    let key = state.output_instances[0].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "card");
    for (available, status, frames, reachable) in [
        (Some(false), "absent", 2, false),
        // Different token but identical empty mask: no extra frame.
        (None, "unavailable", 2, false),
        (Some(true), "discharging", 3, true),
    ] {
        change(&mut state, available, Some(55));
        for s in &mut state.surfaces {
            s.pool.release(1);
        }
        present(&events, &mut state);
        for group in &state.output_instances {
            let panel = surface(&state, owner(&state, group.key, "bar"));
            let runtime = panel.runtime.as_ref().unwrap();
            assert_eq!(runtime.element_state_token("indicator").unwrap(), status);
            assert_eq!(runtime.validate_standalone_input().is_ok(), reachable);
            assert_eq!(panel.summary.frames_committed, frames, "{status}");
            assert_eq!(panel.summary.frame_callbacks, frames);
            assert!(!panel.scheduler.dirty());
            assert!(!panel.scheduler.frame_callback_outstanding());
        }
        assert_eq!(surface(&state, card).summary.frames_committed, 0);
    }
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
}

#[test]
fn pointer_only_changes_can_remove_one_opener_without_suspending_the_other() {
    let html = SHELL.replace(
        "</style>",
        r#"#indicator{display:flex}
           #indicator[data-htm-state="absent"] #open{pointer-events:none}</style>"#,
    ).replace(
        "Show</button>",
        r#"Show</button>
           <button id="more" type="button" data-htm-element="action-button" data-htm-action="overlay.toggle" data-htm-target="card">More</button>"#,
    );
    let (_fixture, events, mut state) = start_html(&html);
    let key = state.output_instances[0].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "card");
    change(&mut state, Some(false), None);
    present(&events, &mut state);
    assert!(live(&state, bar).validate_standalone_input().is_ok());
    assert_eq!(surface(&state, bar).summary.frames_committed, 2);
    click(&mut state, bar, "open");
    assert!(!surface(&state, card).desired_mapped);
    click(&mut state, bar, "more");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    assert_eq!(state.manifest_actions, 1);
}

#[test]
fn pointer_only_hover_cannot_strand_close_after_a_reading() {
    let (_fixture, events, mut state) = start_readings(
        r#"#battery[data-htm-state="discharging"] #power:hover ~ #close {pointer-events:none}"#,
    );
    let key = state.output_instances[0].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "card");
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    assert!(live(&state, card).validate_standalone_input().is_ok());
    let bounds = live(&state, card).element_bounds("power").unwrap();
    state.pointer_focus = Some(card);
    state.pointer_move(
        card,
        (bounds.x + bounds.width / 2.0).into(),
        (bounds.y + bounds.height / 2.0).into(),
    );
    assert!(live(&state, card).validate_standalone_input().is_err());
    present(&events, &mut state);
    assert!(state.running && state.pointer_focus.is_none());
    assert!(surface(&state, card).surface.is_none());
    assert_eq!(surface(&state, card).summary.frames_committed, 1);
    assert_eq!(state.manifest_actions, 1);
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    click(&mut state, card, "close");
    assert!(surface(&state, card).surface.is_none());
}

#[test]
fn token_css_cannot_strand_a_card_even_during_an_outstanding_frame() {
    let (_fixture, events, mut state) =
        start_readings(r#"#battery[data-htm-state="unavailable"] button{visibility:hidden}"#);
    let key = state.output_instances[0].key;
    let bar = owner(&state, key, "bar");
    let card = owner(&state, key, "card");
    click(&mut state, bar, "open");
    present(&events, &mut state);
    change(&mut state, Some(true), Some(21));
    state.maybe_render_all(&events.queue.handle()).unwrap();
    assert!(surface(&state, card).scheduler.frame_callback_outstanding());
    let role = surface(&state, card).role_generation;
    change(&mut state, None, None);
    assert!(state.running);
    assert!(surface(&state, card).surface.is_none());
    assert!(!surface(&state, card).scheduler.frame_callback_outstanding());
    state.on_frame_done(card, role);
    assert!(!surface(&state, card).scheduler.dirty());
    assert_eq!(live(&state, card).element_text("charge").unwrap(), "—");
    change(&mut state, Some(true), Some(0));
    assert!(!surface(&state, card).scheduler.dirty());
    click(&mut state, bar, "open");
    present(&events, &mut state);
    assert!(surface(&state, card).mapped);
    assert_eq!(live(&state, card).element_text("charge").unwrap(), "0%");
}
