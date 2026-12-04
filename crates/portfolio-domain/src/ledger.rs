//! Ledger evidence references and integration status (#1035, M4.3).
//!
//! Ledger stays authoritative for evidence. No published read-only contract exists at the pinned
//! assessment (docs/discovery/ASSESSMENT.md), so live integration is `Disabled`; only operator-supplied
//! export fixtures can be read. IDs are opaque and kept exactly as supplied.
use crate::source::SourceScope;
use serde::{Deserialize, Serialize};

/// What must exist before a live adapter may be written. Shown in every disabled status.
pub const PREREQUISITE: &str = "A published, supported read-only Ledger evidence contract (authenticated service or exact/temporal recall); private tables are never read.";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRef {
    /// Ledger's own evidence id, opaque and unchanged.
    pub id: String,
    /// When the evidence says the event occurred; unknown stays `None`.
    pub occurred_at: Option<String>,
    /// When Ledger recorded it; distinct from `occurred_at`.
    pub recorded_at: Option<String>,
    /// SHA-256 of the evidence payload, when Ledger supplied one.
    pub sha256: Option<String>,
    /// Access scope Ledger attached to the evidence (opaque), if any.
    pub access_scope: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LedgerStatus {
    /// No supported contract; nothing is read live.
    Disabled {
        prerequisite: String,
    },
    Unavailable,
    /// The caller's grant or the response scope was refused; not an outage.
    Denied,
    /// The service offers only majors this build does not accept.
    VersionMismatch {
        offered: Vec<u16>,
    },
    Available {
        major: u16,
    },
}

/// Evidence read from an operator-supplied export, never from a live service.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceSet {
    pub scope: SourceScope,
    /// RFC 3339 time the export was produced, as the export states it.
    pub exported_at: Option<String>,
    pub evidence: Vec<EvidenceRef>,
}

pub fn disabled() -> LedgerStatus {
    LedgerStatus::Disabled {
        prerequisite: PREREQUISITE.into(),
    }
}
