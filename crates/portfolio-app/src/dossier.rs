//! Access-filtered comparison dossier for one selected candidate pair (#1039).
use crate::overlap::CandidatePolicy;
use portfolio_domain::content::Candidate;
use portfolio_domain::dossier::{build, Dossier, OwnerDecision};
use portfolio_domain::overlap::{compare, RepoFacts};

/// Candidate policy plus the current-grant check for recorded owner decisions (D43).
pub trait DossierPolicy: CandidatePolicy {
    /// False when the grant no longer covers the decision (for example it names a hidden repository).
    fn can_read_decision(&self, decision: &OwnerDecision) -> bool;
}

/// Dossier for the candidate pair naming exactly these two contracts, in either order. Everything the
/// current grant does not allow is dropped before matching. A hidden, unknown or unmatched pair all
/// return `None`, so a denied lookup is indistinguishable from a nonexistent one (C4).
pub fn dossier_for(
    candidates: &[Candidate],
    facts: &[RepoFacts],
    decisions: &[OwnerDecision],
    policy: &impl DossierPolicy,
    contracts: (&str, &str),
) -> Option<Dossier> {
    let visible: Vec<Candidate> = candidates
        .iter()
        .filter(|c| policy.can_read(c))
        .cloned()
        .collect();
    let facts: Vec<RepoFacts> = facts
        .iter()
        .filter(|f| policy.can_read_facts(f))
        .cloned()
        .collect();
    let decisions: Vec<OwnerDecision> = decisions
        .iter()
        .filter(|d| policy.can_read_decision(d))
        .cloned()
        .collect();
    let stale = |c: &Candidate| policy.is_stale(c);
    // Match only the two requested contracts, so cost does not grow with the portfolio; the wider
    // visible capabilities are used afterwards, for coverage only.
    let wanted: Vec<Candidate> = visible
        .iter()
        .filter(|c| c.contract == contracts.0 || c.contract == contracts.1)
        .cloned()
        .collect();
    let found = compare(&wanted, &facts, &stale, usize::MAX)
        .items
        .into_iter()
        .find(|o| {
            let (a, b) = (o.a.contract.as_str(), o.b.contract.as_str());
            (a, b) == contracts || (b, a) == contracts
        })?;
    let of = |repo: &str| -> Vec<Candidate> {
        visible
            .iter()
            .filter(|c| c.repository_id == repo)
            .cloned()
            .collect()
    };
    Some(build(
        &found,
        &of(&found.a.repository_id),
        &of(&found.b.repository_id),
        &facts,
        &decisions,
        &stale,
    ))
}
