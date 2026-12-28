use super::*;
use crate::StateBindingKey::{PipeWireDefaultSinkCanSetMute, PipeWireDefaultSourceCanSetMute};

const BUTTON: &str = "<button id=sound type=button data-htm-element=action-button data-htm-action=pipewire.audio.toggle_mute data-htm-target=pipewire.default_sink>Speaker</button>";
const GRANT: &str = "<htm-action name=sound source=pipewire.audio.toggle_mute target=pipewire.default_sink></htm-action>";
const PILL: &str = "<template data-htm-component=audio-pill>
    <htm-input name=press type=action-reference required></htm-input>
    <button type=button data-htm-element=action-button data-htm-action=input:press>Audio</button>
</template>";
const USE: &str = "<htm-use component=audio-pill input-press=action:sound></htm-use>";

#[test]
fn direct_and_reusable_mute_operations_derive_only_the_authorized_guard() {
    use crate::ShellAction::{PipeWireAudioMute, PipeWireAudioToggleMute, PipeWireAudioUnmute};
    let html = format!("{PILL}{}", panel("", &format!("{GRANT}{BUTTON}{USE}")));
    for action in [
        PipeWireAudioMute,
        PipeWireAudioUnmute,
        PipeWireAudioToggleMute,
    ] {
        for (role, guard, other) in [
            (
                "pipewire.default_sink",
                PipeWireDefaultSinkCanSetMute,
                PipeWireDefaultSourceCanSetMute,
            ),
            (
                "pipewire.default_source",
                PipeWireDefaultSourceCanSetMute,
                PipeWireDefaultSinkCanSetMute,
            ),
        ] {
            let shell = read(
                &html
                    .replace("pipewire.default_sink", role)
                    .replace("pipewire.audio.toggle_mute", action.as_str()),
            )
            .unwrap();
            let surface = shell.surface("bar").unwrap();
            assert!(surface.has_standalone_controls());
            assert!(!surface.has_standalone_overlay_controls());
            assert_eq!(surface.standalone_overlay_target(), None);
            let bar = live(&shell, "bar");
            let demand = bar.pipewire_demand();
            assert!(
                demand.service
                    && demand.nodes
                    && demand.defaults
                    && demand.audio_state
                    && demand.audio_writes
            );
            assert_eq!(bar.boolean_binding_target_count(guard), 2);
            assert_eq!(bar.binding_target_count(other), 0);
            let [widget] = bar.component_action_consumers() else {
                panic!("one audio widget")
            };
            let grant = widget.action_reference().authorization();
            assert_eq!(grant.owner().surface_id(), "bar");
            assert_eq!(grant.action(), action);
            assert_eq!(grant.target().as_str(), Some(role));
            assert_eq!(grant.required_enabled_binding(), Some(guard));
        }
    }
}

#[test]
fn mute_controls_do_not_replace_openers_or_dismissal_even_when_declared_together() {
    let widget = format!("{GRANT}{USE}");
    for (audio, other) in [(BUTTON, widget.as_str()), (widget.as_str(), BUTTON)] {
        let html = |opener: &str, dismiss: &str| {
            format!(
                "{PILL}{}{}",
                panel("", &format!("{audio}{opener}")),
                overlay("", &format!("{other}{dismiss}"))
            )
        };
        let shell = read(&html(TOGGLE, CLOSE)).unwrap();
        for id in ["bar", "details"] {
            assert!(shell.surface(id).unwrap().has_standalone_overlay_controls());
            assert_eq!(
                live(&shell, id).boolean_binding_target_count(PipeWireDefaultSinkCanSetMute),
                1
            );
        }
        for opener in [String::new(), TOGGLE.replace("type=", "disabled type=")] {
            assert!(
                read(&html(&opener, CLOSE))
                    .unwrap_err()
                    .html_diagnostic()
                    .contains("overlay.toggle")
            );
        }
        for dismiss in [String::new(), CLOSE.replace("type=", "disabled type=")] {
            assert!(
                read(&html(TOGGLE, &dismiss))
                    .unwrap_err()
                    .html_diagnostic()
                    .contains("overlay.close")
            );
        }
    }
}

#[test]
fn unused_and_forwarded_mute_grants_require_no_seat_or_provider() {
    let definitions = "<template data-htm-component=inner-pill>
            <htm-input name=press type=action-reference required></htm-input>
            <span>Static</span>
        </template>
        <template data-htm-component=audio-pill>
            <htm-input name=press type=action-reference required></htm-input>
            <htm-use component=inner-pill input-press=input:press></htm-use>
        </template>";
    for consumer in ["", USE] {
        let shell = read(&format!(
            "{definitions}{}",
            panel("", &format!("{GRANT}{consumer}"))
        ))
        .unwrap();
        assert!(!shell.surface("bar").unwrap().has_standalone_controls());
        let bar = live(&shell, "bar");
        assert!(bar.component_action_consumers().is_empty());
        assert!(bar.pipewire_demand().is_empty());
    }
}

#[test]
fn mute_authorization_diagnostics_are_located_and_do_not_allow_guard_or_target_overrides() {
    for markup in [BUTTON, GRANT] {
        for role in [
            "",
            "pipewire.configured_sink",
            "pipewire.configured_source",
            "42",
            "pipewire.default_sink.extra",
        ] {
            let bad = if role.is_empty() {
                markup
                    .replace(" data-htm-target=pipewire.default_sink", "")
                    .replace(" target=pipewire.default_sink", "")
            } else {
                markup.replace("pipewire.default_sink", role)
            };
            let message = read(&panel("", &format!("\n{bad}")))
                .unwrap_err()
                .html_diagnostic();
            for expected in [
                "desktop.html: 2:",
                "#bar",
                "pipewire.default_sink",
                "pipewire.default_source",
                role,
            ] {
                assert!(message.contains(expected), "{message}");
            }
        }
        for operation in [
            "pipewire.audio.set_volume",
            "pipewire.audio.toggle",
            "power_profile.set_balanced",
        ] {
            let bad = markup.replace("pipewire.audio.toggle_mute", operation);
            let message = read(&panel("", &format!("\n{bad}")))
                .unwrap_err()
                .html_diagnostic();
            assert!(
                message.contains("desktop.html: 2:")
                    && message.contains(operation)
                    && message.contains("pipewire.audio.toggle_mute"),
                "{message}"
            );
        }
    }
    for bad in [
        GRANT.replace("name=sound", "name=sound enabled=true"),
        GRANT.replace("name=sound", "name=sound parameter=1"),
        BUTTON.replace(
            "id=sound",
            "id=sound data-htm-enabled-bind=pipewire.default_sink.can_set_mute",
        ),
        BUTTON.replace("id=sound", "id=sound data-htm-parameter=1"),
    ] {
        let message = read(&panel("", &format!("\n{bad}")))
            .unwrap_err()
            .html_diagnostic();
        assert!(
            message.contains("desktop.html: 2:")
                && (message.contains("availability") || message.contains("parameters")),
            "{message}"
        );
    }
    let bad = PILL.replace(
        "input:press",
        "input:press data-htm-target=pipewire.default_source",
    );
    let message = read(&format!("{bad}{}", panel("", &format!("{GRANT}{USE}"))))
        .unwrap_err()
        .html_diagnostic();
    assert!(
        message.contains("desktop.html") && message.contains("data-htm-target"),
        "{message}"
    );
}

#[test]
fn audio_reload_requires_exact_operation_and_role_but_allows_style_changes() {
    let fixture = Fixture::new();
    let path = fixture.root.join("desktop.html");
    for (actions, definitions) in [(BUTTON.to_owned(), ""), (format!("{GRANT}{USE}"), PILL)] {
        let html = format!("{definitions}{}", panel("", &actions));
        fs::write(&path, &html).unwrap();
        let initial = ValidatedManifest::load_html(&path).unwrap();
        for edit in [
            html.replace("pipewire.default_sink", "pipewire.default_source"),
            html.replace("toggle_mute", "mute"),
            html.replace("toggle_mute", "unmute"),
        ] {
            fs::write(&path, edit).unwrap();
            ValidatedManifest::load_html(&path).unwrap();
            let message = initial.prepare_replacement().unwrap_err().html_diagnostic();
            assert!(
                message.contains("restart") && message.contains("#bar"),
                "{message}"
            );
        }
        fs::write(
            &path,
            html.replace("type=button", "type=button class=purple"),
        )
        .unwrap();
        initial.prepare_replacement().unwrap();
    }
}

#[test]
fn disabled_audio_controls_share_the_file_limit_and_reserve_input_for_reload() {
    let panel = panel("", &format!("{GRANT}{}", USE.repeat(63)));
    let html =
        format!("{PILL}{panel}{}", footer(BUTTON)).replace("type=button", "disabled type=button");
    let shell = read(&html).unwrap();
    for id in ["bar", "status"] {
        assert!(shell.surface(id).unwrap().has_standalone_controls());
        assert!(!shell.surface(id).unwrap().has_standalone_overlay_controls());
    }
    let error = read(&html.replacen(USE, &USE.repeat(2), 1)).unwrap_err();
    assert!(
        error
            .html_diagnostic()
            .contains("at most 64 action buttons")
    );
}
