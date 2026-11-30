//! Access-filtered advisory overlap candidates (#1038 MVP subset, D49).
use portfolio_domain::content::Candidate;
use portfolio_domain::overlap::{compare, Overlaps, RepoFacts};

/// Current-grant and freshness checks for candidate evidence, applied on every call (D43).
pub trait CandidatePolicy {
    /// False when the caller's effective grant no longer covers this candidate's source.
    fn can_read(&self, candidate: &Candidate) -> bool;
    /// True when the candidate's evidence is older than policy allows.
    fn is_stale(&self, candidate: &Candidate) -> bool;
    /// False when the current grant no longer covers this repository's dependency/structure facts.
    fn can_read_facts(&self, facts: &RepoFacts) -> bool;
}

/// Drop everything the current grant does not allow *before* matching, so hidden candidates leave no
/// ids, counts, ranks or citations in the output, then compare what remains.
pub fn overlap_candidates(
    candidates: &[Candidate],
    facts: &[RepoFacts],
    policy: &impl CandidatePolicy,
    max: usize,
) -> Overlaps {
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
    compare(&visible, &facts, &|c| policy.is_stale(c), max)
}
