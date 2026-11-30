use portfolio_adapters::knowledge::{parse_chatgpt_conversations, parse_markdown};
use portfolio_app::knowledge_candidates::*;
use portfolio_app::memory_retrieval::Hit;
use portfolio_domain::initiative::*;
use portfolio_domain::knowledge::{Coverage, ImportLimits, KnowledgeDocument};
use portfolio_domain::memory::*;
use portfolio_domain::source::{SourceKind, SourceScope};

const CHAT: &[u8] = include_bytes!("../../../fixtures/candidates/discussion.json");
const NOTES: &[u8] = include_bytes!("../../../fixtures/candidates/notes.md");

fn docs() -> Vec<KnowledgeDocument> {
    let s = SourceScope {
        source: SourceKind::ConversationExport,
        id: "x".into(),
    };
    let mut d: Vec<_> =
        parse_chatgpt_conversations(&s, CHAT, Coverage::Unknown, ImportLimits::default())
            .unwrap()
            .batch
            .documents
            .into_iter()
            .map(|d| d.0)
            .collect();
    let md = parse_markdown(
        &s,
        "notes.md",
        NOTES,
        Coverage::Unknown,
        ImportLimits::default(),
    )
    .unwrap();
    d.extend(md.documents.into_iter().map(|d| d.0));
    d
}

fn hit(id: &str, text: &str, kind: &str, writer: Writer, state: MemoryState) -> Hit {
    let scope = SourceScope {
        source: SourceKind::RemindMe,
        id: "mem".into(),
    };
    let record = MemoryRecord {
        id: id.into(),
        kind: kind.into(),
        content: Some(text.into()),
        redacted: false,
        state,
        writer,
        confidence: None,
        valid_from: None,
        valid_until: None,
        updated_at: Some("2026-11-01T00:00:00Z".into()),
        subject: None,
        predicate: None,
        object: None,
        superseded_by: None,
        source_ref: None,
    };
    let citation = Citation {
        scope,
        memory_id: id.into(),
        revision: record.updated_at.clone(),
        writer,
        state,
        original: OriginalStatus::NoSource,
    };
    Hit { record, citation }
}

fn find<'a>(c: &'a Candidates, kind: Kind, name: &str) -> Vec<&'a Candidate> {
    c.items
        .iter()
        .filter(|i| i.kind == kind && normalize(&i.name) == normalize(name))
        .collect()
}

#[test]
fn proposals_and_decisions_are_distinct_with_exact_quotes_and_locators() {
    let c = extract(&docs(), &[], &[]);
    let dec = find(&c, Kind::Decision, "Use SQLite for the registry");
    assert_eq!(dec.len(), 1);
    assert_eq!(
        dec[0].stance,
        Stance::UserStatement,
        "a chat line is never owner approval"
    );
    assert_eq!(dec[0].quote, "Decision: Use SQLite for the registry");
    match &dec[0].origin {
        Origin::Knowledge {
            source_id, locator, ..
        } => {
            assert_eq!(
                (source_id.as_str(), locator.as_str()),
                ("d1", "message:u2/user#1")
            );
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(
        find(&c, Kind::Requirement, "The CLI must never write to GitHub").len(),
        1
    );
    assert_eq!(
        find(&c, Kind::Decision, "We decided to keep the parser shared.")[0].stance,
        Stance::Unattributed
    );
    assert!(c.items.iter().all(|i| i.analyzer == ANALYZER));
}

#[test]
fn repeated_names_and_ambiguous_ownership_surface_without_merging() {
    let c = extract(&docs(), &[], &[]);
    let atlas = find(&c, Kind::Idea, "Atlas Importer");
    assert_eq!(atlas.len(), 2, "both spellings stay separate");
    assert!(atlas
        .iter()
        .all(|a| a.flags.contains(&Flag::Repeated) && a.flags.contains(&Flag::AmbiguousOwnership)));
    assert_eq!(c.groups.len(), 1);
    assert_eq!(c.groups[0].candidate_ids.len(), 2);
}

#[test]
fn never_established_ideas_are_flagged() {
    let c = extract(&docs(), &[], &[]);
    let cache = find(&c, Kind::Idea, "Cache Layer");
    assert_eq!(cache[0].stance, Stance::Proposal);
    assert!(cache[0].flags.contains(&Flag::NeverEstablished));
    let atlas = find(&c, Kind::Idea, "Atlas Importer");
    assert!(
        atlas
            .iter()
            .all(|a| !a.flags.contains(&Flag::NeverEstablished)),
        "a user also stated it"
    );
}

#[test]
fn memory_decisions_keep_authority_and_state_flags() {
    let hits = [
        hit(
            "m1",
            "Keep one registry",
            "decision",
            Writer::Human,
            MemoryState::Active,
        ),
        hit(
            "m2",
            "Use Postgres",
            "decision",
            Writer::Model,
            MemoryState::Superseded,
        ),
        hit(
            "m3",
            "Use MySQL",
            "decision",
            Writer::Human,
            MemoryState::Conflicting,
        ),
        hit(
            "m4",
            "Idea: Graph view",
            "fact",
            Writer::Model,
            MemoryState::Active,
        ),
    ];
    let c = extract(&[], &hits, &[]);
    let by = |n: &str| c.items.iter().find(|i| i.name == n).unwrap();
    assert_eq!(by("Keep one registry").stance, Stance::OwnerStated);
    assert_eq!(by("Use Postgres").stance, Stance::Proposal);
    assert!(by("Use Postgres").flags.contains(&Flag::Superseded));
    assert!(by("Use MySQL").flags.contains(&Flag::Conflicting));
    assert!(by("Graph view").flags.contains(&Flag::NeverEstablished));
    assert!(matches!(
        by("Keep one registry").origin,
        Origin::Memory { .. }
    ));
}

#[test]
fn existing_ids_are_linked_only_and_redacted_memories_yield_nothing() {
    let known = [KnownEntity {
        id: "proj-1".into(),
        name: "portfolio intelligence".into(),
    }];
    let c = extract(&docs(), &[], &known);
    assert_eq!(
        find(&c, Kind::Project, "Portfolio Intelligence")[0].linked_ids,
        ["proj-1"]
    );
    let mut h = hit(
        "m9",
        "Decision: secret plan",
        "decision",
        Writer::Human,
        MemoryState::Active,
    );
    h.record.content = None;
    h.record.redacted = true;
    assert!(extract(&[], &[h], &[]).items.is_empty());
}

#[test]
fn extraction_is_deterministic_and_idempotent() {
    let a = extract(&docs(), &[], &[]);
    let b = extract(&docs(), &[], &[]);
    assert_eq!(a, b);
    let ids: std::collections::BTreeSet<_> = a.items.iter().map(|i| &i.id).collect();
    assert_eq!(ids.len(), a.items.len());
}

#[test]
fn candidates_feed_resumption_only_as_decisions_and_goals() {
    use portfolio_domain::continuity::{Basis, Family, Field};
    let obs = portfolio_app::continuity::from_candidates(&extract(&docs(), &[], &[]));
    assert!(obs
        .iter()
        .all(|o| matches!(o.field, Field::Decisions | Field::Goals)));
    let dec = obs
        .iter()
        .find(|o| o.field == Field::Decisions && o.text.contains("SQLite"))
        .unwrap();
    assert_eq!(
        (dec.basis, dec.source.family),
        (Basis::Inferred, Family::Knowledge)
    );
    assert!(
        !obs.iter().any(|o| o.text.contains("Atlas")),
        "ideas are not status facts"
    );
}
