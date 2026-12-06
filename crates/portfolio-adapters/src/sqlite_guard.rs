//! Open-or-create guard shared by the append-only history files (D90): future versions, foreign
//! application IDs, occupied unversioned files and a changed schema are refused before any write.
use portfolio_domain::source::SourceReadError;
use rusqlite::{Connection, TransactionBehavior};
use std::path::Path;

type Result<T> = std::result::Result<T, SourceReadError>;

pub(crate) fn unavailable<E>(_: E) -> SourceReadError {
    SourceReadError::Unavailable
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
fn expected_objects(schema: &str) -> Result<Vec<(String, String, Option<String>)>> {
    let c = Connection::open_in_memory().map_err(unavailable)?;
    c.execute_batch(schema).map_err(unavailable)?;
    objects(&c)
}

/// Refuse a connection whose schema objects are not exactly `schema`'s. Used by read-only openers.
pub(crate) fn check_schema(c: &Connection, schema: &str) -> Result<()> {
    if objects(c)? != expected_objects(schema)? {
        return Err(SourceReadError::Unavailable);
    }
    Ok(())
}

/// Create `schema` in an empty file, or open an existing file only if it is exactly that schema.
pub(crate) fn open_exact(
    path: &Path,
    application_id: i64,
    version: i64,
    schema: &str,
) -> Result<Connection> {
    let mut c = Connection::open(path).map_err(unavailable)?;
    let found: i64 = c
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(unavailable)?;
    let app: i64 = c
        .pragma_query_value(None, "application_id", |r| r.get(0))
        .map_err(unavailable)?;
    if found > version || (found == version) != (app == application_id) {
        return Err(SourceReadError::Unavailable);
    }
    if found == 0 {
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
        tx.execute_batch(schema).map_err(unavailable)?;
        tx.pragma_update(None, "application_id", application_id)
            .map_err(unavailable)?;
        tx.pragma_update(None, "user_version", version)
            .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
    }
    if objects(&c)? != expected_objects(schema)? {
        return Err(SourceReadError::Unavailable);
    }
    Ok(c)
}
