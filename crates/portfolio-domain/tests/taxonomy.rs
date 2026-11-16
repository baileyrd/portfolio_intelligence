use portfolio_domain::registry::*;
use portfolio_domain::taxonomy::*;
use portfolio_domain::Status;

const REG: &str = "reg";

fn entity(id: &str, kind: EntityKind, label: &str) -> Entity {
    Entity {
        id: id.into(),
        kind,
        label: label.into(),
    }
}
fn claim(
    id: &str,
    subject: &str,
    p: Predicate,
    target: &str,
    status: Status,
    basis: Basis,
) -> Claim {
    Claim {
        id: id.into(),
        subject: subject.into(),
        predicate: p,
        value: Value::Entity(EntityValue {
            entity_id: target.into(),
        }),
        basis,
        content_status: status,
        evidence_ids: vec!["ev".into()],
        derived_from: vec![],
        analyzer: "test/1".into(),
        decision_id: None,
        valid_from: None,
        valid_until: None,
        recorded_at: "2026-11-01T12:00:00Z".into(),
        supersedes: vec![],
    }
}
#[test]
fn ids_depend_on_contract_and_location_not_labels() {
    let a = capability_id(REG, "http-gateway/v1").unwrap();
    assert_eq!(a, capability_id(REG, "http-gateway/v1").unwrap());
    assert_ne!(a, capability_id(REG, "http-gateway/v2").unwrap());
    assert_ne!(a, capability_id("other", "http-gateway/v1").unwrap());
    assert_ne!(a, capability_id(REG, "HTTP-gateway/v1").unwrap());
    let i = implementation_id(REG, "repo-a", "src/gw.rs").unwrap();
    assert_ne!(
        i,
        implementation_id(REG, "repo-a", "src/gateway.rs").unwrap()
    );
    assert_ne!(i, implementation_id(REG, "repo-b", "src/gw.rs").unwrap());
    // Domain separation and field framing: no collision across kinds or field splits.
    assert_ne!(
        implementation_id(REG, "ab", "c").unwrap(),
        implementation_id(REG, "a", "bc").unwrap()
    );
    assert_ne!(
        capability_id("a", "b").unwrap(),
        implementation_id("a", "b", "c").unwrap()
    );
}
#[test]
fn hostile_identity_input_is_rejected() {
    assert!(capability_id(REG, "").is_err());
    assert!(capability_id(REG, "a\nb").is_err());
    assert!(capability_id(REG, &"x".repeat(513)).is_err());
    assert!(implementation_id(REG, "r", "p\0").is_err());
}
#[test]
fn length_and_empty_boundaries_and_format_characters() {
    assert!(capability_id(REG, &"x".repeat(512)).is_ok());
    assert!(capability_id("", "c").is_err());
    assert!(implementation_id(REG, "", "p").is_err());
    // Documents current behaviour (D46, no normalization): Cf characters are accepted and distinct.
    let plain = capability_id(REG, "gateway").unwrap();
    assert_ne!(plain, capability_id(REG, "gate\u{200b}way").unwrap());
    assert!(capability_id(REG, "\u{202e}gateway").is_ok());
}
fn registry() -> (Vec<Entity>, Vec<Claim>) {
    let gw1 = capability_id(REG, "gateway/v1").unwrap();
    let gw2 = capability_id(REG, "gateway/v2").unwrap();
    let ia = implementation_id(REG, "repo-a", "src/gw.rs").unwrap();
    let ib = implementation_id(REG, "repo-b", "lib/gw.py").unwrap();
    let ic = implementation_id(REG, "repo-b", "lib/other.py").unwrap();
    let entities = vec![
        entity(&gw1, EntityKind::Capability, "Gateway"),
        entity(&gw2, EntityKind::Capability, "Gateway"),
        entity(&ia, EntityKind::Implementation, "gw"),
        entity(&ib, EntityKind::Implementation, "gw"),
        entity(&ic, EntityKind::Implementation, "other"),
        entity("repo-a", EntityKind::Repository, "A"),
        entity("repo-b", EntityKind::Repository, "B"),
    ];
    use Predicate::*;
    let (o, i, pl) = (Status::Observed, Basis::Inferred, Status::Planned);
    let ob = Basis::Observed;
    let claims = vec![
        claim("p1", &ia, Provides, &gw1, o, ob),
        claim("l1", &ia, LocatedIn, "repo-a", o, ob),
        claim("p2", &ib, Provides, &gw1, o, i),
        claim("l2", &ib, LocatedIn, "repo-b", o, ob),
        claim("p3", &ic, Provides, &gw2, pl, ob),
        claim("l3", &ic, LocatedIn, "repo-b", pl, ob),
    ];
    (entities, claims)
}
#[test]
fn same_name_different_contract_stay_distinct_and_one_capability_spans_repositories() {
    let (e, c) = registry();
    let idx = index(&e, &c);
    assert_eq!(idx.len(), 2);
    assert_ne!(idx[0].capability.id, idx[1].capability.id);
    assert_eq!(idx[0].capability.label, idx[1].capability.label);
    let gw1 = idx
        .iter()
        .find(|x| x.capability.id == capability_id(REG, "gateway/v1").unwrap())
        .unwrap();
    let repos: Vec<_> = gw1
        .provisions
        .iter()
        .flat_map(|p| p.repositories.clone())
        .collect();
    assert_eq!(gw1.provisions.len(), 2);
    assert!(repos.contains(&"repo-a") && repos.contains(&"repo-b"));
}
#[test]
fn planned_and_inferred_remain_distinct_from_observed() {
    let (e, c) = registry();
    let idx = index(&e, &c);
    let all: Vec<_> = idx.iter().flat_map(|x| &x.provisions).collect();
    let planned = all.iter().find(|p| p.claim_id == "p3").unwrap();
    assert_eq!(
        (planned.status, planned.basis),
        (Status::Planned, Basis::Observed)
    );
    assert_eq!(planned.repositories, ["repo-b"]);
    let inferred = all.iter().find(|p| p.claim_id == "p2").unwrap();
    assert_eq!(
        (inferred.status, inferred.basis),
        (Status::Observed, Basis::Inferred)
    );
}
#[test]
fn location_status_must_match_provision_status() {
    let (e, mut c) = registry();
    c.retain(|x| x.id != "l3"); // planned provision loses its planned location
    let idx = index(&e, &c);
    let planned = idx
        .iter()
        .flat_map(|x| &x.provisions)
        .find(|p| p.claim_id == "p3")
        .unwrap();
    assert!(planned.repositories.is_empty());
}
#[test]
fn hidden_claims_yield_no_provision_and_no_equivalence_is_inferred() {
    let (e, mut c) = registry();
    c.retain(|x| x.id != "p2" && x.id != "l2"); // access to that evidence was lost
    let idx = index(&e, &c);
    let gw1 = idx
        .iter()
        .find(|x| x.capability.id == capability_id(REG, "gateway/v1").unwrap())
        .unwrap();
    assert_eq!(gw1.provisions.len(), 1);
    // A capability with no visible provision lists none: absence is not nonexistence.
    c.clear();
    assert!(index(&e, &c).iter().all(|x| x.provisions.is_empty()));
}
#[test]
fn relocation_changes_implementation_identity_but_label_edits_do_not() {
    let ids = |e: &[Entity], c: &[Claim]| -> Vec<String> {
        index(e, c)
            .iter()
            .flat_map(|x| x.provisions.iter().map(|p| p.implementation.id.clone()))
            .collect()
    };
    let (mut e, c) = registry();
    let before = ids(&e, &c);
    let ia = implementation_id(REG, "repo-a", "src/gw.rs").unwrap();
    e.iter_mut().find(|x| x.id == ia).unwrap().label = "renamed".into();
    assert_eq!(before, ids(&e, &c));
    assert_ne!(
        ia,
        implementation_id(REG, "repo-a", "src/moved/gw.rs").unwrap()
    );
}
#[test]
fn taxonomy_cannot_produce_canonical_or_owner_approved_claims() {
    // The index only reads `provides`; a canonical claim stays rejected by the model without a decision.
    let (_, c) = registry();
    assert!(c
        .iter()
        .all(|x| x.predicate != Predicate::CanonicalImplementation));
    let mut env = Envelope {
        contract: CONTRACT.into(),
        illustrative: false,
        registry_id: REG.into(),
        entities: registry().0,
        evidence: vec![],
        claims: vec![],
        decisions: vec![],
        conflicts: vec![],
        missing: vec![],
    };
    let gw1 = capability_id(REG, "gateway/v1").unwrap();
    let ia = implementation_id(REG, "repo-a", "src/gw.rs").unwrap();
    let mut canon = claim(
        "c",
        &gw1,
        Predicate::CanonicalImplementation,
        &ia,
        Status::Observed,
        Basis::OwnerApproved,
    );
    canon.evidence_ids.clear();
    env.claims.push(canon);
    assert!(env.validate().is_err());
}
#[test]
fn provides_needs_an_implementation_and_locations_need_a_visible_repository() {
    let (mut e, mut c) = registry();
    let gw1 = capability_id(REG, "gateway/v1").unwrap();
    let ia = implementation_id(REG, "repo-a", "src/gw.rs").unwrap();
    let provisions = |e: &[Entity], c: &[Claim]| -> Vec<(String, Vec<String>)> {
        index(e, c)
            .iter()
            .flat_map(|x| &x.provisions)
            .filter(|p| p.implementation.id == ia)
            .map(|p| {
                (
                    p.claim_id.into(),
                    p.repositories.iter().map(|r| r.to_string()).collect(),
                )
            })
            .collect()
    };
    // A repository outside the visible set is not listed.
    c.push(claim(
        "l9",
        &ia,
        Predicate::LocatedIn,
        "hidden",
        Status::Observed,
        Basis::Observed,
    ));
    assert_eq!(provisions(&e, &c), [("p1".into(), vec!["repo-a".into()])]);
    // A located_in target that is not a repository is not listed either.
    c.push(claim(
        "l8",
        &ia,
        Predicate::LocatedIn,
        &gw1,
        Status::Observed,
        Basis::Observed,
    ));
    assert_eq!(provisions(&e, &c)[0].1, ["repo-a"]);
    // A non-implementation subject yields no provision.
    e.iter_mut().find(|x| x.id == ia).unwrap().kind = EntityKind::Component;
    assert!(provisions(&e, &c).is_empty());
}
