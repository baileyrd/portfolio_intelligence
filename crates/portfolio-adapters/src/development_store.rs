//! Local history of development snapshots in its own SQLite file (D90). Never the sync or
//! registry database: those schemas stay untouched, and a foreign file is refused unchanged.
use portfolio_app::activity_derive::DevelopmentSnapshot;
use portfolio_domain::source::SourceReadError;
use rusqlite::{params, Connection, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::path::Path;

/// "PIDS". Distinct from the sync (`PIS1`) and registry application IDs.
const APPLICATION_ID: i64 = 0x5049_4453;
const VERSION: i64 = 1;
const SCHEMA: &str = "
CREATE TABLE snapshots(id INTEGER PRIMARY KEY AUTOINCREMENT, binding TEXT NOT NULL, sha256 TEXT NOT NULL, payload TEXT NOT NULL, UNIQUE(binding, sha256));
";
/// Snapshots `history` returns per binding. The tool never deletes: older rows stay until the
/// operator prunes them.
pub const HISTORY_LIMIT: usize = 20;

type Result<T> = std::result::Result<T, SourceReadError>;

fn unavailable<E>(_: E) -> SourceReadError {
    SourceReadError::Unavailable
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Every schema object as `(type, name, sql)`, so a missing constraint, index, trigger or table is
/// seen, not only a changed version number.
fn objects(c: &Connection) -> Result<Vec<(String, String, Option<String>)>> {
    let mut statement = c
        .prepare("SELECT type,name,sql FROM sqlite_master WHERE substr(name,1,7) != 'sqlite_' ORDER BY type,name")
        .map_err(unavailable)?;
    let rows = statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(unavailable)?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(unavailable)
}
fn expected_objects() -> Result<Vec<(String, String, Option<String>)>> {
    let c = Connection::open_in_memory().map_err(unavailable)?;
    c.execute_batch(SCHEMA).map_err(unavailable)?;
    objects(&c)
}

pub struct DevelopmentSqliteStore {
    connection: Connection,
}

impl DevelopmentSqliteStore {
    /// Create or open the history. Future versions, other application IDs, occupied unversioned
    /// files and a changed schema are refused before anything is written.
    pub fn open(path: &Path) -> Result<Self> {
        let mut c = Connection::open(path).map_err(unavailable)?;
        let version: i64 = c
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(unavailable)?;
        let app: i64 = c
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(unavailable)?;
        if version > VERSION || (version == VERSION) != (app == APPLICATION_ID) {
            return Err(SourceReadError::Unavailable);
        }
        if version == 0 {
            let tables: i64 = c
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE substr(name,1,7) != 'sqlite_'",
                    [],
                    |r| r.get(0),
                )
                .map_err(unavailable)?;
            if app != 0 || tables != 0 {
                return Err(SourceReadError::Unavailable);
            }
            let tx = c
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(unavailable)?;
            tx.execute_batch(SCHEMA).map_err(unavailable)?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)
                .map_err(unavailable)?;
            tx.pragma_update(None, "user_version", VERSION)
                .map_err(unavailable)?;
            tx.commit().map_err(unavailable)?;
        }
        if objects(&c)? != expected_objects()? {
            return Err(SourceReadError::Unavailable);
        }
        Ok(Self { connection: c })
    }

    /// Append `snapshot` if `binding` (the current scope and grant) matches the one it was read
    /// under. `Ok(false)` means the identical snapshot was already stored. Rows are never updated.
    pub fn append(&mut self, snapshot: &DevelopmentSnapshot, binding: &str) -> Result<bool> {
        snapshot.verify(binding)?;
        let payload = serde_json::to_string(snapshot).map_err(unavailable)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO snapshots(binding,sha256,payload) VALUES(?1,?2,?3)",
                params![snapshot.binding, sha(payload.as_bytes()), payload],
            )
            .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(inserted == 1)
    }

    /// Newest snapshots read under `binding`, newest first, at most `HISTORY_LIMIT`. Another grant's
    /// snapshots are invisible (D43). A row whose digest or contract check fails aborts the read.
    pub fn history(&self, binding: &str) -> Result<Vec<DevelopmentSnapshot>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT sha256,payload FROM snapshots WHERE binding=?1 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(unavailable)?;
        let rows = statement
            .query_map(params![binding, HISTORY_LIMIT as i64], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(unavailable)?;
        let mut result = Vec::new();
        for row in rows {
            let (digest, payload) = row.map_err(unavailable)?;
            if sha(payload.as_bytes()) != digest {
                return Err(SourceReadError::Unavailable);
            }
            let snapshot: DevelopmentSnapshot =
                serde_json::from_str(&payload).map_err(unavailable)?;
            snapshot.verify(binding)?;
            result.push(snapshot);
        }
        Ok(result)
    }

    pub fn latest(&self, binding: &str) -> Result<Option<DevelopmentSnapshot>> {
        Ok(self.history(binding)?.into_iter().next())
    }

    /// Number of stored snapshots under all bindings, for operators deciding whether to prune.
    pub fn count(&self) -> Result<u64> {
        let n: i64 = self
            .connection
            .query_row("SELECT count(*) FROM snapshots", [], |r| r.get(0))
            .map_err(unavailable)?;
        Ok(n as u64)
    }
}
