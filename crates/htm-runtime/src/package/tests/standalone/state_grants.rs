use super::*;
use crate::StateBindingKey as Key;

const SOUND: &str = "<htm-state name=sound source=pipewire.default_sink.volume></htm-state>";
const CHARGE: &str =
    "<htm-state name=sound source=battery.percentage value-type=number></htm-state>";
const METER: &str = r#"<template data-htm-component="percent-meter">
  <htm-input name="level" type="state-reference" value-type="number" required></htm-input>
  <data data-htm-element="state-value" data-htm-bind="input.level" data-htm-format="percent"></data>
</template>"#;
const USE: &str = "<htm-use component=percent-meter input-level=state:sound></htm-use>";

#[test]
fn inference_is_catalog_only_and_requires_one_passive_projection() {
    use ComponentStateValueType::{Number, String, Token};
    let mut totals = [0; 3];
    for key in Key::ALL {
        let supported = [String, Number, Token]
            .into_iter()
            .filter(|t| {
                key.scope() == crate::StateBindingScope::Process && key.supports(t.projection())
            })
            .collect::<Vec<_>>();
        let check = |extra: &str| {
            read(&panel(
                "",
                &format!(
                    "<htm-state name=reading source={} {extra}></htm-state><span>Static</span>",
                    key.as_str()
                ),
            ))
        };
        let inferred = check("");
        if let [value_type] = supported.as_slice() {
            let entry = inferred.unwrap();
            let grant = &entry.surface("bar").unwrap().state_references()[0];
            assert_eq!((grant.source(), grant.value_type()), (key, *value_type));
            totals[0] += 1;
        } else {
            let err = inferred.unwrap_err();
            if supported.is_empty() {
                assert_eq!(err.kind(), PackageErrorKind::SurfaceStateSourceIneligible);
                totals[2] += 1;
            } else {
                assert_eq!(
                    err.kind(),
                    PackageErrorKind::ComponentStateReferenceValueTypeMissing
                );
                for t in supported {
                    assert!(err.html_diagnostic().contains(t.as_str()));
                    let entry = check(&format!("value-type={}", t.as_str())).unwrap();
                    assert_eq!(
                        entry.surface("bar").unwrap().state_references()[0].value_type(),
                        t
                    );
                }
                totals[1] += 1;
            }
        }
    }
    assert_eq!(totals, [40, 40, 7]);
}

#[test]
fn invalid_or_misplaced_declarations_reject_even_without_an_output_or_consumer() {
    for value in [
        "source=clock.time",
        "name=alias",
        "name=alias source=unknown",
        "name=alias source=item.model",
        "name=alias source=output.label",
        "name=alias source=clock.time optional",
        "name=alias source=clock.time source=clock.time",
        "name=alias name=copy source=clock.time",
        "name=alias source=clock.time value-type=number",
        "name=alias source=clock.time value-type=String",
        "name=alias source=battery.is_present value-type=boolean",
        "name=alias source=clock.time value-type=''",
        "name=alias source=clock.time id=other",
        "name=Bad source=clock.time",
        "name=alias source=clock.time value-type=string value-type=string",
    ] {
        let html = format!("<htm-state {value}></htm-state>");
        let err = read(&panel("data-htm-output=absent", &html)).unwrap_err();
        assert!(
            err.html_diagnostic().contains("desktop.html: 1:"),
            "{value}: {err}"
        );
    }
    for bad in [
        format!("visible{SOUND}"),
        format!("<div>{SOUND}</div>"),
        format!("{SOUND}{CHARGE}"),
        SOUND.replace("></", ">hidden</"),
        SOUND.replace("></", "><span></span></"),
        SOUND.replace("</htm-state>", "</htm-resource>"),
        SOUND.replace("></htm-state>", "/>"),
        SOUND.replace("</htm-state>", ""),
        format!("<htm-use component=percent-meter>{SOUND}</htm-use>"),
    ] {
        assert!(read(&panel("", &bad)).is_err(), "{bad}");
    }
}

#[test]
fn state_and_image_grants_have_separate_names_order_and_no_layout_or_demand() {
    let fixture = Fixture::new();
    fs::write(
        fixture.root.join("icon.svg"),
        include_bytes!("../../../../../../examples/images/assets/compass.svg"),
    )
    .unwrap();
    let image = "<htm-resource name=sound src=icon.svg></htm-resource>";
    let time = "<htm-state name=time source=clock.time></htm-state>";
    for prelude in [
        format!("{SOUND} {image} <!-- comment --> {time}"),
        format!("{image}{SOUND}{time}"),
    ] {
        let path = fixture.root.join("desktop.html");
        fs::write(
            &path,
            panel("", &format!("\n {prelude}\n <span>Static</span>")),
        )
        .unwrap();
        let entry = ValidatedManifest::load_html(path).unwrap();
        let doc = widgets::instantiate(&entry);
        for name in ["htm-state", "htm-resource"] {
            assert!(doc.document.query_selector(name).unwrap().is_none());
        }
        assert!(
            doc.document
                .query_selector("header > span:first-child")
                .unwrap()
                .is_some()
        );
        let grants = entry.surface("bar").unwrap().state_references();
        assert_eq!(
            (grants[1].ordinal(), grants[1].name().as_str()),
            (1, "time")
        );
        let runtime = live(&entry, "bar");
        assert_eq!(runtime.measurements().binding_count, 0);
        assert!(runtime.pipewire_demand().is_empty());
        assert!(runtime.live_state_consumer_metadata().is_empty());
    }
}

#[test]
fn bounded_per_surface_grants_and_same_name_on_two_panels() {
    let table = |n| {
        (0..n)
            .map(|i| SOUND.replace("sound", &format!("reading-{i}")))
            .collect::<String>()
    };
    let full = table(64);
    let ok = read(&(panel("", &full) + &footer(&full))).unwrap();
    for id in ["bar", "status"] {
        assert_eq!(ok.surface(id).unwrap().state_references().len(), 64);
    }
    assert_eq!(
        read(&panel("", &table(65))).unwrap_err().kind(),
        PackageErrorKind::SurfaceStateReferenceAliasLimit
    );
    let shell = |a: &str, b: &str| format!("{METER}{}{}", panel("", a), footer(b));
    let entry = read(&shell(&format!("{SOUND}{USE}"), &format!("{CHARGE}{USE}"))).unwrap();
    for (id, key) in [
        ("bar", Key::PipeWireDefaultSinkVolume),
        ("status", Key::BatteryPercentage),
    ] {
        let surface = entry.surface(id).unwrap();
        assert_eq!(
            surface.state_references()[0].owner(),
            surface.state_reference_owner()
        );
        assert_eq!(live(&entry, id).value_binding_target_count(key), 1);
    }
    let err = read(&shell(
        SOUND,
        &format!("{}{}", CHARGE.replace("sound", "charge"), USE),
    ))
    .unwrap_err();
    assert_eq!(
        err.kind(),
        PackageErrorKind::ComponentStateReferenceAliasUnknown
    );
    let d = err.html_diagnostic();
    assert!(
        d.contains("#status") && d.contains("state:charge") && d.contains("htm-use"),
        "{d}"
    );
    assert!(!d.contains("pipewire.default_sink"), "{d}");
}

#[test]
fn forwarded_percent_diagnostic_points_to_exact_authorization_call_and_formatter() {
    let wrapper = r#"<template data-htm-component="outer-meter">
        <htm-input name="reading" type="state-reference" value-type="number" required></htm-input>
        <htm-use component="percent-meter" input-level="input:reading"></htm-use>
    </template>"#;
    let content = format!(
        "{METER}\n{wrapper}\n<header id=bar data-htm-surface=panel>\n{SOUND}\n<htm-state name=count source=upower.device_count></htm-state>\n<htm-use component=outer-meter input-reading=state:count></htm-use>\n</header>"
    );
    let error = read(&content).unwrap_err();
    assert_eq!(
        error.kind(),
        PackageErrorKind::ComponentInputConsumerTypeMismatch
    );
    let message = error.html_diagnostic();
    for part in [
        "desktop.html",
        "#bar",
        "htm-state `count` at 11:1",
        "upower.device_count",
        "12:1: htm-use `outer-meter`",
        "percent-meter",
        "level",
        "percent",
        "raw",
    ] {
        assert!(message.contains(part), "{message}");
    }
    read(&content.replace("state:count", "state:sound")).unwrap();
}

#[test]
fn projected_format_error_names_the_assigning_use_not_outer_grants() {
    let wrapper = format!("wrapper-{}", "a".repeat(56));
    let open = format!("<htm-use component={wrapper} input-unused=state:sound>");
    let content = format!(
        r#"{METER}
<template data-htm-component="{wrapper}">
  <htm-input name="unused" type="state-reference" value-type="number" required></htm-input>
  <slot></slot>
</template>
<header id=bar data-htm-surface=panel>
{SOUND}
<htm-state name=count source=upower.device_count></htm-state>
{}
<htm-use component=percent-meter input-level=state:count></htm-use>
{}
</header>"#,
        open.repeat(25),
        "</htm-use>".repeat(25)
    );
    let message = read(&content).unwrap_err().html_diagnostic();
    for part in [
        "htm-state `count`",
        "13:1: htm-use `percent-meter`",
        "format `percent`",
        "upower.device_count",
    ] {
        assert!(message.contains(part), "{message}");
    }
    assert!(!message.contains(&wrapper), "{message}");
    read(&content.replace("state:count", "state:sound")).unwrap();
}

#[test]
fn secondary_panel_with_only_inactive_toggles_keeps_its_widget_and_empty_mask() {
    let secondary = TOGGLE.replace("id=\"show\"", "id=secondary");
    for attr in ["disabled", "hidden", "inert"] {
        let button = secondary.replace("<button ", &format!("<button {attr} "));
        let html = format!(
            "{METER}{}{}{}",
            panel("", TOGGLE),
            footer(&format!("{SOUND}{USE}{button}")),
            overlay("", CLOSE)
        );
        let entry = read(&html).unwrap();
        let mut doc = live(&entry, "status");
        assert_eq!(doc.binding_target_count(Key::PipeWireDefaultSinkVolume), 1);
        doc.validate_standalone_input().unwrap();
        let frame = doc
            .render_for(crate::LiveRenderRequest::new(800, 40, 120).unwrap())
            .unwrap();
        assert!(frame.input_regions.is_empty(), "{attr}");
    }
}
