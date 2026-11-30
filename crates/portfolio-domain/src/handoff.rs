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

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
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

pub const AUTHORIZATION: &str =
    "Not authorized. Only the owner can approve, and only in the owning system; nothing is applied from this document.";

/// Why no proposal was made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
    let bytes = serde_json::to_vec(&p).unwrap_or_default();
    p.id = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(p)
}
