use portfolio_domain::content::*;
use portfolio_domain::dossier::*;
use portfolio_domain::overlap::{compare, Kind, RepoFacts};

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
fn facts(repo: &str, pk: &[&str], dep: &[&str], paths: &[&str]) -> RepoFacts {
    let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
    RepoFacts {
        repository_id: repo.into(),
        commit: "c1".into(),
        packages: set(pk),
        dependencies: set(dep),
        paths: set(paths),
    }
}
fn dossier(a: &[Candidate], b: &[Candidate], f: &[RepoFacts], d: &[OwnerDecision]) -> Dossier {
    let all: Vec<Candidate> = a.iter().chain(b).cloned().collect();
    let o = compare(&all, f, &|_| false, 10).items.remove(0);
    build(&o, a, b, f, d, &|_| false)
}
fn verdict(d: &Dossier, dim: Dimension) -> Verdict {
    d.findings
        .iter()
        .find(|f| f.dimension == dim)
        .unwrap()
        .verdict
}

const GW: &str = "- `http-gateway`: Routes incoming HTTP requests to backend services";
const ER: &str = "- `edge-router`: Routes incoming HTTP requests to backend services quickly";

#[test]
fn positive_overlap_shows_agreement_differences_and_unknowns() {
    let a = caps(
        "repo-a",
        &format!("{GW}\n- `auth`: Verifies signed session tokens"),
    );
    let b = caps("repo-b", ER);
    let f = [
        facts("repo-a", &[], &["tokio"], &["src", "tests"]),
        facts("repo-b", &[], &["tokio"], &["src"]),
    ];
    let d = dossier(&a, &b, &f, &[]);
    assert_eq!(d.findings.len(), 7);
    assert_eq!(verdict(&d, Dimension::Operations), Verdict::Agreement);
    // Shared tokio/src are structure, not interface evidence: the verdict stays unknown.
    assert_eq!(verdict(&d, Dimension::Interfaces), Verdict::Unknown);
    assert!(d.findings[1].summary.contains("shared dependencies: tokio"));
    for u in [
        Dimension::Behavior,
        Dimension::Constraints,
        Dimension::Security,
        Dimension::Performance,
        Dimension::Decisions,
    ] {
        assert_eq!(verdict(&d, u), Verdict::Unknown, "{u:?}");
    }
    assert!(d.findings[2].summary.contains("yes / no"));
    assert!(d.findings[5].summary.contains("no measurement"));
    assert_eq!(d.only_a, ["docs-capabilities/1/repo-a/auth"]);
    assert!(d.only_b.is_empty());
}
#[test]
fn every_agreement_or_difference_cites_revision_bound_evidence() {
    let d = dossier(&caps("repo-a", GW), &caps("repo-b", ER), &[], &[]);
    for f in &d.findings {
        match f.verdict {
            Verdict::Agreement | Verdict::Difference => {
                assert_eq!(f.cites.len(), 2);
                assert!(f
                    .cites
                    .iter()
                    .all(|c| c.commit == "c1" && c.sha256.len() == 64 && c.line > 0));
            }
            _ => assert!(f.cites.is_empty()),
        }
    }
    assert_eq!(verdict(&d, Dimension::Interfaces), Verdict::Unknown);
}
#[test]
fn complementary_pair_keeps_the_incompatible_contract_visible() {
    let a = caps(
        "repo-a",
        "- `gateway`: Routes incoming HTTP requests to services",
    );
    let b = caps("repo-b", "- `core`: Parses HTTP request headers");
    let f = [
        facts("repo-a", &[], &["edge-core"], &[]),
        facts("repo-b", &["edge-core"], &[], &[]),
    ];
    let d = dossier(&a, &b, &f, &[]);
    assert_eq!(d.overlap.kind, Kind::Complementary);
    assert_eq!(verdict(&d, Dimension::Operations), Verdict::Difference);
    let i = &d.findings[1];
    // A declared dependency is context only: no interface is compared, so the verdict stays unknown.
    assert_eq!(i.verdict, Verdict::Unknown);
    assert!(i
        .summary
        .contains("repo-a depends on package edge-core published by repo-b"));
    // The operations finding cites documentation only and makes no dependency claim.
    let ops = &d.findings[0];
    assert!(!ops.summary.contains("depend") && ops.cites.len() == 2);
    // Capability excerpts do not evidence a dependency, so none are cited for it.
    assert!(i.cites.is_empty());
    // A complementary pair is not coverage: both contracts stay listed as unmatched.
    assert_eq!((d.only_a.len(), d.only_b.len()), (1, 1));
}
#[test]
fn name_only_matches_do_not_count_as_covered() {
    let a = caps(
        "repo-a",
        &format!("{GW}\n- `auth`: Verifies signed session tokens"),
    );
    let b = caps("repo-b", &format!("{ER}\n- `auth`"));
    let d = dossier(&a, &b, &[], &[]);
    assert_eq!(d.overlap.kind, Kind::SupportedOverlap);
    assert!(d.only_a.iter().any(|c| c.contains("auth")));
    assert!(d.only_b.iter().any(|c| c.contains("auth")));
}
#[test]
fn retain_separately_case_reports_difference_and_recorded_decisions() {
    let a = caps("repo-a", "- `gateway`: Routes HTTP requests to services");
    let b = caps("repo-b", "- `gateway`: Streams recorded audio files");
    let dec = |id: &str, repos: &[&str]| OwnerDecision {
        id: id.into(),
        repositories: repos.iter().map(|s| s.to_string()).collect(),
        text: "keep separate".into(),
        stance: Action::Retain,
        source: "docs/handoff/DECISIONS.md".into(),
    };
    let decisions = [
        dec("D9", &["repo-b"]),
        dec("D2", &["repo-a", "repo-b"]),
        dec("D5", &["repo-z"]),
        dec("D8", &["repo-a", "repo-z"]),
    ];
    let d = dossier(&a, &b, &[], &decisions);
    assert_eq!(d.overlap.kind, Kind::SameNameDifferentFunction);
    assert_eq!(verdict(&d, Dimension::Operations), Verdict::Difference);
    assert_eq!(verdict(&d, Dimension::Decisions), Verdict::Recorded);
    assert_eq!(
        d.decisions
            .iter()
            .map(|x| x.id.as_str())
            .collect::<Vec<_>>(),
        ["D2", "D9"]
    );
    // The differing same-name capabilities are not counted as matched.
    assert_eq!(d.only_a.len() + d.only_b.len(), 2);
}
#[test]
fn unverified_name_match_never_reports_operations_agreement() {
    let d = dossier(
        &caps("repo-a", "- `gateway`"),
        &caps("repo-b", "- `gateway`"),
        &[],
        &[],
    );
    assert_eq!(verdict(&d, Dimension::Operations), Verdict::Unknown);
}
#[test]
fn output_is_deterministic_and_analyzer_is_recorded() {
    let a = caps("repo-a", GW);
    let b = caps("repo-b", ER);
    assert_eq!(dossier(&a, &b, &[], &[]), dossier(&a, &b, &[], &[]));
    assert_eq!(dossier(&a, &b, &[], &[]).analyzer, "dossier/1");
}

#[test]
fn dossier_ignores_facts_pinned_to_another_revision() {
    let a = caps("repo-a", GW);
    let b = caps("repo-b", ER);
    let mut other = facts("repo-a", &[], &["tokio"], &["tests"]);
    other.commit = "c2".into();
    let f = [other, facts("repo-b", &[], &["tokio"], &[])];
    let d = dossier(&a, &b, &f, &[]);
    assert_eq!(verdict(&d, Dimension::Interfaces), Verdict::Unknown);
    assert!(d.findings[2].summary.contains("no / no"));
}

#[test]
fn interface_verdict_stays_unknown_for_structure_and_dependencies_alike() {
    let a = caps("repo-a", GW);
    let b = caps("repo-b", ER);
    for f in [
        vec![
            facts("repo-a", &[], &[], &[]),
            facts("repo-b", &[], &[], &[]),
        ],
        vec![
            facts("repo-a", &[], &[], &["src"]),
            facts("repo-b", &[], &[], &["src"]),
        ],
        vec![
            facts("repo-a", &[], &["edge-core"], &[]),
            facts("repo-b", &["edge-core"], &[], &[]),
        ],
    ] {
        assert_eq!(
            verdict(&dossier(&a, &b, &f, &[]), Dimension::Interfaces),
            Verdict::Unknown
        );
    }
}
#[test]
fn planned_counterparts_do_not_count_as_coverage() {
    let a = caps(
        "repo-a",
        &format!("{GW}\n- `auth`: Verifies signed session tokens"),
    );
    let mut b = caps("repo-b", ER);
    b.extend(
        extract(&ContentFile {
            repository_id: "repo-b".into(),
            path: "PLAN.md".into(),
            commit: "c1".into(),
            blob_id: "b".into(),
            text: "## Planned capabilities\n- `login`: Verifies signed session tokens\n".into(),
        })
        .0,
    );
    let d = dossier(&a, &b, &[], &[]);
    assert!(d.only_a.iter().any(|c| c.contains("auth")));
}
#[test]
fn stale_counterparts_do_not_count_as_coverage() {
    let a = caps(
        "repo-a",
        &format!("{GW}\n- `auth`: Verifies signed session tokens"),
    );
    let b = caps(
        "repo-b",
        &format!("{ER}\n- `auth`: Verifies signed session tokens"),
    );
    let all: Vec<Candidate> = a.iter().chain(&b).cloned().collect();
    let stale = |c: &Candidate| c.repository_id == "repo-b" && c.contract.ends_with("auth");
    let o = compare(&all, &[], &stale, 10)
        .items
        .into_iter()
        .find(|o| o.kind == Kind::SupportedOverlap && o.a.contract.ends_with("http-gateway"))
        .unwrap();
    let d = build(&o, &a, &b, &[], &[], &stale);
    assert!(d.only_a.iter().any(|c| c.contains("auth")));
}
