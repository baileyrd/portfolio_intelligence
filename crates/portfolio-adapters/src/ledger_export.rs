//! Read an operator-supplied Ledger evidence export (#1035, M4.3). Fixture path only: this format is
//! local to Portfolio Intelligence, not a Ledger contract, and implies no live access.
use portfolio_domain::ledger::EvidenceSet;
use portfolio_domain::source::{SourceKind, SourceScope};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportError {
    Malformed,
    WrongScope,
    DuplicateId,
    EmptyId,
    BadDigest,
}

/// Parse and validate. `expected` must be a `ledger` scope and match the export's scope exactly.
pub fn parse_export(bytes: &[u8], expected: &SourceScope) -> Result<EvidenceSet, ExportError> {
    let set: EvidenceSet = serde_json::from_slice(bytes).map_err(|_| ExportError::Malformed)?;
    if expected.source != SourceKind::Ledger || set.scope != *expected {
        return Err(ExportError::WrongScope);
    }
    let mut ids = BTreeSet::new();
    for e in &set.evidence {
        if e.id.is_empty() {
            return Err(ExportError::EmptyId);
        }
        if !ids.insert(e.id.as_str()) {
            return Err(ExportError::DuplicateId);
        }
        if e.sha256
            .as_deref()
            .is_some_and(|d| d.len() != 64 || !d.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(ExportError::BadDigest);
        }
    }
    Ok(set)
}
