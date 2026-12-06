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
    let first = import(
        &mut store,
        &scope(),
        &b,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert!(first.outcomes.iter().all(|o| o.1 == DocumentOutcome::Added));
    drop(store);
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    let again = import(
        &mut store,
        &scope(),
        &b,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert!(again
        .outcomes
        .iter()
        .all(|o| o.1 == DocumentOutcome::Unchanged));
    let rec = store.record(&scope(), "c1").unwrap().unwrap();
    assert_eq!(rec.revisions.len(), 1);
    assert_eq!(
        rec.revisions[0].document.sha256,
        sha256_hex(rec.revisions[0].original.as_deref().unwrap())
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
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    let edited = String::from_utf8_lossy(EXPORT).replace("Reuse the docs parser.", "Reuse it.");
    let r = import(
        &mut store,
        &scope(),
        &batch(edited.as_bytes(), Coverage::Unknown),
        Retention::KeepOriginal,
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
        Retention::KeepOriginal,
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
        Retention::KeepOriginal,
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
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert!(r.tombstoned.is_empty());
    let r = import(
        &mut store,
        &scope(),
        &batch(one.as_bytes(), Coverage::Complete),
        Retention::KeepOriginal,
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
    let r = import(
        &mut store,
        &scope(),
        &b,
        Retention::KeepOriginal,
        None,
        || {
            polls.set(polls.get() + 1);
            polls.get() > 1
        },
    )
    .unwrap();
    let cp = r.cancelled_at.unwrap();
    assert_eq!(store.active_ids(&scope()).unwrap(), ["c1"]);
    let rest = import(
        &mut store,
        &scope(),
        &b,
        Retention::KeepOriginal,
        Some(&cp),
        || false,
    )
    .unwrap();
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
        Retention::KeepOriginal,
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

fn retained(p: &PathBuf) -> i64 {
    Connection::open(p)
        .unwrap()
        .query_row(
            "SELECT count(*) FROM revisions WHERE original IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap()
}
fn md(text: &str) -> ImportBatch {
    portfolio_adapters::knowledge::parse_markdown(
        &scope(),
        "n.md",
        text.as_bytes(),
        Coverage::Unknown,
        ImportLimits::default(),
    )
    .unwrap()
}

#[test]
fn default_keeps_digest_and_records_but_no_raw_payload() {
    let p = path("digest-only");
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    let b = batch(EXPORT, Coverage::Unknown);
    let first = import(&mut store, &scope(), &b, Retention::default(), None, || {
        false
    })
    .unwrap();
    assert!(first.outcomes.iter().all(|o| o.1 == DocumentOutcome::Added));
    let m = md("# Note\n\nbody\n");
    import(
        &mut store,
        &scope(),
        &m,
        Retention::DigestOnly,
        None,
        || false,
    )
    .unwrap();
    drop(store);
    assert_eq!(retained(&p), 0, "no BLOB rows");
    let on_disk = std::fs::read(&p).unwrap();
    assert!(
        !on_disk.windows(9).any(|w| w == b"\"mapping\""),
        "raw JSON absent from the file"
    );
    let store = KnowledgeSqliteStore::open(&p).unwrap();
    let rec = store.record(&scope(), "c1").unwrap().unwrap();
    assert!(rec.revisions[0].original.is_none());
    assert_eq!(
        rec.revisions[0].document.sha256, b.documents[0].0.sha256,
        "source digest kept"
    );
    assert!(
        !rec.revisions[0].document.chunks.is_empty(),
        "extracted records kept"
    );
    let note = store.record(&scope(), "n.md").unwrap().unwrap();
    assert_eq!(
        note.revisions[0].document.sha256,
        sha256_hex(b"# Note\n\nbody\n")
    );
    assert!(note.revisions[0].original.is_none());
}

#[test]
fn opt_in_keeps_original_bytes_checked_against_the_digest() {
    let p = path("keep");
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    import(
        &mut store,
        &scope(),
        &batch(EXPORT, Coverage::Unknown),
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    import(
        &mut store,
        &scope(),
        &md("# Note\n\nbody\n"),
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    let note = store.record(&scope(), "n.md").unwrap().unwrap();
    assert_eq!(
        note.revisions[0].original.as_deref(),
        Some(&b"# Note\n\nbody\n"[..])
    );
    let rec = store.record(&scope(), "c1").unwrap().unwrap();
    let kept = rec.revisions[0].original.as_deref().unwrap();
    assert_eq!(sha256_hex(kept), rec.revisions[0].document.sha256);
    drop(store);
    assert_eq!(retained(&p), 4);
}

#[test]
fn reruns_stay_idempotent_in_both_modes_and_never_backfill_bytes() {
    let p = path("rerun");
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    let b = batch(EXPORT, Coverage::Unknown);
    for _ in 0..2 {
        let r = import(
            &mut store,
            &scope(),
            &b,
            Retention::DigestOnly,
            None,
            || false,
        )
        .unwrap();
        assert!(r.outcomes.iter().all(|o| o.1 != DocumentOutcome::Revised));
    }
    // Opting in later is `Unchanged`: revisions are append-only, so no bytes are added after the fact.
    let r = import(
        &mut store,
        &scope(),
        &b,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert!(r.outcomes.iter().all(|o| o.1 == DocumentOutcome::Unchanged));
    assert_eq!(
        store
            .record(&scope(), "c1")
            .unwrap()
            .unwrap()
            .revisions
            .len(),
        1
    );
    drop(store);
    assert_eq!(retained(&p), 0);
    // A changed document under opt-in appends a revision that does keep its bytes.
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    let edited = String::from_utf8_lossy(EXPORT).replace("Reuse the docs parser.", "Reuse it.");
    import(
        &mut store,
        &scope(),
        &batch(edited.as_bytes(), Coverage::Unknown),
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    let rec = store.record(&scope(), "c1").unwrap().unwrap();
    assert!(rec.revisions[0].original.is_none() && rec.revisions[1].original.is_some());
}

#[test]
fn a_checkpoint_does_not_cross_retention_modes() {
    let mut store = KnowledgeSqliteStore::open(&path("cp-mode")).unwrap();
    let b = batch(EXPORT, Coverage::Unknown);
    let cp = import(
        &mut store,
        &scope(),
        &b,
        Retention::DigestOnly,
        None,
        || true,
    )
    .unwrap()
    .cancelled_at
    .unwrap();
    assert_eq!(
        import(
            &mut store,
            &scope(),
            &b,
            Retention::KeepOriginal,
            Some(&cp),
            || false
        ),
        Err(ImportError::StaleCheckpoint)
    );
}

#[test]
fn later_default_runs_and_tombstones_never_erase_retained_bytes() {
    let p = path("no-erase");
    let mut store = KnowledgeSqliteStore::open(&p).unwrap();
    let b = batch(EXPORT, Coverage::Unknown);
    import(
        &mut store,
        &scope(),
        &b,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    import(
        &mut store,
        &scope(),
        &b,
        Retention::DigestOnly,
        None,
        || false,
    )
    .unwrap();
    let edited = String::from_utf8_lossy(EXPORT).replace("Reuse the docs parser.", "Reuse it.");
    import(
        &mut store,
        &scope(),
        &batch(edited.as_bytes(), Coverage::Complete),
        Retention::DigestOnly,
        None,
        || false,
    )
    .unwrap();
    assert!(tombstone(&mut store, &scope(), "c1").unwrap());
    let rec = store.record(&scope(), "c1").unwrap().unwrap();
    assert!(rec.tombstoned);
    assert!(
        rec.revisions[0].original.is_some(),
        "earlier retained bytes survive"
    );
    assert!(
        rec.revisions[1].original.is_none(),
        "the digest-only revision keeps none"
    );
    drop(store);
    assert_eq!(
        retained(&p),
        3,
        "all three originally kept documents still hold bytes"
    );
}
