use super::*;
use ShellAction::{PowerProfileSetBalanced, PowerProfileSetPowerSaver};
use StateBindingKey::{PowerProfileAvailability, PowerProfilePerformanceAvailable};

fn profile_entry(name: &str) -> ValidatedManifest {
    prepare_html(name, "<!doctype html><html><head>
        <style>body{margin:0}header{display:flex;gap:8px}button{width:80px;height:36px;padding:0;border:0;flex:none}</style>
        <template data-htm-component=choice-key>
            <htm-input name=choose type=action-reference required></htm-input>
            <style>button{width:80px;height:36px;padding:0;border:0;flex:none}</style>
            <button type=button data-htm-element=action-button data-htm-action=input:choose><span>Save</span></button>
        </template>
        </head><body><header id=bar data-htm-surface=panel>
        <htm-action name=save source=power_profile.set_power_saver></htm-action>
        <htm-use component=choice-key input-choose=action:save></htm-use>
        <button id=normal type=button data-htm-element=action-button data-htm-action=power_profile.set_balanced><span>Balanced</span></button>
        <button id=fast type=button data-htm-element=action-button data-htm-action=power_profile.set_performance>Fast</button>
        <button id=disabled disabled type=button data-htm-element=action-button data-htm-action=power_profile.set_balanced>Locked</button>
        <htm-use component=choice-key input-choose=action:save></htm-use>
        </header></body></html>")
}

fn project(doc: &mut LiveDocument, choices: [Option<u64>; 3]) -> usize {
    doc.apply_provider_batch(ProviderUpdateBatch {
        booleans: &[
            (PowerProfileAvailability, Some(true)),
            (PowerProfilePerformanceAvailable, Some(true)),
        ],
        standalone_profile_guards: Some(choices),
        ..Default::default()
    })
    .unwrap()
    .changed_elements
}

fn click(doc: &mut LiveDocument, x: f64) -> Option<LiveAction> {
    doc.pointer_move(x, 18.).unwrap();
    doc.pointer_primary(true).unwrap();
    doc.pointer_primary(false).unwrap();
    doc.take_action()
}

#[test]
fn advertised_choices_and_html_disabled_independently_control_panel_input() {
    let shell = profile_entry("profile-choice-mask");
    let mut doc = instantiate(&shell, LiveDocumentKind::Panel).unwrap();
    assert!(doc.render().unwrap().input_regions.is_empty());
    // The service-level Boolean alone cannot authorize a standalone write.
    doc.apply_bound_booleans(&[
        (PowerProfileAvailability, Some(true)),
        (PowerProfilePerformanceAvailable, Some(true)),
    ])
    .unwrap();
    assert!(doc.render().unwrap().input_regions.is_empty());
    for mask in 0..8 {
        let choices = std::array::from_fn(|i| (mask & (1 << i) != 0).then_some(i as u64 + 1));
        project(&mut doc, choices);
        assert_eq!(doc.take_action(), None);
        let regions = doc.render().unwrap().input_regions;
        assert_eq!(
            regions.len(),
            choices.iter().flatten().count() + usize::from(choices[0].is_some())
        );
        for (index, choice) in [0, 1, 2, 0].into_iter().enumerate() {
            let x = [40., 128., 216., 392.][index];
            match (click(&mut doc, x), choices[choice]) {
                (
                    Some(LiveAction::StandaloneProfile {
                        action,
                        control,
                        guard,
                    }),
                    Some(expected),
                ) => {
                    assert_eq!(guard, expected);
                    assert_eq!(action.standalone_profile().unwrap().0, choice);
                    assert!(doc.authorizes_standalone_profile(action, &control, guard));
                    assert!(!doc.authorizes_standalone_profile(
                        ShellAction::OverlayClose,
                        &control,
                        guard
                    ));
                    assert!(!doc.authorizes_standalone_profile(action, &control, guard + 1));
                }
                (None, None) => {}
                other => panic!("unexpected activation for mask {mask} at {x}: {other:?}"),
            }
        }
        assert_eq!(click(&mut doc, 84.), None, "click-through gap");
        assert_eq!(click(&mut doc, 304.), None, "authored disabled");
        assert!(!doc.keyboard_traverse(false).unwrap());
    }
}

#[test]
fn held_profile_press_and_feedback_belong_to_one_choice_lifetime() {
    let shell = profile_entry("profile-choice-stamp");
    let mut doc = instantiate(&shell, LiveDocumentKind::Panel).unwrap();
    let unrelated_doc = instantiate(&shell, LiveDocumentKind::Panel).unwrap();
    let mut guards = [Some(4), Some(5), Some(6)];
    project(&mut doc, guards);
    // Two shared grants are two buttons, even with identical text and art.
    doc.pointer_move(40., 18.).unwrap();
    doc.pointer_primary(true).unwrap();
    doc.pointer_move(392., 18.).unwrap();
    doc.pointer_primary(false).unwrap();
    assert_eq!(doc.take_action(), None);
    let Some(LiveAction::StandaloneProfile {
        action,
        control,
        guard,
    }) = click(&mut doc, 128.)
    else {
        panic!("expected balanced")
    };
    assert_eq!(action, PowerProfileSetBalanced);
    assert!(!unrelated_doc.authorizes_standalone_profile(action, &control, guard));
    assert!(!doc.authorizes_standalone_profile(PowerProfileSetPowerSaver, &control, 4));
    assert!(
        doc.apply_profile_control_state(&control, PipeWireControlState::Pending)
            .unwrap()
    );
    assert_eq!(project(&mut doc, guards), 0);
    doc.pointer_primary(true).unwrap();
    guards[2] = None;
    project(&mut doc, guards);
    assert_eq!(
        doc.registered_attribute("normal", STATE_ATTRIBUTE)
            .unwrap()
            .as_deref(),
        Some("pending")
    );
    doc.pointer_primary(false).unwrap();
    assert_eq!(
        doc.take_action(),
        Some(LiveAction::StandaloneProfile {
            action,
            control: control.clone(),
            guard
        })
    );
    doc.pointer_primary(true).unwrap();
    // Observed owner/support bounce with equal visible fields.
    guards[1] = Some(8);
    project(&mut doc, guards);
    assert!(!doc.authorizes_standalone_profile(action, &control, guard));
    assert_eq!(
        doc.registered_attribute("normal", STATE_ATTRIBUTE)
            .unwrap()
            .as_deref(),
        Some("idle")
    );
    doc.pointer_primary(false).unwrap();
    assert_eq!(doc.take_action(), None);
    assert!(matches!(
        click(&mut doc, 128.),
        Some(LiveAction::StandaloneProfile { guard: 8, .. })
    ));
    doc.pointer_primary(true).unwrap();
    project(&mut doc, [None; 3]);
    assert!(
        !doc.apply_profile_control_state(&control, PipeWireControlState::Failed)
            .unwrap()
    );
    assert_eq!(
        doc.registered_attribute("normal", STATE_ATTRIBUTE)
            .unwrap()
            .as_deref(),
        Some("unavailable")
    );
    project(&mut doc, [Some(9), Some(10), Some(11)]);
    doc.pointer_primary(false).unwrap();
    assert_eq!(doc.take_action(), None);
    assert!(matches!(
        click(&mut doc, 128.),
        Some(LiveAction::StandaloneProfile { guard: 10, .. })
    ));
}
