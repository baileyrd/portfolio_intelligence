use portfolio_app::priorities_report::{build, Input, INPUT_CONTRACT};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn assessment(subject: &str) -> Value {
    // Each subject cites evidence of its own, so one subject's stale mark cannot reach another's.
    let text = include_str!("../../../contracts/v1/examples/prioritization-assessment.json")
        .replace("\"ev-", &format!("\"{subject}-ev-"));
    let mut a: Value = serde_json::from_str(&text).unwrap();
    a["subject"] = json!(subject);
    a
}

fn input(subjects: &[&str], stale: &[&str]) -> Vec<u8> {
    let config: Value = serde_json::from_str(include_str!(
        "../../../contracts/v1/examples/prioritization-config.json"
    ))
    .unwrap();
    serde_json::to_vec(&json!({
        "contract": INPUT_CONTRACT,
        "assessments": subjects.iter().map(|s| assessment(s)).collect::<Vec<_>>(),
        "config": config,
        "stale_subjects": stale,
    }))
    .unwrap()
}

fn stale_flags(report: &Value, subject: &str) -> Vec<(String, bool)> {
    let row = report["report"]["ranking"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["score"]["subject"] == subject)
        .unwrap();
    row["score"]["contributions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["factor"].as_str().unwrap().to_owned(), c["stale"] == true))
        .collect()
}

#[test]
fn a_stale_subject_marks_its_evidence_backed_contributions_and_no_other_subject() {
    let i = Input::parse(&input(&["a", "b"], &["a"])).unwrap();
    let r = build(&i, None);
    let a = stale_flags(&r, "a");
    assert!(
        a.iter().any(|(_, s)| *s),
        "evidence-backed factors go stale"
    );
    assert!(
        a.iter().any(|(_, s)| !*s),
        "an owner estimate cites no evidence and stays unmarked"
    );
    assert!(stale_flags(&r, "b").iter().all(|(_, s)| !*s));
}

#[test]
fn without_a_stale_mark_nothing_is_stale() {
    let i = Input::parse(&input(&["a"], &[])).unwrap();
    let r = build(&i, None);
    assert!(stale_flags(&r, "a").iter().all(|(_, s)| !*s));
}

#[test]
fn a_stale_mark_on_a_hidden_subject_changes_nothing_visible() {
    let visible: BTreeSet<String> = ["a".to_string()].into();
    let marked = build(
        &Input::parse(&input(&["a", "h"], &["h"])).unwrap(),
        Some(&visible),
    );
    let plain = build(
        &Input::parse(&input(&["a", "h"], &[])).unwrap(),
        Some(&visible),
    );
    assert_eq!(marked, plain);
}

#[test]
fn two_assessments_of_one_subject_are_refused_before_ranking() {
    let err = Input::parse(&input(&["a", "b", "a"], &[])).unwrap_err();
    assert!(err.contains("more than one assessment"), "{err}");
}
