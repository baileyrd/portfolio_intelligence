use portfolio_adapters::knowledge::parse_chatgpt_conversations;
use portfolio_adapters::knowledge_store::KnowledgeSqliteStore;
use portfolio_app::knowledge_import::*;
use portfolio_domain::knowledge::*;
use portfolio_domain::source::{SourceKind, SourceScope};
use rusqlite::Connection;
use std::path::PathBuf;

const EXPORT: &[u8] = include_bytes!("../../../fixtures/knowledge/conversations.json");

fn scope() -> SourceScope {
    SourceScope {
        source: SourceKind::ConversationExport,
        id: "export-1".into(),
    }
}
fn path(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("knowledge-store-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_file(&d);
    d
}
fn batch(bytes: &[u8], coverage: Coverage) -> ImportBatch {
    parse_chatgpt_conversations(&scope(), bytes, coverage, ImportLimits::default())
        .unwrap()
        .batch
}

#[test]
fn state_survives_reopen_and_repeat_import_is_unchanged() {
    let p = path("reopen");
    let b = batch(EXPORT, Coverage::Unknown);
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    let first = import(&mut store, &scope(), &b, None, || false).unwrap();
    assert!(first.outcomes.iter().all(|o| o.1 == DocumentOutcome::Added));
    drop(store);
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    let again = import(&mut store, &scope(), &b, None, || false).unwrap();
    assert!(again
        .outcomes
        .iter()
        .all(|o| o.1 == DocumentOutcome::Unchanged));
    let rec = store.record(&scope(), "c1").unwrap().unwrap();
    assert_eq!(rec.revisions.len(), 1);
    assert_eq!(
        rec.revisions[0].document.sha256,
        sha256_hex(&rec.revisions[0].original)
    );
    assert!(store.record(&scope(), "nope").unwrap().is_none());
}

#[test]
fn change_appends_revision_and_keeps_old_bytes() {
    let mut store = KnowledgeSqliteStore::open(&path("revise")).unwrap();
    import(
        &mut store,
        &scope(),
        &batch(EXPORT, Coverage::Unknown),
        None,
        || false,
    )
    .unwrap();
    let edited = String::from_utf8_lossy(EXPORT).replace("Reuse the docs parser.", "Reuse it.");
    let r = import(
        &mut store,
        &scope(),
        &batch(edited.as_bytes(), Coverage::Unknown),
        None,
        || false,
    )
    .unwrap();
    assert_eq!(r.outcomes[0].1, DocumentOutcome::Revised);
    let rec = store.record(&scope(), "c1").unwrap().unwrap();
    assert_eq!(rec.revisions.len(), 2);
    assert_ne!(rec.revisions[0].original, rec.revisions[1].original);
}

#[test]
fn tombstone_restore_and_coverage_semantics() {
    let p = path("tomb");
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    import(
        &mut store,
        &scope(),
        &batch(EXPORT, Coverage::Unknown),
        None,
        || false,
    )
    .unwrap();
    assert!(tombstone(&mut store, &scope(), "c2").unwrap());
    assert!(!tombstone(&mut store, &scope(), "nope").unwrap());
    drop(store);
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    assert_eq!(store.active_ids(&scope()).unwrap(), ["c1", "c3"]);
    assert_eq!(
        store
            .record(&scope(), "c2")
            .unwrap()
            .unwrap()
            .revisions
            .len(),
        1
    );
    let r = import(
        &mut store,
        &scope(),
        &batch(EXPORT, Coverage::Unknown),
        None,
        || false,
    )
    .unwrap();
    assert_eq!(r.outcomes[1], ("c2".into(), DocumentOutcome::Restored));
    // Unknown coverage never tombstones; a complete export of a subset does.
    let one = String::from_utf8_lossy(EXPORT).replace("\"id\":\"c2\"", "\"id\":\"c2x\"");
    let r = import(
        &mut store,
        &scope(),
        &batch(one.as_bytes(), Coverage::Unknown),
        None,
        || false,
    )
    .unwrap();
    assert!(r.tombstoned.is_empty());
    let r = import(
        &mut store,
        &scope(),
        &batch(one.as_bytes(), Coverage::Complete),
        None,
        || false,
    )
    .unwrap();
    assert_eq!(r.tombstoned, ["c2"]);
    assert_eq!(
        store
            .record(&scope(), "c2")
            .unwrap()
            .unwrap()
            .revisions
            .len(),
        1
    );
}

#[test]
fn cancellation_leaves_whole_documents_and_resumes() {
    let mut store = KnowledgeSqliteStore::open(&path("cancel")).unwrap();
    let b = batch(EXPORT, Coverage::Unknown);
    let polls = std::cell::Cell::new(0);
    let r = import(&mut store, &scope(), &b, None, || {
        polls.set(polls.get() + 1);
        polls.get() > 1
    })
    .unwrap();
    let cp = r.cancelled_at.unwrap();
    assert_eq!(store.active_ids(&scope()).unwrap(), ["c1"]);
    let rest = import(&mut store, &scope(), &b, Some(&cp), || false).unwrap();
    assert_eq!(rest.outcomes.len(), 2);
    assert_eq!(store.active_ids(&scope()).unwrap().len(), 3);
}

#[test]
fn refuses_foreign_future_and_altered_files() {
    let p = path("foreign");
    Connection::open(&p)
        .unwrap()
        .execute_batch("CREATE TABLE x(a)")
        .unwrap();
    assert!(
        KnowledgeSqliteStore::open(&p).is_err(),
        "occupied unversioned file"
    );

    let p = path("future");
    drop(KnowledgeSqliteStore::open(&p).unwrap());
    Connection::open(&p)
        .unwrap()
        .pragma_update(None, "user_version", 2)
        .unwrap();
    assert!(KnowledgeSqliteStore::open(&p).is_err(), "future version");

    let p = path("altered");
    drop(KnowledgeSqliteStore::open(&p).unwrap());
    Connection::open(&p)
        .unwrap()
        .execute_batch("DROP TRIGGER revisions_no_delete")
        .unwrap();
    assert!(KnowledgeSqliteStore::open(&p).is_err(), "missing trigger");
}

#[test]
fn revisions_are_append_only_and_corruption_is_refused() {
    let p = path("corrupt");
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    import(
        &mut store,
        &scope(),
        &batch(EXPORT, Coverage::Unknown),
        None,
        || false,
    )
    .unwrap();
    let c = Connection::open(&p).unwrap();
    assert!(c.execute("DELETE FROM revisions", []).is_err());
    assert!(c
        .execute("UPDATE revisions SET original=x'00'", [])
        .is_err());
    // A row edited behind the triggers' back is detected by its digest on read.
    c.execute_batch("DROP TRIGGER revisions_no_update; UPDATE revisions SET original=x'00' WHERE source_id='c1'").unwrap();
    assert_eq!(store.record(&scope(), "c1"), Err(ImportError::Store));
}
