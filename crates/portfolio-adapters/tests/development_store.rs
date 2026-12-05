use portfolio_adapters::{
    development_store::{DevelopmentSqliteStore, HISTORY_LIMIT},
    sync::SyncSqliteStore,
};
use portfolio_app::activity_derive::{DevelopmentReport, DevelopmentSnapshot};
use portfolio_domain::source::SourceReadError;
use rusqlite::Connection;
use std::path::PathBuf;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pi-devstore-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn snap(binding: &str, at: &str) -> DevelopmentSnapshot {
    DevelopmentSnapshot::new(
        binding.into(),
        at.into(),
        DevelopmentReport {
            observed: vec![],
            unavailable: vec![7],
            complete: false,
        },
    )
}

#[test]
fn appends_dedupes_and_returns_newest_first_per_binding() {
    let path = dir("basic").join("dev.sqlite");
    let mut store = DevelopmentSqliteStore::open(&path).unwrap();
    assert!(store
        .append(&snap("b1", "2026-12-01T00:00:00Z"), "b1")
        .unwrap());
    assert!(!store
        .append(&snap("b1", "2026-12-01T00:00:00Z"), "b1")
        .unwrap());
    assert!(store
        .append(&snap("b1", "2026-12-02T00:00:00Z"), "b1")
        .unwrap());
    assert!(store
        .append(&snap("b2", "2026-12-03T00:00:00Z"), "b2")
        .unwrap());
    let h = store.history("b1").unwrap();
    assert_eq!(
        h.iter()
            .map(|s| s.generated_at.as_str())
            .collect::<Vec<_>>(),
        ["2026-12-02T00:00:00Z", "2026-12-01T00:00:00Z"]
    );
    assert!(!h[0].complete);
    assert_eq!(store.latest("b2").unwrap().unwrap().binding, "b2");
    assert!(store.latest("other").unwrap().is_none());
    drop(store);
    // Reopening keeps everything.
    assert_eq!(
        DevelopmentSqliteStore::open(&path)
            .unwrap()
            .count()
            .unwrap(),
        3
    );
}

#[test]
fn another_grant_cannot_append_and_history_is_limited_but_never_deleted() {
    let path = dir("limit").join("dev.sqlite");
    let mut store = DevelopmentSqliteStore::open(&path).unwrap();
    assert_eq!(
        store.append(&snap("b1", "2026-12-01T00:00:00Z"), "b2"),
        Err(SourceReadError::Unauthorized)
    );
    assert_eq!(store.count().unwrap(), 0);
    for i in 0..HISTORY_LIMIT + 3 {
        store
            .append(&snap("b1", &format!("2026-12-01T00:00:{i:02}Z")), "b1")
            .unwrap();
    }
    assert_eq!(store.history("b1").unwrap().len(), HISTORY_LIMIT);
    assert_eq!(store.count().unwrap(), (HISTORY_LIMIT + 3) as u64);
}

#[test]
fn foreign_future_and_occupied_files_are_refused_untouched() {
    let d = dir("refuse");
    // The sync database.
    let sync = d.join("sync.sqlite");
    drop(SyncSqliteStore::open(&sync).unwrap());
    let before = std::fs::read(&sync).unwrap();
    assert!(DevelopmentSqliteStore::open(&sync).is_err());
    assert_eq!(before, std::fs::read(&sync).unwrap());
    // A future version of this store.
    let future = d.join("future.sqlite");
    drop(DevelopmentSqliteStore::open(&future).unwrap());
    Connection::open(&future)
        .unwrap()
        .pragma_update(None, "user_version", 2)
        .unwrap();
    assert!(DevelopmentSqliteStore::open(&future).is_err());
    // An unversioned file that already holds a table.
    let occupied = d.join("occupied.sqlite");
    Connection::open(&occupied)
        .unwrap()
        .execute_batch("CREATE TABLE t(x)")
        .unwrap();
    assert!(DevelopmentSqliteStore::open(&occupied).is_err());
    let tables: i64 = Connection::open(&occupied)
        .unwrap()
        .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tables, 1);
}

#[test]
fn tampered_rows_and_changed_schema_are_detected() {
    let path = dir("tamper").join("dev.sqlite");
    let mut store = DevelopmentSqliteStore::open(&path).unwrap();
    store
        .append(&snap("b1", "2026-12-01T00:00:00Z"), "b1")
        .unwrap();
    drop(store);
    let c = Connection::open(&path).unwrap();
    c.execute(
        "UPDATE snapshots SET payload=replace(payload,'\"complete\":false','\"complete\":true')",
        [],
    )
    .unwrap();
    drop(c);
    let store = DevelopmentSqliteStore::open(&path).unwrap();
    assert_eq!(store.history("b1"), Err(SourceReadError::Unavailable));
    drop(store);
    // The table recreated without its unique constraint: refused, so dedupe cannot silently stop.
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "DROP TABLE snapshots; CREATE TABLE snapshots(id INTEGER PRIMARY KEY AUTOINCREMENT, binding TEXT NOT NULL, sha256 TEXT NOT NULL, payload TEXT NOT NULL);",
        )
        .unwrap();
    assert!(DevelopmentSqliteStore::open(&path).is_err());
    // An extra object is refused too.
    let other = dir("extra").join("dev.sqlite");
    drop(DevelopmentSqliteStore::open(&other).unwrap());
    Connection::open(&other)
        .unwrap()
        .execute("CREATE INDEX extra ON snapshots(payload)", [])
        .unwrap();
    assert!(DevelopmentSqliteStore::open(&other).is_err());
    // A trigger whose name starts `sqlite` plus any character is not a reserved object: refused.
    let hidden = dir("hidden").join("dev.sqlite");
    drop(DevelopmentSqliteStore::open(&hidden).unwrap());
    Connection::open(&hidden)
        .unwrap()
        .execute_batch("CREATE TRIGGER sqliteXdrop AFTER INSERT ON snapshots BEGIN DELETE FROM snapshots; END;")
        .unwrap();
    assert!(DevelopmentSqliteStore::open(&hidden).is_err());
}
