use portfolio_adapters::knowledge::{parse_chatgpt_conversations, parse_markdown};
use portfolio_app::knowledge_import::*;
use portfolio_domain::knowledge::*;
use portfolio_domain::source::{SourceKind, SourceScope};
use std::cell::Cell;

const EXPORT: &[u8] = include_bytes!("../../../fixtures/knowledge/conversations.json");

fn scope() -> SourceScope {
    SourceScope {
        source: SourceKind::ConversationExport,
        id: "export-1".into(),
    }
}
fn parse(
    bytes: &[u8],
    coverage: Coverage,
) -> Result<portfolio_adapters::knowledge::ParsedExport, ImportError> {
    parse_chatgpt_conversations(&scope(), bytes, coverage, ImportLimits::default())
}

#[test]
fn chatgpt_export_keeps_ids_order_timestamps_and_original_bytes() {
    let p = parse(EXPORT, Coverage::Unknown).unwrap();
    assert_eq!(p.skipped_empty, ["c3"]);
    assert_eq!(p.batch.artifact_sha256, sha256_hex(EXPORT));
    let (c1, bytes) = &p.batch.documents[0];
    assert_eq!(c1.source_id, "c1");
    assert_eq!(c1.created_at.as_deref(), Some("2023-11-14T22:13:20Z"));
    let loc: Vec<_> = c1.chunks.iter().map(|c| c.locator.as_str()).collect();
    assert_eq!(loc, ["message:m1/user", "message:m2/assistant"]);
    assert_eq!(c1.sha256, sha256_hex(bytes));
    assert!(std::str::from_utf8(bytes).unwrap().contains(r#""id":"c1""#));
    let (c2, _) = &p.batch.documents[1];
    assert!(c2.created_at.is_none() && c2.title.is_none());
}

#[test]
fn repeat_import_changes_nothing_and_change_appends_a_revision() {
    let mut store = MemoryKnowledgeStore::default();
    let batch = parse(EXPORT, Coverage::Unknown).unwrap().batch;
    let first = import(&mut store, &scope(), &batch, None, || false).unwrap();
    assert!(first.outcomes.iter().all(|o| o.1 == DocumentOutcome::Added));
    let again = import(&mut store, &scope(), &batch, None, || false).unwrap();
    assert!(again
        .outcomes
        .iter()
        .all(|o| o.1 == DocumentOutcome::Unchanged));
    assert_eq!(store.record(&scope(), "c1").unwrap().revisions.len(), 1);

    let edited = String::from_utf8_lossy(EXPORT).replace("Reuse the docs parser.", "Reuse it.");
    let next = parse(edited.as_bytes(), Coverage::Unknown).unwrap().batch;
    let r = import(&mut store, &scope(), &next, None, || false).unwrap();
    assert_eq!(r.outcomes[0].1, DocumentOutcome::Revised);
    let rec = store.record(&scope(), "c1").unwrap();
    assert_eq!(rec.revisions.len(), 2);
    assert_ne!(rec.revisions[0].original, rec.revisions[1].original);
}

#[test]
fn cancellation_stops_between_documents_and_resumes() {
    let mut store = MemoryKnowledgeStore::default();
    let batch = parse(EXPORT, Coverage::Unknown).unwrap().batch;
    let polls = Cell::new(0);
    let r = import(&mut store, &scope(), &batch, None, || {
        polls.set(polls.get() + 1);
        polls.get() > 1
    })
    .unwrap();
    let cp = r.cancelled_at.expect("cancelled");
    assert_eq!(cp.done, 1);
    assert_eq!(store.active_ids(&scope()), ["c1"]);
    let done = import(&mut store, &scope(), &batch, Some(&cp), || false).unwrap();
    assert_eq!(done.outcomes, [("c2".to_string(), DocumentOutcome::Added)]);
    let other = parse(b"[{\"id\":\"z\",\"mapping\":{\"n\":{\"message\":{\"id\":\"q\",\"content\":{\"parts\":[\"x\"]}}}}}]", Coverage::Unknown).unwrap().batch;
    assert_eq!(
        import(&mut store, &scope(), &other, Some(&cp), || false),
        Err(ImportError::StaleCheckpoint)
    );
}

#[test]
fn deletion_needs_explicit_tombstone_or_declared_complete_coverage() {
    let mut store = MemoryKnowledgeStore::default();
    let full = parse(EXPORT, Coverage::Unknown).unwrap().batch;
    import(&mut store, &scope(), &full, None, || false).unwrap();
    let only_c2 = parse(
        br#"[{"id":"c2","mapping":{"n1":{"message":{"id":"x1","content":{"parts":["No timestamps here"]}}}}}]"#,
        Coverage::Unknown,
    )
    .unwrap()
    .batch;
    import(&mut store, &scope(), &only_c2, None, || false).unwrap();
    assert_eq!(
        store.active_ids(&scope()),
        ["c1", "c2"],
        "unknown coverage never deletes"
    );

    let complete = parse(
        br#"[{"id":"c2","mapping":{"n1":{"message":{"id":"x1","content":{"parts":["No timestamps here"]}}}}}]"#,
        Coverage::Complete,
    )
    .unwrap()
    .batch;
    let r = import(&mut store, &scope(), &complete, None, || false).unwrap();
    assert_eq!(r.tombstoned, ["c1"]);
    let rec = store.record(&scope(), "c1").unwrap();
    assert!(
        rec.tombstoned && !rec.revisions.is_empty(),
        "bytes survive a tombstone"
    );

    let back = import(&mut store, &scope(), &full, None, || false).unwrap();
    assert!(back
        .outcomes
        .contains(&("c1".to_string(), DocumentOutcome::Restored)));
    assert!(tombstone(&mut store, &scope(), "c2"));
    assert!(!tombstone(&mut store, &scope(), "nope"));
}

#[test]
fn malformed_large_and_wrong_scope_inputs_fail_explicitly() {
    assert_eq!(
        parse(b"{not json", Coverage::Unknown),
        Err(ImportError::Malformed)
    );
    assert_eq!(parse(b"{}", Coverage::Unknown), Err(ImportError::Malformed));
    assert_eq!(parse(b"[]", Coverage::Unknown), Err(ImportError::Empty));
    assert_eq!(
        parse(br#"[{"mapping":{}}]"#, Coverage::Unknown),
        Err(ImportError::Malformed)
    );
    assert_eq!(
        parse(br#"[{"id":"a"},{"id":"a"}]"#, Coverage::Unknown),
        Err(ImportError::DuplicateSourceId)
    );
    let small = ImportLimits {
        max_bytes: 10,
        ..Default::default()
    };
    assert_eq!(
        parse_chatgpt_conversations(&scope(), EXPORT, Coverage::Unknown, small),
        Err(ImportError::TooLarge)
    );
    let few = ImportLimits {
        max_documents: 1,
        ..Default::default()
    };
    assert_eq!(
        parse_chatgpt_conversations(&scope(), EXPORT, Coverage::Unknown, few),
        Err(ImportError::TooManyDocuments)
    );
    let wrong = SourceScope {
        source: SourceKind::RemindMe,
        id: "x".into(),
    };
    assert_eq!(
        parse_chatgpt_conversations(&wrong, EXPORT, Coverage::Unknown, Default::default()),
        Err(ImportError::WrongScopeKind)
    );
    let mut store = MemoryKnowledgeStore::default();
    let md = parse_markdown(
        &scope(),
        "n.md",
        b"# n\n",
        Coverage::Unknown,
        Default::default(),
    )
    .unwrap();
    assert_eq!(
        import(&mut store, &wrong, &md, None, || false),
        Err(ImportError::WrongScopeKind)
    );
}

#[test]
fn large_message_is_chunked_not_rejected() {
    let big = "a".repeat(20_000);
    let json = format!(
        r#"[{{"id":"b","mapping":{{"n":{{"message":{{"id":"m","content":{{"parts":["{big}"]}}}}}}}}}}]"#
    );
    let p = parse(json.as_bytes(), Coverage::Unknown).unwrap();
    let chunks = &p.batch.documents[0].0.chunks;
    assert!(chunks.len() > 4 && chunks[1].locator == "message:m/unknown@4096");
}
