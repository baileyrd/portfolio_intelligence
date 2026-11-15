//! Access-filtered advisory overlap candidates (#1038 MVP subset, D49).
use portfolio_domain::content::Candidate;
use portfolio_domain::overlap::{compare, Overlaps};

/// Current-grant and freshness checks for candidate evidence, applied on every call (D43).
pub trait CandidatePolicy {
    /// False when the caller's effective grant no longer covers this candidate's source.
    fn can_read(&self, candidate: &Candidate) -> bool;
    /// True when the candidate's evidence is older than policy allows.
    fn is_stale(&self, candidate: &Candidate) -> bool;
}

/// Drop everything the current grant does not allow *before* matching, so hidden candidates leave no
/// ids, counts, ranks or citations in the output, then compare what remains.
pub fn overlap_candidates(
    candidates: &[Candidate],
    policy: &impl CandidatePolicy,
    max: usize,
) -> Overlaps {
    let visible: Vec<Candidate> = candidates
        .iter()
        .filter(|c| policy.can_read(c))
        .cloned()
        .collect();
    compare(&visible, &|c| policy.is_stale(c), max)
}
