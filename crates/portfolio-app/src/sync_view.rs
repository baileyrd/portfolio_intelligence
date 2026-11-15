//! Read-only repository view over authorized sync history.
use crate::sync::SyncRecord;
use portfolio_domain::source::SourceReadError;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// Latest observed metadata for one repository, by stable GitHub ID.
#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct RepositoryView {
    pub id: u64,
    pub full_name: String,
    pub private: bool,
    pub archived: bool,
    pub fork: bool,
    pub retrieved_at: String,
    pub response_url: String,
    pub content_sha256: String,
    /// Distinct retained metadata versions for this ID.
    pub versions: usize,
}

/// Newest version per ID (by retrieval time, then content hash), ordered by ID.
/// This is history, not a current inventory: absence and age prove nothing.
pub fn latest_repositories(records: &[SyncRecord]) -> Result<Vec<RepositoryView>, SourceReadError> {
    let mut by_id: BTreeMap<u64, RepositoryView> = BTreeMap::new();
    for record in records {
        let row: Value =
            serde_json::from_str(&record.raw_json).map_err(|_| SourceReadError::Unavailable)?;
        let text = |v: &Value| v.as_str().map(str::to_owned);
        let flag = |name: &str| row[name].as_bool().ok_or(SourceReadError::Unavailable);
        let full_name = text(&row["owner"]["login"])
            .zip(text(&row["name"]))
            .map(|(owner, name)| format!("{owner}/{name}"))
            .ok_or(SourceReadError::Unavailable)?;
        let view = RepositoryView {
            id: record.id,
            full_name,
            private: flag("private")?,
            archived: flag("archived")?,
            fork: flag("fork")?,
            retrieved_at: record.retrieved_at.clone(),
            response_url: record.response_url.clone(),
            content_sha256: record.content_sha256.clone(),
            versions: 1,
        };
        match by_id.get_mut(&record.id) {
            Some(held) => {
                let versions = held.versions + 1;
                let newer = (&view.retrieved_at, &view.content_sha256)
                    > (&held.retrieved_at, &held.content_sha256);
                if newer {
                    *held = view;
                }
                held.versions = versions;
            }
            None => {
                by_id.insert(record.id, view);
            }
        }
    }
    Ok(by_id.into_values().collect())
}
