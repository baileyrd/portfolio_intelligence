//! Capability and implementation taxonomy over the v2 registry model (#1028 / B1).
//!
//! Identity comes from an explicit contract identifier and an in-repository location, never from a
//! display label. The index lists what is claimed; it never infers equivalence, canonical choice
//! or approval. Equal contract identifiers are an analyzer assertion backed by claim evidence.
//!
//! Identity inputs are checked for length and Cc control characters only. Cf format characters
//! (bidi overrides, zero-width spaces) are accepted and nothing is normalized (D46), so two ids
//! that look alike on screen can have different identities. Revisit when the contract is versioned.
//! The index takes `(entities, claims)` rather than an `Envelope`, so callers pass a filtered view.
use crate::registry::{Basis, Claim, Entity, EntityKind, Predicate};
use crate::{Result, Status};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const MAX_INPUT: usize = 512;

/// Stable capability identity for `contract` within `registry_id`. The label is not an input.
pub fn capability_id(registry_id: &str, contract: &str) -> Result<String> {
    stable_id("cap", &[registry_id, contract])
}

/// Stable implementation identity for `locator` (path or symbol) in `repository_id`.
pub fn implementation_id(registry_id: &str, repository_id: &str, locator: &str) -> Result<String> {
    stable_id("impl", &[registry_id, repository_id, locator])
}

/// Deterministic, length-prefixed, domain-separated ID from bounded non-empty parts.
pub fn stable_id(tag: &str, parts: &[&str]) -> Result<String> {
    // Inputs are hostile evidence: bounded, no control characters, never trimmed or case-folded.
    if parts
        .iter()
        .any(|p| p.is_empty() || p.len() > MAX_INPUT || p.chars().any(char::is_control))
    {
        return Err("identity input must be 1..=512 bytes without control characters".into());
    }
    let mut h = Sha256::new();
    h.update(tag.as_bytes());
    for p in parts {
        h.update((p.len() as u64).to_be_bytes());
        h.update(p.as_bytes());
    }
    Ok(format!("{tag}-{:.32x}", h.finalize()))
}

/// One claim that an implementation provides a capability, as seen by the caller's claim set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provision<'a> {
    pub implementation: &'a Entity,
    /// Repositories from `located_in` claims with the same content status as the provision.
    pub repositories: Vec<&'a str>,
    pub basis: Basis,
    pub status: Status,
    pub claim_id: &'a str,
    pub evidence_ids: &'a [String],
}

/// A capability and every provision claimed for it. No provisions means none is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapabilityEntry<'a> {
    pub capability: &'a Entity,
    pub provisions: Vec<Provision<'a>>,
}

/// Group `provides` claims by capability. Callers pass the entities and claims they may see
/// (for example a filtered registry view), so hidden evidence yields no entry or provision.
pub fn index<'a>(
    entities: impl IntoIterator<Item = &'a Entity>,
    claims: impl IntoIterator<Item = &'a Claim>,
) -> Vec<CapabilityEntry<'a>> {
    let by_id: BTreeMap<&str, &Entity> = entities.into_iter().map(|e| (e.id.as_str(), e)).collect();
    let mut out: BTreeMap<&str, CapabilityEntry<'a>> = by_id
        .values()
        .filter(|e| e.kind == EntityKind::Capability)
        .map(|e| {
            (
                e.id.as_str(),
                CapabilityEntry {
                    capability: e,
                    provisions: Vec::new(),
                },
            )
        })
        .collect();
    let claims: Vec<&Claim> = claims.into_iter().collect();
    // One pass: subject -> (content status, visible repository id) from `located_in` claims.
    let mut located: BTreeMap<&str, Vec<(Status, &str)>> = BTreeMap::new();
    for c in claims
        .iter()
        .filter(|c| c.predicate == Predicate::LocatedIn)
    {
        let Some(repo) = c.value.entity().filter(|id| {
            by_id
                .get(id)
                .is_some_and(|e| e.kind == EntityKind::Repository)
        }) else {
            continue;
        };
        located
            .entry(c.subject.as_str())
            .or_default()
            .push((c.content_status, repo));
    }
    for c in claims.iter().filter(|c| c.predicate == Predicate::Provides) {
        let (Some(target), Some(implementation)) = (
            c.value.entity().and_then(|id| out.get_mut(id)),
            by_id
                .get(c.subject.as_str())
                .filter(|e| e.kind == EntityKind::Implementation),
        ) else {
            continue;
        };
        let mut repositories: Vec<&str> = located
            .get(c.subject.as_str())
            .into_iter()
            .flatten()
            .filter(|(status, _)| *status == c.content_status)
            .map(|&(_, repo)| repo)
            .collect();
        repositories.sort_unstable();
        repositories.dedup();
        target.provisions.push(Provision {
            implementation,
            repositories,
            basis: c.basis,
            status: c.content_status,
            claim_id: &c.id,
            evidence_ids: &c.evidence_ids,
        });
    }
    let mut entries: Vec<_> = out.into_values().collect();
    for e in &mut entries {
        e.provisions.sort_by(|a, b| {
            (&a.implementation.id, a.claim_id).cmp(&(&b.implementation.id, b.claim_id))
        });
    }
    entries
}
