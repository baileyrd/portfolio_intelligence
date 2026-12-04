//! #1032: the M3 cohort end to end over synthetic fixtures (determinism only; no real source revision is bound): inventory -> graph -> capability evidence -> queries.
mod common;
use common::*;
use portfolio_app::capability_evidence::{analyze, Limits as EvLimits, Outcome, Revision};
use portfolio_app::cargo::{inventory_repository, Inventory, Limits};
use portfolio_app::depgraph::{Basis, Graph, NodeId};
use portfolio_domain::evidence::{EvidenceCandidate, Heuristic};
use portfolio_domain::source::{SourceKind, SourceScope};
use portfolio_domain::Classification;
use std::collections::BTreeMap;

/// (fixture directory, repository id): five synthetic repositories under the label `COMMIT`.
const COHORT: [(&str, &str); 5] = [
    ("virtual-nested", "r1"),
    ("consumer", "r2"),
    ("exports", "r3"),
    ("cycle", "r4"),
    ("deps-zoo", "r5"),
];

struct Run {
    inventories: Vec<(String, Inventory)>,
    candidates: Vec<EvidenceCandidate>,
    graph: Graph,
}

fn pipeline() -> Run {
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "s".into(),
    };
    let (mut inventories, mut candidates) = (Vec::new(), Vec::new());
    for (dir, id) in COHORT {
        let repo = fixture(dir);
        let paths: Vec<String> = repo.0.keys().cloned().collect();
        let inv = inventory_repository(
            &repo,
            &scope,
            id,
            COMMIT,
            &paths,
            Limits {
                max_manifests: 50,
                max_bytes_per_file: 65536,
            },
        );
        let rev = Revision {
            scope: &scope,
            repository_id: id,
            commit: COMMIT,
            paths: &paths,
        };
        match analyze(
            &repo,
            rev,
            &inv,
            EvLimits {
                max_files: 20,
                max_bytes_per_file: 65536,
            },
            None,
        )
        .outcome
        {
            Outcome::Fresh(c) => candidates.extend(c),
            Outcome::Reused => unreachable!("no previous identity"),
        }
        inventories.push((id.to_string(), inv));
    }
    let inputs: Vec<(&str, &Inventory)> =
        inventories.iter().map(|(i, v)| (i.as_str(), v)).collect();
    let graph = Graph::build(&inputs);
    Run {
        inventories,
        candidates,
        graph,
    }
}

fn current() -> BTreeMap<String, String> {
    COHORT
        .iter()
        .map(|(_, id)| (id.to_string(), COMMIT.to_string()))
        .collect()
}

#[test]
fn cohort_results_are_deterministic_over_synthetic_fixtures() {
    let (a, b) = (pipeline(), pipeline());
    assert_eq!(a.inventories, b.inventories);
    assert_eq!(a.candidates, b.candidates);
    assert_eq!(a.graph.edges(), b.graph.edges());
    // golden counts: a change here is a deliberate, reviewed change to the analyzers or fixtures
    let manifests: usize = a.inventories.iter().map(|(_, i)| i.manifests.len()).sum();
    assert_eq!(
        (
            manifests,
            a.graph.nodes().count(),
            a.graph.edges().len(),
            a.candidates.len()
        ),
        GOLDEN
    );
}

const GOLDEN: (usize, usize, usize, usize) = (12, 9, 24, 40);

/// SHA-256 over every cohort fixture file (sorted path, length, bytes). Editing a fixture changes it, so the golden
/// counts cannot be re-baselined together with a fixture edit without also touching this reviewed constant.
const FIXTURE_DIGEST: &str = "dd5337aeb54a93008359c2d50ac5d59752712fbd6aff2c13898f3c9309313c61";

#[test]
fn golden_counts_are_pinned_to_the_fixture_bytes() {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for (dir, id) in COHORT {
        for (path, text) in &fixture(dir).0 {
            for part in [id, dir, path, &text.len().to_string(), text] {
                h.update((part.len() as u64).to_le_bytes());
                h.update(part.as_bytes());
            }
        }
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(got, FIXTURE_DIGEST);
}

#[test]
fn observed_inferred_and_unapproved_stay_distinct() {
    let r = pipeline();
    // evidence is inferred and heuristic only: nothing in the cohort is verified or owner-approved
    assert!(r
        .candidates
        .iter()
        .all(|c| c.classification == Classification::Inferred));
    // path edges are observed; cross-repository name matches are possible, never certain
    let core = NodeId {
        repository_id: "r1".into(),
        package: "vn-core".into(),
    };
    let i = r.graph.impact(&core, &current()).unwrap();
    for hop in &i.reached {
        let observed = hop.via.iter().all(|e| e.basis == Basis::Path);
        assert_eq!(hop.certain, observed, "{}", hop.node.package);
    }
    assert!(i
        .reached
        .iter()
        .any(|h| h.node.package == "consumer" && !h.certain));
    assert!(i
        .reached
        .iter()
        .any(|h| h.node.package == "vn-cli" && h.certain));
}

#[test]
fn false_overlaps_do_not_become_shared_capabilities() {
    let r = pipeline();
    // `serde` is a dependency of several repositories: a use, never a shared capability
    let serde: Vec<_> = r.candidates.iter().filter(|c| c.name == "serde").collect();
    assert!(serde.len() >= 2);
    assert!(serde.iter().all(|c| c.heuristic == Heuristic::Dependency));
    let mut ids: Vec<_> = serde.iter().map(|c| c.contract.as_str()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(
        ids.len(),
        serde.len(),
        "equal names in different packages keep distinct contracts"
    );
    // a package named like an unrelated one in another repository is not linked without a dependency edge
    let exp = NodeId {
        repository_id: "r3".into(),
        package: "exp".into(),
    };
    assert!(r.graph.impact(&exp, &current()).unwrap().reached.is_empty());
}

#[test]
fn unknown_impact_is_reported_not_hidden() {
    let r = pipeline();
    let inner = NodeId {
        repository_id: "r1".into(),
        package: "vn-inner".into(),
    };
    let i = r.graph.impact(&inner, &current()).unwrap();
    assert!(
        i.unknown_repositories.contains("r1"),
        "r1 has gaps (missing member, escaping path)"
    );
    // nothing is current: every inventoried repository is stale, reached or not
    let stale: BTreeMap<String, String> = BTreeMap::new();
    let all = r.graph.impact(&inner, &stale).unwrap().unknown_repositories;
    assert_eq!(all.len(), 5);
    assert!(all.contains("r1"));
}
