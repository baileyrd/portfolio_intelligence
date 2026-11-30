//! Retained-history conflicts (Codex review of #58): a conflict superseded by a verified
//! resolution must not be offered again as `resolve_conflict`. The registry keeps the original
//! record as `Unresolved` + `Superseded` (see `late_discovery_conflict_resolution_...`), so the
//! predicate `recommend_next_action` uses is tested directly: the v1 decision fixture's conflicts
//! are about capabilities, which no project owns, so it cannot drive the query end to end.
use portfolio_app::agent_query::is_open;
use portfolio_app::registry::{ConflictState, Selection};

#[test]
fn only_an_unresolved_unsuperseded_conflict_is_open() {
    assert!(is_open(ConflictState::Unresolved, Selection::Candidate));
    assert!(is_open(
        ConflictState::Unresolved,
        Selection::PossiblySuperseded
    ));
    assert!(!is_open(ConflictState::Unresolved, Selection::Superseded));
    for s in [
        ConflictState::Resolved,
        ConflictState::Uncertain,
        ConflictState::Outside,
    ] {
        assert!(!is_open(s, Selection::Candidate));
    }
}
