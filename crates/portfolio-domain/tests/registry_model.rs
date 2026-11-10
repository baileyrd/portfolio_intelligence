use portfolio_domain::registry::*;
use serde_json::{json, Value};
fn cases() -> Value {
    serde_json::from_str(include_str!(
        "../../../contracts/v1/examples/identity-evidence.json"
    ))
    .unwrap()
}
fn case(name: &str) -> Value {
    let mut v = cases()[name].clone();
    v["contract"] = json!(CONTRACT);
    v
}
fn envelope(name: &str) -> Envelope {
    serde_json::from_value(case(name)).unwrap()
}
fn rejected(v: Value) {
    assert!(serde_json::from_value::<Envelope>(v)
        .and_then(|e| e.validate().map_err(serde::de::Error::custom))
        .is_err());
}
#[test]
fn accepted_design_cases_preserve_raw_provenance_and_separate_dimensions() {
    for name in ["research", "shared", "conflict", "decision"] {
        let e = envelope(name);
        e.validate().unwrap();
        assert_eq!(serde_json::to_value(&e).unwrap(), case(name));
    }
    let r = envelope("research");
    assert!(!r.entities.iter().any(|e| e.kind == EntityKind::Repository));
    assert!(r.claims.iter().any(|c| c.basis == Basis::Inferred));
    assert!(r
        .claims
        .iter()
        .any(|c| c.content_status == portfolio_domain::Status::Planned));
    let shared = envelope("shared");
    assert_eq!(
        shared
            .claims
            .iter()
            .filter(|c| c.predicate == Predicate::UsesRepository
                && c.value.entity() == Some("repo-shared"))
            .count(),
        2
    );
    assert_eq!(
        shared
            .claims
            .iter()
            .filter(|c| c.subject == "prj-a" && c.predicate == Predicate::UsesRepository)
            .count(),
        2
    );
    assert!(shared
        .claims
        .iter()
        .any(|c| matches!(c.value, portfolio_domain::registry::Value::Ownership(_))));
}
#[test]
fn closed_wire_contract_rejects_versions_fields_variants_and_missing_nullable_fields() {
    for (path, value) in [
        ("/contract", json!("portfolio-semantics-draft-2")),
        ("/entities/0/kind", json!("task")),
        ("/claims/0/predicate", json!("guess")),
        ("/claims/2/value", json!("abandoned")),
        ("/claims/0/basis", json!("trusted_ai")),
        ("/evidence/0/source/source", json!("database")),
    ] {
        let mut v = case("research");
        *v.pointer_mut(path).unwrap() = value;
        rejected(v);
    }
    let mut v = case("research");
    v["extra"] = json!(true);
    rejected(v);
    for key in ["valid_from", "decision_id", "valid_until"] {
        let mut v = case("research");
        v["claims"][0].as_object_mut().unwrap().remove(key);
        rejected(v);
    }
    let mut v = case("shared");
    v["claims"][0]["value"]["unknown"] = json!(true);
    rejected(v);
}
#[test]
fn integrity_endpoint_basis_and_reference_negative_cases() {
    for (name, path, value) in [
        ("shared", "/entities/1/id", json!("prj-a")),
        ("research", "/registry_id", json!("")),
        ("research", "/evidence/0/raw_content", json!("tampered")),
        ("research", "/evidence/0/source/scope_id", json!("")),
        ("shared", "/claims/0/subject", json!("absent")),
        ("shared", "/claims/0/value/entity_id", json!("absent")),
        ("shared", "/claims/0/value/entity_id", json!("impl-a")),
        ("shared", "/claims/0/value", json!("repo-shared")),
        ("research", "/claims/0/evidence_ids", json!([])),
        ("research", "/claims/0/evidence_ids", json!(["absent"])),
        (
            "research",
            "/claims/0/evidence_ids",
            json!(["ev-r", "ev-r"]),
        ),
        ("research", "/claims/0/basis", json!("inferred")),
        ("research", "/claims/0/decision_id", json!("absent")),
        ("research", "/claims/5/derived_from", json!(["absent"])),
        ("research", "/claims/5/derived_from", json!(["r-inferred"])),
        ("research", "/claims/0/supersedes", json!(["r-goal"])),
        ("decision", "/claims/2/basis", json!("observed")),
        ("decision", "/claims/2/decision_id", json!(null)),
        ("decision", "/claims/2/value/entity_id", json!("impl-d2")),
        ("decision", "/claims/2/content_status", json!("planned")),
        ("decision", "/decisions/0/predicate", json!("maturity")),
        (
            "decision",
            "/decisions/0/authorization_evidence_ids",
            json!([]),
        ),
        (
            "decision",
            "/decisions/0/authorization_evidence_ids",
            json!(["absent"]),
        ),
        ("decision", "/decisions/0/illustrative", json!(false)),
        ("decision", "/decisions/1/context", json!("other")),
        ("conflict", "/conflicts/0/claim_ids", json!(["c-active"])),
        (
            "conflict",
            "/conflicts/0/claim_ids",
            json!(["c-active", "absent"]),
        ),
        (
            "conflict",
            "/conflicts/1/supersedes",
            json!(["conflict-original"]),
        ),
        (
            "decision",
            "/conflicts/0/supersedes",
            json!(["late-canonical-conflict"]),
        ),
        ("research", "/missing/0/subject", json!("absent")),
        ("research", "/claims/0/valid_from", json!("yesterday")),
        ("shared", "/claims/14/value/occurred_at", json!("bad")),
    ] {
        let mut v = case(name);
        *v.pointer_mut(path).unwrap() = value;
        rejected(v);
    }
    let mut v = case("decision");
    v["claims"][1]["content_status"] = json!("planned");
    rejected(v);
    let mut v = case("conflict");
    v["claims"][0]["supersedes"] = json!(["c-correction"]);
    rejected(v);
}
#[test]
fn temporal_refs_normalized_offsets_and_canonical_intervals() {
    for (path, value) in [
        ("/claims/5/recorded_at", json!("2026-11-05T12:00:00Z")),
        ("/conflicts/0/recorded_at", json!("2026-11-03T12:00:00Z")),
        ("/conflicts/1/recorded_at", json!("2026-11-05T12:00:00Z")),
        ("/decisions/3/approved_at", json!("2026-11-07T12:00:00Z")),
        ("/claims/5/valid_until", json!(null)),
        ("/claims/5/valid_until", json!("2026-11-04T12:00:00Z")),
    ] {
        let mut v = case("decision");
        *v.pointer_mut(path).unwrap() = value;
        rejected(v);
    }
    let mut e = envelope("decision");
    e.claims[5].valid_from = Some("2026-11-01T06:00:00-06:00".into());
    e.validate().unwrap();
    let mut v = case("research");
    v["claims"][0]["valid_from"] = json!("2026-11-03T00:00:00Z");
    v["claims"][0]["valid_until"] = json!("2026-11-02T00:00:00Z");
    rejected(v);
}
#[test]
fn timestamp_profile_orders_offsets_fractions_and_half_open_unknown_bounds() {
    assert_eq!(
        Instant::parse("2026-11-01T12:00:00.000Z").unwrap(),
        Instant::parse("2026-11-01t06:00:00-06:00").unwrap()
    );
    assert!(
        Instant::parse("2026-11-01T12:00:00.1234567891Z").unwrap()
            < Instant::parse("2026-11-01T12:00:00.1234567892Z").unwrap()
    );
    assert_eq!(
        Instant::parse("2024-03-01T00:00:00Z").unwrap(),
        Instant::parse("2024-02-29T23:00:00-01:00").unwrap()
    );
    for bad in [
        "",
        "0000-01-01T00:00:00Z",
        "2026-02-29T00:00:00Z",
        "2024-04-31T00:00:00Z",
        "2026-01-01T24:00:00Z",
        "2026-01-01T00:00:60Z",
        "2026-01-01T00:00:00-00:00",
        "2026-01-01T00:00:00.Z",
        "2026-01-01T00:00:00+24:00",
        "2026-01-01T00:00:00Zjunk",
    ] {
        assert!(Instant::parse(bad).is_err(), "{bad}");
    }
    let d = &envelope("decision").decisions[0];
    let end = Instant::parse(d.effective_until.as_ref().unwrap()).unwrap();
    assert_eq!(
        applicability(&d.effective_from, &d.effective_until, &end).unwrap(),
        Applicability::Outside
    );
    assert_eq!(
        applicability(&None, &None, &end).unwrap(),
        Applicability::Uncertain
    );
}
#[test]
fn temporal_hierarchy_cycles_reject_overlap_allow_disjoint_revisions() {
    let mut e = envelope("shared");
    let mut a = e.claims[0].clone();
    a.id = "a-parent".into();
    a.predicate = Predicate::PartOf;
    a.value = portfolio_domain::registry::Value::Entity(EntityValue {
        entity_id: "prj-b".into(),
    });
    let mut b = a.clone();
    b.id = "b-parent".into();
    b.subject = "prj-b".into();
    b.value = portfolio_domain::registry::Value::Entity(EntityValue {
        entity_id: "prj-a".into(),
    });
    e.claims.extend([a, b]);
    assert!(e.validate().is_err());
    let n = e.claims.len();
    e.claims[n - 2].valid_until = Some("2026-11-02T00:00:00Z".into());
    e.claims[n - 1].valid_from = Some("2026-11-02T00:00:00Z".into());
    e.validate().unwrap();
    e.claims[n - 1].value = portfolio_domain::registry::Value::Entity(EntityValue {
        entity_id: "prj-b".into(),
    });
    assert!(e.validate().is_err());
}
#[test]
fn successor_preserves_evidence_history_entity_kind_and_missingness() {
    let e = envelope("conflict");
    let mut next = e.clone();
    next.entities[0].label = "New display label".into();
    e.validate_successor(&next).unwrap();
    let mut backdated = e.clone();
    let mut new = e.claims[0].clone();
    new.id = "new-but-backdated".into();
    backdated.claims.push(new);
    assert!(e.validate_successor(&backdated).is_err());
    next.evidence[0].raw_content.push('x');
    assert!(e.validate_successor(&next).is_err());
    let mut next = e.clone();
    next.claims.remove(0);
    assert!(e.validate_successor(&next).is_err());
    let e = envelope("research");
    let mut next = e.clone();
    next.missing.clear();
    assert!(e.validate_successor(&next).is_err());
    let mut next = e.clone();
    next.entities[0].kind = EntityKind::Project;
    assert!(e.validate_successor(&next).is_err());
    let mut next = e.clone();
    next.registry_id = "other".into();
    assert!(e.validate_successor(&next).is_err());
}
#[test]
fn v1_and_model_are_separate_wire_families() {
    let v1 = include_str!("../../../fixtures/portfolio-v1.json");
    assert!(serde_json::from_str::<Envelope>(v1).is_err());
    assert!(serde_json::from_value::<portfolio_domain::Portfolio>(case("research")).is_err());
    serde_json::from_str::<portfolio_domain::Portfolio>(v1)
        .unwrap()
        .validate()
        .unwrap();
}
#[test]
fn documented_model_example_is_valid_but_explicitly_illustrative() {
    let e: Envelope =
        serde_json::from_str(include_str!("../../../contracts/v2/example.json")).unwrap();
    e.validate().unwrap();
    assert!(e.illustrative);
    assert!(e.decisions.is_empty());
}
