//! #1719 slice 1: persisted, commit-stamped impact graph over the Cargo fixture bundle.
use portfolio_app::cargo::{inventory_repository, Limits};
use portfolio_app::depgraph::{Graph, NodeId};
use portfolio_app::impact_graph::*;
use portfolio_domain::source::{SourceKind, SourceScope};
use std::collections::BTreeMap;

const BUNDLE: &str = include_str!("../../../fixtures/impact/bundle.json");
const AT: &str = "2026-12-07T00:00:00Z";

fn bundle() -> Bundle {
    serde_json::from_str(BUNDLE).unwrap()
}
fn node(repo: &str, package: &str) -> NodeId {
    NodeId {
        repository_id: repo.into(),
        package: package.into(),
    }
}
fn current(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(r, c)| (r.to_string(), c.to_string()))
        .collect()
}
fn dependents(doc: &GraphDoc, repo: &str, package: &str, cur: &BTreeMap<String, String>) -> Answer {
    query(doc, &node(repo, package), Direction::Dependents, cur).unwrap()
}

#[test]
fn a_rebuild_from_the_same_bundle_is_identical_and_survives_a_file_round_trip() {
    let (a, b) = (build(&bundle(), AT).unwrap(), build(&bundle(), AT).unwrap());
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_vec_pretty(&a).unwrap(),
        serde_json::to_vec_pretty(&b).unwrap()
    );
    let reread: GraphDoc = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
    assert_eq!(reread, a);
    // only the injected build time differs between two builds; the digest ignores it
    let later = build(&bundle(), "2027-01-01T00:00:00Z").unwrap();
    assert_eq!(later.digest, a.digest);
    assert_ne!(later.built_at, a.built_at);
}

#[test]
fn a_persisted_graph_answers_like_a_fresh_build_from_the_same_inventories() {
    let doc = build(&bundle(), AT).unwrap();
    let cur = current(&[("r1", "c1"), ("r2", "c1")]);
    let answer = dependents(&doc, "r1", "vn-core", &cur);
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "s".into(),
    };
    let limits = Limits {
        max_manifests: 200,
        max_bytes_per_file: 65_536,
    };
    let b = bundle();
    let invs: Vec<_> = b
        .repositories
        .iter()
        .map(|r| inventory_repository(r, &scope, &r.repository_id, &r.commit, &r.paths, limits))
        .collect();
    let inputs: Vec<(&str, &_)> = b
        .repositories
        .iter()
        .map(|r| r.repository_id.as_str())
        .zip(&invs)
        .collect();
    let fresh = Graph::build(&inputs);
    let direct = fresh.impact(&node("r1", "vn-core"), &cur).unwrap();
    assert_eq!(fresh.edges(), doc.graph().unwrap().edges());
    let names = |v: Vec<(&str, &str)>| {
        v.into_iter()
            .map(|(r, p)| format!("{r}/{p}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(
            answer
                .reached
                .iter()
                .map(|h| (h.repository_id.as_str(), h.package.as_str()))
                .collect()
        ),
        names(
            direct
                .reached
                .iter()
                .map(|h| (h.node.repository_id.as_str(), h.node.package.as_str()))
                .collect()
        ),
    );
    // transitive through path edges, and a cross-repository name match only as a possible dependent
    let by = |p: &str| answer.reached.iter().find(|h| h.package == p).unwrap();
    assert!(by("vn-app").certain && !by("consumer").certain);
}

#[test]
fn every_answer_names_the_commit_it_was_built_from() {
    let doc = build(&bundle(), AT).unwrap();
    let a = dependents(
        &doc,
        "r1",
        "vn-core",
        &current(&[("r1", "c1"), ("r2", "c1")]),
    );
    let stamps: Vec<_> = a
        .built_from
        .iter()
        .map(|b| (b.repository_id.as_str(), b.commit.as_str(), b.freshness))
        .collect();
    assert_eq!(
        stamps,
        [
            ("r1", "c1", Freshness::Fresh),
            ("r2", "c1", Freshness::Fresh)
        ]
    );
    assert_eq!(a.graph_digest, doc.digest);
}

#[test]
fn a_stale_repository_is_reported_stale_and_makes_the_answer_unknown() {
    let doc = build(&bundle(), AT).unwrap();
    let a = dependents(
        &doc,
        "r1",
        "vn-core",
        &current(&[("r1", "c1"), ("r2", "c2")]),
    );
    let r2 = a
        .built_from
        .iter()
        .find(|b| b.repository_id == "r2")
        .unwrap();
    assert_eq!(
        (r2.freshness, r2.current.as_deref()),
        (Freshness::Stale, Some("c2"))
    );
    assert!(!a.complete && a.unknown_repositories.contains(&"r2".to_string()));
}

#[test]
fn without_current_commits_freshness_is_unchecked_never_fresh() {
    let doc = build(&bundle(), AT).unwrap();
    let a = dependents(&doc, "r1", "vn-core", &BTreeMap::new());
    assert!(a
        .built_from
        .iter()
        .all(|b| b.freshness == Freshness::Unchecked));
    assert!(!a.complete);
    assert_eq!(a.unknown_repositories, ["r1", "r2"]);
}

#[test]
fn a_complete_fresh_repository_answers_complete() {
    let mut only = bundle();
    only.repositories.retain(|r| r.repository_id == "r2");
    let doc = build(&only, AT).unwrap();
    let a = dependents(&doc, "r2", "consumer", &current(&[("r2", "c1")]));
    assert!(a.complete && a.reached.is_empty() && a.unknown_repositories.is_empty());
    // the same graph read for dependencies: consumer's registry dependency is outside the portfolio
    let d = query(
        &doc,
        &node("r2", "consumer"),
        Direction::Dependencies,
        &current(&[("r2", "c1")]),
    )
    .unwrap();
    assert!(d.complete && d.reached.is_empty());
}

#[test]
fn a_repository_with_gaps_or_no_manifest_is_never_complete() {
    let doc = build(&bundle(), AT).unwrap();
    let r1 = doc
        .repositories
        .iter()
        .find(|s| s.repository_id == "r1")
        .unwrap();
    assert!(
        !r1.complete,
        "the virtual-nested fixture has inventory gaps"
    );
    let mut empty = bundle();
    empty.repositories.push(BundleRepo {
        repository_id: "r3".into(),
        commit: "c9".into(),
        paths: vec![],
        manifests: vec![],
    });
    let doc = build(&empty, AT).unwrap();
    let r3 = doc
        .repositories
        .iter()
        .find(|s| s.repository_id == "r3")
        .unwrap();
    assert!(!r3.complete);
    let a = dependents(
        &doc,
        "r2",
        "consumer",
        &current(&[("r1", "c1"), ("r2", "c1"), ("r3", "c9")]),
    );
    assert!(a.unknown_repositories.contains(&"r3".to_string()));
}

#[test]
fn an_unknown_package_is_an_error_not_an_empty_answer() {
    let doc = build(&bundle(), AT).unwrap();
    let err = query(
        &doc,
        &node("r1", "nope"),
        Direction::Dependents,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(err, QueryError::UnknownPackage(node("r1", "nope")));
}

#[test]
fn foreign_contracts_and_edited_files_are_refused() {
    let mut b = bundle();
    b.contract = "portfolio-cargo-bundle-v2".into();
    assert!(matches!(build(&b, AT), Err(LoadError::Contract(_))));
    let mut dup = bundle();
    dup.repositories.push(dup.repositories[0].clone());
    assert_eq!(build(&dup, AT), Err(LoadError::Duplicate("r1".into())));

    let doc = build(&bundle(), AT).unwrap();
    let mut foreign = doc.clone();
    foreign.contract = "portfolio-impact-graph-v2".into();
    assert!(matches!(foreign.graph(), Err(LoadError::Contract(_))));
    let mut edited = doc.clone();
    edited.edges.pop();
    let err = query(
        &edited,
        &node("r1", "vn-core"),
        Direction::Dependents,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(err, QueryError::Load(LoadError::Digest));
}

#[test]
fn unknown_fields_in_a_bundle_or_graph_file_are_rejected() {
    let mut v: serde_json::Value = serde_json::from_str(BUNDLE).unwrap();
    v["extra"] = true.into();
    assert!(serde_json::from_value::<Bundle>(v).is_err());
    let mut g = serde_json::to_value(build(&bundle(), AT).unwrap()).unwrap();
    g["extra"] = true.into();
    assert!(serde_json::from_value::<GraphDoc>(g).is_err());
}

#[test]
fn a_repository_named_by_the_caller_but_never_built_is_unknown_in_both_directions() {
    let mut only = bundle();
    only.repositories.retain(|r| r.repository_id == "r2");
    let doc = build(&only, AT).unwrap();
    let cur = current(&[("r1", "c1"), ("r2", "c1")]);
    for direction in [Direction::Dependents, Direction::Dependencies] {
        let a = query(&doc, &node("r2", "consumer"), direction, &cur).unwrap();
        assert!(!a.complete, "{direction:?}");
        assert_eq!(a.unknown_repositories, ["r1"], "{direction:?}");
    }
}

#[test]
fn conflicting_duplicate_manifest_records_are_rejected_whatever_their_order() {
    let mut a = bundle();
    let first = a.repositories[1].manifests[0].clone();
    let mut other = first.clone();
    other.blob_id = "blob:other".into();
    other.text = "[package]\nname = \"someone-else\"\n".into();
    a.repositories[1].manifests.push(other.clone());
    let mut b = bundle();
    b.repositories[1].manifests.insert(0, other);
    let want = Err(LoadError::DuplicateManifest(
        "r2".into(),
        first.path.clone(),
    ));
    assert_eq!(build(&a, AT), want);
    assert_eq!(build(&b, AT), want);
    // an identical repeated record is refused too: a bundle names each manifest once
    let mut same = bundle();
    same.repositories[1].manifests.push(first);
    assert!(matches!(
        build(&same, AT),
        Err(LoadError::DuplicateManifest(..))
    ));
}
