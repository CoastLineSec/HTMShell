//! Real libdbus traffic to a disposable peer. No connection to the system bus,
//! environment address override, daemon activation or real power management.
use super::*;
use dbus::{
    Message, MessageType,
    arg::{PropMap, Variant},
    channel::Channel,
};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::Duration,
};

const NAME: &str = "org.freedesktop.UPower.PowerProfiles";
const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
const PROPS: &str = "org.freedesktop.DBus.Properties";

struct Bus(Child);
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn daemon() -> (Bus, String) {
    let mut bus = Bus(Command::new("dbus-daemon")
        .args([
            "--session",
            "--nofork",
            "--address=unix:tmpdir=/tmp",
            "--print-address=1",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap());
    let address = BufReader::new(bus.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    assert!(address.starts_with("unix:") && !address.contains(';'));
    (bus, address)
}

fn pump(state: &mut State) {
    state.handle_battery_bus_ready();
    state.handle_battery_deadline_ready();
    assert!(state.running && state.failure.is_none());
}

fn until(state: &mut State, condition: impl Fn(&State) -> bool) {
    let start = Instant::now();
    while !condition(state) {
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "private bus: {:?}",
            state.battery.summary()
        );
        pump(state);
        std::thread::sleep(Duration::from_millis(2));
    }
}

struct Peer(Channel);
impl Peer {
    fn acquire(address: &str) -> Self {
        let mut c = Channel::open_private(address).unwrap();
        c.register().unwrap();
        let request = Message::new_method_call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
        )
        .unwrap()
        .append2(NAME, 7u32);
        let reply = c
            .send_with_reply_and_block(request, Duration::from_secs(2))
            .unwrap();
        assert_eq!(reply.read1::<u32>().unwrap(), 1);
        Self(c)
    }
    fn send(&self, msg: Message) {
        self.0.send(msg).unwrap();
        self.0.flush();
    }
    fn next(&self, state: &mut State, method: &str) -> Message {
        let start = Instant::now();
        loop {
            pump(state);
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "missing {method}: {:?}",
                state.battery.summary()
            );
            self.0.read_write(Some(Duration::from_millis(2))).unwrap();
            while let Some(msg) = self.0.pop_message() {
                if msg.msg_type() != MessageType::MethodCall {
                    continue;
                }
                assert_eq!(
                    msg.destination().unwrap().to_string(),
                    self.0.unique_name().unwrap()
                );
                assert_eq!(msg.path().unwrap().to_string(), PATH);
                assert_eq!(msg.interface().unwrap().to_string(), PROPS);
                assert_eq!(msg.member().unwrap().to_string(), method);
                return msg;
            }
        }
    }
    fn selection(&self, state: &mut State, choice: PowerProfile) -> Message {
        let req = self.next(state, "Set");
        let (iface, key, value) = req.read3::<String, String, Variant<String>>().unwrap();
        assert_eq!(
            (iface.as_str(), key.as_str(), value.0.as_str()),
            (NAME, "ActiveProfile", choice.wire())
        );
        eprintln!(
            "private peer {} received ActiveProfile={}",
            self.0.unique_name().unwrap(),
            choice.wire()
        );
        req
    }
    fn properties(&self, state: &mut State, current: PowerProfile, choices: &[PowerProfile]) {
        let read = self.next(state, "GetAll");
        assert_eq!(read.read1::<String>().unwrap(), NAME);
        self.send(read.method_return().append1(properties(current, choices)));
        until(state, |s| {
            s.battery.current_snapshot().profiles.current == current
                && s.battery.profile_guards().map(|g| g.is_some())
                    == [PowerSaver, Balanced, Performance].map(|p| choices.contains(&p))
        });
    }
    fn external(&self, state: &mut State, current: PowerProfile, choices: &[PowerProfile]) {
        self.send(
            Message::new_signal(PATH, PROPS, "PropertiesChanged")
                .unwrap()
                .append3(NAME, properties(current, choices), Vec::<String>::new()),
        );
        self.properties(state, current, choices);
    }
}

fn properties(active: PowerProfile, choices: &[PowerProfile]) -> PropMap {
    let mut props = PropMap::new();
    let rows: Vec<_> = choices
        .iter()
        .map(|c| {
            let mut row = PropMap::new();
            row.insert("Profile".into(), Variant(Box::new(c.wire().to_owned())));
            row
        })
        .collect();
    props.insert(
        "ActiveProfile".into(),
        Variant(Box::new(active.wire().to_owned())),
    );
    props.insert("Profiles".into(), Variant(Box::new(rows)));
    props.insert(
        "PerformanceDegraded".into(),
        Variant(Box::new("high-operating-temperature".to_owned())),
    );
    let mut hold = PropMap::new();
    for (key, value) in [
        ("Profile", "balanced"),
        ("ApplicationId", "example.player"),
        ("Reason", "Playback"),
    ] {
        hold.insert(key.into(), Variant(Box::new(value.to_owned())));
    }
    props.insert("ActiveProfileHolds".into(), Variant(Box::new(vec![hold])));
    props
}

#[test]
#[ignore = "requires dbus-daemon and isolated Unix sockets; never uses the system bus"]
fn private_profiles_wire_contract_ownership_and_readback() {
    let (_bus, address) = daemon();
    let (_pkg, events, mut state) = start(DESKTOP, PowerService::private_bus(address.clone()));
    let [a, b] = [0, 1].map(|i| state.output_instances[i].panel_owner());
    until(&mut state, |s| {
        s.battery.summary().messages_drained >= 7 && s.battery.deadline_fd().is_none()
    });
    assert_eq!(state.battery.profile_guards(), [None; 3]);
    let peer = Peer::acquire(&address);
    peer.properties(&mut state, Balanced, ALL);
    let profiles = &state.battery.current_snapshot().profiles;
    assert_eq!(profiles.holds.len(), 1);
    assert_eq!(profiles.holds[0].profile, Balanced);
    assert_eq!(profiles.holds[0].application_id, "example.player");
    assert_eq!(profiles.holds[0].reason, "Playback");
    assert_eq!(
        profiles.degradation,
        crate::PerformanceDegradationReason::HighTemperature
    );
    let [card, other] = open_both(&events, &mut state);
    for supported in [&ALL[1..], &[PowerSaver, Performance][..], &ALL[..2], &[]] {
        peer.external(&mut state, Balanced, supported);
        drain(&events, &mut state);
        // Audio and Details are independent of all three profile buttons.
        assert_eq!(
            frame(&mut state, a).input_regions.len(),
            supported.len() + 2
        );
    }
    peer.external(&mut state, Balanced, ALL);
    drain(&events, &mut state);
    hover(&mut state, a, "fast");
    state.pointer_button(a, true);
    let old = state.battery.profile_guards();
    let replacement = Peer::acquire(&address);
    replacement.properties(&mut state, Balanced, ALL);
    assert_ne!(state.battery.profile_guards(), old);
    state.pointer_button(a, false);
    assert_eq!(state.battery.summary().profile_requests, 0);
    drop(peer);
    let peer = replacement;

    click(&mut state, a, "fast");
    let first = peer.selection(&mut state, Performance);
    click(&mut state, b, "fast");
    click(&mut state, other, "save");
    click(&mut state, other, "dismiss");
    peer.send(first.method_return());
    let read = peer.next(&mut state, "GetAll");
    assert_eq!(live(&state, b).element_text("current").unwrap(), "Balanced");
    assert_eq!(
        live(&state, a).element_state_token("fast").unwrap(),
        "pending"
    );
    peer.send(read.method_return().append1(properties(Performance, ALL)));
    until(&mut state, |s| {
        s.battery.current_snapshot().profiles.current == Performance
    });
    assert_eq!(state.battery.summary().profile_requests, 1);
    assert_eq!(
        live(&state, card).element_text("reading").unwrap(),
        "Performance"
    );
    assert_eq!(
        live(&state, other).element_text("reading").unwrap(),
        "Performance"
    );

    click(&mut state, card, "save");
    let second = peer.selection(&mut state, PowerSaver);
    click(&mut state, b, "normal");
    peer.send(second.method_return());
    peer.properties(&mut state, PowerSaver, ALL);
    let third = peer.selection(&mut state, Balanced);
    peer.send(third.method_return());
    peer.properties(&mut state, Balanced, ALL);
    assert_eq!(state.battery.summary().profile_requests, 3);
    click(&mut state, a, "fast");
    let denied = peer.selection(&mut state, Performance);
    peer.send(denied.error(
        &"org.freedesktop.DBus.Error.AccessDenied".into(),
        c"Not permitted",
    ));
    until(&mut state, |s| {
        live(s, a).element_state_token("fast").unwrap() == "failed"
    });
    assert_eq!(live(&state, a).element_text("current").unwrap(), "Balanced");
    click(&mut state, b, "fast");
    let different = peer.selection(&mut state, Performance);
    peer.send(different.method_return());
    peer.properties(&mut state, PowerSaver, ALL);
    assert_eq!(
        live(&state, b).element_state_token("fast").unwrap(),
        "failed"
    );
    assert_eq!(
        live(&state, a).element_text("current").unwrap(),
        "Power saver"
    );

    click(&mut state, b, "normal");
    let missing = peer.selection(&mut state, Balanced);
    peer.send(missing.method_return());
    let confirmation = peer.next(&mut state, "GetAll");
    peer.send(confirmation.method_return().append1(PropMap::new()));
    until(&mut state, |s| {
        !s.battery.current_snapshot().profiles.available
    });
    peer.external(&mut state, Balanced, ALL);
    assert_eq!(state.battery.summary().profile_requests, 6);
    drop(peer);
    until(&mut state, |s| s.battery.profile_guards() == [None; 3]);
    let peer = Peer::acquire(&address);
    peer.properties(&mut state, Balanced, ALL);
    drain(&events, &mut state);
    click(&mut state, a, "fast");
    let late = peer.selection(&mut state, Performance);
    click(&mut state, card, "save");
    peer.send(late.method_return());
    let read = peer.next(&mut state, "GetAll");
    until(&mut state, |s| s.battery.summary().request_timeouts == 1);
    peer.send(read.method_return().append1(properties(Performance, ALL)));
    peer.properties(&mut state, Performance, ALL);
    assert_eq!(state.battery.summary().profile_requests, 7);
    click(&mut state, b, "normal");
    let fresh = peer.selection(&mut state, Balanced);
    peer.send(fresh.method_return());
    peer.properties(&mut state, Balanced, ALL);
    assert_eq!(state.battery.summary().profile_requests, 8);
    drain(&events, &mut state);
    assert!(state.pipewire.modeled_mute_writes().is_empty());
}

#[test]
#[ignore = "requires dbus-daemon and isolated Unix sockets; never uses the system bus"]
fn only_a_fresh_read_from_the_original_service_can_confirm_a_selection() {
    let (_bus, address) = daemon();
    let peer = Peer::acquire(&address);
    let (_pkg, events, mut state) = start(DESKTOP, PowerService::private_bus(address.clone()));
    peer.properties(&mut state, Balanced, ALL);
    drain(&events, &mut state);
    let bar = state.output_instances[0].panel_owner();
    click(&mut state, bar, "fast");
    let set = peer.selection(&mut state, Performance);

    // A signal refresh is outstanding when the service acknowledges Set.
    peer.send(
        Message::new_signal(PATH, PROPS, "PropertiesChanged")
            .unwrap()
            .append3(NAME, properties(Balanced, ALL), Vec::<String>::new()),
    );
    let old = peer.next(&mut state, "GetAll");
    peer.send(set.method_return());
    let fresh = peer.next(&mut state, "GetAll");
    assert_eq!(fresh.read1::<String>().unwrap(), NAME);
    let received = state.battery.summary().messages_drained;
    peer.send(old.method_return().append1(properties(Performance, ALL)));
    until(&mut state, |s| {
        s.battery.summary().messages_drained > received
    });
    assert_eq!(
        live(&state, bar).element_text("current").unwrap(),
        "Balanced"
    );
    assert_eq!(
        live(&state, bar).element_state_token("fast").unwrap(),
        "pending"
    );
    peer.send(fresh.method_return().append1(properties(Performance, ALL)));
    until(&mut state, |s| {
        s.battery.current_snapshot().profiles.current == Performance
    });
    assert_eq!(state.battery.summary().profile_requests, 1);

    // Replace the owner after the next Set and before its confirmation.
    click(&mut state, bar, "normal");
    let set = peer.selection(&mut state, Balanced);
    peer.send(set.method_return());
    let obsolete = peer.next(&mut state, "GetAll");
    click(&mut state, bar, "fast");
    let guards = state.battery.profile_guards();
    let replacement = Peer::acquire(&address);
    replacement.properties(&mut state, Performance, ALL);
    assert_ne!(state.battery.profile_guards(), guards);
    let received = state.battery.summary().messages_drained;
    peer.send(obsolete.method_return().append1(properties(Balanced, ALL)));
    until(&mut state, |s| {
        s.battery.summary().messages_drained > received
    });
    assert_eq!(
        live(&state, bar).element_text("current").unwrap(),
        "Performance"
    );
    assert_eq!(state.battery.summary().profile_requests, 2);
}
