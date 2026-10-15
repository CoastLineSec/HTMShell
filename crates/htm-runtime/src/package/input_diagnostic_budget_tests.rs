use super::*;

#[test]
fn component_input_diagnostic_budget_accepts_exact_bound_and_rejects_one_over() {
    let mut budget = ComponentInputDiagnosticBudget::default();
    budget.add(MAX_CANDIDATE_BYTES).unwrap();
    assert_eq!(budget.bytes, MAX_CANDIDATE_BYTES);
    let error = budget.add(1).unwrap_err();
    assert_eq!(
        error.kind(),
        PackageErrorKind::ComponentInputDiagnosticLimit
    );
    assert_eq!(budget.bytes, MAX_CANDIDATE_BYTES);
}

#[test]
fn component_input_diagnostic_budget_accounts_for_escaping_and_checks_overflow() {
    let mut budget = ComponentInputDiagnosticBudget::default();
    budget.string_len(1).unwrap();
    assert_eq!(budget.bytes, 8);
    budget.bytes = 0;
    let largest = (MAX_CANDIDATE_BYTES - 2) / 6;
    budget.string_len(largest as usize).unwrap();
    budget.add(MAX_CANDIDATE_BYTES - budget.bytes).unwrap();
    assert_eq!(budget.bytes, MAX_CANDIDATE_BYTES);
    assert_eq!(
        budget.string_len(0).unwrap_err().kind(),
        PackageErrorKind::ComponentInputDiagnosticLimit
    );
    let mut budget = ComponentInputDiagnosticBudget::default();
    assert_eq!(
        budget.string_len(usize::MAX).unwrap_err().kind(),
        PackageErrorKind::ComponentInputDiagnosticLimit
    );
    assert_eq!(budget.bytes, 0);
    assert_eq!(
        budget.add(u64::MAX).unwrap_err().kind(),
        PackageErrorKind::ComponentInputDiagnosticLimit
    );
    let error = diagnostic_budget_json_error(ComponentInputDiagnosticBudget::failure());
    assert_eq!(error.io_error_kind(), Some(std::io::ErrorKind::InvalidData));
    assert!(error.to_string().contains("component input diagnostics"));
}

#[test]
fn component_input_diagnostic_budget_charges_every_dynamic_consumer_field() {
    let near_limit = || ComponentInputDiagnosticBudget {
        bytes: MAX_CANDIDATE_BYTES - 750,
    };
    near_limit().consumer_fields("", "", None, None).unwrap();
    let long = "x".repeat(64);
    for (instance_path, input, binding, route) in [
        (long.as_str(), "", None, None),
        ("", long.as_str(), None, None),
        ("", "", Some(long.as_str()), None),
        ("", "", None, Some(long.as_str())),
    ] {
        assert_eq!(
            near_limit()
                .consumer_fields(instance_path, input, binding, route)
                .unwrap_err()
                .kind(),
            PackageErrorKind::ComponentInputDiagnosticLimit
        );
    }
}
