//! Separate local sync destination; never migrate v1 or registry databases in place.
use portfolio_app::sync::*;
use portfolio_domain::source::SourceReadError;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::path::Path;

const APPLICATION_ID: i64 = 0x50495331;
const SCHEMA: &str = "
CREATE TABLE checkpoints(binding TEXT NOT NULL, endpoint TEXT NOT NULL, payload TEXT NOT NULL, digest TEXT NOT NULL, PRIMARY KEY(binding,endpoint));
CREATE TABLE pages(binding TEXT NOT NULL, endpoint TEXT NOT NULL, page INTEGER NOT NULL, payload TEXT NOT NULL, digest TEXT NOT NULL, checked_at TEXT NOT NULL, PRIMARY KEY(binding,endpoint,page));
CREATE TABLE page_evidence(binding TEXT NOT NULL, endpoint TEXT NOT NULL, page INTEGER NOT NULL, response_sha256 TEXT NOT NULL, payload TEXT NOT NULL, digest TEXT NOT NULL, PRIMARY KEY(binding,endpoint,page,response_sha256));
CREATE TABLE inputs(binding TEXT NOT NULL, id TEXT NOT NULL, content_sha256 TEXT NOT NULL, payload TEXT NOT NULL, digest TEXT NOT NULL, PRIMARY KEY(binding,id,content_sha256));
CREATE TABLE sync_schema(digest TEXT NOT NULL);
";
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn unavailable<E>(_: E) -> SourceReadError {
    SourceReadError::Unavailable
}
fn checkpoint(c: &Connection, binding: &str, endpoint: &str) -> SyncResult<Checkpoint> {
    let raw: Option<(String, String)> = c
        .query_row(
            "SELECT payload,digest FROM checkpoints WHERE binding=?1 AND endpoint=?2",
            params![binding, endpoint],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(unavailable)?;
    raw.map(|(r, d)| decode(r, d))
        .transpose()
        .map(|v| v.unwrap_or_default())
}
fn decode<T: serde::de::DeserializeOwned>(raw: String, digest: String) -> SyncResult<T> {
    if sha(raw.as_bytes()) != digest {
        return Err(SourceReadError::Unavailable);
    }
    serde_json::from_str(&raw).map_err(unavailable)
}
pub struct SyncSqliteStore {
    connection: Connection,
}
impl SyncSqliteStore {
    pub fn open(path: &Path) -> SyncResult<Self> {
        let mut c = Connection::open(path).map_err(unavailable)?;
        let version: i64 = c
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(unavailable)?;
        let app: i64 = c
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(unavailable)?;
        if version > 1
            || (version == 1 && app != APPLICATION_ID)
            || (app != 0 && app != APPLICATION_ID)
        {
            return Err(SourceReadError::Unavailable);
        }
        if version == 0 {
            let tables: i64 = c
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                    [],
                    |r| r.get(0),
                )
                .map_err(unavailable)?;
            if tables != 0 {
                return Err(SourceReadError::Unavailable);
            }
            let tx = c
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(unavailable)?;
            tx.execute_batch(SCHEMA).map_err(unavailable)?;
            tx.execute(
                "INSERT INTO sync_schema VALUES(?1)",
                [sha(SCHEMA.as_bytes())],
            )
            .map_err(unavailable)?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)
                .map_err(unavailable)?;
            tx.pragma_update(None, "user_version", 1)
                .map_err(unavailable)?;
            tx.commit().map_err(unavailable)?;
        }
        let recorded: String = c
            .query_row("SELECT digest FROM sync_schema", [], |r| r.get(0))
            .map_err(unavailable)?;
        if recorded != sha(SCHEMA.as_bytes()) {
            return Err(SourceReadError::Unavailable);
        }
        Ok(Self { connection: c })
    }
    /// Authorized current-binding analysis inputs, not a current portfolio view.
    /// Missing pages/access never remove previously preserved evidence.
    pub fn inputs(&self, source: &impl SyncSource) -> SyncResult<Vec<SyncRecord>> {
        let binding = source.binding()?;
        let mut statement = self
            .connection
            .prepare(
                "SELECT payload,digest FROM inputs WHERE binding=?1 ORDER BY id,content_sha256",
            )
            .map_err(unavailable)?;
        let rows = statement
            .query_map([&binding], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(unavailable)?;
        let mut result = Vec::new();
        for row in rows {
            let (raw, digest) = row.map_err(unavailable)?;
            result.push(decode(raw, digest)?);
        }
        source.verify(&binding)?;
        Ok(result)
    }
}
impl SyncStore for SyncSqliteStore {
    fn checkpoint(&self, binding: &str, endpoint: &str) -> SyncResult<Checkpoint> {
        checkpoint(&self.connection, binding, endpoint)
    }
    fn cached(&self, binding: &str, endpoint: &str, page: u32) -> SyncResult<Option<SyncPage>> {
        let raw: Option<(String, String)> = self
            .connection
            .query_row(
                "SELECT payload,digest FROM pages WHERE binding=?1 AND endpoint=?2 AND page=?3",
                params![binding, endpoint, page],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(unavailable)?;
        raw.map(|(r, d)| decode(r, d)).transpose()
    }
    fn commit(
        &mut self,
        binding: &str,
        endpoint: &str,
        expected: &Checkpoint,
        page: &SyncPage,
        checked_at: &str,
        verify: &dyn Fn() -> SyncResult<()>,
    ) -> SyncResult<usize> {
        verify()?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(unavailable)?;
        if checkpoint(&tx, binding, endpoint)? != *expected {
            return Err(SourceReadError::InvalidCursor);
        }
        let mut inserted = 0;
        for row in &page.records {
            let raw = serde_json::to_string(row).map_err(unavailable)?;
            inserted += tx
                .execute(
                    "INSERT OR IGNORE INTO inputs VALUES(?1,?2,?3,?4,?5)",
                    params![
                        binding,
                        row.id.to_string(),
                        row.content_sha256,
                        raw,
                        sha(raw.as_bytes())
                    ],
                )
                .map_err(unavailable)?;
        }
        let raw = serde_json::to_string(page).map_err(unavailable)?;
        let digest = sha(raw.as_bytes());
        tx.execute(
            "INSERT OR IGNORE INTO page_evidence VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                binding,
                endpoint,
                expected.request_page(),
                page.response_sha256,
                raw,
                digest
            ],
        )
        .map_err(unavailable)?;
        tx.execute("INSERT INTO pages VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(binding,endpoint,page) DO UPDATE SET payload=excluded.payload,digest=excluded.digest,checked_at=excluded.checked_at",params![binding,endpoint,expected.request_page(),raw,digest,checked_at]).map_err(unavailable)?;
        // Deliberately last, after all data/cache writes in this SAME transaction.
        let cursor =
            serde_json::to_string(&expected.advance(page.has_next)).map_err(unavailable)?;
        tx.execute("INSERT INTO checkpoints VALUES(?1,?2,?3,?4) ON CONFLICT(binding,endpoint) DO UPDATE SET payload=excluded.payload,digest=excluded.digest",params![binding,endpoint,cursor,sha(cursor.as_bytes())]).map_err(unavailable)?;
        verify()?;
        tx.commit().map_err(unavailable)?;
        Ok(inserted)
    }
}
