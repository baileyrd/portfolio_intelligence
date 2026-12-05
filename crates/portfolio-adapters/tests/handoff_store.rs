use portfolio_adapters::{development_store::DevelopmentSqliteStore, handoff_store::*};
use portfolio_domain::handoff::{Record, Refusal, RefusalRecord};
use rusqlite::Connection;
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pi-handoffstore-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn refusal(a: &str) -> Record {
    Record::Refusal(RefusalRecord {
        a: a.into(),
        b: "b".into(),
        reason: Refusal::InsufficientEvidence,
        dossier_sha256: "0".repeat(64),
    })
}
fn repos(r: &[&str]) -> Vec<String> {
    r.iter().map(|s| s.to_string()).collect()
}

#[test]
fn appends_dedupes_filters_by_grant_and_survives_reopen() {
    let path = dir("basic").join("h.sqlite");
    let mut s = HandoffSqliteStore::open(&path).unwrap();
    assert!(s.append(&refusal("x"), &repos(&["r1", "r2"])).unwrap());
    assert!(!s.append(&refusal("x"), &repos(&["r1", "r2"])).unwrap());
    assert!(s.append(&refusal("y"), &repos(&["r1"])).unwrap());
    drop(s);
    let s = HandoffSqliteStore::open(&path).unwrap();
    let all = s.list(&|_| true).unwrap();
    assert_eq!(all, [refusal("y"), refusal("x")], "newest first");
    // A record needs every one of its repositories to stay readable.
    assert_eq!(s.list(&|r| r == "r1").unwrap(), [refusal("y")]);
    assert!(s.list(&|_| false).unwrap().is_empty());
}

#[test]
fn foreign_files_and_tampered_rows_are_refused() {
    let d = dir("guard");
    let dev = d.join("dev.sqlite");
    DevelopmentSqliteStore::open(&dev).unwrap();
    let before = std::fs::read(&dev).unwrap();
    assert!(HandoffSqliteStore::open(&dev).is_err());
    assert_eq!(std::fs::read(&dev).unwrap(), before, "refused unchanged");

    let path = d.join("h.sqlite");
    let mut s = HandoffSqliteStore::open(&path).unwrap();
    s.append(&refusal("x"), &repos(&["r1"])).unwrap();
    s.append(&refusal("y"), &repos(&["hidden"])).unwrap();
    drop(s);
    Connection::open(&path)
        .unwrap()
        .execute(
            "UPDATE records SET payload = replace(payload, '\"x\"', '\"z\"')",
            [],
        )
        .unwrap();
    let s = HandoffSqliteStore::open(&path).unwrap();
    assert!(s.list(&|_| true).is_err(), "visible tampered row aborts");
    // A hidden row is never read, so a bad one there cannot leak through an error.
    assert_eq!(s.list(&|r| r == "hidden").unwrap(), [refusal("y")]);
}

#[test]
fn scope_is_bound_to_the_record_and_never_empty() {
    let path = dir("scope").join("h.sqlite");
    let mut s = HandoffSqliteStore::open(&path).unwrap();
    assert!(s.append(&refusal("x"), &[]).is_err(), "empty scope refused");
    s.append(&refusal("x"), &repos(&["r1"])).unwrap();
    drop(s);
    for edited in ["[]", "[\"r1\",\"r2\"]"] {
        let c = Connection::open(&path).unwrap();
        c.execute("UPDATE records SET repositories = ?1", [edited])
            .unwrap();
        let s = HandoffSqliteStore::open(&path).unwrap();
        // An edited scope never discloses the record: a closed grant gets nothing (an error, or
        // a hidden row when the wider scope is unreadable) and an open grant gets an error.
        assert!(s.list(&|_| false).map_or(true, |v| v.is_empty()));
        assert!(s.list(&|_| true).is_err(), "{edited}");
    }
}
