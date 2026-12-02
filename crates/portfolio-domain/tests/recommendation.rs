use portfolio_domain::content::*;
use portfolio_domain::dossier::*;
use portfolio_domain::overlap::{compare, RepoFacts};
use portfolio_domain::recommendation::*;

fn caps(repo: &str, body: &str) -> Vec<Candidate> {
    extract(&ContentFile {
        repository_id: repo.into(),
        path: "README.md".into(),
        commit: "c1".into(),
        blob_id: "b".into(),
        text: format!("## Capabilities\n{body}\n"),
    })
    .0
}
fn facts(repo: &str, pk: &[&str], dep: &[&str]) -> RepoFacts {
    let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
    RepoFacts {
        repository_id: repo.into(),
        commit: "c1".into(),
        packages: set(pk),
        dependencies: set(dep),
        paths: Default::default(),
    }
}
fn decision(id: &str, stance: Action) -> OwnerDecision {
    OwnerDecision {
        id: id.into(),
        repositories: ["repo-a".to_string()].into(),
        text: "t".into(),
        stance,
        source: "s".into(),
    }
}
fn rec(a: &str, b: &str, f: &[RepoFacts], d: &[OwnerDecision]) -> Recommendation {
    let (a, b) = (caps("repo-a", a), caps("repo-b", b));
    let all: Vec<Candidate> = a.iter().chain(&b).cloned().collect();
    let o = compare(&all, f, &|_| false, 10).items.remove(0);
    recommend(&build(&o, &a, &b, f, d, &|_| false))
}
const GW: &str = "- `http-gateway`: Routes incoming HTTP requests to backend services";
const ER: &str = "- `edge-router`: Routes incoming HTTP requests to backend services quickly";

fn known() -> Vec<RepoFacts> {
    vec![facts("repo-a", &[], &[]), facts("repo-b", &[], &[])]
}

#[test]
fn identical_coverage_is_consolidate_but_stays_low_without_interface_evidence() {
    let r = rec(GW, ER, &known(), &[]);
    assert_eq!(
        (r.status, r.action),
        (Status::Advisory, Some(Action::Consolidate))
    );
    // Shared structure is not interface evidence, so confidence stays Low.
    assert_eq!(r.confidence, Confidence::Low);
    assert!(r.potential_loss.is_empty());
    assert!(r
        .remaining_validation
        .iter()
        .any(|v| v.starts_with("Behavior")));
}
#[test]
fn one_sided_extras_recommend_reuse_and_name_the_larger_side() {
    let r = rec(
        GW,
        &format!("{ER}\n- `auth`: Verifies signed session tokens"),
        &known(),
        &[],
    );
    assert_eq!(r.action, Some(Action::Reuse));
    let c = r.canonical_candidate.unwrap();
    assert_eq!(c.repository_id, "repo-b");
    assert_eq!(r.potential_loss, ["docs-capabilities/1/repo-b/auth"]);
    assert_eq!(r.confidence, Confidence::Low);
    assert!(r.tradeoffs.iter().any(|t| t.contains("functionality loss")));
}
#[test]
fn extras_on_both_sides_stay_low_confidence_with_loss_disclosed() {
    let r = rec(
        &format!("{GW}\n- `a-only`: Signs tokens"),
        &format!("{ER}\n- `b-only`: Indexes audio"),
        &known(),
        &[],
    );
    assert_eq!(
        (r.action, r.confidence),
        (Some(Action::Consolidate), Confidence::Low)
    );
    assert_eq!(r.potential_loss.len(), 2);
}
#[test]
fn same_name_different_function_and_complementary_are_retained_without_a_canonical() {
    let r = rec(
        "- `gateway`: Routes HTTP requests to services",
        "- `gateway`: Streams recorded audio files",
        &[],
        &[],
    );
    assert_eq!(r.action, Some(Action::Retain));
    assert!(r.canonical_candidate.is_none());
    let f = [
        facts("repo-a", &[], &["edge-core"]),
        facts("repo-b", &["edge-core"], &[]),
    ];
    let r = rec(
        "- `gateway`: Routes incoming HTTP requests to services",
        "- `core`: Parses HTTP request headers",
        &f,
        &[],
    );
    assert_eq!(r.action, Some(Action::Retain));
}
#[test]
fn owner_decisions_govern_and_retire_is_never_inferred() {
    for stance in [
        Action::Extend,
        Action::Retire,
        Action::Reuse,
        Action::Retain,
        Action::Consolidate,
    ] {
        let r = rec(GW, ER, &known(), &[decision("D1", stance)]);
        assert_eq!(
            (r.action, r.confidence),
            (Some(stance), Confidence::OwnerDecided)
        );
        assert_eq!(r.decisions, ["D1"]);
        // Decisions carry no target side, so none is derived from capability counts.
        assert!(r.canonical_candidate.is_none());
    }
    let all_inferred = [
        rec(GW, ER, &known(), &[]),
        rec(GW, &format!("{ER}\n- `x`: Y service"), &known(), &[]),
        rec(
            "- `g`: Routes HTTP requests",
            "- `g`: Streams audio files",
            &[],
            &[],
        ),
    ];
    assert!(all_inferred
        .iter()
        .all(|r| !matches!(r.action, Some(Action::Retire | Action::Extend))));
}
#[test]
fn conflicting_owner_decisions_yield_no_recommendation() {
    let r = rec(
        GW,
        ER,
        &known(),
        &[
            decision("D1", Action::Retain),
            decision("D2", Action::Consolidate),
        ],
    );
    assert_eq!((r.status, r.action), (Status::ConflictingDecisions, None));
    assert!(
        r.rationale.contains("consolidate vs retain")
            || r.rationale.contains("retain vs consolidate")
    );
    assert_eq!(r.decisions, ["D1", "D2"]);
}
#[test]
fn insufficient_evidence_is_explicit() {
    let r = rec("- `gateway`", "- `gateway`", &[], &[]);
    assert_eq!((r.status, r.action), (Status::InsufficientEvidence, None));
    let (a, b) = (
        caps("repo-a", GW),
        extract(&ContentFile {
            repository_id: "repo-b".into(),
            path: "README.md".into(),
            commit: "c1".into(),
            blob_id: "b".into(),
            text: format!("## Planned capabilities\n{ER}\n"),
        })
        .0,
    );
    let all: Vec<Candidate> = a.iter().chain(&b).cloned().collect();
    let o = compare(&all, &[], &|_| false, 10).items.remove(0);
    let planned = recommend(&build(&o, &a, &b, &[], &[], &|_| false));
    assert_eq!(planned.status, Status::InsufficientEvidence);
}
#[test]
fn missing_facts_cap_confidence_and_report_is_stable() {
    let r = rec(GW, ER, &[], &[]);
    assert_eq!(r.confidence, Confidence::Low);
    let t = report(&r);
    assert_eq!(t, report(&rec(GW, ER, &[], &[])));
    assert!(t.contains("status: Advisory") && t.ends_with("canonical assignments.\n"));
    assert!(t.contains("canonical candidate:") && r.analyzer == "recommendation/1");
}

#[test]
fn medium_confidence_needs_a_declared_dependency_and_no_loss() {
    let f = [
        facts("repo-a", &[], &["edge-core"]),
        facts("repo-b", &["edge-core"], &[]),
    ];
    let r = rec(
        "- `gateway`: Routes incoming HTTP requests to services",
        "- `core`: Parses HTTP request headers",
        &f,
        &[],
    );
    assert_eq!(
        (r.action, r.confidence),
        (Some(Action::Retain), Confidence::Medium)
    );
}
#[test]
fn name_only_matches_are_not_proof_of_equal_coverage() {
    let a = format!("{GW}\n- `auth`: Verifies signed session tokens");
    let b = format!("{ER}\n- `auth`");
    let r = rec(&a, &b, &known(), &[]);
    assert!(!r.potential_loss.is_empty());
    assert_ne!(r.confidence, Confidence::Medium);
}
