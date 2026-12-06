//! Read an operator-supplied Ledger evidence export (#1035, M4.3). Fixture path only: this format is
//! local to Portfolio Intelligence, not a Ledger contract, and implies no live access.
use portfolio_domain::ledger::{EvidenceRef, EvidenceSet};
use portfolio_domain::source::{SourceKind, SourceScope};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportError {
    Malformed,
    WrongScope,
    DuplicateId,
    EmptyId,
    BadDigest,
    /// `parse_export_v1`: the `contract` field names a version this build does not read.
    UnsupportedVersion,
}

/// Contract id of the versioned export (`contracts/v1/LEDGER-EVIDENCE.md`).
pub const CONTRACT_V1: &str = "ledger-evidence-export-v1";

/// Parse and validate the unversioned fixture export. `expected` must be a `ledger` scope and match
/// the export's scope exactly.
pub fn parse_export(bytes: &[u8], expected: &SourceScope) -> Result<EvidenceSet, ExportError> {
    let set: EvidenceSet = serde_json::from_slice(bytes).map_err(|_| ExportError::Malformed)?;
    validate(set, expected)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportV1 {
    #[serde(rename = "contract")]
    _contract: String,
    scope: SourceScope,
    exported_at: Option<String>,
    evidence: Vec<EvidenceRef>,
}

/// Parse a versioned export: `contract` must be exactly [`CONTRACT_V1`]; any other value is
/// `UnsupportedVersion` and nothing is read further. Same validation as [`parse_export`].
pub fn parse_export_v1(bytes: &[u8], expected: &SourceScope) -> Result<EvidenceSet, ExportError> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| ExportError::Malformed)?;
    if value.get("contract").and_then(Value::as_str) != Some(CONTRACT_V1) {
        return Err(match value.get("contract") {
            Some(Value::String(_)) => ExportError::UnsupportedVersion,
            _ => ExportError::Malformed,
        });
    }
    // Nullable is not optional: serde reads a missing `Option` as `None`, so presence is checked here.
    let all_present = has_keys(&value, &["scope", "exported_at", "evidence"])
        && value["evidence"].as_array().is_some_and(|items| {
            items.iter().all(|e| {
                has_keys(
                    e,
                    &["id", "occurred_at", "recorded_at", "sha256", "access_scope"],
                )
            })
        });
    if !all_present {
        return Err(ExportError::Malformed);
    }
    let export: ExportV1 = serde_json::from_value(value).map_err(|_| ExportError::Malformed)?;
    validate(
        EvidenceSet {
            scope: export.scope,
            exported_at: export.exported_at,
            evidence: export.evidence,
        },
        expected,
    )
}

fn has_keys(v: &Value, keys: &[&str]) -> bool {
    keys.iter().all(|k| v.get(k).is_some())
}

fn validate(set: EvidenceSet, expected: &SourceScope) -> Result<EvidenceSet, ExportError> {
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
