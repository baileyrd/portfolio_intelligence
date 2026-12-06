//! Access-filtered handoff outcome for one selected candidate pair (#1041).
use crate::dossier::{dossier_for, DossierPolicy};
use portfolio_domain::content::Candidate;
use portfolio_domain::dossier::OwnerDecision;
use portfolio_domain::handoff::{propose, refuse, Record};
use portfolio_domain::overlap::RepoFacts;
use portfolio_domain::recommendation::recommend;

/// A proposal or a refusal record, with the two repositories it rests on so a store can re-check
/// the current grant on read (D43).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outcome {
    pub record: Record,
    pub repositories: [String; 2],
}

/// Outcome for the pair naming these two contracts. Access is applied before anything is derived;
/// a hidden, unknown or unmatched pair all return `None` (C4). Performs no action.
pub fn outcome_for(
    candidates: &[Candidate],
    facts: &[RepoFacts],
    decisions: &[OwnerDecision],
    policy: &impl DossierPolicy,
    contracts: (&str, &str),
    owner_system: &str,
) -> Option<Outcome> {
    let d = dossier_for(candidates, facts, decisions, policy, contracts)?;
    let record = match propose(&d, &recommend(&d), owner_system) {
        Ok(p) => Record::Proposal(p),
        Err(reason) => Record::Refusal(refuse(&d, reason)),
    };
    Some(Outcome {
        record,
        repositories: [
            d.overlap.a.repository_id.clone(),
            d.overlap.b.repository_id.clone(),
        ],
    })
}
