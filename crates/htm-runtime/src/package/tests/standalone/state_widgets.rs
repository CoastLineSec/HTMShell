use super::*;
use crate::StateBindingKey as Key;

const LEVEL: &str =
    "<htm-input name=level type=state-reference value-type=number required></htm-input>";
const PERCENT: &str =
    "<data data-htm-element=state-value data-htm-bind=input.level data-htm-format=percent></data>";

fn load(head: &str, body: &str) -> Result<ValidatedManifest, PackageLoadError> {
    read(&format!("<head>{head}</head>{}", panel("", body)))
}

#[test]
fn inline_state_inputs_are_strictly_passive_typed_and_required_even_when_unused() {
    for attrs in [
        "type=state-reference required",
        "type=state-reference value-type=Number required",
        "type=state-reference value-type=boolean required",
        "type=state-reference value-type=number",
        "type=state-reference value-type=number required=false",
        "type=state-reference value-type=number required=true",
        "type=state-reference value-type=number required default=0",
        "type=state-reference value-type=number required resource-types=svg",
        "type=state-reference value-type=string required source=clock.time",
        "type=resource-reference resource-types=svg value-type=token required",
        "type=number value-type=number required",
        "type=action-reference value-type=number required",
    ] {
        let definition = format!(
            "<template data-htm-component=status-chip><htm-input name=status {attrs}></htm-input></template>"
        );
        let message = load(&definition, "").unwrap_err().html_diagnostic();
        assert!(
            message.contains("status-chip") && message.contains("`status`"),
            "{attrs}: {message}"
        );
    }
}

#[test]
fn inline_state_consumers_require_exactly_their_declared_projection() {
    for (tag, kind, required) in [
        ("span", "state-text", "string"),
        ("section", "state-token", "token"),
        ("data", "state-value", "number"),
    ] {
        for ty in ["string", "token", "number"] {
            let definition = format!(
                "<template data-htm-component=status-chip>
                  <htm-input name=reading type=state-reference value-type={ty} required></htm-input>
                  <{tag} data-htm-element={kind} data-htm-bind=input.reading></{tag}>
                </template>"
            );
            let result = load(&definition, "Static");
            if ty == required {
                let shell = result.unwrap();
                assert!(
                    live(&shell, "bar")
                        .live_state_consumer_metadata()
                        .is_empty()
                );
            } else {
                let error = result.unwrap_err();
                assert_eq!(
                    error.kind(),
                    PackageErrorKind::ComponentStateReferenceConsumerWrongType
                );
                let message = error.html_diagnostic();
                for term in ["reading", kind, required, ty] {
                    assert!(message.contains(term), "{message}");
                }
            }
        }
    }
    for invalid in [
        PERCENT.replace("percent", "energy"),
        PERCENT.replace("input.level", "battery.percentage"),
        PERCENT.replace("input.level", "input.missing"),
        PERCENT.replace("input.level", "item.percentage"),
        PERCENT.replace("</data>", "<b></b></data>"),
    ] {
        let definition =
            format!("<template data-htm-component=level-chip>{LEVEL}{invalid}</template>");
        assert!(load(&definition, "").is_err(), "{invalid}");
    }
}

#[test]
fn inline_forwarding_requires_an_exactly_typed_caller_input_even_without_instances() {
    use PackageErrorKind::*;
    let leaf = format!("<template data-htm-component=level-chip>{LEVEL}{PERCENT}</template>");
    for (attrs, assignment, expected) in [
        (
            "type=state-reference value-type=number",
            "input:unknown",
            ComponentStateReferenceForwardingSourceUnknown,
        ),
        (
            "type=state-reference value-type=number",
            "state:level",
            ComponentStateReferenceAliasWrongSurface,
        ),
        (
            "type=state-reference value-type=token",
            "input:level",
            ComponentStateReferenceForwardingTypeMismatch,
        ),
        (
            "type=resource-reference resource-types=svg",
            "input:level",
            ComponentStateReferenceForwardingSourceWrongType,
        ),
        (
            "type=number",
            "input:level",
            ComponentStateReferenceForwardingSourceWrongType,
        ),
        (
            "type=state-reference value-type=number",
            "item:percentage",
            ComponentStateReferenceAssignmentMalformed,
        ),
    ] {
        let head = format!(
            "{leaf}
            <template data-htm-component=outer-chip>
              <htm-input name=level {attrs} required></htm-input>
              <htm-use component=level-chip input-level={assignment}></htm-use>
            </template>"
        );
        let error = load(&head, "Static").unwrap_err();
        assert_eq!(error.kind(), expected, "{attrs}: {error}");
    }
}

#[test]
fn unconsumed_forwarding_and_a_literal_lookalike_do_not_subscribe() {
    let head = format!(
        "<template data-htm-component=level-chip>{LEVEL}Static</template>
         <template data-htm-component=outer-chip>
           {LEVEL}
           <htm-input name=caption required></htm-input>
           <span data-htm-element=state-text data-htm-bind=input.caption></span>
           <htm-use component=level-chip input-level=input:level></htm-use>
         </template>"
    );
    let caller = "<htm-state name=speaker source=pipewire.default_sink.volume value-type=number></htm-state>
        <htm-use component=outer-chip input-level=state:speaker input-caption=state:speaker></htm-use>";
    let shell = load(&head, caller).unwrap();
    let root = shell.surface("bar").unwrap().prepared_document().unwrap();
    assert_eq!(root.stats().state_reference_values, 2);
    assert_eq!(root.stats().state_consumer_bindings, 0);
    let bar = live(&shell, "bar");
    assert!(bar.pipewire_demand().is_empty());
    assert!(bar.live_state_consumer_metadata().is_empty());
    let document = widgets::instantiate(&shell).document;
    let label = document.query_selector("span").unwrap().unwrap();
    assert_eq!(
        document.get_node(label).unwrap().text_content(),
        "state:speaker"
    );
}

#[test]
fn only_the_rendered_slot_branch_binds_and_projected_readings_belong_to_the_caller() {
    let head = format!(
        "<template data-htm-component=level-chip>{LEVEL}<slot>{PERCENT}</slot></template>
         <template data-htm-component=outer-chip>
           <htm-input name=charge type=state-reference value-type=number required></htm-input>
           <htm-input name=status type=state-reference value-type=token required></htm-input>
           <htm-use component=level-chip input-level=input:charge>
             <section data-htm-element=state-token data-htm-bind=input.status></section>
           </htm-use>
           <htm-use component=level-chip input-level=input:charge></htm-use>
         </template>"
    );
    let caller = "<htm-state name=percentage source=battery.percentage value-type=number></htm-state>
        <htm-state name=status source=battery.status value-type=token></htm-state>
        <htm-use component=outer-chip input-charge=state:percentage input-status=state:status></htm-use>";
    let shell = load(&head, caller).unwrap();
    let bar = live(&shell, "bar");
    assert_eq!(bar.token_binding_target_count(Key::BatteryStatus), 1);
    assert_eq!(bar.value_binding_target_count(Key::BatteryPercentage), 1);
    assert_eq!(bar.live_state_consumer_metadata().len(), 2);
    let bad = head.replace("input.status", "input.level");
    assert_eq!(
        load(&bad, caller).unwrap_err().kind(),
        PackageErrorKind::ComponentInputNamespaceUnknown
    );
}
