//! Authorization handoff for a proposed decision (#1041, contract `portfolio-handoff-v1`).
//!
//! A proposal is a document for the owning system and its owner to read. It has no approved,
//! applied or executed state: nothing here can carry one, so no code path can apply a decision
//! (D1, D10). The owner records any decision in the owning system; it comes back as an
//! [`OwnerDecision`](crate::dossier::OwnerDecision), never through this type.
use crate::dossier::{Action, Cite, Dossier};
use crate::recommendation::{Recommendation, Status};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const CONTRACT: &str = "portfolio-handoff-v1";
pub const SCHEMA_VERSION: u32 = 1;

/// Deserializing re-derives `id` from the content and rejects a mismatch, so an edited proposal
/// cannot keep the identifier an owner decision is meant to answer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "Unchecked")]
pub struct Proposal {
    pub contract: String,
    pub schema_version: u32,
    /// SHA-256 of the proposal's content, so a decision can name exactly what it answered.
    pub id: String,
    pub owner_system: String,
    pub a: String,
    pub b: String,
    pub proposed_action: Action,
    pub rationale: String,
    pub potential_loss: Vec<String>,
    pub remaining_validation: Vec<String>,
    pub evidence: Vec<Cite>,
    pub analyzers: Vec<String>,
    /// Always the same sentence: this document authorizes nothing.
    pub authorization: String,
}

/// Wire form: the same fields, checked into a [`Proposal`] only if the id matches the content.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unchecked {
    #[serde(deserialize_with = "contract_only")]
    contract: String,
    #[serde(deserialize_with = "version_only")]
    schema_version: u32,
    id: String,
    owner_system: String,
    a: String,
    b: String,
    proposed_action: Action,
    rationale: String,
    potential_loss: Vec<String>,
    remaining_validation: Vec<String>,
    evidence: Vec<Cite>,
    analyzers: Vec<String>,
    #[serde(deserialize_with = "authorization_only")]
    authorization: String,
}

impl TryFrom<Unchecked> for Proposal {
    type Error = String;
    fn try_from(u: Unchecked) -> Result<Self, String> {
        let p = Proposal {
            contract: u.contract,
            schema_version: u.schema_version,
            id: u.id,
            owner_system: u.owner_system,
            a: u.a,
            b: u.b,
            proposed_action: u.proposed_action,
            rationale: u.rationale,
            potential_loss: u.potential_loss,
            remaining_validation: u.remaining_validation,
            evidence: u.evidence,
            analyzers: u.analyzers,
            authorization: u.authorization,
        };
        if p.id == content_id(&p) {
            Ok(p)
        } else {
            Err("id does not match the proposal content".into())
        }
    }
}

/// SHA-256 over the proposal serialized with an empty `id`.
fn content_id(p: &Proposal) -> String {
    let blank = Proposal {
        id: String::new(),
        ..p.clone()
    };
    let bytes = serde_json::to_vec(&blank).unwrap_or_default();
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub const AUTHORIZATION: &str =
    "Not authorized. Only the owner can approve, and only in the owning system; nothing is applied from this document.";

/// Accept only `expected`: unknown contracts, versions and any non-"Not authorized" text fail closed.
fn exactly<'de, D, T>(d: D, expected: T, what: &str) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + PartialEq + std::fmt::Debug,
{
    let v = T::deserialize(d)?;
    if v == expected {
        Ok(v)
    } else {
        Err(serde::de::Error::custom(format!(
            "unsupported {what}: {v:?}"
        )))
    }
}
fn contract_only<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    exactly(d, CONTRACT.to_string(), "contract")
}
fn version_only<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    exactly(d, SCHEMA_VERSION, "schema_version")
}
fn authorization_only<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    exactly(d, AUTHORIZATION.to_string(), "authorization")
}

/// Why no proposal was made.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    ConflictingDecisions,
    InsufficientEvidence,
    /// The owner already decided; there is nothing to propose.
    AlreadyDecided,
}

pub fn propose(d: &Dossier, r: &Recommendation, owner_system: &str) -> Result<Proposal, Refusal> {
    match (r.status, r.action) {
        (Status::ConflictingDecisions, _) => return Err(Refusal::ConflictingDecisions),
        (Status::InsufficientEvidence, _) => return Err(Refusal::InsufficientEvidence),
        (_, None) => return Err(Refusal::InsufficientEvidence),
        _ if !r.decisions.is_empty() => return Err(Refusal::AlreadyDecided),
        (_, Some(_)) => {}
    }
    let action = r.action.ok_or(Refusal::InsufficientEvidence)?;
    let mut p = Proposal {
        contract: CONTRACT.into(),
        schema_version: SCHEMA_VERSION,
        id: String::new(),
        owner_system: owner_system.into(),
        a: d.overlap.a.contract.clone(),
        b: d.overlap.b.contract.clone(),
        proposed_action: action,
        rationale: r.rationale.clone(),
        potential_loss: r.potential_loss.clone(),
        remaining_validation: r.remaining_validation.clone(),
        evidence: d.findings.iter().flat_map(|f| f.cites.clone()).collect(),
        analyzers: vec![
            crate::overlap::ANALYZER.into(),
            crate::dossier::ANALYZER.into(),
            r.analyzer.clone(),
        ],
        authorization: AUTHORIZATION.into(),
    };
    p.evidence.sort_by(|x, y| {
        (&x.repository_id, &x.path, x.line).cmp(&(&y.repository_id, &y.path, y.line))
    });
    p.evidence.dedup();
    p.id = content_id(&p);
    Ok(p)
}

/// Evidence that a pair was examined and no proposal made (#1041 "rejected candidates persist as
/// evidence"). Like [`Proposal`] it has no approved state; the digest names the dossier it came from.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RefusalRecord {
    pub a: String,
    pub b: String,
    pub reason: Refusal,
    /// SHA-256 of the serialized dossier the refusal was derived from.
    pub dossier_sha256: String,
}

/// Why no proposal for this dossier, kept as a record.
pub fn refuse(d: &Dossier, reason: Refusal) -> RefusalRecord {
    let bytes = serde_json::to_vec(d).unwrap_or_default();
    RefusalRecord {
        a: d.overlap.a.contract.clone(),
        b: d.overlap.b.contract.clone(),
        reason,
        dossier_sha256: Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    }
}

/// One stored outcome of examining a pair. Serialization only: stores read each kind explicitly.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "record", rename_all = "snake_case")]
pub enum Record {
    Proposal(Proposal),
    Refusal(RefusalRecord),
}
