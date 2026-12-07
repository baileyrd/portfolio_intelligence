//! U3a: the grant-gated, read-only knowledge and memory readers, and the versioned policy (D113-D116).
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_portfolio-cli"))
        .args(args)
        .output()
        .unwrap()
}
fn json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap()
}
fn tmp(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("pi-kread-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}
fn put(tag: &str, body: &str) -> String {
    let p = tmp(tag);
    std::fs::write(&p, body).unwrap();
    p.to_str().unwrap().to_string()
}
const EXPORT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/knowledge/conversations.json"
);
const SEARCH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/remind_me/search-page-1.json"
);

static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn policy(scopes: &str, memory: &str) -> String {
    put(
        &format!(
            "policy-{}",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ),
        &format!(
            r#"{{"contract":"portfolio-read-policy-v2","sources":[],"knowledge_scopes":{scopes},"memory_scopes":{memory}}}"#
        ),
    )
}

fn store(tag: &str) -> String {
    let db = tmp(&format!("db-{tag}"));
    let db = db.to_str().unwrap().to_string();
    for scope in ["s1", "hidden"] {
        assert!(cli(&["knowledge-import", &db, scope, "chatgpt", EXPORT])
            .status
            .success());
    }
    assert!(cli(&[
        "knowledge-import",
        &db,
        "s1",
        "chatgpt",
        EXPORT,
        "--tombstone",
        "c2"
    ])
    .status
    .success());
    db
}

#[test]
fn only_granted_scopes_are_listed_and_tombstones_are_marked() {
    let db = store("a");
    let p = policy(r#"["s1"]"#, "[]");
    let all = json(&cli(&["knowledge-read", &db, &p]));
    assert_eq!(all["contract"], "portfolio-knowledge-read-v1");
    let scopes = all["scopes"].as_array().unwrap();
    assert_eq!(scopes.len(), 1, "the unlisted scope is not mentioned");
    let docs = scopes[0]["documents"].as_array().unwrap();
    assert!(docs
        .iter()
        .any(|d| d["source_id"] == "c2" && d["tombstoned"] == true));
    assert!(docs.iter().any(|d| d["tombstoned"] == false));
    assert_eq!(scopes[0]["coverage"], "not recorded");
    assert!(!String::from_utf8_lossy(&cli(&["knowledge-read", &db, &p]).stdout).contains("hidden"));
    // A named scope that is not granted answers exactly like a granted-but-absent one: no scopes at all.
    let denied = json(&cli(&["knowledge-read", &db, &p, "hidden"]));
    assert_eq!(denied["scopes"].as_array().unwrap().len(), 0);
    let _ = std::fs::remove_file(&db);
}

#[test]
fn a_v1_policy_a_missing_list_and_a_missing_store_grant_nothing() {
    let db = store("b");
    let v1 = put("v1", "[]");
    assert_eq!(
        json(&cli(&["knowledge-read", &db, &v1]))["scopes"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let none = put(
        "none",
        r#"{"contract":"portfolio-read-policy-v2","sources":[]}"#,
    );
    assert_eq!(
        json(&cli(&["knowledge-read", &db, &none]))["scopes"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    // Reading never creates a store.
    let missing = tmp("absent");
    let o = cli(&[
        "knowledge-read",
        missing.to_str().unwrap(),
        &policy(r#"["s1"]"#, "[]"),
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(!missing.exists());
    let _ = std::fs::remove_file(&db);
}

#[test]
fn an_unknown_policy_contract_field_or_shape_fails_closed() {
    let db = store("c");
    for (tag, body) in [
        (
            "v9",
            r#"{"contract":"portfolio-read-policy-v9","sources":[]}"#,
        ),
        (
            "extra",
            r#"{"contract":"portfolio-read-policy-v2","sources":[],"x":1}"#,
        ),
        ("nocontract", r#"{"sources":[]}"#),
        ("scalar", "7"),
    ] {
        let o = cli(&["knowledge-read", &db, &put(tag, body)]);
        assert_eq!(o.status.code(), Some(1), "{tag}");
        assert!(o.stdout.is_empty(), "{tag}");
    }
    // The registry commands accept the v2 object too.
    let o = cli(&[
        "registry-query",
        &db,
        "r",
        "missing.json",
        &policy("[]", "[]"),
    ]);
    assert!(!String::from_utf8_lossy(&o.stderr).contains("read policy"));
    let _ = std::fs::remove_file(&db);
}

#[test]
fn memories_are_read_only_for_a_granted_scope_label() {
    let granted = policy("[]", r#"["notes"]"#);
    let g = json(&cli(&["memory-read", &granted, SEARCH, "notes"]));
    assert_eq!(g["contract"], "portfolio-memory-read-v1");
    assert!(!g["memories"].as_array().unwrap().is_empty());
    // Not listed: the same empty answer as an empty scope, and the file is not even opened.
    let d = json(&cli(&[
        "memory-read",
        &granted,
        "no-such-file.json",
        "other",
    ]));
    assert_eq!(d["memories"].as_array().unwrap().len(), 0);
    let none = json(&cli(&["memory-read", &put("v1m", "[]"), SEARCH, "notes"]));
    assert_eq!(none["memories"].as_array().unwrap().len(), 0);
    // A non-search file is an error, not an empty scope.
    assert_eq!(
        cli(&["memory-read", &granted, &put("junk", "{}"), "notes"])
            .status
            .code(),
        Some(1)
    );
}

/// Check that `observed_at` is present, a string and an RFC 3339 UTC second, then replace only its clock
/// value so two calls that straddle a second still compare equal. A missing or malformed key fails.
fn clock_blind(mut v: Value) -> Value {
    let at = v["observed_at"]
        .as_str()
        .expect("observed_at must be a string");
    let b = at.as_bytes();
    let shape = b.len() == 20
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'Z',
            _ => c.is_ascii_digit(),
        });
    assert!(
        shape,
        "observed_at must be YYYY-MM-DDTHH:MM:SSZ, got {at:?}"
    );
    v["observed_at"] = Value::String("<clock>".into());
    v
}

#[test]
fn a_missing_or_malformed_observed_at_is_not_normalized_away() {
    let bad = |v: Value| std::panic::catch_unwind(|| clock_blind(v)).is_err();
    assert!(bad(json!({"scopes": []})), "missing key");
    assert!(bad(json!({"observed_at": null})), "null");
    assert!(bad(json!({"observed_at": 5})), "not a string");
    assert!(bad(json!({"observed_at": "yesterday"})), "bad format");
    let ok = clock_blind(json!({"observed_at": "2026-12-04T09:30:00Z", "scopes": []}));
    assert_eq!(ok["observed_at"], "<clock>");
}

#[test]
fn denied_absent_and_empty_scopes_and_memories_give_identical_responses() {
    let db = store("same");
    let p = policy(r#"["s1","ghost"]"#, r#"["notes","blank"]"#);
    // Named: not granted ("hidden" exists in the store), granted but absent ("ghost"), and a
    // scope that does not exist at all: the whole response is the same for all three.
    let denied = cli(&["knowledge-read", &db, &p, "hidden"]);
    let ghost = cli(&["knowledge-read", &db, &p, "ghost"]);
    let none = cli(&["knowledge-read", &db, &p, "nowhere"]);
    // `observed_at` is the wall clock, so two calls can straddle a second; everything else must match.
    let same = |o: &std::process::Output| clock_blind(json(o));
    assert_eq!(same(&denied), same(&ghost));
    assert_eq!(same(&denied), same(&none));
    // Memories: a granted label whose search file is empty vs a label that is not granted.
    let empty = put("empty-search", r#"{"memories":[]}"#);
    let granted = cli(&["memory-read", &p, &empty, "blank"]);
    let ungranted = cli(&["memory-read", &p, &empty, "other"]);
    let (g, u) = (json(&granted), json(&ungranted));
    let strip = |mut v: Value| {
        v["scope"] = Value::Null;
        clock_blind(v)
    };
    assert_eq!(
        strip(g),
        strip(u),
        "same keys and values apart from the label the caller supplied"
    );
    let _ = std::fs::remove_file(&db);
}

#[test]
fn reading_never_initializes_or_modifies_an_empty_or_foreign_file() {
    let empty = tmp("emptyfile");
    std::fs::write(&empty, b"").unwrap();
    let granted = policy(r#"["s1"]"#, "[]");
    let o = cli(&["knowledge-read", empty.to_str().unwrap(), &granted]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        std::fs::metadata(&empty).unwrap().len(),
        0,
        "an empty file stays empty"
    );
    // Even a v1 policy that grants nothing must not touch it.
    let v1 = put("v1empty", "[]");
    assert_eq!(
        cli(&["knowledge-read", empty.to_str().unwrap(), &v1])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(std::fs::metadata(&empty).unwrap().len(), 0);
    // A file that is not a knowledge store is refused and unchanged.
    let foreign = tmp("foreign");
    std::fs::write(&foreign, b"not a knowledge store").unwrap();
    let before = std::fs::read(&foreign).unwrap();
    assert_eq!(
        cli(&["knowledge-read", foreign.to_str().unwrap(), &granted])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(std::fs::read(&foreign).unwrap(), before);
}
