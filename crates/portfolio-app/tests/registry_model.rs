use portfolio_app::registry::*;
use portfolio_domain::{registry::*, Status};
use serde_json::Value as Json;
const T1: &str = "2026-11-01T12:00:00Z";
const T2: &str = "2026-11-02T12:00:00Z";
const T3: &str = "2026-11-03T12:00:00Z";
const T4: &str = "2026-11-04T12:00:00Z";
const T5: &str = "2026-11-05T12:00:00Z";
const T6: &str = "2026-11-06T12:00:00Z";
fn example(name: &str) -> Envelope {
    let v: Json = serde_json::from_str(include_str!(
        "../../../contracts/v1/examples/identity-evidence.json"
    ))
    .unwrap();
    let mut v = v[name].clone();
    v["contract"] = CONTRACT.into();
    serde_json::from_value(v).unwrap()
}
// Test-only trust boundary: exact out-of-band registry, decision and evidence allowlist.
// No implementation like this is wired to CLI/production. Never derive an allowlist from incoming data.
struct TestAuthority {
    registry: String,
    decisions: Vec<Decision>,
    evidence: Vec<Evidence>,
}
impl TestAuthority {
    fn fixture(e: &Envelope) -> Self {
        Self {
            registry: e.registry_id.clone(),
            decisions: e.decisions.clone(),
            evidence: e.evidence.clone(),
        }
    }
}
impl DecisionAuthority for TestAuthority {
    fn verify(&self, registry: &str, d: &Decision, evidence: &[&Evidence]) -> bool {
        registry == self.registry
            && self.decisions.contains(d)
            && evidence.len() == d.authorization_evidence_ids.len()
            && evidence.iter().all(|e| self.evidence.contains(e))
    }
}
struct Access {
    allowed: bool,
    revoked: Option<String>,
}
impl RegistryAccess for Access {
    fn can_read(&self, s: &SourceRef) -> bool {
        self.allowed
            && self.revoked.as_ref() != Some(&s.record_id)
            && s.scope_id == "synthetic-private-fixture"
    }
}
fn all() -> Access {
    Access {
        allowed: true,
        revoked: None,
    }
}
fn test_input(name: &str) -> Envelope {
    let mut e = example(name);
    e.illustrative = false;
    for d in &mut e.decisions {
        d.illustrative = false;
    }
    e
}
fn timed_decisions() -> Envelope {
    let mut e = test_input("decision");
    // Explicitly establish observed support applicability for the temporal resolution test.
    // Original illustrative examples remain unchanged and have unknown support bounds.
    for c in e
        .claims
        .iter_mut()
        .filter(|c| c.predicate == Predicate::Provides)
    {
        c.valid_from = Some(T1.into());
        c.valid_until = Some("2026-12-01T00:00:00Z".into());
    }
    e
}
#[test]
fn discovery_never_exercises_authority_and_examples_are_rejected() {
    assert!(RegistryModel::discover(example("research"), &all()).is_err());
    assert!(RegistryModel::discover(test_input("decision"), &all()).is_err());
    let e = timed_decisions();
    assert!(RegistryModel::record_authorized(e.clone(), &all(), &NoAuthority).is_err());
    let authority = TestAuthority::fixture(&e);
    RegistryModel::record_authorized(e, &all(), &authority).unwrap();
    let e = example("decision");
    assert!(
        RegistryModel::record_authorized(e.clone(), &all(), &TestAuthority::fixture(&e)).is_err()
    );
}
#[test]
fn exact_authorization_rejects_registry_principal_scope_context_choice_and_time_substitution() {
    let e = timed_decisions();
    let authority = TestAuthority::fixture(&e);
    for mode in 0..8 {
        let mut bad = e.clone();
        match mode {
            0 => bad.registry_id = "other-registry".into(),
            1 => bad.decisions[0].authorized_by.record_id = "other-owner".into(),
            2 => bad.decisions[0].authorized_by.scope_id = "other-scope".into(),
            3 => {
                for d in &mut bad.decisions {
                    d.context = "unapproved use".into();
                }
            }
            4 => {
                bad.decisions[0].selected = "impl-d2".into();
                bad.claims[2].value = Value::Entity(EntityValue {
                    entity_id: "impl-d2".into(),
                });
            }
            5 => {
                bad.decisions[0].effective_from = Some(T2.into());
                bad.claims[2].valid_from = Some(T2.into());
            }
            6 => bad.decisions[0].approved_at = "2026-10-30T00:00:00Z".into(),
            _ => bad.evidence[1].source.record_id = "forged-approval-location".into(),
        }
        assert!(
            RegistryModel::record_authorized(bad, &all(), &authority).is_err(),
            "mode {mode}"
        );
    }
    assert!(RegistryModel::record_authorized(
        e,
        &Access {
            allowed: false,
            revoked: None
        },
        &authority
    )
    .is_err());
}
#[test]
fn late_discovery_conflict_resolution_knowledge_and_effective_boundaries() {
    let e = timed_decisions();
    let authority = TestAuthority::fixture(&e);
    let model = RegistryModel::record_authorized(e, &all(), &authority).unwrap();
    let nov3 = model.view(T3, T2, &all(), &authority).unwrap();
    assert!(!nov3
        .decisions
        .iter()
        .any(|d| d.id == "decision-late-contender"));
    assert!(nov3.conflicts.is_empty());
    let nov4 = model.view(T4, T2, &all(), &authority).unwrap();
    assert!(nov4.claims.iter().any(|c| c.claim.id == "d-late-contender"));
    assert!(nov4.conflicts.is_empty());
    let nov5 = model.view(T5, T2, &all(), &authority).unwrap();
    assert_eq!(nov5.conflicts.len(), 1);
    assert_eq!(nov5.conflicts[0].state, ConflictState::Unresolved);
    let nov6 = model.view(T6, T2, &all(), &authority).unwrap();
    let original = nov6
        .conflicts
        .iter()
        .find(|c| c.conflict.id == "late-canonical-conflict")
        .unwrap();
    assert_eq!(original.selection, Selection::Superseded);
    assert!(original.conflict.resolution_decision_id.is_none());
    assert_eq!(
        nov6.conflicts
            .iter()
            .find(|c| c.conflict.id == "late-canonical-resolution")
            .unwrap()
            .state,
        ConflictState::Resolved
    );
    assert_eq!(
        nov6.claims
            .iter()
            .find(|c| c.claim.id == "d-late-contender")
            .unwrap()
            .selection,
        Selection::Superseded
    );
    let outside = model.view(T6, T4, &all(), &authority).unwrap();
    assert!(outside
        .conflicts
        .iter()
        .all(|c| c.state == ConflictState::Outside));
    let at_end = model.view(T6, T3, &all(), &authority).unwrap();
    assert_eq!(
        at_end
            .claims
            .iter()
            .find(|c| c.claim.id == "d-canonical-1")
            .unwrap()
            .applicability,
        Applicability::Outside
    );
    assert_eq!(
        at_end
            .claims
            .iter()
            .find(|c| c.claim.id == "d-canonical-2")
            .unwrap()
            .applicability,
        Applicability::Uncertain
    );
}
#[test]
fn unknown_support_and_time_do_not_become_definitive_resolution() {
    let e = test_input("decision");
    let authority = TestAuthority::fixture(&e);
    let model = RegistryModel::record_authorized(e, &all(), &authority).unwrap();
    let v = model.view(T6, T2, &all(), &authority).unwrap();
    assert_eq!(v.conflicts[1].state, ConflictState::Uncertain);
    assert_eq!(v.conflicts[0].selection, Selection::PossiblySuperseded);
    let e = test_input("conflict");
    let m = RegistryModel::discover(e, &all()).unwrap();
    let v = m.view(T6, T2, &all(), &NoAuthority).unwrap();
    assert_eq!(v.claims.len(), 3);
    assert!(v
        .conflicts
        .iter()
        .all(|c| c.state == ConflictState::Uncertain));
    assert_eq!(
        v.claims
            .iter()
            .find(|c| c.claim.id == "c-active")
            .unwrap()
            .selection,
        Selection::PossiblySuperseded
    );
}
#[test]
fn reopening_and_concurrent_successors_are_append_only_alternatives() {
    let e = timed_decisions();
    let authority = TestAuthority::fixture(&e);
    let base = RegistryModel::record_authorized(e.clone(), &all(), &authority).unwrap();
    let mut next = e.clone();
    let mut reopen = e.conflicts[0].clone();
    reopen.id = "reopen".into();
    reopen.recorded_at = "2026-11-07T12:00:00Z".into();
    reopen.supersedes = vec!["late-canonical-resolution".into()];
    let mut concurrent = reopen.clone();
    concurrent.id = "concurrent".into();
    concurrent.supersedes = vec!["late-canonical-conflict".into()];
    next.conflicts.extend([reopen, concurrent]);
    let updated = base.append_authorized(next, &all(), &authority).unwrap();
    let before = updated.view(T6, T2, &all(), &authority).unwrap();
    assert_eq!(before.conflicts.len(), 2);
    let after = updated
        .view("2026-11-07T12:00:00Z", T2, &all(), &authority)
        .unwrap();
    assert_eq!(after.conflicts.len(), 4);
    assert_eq!(
        after
            .conflicts
            .iter()
            .find(|c| c.conflict.id == "late-canonical-resolution")
            .unwrap()
            .selection,
        Selection::Superseded
    );
    assert_eq!(
        after
            .conflicts
            .iter()
            .filter(|c| c.selection == Selection::Candidate && c.state == ConflictState::Unresolved)
            .count(),
        2
    );
    assert_eq!(
        base.view(T6, T2, &all(), &authority)
            .unwrap()
            .conflicts
            .len(),
        2
    );
}
#[test]
fn source_loss_hides_raw_derived_approval_and_conflict_without_tombstones() {
    let e = test_input("research");
    let m = RegistryModel::discover(e.clone(), &all()).unwrap();
    let mut lost = all();
    lost.revoked = Some("ev-r".into());
    let v = m.view(T6, T2, &lost, &NoAuthority).unwrap();
    assert!(!v.evidence.iter().any(|e| e.id == "ev-r"));
    assert!(!v.claims.iter().any(|c| c.claim.id == "r-inferred"));
    let denied = m
        .view(
            T6,
            T2,
            &Access {
                allowed: false,
                revoked: None,
            },
            &NoAuthority,
        )
        .unwrap();
    assert!(
        denied.evidence.is_empty()
            && denied.claims.is_empty()
            && denied.entities.is_empty()
            && denied.missing.is_empty()
    );
    let e = timed_decisions();
    let a = TestAuthority::fixture(&e);
    let m = RegistryModel::record_authorized(e, &all(), &a).unwrap();
    let mut lost = all();
    lost.revoked = Some("ev-late-approval".into());
    let v = m.view(T6, T2, &lost, &a).unwrap();
    assert!(!v
        .decisions
        .iter()
        .any(|d| d.id == "decision-late-contender"));
    assert!(!v.claims.iter().any(|c| c.claim.id == "d-late-contender"));
    assert!(v.conflicts.is_empty());
    let v = m.view(T6, T2, &all(), &NoAuthority).unwrap();
    assert!(v.decisions.is_empty());
    assert!(v
        .claims
        .iter()
        .all(|c| c.claim.basis != Basis::OwnerApproved));
    let mut lost = all();
    lost.revoked = Some("ev-behavior".into());
    let v = m.view(T6, T2, &lost, &a).unwrap();
    assert!(v.claims.is_empty() && v.decisions.is_empty() && v.conflicts.is_empty());
}
#[test]
fn inactivity_never_changes_lifecycle_or_promotes_plans_and_retirement_is_not_a_command() {
    let e = test_input("shared");
    let m = RegistryModel::discover(e, &all()).unwrap();
    for now in [T2, "2036-11-01T12:00:00Z"] {
        let v = m.view(now, now, &all(), &NoAuthority).unwrap();
        let c = v
            .claims
            .iter()
            .find(|c| c.claim.predicate == Predicate::Lifecycle)
            .unwrap();
        assert_eq!(c.claim.value, Value::Text("dormant".into()));
        assert_eq!(c.applicability, Applicability::Uncertain);
    }
    let mut e = test_input("research");
    let m = RegistryModel::discover(e.clone(), &all()).unwrap();
    let v = m.view(T6, T2, &all(), &NoAuthority).unwrap();
    assert_eq!(v.plans().count(), 1);
    assert!(v
        .observed()
        .all(|c| c.claim.content_status == Status::Observed));
    // An observed source mention is not a canonical retirement, and owner_approved retirement is unsupported.
    e.claims[3].value = Value::Text("retired".into());
    RegistryModel::discover(e.clone(), &all()).unwrap();
    e.claims[3].basis = Basis::OwnerApproved;
    assert!(RegistryModel::discover(e, &all()).is_err());
}
#[test]
fn append_cannot_rewrite_history_or_smuggle_approval_through_discovery() {
    let mut e = timed_decisions();
    let authority = TestAuthority::fixture(&e);
    let m = RegistryModel::record_authorized(e.clone(), &all(), &authority).unwrap();
    e.conflicts[0].reason = "rewritten".into();
    assert!(m.append_authorized(e, &all(), &authority).is_err());
    let base = test_input("research");
    let m = RegistryModel::discover(base.clone(), &all()).unwrap();
    let mut next = base.clone();
    next.claims[0].recorded_at = T2.into();
    assert!(m.append_discovery(next, &all(), &NoAuthority).is_err());
    let e = timed_decisions();
    let mut first = e.clone();
    first.decisions.truncate(1);
    first.claims.truncate(3);
    first.evidence.truncate(2);
    first.conflicts.clear();
    let m = RegistryModel::record_authorized(first, &all(), &authority).unwrap();
    assert!(m.append_discovery(e.clone(), &all(), &authority).is_err());
    m.append_authorized(e, &all(), &authority).unwrap();
}
#[test]
fn superseded_or_inapplicable_support_cannot_establish_canonical_choice() {
    let mut e = timed_decisions();
    let mut removed = e.claims[0].clone();
    removed.id = "support-correction".into();
    removed.value = Value::Entity(EntityValue {
        entity_id: "cap-other".into(),
    });
    removed.supersedes = vec!["d-provides-1".into()];
    e.entities.push(Entity {
        id: "cap-other".into(),
        kind: EntityKind::Capability,
        label: "Different contract".into(),
    });
    e.claims.push(removed);
    let a = TestAuthority::fixture(&e);
    let m = RegistryModel::record_authorized(e, &all(), &a).unwrap();
    let v = m.view(T6, T2, &all(), &a).unwrap();
    assert_eq!(
        v.claims
            .iter()
            .find(|c| c.claim.id == "d-canonical-1")
            .unwrap()
            .applicability,
        Applicability::Outside
    );
    assert_ne!(v.conflicts[1].state, ConflictState::Resolved);
}

fn decision_interval(e: &mut Envelope, id: &str, from: Option<&str>, until: Option<&str>) {
    let d = e.decisions.iter_mut().find(|d| d.id == id).unwrap();
    d.effective_from = from.map(str::to_string);
    d.effective_until = until.map(str::to_string);
    for c in e
        .claims
        .iter_mut()
        .filter(|c| c.decision_id.as_deref() == Some(id))
    {
        c.valid_from = d.effective_from.clone();
        c.valid_until = d.effective_until.clone();
    }
}
fn selected(view: &RegistryView<'_>, id: &str) -> Selection {
    view.claims
        .iter()
        .find(|c| c.claim.id == id)
        .unwrap()
        .selection
}

#[test]
fn review_claim_only_canonical_supersession_cannot_borrow_approval() {
    let mut e = timed_decisions();
    // The trusted allowlist is unchanged: it approves two alternatives, not replacement.
    let authority = TestAuthority::fixture(&e);
    e.claims
        .iter_mut()
        .find(|c| c.id == "d-late-contender")
        .unwrap()
        .supersedes = vec!["d-canonical-1".into()];
    assert!(
        e.validate().is_err(),
        "claim-only supersession must fail structural binding"
    );
    assert!(RegistryModel::record_authorized(e, &all(), &authority).is_err());
}

#[test]
fn review_verified_decision_lineage_controls_replacement_without_claim_edges() {
    for (from, until, effective, expected) in [
        (Some(T1), Some(T3), T2, Selection::Superseded),
        (Some(T2), Some(T3), T1, Selection::Candidate),
        (Some(T2), Some(T3), T2, Selection::Superseded),
        (None, Some(T3), T2, Selection::PossiblySuperseded),
        (Some(T1), None, T2, Selection::PossiblySuperseded),
        (None, None, T2, Selection::PossiblySuperseded),
    ] {
        let mut e = timed_decisions();
        decision_interval(&mut e, "decision-late-resolution", from, until);
        e.claims
            .iter_mut()
            .find(|c| c.id == "d-late-resolution")
            .unwrap()
            .supersedes
            .clear();
        let authority = TestAuthority::fixture(&e);
        let model = RegistryModel::record_authorized(e, &all(), &authority).unwrap();
        let before = model.view(T5, effective, &all(), &authority).unwrap();
        assert_eq!(selected(&before, "d-late-contender"), Selection::Candidate);
        let after = model.view(T6, effective, &all(), &authority).unwrap();
        assert_eq!(
            selected(&after, "d-late-contender"),
            expected,
            "{from:?}..{until:?} at {effective}"
        );
        let mut revoked = all();
        revoked.revoked = Some("ev-late-resolution".into());
        let hidden = model.view(T6, effective, &revoked, &authority).unwrap();
        assert_eq!(selected(&hidden, "d-late-contender"), Selection::Candidate);
        assert!(!hidden
            .claims
            .iter()
            .any(|c| c.claim.id == "d-late-resolution"));
        let mut revoked_authority = TestAuthority {
            registry: authority.registry.clone(),
            decisions: authority.decisions.clone(),
            evidence: authority.evidence.clone(),
        };
        revoked_authority
            .decisions
            .retain(|d| d.id != "decision-late-resolution");
        let hidden = model
            .view(T6, effective, &all(), &revoked_authority)
            .unwrap();
        assert_eq!(selected(&hidden, "d-late-contender"), Selection::Candidate);
        let mut revoked = all();
        revoked.revoked = Some("ev-late-approval".into());
        let hidden = model.view(T6, effective, &revoked, &authority).unwrap();
        assert!(!hidden
            .claims
            .iter()
            .any(|c| c.claim.id == "d-late-contender" || c.claim.id == "d-late-resolution"));
        assert_eq!(selected(&hidden, "d-canonical-1"), Selection::Candidate);
    }
}

#[test]
fn review_known_resolution_preserves_unknown_conflict_overlap() {
    for (from, until) in [(None, Some(T3)), (Some(T1), None), (None, None)] {
        let mut e = timed_decisions();
        decision_interval(&mut e, "decision-late-contender", from, until);
        let authority = TestAuthority::fixture(&e);
        let model = RegistryModel::record_authorized(e, &all(), &authority).unwrap();
        let before = model.view(T5, T2, &all(), &authority).unwrap();
        assert_eq!(before.conflicts[0].state, ConflictState::Uncertain);
        let after = model.view(T6, T2, &all(), &authority).unwrap();
        assert_eq!(after.conflicts[1].state, ConflictState::Uncertain);
        assert_eq!(after.conflicts[0].selection, Selection::PossiblySuperseded);
        let mut revoked = all();
        revoked.revoked = Some("ev-late-resolution".into());
        let hidden = model.view(T6, T2, &revoked, &authority).unwrap();
        assert_eq!(hidden.conflicts.len(), 1);
        assert_eq!(hidden.conflicts[0].state, ConflictState::Uncertain);
        assert_eq!(hidden.conflicts[0].selection, Selection::Candidate);
        revoked.revoked = Some("ev-late-approval".into());
        assert!(model
            .view(T6, T2, &revoked, &authority)
            .unwrap()
            .conflicts
            .is_empty());
        assert!(model
            .view(T6, T4, &all(), &authority)
            .unwrap()
            .conflicts
            .iter()
            .all(|c| c.state == ConflictState::Outside));
    }
}

#[test]
fn review_outside_or_unknown_resolution_does_not_erase_overlap_uncertainty() {
    for (from, until, effective, expected_selection) in [
        (Some(T2), Some(T3), T1, Selection::Candidate),
        (None, Some(T3), T2, Selection::PossiblySuperseded),
        (Some(T1), None, T2, Selection::PossiblySuperseded),
    ] {
        let mut e = timed_decisions();
        decision_interval(&mut e, "decision-late-contender", Some(T1), None);
        decision_interval(&mut e, "decision-late-resolution", from, until);
        let authority = TestAuthority::fixture(&e);
        let model = RegistryModel::record_authorized(e, &all(), &authority).unwrap();
        let view = model.view(T6, effective, &all(), &authority).unwrap();
        assert_eq!(view.conflicts[1].state, ConflictState::Uncertain);
        assert_eq!(view.conflicts[0].selection, expected_selection);
    }
}
#[test]
fn taxonomy_index_follows_current_access_through_the_registry_view() {
    use portfolio_domain::taxonomy::index;
    let model = RegistryModel::discover(test_input("shared"), &all()).unwrap();
    let count = |access: &Access| {
        let v = model.view(T6, T6, access, &NoAuthority).unwrap();
        index(v.entities.iter().copied(), v.claims.iter().map(|c| c.claim))
            .iter()
            .map(|e| e.provisions.len())
            .collect::<Vec<_>>()
    };
    assert_eq!(count(&all()), [2]);
    let revoked = Access {
        allowed: true,
        revoked: Some("ev-shared".into()),
    };
    // Revoked evidence leaves no capability, provision, repository or count behind.
    assert!(count(&revoked).is_empty());
}
