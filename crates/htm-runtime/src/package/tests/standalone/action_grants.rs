use super::*;

const OPEN: &str =
    "<htm-action name=show-details source=overlay.toggle target=details></htm-action>";
const DISMISS: &str = "<htm-action name=dismiss source=overlay.close></htm-action>";
const PRESS: &str = "<htm-input name=press type=action-reference required></htm-input>";
const FACE: &str =
    "<button type=button data-htm-element=action-button data-htm-action=input:press>Go</button>";
const USE: &str = "<htm-use component=action-pill input-press=action:show-details></htm-use>";

fn definition(body: &str) -> String {
    format!("<template data-htm-component=action-pill>{body}</template>")
}

fn page(head: &str, bar: &str, card: &str) -> String {
    format!(
        "<head>\n{head}\n</head>\n{}\n{}",
        panel("", bar),
        overlay("", card)
    )
}

#[test]
fn mixed_grants_preserve_order_namespaces_and_selectors_without_event_demand() {
    let fixture = Fixture::new();
    let path = fixture.root.join("desktop.html");
    fs::write(
        fixture.root.join("icon.svg"),
        include_bytes!("../../../../../../examples/images/assets/compass.svg"),
    )
    .unwrap();
    let image = "<htm-resource name=shared src=icon.svg></htm-resource>";
    let reading = "<htm-state name=shared source=pipewire.default_sink.volume></htm-state>";
    let action = OPEN.replace("show-details", "shared");
    let unconsumed = format!(
        "<template data-htm-component=wrap-pill>{PRESS}
            <htm-use component=action-pill input-press=input:press></htm-use>
        </template>{}",
        definition(PRESS)
    );
    let forwarded = "<htm-use component=wrap-pill input-press=action:shared></htm-use>";
    for declarations in [
        format!("{action}{reading}<!-- comment -->\n  {image}{OPEN}"),
        format!("{image} {OPEN}\n {reading} {action}"),
    ] {
        let body = format!("\n  {declarations}\n<span>Static</span>{forwarded}");
        // The second panel, not #bar, supplies the only actual opener.
        fs::write(&path, page(&unconsumed, &body, CLOSE) + &footer(TOGGLE)).unwrap();
        let shell = ValidatedManifest::load_html(&path).unwrap();
        let surface = shell.surface("bar").unwrap();
        let grants = surface.action_references();
        assert_eq!(grants.len(), 2);
        assert_eq!(grants[1].ordinal(), 1);
        assert_eq!(grants[0].owner(), surface.action_reference_owner());
        assert_eq!(grants[0].target().as_str(), Some("details"));
        assert_eq!(surface.standalone_overlay_target(), None);
        let stats = surface.prepared_document().unwrap().stats();
        assert_eq!(stats.action_reference_values, 2);
        assert_eq!(stats.action_event_bindings, 0);
        let doc = widgets::instantiate(&shell);
        assert!(
            doc.document
                .query_selector("htm-action, htm-state, htm-resource")
                .unwrap()
                .is_none()
        );
        assert!(
            doc.document
                .query_selector("header > span:first-child")
                .unwrap()
                .is_some()
        );
        let runtime = live(&shell, "bar");
        assert!(runtime.component_action_consumers().is_empty());
        assert_eq!(runtime.measurements().binding_count, 0);
        assert!(runtime.pipewire_demand().is_empty());
    }
}

#[test]
fn unused_action_grants_validate_the_exact_source_target_and_surface() {
    let with = |prelude: &str| page("", &format!("{prelude}{TOGGLE}"), CLOSE);
    for attrs in [
        "source=overlay.toggle target=details",
        "name=link target=details",
        "name=link source=overlay.toggle",
        "name=link source=overlay.toggle target=Details",
        "name=link source=overlay.toggle target=other",
        "name=link source=overlay.toggle target=#details",
        "name=link source=overlay.toggle target=details parameter=x",
        "name=link source=overlay.toggle target=details target=other",
        "name=link source=overlay.toggle target=details source=overlay.close",
        "name=link name=other source=overlay.toggle target=details",
        "name=Link source=overlay.toggle target=details",
        "name=link source=overlay.close",
        "name=link source=Overlay.toggle target=details",
        "name=link source=unknown",
    ] {
        let error = read(&with(&format!("<htm-action {attrs}></htm-action>"))).unwrap_err();
        let diagnostic = error.html_diagnostic();
        assert!(
            diagnostic.contains("desktop.html: 4:") && diagnostic.contains("htm-action"),
            "{attrs}: {diagnostic}"
        );
    }
    for action in crate::ShellAction::ALL {
        if matches!(
            action,
            crate::ShellAction::PowerProfileSetPowerSaver
                | crate::ShellAction::PowerProfileSetBalanced
                | crate::ShellAction::PowerProfileSetPerformance
        ) {
            // These three sources are now supported but must still reject
            // OPEN's explicit target, even without a final consumer.
            let grant = OPEN.replace("overlay.toggle", action.as_str());
            assert_eq!(
                read(&with(&grant)).unwrap_err().kind(),
                PackageErrorKind::SurfaceActionTargetInvalid
            );
        } else if !matches!(
            action,
            crate::ShellAction::OverlayToggle
                | crate::ShellAction::OverlayClose
                | crate::ShellAction::PipeWireAudioMute
                | crate::ShellAction::PipeWireAudioUnmute
                | crate::ShellAction::PipeWireAudioToggleMute
        ) {
            let grant = OPEN.replace("overlay.toggle", action.as_str());
            assert_eq!(
                read(&with(&grant)).unwrap_err().kind(),
                PackageErrorKind::SurfaceActionSourceIneligible
            );
        }
    }
    for bad in [
        OPEN.to_owned(),
        DISMISS.replace("overlay.close", "overlay.close target=details"),
        DISMISS.replace("overlay.close", "overlay.close target=''"),
    ] {
        assert!(read(&page("", TOGGLE, &format!("{bad}{CLOSE}"))).is_err());
    }
    let absent = panel("data-htm-output=absent", OPEN);
    assert!(read(&absent).is_err());
    let mismatch = format!("{absent}{}{}", footer(TOGGLE), overlay("", CLOSE));
    let err = read(&mismatch).unwrap_err().html_diagnostic();
    for part in ["#bar", "#details", "data-htm-output", "show-details"] {
        assert!(err.contains(part), "{err}");
    }
}

#[test]
fn grants_must_be_empty_direct_and_explicitly_closed_before_content() {
    for bad in [
        format!("text{OPEN}"),
        format!("<div>{OPEN}</div>"),
        format!("<span></span>{OPEN}"),
        format!("<table>{OPEN}</table>"),
        format!("{OPEN}{OPEN}"),
        OPEN.replace("></", ">hidden</"),
        OPEN.replace("></", "><span></span></"),
        OPEN.replace("></htm-action>", " />"),
        OPEN.replace("</htm-action>", ""),
        OPEN.replace("</htm-action>", "</htm-state>"),
        OPEN.replace("</htm-action>", "</htm-action invalid>"),
    ] {
        assert!(
            read(&page("", &format!("{bad}{TOGGLE}"), CLOSE)).is_err(),
            "{bad}"
        );
    }
    for head in [OPEN.to_owned(), definition(OPEN)] {
        assert!(read(&page(&head, TOGGLE, CLOSE)).is_err());
    }
}

#[test]
fn action_grant_limit_is_per_surface_and_independent_of_button_count() {
    let table = |n| {
        (0..n)
            .map(|i| OPEN.replace("show-details", &format!("open-{i}")))
            .collect::<String>()
    };
    let full = table(64);
    let entry = read(&(page("", &format!("{full}{TOGGLE}"), CLOSE) + &footer(&full))).unwrap();
    let root = entry.surface("bar").unwrap();
    let secondary = entry.surface("status").unwrap();
    assert_eq!(root.action_references().len(), 64);
    assert_eq!(secondary.action_references().len(), 64);
    assert_ne!(
        root.action_references()[0].owner(),
        secondary.action_references()[0].owner()
    );
    assert_eq!(
        read(&page("", &format!("{}{TOGGLE}", table(65)), CLOSE))
            .unwrap_err()
            .kind(),
        PackageErrorKind::SurfaceActionReferenceAliasLimit
    );
}

#[test]
fn expanded_button_limit_counts_disabled_instances_direct_buttons_and_both_surfaces() {
    let face = FACE.replace("type=button", "type=button disabled");
    let head = definition(&format!("{PRESS}{face}"));
    let make = |n| page(&head, &format!("{OPEN}{TOGGLE}{}", USE.repeat(n)), CLOSE);
    let entry = read(&make(62)).unwrap();
    assert_eq!(widgets::instantiate(&entry).action_consumers.len(), 62);
    let err = read(&make(63)).unwrap_err().html_diagnostic();
    assert!(err.contains("64") && err.contains("button"), "{err}");
}

#[test]
fn inline_action_contract_is_required_parameterless_even_when_unused() {
    let valid = definition(&format!("{PRESS}{FACE}"));
    let unused = read(&page(&valid, TOGGLE, CLOSE)).unwrap();
    assert!(widgets::instantiate(&unused).action_consumers.is_empty());
    for attrs in [
        "",
        "required=false",
        "required=true",
        "default=close",
        "required default=close",
        "required nullable",
        "required value-type=string",
        "required resource-types=svg",
        "required target=details",
        "required params=x",
    ] {
        let error = read(&page(&valid.replace("required", attrs), TOGGLE, CLOSE))
            .unwrap_err()
            .html_diagnostic();
        assert!(
            error.contains("action-pill") && error.contains("press"),
            "{attrs}: {error}"
        );
    }
    for bad in [
        FACE.replace("input:press", "action:show-details"),
        FACE.replace("input:press", "overlay.close"),
        FACE.replace("input:press", "input:other"),
        FACE.replace("input:press", "input:press data-htm-target=details"),
        FACE.replace(
            "input:press",
            "input:press data-htm-enabled-bind=input.reading",
        ),
        FACE.replace("type=button", "type=submit"),
        FACE.replace("type=button", "id=control type=button"),
        FACE.replace("Go", FACE),
    ] {
        assert!(
            read(&page(&valid.replace(FACE, &bad), TOGGLE, CLOSE)).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn assignment_diagnostics_show_the_call_definition_and_local_authorizations_only() {
    let head = definition(&format!("{PRESS}{FACE}"));
    let status = "<htm-state name=status source=clock.time></htm-state>";
    let check = |assignment: &str| {
        let call = USE.replace("action:show-details", assignment);
        read(&page(
            &head,
            &format!("\n{OPEN}\n{status}\n  {call}"),
            &format!("{DISMISS}{CLOSE}"),
        ))
        .unwrap_err()
    };
    for bad in [
        "action:show-detail",
        "action:dismiss",
        "state:status",
        "Action:show-details",
        "action:",
        "action:show-details#extra",
        "resource:show-details",
    ] {
        let err = check(bad).html_diagnostic();
        for part in [
            "desktop.html",
            "7:3: htm-use `action-pill`",
            "defined at 2:1",
            "#bar",
            "press",
            "action-reference",
            bad,
            "action:show-details",
            "5:1",
        ] {
            assert!(err.contains(part), "{bad}: expected {part} in {err}");
        }
        assert!(!err.contains("overlay.close"), "{err}");
        if bad != "action:dismiss" {
            assert!(!err.contains("action:dismiss"), "{err}");
        }
    }
    let invalid = check("state:status").html_diagnostic();
    assert!(
        invalid.contains("read-only") && invalid.contains("cannot authorize"),
        "{invalid}"
    );
}

#[test]
fn undeclared_alias_cannot_borrow_or_suggest_a_different_panels_grant() {
    let head = definition(&format!("{PRESS}{FACE}"));
    let first = format!("{OPEN}{TOGGLE}");
    let page = page(&head, &first, CLOSE);
    let attempted = format!("{page}{}", footer(USE));
    let err = read(&attempted).unwrap_err();
    assert_eq!(
        err.kind(),
        PackageErrorKind::ComponentActionReferenceAliasUnknown
    );
    let msg = err.html_diagnostic();
    assert!(
        msg.contains("#status") && msg.contains("declare an htm-action"),
        "{msg}"
    );
    assert!(
        !msg.contains("#bar")
            && !msg.contains("(htm-action at")
            && !msg.contains("use `action:show-details`"),
        "{msg}"
    );
    let fixed = format!("{page}{}", footer(&format!("{OPEN}{USE}")));
    let shell = read(&fixed).unwrap();
    let secondary = live(&shell, "status");
    let action = secondary.component_action_consumers()[0].action_reference();
    assert_eq!(action.authorization().owner().surface_id(), "status");
}

#[test]
fn only_typed_actions_forward_and_literal_label_is_not_forwarded() {
    let leaf = definition(&format!(
        "{PRESS}<htm-input name=label required></htm-input>{}",
        FACE.replace(
            "Go",
            "<span data-htm-element=state-text data-htm-bind=input.label></span>"
        )
    ));
    let wrapper = format!(
        "<template data-htm-component=outer-pill>
        {PRESS}<htm-input name=label default=Label></htm-input>
        <htm-use component=action-pill input-label=input:label input-press=input:press></htm-use>
    </template>"
    );
    let body = format!(
        "{OPEN}{}",
        USE.replace("action-pill", "outer-pill").repeat(2)
    );
    let entry = read(&page(&format!("{leaf}{wrapper}"), &body, CLOSE)).unwrap();
    let doc = widgets::instantiate(&entry);
    let [a, b] = doc.action_consumers.as_slice() else {
        panic!("two independent buttons expected");
    };
    assert_ne!(a.instance_id(), b.instance_id());
    assert_ne!(a.binding_id(), b.binding_id());
    for button in [a, b] {
        let action = button.action_reference();
        assert_eq!(action.forwarding_provenance().len(), 1);
        assert!(Arc::ptr_eq(
            action.authorization(),
            &entry.surface("bar").unwrap().action_references()[0]
        ));
        assert_eq!(action.target().as_str(), Some("details"));
        let node = doc.document.get_node(button.node_slot()).unwrap();
        assert_eq!(node.text_content(), "input:label");
        assert!(
            !node
                .element_data()
                .unwrap()
                .has_attr(blitz_dom::local_name!("id"))
        );
    }
    for wrong in [
        "input:label",
        "input:missing",
        "action:show-details",
        "state:status",
        "overlay.toggle",
    ] {
        let head = format!("{leaf}{}", wrapper.replace("input:press", wrong));
        assert!(read(&page(&head, TOGGLE, CLOSE)).is_err(), "{wrong}");
    }
}

#[test]
fn reload_matches_typed_paths_and_selected_fallback_not_generation_or_label() {
    let fixture = Fixture::new();
    let file = fixture.root.join("desktop.html");
    let head = definition(&format!(
        "{PRESS}<slot name=left>{FACE}</slot><slot name=right>{FACE}</slot>"
    ));
    let second_grant = OPEN.replace("show-details", "other");
    let left = USE.replace("</htm-use>", "<span slot=left>Caption</span></htm-use>");
    let right = left.replace("slot=left", "slot=right");
    let html = |uses: &str| page(&head, &format!("{OPEN}{second_grant}{uses}"), CLOSE);
    fs::write(&file, html(&left)).unwrap();
    let original = ValidatedManifest::load_html(&file).unwrap();
    fs::write(
        &file,
        html(&left)
            .replace("Go", "More")
            .replace("Caption", "  New  "),
    )
    .unwrap();
    original.prepare_replacement().unwrap();
    for edit in [
        right,
        left.replace("action:show-details", "action:other"),
        left.repeat(2),
    ] {
        fs::write(&file, html(&edit)).unwrap();
        ValidatedManifest::load_html(&file).unwrap();
        let err = original
            .prepare_replacement()
            .expect_err("different control");
        assert!(err.to_string().contains("restart"), "{err}");
    }
}

#[test]
fn widget_reload_preserves_the_route_across_label_art_and_reading_changes_only() {
    use crate::StateBindingKey::{PipeWireDefaultSinkVolume, PipeWireDefaultSourceVolume};

    let fixture = Fixture::new();
    let file = fixture.root.join("desktop.html");
    for (name, svg) in [
        (
            "speaker.svg",
            include_str!("../../../../../../examples/images/assets/compass.svg"),
        ),
        (
            "mic.svg",
            include_str!("../../../../../../examples/widget-actions/art/mic.svg"),
        ),
    ] {
        fs::write(fixture.root.join(name), svg).unwrap();
    }
    let head = definition(&format!(
        "{PRESS}
         <htm-input name=label required></htm-input>
         <htm-input name=icon type=resource-reference resource-types=svg required></htm-input>
         <htm-input name=level type=state-reference value-type=number required></htm-input>
         <button type=button data-htm-element=action-button data-htm-action=input:press>
           <img src=input:icon alt=''>
           <span data-htm-element=state-text data-htm-bind=input.label></span>
           <data data-htm-element=state-value data-htm-bind=input.level data-htm-format=percent></data>
         </button>"
    ));
    let html = page(
        &head,
        &format!(
            "{OPEN}
         <htm-resource name=out src=speaker.svg></htm-resource>
         <htm-resource name=mic src=mic.svg></htm-resource>
         <htm-state name=out source=pipewire.default_sink.volume></htm-state>
         <htm-state name=mic source=pipewire.default_source.volume></htm-state>
         <htm-use component=action-pill input-label=Speaker input-icon=resource:out
                  input-level=state:out input-press=action:show-details></htm-use>"
        ),
        CLOSE,
    );
    fs::write(&file, &html).unwrap();
    let initial = ValidatedManifest::load_html(&file).unwrap();
    let edited = html
        .replace("input-label=Speaker", "input-label=Microphone")
        .replace("resource:out", "resource:mic")
        .replace("state:out", "state:mic");
    fs::write(&file, &edited).unwrap();
    let next = initial.prepare_replacement().unwrap();
    for (root, label, icon, source, unused) in [
        (
            &initial,
            "Speaker",
            "out",
            PipeWireDefaultSinkVolume,
            PipeWireDefaultSourceVolume,
        ),
        (
            &next,
            "Microphone",
            "mic",
            PipeWireDefaultSourceVolume,
            PipeWireDefaultSinkVolume,
        ),
    ] {
        let doc = widgets::instantiate(root);
        assert_eq!(doc.resource_usages[0].origin().name().as_str(), icon);
        let action = &doc.action_consumers[0];
        assert_eq!(action.action_reference().target().as_str(), Some("details"));
        assert!(
            doc.document
                .get_node(action.node_slot())
                .unwrap()
                .text_content()
                .contains(label)
        );
        let panel = live(root, "bar");
        assert_eq!(panel.value_binding_target_count(source), 1);
        assert_eq!(panel.value_binding_target_count(unused), 0);
    }
    // One overlay is allowed. Rename both ends so the new document is valid
    // in isolation, but its changed destination cannot replace the old one.
    let retargeted = edited
        .replace("target=details", "target=other")
        .replace("id=\"details\"", "id=\"other\"");
    fs::write(&file, retargeted).unwrap();
    ValidatedManifest::load_html(&file).unwrap();
    let error = next.prepare_replacement().unwrap_err();
    assert_eq!(error.kind(), PackageErrorKind::RootTopologyFailure);
    assert!(error.html_diagnostic().contains("restart"));
}

#[test]
fn widget_only_close_must_be_eligible_and_reachable_after_expansion() {
    let card = format!("{DISMISS}{}", USE.replace("show-details", "dismiss"));
    let with = |content: &str| page(&definition(&format!("{PRESS}{content}")), TOGGLE, &card);
    for inactive in [
        FACE.replace("type=button", "disabled type=button"),
        format!("<div hidden>{FACE}</div>"),
        format!("<div inert>{FACE}</div>"),
    ] {
        assert!(read(&with(&inactive)).is_err(), "{inactive}");
    }
    for (label, css) in [
        ("visible", ""),
        ("transparent", "button {opacity:0}"),
        ("hidden", "button {visibility:hidden}"),
        ("fully clipped", "button {transform:translateX(200px)}"),
        (
            "covered",
            ".cover {position:absolute;top:0;left:0;width:100px;height:48px;background:red}",
        ),
    ] {
        let widget = format!(
            "<style>.box {{position:relative;overflow:hidden;width:100px;height:48px}}
            button {{width:90px;height:40px}} {css}</style>
            <div class=box>{FACE}<div class=cover></div></div>"
        );
        let shell = read(&with(&widget)).unwrap();
        let mut doc = live(&shell, "details");
        doc.set_viewport(400, 200).unwrap();
        if label == "visible" {
            doc.validate_standalone_input().unwrap();
        } else {
            let error = doc.validate_standalone_input().expect_err(label);
            assert!(
                error.to_string().contains("reachable overlay.close"),
                "{label}: {error}"
            );
        }
    }
}

#[test]
fn slot_fallback_can_supply_dismissal_only_when_selected() {
    let head = definition(&format!("{PRESS}<slot>{FACE}</slot>"));
    let close = USE.replace("show-details", "dismiss");
    let card = format!("{DISMISS}{close}");
    let entry = read(&page(&head, TOGGLE, &card)).unwrap();
    let live = live(&entry, "details");
    let [button] = live.component_action_consumers() else {
        panic!("one fallback button expected");
    };
    assert_eq!(
        button.action_reference().action(),
        crate::ShellAction::OverlayClose
    );
    assert_eq!(
        button.action_reference().target(),
        &ComponentActionTarget::None
    );
    for override_content in ["passive", CLOSE, &close] {
        let projected = card.replace("</htm-use>", &format!("{override_content}</htm-use>"));
        assert!(
            read(&page(&head, TOGGLE, &projected)).is_err(),
            "{override_content}"
        );
    }
}
