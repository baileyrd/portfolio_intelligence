//! Composition root for live GitHub metadata sync (D39, D45). Nothing here is
//! persisted except the sync database; the token is read once per command from
//! the operator-named environment variable and passed on to curl's stdin.
use portfolio_adapters::{
    github::{
        CurlTransport, GitHubAccess, GitHubAdapter, GitHubCredential, GitHubPolicy, RetryPolicy,
        SystemClock, SystemPacer, CURL_ENV,
    },
    sync::SyncSqliteStore,
};
use portfolio_app::{
    sync::{synchronize, EndpointStatus, Interruption},
    sync_view::latest_repositories,
};
use portfolio_domain::{
    source::{SourceKind, SourceReadError, SourceScope},
    Result,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Duration,
};

/// Operator-owned scope. Discovery payloads can never widen it (D22).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    scope_id: String,
    /// Bump whenever the token's access or this scope changes (D38): it is the
    /// external grant revision, so old checkpoints and validators stop applying.
    grant_revision: String,
    /// Name of the environment variable holding the token.
    token_env: String,
    #[serde(default)]
    organizations: BTreeSet<String>,
    #[serde(default)]
    public_users: BTreeSet<String>,
    allowed_owners: BTreeSet<String>,
    repository_ids: BTreeSet<u64>,
    #[serde(default)]
    repositories: BTreeMap<String, u64>,
}
struct Grant(String);
impl GitHubAccess for Grant {
    fn revision(&self, _: &SourceScope) -> Option<String> {
        Some(self.0.clone())
    }
}
type Live = GitHubAdapter<CurlTransport, Grant, SystemClock, SystemPacer>;

/// `PORTFOLIO_CURL` replaces the curl executable; used by the hermetic CLI test.
fn transport() -> CurlTransport {
    match std::env::var_os("PORTFOLIO_CURL") {
        Some(program) => CurlTransport::with_program(PathBuf::from(program)),
        None => CurlTransport::new(),
    }
}
fn adapter(config_path: &Path) -> Result<Live> {
    let config: Config = serde_json::from_slice(&std::fs::read(config_path)?)?;
    // Fail closed before reading the token: a name curl inherits would put the
    // credential back into its environment. Case-insensitive for portability.
    if config.token_env.is_empty()
        || CURL_ENV
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&config.token_env))
    {
        return Err("token_env must name a dedicated variable, not a forwarded runtime one".into());
    }
    let token = std::env::var(&config.token_env)
        .map_err(|_| format!("environment variable {} is not set", config.token_env))?;
    let retry = RetryPolicy::new(
        4,
        Duration::from_secs(1),
        Duration::from_secs(30),
        Duration::from_secs(120),
    )
    .map_err(|e| format!("{e:?}"))?;
    GitHubAdapter::new(
        GitHubPolicy {
            scope: SourceScope {
                source: SourceKind::GitHub,
                id: config.scope_id,
            },
            organizations: config.organizations,
            public_users: config.public_users,
            allowed_owners: config.allowed_owners,
            repository_ids: config.repository_ids,
            repositories: config.repositories,
        },
        GitHubCredential::new(token).map_err(|e| format!("invalid token: {e:?}"))?,
        transport(),
        Grant(config.grant_revision),
        SystemClock,
        retry,
        SystemPacer,
    )
    .map_err(|e| format!("invalid configuration: {e:?}").into())
}
fn failed(e: SourceReadError) -> Box<dyn std::error::Error> {
    format!("{e:?}").into()
}

/// Run one refresh. The bool is `is_complete()`: false means some endpoint is
/// stale or skipped, and the caller should exit non-zero.
pub fn sync(config: &Path, database: &Path) -> Result<(Value, bool)> {
    let source = adapter(config)?;
    let mut store = SyncSqliteStore::open(database).map_err(failed)?;
    let progress = synchronize(&source, &mut store).map_err(failed)?;
    let endpoints: Vec<Value> = progress
        .endpoints
        .iter()
        .map(|e| match e.status {
            EndpointStatus::Complete => json!({"endpoint":e.endpoint,"status":"complete"}),
            EndpointStatus::Skipped => json!({"endpoint":e.endpoint,"status":"skipped"}),
            EndpointStatus::Stale(why) => {
                json!({"endpoint":e.endpoint,"status":"stale","reason":reason(why)})
            }
        })
        .collect();
    let complete = progress.is_complete();
    Ok((
        json!({
            "schema_version": 1,
            "complete": complete,
            "committed_pages": progress.committed_pages,
            "new_inputs": progress.new_inputs,
            "not_modified": progress.not_modified,
            "endpoints": endpoints,
        }),
        complete,
    ))
}
fn reason(why: Interruption) -> &'static str {
    match why {
        Interruption::Inaccessible => "inaccessible",
        Interruption::RateLimited => "rate_limited",
        Interruption::Unavailable => "unavailable",
        Interruption::Cancelled => "cancelled",
    }
}

/// Latest authorized metadata per repository from sync history.
pub fn repos(config: &Path, database: &Path) -> Result<Value> {
    if !database.exists() {
        return Err("sync database not found; run sync first".into());
    }
    let source = adapter(config)?;
    let store = SyncSqliteStore::open(database).map_err(failed)?;
    let records = store.inputs(&source).map_err(failed)?;
    Ok(json!({
        "schema_version": 1,
        "view": "sync_input_history",
        "note": "Latest retained metadata version per repository under the current scope and grant. History, not a current inventory: a repository missing here may be unsynced, hidden or deleted; run sync and read its status.",
        "repositories": latest_repositories(&records).map_err(failed)?,
    }))
}
