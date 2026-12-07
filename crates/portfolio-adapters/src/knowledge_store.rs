//! Persistent knowledge store in its own SQLite file (D95). Raw export bytes are stored only on explicit opt-in; the source digest always. Never the sync, registry or
//! development-history database. Revisions are append-only (triggers refuse UPDATE and DELETE);
//! only the tombstone flag changes. A foreign, future or altered file is refused before any write.
use portfolio_app::knowledge_import::{KnowledgeStore, Record, Revision};
use portfolio_domain::knowledge::ImportError;
use portfolio_domain::source::SourceScope;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::path::Path;

/// "PIKS". Distinct from the sync, registry and development-history application IDs.
const APPLICATION_ID: i64 = 0x5049_4B53;
const VERSION: i64 = 1;
const SCHEMA: &str = "
CREATE TABLE revisions(
  scope TEXT NOT NULL, source_id TEXT NOT NULL, seq INTEGER NOT NULL,
  sha256 TEXT NOT NULL, document TEXT NOT NULL, original BLOB,
  PRIMARY KEY(scope, source_id, seq)) WITHOUT ROWID;
CREATE TABLE tombstones(scope TEXT NOT NULL, source_id TEXT NOT NULL, PRIMARY KEY(scope, source_id)) WITHOUT ROWID;
CREATE TRIGGER revisions_no_update BEFORE UPDATE ON revisions BEGIN SELECT RAISE(ABORT, 'append-only'); END;
CREATE TRIGGER revisions_no_delete BEFORE DELETE ON revisions BEGIN SELECT RAISE(ABORT, 'append-only'); END;
";

type Result<T> = std::result::Result<T, ImportError>;

fn store_error<E>(_: E) -> ImportError {
    ImportError::Store
}

type SchemaObjects = Vec<(String, String, Option<String>)>;

/// Every schema object as `(type, name, sql)`, so a missing trigger or changed table is seen.
fn objects(c: &Connection) -> Result<SchemaObjects> {
    let mut statement = c
        .prepare("SELECT type,name,sql FROM sqlite_master WHERE substr(name,1,7) != 'sqlite_' ORDER BY type,name")
        .map_err(store_error)?;
    let rows = statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(store_error)?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(store_error)
}

pub struct KnowledgeSqliteStore {
    connection: Connection,
}

impl KnowledgeSqliteStore {
    /// Open an existing, already initialized store through a read-only connection. A missing file, an
    /// empty or uninitialized one, another application's file, a future version or a changed schema is
    /// refused, and nothing is ever written or created.
    pub fn open_existing(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(ImportError::Store);
        }
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(store_error)?;
        let version: i64 = c
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(store_error)?;
        let app: i64 = c
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(store_error)?;
        if version != VERSION || app != APPLICATION_ID {
            return Err(ImportError::Store);
        }
        let expected = Connection::open_in_memory().map_err(store_error)?;
        expected.execute_batch(SCHEMA).map_err(store_error)?;
        if objects(&c)? != objects(&expected)? {
            return Err(ImportError::Store);
        }
        Ok(Self { connection: c })
    }

    /// Create or open the store. Future versions, other application IDs, occupied unversioned
    /// files and a changed schema are refused before anything is written.
    pub fn open(path: &Path) -> Result<Self> {
        let mut c = Connection::open(path).map_err(store_error)?;
        let version: i64 = c
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(store_error)?;
        let app: i64 = c
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(store_error)?;
        if version > VERSION || (version == VERSION) != (app == APPLICATION_ID) {
            return Err(ImportError::Store);
        }
        if version == 0 {
            if app != 0 || !objects(&c)?.is_empty() {
                return Err(ImportError::Store);
            }
            let tx = c
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(store_error)?;
            tx.execute_batch(SCHEMA).map_err(store_error)?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)
                .map_err(store_error)?;
            tx.pragma_update(None, "user_version", VERSION)
                .map_err(store_error)?;
            tx.commit().map_err(store_error)?;
        }
        let expected = Connection::open_in_memory().map_err(store_error)?;
        expected.execute_batch(SCHEMA).map_err(store_error)?;
        if objects(&c)? != objects(&expected)? {
            return Err(ImportError::Store);
        }
        Ok(Self { connection: c })
    }
}

impl KnowledgeStore for KnowledgeSqliteStore {
    fn record(&self, scope: &SourceScope, source_id: &str) -> Result<Option<Record>> {
        let mut statement = self
            .connection
            .prepare("SELECT sha256,document,original FROM revisions WHERE scope=?1 AND source_id=?2 ORDER BY seq")
            .map_err(store_error)?;
        let rows = statement
            .query_map(params![scope.id, source_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<Vec<u8>>>(2)?,
                ))
            })
            .map_err(store_error)?;
        let mut revisions = Vec::new();
        for row in rows {
            let (digest, document, original) = row.map_err(store_error)?;
            let document: portfolio_domain::knowledge::KnowledgeDocument =
                serde_json::from_str(&document).map_err(store_error)?;
            // The source digest is always kept; retained bytes (opt-in only) must match it.
            // A row that no longer does is corrupt: refuse, never serve it.
            if document.sha256 != digest
                || original
                    .as_deref()
                    .is_some_and(|b| portfolio_domain::knowledge::sha256_hex(b) != digest)
            {
                return Err(ImportError::Store);
            }
            revisions.push(Revision { document, original });
        }
        if revisions.is_empty() {
            return Ok(None);
        }
        let tombstoned = self
            .connection
            .query_row(
                "SELECT 1 FROM tombstones WHERE scope=?1 AND source_id=?2",
                params![scope.id, source_id],
                |_| Ok(()),
            )
            .optional()
            .map_err(store_error)?
            .is_some();
        Ok(Some(Record {
            revisions,
            tombstoned,
        }))
    }

    /// One transaction: the next revision and the cleared tombstone land together or not at all.
    fn put_revision(&mut self, revision: Revision) -> Result<()> {
        let (scope, id) = (&revision.document.scope.id, &revision.document.source_id);
        let document = serde_json::to_string(&revision.document).map_err(store_error)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(store_error)?;
        tx.execute(
            "INSERT INTO revisions(scope,source_id,seq,sha256,document,original)
             VALUES(?1,?2,(SELECT coalesce(max(seq)+1,0) FROM revisions WHERE scope=?1 AND source_id=?2),?3,?4,?5)",
            params![scope, id, revision.document.sha256, document, revision.original],
        )
        .map_err(store_error)?;
        tx.execute(
            "DELETE FROM tombstones WHERE scope=?1 AND source_id=?2",
            params![scope, id],
        )
        .map_err(store_error)?;
        tx.commit().map_err(store_error)
    }

    fn set_tombstone(
        &mut self,
        scope: &SourceScope,
        source_id: &str,
        tombstoned: bool,
    ) -> Result<()> {
        let known: bool = self
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM revisions WHERE scope=?1 AND source_id=?2)",
                params![scope.id, source_id],
                |r| r.get(0),
            )
            .map_err(store_error)?;
        if !known {
            return Ok(());
        }
        let sql = if tombstoned {
            "INSERT OR IGNORE INTO tombstones(scope,source_id) VALUES(?1,?2)"
        } else {
            "DELETE FROM tombstones WHERE scope=?1 AND source_id=?2"
        };
        self.connection
            .execute(sql, params![scope.id, source_id])
            .map_err(store_error)?;
        Ok(())
    }

    fn all_ids(&self, scope: &SourceScope) -> Result<Vec<String>> {
        let mut statement = self
            .connection
            .prepare("SELECT DISTINCT source_id FROM revisions WHERE scope=?1 ORDER BY source_id")
            .map_err(store_error)?;
        let rows = statement
            .query_map(params![scope.id], |r| r.get(0))
            .map_err(store_error)?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(store_error)
    }

    fn active_ids(&self, scope: &SourceScope) -> Result<Vec<String>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT DISTINCT source_id FROM revisions r WHERE scope=?1
                 AND NOT EXISTS(SELECT 1 FROM tombstones t WHERE t.scope=r.scope AND t.source_id=r.source_id)
                 ORDER BY source_id",
            )
            .map_err(store_error)?;
        let rows = statement
            .query_map(params![scope.id], |r| r.get(0))
            .map_err(store_error)?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(store_error)
    }
}
