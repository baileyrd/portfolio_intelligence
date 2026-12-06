use std::path::PathBuf;
use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .arg("knowledge-import")
        .args(args)
        .output()
        .unwrap()
}
fn json(o: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&o.stdout).unwrap()
}
fn tmp(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("pi-kimport-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}
const EXPORT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/knowledge/conversations.json"
);

#[test]
fn imports_repeats_and_tombstones_across_runs() {
    let db = tmp("db");
    let db = db.to_str().unwrap();
    let first = run(&[db, "s1", "chatgpt", EXPORT]);
    assert!(first.status.success());
    let v = json(&first);
    assert_eq!(v["outcomes"][0]["outcome"], "added");
    assert_eq!(v["skipped_empty"][0], "c3");
    let again = json(&run(&[db, "s1", "chatgpt", EXPORT]));
    assert!(again["outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|o| o["outcome"] == "unchanged"));
    let t = json(&run(&[db, "s1", "chatgpt", EXPORT, "--tombstone", "c2"]));
    assert_eq!(t["tombstoned"][0], "c2");
    // Unknown coverage never tombstones on its own.
    assert!(again["tombstoned"].as_array().unwrap().is_empty());
}

#[test]
fn markdown_defaults_source_id_to_file_name() {
    let db = tmp("md-db");
    let md = tmp("note.md");
    std::fs::write(&md, "# Note\n\nbody\n").unwrap();
    let out = run(&[db.to_str().unwrap(), "s1", "markdown", md.to_str().unwrap()]);
    assert!(out.status.success());
    assert_eq!(
        json(&out)["outcomes"][0]["source_id"],
        md.file_name().unwrap().to_str().unwrap()
    );
}

#[test]
fn bad_input_exits_one_and_writes_no_database_rows() {
    let db = tmp("bad-db");
    let bad = tmp("bad.json");
    std::fs::write(&bad, "{not json").unwrap();
    let dbs = db.to_str().unwrap();
    for args in [
        vec![dbs, "s1", "chatgpt", bad.to_str().unwrap()],
        vec![dbs, "s1", "pdf", bad.to_str().unwrap()],
        vec![dbs, "s1", "chatgpt", EXPORT, "--coverage", "maybe"],
        vec![dbs, "s1", "chatgpt", "/nonexistent/export.json"],
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
    }
    // Parsing fails before the store is opened, so no file appears.
    assert!(!db.exists());
}

#[test]
fn unbounded_input_is_refused_without_a_database() {
    let db = tmp("zero-db");
    let out = run(&[db.to_str().unwrap(), "s1", "chatgpt", "/dev/zero"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("byte limit"));
    assert!(!db.exists());
}

#[test]
fn raw_bytes_are_stored_only_with_retain_original() {
    let has_raw = |db: &PathBuf| {
        std::fs::read(db)
            .unwrap()
            .windows(9)
            .any(|w| w == b"\"mapping\"")
    };
    let default = tmp("raw-default");
    let out = run(&[default.to_str().unwrap(), "s1", "chatgpt", EXPORT]);
    assert!(out.status.success());
    assert_eq!(json(&out)["retention"], "digest_only");
    assert!(!has_raw(&default));
    let kept = tmp("raw-kept");
    let out = run(&[
        kept.to_str().unwrap(),
        "s1",
        "chatgpt",
        EXPORT,
        "--retain-original",
    ]);
    assert_eq!(json(&out)["retention"], "keep_original");
    assert!(has_raw(&kept));
    // A rerun of the default database with the opt-in is unchanged and adds no bytes.
    let again = json(&run(&[
        default.to_str().unwrap(),
        "s1",
        "chatgpt",
        EXPORT,
        "--retain-original",
    ]));
    assert!(again["outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|o| o["outcome"] == "unchanged"));
    assert!(!has_raw(&default));
}
