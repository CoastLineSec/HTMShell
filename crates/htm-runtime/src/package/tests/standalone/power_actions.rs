use super::*;
use crate::ShellAction::{
    PowerProfileSetBalanced, PowerProfileSetPerformance, PowerProfileSetPowerSaver,
};
use crate::StateBindingKey::{PowerProfileAvailability, PowerProfilePerformanceAvailable};

const CHOICE: &str = "<button id=save type=button data-htm-element=action-button data-htm-action=power_profile.set_power_saver>Save</button>";
const GRANT: &str = "<htm-action name=save source=power_profile.set_power_saver></htm-action>";
const WIDGET: &str = "<template data-htm-component=profile-button>
    <htm-input name=press type=action-reference required></htm-input>
    <button type=button data-htm-element=action-button data-htm-action=input:press>Save</button>
</template>";
const USE: &str = "<htm-use component=profile-button input-press=action:save></htm-use>";

#[test]
fn fixed_profile_choices_derive_guards_for_direct_inline_and_card_buttons() {
    for (operation, key) in [
        (PowerProfileSetPowerSaver, PowerProfileAvailability),
        (PowerProfileSetBalanced, PowerProfileAvailability),
        (PowerProfileSetPerformance, PowerProfilePerformanceAvailable),
    ] {
        let html = format!(
            "{WIDGET}{}{}",
            panel("", &format!("{GRANT}{CHOICE}{USE}{TOGGLE}")),
            overlay("", &format!("{GRANT}{USE}{CLOSE}"))
        );
        let shell =
            read(&html.replace("power_profile.set_power_saver", operation.as_str())).unwrap();
        for (id, count) in [("bar", 2), ("details", 1)] {
            let doc = live(&shell, id);
            assert_eq!(doc.boolean_binding_target_count(key), count);
            assert!(doc.pipewire_demand().is_empty());
            let [button] = doc.component_action_consumers() else {
                panic!("expected one profile widget")
            };
            let grant = button.action_reference().authorization();
            assert_eq!(grant.owner().surface_id(), id);
            assert_eq!(grant.target().as_str(), None);
            assert_eq!(grant.action(), operation);
            assert_eq!(grant.required_enabled_binding(), Some(key));
        }
    }
}

#[test]
fn unused_and_forwarded_profile_grants_do_not_activate_controls_or_services() {
    let defs = "<template data-htm-component=static-label>
        <htm-input name=operation type=action-reference required></htm-input>
        <span>Label</span>
    </template>
    <template data-htm-component=profile-button>
        <htm-input name=press type=action-reference required></htm-input>
        <htm-use component=static-label input-operation=input:press></htm-use>
    </template>";
    for content in ["", USE] {
        let shell = read(&format!(
            "{defs}{}",
            panel("", &format!("{GRANT}{content}"))
        ))
        .unwrap();
        assert!(!shell.surface("bar").unwrap().has_standalone_controls());
        let doc = live(&shell, "bar");
        assert!(doc.component_action_consumers().is_empty());
        assert_eq!(doc.measurements().binding_count, 0);
        assert_eq!(doc.binding_target_count(PowerProfileAvailability), 0);
    }
}

#[test]
fn profile_authority_never_comes_from_a_target_a_reading_or_a_widget() {
    for (markup, key) in [(CHOICE, "data-htm-target"), (GRANT, "target")] {
        for value in ["", "=''", "=performance", "=power-saver"] {
            let bad = markup.replacen('>', &format!(" {key}{value}>"), 1);
            let error = read(&panel("", &format!("\n{bad}")))
                .unwrap_err()
                .html_diagnostic();
            for part in [
                "desktop.html: 2:",
                "#bar",
                "power_profile.set_power_saver",
                "remove",
                key,
            ] {
                assert!(error.contains(part), "{error}");
            }
        }
        let bad = markup.replace("set_power_saver", "set_custom");
        assert!(
            read(&panel("", &bad))
                .unwrap_err()
                .html_diagnostic()
                .contains("power_profile.set_custom")
        );
    }
    for bad in [
        GRANT.replace("name=save", "name=save profile=balanced"),
        GRANT.replace("name=save", "name=save enabled=true"),
        CHOICE.replace(
            "id=save",
            "id=save data-htm-enabled-bind=power_profile.availability",
        ),
        CHOICE.replace("id=save", "id=save data-htm-parameter=performance"),
    ] {
        let error = read(&panel("", &bad)).unwrap_err().html_diagnostic();
        assert!(
            error.contains("parameters") || error.contains("availability"),
            "{error}"
        );
    }
    for bad in [
        "power_profile.set_balanced",
        "input:press data-htm-target=balanced",
        "input:press data-htm-enabled-bind=power_profile.availability",
    ] {
        let template = WIDGET.replace("input:press", bad);
        assert!(
            read(&format!(
                "{template}{}",
                panel("", &format!("{GRANT}{USE}"))
            ))
            .is_err(),
            "{bad}"
        );
    }
    let label = "<htm-state name=save source=power_profile.current value-type=string></htm-state>";
    let bad = USE.replace("action:save", "state:save");
    let error = read(&format!("{WIDGET}{}", panel("", &format!("{label}{bad}"))))
        .unwrap_err()
        .html_diagnostic();
    assert!(
        error.contains("read-only state reference cannot authorize an action"),
        "{error}"
    );
    assert!(read(&format!("{WIDGET}{}{}", panel("", GRANT), footer(USE))).is_err());
}

#[test]
fn supported_profile_buttons_are_not_card_routes_and_charge_the_shared_limit() {
    let controls = format!("{GRANT}{USE}");
    for (opener, close, expected) in [("", CLOSE, "overlay.toggle"), (TOGGLE, "", "overlay.close")]
    {
        let shell = format!(
            "{WIDGET}{}{}",
            panel("", &format!("{controls}{opener}")),
            overlay("", &format!("{controls}{close}"))
        );
        assert!(
            read(&shell)
                .unwrap_err()
                .html_diagnostic()
                .contains(expected)
        );
    }
    let html = format!(
        "{WIDGET}{}",
        panel("", &format!("{GRANT}{CHOICE}{}", USE.repeat(63)))
    )
    .replace("type=button", "disabled type=button");
    let shell = read(&html).unwrap();
    assert!(
        !shell
            .surface("bar")
            .unwrap()
            .has_standalone_overlay_controls()
    );
    let error = read(&html.replacen(USE, &USE.repeat(2), 1)).unwrap_err();
    assert!(
        error
            .html_diagnostic()
            .contains("at most 64 action buttons")
    );
}

#[test]
fn a_new_profile_choice_requires_restart_for_direct_and_forwarded_buttons() {
    let fixture = Fixture::new();
    let path = fixture.root.join("desktop.html");
    let wrapper = "<template data-htm-component=wrapper-pill>
        <htm-input name=press type=action-reference required></htm-input>
        <htm-use component=profile-button input-press=input:press></htm-use>
    </template>";
    let nested = USE.replace("profile-button", "wrapper-pill");
    for markup in [
        panel("", CHOICE),
        format!(
            "{WIDGET}{wrapper}{}",
            panel("", &format!("{GRANT}{nested}"))
        ),
    ] {
        fs::write(&path, &markup).unwrap();
        let shell = ValidatedManifest::load_html(&path).unwrap();
        fs::write(&path, markup.replace("set_power_saver", "set_balanced")).unwrap();
        ValidatedManifest::load_html(&path).unwrap();
        let message = shell.prepare_replacement().unwrap_err().html_diagnostic();
        assert!(
            message.contains("restart") && message.contains("#bar"),
            "{message}"
        );
        fs::write(&path, markup.replace(">Save<", ">Conserve<")).unwrap();
        shell.prepare_replacement().unwrap();
    }
}
