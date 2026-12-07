//! Append-only history of handoff proposals and refusals in its own SQLite file (D97, shape of
//! D90). Records have no approved state; the owner decides elsewhere. Rows are never updated or
//! deleted by the tool, and a foreign or changed file is refused before any write.
use crate::sqlite_guard::{open_exact, unavailable};
use portfolio_domain::handoff::{Proposal, Record, RefusalRecord};
use portfolio_domain::source::SourceReadError;
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::path::Path;

/// "PIHS". Distinct from the sync, registry and development-history application IDs.
const APPLICATION_ID: i64 = 0x5049_4853;
const VERSION: i64 = 1;
const SCHEMA: &str = "
CREATE TABLE records(id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL CHECK(kind IN ('proposal','refusal')), repositories TEXT NOT NULL, sha256 TEXT NOT NULL UNIQUE, payload TEXT NOT NULL);
";
/// Visible records `list` returns, newest first. Older rows stay until the operator prunes them.
pub const LIST_LIMIT: usize = 100;

type Result<T> = std::result::Result<T, SourceReadError>;

/// Digest over kind, repository scope and payload, so editing the scope is detected like editing
/// the record. Length-prefixed fields keep the encoding unambiguous.
fn sha(kind: &str, repositories: &str, payload: &str) -> String {
    let mut h = Sha256::new();
    for part in [kind, repositories, payload] {
        h.update((part.len() as u64).to_be_bytes());
        h.update(part.as_bytes());
    }
    format!("{:x}", h.finalize())
}

pub struct HandoffSqliteStore {
    connection: Connection,
}

impl HandoffSqliteStore {
    /// Create or open the history; future versions, other application IDs, occupied unversioned
    /// files and a changed schema are refused before anything is written.
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            connection: open_exact(path, APPLICATION_ID, VERSION, SCHEMA)?,
        })
    }

    /// Open an existing, initialized history through a read-only connection. A missing, empty or
    /// foreign file, a future version or a changed schema is refused, and nothing is created, written
    /// or initialized: reading a history must never turn another file into one.
    pub fn open_existing(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(SourceReadError::Unavailable);
        }
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(unavailable)?;
        let version: i64 = c
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(unavailable)?;
        let app: i64 = c
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(unavailable)?;
        if version != VERSION || app != APPLICATION_ID {
            return Err(SourceReadError::Unavailable);
        }
        crate::sqlite_guard::check_schema(&c, SCHEMA)?;
        Ok(Self { connection: c })
    }

    /// Append `record`, remembering the repositories it rests on so reads can re-check the current
    /// grant. `Ok(false)` means the identical record was already stored.
    pub fn append(&mut self, record: &Record, repositories: &[String]) -> Result<bool> {
        if !scope_covers(record, repositories) {
            return Err(SourceReadError::Unavailable);
        }
        let (kind, payload) = match record {
            Record::Proposal(p) => ("proposal", serde_json::to_string(p)),
            Record::Refusal(r) => ("refusal", serde_json::to_string(r)),
        };
        let payload = payload.map_err(unavailable)?;
        let repositories = serde_json::to_string(repositories).map_err(unavailable)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO records(kind,repositories,sha256,payload) VALUES(?1,?2,?3,?4)",
                params![kind, repositories, sha(kind, &repositories, &payload), payload],
            )
            .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(inserted == 1)
    }

    /// Newest records whose every repository `readable` allows (D43), at most `LIST_LIMIT`. Rows the
    /// grant hides are skipped unread, so they leave no trace. A visible row whose digest or
    /// contract check fails aborts the read.
    pub fn list(&self, readable: &dyn Fn(&str) -> bool) -> Result<Vec<Record>> {
        let mut statement = self
            .connection
            .prepare("SELECT kind,repositories,sha256,payload FROM records ORDER BY id DESC")
            .map_err(unavailable)?;
        let mut rows = statement.query([]).map_err(unavailable)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(unavailable)? {
            let repositories: Vec<String> =
                serde_json::from_str(&row.get::<_, String>(1).map_err(unavailable)?)
                    .map_err(unavailable)?;
            // An empty scope would pass `all` vacuously: it is never valid.
            if !repositories.is_empty() && !repositories.iter().all(|r| readable(r)) {
                continue;
            }
            let (kind, raw, digest, payload): (String, String, String, String) = (
                row.get(0).map_err(unavailable)?,
                row.get(1).map_err(unavailable)?,
                row.get(2).map_err(unavailable)?,
                row.get(3).map_err(unavailable)?,
            );
            if sha(&kind, &raw, &payload) != digest {
                return Err(SourceReadError::Unavailable);
            }
            let record = match kind.as_str() {
                "proposal" => Record::Proposal(
                    serde_json::from_str::<Proposal>(&payload).map_err(unavailable)?,
                ),
                _ => Record::Refusal(
                    serde_json::from_str::<RefusalRecord>(&payload).map_err(unavailable)?,
                ),
            };
            if !scope_covers(&record, &repositories) {
                return Err(SourceReadError::Unavailable);
            }
            found.push(record);
            if found.len() == LIST_LIMIT {
                break;
            }
        }
        Ok(found)
    }
}

/// A scope is valid only if it is non-empty and names every repository a proposal cites.
fn scope_covers(record: &Record, repositories: &[String]) -> bool {
    if repositories.is_empty() {
        return false;
    }
    match record {
        Record::Proposal(p) => p
            .evidence
            .iter()
            .all(|c| repositories.contains(&c.repository_id)),
        Record::Refusal(_) => true,
    }
}
