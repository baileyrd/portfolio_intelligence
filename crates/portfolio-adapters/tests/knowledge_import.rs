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
    assert_eq!(
        p.batch.documents.len(),
        3,
        "empty conversation stays present"
    );
    assert!(p.batch.documents[2].0.chunks.is_empty());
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
    let first = import(
        &mut store,
        &scope(),
        &batch,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert!(first.outcomes.iter().all(|o| o.1 == DocumentOutcome::Added));
    let again = import(
        &mut store,
        &scope(),
        &batch,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert!(again
        .outcomes
        .iter()
        .all(|o| o.1 == DocumentOutcome::Unchanged));
    assert_eq!(
        store
            .record(&scope(), "c1")
            .unwrap()
            .unwrap()
            .revisions
            .len(),
        1
    );

    let edited = String::from_utf8_lossy(EXPORT).replace("Reuse the docs parser.", "Reuse it.");
    let next = parse(edited.as_bytes(), Coverage::Unknown).unwrap().batch;
    let r = import(
        &mut store,
        &scope(),
        &next,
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
fn cancellation_stops_between_documents_and_resumes() {
    let mut store = MemoryKnowledgeStore::default();
    let batch = parse(EXPORT, Coverage::Unknown).unwrap().batch;
    let polls = Cell::new(0);
    let r = import(
        &mut store,
        &scope(),
        &batch,
        Retention::KeepOriginal,
        None,
        || {
            polls.set(polls.get() + 1);
            polls.get() > 1
        },
    )
    .unwrap();
    let cp = r.cancelled_at.expect("cancelled");
    assert_eq!(cp.done, 1);
    assert_eq!(store.active_ids(&scope()).unwrap(), ["c1"]);
    let done = import(
        &mut store,
        &scope(),
        &batch,
        Retention::KeepOriginal,
        Some(&cp),
        || false,
    )
    .unwrap();
    assert_eq!(
        done.outcomes,
        [
            ("c2".to_string(), DocumentOutcome::Added),
            ("c3".to_string(), DocumentOutcome::Added)
        ]
    );
    let other = parse(b"[{\"id\":\"z\",\"mapping\":{\"n\":{\"message\":{\"id\":\"q\",\"content\":{\"parts\":[\"x\"]}}}}}]", Coverage::Unknown).unwrap().batch;
    assert_eq!(
        import(
            &mut store,
            &scope(),
            &other,
            Retention::KeepOriginal,
            Some(&cp),
            || false
        ),
        Err(ImportError::StaleCheckpoint)
    );
}

#[test]
fn deletion_needs_explicit_tombstone_or_declared_complete_coverage() {
    let mut store = MemoryKnowledgeStore::default();
    let full = parse(EXPORT, Coverage::Unknown).unwrap().batch;
    import(
        &mut store,
        &scope(),
        &full,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    let only_c2 = parse(
        br#"[{"id":"c2","mapping":{"n1":{"message":{"id":"x1","content":{"parts":["No timestamps here"]}}}}}]"#,
        Coverage::Unknown,
    )
    .unwrap()
    .batch;
    import(
        &mut store,
        &scope(),
        &only_c2,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert_eq!(
        store.active_ids(&scope()).unwrap(),
        ["c1", "c2", "c3"],
        "unknown coverage never deletes"
    );

    let complete = parse(
        br#"[{"id":"c2","mapping":{"n1":{"message":{"id":"x1","content":{"parts":["No timestamps here"]}}}}}]"#,
        Coverage::Complete,
    )
    .unwrap()
    .batch;
    let r = import(
        &mut store,
        &scope(),
        &complete,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert_eq!(r.tombstoned, ["c1", "c3"]);
    let rec = store.record(&scope(), "c1").unwrap().unwrap();
    assert!(
        rec.tombstoned && !rec.revisions.is_empty(),
        "bytes survive a tombstone"
    );

    let back = import(
        &mut store,
        &scope(),
        &full,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert!(back
        .outcomes
        .contains(&("c1".to_string(), DocumentOutcome::Restored)));
    assert!(tombstone(&mut store, &scope(), "c2").unwrap());
    assert!(!tombstone(&mut store, &scope(), "nope").unwrap());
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
    // The budget is enforced while reading the array: exactly-at-budget passes, one more fails,
    // and an over-budget element is never parsed (even a non-object one is only skipped).
    let one = |b: &[u8]| parse_chatgpt_conversations(&scope(), b, Coverage::Unknown, few);
    assert!(one(br#"[{"id":"a"}]"#).is_ok());
    assert_eq!(
        one(br#"[{"id":"a"},{"id":"b"},{"id":"c"}]"#),
        Err(ImportError::TooManyDocuments)
    );
    assert_eq!(
        one(br#"[{"id":"a"},[[[]]]]"#),
        Err(ImportError::TooManyDocuments)
    );
    assert_eq!(
        one(br#"[{"id":"a"},{"id":"b"} "#),
        Err(ImportError::Malformed)
    );
    assert_eq!(
        one(br#"[{"id":"a"},{"id":"b"}] x"#),
        Err(ImportError::Malformed)
    );
    assert_eq!(one(br#"[{"id":"a"},"#), Err(ImportError::Malformed));
    assert_eq!(one(br#"[{"id":"a"}] x"#), Err(ImportError::Malformed));
    assert_eq!(one(b"[]"), Err(ImportError::Empty));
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
        import(
            &mut store,
            &wrong,
            &md,
            Retention::KeepOriginal,
            None,
            || false
        ),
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

#[test]
fn checkpoint_is_bound_to_scope_and_sequence() {
    let mut store = MemoryKnowledgeStore::default();
    let batch = parse(EXPORT, Coverage::Unknown).unwrap().batch;
    let cp = import(
        &mut store,
        &scope(),
        &batch,
        Retention::KeepOriginal,
        None,
        || true,
    )
    .unwrap()
    .cancelled_at
    .unwrap();
    // Same bytes under another scope: the checkpoint must not carry over.
    let other = SourceScope {
        source: SourceKind::ConversationExport,
        id: "export-2".into(),
    };
    let moved =
        parse_chatgpt_conversations(&other, EXPORT, Coverage::Unknown, ImportLimits::default())
            .unwrap()
            .batch;
    assert_eq!(
        import(
            &mut store,
            &other,
            &moved,
            Retention::KeepOriginal,
            Some(&cp),
            || false
        ),
        Err(ImportError::StaleCheckpoint)
    );
    // A forged count past the end is refused before anything is written.
    let forged = Checkpoint {
        done: 99,
        ..cp.clone()
    };
    assert_eq!(
        import(
            &mut store,
            &scope(),
            &batch,
            Retention::KeepOriginal,
            Some(&forged),
            || false
        ),
        Err(ImportError::StaleCheckpoint)
    );
    assert!(store.active_ids(&scope()).unwrap().is_empty());
}

#[test]
fn present_but_textless_conversation_is_not_tombstoned_and_keeps_bytes() {
    let mut store = MemoryKnowledgeStore::default();
    let first = parse(EXPORT, Coverage::Unknown).unwrap().batch;
    import(
        &mut store,
        &scope(),
        &first,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    let complete = parse(EXPORT, Coverage::Complete).unwrap().batch;
    let r = import(
        &mut store,
        &scope(),
        &complete,
        Retention::KeepOriginal,
        None,
        || false,
    )
    .unwrap();
    assert!(r.tombstoned.is_empty());
    let c3 = store.record(&scope(), "c3").unwrap().unwrap();
    assert!(
        !c3.tombstoned
            && c3.revisions[0]
                .original
                .as_deref()
                .unwrap()
                .starts_with(b"{\"id\":\"c3\"")
    );
}

#[test]
fn chunk_budget_is_enforced_before_allocating_past_it() {
    let tiny = ImportLimits {
        max_chunk_bytes: 4,
        max_chunks_per_document: 3,
        ..Default::default()
    };
    let big = "x".repeat(10_000_000);
    let json = format!(
        r#"[{{"id":"b","mapping":{{"n":{{"message":{{"id":"m","content":{{"parts":["{big}"]}}}}}}}}}}]"#
    );
    let r = parse_chatgpt_conversations(&scope(), json.as_bytes(), Coverage::Unknown, tiny);
    assert_eq!(r, Err(ImportError::TooManyChunks));
    assert_eq!(
        markdown_document(&scope(), "a", big.as_bytes(), tiny),
        Err(ImportError::TooManyChunks)
    );
}
