use portfolio_domain::dossier::{build, Action, Dimension};
use portfolio_domain::evaluation::*;
use portfolio_domain::handoff::*;
use portfolio_domain::overlap::Kind;
use portfolio_domain::recommendation::{recommend, Status};

const FIXTURE: &str = include_str!("../../../fixtures/duplication-eval/v1.json");
fn fixture() -> Fixture {
    serde_json::from_str(FIXTURE).unwrap()
}

#[test]
fn evaluation_is_reproducible_and_records_every_label() {
    let (a, b) = (evaluate(&fixture()).unwrap(), evaluate(&fixture()).unwrap());
    assert_eq!(a, b);
    assert_eq!(a.fixture_sha256.len(), 64);
    assert_eq!(a.records.len(), 7);
    assert!(a.analyzers.contains(&"overlap/3".to_string()));
    // Changing the data changes the digest.
    let mut f = fixture();
    f.labels.pop();
    assert_ne!(evaluate(&f).unwrap().fixture_sha256, a.fixture_sha256);
}
#[test]
fn false_duplicates_and_misses_are_reported_not_hidden() {
    let r = evaluate(&fixture()).unwrap();
    let by = |a: &str, b: &str| {
        r.records
            .iter()
            .find(|x| x.a.ends_with(a) && x.b.ends_with(b))
            .unwrap()
    };
    // Same name, different function: not claimed.
    assert_eq!(
        by("repo-a/store", "repo-b/store").outcome,
        Outcome::NotClaimed
    );
    assert_eq!(
        by("repo-a/store", "repo-b/store").reported,
        Some(Kind::SameNameDifferentFunction)
    );
    // Wording overlaps but the owner says distinct: a recorded false duplicate.
    assert_eq!(
        by("repo-a/docs", "repo-c/apidoc").outcome,
        Outcome::RejectedFalseDuplicate
    );
    // Differently worded overlap the matcher cannot see: a recorded miss.
    assert_eq!(by("repo-a/auth", "repo-c/login").outcome, Outcome::Missed);
    // Complementary is reported as such and never counted as a duplicate.
    assert_eq!(
        by("repo-a/http-gateway", "repo-c/gate-cli").reported,
        Some(Kind::Complementary)
    );
    assert_eq!(
        by("repo-a/http-gateway", "repo-c/gate-cli").outcome,
        Outcome::NotClaimed
    );
    assert_eq!((r.true_positives, r.false_positives, r.missed), (2, 1, 1));
    assert_eq!(
        (r.precision_permille, r.recall_permille),
        (Some(666), Some(666))
    );
}
#[test]
fn small_fixtures_state_their_confidence_limit() {
    let r = evaluate(&fixture()).unwrap();
    assert!(
        r.confidence_limit.contains("7 labels") && r.confidence_limit.contains("estimate nothing")
    );
    let mut f = fixture();
    f.labels.clear();
    let r = evaluate(&f).unwrap();
    assert_eq!((r.precision_permille, r.recall_permille), (None, None));
}
#[test]
fn undisclosed_functionality_loss_is_counted() {
    let mut f = fixture();
    // repo-a documents `store` and `docs` that repo-b lacks, so merging loses them; label one real, one invented.
    f.labels[0].expected_loss = vec![
        "docs-capabilities/1/repo-a/store".into(),
        "docs-capabilities/1/repo-a/invented".into(),
    ];
    let r = evaluate(&f).unwrap();
    assert_eq!(r.undisclosed_loss, 1);
    assert_eq!(
        r.records[0].undisclosed_loss,
        ["docs-capabilities/1/repo-a/invented"]
    );
}
#[test]
fn unlabelled_reported_overlaps_are_counted_separately() {
    let mut f = fixture();
    f.labels.remove(1); // auth <-> session-check is still reported
    assert_eq!(evaluate(&f).unwrap().unlabelled_reported, 1);
}

fn proposal() -> Result<Proposal, Refusal> {
    use portfolio_domain::content::*;
    let f = fixture();
    let cands: Vec<Candidate> = f
        .repos
        .iter()
        .flat_map(|r| {
            extract(&ContentFile {
                repository_id: r.repository_id.clone(),
                path: "README.md".into(),
                commit: r.commit.clone(),
                blob_id: "fixture".into(),
                text: r.readme.clone(),
            })
            .0
        })
        .collect();
    let o = portfolio_domain::overlap::compare(&cands, &f.facts, &|_| false, 99)
        .items
        .into_iter()
        .find(|o| {
            o.a.contract.ends_with("repo-a/http-gateway")
                && o.b.contract.ends_with("repo-b/edge-router")
        })
        .unwrap();
    let of = |r: &str| -> Vec<Candidate> {
        cands
            .iter()
            .filter(|c| c.repository_id == r)
            .cloned()
            .collect()
    };
    let d = build(
        &o,
        &of("repo-a"),
        &of("repo-b"),
        &f.facts,
        &f.decisions,
        &|_| false,
    );
    assert!(d
        .findings
        .iter()
        .any(|x| x.dimension == Dimension::Operations));
    propose(&d, &recommend(&d), "mill-board")
}
#[test]
fn handoff_is_a_proposal_that_authorizes_nothing_and_matches_the_golden_fixture() {
    let p = proposal().unwrap();
    assert_eq!(
        (p.contract.as_str(), p.schema_version),
        ("portfolio-handoff-v1", 1)
    );
    assert_eq!(p.proposed_action, Action::Consolidate);
    assert!(p.authorization.starts_with("Not authorized"));
    assert_eq!(p.id.len(), 64);
    assert_eq!(proposal().unwrap(), p);
    let golden: Proposal = serde_json::from_str(include_str!(
        "../../../contracts/v2/examples/handoff-proposal.json"
    ))
    .unwrap();
    assert_eq!(golden, p);
}
#[test]
fn handoff_rejects_approval_fields_and_unknown_versions_fail_closed() {
    let mut v: serde_json::Value = serde_json::to_value(proposal().unwrap()).unwrap();
    v["approved"] = true.into();
    assert!(serde_json::from_value::<Proposal>(v).is_err());
    let mut v: serde_json::Value = serde_json::to_value(proposal().unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("authorization");
    assert!(serde_json::from_value::<Proposal>(v).is_err());
    for (k, bad) in [
        ("authorization", serde_json::json!("Approved")),
        ("contract", serde_json::json!("portfolio-handoff-v9")),
        ("schema_version", serde_json::json!(2)),
    ] {
        let mut v: serde_json::Value = serde_json::to_value(proposal().unwrap()).unwrap();
        v[k] = bad;
        assert!(serde_json::from_value::<Proposal>(v).is_err(), "{k}");
    }
}
#[test]
fn no_proposal_for_conflicts_insufficient_evidence_or_decided_pairs() {
    use portfolio_domain::dossier::OwnerDecision;
    let f = fixture();
    let _ = (Status::Advisory, &f);
    let dec = |id: &str, a: Action| OwnerDecision {
        id: id.into(),
        repositories: ["repo-a".to_string()].into(),
        text: "t".into(),
        stance: a,
        source: "s".into(),
    };
    for (decisions, want) in [
        (
            vec![dec("D1", Action::Retain), dec("D2", Action::Retire)],
            Refusal::ConflictingDecisions,
        ),
        (vec![dec("D1", Action::Retain)], Refusal::AlreadyDecided),
    ] {
        use portfolio_domain::content::*;
        let cands: Vec<Candidate> = f
            .repos
            .iter()
            .flat_map(|r| {
                extract(&ContentFile {
                    repository_id: r.repository_id.clone(),
                    path: "README.md".into(),
                    commit: r.commit.clone(),
                    blob_id: "x".into(),
                    text: r.readme.clone(),
                })
                .0
            })
            .collect();
        let o = portfolio_domain::overlap::compare(&cands, &f.facts, &|_| false, 99)
            .items
            .remove(0);
        let d = build(&o, &cands, &cands, &f.facts, &decisions, &|_| false);
        assert_eq!(propose(&d, &recommend(&d), "mill-board").unwrap_err(), want);
    }
}
#[test]
fn loss_disclosure_is_measured_for_non_overlap_recommendations_too() {
    let mut f = fixture();
    let i = f
        .labels
        .iter()
        .position(|l| l.a.ends_with("repo-a/store") && l.b.ends_with("repo-b/store"))
        .unwrap();
    f.labels[i].expected_loss = vec!["docs-capabilities/1/repo-a/store".into()];
    let r = evaluate(&f).unwrap();
    assert_eq!(r.records[i].reported, Some(Kind::SameNameDifferentFunction));
    assert!(r.records[i].undisclosed_loss.is_empty());
}
#[test]
fn repeated_pair_labels_are_rejected_even_reversed() {
    let mut f = fixture();
    let mut dup = f.labels[0].clone();
    f.labels.push(dup.clone());
    assert!(evaluate(&f).is_err());
    f.labels.pop();
    std::mem::swap(&mut dup.a, &mut dup.b);
    f.labels.push(dup);
    assert!(evaluate(&f).is_err());
}
#[test]
fn handoff_id_must_match_the_content_it_names() {
    let p = proposal().unwrap();
    let v = serde_json::to_value(&p).unwrap();
    assert_eq!(serde_json::from_value::<Proposal>(v.clone()).unwrap(), p);
    for (k, bad) in [
        ("rationale", serde_json::json!("edited")),
        ("proposed_action", serde_json::json!("retire")),
        ("id", serde_json::json!("0".repeat(64))),
    ] {
        let mut e = v.clone();
        e[k] = bad;
        assert!(serde_json::from_value::<Proposal>(e).is_err(), "{k}");
    }
}
