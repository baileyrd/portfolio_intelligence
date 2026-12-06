//! Local, append-only store of Ledger-style evidence refs in its own SQLite file (D100/D101).
//! PI-internal: Ledger stays the external authority and nothing here writes to it. Fed only by
//! validated v1 exports (`ledger_export::parse_export_v1`); no live transport (D99).
use crate::sqlite_guard::open_exact;
use portfolio_domain::ledger::{EvidenceRef, EvidenceSet};
use portfolio_domain::source::{SourceKind, SourceReadError};
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use std::path::Path;

/// "PIEV". Distinct from the sync, registry, handoff (`PIHS`) and development (`PIDS`) IDs.
const APPLICATION_ID: i64 = 0x5049_4556;
const VERSION: i64 = 1;
const SCHEMA: &str = "
CREATE TABLE evidence(id INTEGER PRIMARY KEY AUTOINCREMENT, binding TEXT NOT NULL, scope_id TEXT NOT NULL, evidence_id TEXT NOT NULL, exported_at TEXT, payload TEXT NOT NULL, UNIQUE(binding, scope_id, evidence_id));
";

type Result<T> = std::result::Result<T, SourceReadError>;

fn unavailable<E>(_: E) -> SourceReadError {
    SourceReadError::Unavailable
}

/// What one `append` did. Counts are refs; nothing is ever updated or deleted.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Appended {
    pub inserted: usize,
    /// Byte-identical refs already stored.
    pub unchanged: usize,
}

pub struct EvidenceSqliteStore {
    connection: Connection,
}

impl EvidenceSqliteStore {
    /// Create or open the store. Future versions, other application IDs, occupied unversioned
    /// files and a changed schema are refused before anything is written.
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            connection: open_exact(path, APPLICATION_ID, VERSION, SCHEMA)?,
        })
    }

    /// Open an existing, initialized store through a read-only connection. A missing, empty or
    /// foreign file, a future version or a changed schema is refused, and nothing is created or written.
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

    /// Append every ref of a `ledger` export under `binding` (the current scope and grant), all or
    /// nothing. A ref whose id is already stored with different content is refused, not replaced:
    /// evidence is kept exactly as first read.
    pub fn append(&mut self, set: &EvidenceSet, binding: &str) -> Result<Appended> {
        if set.scope.source != SourceKind::Ledger {
            return Err(SourceReadError::Unavailable);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        let mut done = Appended::default();
        for e in &set.evidence {
            let payload = serde_json::to_string(e).map_err(unavailable)?;
            let inserted = tx
                .execute(
                    "INSERT OR IGNORE INTO evidence(binding,scope_id,evidence_id,exported_at,payload) VALUES(?1,?2,?3,?4,?5)",
                    params![binding, set.scope.id, e.id, set.exported_at, payload],
                )
                .map_err(unavailable)?;
            if inserted == 1 {
                done.inserted += 1;
                continue;
            }
            let stored: String = tx
                .query_row(
                    "SELECT payload FROM evidence WHERE binding=?1 AND scope_id=?2 AND evidence_id=?3",
                    params![binding, set.scope.id, e.id],
                    |r| r.get(0),
                )
                .map_err(unavailable)?;
            if stored != payload {
                return Err(SourceReadError::Unavailable);
            }
            done.unchanged += 1;
        }
        tx.commit().map_err(unavailable)?;
        Ok(done)
    }

    /// Refs stored under `binding` and `scope_id`, in first-read order. Another grant's refs are
    /// invisible (D43). A row that no longer parses aborts the read.
    pub fn list(&self, binding: &str, scope_id: &str) -> Result<Vec<EvidenceRef>> {
        let mut statement = self
            .connection
            .prepare("SELECT payload FROM evidence WHERE binding=?1 AND scope_id=?2 ORDER BY id")
            .map_err(unavailable)?;
        let rows = statement
            .query_map(params![binding, scope_id], |r| r.get::<_, String>(0))
            .map_err(unavailable)?;
        let mut refs = Vec::new();
        for row in rows {
            let payload = row.map_err(unavailable)?;
            refs.push(serde_json::from_str(&payload).map_err(unavailable)?);
        }
        Ok(refs)
    }
}
