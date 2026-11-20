use super::*;

#[test]
fn repeated_default_plans_share_declarations_payloads_maps_and_versions_without_cycles() {
    let declarations: Vec<_> = (0..63)
        .map(|index| {
            ComponentInputDeclaration::new(
                ComponentInputName::parse(&format!("value-{index}")).unwrap(),
                ComponentInputType::String,
                false,
                Some(ComponentInputValue::String("x".repeat(4_000))),
                None,
                None,
            )
        })
        .collect();
    let owner = PackageId::parse("org.example.sharing").unwrap();
    let component = ComponentName::parse("shared-card").unwrap();
    let prepare = || {
        resolve_component_input_bindings(
            &declarations,
            Vec::new(),
            &owner,
            &component,
            "component.html",
            None,
            None,
            &[],
            &[],
            &[],
            &[],
            false,
        )
        .unwrap()
    };
    let first = prepare();
    let copies: Vec<_> = (1..4_096).map(|_| prepare()).collect();
    assert!(
        copies
            .iter()
            .all(|copy| Arc::ptr_eq(&first.data, &copy.data))
    );
    assert!(!first.version().0.is_materialized());
    let resolved = first.data.literal_inputs.as_ref().unwrap();
    assert!(!resolved.version().0.is_materialized());
    for (index, declaration) in declarations.iter().enumerate() {
        assert!(Arc::ptr_eq(
            &declaration.data,
            &resolved.values()[index].declaration.data
        ));
        assert!(Arc::ptr_eq(
            declaration.data.default.as_ref().unwrap(),
            &resolved.values()[index].value
        ));
        let ComponentInputBindingValue::Literal(value) = &first.values()[index].value else {
            unreachable!()
        };
        assert!(Arc::ptr_eq(value, &resolved.values()[index].value));
    }
    let weak_plan = Arc::downgrade(&first.data);
    let weak_declaration = Arc::downgrade(&declarations[0].data);
    let weak_payload = Arc::downgrade(declarations[0].data.default.as_ref().unwrap());
    drop(first);
    drop(copies);
    assert!(weak_plan.upgrade().is_none());
    let rebuilt = prepare();
    let reused = prepare();
    assert!(Arc::ptr_eq(&rebuilt.data, &reused.data));
    let rebuilt_weak = Arc::downgrade(&rebuilt.data);
    drop(rebuilt);
    drop(reused);
    assert!(rebuilt_weak.upgrade().is_none());
    drop(declarations);
    assert!(weak_declaration.upgrade().is_none());
    assert!(weak_payload.upgrade().is_none());
}
