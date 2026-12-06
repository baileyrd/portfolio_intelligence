//! Listing of stored Ledger-style evidence refs for the workbench (U6, D43). Refs only: ids, times,
//! digests and the opaque access scope. No payload is ever read. The caller has already decided
//! which scopes the grant allows; this module never widens that.
use portfolio_domain::ledger::EvidenceRef;
use serde::{Deserialize, Serialize};

/// Contract of the listing a reader command saves and the workbench consumes.
pub const CONTRACT: &str = "portfolio-evidence-read-v1";

/// At most this many refs per scope are listed; a scope that has more says so.
pub const MAX_REFS: usize = 500;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeRefs {
    pub scope: String,
    pub refs: Vec<EvidenceRef>,
    /// True when the store holds more refs than are listed here.
    pub truncated: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceListing {
    pub contract: String,
    /// When the listing was read. The refs have their own times, which are never merged with this one.
    pub observed_at: String,
    pub scopes: Vec<ScopeRefs>,
}

/// Cut a scope's refs to the listing bound.
pub fn bound(scope: &str, mut refs: Vec<EvidenceRef>) -> ScopeRefs {
    let truncated = refs.len() > MAX_REFS;
    refs.truncate(MAX_REFS);
    ScopeRefs {
        scope: scope.to_string(),
        refs,
        truncated,
    }
}
