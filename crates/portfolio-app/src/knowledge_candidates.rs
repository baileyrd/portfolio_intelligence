//! Candidate initiatives and decisions from imported documents and memories (#1036, M4.4).
//!
//! Deterministic and advisory: no canonical project is created, nothing is merged or classified as
//! final, and repeated or conflicting ideas are surfaced side by side for a human (D1, D9).
use crate::memory_retrieval::Hit;
use portfolio_domain::initiative::{
    cue, normalize, stance_of_writer, Candidate, Flag, Group, Kind, Origin, Stance, ANALYZER,
};
use portfolio_domain::knowledge::{sha256_hex, KnowledgeDocument};
use portfolio_domain::memory::MemoryState;
use std::collections::BTreeMap;

/// Existing registry entities by name, for linking only.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KnownEntity {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Candidates {
    /// Sorted by kind, normalized name, then id.
    pub items: Vec<Candidate>,
    pub groups: Vec<Group>,
}

/// Role segment of a conversation chunk locator (`message:<id>/<role>[@n]`).
fn chunk_stance(locator: &str) -> Stance {
    match locator
        .split('/')
        .nth(1)
        .map(|r| r.split('@').next().unwrap_or(""))
    {
        Some("user") => Stance::UserStatement,
        Some("assistant") => Stance::Proposal,
        _ => Stance::Unattributed,
    }
}

fn candidate(
    kind: Kind,
    name: String,
    quote: &str,
    stance: Stance,
    origin: Origin,
    known: &[KnownEntity],
) -> Candidate {
    let id = sha256_hex(format!("{ANALYZER}\n{origin:?}\n{kind:?}\n{quote}").as_bytes());
    let n = normalize(&name);
    let linked_ids = known
        .iter()
        .filter(|k| normalize(&k.name) == n)
        .map(|k| k.id.clone())
        .collect();
    Candidate {
        id,
        kind,
        name,
        quote: quote.to_string(),
        stance,
        origin,
        linked_ids,
        flags: Vec::new(),
        analyzer: ANALYZER.into(),
    }
}

/// What the current grant lets this run read. Checked on every input before anything is linked,
/// grouped or flagged, so a revoked source leaves neither output nor derived traces (cached
/// documents, memories and registry entities are all subject to it).
pub trait EvidenceGrant {
    fn document(&self, doc: &KnowledgeDocument) -> bool;
    fn memory(&self, hit: &Hit) -> bool;
    fn entity(&self, entity: &KnownEntity) -> bool;
}

/// Extract candidates from the inputs `grant` currently allows. Denied inputs are dropped first.
pub fn extract(
    documents: &[KnowledgeDocument],
    memories: &[Hit],
    known: &[KnownEntity],
    grant: &impl EvidenceGrant,
) -> Candidates {
    let documents: Vec<&KnowledgeDocument> =
        documents.iter().filter(|d| grant.document(d)).collect();
    let memories: Vec<&Hit> = memories.iter().filter(|h| grant.memory(h)).collect();
    let known: Vec<KnownEntity> = known.iter().filter(|k| grant.entity(k)).cloned().collect();
    let known = known.as_slice();
    let mut items: Vec<Candidate> = Vec::new();
    for doc in documents {
        for chunk in &doc.chunks {
            for (n, line) in chunk.text.lines().enumerate() {
                let Some((kind, name)) = cue(line) else {
                    continue;
                };
                let origin = Origin::Knowledge {
                    scope_id: doc.scope.id.clone(),
                    source_id: doc.source_id.clone(),
                    sha256: doc.sha256.clone(),
                    locator: format!("{}#{}", chunk.locator, n + 1),
                };
                items.push(candidate(
                    kind,
                    name,
                    line.trim(),
                    chunk_stance(&chunk.locator),
                    origin,
                    known,
                ));
            }
        }
    }
    for hit in memories {
        let (r, c) = (&hit.record, &hit.citation);
        let Some(text) = r.content.as_deref() else {
            continue;
        };
        let is_decision = r.kind == "decision";
        for line in text.lines() {
            let found = cue(line).or_else(|| {
                is_decision.then(|| (Kind::Decision, line.trim().chars().take(120).collect()))
            });
            let Some((kind, name)) = found.filter(|(_, n): &(Kind, String)| !n.is_empty()) else {
                continue;
            };
            let origin = Origin::Memory {
                scope_id: c.scope.id.clone(),
                memory_id: r.id.clone(),
                revision: c.revision.clone(),
            };
            let mut cand = candidate(
                kind,
                name,
                line.trim(),
                stance_of_writer(r.writer, is_decision),
                origin,
                known,
            );
            match r.state {
                MemoryState::Active => {}
                MemoryState::Conflicting => cand.flags.push(Flag::Conflicting),
                MemoryState::Superseded => cand.flags.push(Flag::Superseded),
                MemoryState::Expired => cand.flags.push(Flag::Expired),
                MemoryState::Dormant => cand.flags.push(Flag::Dormant),
                MemoryState::Unknown => cand.flags.push(Flag::UnknownStatus),
            }
            items.push(cand);
        }
    }
    items.sort_by(|a, b| {
        (a.kind, normalize(&a.name), &a.id).cmp(&(b.kind, normalize(&b.name), &b.id))
    });
    items.dedup_by(|a, b| a.id == b.id);
    let groups = flag_groups(&mut items);
    Candidates { items, groups }
}

fn flag_groups(items: &mut [Candidate]) -> Vec<Group> {
    let mut by: BTreeMap<(Kind, String), Vec<usize>> = BTreeMap::new();
    for (i, c) in items.iter().enumerate() {
        by.entry((c.kind, normalize(&c.name))).or_default().push(i);
    }
    let mut groups = Vec::new();
    for ((kind, name), idx) in by {
        let stances: std::collections::BTreeSet<Stance> =
            idx.iter().map(|&i| items[i].stance).collect();
        let proposals_only = stances
            .iter()
            .all(|s| matches!(s, Stance::Proposal | Stance::Unattributed));
        for &i in &idx {
            let flags = &mut items[i].flags;
            if idx.len() > 1 {
                flags.push(Flag::Repeated);
            }
            if stances.len() > 1 {
                flags.push(Flag::AmbiguousOwnership);
            }
            if proposals_only && matches!(kind, Kind::Idea | Kind::Project | Kind::Requirement) {
                flags.push(Flag::NeverEstablished);
            }
            flags.sort();
            flags.dedup();
        }
        if idx.len() > 1 {
            groups.push(Group {
                kind,
                normalized_name: name,
                candidate_ids: idx.iter().map(|&i| items[i].id.clone()).collect(),
            });
        }
    }
    groups
}
