//! Local, versioned types for discovery at an external source boundary.
use serde::{Deserialize, Serialize};
use std::num::{NonZeroU16, NonZeroU32};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    #[serde(rename = "github")]
    GitHub,
    MillBoard,
    Converge,
    Ledger,
    RemindMe,
    ConversationExport,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourceScope {
    pub source: SourceKind,
    /// Opaque local identifier for a configured, authorized collection.
    pub id: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceCapability {
    ListReferences,
    CursorPagination,
    RevisionIdentifiers,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourceVersion {
    pub major: NonZeroU16,
    pub capabilities: Vec<SourceCapability>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourceCapabilities {
    pub scope: SourceScope,
    pub versions: Vec<SourceVersion>,
}

impl SourceCapabilities {
    /// Choose the highest mutually supported major with the required capabilities.
    pub fn negotiate(
        &self,
        scope: &SourceScope,
        accepted: &[NonZeroU16],
        required: &[SourceCapability],
    ) -> Result<SourceContract, SourceReadError> {
        if &self.scope != scope {
            return Err(SourceReadError::Unauthorized);
        }
        let mut compatible = self
            .versions
            .iter()
            .filter(|version| accepted.contains(&version.major))
            .peekable();
        if compatible.peek().is_none() {
            return Err(SourceReadError::UnsupportedVersion);
        }
        let major = compatible
            .filter(|version| {
                required
                    .iter()
                    .all(|cap| version.capabilities.contains(cap))
            })
            .map(|version| version.major)
            .max()
            .ok_or(SourceReadError::UnsupportedCapability)?;
        Ok(SourceContract {
            scope: scope.clone(),
            major,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourceContract {
    pub scope: SourceScope,
    pub major: NonZeroU16,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourceReadRequest {
    pub contract: SourceContract,
    pub limit: NonZeroU32,
    pub cursor: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourcePage {
    pub contract: SourceContract,
    pub retrieved_at: String,
    pub freshness: SourceFreshness,
    pub records: Vec<SourceRecordRef>,
    pub missing: Vec<SourceMissingness>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRecordRef {
    pub id: String,
    pub revision: Option<String>,
    pub locator: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceFreshness {
    Fresh { observed_at: String },
    Stale { observed_at: String },
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceMissingness {
    Unavailable,
    Unauthorized,
    Unsupported,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceReadError {
    Unavailable,
    Unauthorized,
    UnsupportedSource,
    UnsupportedVersion,
    UnsupportedCapability,
    InvalidCursor,
}
