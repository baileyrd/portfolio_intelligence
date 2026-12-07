//! #1719 slice 2: `code-bundle`, `code-graph-build` and `callers` (offline, no token).
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("code-graph-{tag}-{}", std::process::id()));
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
fn build_mini(d: &Path) -> PathBuf {
    let (bundle, graph) = (d.join("bundle.json"), d.join("graph.json"));
    let src = root().join("fixtures/code/mini");
    let r = run(&["code-bundle", p(&src), "mini", "c1", p(&bundle)]);
    assert_eq!(
        r.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    let r = run(&[
        "code-graph-build",
        p(&bundle),
        p(&graph),
        "--now",
        "2026-12-07T00:00:00Z",
    ]);
    assert_eq!(
        r.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    graph
}

#[test]
fn the_committed_fixture_bundle_is_what_code_bundle_produces() {
    let d = tmp("fixture");
    build_mini(&d);
    let committed = std::fs::read(root().join("fixtures/code/bundle.json")).unwrap();
    assert_eq!(
        std::fs::read(d.join("bundle.json")).unwrap(),
        committed,
        "regenerate fixtures/code/bundle.json"
    );
}

#[test]
fn callers_name_the_commit_and_exit_zero_only_when_fresh_and_gap_free() {
    let d = tmp("fresh");
    let g = build_mini(&d);
    let r = run(&["callers", p(&g), "Shape::new", "--current", "c1"]);
    assert_eq!(r.status.code(), Some(0));
    let a = json_of(&r);
    assert_eq!(
        (a["commit"].as_str(), a["freshness"].as_str()),
        (Some("c1"), Some("fresh"))
    );
    assert_eq!(a["matches"][0]["related"][0]["path"], "mini_cli::main");
    let callees = run(&[
        "callers",
        p(&g),
        "describe",
        "--current",
        "c1",
        "--direction",
        "callees",
    ]);
    assert_eq!(
        json_of(&callees)["matches"][0]["related"][0]["path"],
        "mini_core::util::label"
    );
}

#[test]
fn a_stale_or_unchecked_graph_exits_two() {
    let d = tmp("stale");
    let g = build_mini(&d);
    let stale = run(&["callers", p(&g), "label", "--current", "c2"]);
    assert_eq!(stale.status.code(), Some(2));
    let a = json_of(&stale);
    assert_eq!(
        (a["freshness"].as_str(), a["current"].as_str()),
        (Some("stale"), Some("c2"))
    );
    let unchecked = run(&["callers", p(&g), "label"]);
    assert_eq!(unchecked.status.code(), Some(2));
    assert_eq!(json_of(&unchecked)["freshness"], "unchecked");
}

#[test]
fn unknown_symbols_edited_graphs_and_bad_flags_exit_one_with_no_answer() {
    let d = tmp("errors");
    let g = build_mini(&d);
    let unknown = run(&["callers", p(&g), "nope", "--current", "c1"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(
        unknown.stdout.is_empty()
            && String::from_utf8_lossy(&unknown.stderr).contains("unknown symbol nope")
    );
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&g).unwrap()).unwrap();
    doc["edges"].as_array_mut().unwrap().pop();
    let edited = d.join("edited.json");
    std::fs::write(&edited, serde_json::to_vec(&doc).unwrap()).unwrap();
    let r = run(&["callers", p(&edited), "label", "--current", "c1"]);
    assert_eq!(r.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&r.stderr).contains("digest mismatch"));
    for bad in [["--direction", "sideways"], ["--nope", "x"]] {
        let r = run(&["callers", p(&g), "label", bad[0], bad[1]]);
        assert_eq!(r.status.code(), Some(1), "{bad:?}");
        assert!(r.stdout.is_empty());
    }
}

#[test]
fn rebuilding_gives_the_same_bytes_and_the_build_never_overwrites_its_input() {
    let d = tmp("rebuild");
    let first = std::fs::read(build_mini(&d)).unwrap();
    let second = std::fs::read(build_mini(&d)).unwrap();
    assert_eq!(first, second);
    let bundle = d.join("bundle.json");
    let before = std::fs::read(&bundle).unwrap();
    let r = run(&["code-graph-build", p(&bundle), p(&bundle)]);
    assert_eq!(r.status.code(), Some(1));
    assert_eq!(std::fs::read(&bundle).unwrap(), before);
}

#[test]
fn skipped_files_are_listed_and_exit_two() {
    let d = tmp("skipped");
    let src = d.join("src");
    std::fs::create_dir_all(src.join("target")).unwrap();
    std::fs::write(src.join("ok.rs"), "pub fn ok() {}\n").unwrap();
    std::fs::write(src.join("bad.rs"), [0xff, 0xfe, 0x00]).unwrap();
    std::fs::write(src.join("target/ignored.rs"), "pub fn ignored() {}\n").unwrap();
    std::fs::write(src.join("notes.txt"), "not rust").unwrap();
    let out = d.join("bundle.json");
    let r = run(&["code-bundle", p(&src), "r", "c1", p(&out)]);
    assert_eq!(r.status.code(), Some(2));
    let report = json_of(&r);
    assert_eq!(report["files"], 1);
    assert_eq!(report["skipped"][0]["path"], "bad.rs");
}

/// This repository scans without gaps, and the scanner finds the real caller of a known function.
#[test]
fn this_repository_scans_cleanly_and_finds_a_known_caller() {
    let d = tmp("self");
    let (bundle, graph) = (d.join("bundle.json"), d.join("graph.json"));
    let r = run(&[
        "code-bundle",
        p(&root().join("crates")),
        "self",
        "c1",
        p(&bundle),
    ]);
    assert_eq!(
        r.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    let r = run(&["code-graph-build", p(&bundle), p(&graph)]);
    assert_eq!(json_of(&r)["gaps"], 0);
    let r = run(&[
        "callers",
        p(&graph),
        "depgraph::Graph::build",
        "--current",
        "c1",
    ]);
    assert_eq!(r.status.code(), Some(0));
    let a = json_of(&r);
    let callers: Vec<&str> = a["matches"][0]["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap())
        .collect();
    assert!(
        callers.iter().any(|c| c.ends_with("impact_graph::build")),
        "{callers:?}"
    );
}

#[test]
fn code_bundle_refuses_an_output_that_is_a_scanned_source_file() {
    let d = tmp("alias");
    let src = d.join("repo");
    std::fs::create_dir_all(src.join("src")).unwrap();
    let lib = src.join("src/lib.rs");
    std::fs::write(&lib, "pub fn a() {}\n").unwrap();
    let r = run(&["code-bundle", p(&src), "r", "c1", p(&lib)]);
    assert_eq!(r.status.code(), Some(1));
    assert_eq!(std::fs::read_to_string(&lib).unwrap(), "pub fn a() {}\n");
}

#[test]
fn skipped_files_survive_into_the_graph_as_gaps() {
    let d = tmp("skipped-gaps");
    let src = d.join("repo");
    std::fs::create_dir_all(src.join("src")).unwrap();
    std::fs::write(src.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    std::fs::write(src.join("src/bad.rs"), [0xff, 0xfe]).unwrap();
    let (bundle, graph) = (d.join("b.json"), d.join("g.json"));
    assert_eq!(
        run(&["code-bundle", p(&src), "r", "c1", p(&bundle)])
            .status
            .code(),
        Some(2)
    );
    let r = run(&["code-graph-build", p(&bundle), p(&graph)]);
    assert_eq!(json_of(&r)["gaps"], 1);
    let r = run(&["callers", p(&graph), "a", "--current", "c1"]);
    assert_eq!(r.status.code(), Some(2));
}

#[test]
fn an_oversized_source_file_is_skipped_and_reported() {
    let d = tmp("big");
    let src = d.join("repo");
    std::fs::create_dir_all(src.join("src")).unwrap();
    std::fs::write(src.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    std::fs::write(src.join("src/big.rs"), vec![b'/'; 300_000]).unwrap();
    let out = d.join("b.json");
    let r = run(&["code-bundle", p(&src), "r", "c1", p(&out)]);
    assert_eq!(r.status.code(), Some(2));
    assert_eq!(json_of(&r)["skipped"][0]["why"], "over the size bound");
}
