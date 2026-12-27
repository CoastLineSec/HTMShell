use super::*;
use crate::{
    NumericValue, StateBindingKey as Key, StateBindingScope, StateToken,
    StateValueFormat as Format, StateValueKind as Value,
};

#[test]
fn standalone_readings_exhaust_the_reviewed_process_inventory_and_no_other_keys() {
    let mut readers = String::new();
    let mut counts = [0; 3];
    let mut keys = 0;
    for (index, key) in Key::ALL.into_iter().enumerate() {
        let mut admitted = false;
        for (i, (projection, kind, tag)) in [
            (Value::Text, "state-text", "span"),
            (Value::Token, "state-token", "section"),
            (Value::Value, "state-value", "data"),
        ]
        .into_iter()
        .enumerate()
        {
            let source = key.as_str();
            let reader = format!(
                "<{tag} id=r{index}-{i} data-htm-element={kind} data-htm-bind={source}></{tag}>"
            );
            if key.scope() == StateBindingScope::Process && key.supports(projection) {
                readers.push_str(&reader);
                counts[i] += 1;
                admitted = true;
            } else {
                let error = read(&panel("data-htm-output=unplugged", &reader)).unwrap_err();
                assert!(
                    error.html_diagnostic().contains(source),
                    "{reader}: {error}"
                );
            }
        }
        keys += usize::from(admitted);
    }
    assert_eq!((keys, counts), (80, [60, 40, 20]));
    let shell = read(&panel("", &readers)).unwrap();
    let document = live(&shell, "bar");
    for key in Key::ALL {
        let expected =
            |value| usize::from(key.scope() == StateBindingScope::Process && key.supports(value));
        assert_eq!(
            document.text_binding_target_count(key),
            expected(Value::Text),
            "{key:?}"
        );
        assert_eq!(
            document.token_binding_target_count(key),
            expected(Value::Token),
            "{key:?}"
        );
        assert_eq!(
            document.value_binding_target_count(key),
            expected(Value::Value),
            "{key:?}"
        );
        assert_eq!(document.boolean_binding_target_count(key), 0);
    }
    assert!(document.live_state_consumer_metadata().is_empty());
}

#[test]
fn standalone_readings_validate_formats_by_source_even_on_absent_outputs() {
    for key in Key::ALL
        .into_iter()
        .filter(|key| key.supports(Value::Value))
    {
        for format in Format::ALL {
            let allowed = match format {
                Format::Raw => true,
                Format::Percent => matches!(
                    key,
                    Key::BatteryPercentage
                        | Key::BatteryHealthPercentage
                        | Key::PipeWireDefaultSinkVolume
                        | Key::PipeWireDefaultSourceVolume
                        | Key::PipeWireConfiguredSinkVolume
                        | Key::PipeWireConfiguredSourceVolume
                ),
                Format::Power => key == Key::BatteryChangeRate,
                Format::Energy => matches!(key, Key::BatteryEnergy | Key::BatteryEnergyCapacity),
                Format::Duration => matches!(key, Key::BatteryTimeToEmpty | Key::BatteryTimeToFull),
            };
            let reader = format!(
                "\n  <data id=reading data-htm-element=state-value data-htm-bind={} data-htm-format={}></data>",
                key.as_str(),
                format.as_str()
            );
            let result = read(&panel("data-htm-output=unplugged", &reader));
            if allowed {
                result.unwrap();
            } else {
                let message = result.unwrap_err().html_diagnostic();
                for needle in ["2:3", "#reading", key.as_str(), format.as_str(), "use raw"] {
                    assert!(message.contains(needle), "{reader}: {message}");
                }
            }
        }
    }
}

#[test]
fn standalone_readings_preserve_units_and_unknowns_through_caller_projection() {
    let definition = "<template data-htm-component=meter-chip><div><slot></slot></div></template>";
    let caller = "<htm-use component=meter-chip>
        <section id=charge data-htm-element=state-token data-htm-bind=battery.status>
          <data id=battery data-htm-element=state-value data-htm-bind=battery.percentage data-htm-format=percent></data>
        </section>
        <data id=volume data-htm-element=state-value data-htm-bind=pipewire.default_sink.volume data-htm-format=percent></data>
        <output id=status-text data-htm-element=state-text data-htm-bind=battery.status></output>
        </htm-use>";
    let shell = read(&format!("<head>{definition}</head>{}", panel("", caller))).unwrap();
    let mut document = live(&shell, "bar");
    for (battery, volume, token, label, percent, level) in [
        (
            NumericValue::Unknown,
            NumericValue::Unknown,
            StateToken::Unavailable,
            "Unavailable",
            "—",
            "—",
        ),
        (
            NumericValue::Integer(0),
            NumericValue::Decimal(0.0),
            StateToken::Empty,
            "Empty",
            "0%",
            "0%",
        ),
        (
            NumericValue::Decimal(74.5),
            NumericValue::Decimal(1.25),
            StateToken::Charging,
            "Charging",
            "75%",
            "125%",
        ),
        (
            NumericValue::Unknown,
            NumericValue::Unknown,
            StateToken::Unavailable,
            "Unavailable",
            "—",
            "—",
        ),
    ] {
        document
            .apply_bound_state(
                &[(Key::BatteryStatus, label.into())],
                &[(Key::BatteryStatus, token)],
            )
            .unwrap();
        document
            .apply_bound_values(&[
                (Key::BatteryPercentage, battery),
                (Key::PipeWireDefaultSinkVolume, volume),
            ])
            .unwrap();
        assert_eq!(document.element_text("status-text").unwrap(), label);
        assert_eq!(
            document.element_state_token("charge").unwrap(),
            token.as_str()
        );
        assert_eq!(document.element_text("battery").unwrap(), percent);
        assert_eq!(document.element_text("volume").unwrap(), level);
    }
}

#[test]
fn standalone_readings_are_surface_local_beside_existing_clocks_and_overlay_actions() {
    let reading =
        |id| format!("<p id={id} data-htm-element=state-text data-htm-bind=clock.time></p>");
    let html = format!(
        "{}{}{}",
        panel("", &format!("{TOGGLE}{CLOCK}{}", reading("local"))),
        footer("Static"),
        overlay("", &format!("{}{CLOSE}", reading("other"))),
    );
    let shell = read(&html).unwrap();
    let mut bar = live(&shell, "bar");
    let mut card = live(&shell, "details");
    assert_eq!(
        live(&shell, "status").binding_target_count(Key::ClockTime),
        0
    );
    for (document, id, label) in [(&mut bar, "local", "10:00"), (&mut card, "other", "10:01")] {
        assert_eq!(document.text_binding_target_count(Key::ClockTime), 1);
        document
            .apply_bound_state(&[(Key::ClockTime, label.into())], &[])
            .unwrap();
        assert_eq!(document.element_text(id).unwrap(), label);
    }
    assert_eq!(bar.element_text("local").unwrap(), "10:00");
}

#[test]
fn standalone_readings_reject_bad_markup_contexts_and_widget_discovery() {
    let reader = "<span id=charge data-htm-element=state-text data-htm-bind=battery.status></span>";
    for bad in [
        reader.replace("id=charge ", ""),
        reader.replace("id=charge", "id=bar"),
        reader.replace("data-htm-bind=battery.status", ""),
        reader.replace("battery.status", "''"),
        reader.replace("battery.status", "input.status"),
        reader.replace("battery.status", "item.status"),
        reader.replace("battery.status", "pipewire.nodes"),
        reader.replace("battery.status", "peak.value"),
        reader.replace("span", "strong"),
        reader.replace("id=charge", "id=charge data-htm-format=percent"),
        reader.replace("id=charge", "id=charge data-htm-enabled=true"),
        reader.replace("id=charge", "id=charge data-htm-action=overlay.close"),
        reader.replace("</span>", "<em>initial</em></span>"),
        "<section id=x data-htm-element=state-token data-htm-bind=battery.ready data-htm-state=true></section>".into(),
        "<data id=y data-htm-element=state-value data-htm-bind=battery.percentage value=0></data>".into(),
        // Both a token and text are available; the caller must choose one.
        "<htm-state name=charge source=battery.status></htm-state>".into(),
    ] {
        assert!(read(&panel("", &bad)).is_err(), "{bad}");
    }
    let bad_key = reader.replace("battery.status", "battery.statu");
    let message = read(&panel("", &format!("\n  {bad_key}")))
        .unwrap_err()
        .html_diagnostic();
    for needle in ["2:3", "battery.statu", "#charge"] {
        assert!(message.contains(needle), "{message}");
    }
    let bar = panel("", "Static");
    assert!(read(&format!("{bar}{reader}")).is_err());
    let owned = reader.replace("id=charge ", "");
    let definition =
        format!("<template data-htm-component=bad-chip><slot>{owned}</slot></template>");
    assert!(read(&format!("<head>{definition}</head>{bar}")).is_err());
}
