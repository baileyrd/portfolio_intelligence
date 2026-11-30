//! Access-filtered advisory recommendation for one selected candidate pair (#1040).
use crate::dossier::{dossier_for, DossierPolicy};
use portfolio_domain::content::Candidate;
use portfolio_domain::dossier::OwnerDecision;
use portfolio_domain::overlap::RepoFacts;
use portfolio_domain::recommendation::{recommend, Recommendation};

/// Recommendation for the pair naming these two contracts. Access is applied before anything is
/// derived (D43); a hidden, unknown or unmatched pair all return `None` (C4). Performs no action.
pub fn recommendation_for(
    candidates: &[Candidate],
    facts: &[RepoFacts],
    decisions: &[OwnerDecision],
    policy: &impl DossierPolicy,
    contracts: (&str, &str),
) -> Option<Recommendation> {
    dossier_for(candidates, facts, decisions, policy, contracts).map(|d| recommend(&d))
}
