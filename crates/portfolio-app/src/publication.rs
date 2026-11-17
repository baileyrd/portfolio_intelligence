//! Pure mapping from sync history and extracted candidates to a stable-ID registry envelope
//! (#1046 MVP subset, D50). No store, network or CLI: the result is input for a later reviewed
//! publish step. Sync history is not current inventory, so absence here proves nothing.
use crate::sync::SyncRecord;
use crate::sync_view::latest_repositories;
use portfolio_domain::content::{Candidate, Gap, GapKind};
use portfolio_domain::registry::*;
use portfolio_domain::source::{SourceKind, SourceMissingness};
use portfolio_domain::taxonomy::{capability_id, implementation_id, stable_id};
use portfolio_domain::{Result, Status};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const ANALYZER: &str = "publication-mapper/1";

/// Registry entity ID for a GitHub repository ID. Stable across renames and transfers.
pub fn repository_entity_id(github_id: u64) -> String {
    format!("repo-gh-{github_id}")
}

/// Everything the mapper reads. All of it is untrusted evidence.
pub struct Input<'a> {
    pub registry_id: &'a str,
    /// Opaque configured scope of the sync (not a credential).
    pub scope_id: &'a str,
    pub records: &'a [SyncRecord],
    /// False when the last sync stopped early; then no inventory completeness is claimed.
    pub sync_complete: bool,
    pub candidates: &'a [Candidate],
    pub gaps: &'a [(String, Gap)],
    /// When the content was read.
    pub retrieved_at: &'a str,
    /// Local recording time. Must be later than everything already in `previous`.
    pub recorded_at: &'a str,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Publication {
    pub envelope: Envelope,
    /// Candidates whose repository is not in the sync history. Never guessed or attached.
    pub unmapped: Vec<String>,
    /// False when `previous` already held everything: the same envelope is returned.
    pub changed: bool,
}

/// Map inputs onto `previous` (or an empty registry). Records are only ever added, ordering is
/// deterministic (candidates, entities, evidence, claims and missing records are canonicalized),
/// observation identity includes the exact commit, a capability label is the smallest label among
/// the batch's candidates unless the capability already exists (then the recorded label stays;
/// every differing description remains in its own evidence record), and replaying the same inputs returns `previous` unchanged.
pub fn map(previous: Option<&Envelope>, input: &Input) -> Result<Publication> {
    let mut env = previous.cloned().unwrap_or_else(|| Envelope {
        contract: CONTRACT.into(),
        illustrative: false,
        registry_id: input.registry_id.into(),
        entities: vec![],
        evidence: vec![],
        claims: vec![],
        decisions: vec![],
        conflicts: vec![],
        missing: vec![],
    });
    if env.registry_id != input.registry_id {
        return Err("registry identity mismatch".into());
    }
    let before = (
        env.entities.len(),
        env.evidence.len(),
        env.claims.len(),
        env.missing.len(),
    );
    let relabelled = add_repositories(&mut env, input)?;
    let repos: BTreeSet<String> = env
        .entities
        .iter()
        .filter(|e| e.kind == EntityKind::Repository)
        .map(|e| e.id.clone())
        .collect();
    let mut unmapped = BTreeSet::new();
    // Total order: a capability label (first one recorded wins) never depends on arrival order.
    let mut candidates: Vec<&Candidate> = input.candidates.iter().collect();
    candidates.sort_by_cached_key(|c| {
        let e = &c.evidence;
        (
            c.label.clone(),
            c.repository_id.clone(),
            c.contract.clone(),
            c.name.clone(),
            e.path.clone(),
            e.commit.clone(),
            e.blob_id.clone(),
            e.line,
            e.sha256.clone(),
        )
    });
    for c in candidates {
        if repos.contains(&c.repository_id) {
            add_candidate(&mut env, input, c)?;
        } else {
            unmapped.insert(c.repository_id.clone());
        }
    }
    for (repo, gap) in input.gaps {
        if repos.contains(repo) {
            add_missing(
                &mut env,
                repo,
                &format!("docs:{}:{:?}", gap.path, gap.kind),
                gap_reason(gap.kind),
            );
        } else {
            unmapped.insert(repo.clone());
        }
    }
    if !input.sync_complete {
        add_missing(
            &mut env,
            "",
            "repository_inventory",
            SourceMissingness::Unknown,
        );
    }
    let after = (
        env.entities.len(),
        env.evidence.len(),
        env.claims.len(),
        env.missing.len(),
    );
    let changed = before != after || relabelled;
    env.entities.sort_by(|a, b| a.id.cmp(&b.id));
    env.evidence.sort_by(|a, b| a.id.cmp(&b.id));
    env.claims.sort_by(|a, b| a.id.cmp(&b.id));
    env.missing
        .sort_by(|a, b| (&a.subject, &a.dimension).cmp(&(&b.subject, &b.dimension)));
    env.validate()?;
    match (changed, previous) {
        (false, Some(p)) => Ok(Publication {
            envelope: p.clone(),
            unmapped: unmapped.into_iter().collect(),
            changed,
        }),
        _ => {
            if let Some(p) = previous {
                p.validate_successor(&env)?;
            }
            Ok(Publication {
                envelope: env,
                unmapped: unmapped.into_iter().collect(),
                changed,
            })
        }
    }
}

/// Add repository entities and one evidence record per retained sync version. A record whose
/// bytes do not match its recorded hash is rejected before anything is published.
fn add_repositories(env: &mut Envelope, input: &Input) -> Result<bool> {
    let mut relabelled = false;
    for r in latest_repositories(input.records).map_err(|_| "unreadable sync record")? {
        let id = repository_entity_id(r.id);
        match env.entities.iter_mut().find(|e| e.id == id) {
            Some(e) if e.label != r.full_name => {
                e.label = r.full_name;
                relabelled = true;
            }
            Some(_) => {}
            None => env.entities.push(Entity {
                id,
                kind: EntityKind::Repository,
                label: r.full_name,
            }),
        }
    }
    for rec in input.records {
        // `content_sha256` is the analysis identity: the hash of the row's canonical serialization
        // (what the sync adapter computes), while `raw_json` keeps the exact wire bytes.
        let canonical =
            serde_json::to_vec(&serde_json::from_str::<serde_json::Value>(&rec.raw_json)?)?;
        if format!("{:x}", Sha256::digest(&canonical)) != rec.content_sha256 {
            return Err("sync record bytes do not match their content hash".into());
        }
        let id = stable_id(
            "ev",
            &[
                input.registry_id,
                "sync",
                &rec.id.to_string(),
                &rec.content_sha256,
                &rec.retrieved_at,
            ],
        )?;
        push_evidence(
            env,
            Evidence {
                id,
                source: sync_source(input.scope_id, rec),
                retrieved_at: rec.retrieved_at.clone(),
                recorded_at: input.recorded_at.into(),
                source_time: None,
                raw_content: rec.raw_json.clone(),
                // Evidence digests cover the exact retained bytes.
                sha256: sha(&rec.raw_json),
            },
        );
    }
    Ok(relabelled)
}

/// The source reference a synced repository record is published under.
pub fn sync_source(scope_id: &str, rec: &SyncRecord) -> SourceRef {
    SourceRef {
        source: SourceKind::GitHub,
        scope_id: scope_id.into(),
        record_id: rec.id.to_string(),
        revision: None,
        locator: Some(rec.response_url.clone()),
    }
}

/// The source reference a document candidate's evidence is published under.
pub fn candidate_source(scope_id: &str, c: &Candidate) -> SourceRef {
    SourceRef {
        source: SourceKind::GitHub,
        scope_id: scope_id.into(),
        record_id: format!(
            "{}@{}#{}",
            c.evidence.path, c.evidence.blob_id, c.evidence.sha256
        ),
        revision: Some(c.evidence.commit.clone()),
        locator: Some(format!("{}#L{}", c.evidence.path, c.evidence.line)),
    }
}

fn add_candidate(env: &mut Envelope, input: &Input, c: &Candidate) -> Result<()> {
    let reg = input.registry_id;
    let cap = capability_id(reg, &c.contract)?;
    let locator = format!("{}#{}", c.evidence.path, c.name);
    let imp = implementation_id(reg, &c.repository_id, &locator)?;
    let ev_id = stable_id(
        "ev",
        &[
            reg,
            "doc",
            &c.repository_id,
            &c.evidence.path,
            &c.evidence.commit,
            &c.evidence.blob_id,
            &c.evidence.line.to_string(),
            &c.evidence.sha256,
        ],
    )?;
    push_entity(env, &cap, EntityKind::Capability, &c.label);
    push_entity(env, &imp, EntityKind::Implementation, &c.name);
    push_evidence(
        env,
        Evidence {
            id: ev_id.clone(),
            source: candidate_source(input.scope_id, c),
            retrieved_at: input.retrieved_at.into(),
            recorded_at: input.recorded_at.into(),
            source_time: None,
            raw_content: c.evidence.text.clone(),
            sha256: sha(&c.evidence.text),
        },
    );
    // The document's presence in the repository is observed; what it claims is inferred from that.
    let located = claim(
        env,
        input,
        &imp,
        Predicate::LocatedIn,
        &c.repository_id,
        c.status,
        Basis::Observed,
        &ev_id,
        vec![],
    )?;
    claim(
        env,
        input,
        &imp,
        Predicate::Provides,
        &cap,
        c.status,
        Basis::Inferred,
        &ev_id,
        vec![located],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn claim(
    env: &mut Envelope,
    input: &Input,
    subject: &str,
    predicate: Predicate,
    target: &str,
    status: Status,
    basis: Basis,
    evidence: &str,
    derived_from: Vec<String>,
) -> Result<String> {
    let id = stable_id(
        "clm",
        &[
            input.registry_id,
            subject,
            &format!("{predicate:?}"),
            target,
            &format!("{status:?}"),
            evidence,
        ],
    )?;
    if !env.claims.iter().any(|c| c.id == id) {
        env.claims.push(Claim {
            id: id.clone(),
            subject: subject.into(),
            predicate,
            value: Value::Entity(EntityValue {
                entity_id: target.into(),
            }),
            basis,
            content_status: status,
            evidence_ids: vec![evidence.into()],
            derived_from,
            analyzer: ANALYZER.into(),
            decision_id: None,
            valid_from: None,
            valid_until: None,
            recorded_at: input.recorded_at.into(),
            supersedes: vec![],
        });
    }
    Ok(id)
}

fn push_entity(env: &mut Envelope, id: &str, kind: EntityKind, label: &str) {
    if !env.entities.iter().any(|e| e.id == id) {
        env.entities.push(Entity {
            id: id.into(),
            kind,
            label: label.into(),
        });
    }
}

fn push_evidence(env: &mut Envelope, e: Evidence) {
    if !env.evidence.iter().any(|x| x.id == e.id) {
        env.evidence.push(e);
    }
}

fn add_missing(env: &mut Envelope, subject: &str, dimension: &str, reason: SourceMissingness) {
    let subject = (!subject.is_empty()).then(|| subject.to_string());
    if !env
        .missing
        .iter()
        .any(|m| m.subject == subject && m.dimension == dimension)
    {
        env.missing.push(Missing {
            subject,
            dimension: dimension.into(),
            reason,
        });
    }
}

fn gap_reason(kind: GapKind) -> SourceMissingness {
    match kind {
        GapKind::Denied => SourceMissingness::Unauthorized,
        GapKind::Unavailable => SourceMissingness::Unavailable,
        GapKind::Unsupported => SourceMissingness::Unsupported,
        _ => SourceMissingness::Unknown,
    }
}

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
