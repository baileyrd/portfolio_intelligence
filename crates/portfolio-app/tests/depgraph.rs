//! #1030: derived dependency/impact graph over Cargo fixture inventories.
mod common;
use common::*;
use portfolio_app::cargo::{inventory_repository, Inventory, Limits};
use portfolio_app::depgraph::*;
use portfolio_domain::source::{SourceKind, SourceScope};
use std::collections::BTreeMap;

fn inv(name: &str, id: &str) -> Inventory {
    let repo = fixture(name);
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "s".into(),
    };
    let paths: Vec<String> = repo.0.keys().cloned().collect();
    let limits = Limits {
        max_manifests: 50,
        max_bytes_per_file: 65536,
    };
    inventory_repository(&repo, &scope, id, COMMIT, &paths, limits)
}
fn node(repo: &str, package: &str) -> NodeId {
    NodeId {
        repository_id: repo.into(),
        package: package.into(),
    }
}
fn current(repos: &[&str]) -> BTreeMap<String, String> {
    repos
        .iter()
        .map(|r| (r.to_string(), COMMIT.to_string()))
        .collect()
}
fn names(r: &[Reached]) -> Vec<&str> {
    r.iter().map(|x| x.node.package.as_str()).collect()
}

#[test]
fn path_dependents_are_transitive_certain_and_explained() {
    let (a, b) = (inv("virtual-nested", "r1"), inv("consumer", "r2"));
    let g = Graph::build(&[("r1", &a), ("r2", &b)]);
    let i = g
        .impact(&node("r1", "vn-core"), &current(&["r1", "r2"]))
        .unwrap();
    // breadth first (direct dependents, then theirs), in sorted edge order
    assert_eq!(
        names(&i.reached),
        ["vn-app", "vn-inner", "consumer", "vn-cli"]
    );
    let by = |n: &str| i.reached.iter().find(|r| r.node.package == n).unwrap();
    assert!(by("vn-app").certain && by("vn-cli").certain);
    let cli = by("vn-cli");
    assert_eq!(cli.via.len(), 2);
    assert_eq!(
        (cli.via[0].path.as_str(), cli.via[0].commit.as_str()),
        ("crates/app/Cargo.toml", COMMIT)
    );
    // structural name match across repositories is only a possible dependent
    assert!(!by("consumer").certain && by("consumer").via[0].basis == Basis::NameMatch);
}

#[test]
fn renamed_and_inherited_edges_use_the_real_package() {
    let a = inv("virtual-nested", "r1");
    let g = Graph::build(&[("r1", &a)]);
    let to = |from: &str, t: &Target| {
        g.edges()
            .iter()
            .any(|e| e.from.package == from && e.to == *t)
    };
    assert!(
        to("vn-app", &Target::External("serde_json".into())),
        "renamed `json` is serde_json"
    );
    assert!(
        to("vn-core", &Target::External("serde".into())),
        "inherited registry dependency"
    );
    assert!(
        to("vn-cli", &Target::Missing("outside".into())),
        "an unsafe path dependency is a missing edge"
    );
    // optional/dev/build kinds are kept, not dropped
    assert!(g
        .edges()
        .iter()
        .any(|e| e.from.package == "vn-app" && e.kind == portfolio_domain::cargo::DepKind::Dev));
}

#[test]
fn cycles_terminate_and_report_each_member_once() {
    let c = inv("cycle", "r5");
    let g = Graph::build(&[("r5", &c)]);
    let i = g.impact(&node("r5", "cyc-a"), &current(&["r5"])).unwrap();
    assert_eq!(names(&i.reached), ["cyc-b"]);
    let d = g.dependencies(&node("r5", "cyc-b")).unwrap();
    assert_eq!(names(&d), ["cyc-a"]);
}

#[test]
fn missing_nodes_and_gaps_make_impact_unknown_not_empty() {
    let a = inv("virtual-nested", "r1");
    let g = Graph::build(&[("r1", &a)]);
    // vn-inner depends on a directory with no manifest: an explicit missing edge and an inventory gap
    assert!(g.edges().iter().any(|e| matches!(e.to, Target::Missing(_))));
    let i = g
        .impact(&node("r1", "vn-inner"), &current(&["r1"]))
        .unwrap();
    assert!(i.reached.is_empty());
    assert!(
        i.unknown_repositories.contains("r1"),
        "no dependents found is not 'no impact'"
    );
}

#[test]
fn stale_or_unlisted_revisions_are_unknown() {
    let c = inv("cycle", "r5");
    let g = Graph::build(&[("r5", &c)]);
    let clean = g.impact(&node("r5", "cyc-a"), &current(&["r5"])).unwrap();
    assert!(clean.unknown_repositories.is_empty());
    let stale = BTreeMap::from([("r5".to_string(), "c2".to_string())]);
    assert!(g
        .impact(&node("r5", "cyc-a"), &stale)
        .unwrap()
        .unknown_repositories
        .contains("r5"));
    assert!(g
        .impact(&node("r5", "cyc-a"), &BTreeMap::new())
        .unwrap()
        .unknown_repositories
        .contains("r5"));
}

#[test]
fn unknown_package_is_an_error_and_same_names_across_repositories_stay_distinct() {
    let (a, b) = (inv("cycle", "r5"), inv("cycle", "r6"));
    let g = Graph::build(&[("r5", &a), ("r6", &b)]);
    assert_eq!(
        g.impact(&node("r5", "nope"), &current(&["r5"])),
        Err(UnknownPackage(node("r5", "nope")))
    );
    assert_eq!(g.nodes().count(), 4);
    let i = g
        .impact(&node("r5", "cyc-a"), &current(&["r5", "r6"]))
        .unwrap();
    assert!(i.reached.iter().all(|r| r.node.repository_id == "r5"));
}

#[test]
fn rebuild_is_deterministic_regardless_of_input_order() {
    let (a, b) = (inv("virtual-nested", "r1"), inv("consumer", "r2"));
    let (g1, g2) = (
        Graph::build(&[("r1", &a), ("r2", &b)]),
        Graph::build(&[("r2", &b), ("r1", &a)]),
    );
    assert_eq!(g1.edges(), g2.edges());
    assert_eq!(
        g1.nodes().collect::<Vec<_>>(),
        g2.nodes().collect::<Vec<_>>()
    );
}

#[test]
fn incomplete_repositories_are_unknown_even_when_unreachable() {
    let (c, v) = (inv("cycle", "r5"), inv("virtual-nested", "r1"));
    let g = Graph::build(&[("r5", &c), ("r1", &v)]);
    let i = g
        .impact(&node("r5", "cyc-a"), &current(&["r5", "r1"]))
        .unwrap();
    assert_eq!(names(&i.reached), ["cyc-b"]);
    assert!(
        i.unknown_repositories.contains("r1"),
        "r1 has inventory gaps"
    );
    assert!(!i.unknown_repositories.contains("r5"));
}

#[test]
fn inherited_rename_resolves_the_declared_package() {
    let ws = "[workspace]\nmembers = [\"m\"]\n[workspace.dependencies]\njson = { package = \"serde_json\", version = \"1\" }\n";
    let member = "[package]\nname = \"m\"\n[dependencies]\njson.workspace = true\n";
    let lib = |name: &str| format!("[package]\nname = \"{name}\"\n");
    let build = |files: &[(&str, String)], id: &str| {
        let repo = Repo(
            files
                .iter()
                .map(|(p, t)| (p.to_string(), t.clone()))
                .collect(),
        );
        let scope = SourceScope {
            source: SourceKind::GitHub,
            id: "s".into(),
        };
        let paths: Vec<String> = repo.0.keys().cloned().collect();
        let limits = Limits {
            max_manifests: 9,
            max_bytes_per_file: 4096,
        };
        inventory_repository(&repo, &scope, id, COMMIT, &paths, limits)
    };
    let a = build(
        &[("Cargo.toml", ws.into()), ("m/Cargo.toml", member.into())],
        "a",
    );
    let b = build(&[("Cargo.toml", lib("serde_json"))], "b");
    let c = build(&[("Cargo.toml", lib("json"))], "c");
    let g = Graph::build(&[("a", &a), ("b", &b), ("c", &c)]);
    let from_m: Vec<_> = g.edges().iter().filter(|e| e.from.package == "m").collect();
    assert_eq!(from_m.len(), 1);
    assert_eq!(from_m[0].to, Target::Node(node("b", "serde_json")));
}
#[test]
fn unresolvable_dependencies_make_the_repository_unknown_not_empty() {
    use portfolio_app::cargo::{inventory_repository, Limits};
    let mut repo = fixture("cycle");
    repo.0.insert(
        "c/Cargo.toml".into(),
        "[package]\nname = \"cyc-c\"\n\n[dependencies]\ncyc-a = { path = \"../a\" }\nghost = { workspace = true }\nother = {}\n".into(),
    );
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: "s".into(),
    };
    let paths: Vec<String> = repo.0.keys().cloned().collect();
    let limits = Limits {
        max_manifests: 50,
        max_bytes_per_file: 65536,
    };
    let c = inventory_repository(&repo, &scope, "r6", COMMIT, &paths, limits);
    let g = Graph::build(&[("r6", &c)]);
    let i = g.impact(&node("r6", "cyc-a"), &current(&["r6"])).unwrap();
    assert!(
        i.unknown_repositories.contains("r6"),
        "a dependency with no usable source must not read as a clean graph"
    );
}
