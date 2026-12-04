use portfolio_adapters::knowledge::{parse_chatgpt_conversations, parse_markdown};
use portfolio_app::knowledge_candidates::*;
use portfolio_app::memory_retrieval::Hit;
use portfolio_domain::initiative::*;
use portfolio_domain::knowledge::{Coverage, ImportLimits, KnowledgeDocument};
use portfolio_domain::memory::*;
use portfolio_domain::source::{SourceKind, SourceScope};

const CHAT: &[u8] = include_bytes!("../../../fixtures/candidates/discussion.json");
const NOTES: &[u8] = include_bytes!("../../../fixtures/candidates/notes.md");

/// Test grant: everything is readable except the listed document scopes, memory ids and entity ids.
#[derive(Default)]
struct Grant {
    deny_scopes: Vec<&'static str>,
    deny_memories: Vec<&'static str>,
    deny_entities: Vec<&'static str>,
}

impl EvidenceGrant for Grant {
    fn document(&self, d: &KnowledgeDocument) -> bool {
        !self.deny_scopes.contains(&d.scope.id.as_str())
    }
    fn memory(&self, h: &Hit) -> bool {
        !self.deny_memories.contains(&h.record.id.as_str())
    }
    fn entity(&self, e: &KnownEntity) -> bool {
        !self.deny_entities.contains(&e.id.as_str())
    }
}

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
    let c = extract(&docs(), &[], &[], &Grant::default());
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
    let c = extract(&docs(), &[], &[], &Grant::default());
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
    let c = extract(&docs(), &[], &[], &Grant::default());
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
    let c = extract(&[], &hits, &[], &Grant::default());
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
    let c = extract(&docs(), &[], &known, &Grant::default());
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
    assert!(extract(&[], &[h], &[], &Grant::default()).items.is_empty());
}

#[test]
fn extraction_is_deterministic_and_idempotent() {
    let a = extract(&docs(), &[], &[], &Grant::default());
    let b = extract(&docs(), &[], &[], &Grant::default());
    assert_eq!(a, b);
    let ids: std::collections::BTreeSet<_> = a.items.iter().map(|i| &i.id).collect();
    assert_eq!(ids.len(), a.items.len());
}

#[test]
fn candidates_feed_resumption_only_as_decisions_and_goals() {
    use portfolio_domain::continuity::{Basis, Family, Field};
    let obs =
        portfolio_app::continuity::from_candidates(&extract(&docs(), &[], &[], &Grant::default()));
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

#[test]
fn revoked_sources_leave_no_output_and_no_derived_traces() {
    let all = extract(&docs(), &[], &[], &Grant::default());
    assert!(!all.items.is_empty());
    let revoked = Grant {
        deny_scopes: vec!["x"],
        ..Default::default()
    };
    assert_eq!(extract(&docs(), &[], &[], &revoked), Candidates::default());

    // A revoked memory neither appears nor makes a visible duplicate look repeated.
    let pair = || {
        [
            hit(
                "keep",
                "Decision: Use SQLite",
                "decision",
                Writer::Human,
                MemoryState::Active,
            ),
            hit(
                "gone",
                "Decision: Use SQLite",
                "decision",
                Writer::Model,
                MemoryState::Active,
            ),
        ]
    };
    let both = extract(&[], &pair(), &[], &Grant::default());
    assert!(both.items.iter().all(|i| i.flags.contains(&Flag::Repeated)));
    let g = Grant {
        deny_memories: vec!["gone"],
        ..Default::default()
    };
    let one = extract(&[], &pair(), &[], &g);
    assert_eq!(one.items.len(), 1);
    assert!(one.groups.is_empty() && one.items[0].flags.is_empty());

    // A revoked registry entity is never linked.
    let known = [KnownEntity {
        id: "proj-1".into(),
        name: "portfolio intelligence".into(),
    }];
    let g = Grant {
        deny_entities: vec!["proj-1"],
        ..Default::default()
    };
    let c = extract(&docs(), &[], &known, &g);
    assert!(c.items.iter().all(|i| i.linked_ids.is_empty()));
}

#[test]
fn expired_dormant_and_unknown_memory_states_are_flagged() {
    let hits = [
        hit(
            "e",
            "Decision: Use A",
            "decision",
            Writer::Human,
            MemoryState::Expired,
        ),
        hit(
            "d",
            "Decision: Use B",
            "decision",
            Writer::Human,
            MemoryState::Dormant,
        ),
        hit(
            "u",
            "Decision: Use C",
            "decision",
            Writer::Human,
            MemoryState::Unknown,
        ),
        hit(
            "a",
            "Decision: Use D",
            "decision",
            Writer::Human,
            MemoryState::Active,
        ),
    ];
    let c = extract(&[], &hits, &[], &Grant::default());
    let flags = |n: &str| c.items.iter().find(|i| i.name == n).unwrap().flags.clone();
    assert_eq!(flags("Use A"), [Flag::Expired]);
    assert_eq!(flags("Use B"), [Flag::Dormant]);
    assert_eq!(flags("Use C"), [Flag::UnknownStatus]);
    assert!(flags("Use D").is_empty());
}

#[test]
fn same_decision_text_stays_distinct_when_current_expired_or_superseded() {
    use portfolio_domain::continuity::{
        resume, Dormancy, Field, FieldState, ResumeInput, Standing,
    };
    let states = [
        ("m-active", MemoryState::Active),
        ("m-expired", MemoryState::Expired),
        ("m-superseded", MemoryState::Superseded),
        ("m-dormant", MemoryState::Dormant),
        ("m-conflict", MemoryState::Conflicting),
        ("m-unknown", MemoryState::Unknown),
    ];
    let hits: Vec<Hit> = states
        .iter()
        .map(|(id, st)| hit(id, "Decision: Use SQLite", "decision", Writer::Human, *st))
        .collect();
    let obs =
        portfolio_app::continuity::from_candidates(&extract(&[], &hits, &[], &Grant::default()));
    let input = ResumeInput {
        project_id: "p".into(),
        name: "P".into(),
        as_of: "2026-12-01T00:00:00Z".into(),
        stale_after_days: 30,
        dormant_after_days: 30,
        sources: Default::default(),
        last_push: None,
        observations: obs,
    };
    let r = resume(&input).unwrap();
    let FieldState::Known { items } = &r.fields[&Field::Decisions] else {
        panic!("decisions are known")
    };
    let of = |s: Standing| items.iter().find(|i| i.standing == s).unwrap();
    assert_eq!(
        items.len(),
        3,
        "current, historical and uncertain stay apart"
    );
    assert_eq!(of(Standing::Current).sources.len(), 1);
    assert!(of(Standing::Current).sources[0]
        .locator
        .starts_with("mem/m-active"));
    assert_eq!(of(Standing::Historical).sources.len(), 3);
    assert_eq!(of(Standing::Uncertain).sources.len(), 2);
    assert_eq!(r.dormancy, Dormancy::Unknown);
}

#[test]
fn historical_evidence_alone_is_never_a_current_decision_and_cites_its_revision() {
    use portfolio_domain::continuity::{resume, Field, FieldState, ResumeInput, Standing};
    let h = hit(
        "m1",
        "Decision: Use SQLite",
        "decision",
        Writer::Human,
        MemoryState::Superseded,
    );
    let rev = h.citation.revision.clone().unwrap();
    let obs =
        portfolio_app::continuity::from_candidates(&extract(&[], &[h], &[], &Grant::default()));
    assert_eq!(
        obs[0].source.locator,
        format!("mem/m1@{}", rev.replace(':', "%3A"))
    );
    let input = ResumeInput {
        project_id: "p".into(),
        name: "P".into(),
        as_of: "2026-12-01T00:00:00Z".into(),
        stale_after_days: 30,
        dormant_after_days: 30,
        sources: Default::default(),
        last_push: None,
        observations: obs,
    };
    let r = resume(&input).unwrap();
    let FieldState::Known { items } = &r.fields[&Field::Decisions] else {
        panic!("known")
    };
    assert!(items.iter().all(|i| i.standing == Standing::Historical));
}

#[test]
fn identical_memory_ids_from_different_scopes_stay_separate_sources() {
    use portfolio_domain::continuity::{resume, Field, FieldState, ResumeInput};
    let a = hit(
        "m1",
        "Decision: Use SQLite",
        "decision",
        Writer::Human,
        MemoryState::Active,
    );
    let mut b = hit(
        "m1",
        "Decision: Use SQLite",
        "decision",
        Writer::Human,
        MemoryState::Active,
    );
    b.citation.scope.id = "other-store".into();
    let obs =
        portfolio_app::continuity::from_candidates(&extract(&[], &[a, b], &[], &Grant::default()));
    let input = ResumeInput {
        project_id: "p".into(),
        name: "P".into(),
        as_of: "2026-12-01T00:00:00Z".into(),
        stale_after_days: 30,
        dormant_after_days: 30,
        sources: Default::default(),
        last_push: None,
        observations: obs,
    };
    let r = resume(&input).unwrap();
    let FieldState::Known { items } = &r.fields[&Field::Decisions] else {
        panic!("known")
    };
    assert_eq!(items.len(), 1);
    let loc: Vec<_> = items[0]
        .sources
        .iter()
        .map(|c| c.locator.as_str())
        .collect();
    assert_eq!(items[0].sources.len(), 2, "{loc:?}");
}

#[test]
fn citation_locators_do_not_collide_for_opaque_ids_with_separators() {
    let mk = |scope: &str, id: &str| {
        let mut h = hit(
            id,
            "Decision: Use SQLite",
            "decision",
            Writer::Human,
            MemoryState::Active,
        );
        h.citation.scope.id = scope.into();
        h
    };
    // `a/b` + `c` and `a` + `b/c` would both read `a/b/c` without escaping.
    let obs = portfolio_app::continuity::from_candidates(&extract(
        &[],
        &[
            mk("a/b", "c"),
            mk("a", "b/c"),
            mk("a@b", "c"),
            mk("a", "b@c"),
        ],
        &[],
        &Grant::default(),
    ));
    let set: std::collections::BTreeSet<_> = obs.iter().map(|o| o.source.locator.clone()).collect();
    assert_eq!(obs.len(), 4);
    assert_eq!(set.len(), 4, "{set:?}");
}

#[test]
fn memory_candidates_carry_the_revision_time_so_old_ones_can_go_stale() {
    let h = hit(
        "m-old",
        "Decision: Use SQLite",
        "decision",
        Writer::Human,
        MemoryState::Active,
    );
    let obs =
        portfolio_app::continuity::from_candidates(&extract(&[], &[h], &[], &Grant::default()));
    assert!(!obs.is_empty());
    assert!(obs.iter().all(|o| o.observed_at.is_some()), "{obs:?}");
}
