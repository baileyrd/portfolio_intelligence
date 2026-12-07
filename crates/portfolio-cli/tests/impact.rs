//! #1719 slice 1: `impact-build` and `impact` over the fixture bundle (offline, no token).
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bundle_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/impact/bundle.json")
}
fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("impact-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args(args)
        .output()
        .unwrap()
}
fn json_of(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap()
}
fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}
/// Build a graph file from the fixture bundle, optionally keeping only some repositories.
fn graph(dir: &Path, keep: &[&str]) -> PathBuf {
    let mut b: Value = serde_json::from_slice(&std::fs::read(bundle_path()).unwrap()).unwrap();
    b["repositories"]
        .as_array_mut()
        .unwrap()
        .retain(|r| keep.contains(&r["repository_id"].as_str().unwrap()));
    let (bundle, out) = (dir.join("bundle.json"), dir.join("graph.json"));
    std::fs::write(&bundle, serde_json::to_vec(&b).unwrap()).unwrap();
    let r = run(&[
        "impact-build",
        p(&bundle),
        p(&out),
        "--now",
        "2026-12-07T00:00:00Z",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    out
}
fn current(dir: &Path, v: Value) -> PathBuf {
    let f = dir.join("current.json");
    std::fs::write(&f, v.to_string()).unwrap();
    f
}

#[test]
fn a_complete_fresh_graph_exits_zero_and_names_its_commit() {
    let d = tmp("fresh");
    let g = graph(&d, &["r2"]);
    let c = current(&d, json!({"r2": "c1"}));
    let r = run(&["impact", p(&g), "r2", "consumer", "--current", p(&c)]);
    assert_eq!(r.status.code(), Some(0));
    let a = json_of(&r);
    assert_eq!(a["contract"], "portfolio-impact-query-v1");
    assert_eq!(a["built_from"][0]["commit"], "c1");
    assert_eq!(a["built_from"][0]["freshness"], "fresh");
    assert_eq!(a["complete"], true);
}

#[test]
fn a_stale_graph_exits_two_and_says_stale() {
    let d = tmp("stale");
    let g = graph(&d, &["r2"]);
    let c = current(&d, json!({"r2": "c2"}));
    let r = run(&["impact", p(&g), "r2", "consumer", "--current", p(&c)]);
    assert_eq!(r.status.code(), Some(2));
    let a = json_of(&r);
    assert_eq!(a["built_from"][0]["freshness"], "stale");
    assert_eq!(a["built_from"][0]["current"], "c2");
    assert_eq!(a["unknown_repositories"], json!(["r2"]));
}

#[test]
fn no_current_file_means_unchecked_and_exit_two() {
    let d = tmp("unchecked");
    let g = graph(&d, &["r2"]);
    let r = run(&["impact", p(&g), "r2", "consumer"]);
    assert_eq!(r.status.code(), Some(2));
    assert_eq!(json_of(&r)["built_from"][0]["freshness"], "unchecked");
}

#[test]
fn dependents_cross_repositories_and_a_gappy_repository_keeps_the_answer_partial() {
    let d = tmp("cross");
    let g = graph(&d, &["r1", "r2"]);
    let c = current(&d, json!({"r1": "c1", "r2": "c1"}));
    let r = run(&["impact", p(&g), "r1", "vn-core", "--current", p(&c)]);
    assert_eq!(r.status.code(), Some(2));
    let a = json_of(&r);
    let reached: Vec<_> = a["reached"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["package"].as_str().unwrap())
        .collect();
    assert!(reached.contains(&"vn-app") && reached.contains(&"consumer"));
    let consumer = a["reached"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["package"] == "consumer")
        .unwrap();
    assert_eq!(consumer["certain"], false);
    let deps = run(&[
        "impact",
        p(&g),
        "r1",
        "vn-app",
        "--current",
        p(&c),
        "--direction",
        "dependencies",
    ]);
    assert!(json_of(&deps)["reached"]
        .as_array()
        .unwrap()
        .iter()
        .any(|h| h["package"] == "vn-core"));
}

#[test]
fn an_unknown_package_exits_one_with_no_answer() {
    let d = tmp("unknown");
    let g = graph(&d, &["r2"]);
    let r = run(&["impact", p(&g), "r2", "nope"]);
    assert_eq!(r.status.code(), Some(1));
    assert!(r.stdout.is_empty());
    assert!(String::from_utf8_lossy(&r.stderr).contains("unknown package nope"));
}

#[test]
fn rebuilding_gives_the_same_bytes_and_a_hand_edited_graph_is_refused() {
    let d = tmp("rebuild");
    let first = std::fs::read(graph(&d, &["r1", "r2"])).unwrap();
    let second = std::fs::read(graph(&d, &["r1", "r2"])).unwrap();
    assert_eq!(first, second);
    let g = d.join("graph.json");
    let mut doc: Value = serde_json::from_slice(&first).unwrap();
    doc["edges"].as_array_mut().unwrap().pop();
    std::fs::write(&g, serde_json::to_vec(&doc).unwrap()).unwrap();
    let r = run(&["impact", p(&g), "r1", "vn-core"]);
    assert_eq!(r.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&r.stderr).contains("digest mismatch"));
}

#[test]
fn build_refuses_to_overwrite_its_input_and_bad_flags_fail_closed() {
    let d = tmp("refuse");
    let bundle = d.join("bundle.json");
    std::fs::copy(bundle_path(), &bundle).unwrap();
    let before = std::fs::read(&bundle).unwrap();
    let r = run(&["impact-build", p(&bundle), p(&bundle)]);
    assert_eq!(r.status.code(), Some(1));
    assert_eq!(std::fs::read(&bundle).unwrap(), before);
    let g = graph(&d, &["r2"]);
    for bad in [
        vec!["impact", p(&g), "r2", "consumer", "--direction", "sideways"],
        vec!["impact", p(&g), "r2", "consumer", "--nope", "x"],
    ] {
        let r = run(&bad);
        assert_eq!(r.status.code(), Some(1), "{bad:?}");
        assert!(r.stdout.is_empty());
    }
}

#[test]
fn a_bundle_with_a_repeated_manifest_path_builds_nothing() {
    let d = tmp("dup");
    let mut b: Value = serde_json::from_slice(&std::fs::read(bundle_path()).unwrap()).unwrap();
    let first = b["repositories"][1]["manifests"][0].clone();
    b["repositories"][1]["manifests"]
        .as_array_mut()
        .unwrap()
        .push(first);
    let (bundle, out) = (d.join("bundle.json"), d.join("graph.json"));
    std::fs::write(&bundle, serde_json::to_vec(&b).unwrap()).unwrap();
    let r = run(&["impact-build", p(&bundle), p(&out)]);
    assert_eq!(r.status.code(), Some(1));
    assert!(r.stdout.is_empty() && !out.exists());
    assert!(String::from_utf8_lossy(&r.stderr).contains("two manifest records"));
}
