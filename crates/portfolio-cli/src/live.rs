//! Composition root for live GitHub metadata sync (D39, D45). Nothing here is
//! persisted except the sync database; the token is read once per command from
//! the operator-named environment variable and passed on to curl's stdin.
use portfolio_adapters::{
    github::{
        CurlTransport, GitHubAccess, GitHubAdapter, GitHubClock, GitHubCredential, GitHubPolicy,
        RetryPolicy, SystemClock, SystemPacer, CURL_ENV,
    },
    publication_journal::FileJournal,
    registry::{ExpectedHead, RegistrySqliteStore},
    sync::SyncSqliteStore,
};
use portfolio_app::{
    city_view,
    publication::{map, Input},
    publish_coordinator::{Coordinator, Outcome, PublicationJournal},
    registry::{envelope_digest, NoAuthority, RegistryAccess},
    sync::{synchronize, EndpointStatus, Interruption, SyncRecord, SyncSource, SyncStore},
    sync_view::latest_repositories,
};
use portfolio_domain::{
    content::{Candidate, Gap},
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

/// Retained inputs under the current scope and grant. Read-only.
fn history(config: &Path, database: &Path) -> Result<Vec<SyncRecord>> {
    if !database.exists() {
        return Err("sync database not found; run sync first".into());
    }
    let source = adapter(config)?;
    let store = SyncSqliteStore::open(database).map_err(failed)?;
    store.inputs(&source).map_err(failed)
}

/// `portfolio-city-v1` document for `web/city/` (contracts/v1/CITY.md).
pub fn city(config: &Path, database: &Path) -> Result<Value> {
    let records = history(config, database)?;
    let city = city_view::city(&records, &SystemClock.now()).map_err(failed)?;
    Ok(serde_json::to_value(city)?)
}

/// Latest authorized metadata per repository from sync history.
pub fn repos(config: &Path, database: &Path) -> Result<Value> {
    let records = history(config, database)?;
    Ok(json!({
        "schema_version": 1,
        "view": "sync_input_history",
        "note": "Latest retained metadata version per repository under the current scope and grant. History, not a current inventory: a repository missing here may be unsynced, hidden or deleted; run sync and read its status.",
        "repositories": latest_repositories(&records).map_err(failed)?,
    }))
}

/// Operator-supplied extraction result. File-backed on purpose: the network content reader is
/// a separate card (Q13), so this proves the registry write path, not live extraction.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Extraction {
    /// When the content was read (RFC3339).
    retrieved_at: String,
    candidates: Vec<Candidate>,
    /// `(repository_id, gap)` pairs from the extractor.
    gaps: Vec<(String, Gap)>,
}

/// Publish sync history plus extracted candidates into the registry database through the
/// recoverable coordinator. The bool is false when the sync was incomplete (exit 2): the
/// registry then carries an explicit inventory gap.
pub fn publish(
    config: &Path,
    sync_db: &Path,
    registry_db: &Path,
    registry_id: &str,
    extraction: &Path,
    access: &impl RegistryAccess,
) -> Result<(Value, bool)> {
    if !sync_db.exists() {
        return Err("sync database not found; run sync first".into());
    }
    let scope_id = serde_json::from_slice::<Config>(&std::fs::read(config)?)?.scope_id;
    let extraction: Extraction = serde_json::from_slice(&std::fs::read(extraction)?)?;
    let source = adapter(config)?;
    let sync = SyncSqliteStore::open(sync_db).map_err(failed)?;
    let records = sync.inputs(&source).map_err(failed)?;
    let binding = source.binding().map_err(failed)?;
    let mut complete = true;
    for endpoint in source.endpoints() {
        complete &= sync
            .checkpoint(&binding, &endpoint)
            .map_err(failed)?
            .complete;
    }
    let mut registry = RegistrySqliteStore::open(registry_db)?;
    let journal = FileJournal::new(PathBuf::from(format!("{}.journal", registry_db.display())));
    let pending = journal.pending(registry_id)?.map(|(i, _)| i.base);
    let mut c = Coordinator::new(
        ExpectedHead {
            store: &mut registry,
            expected: pending.flatten(),
        },
        journal,
    );
    // A crashed earlier publish is finished first, against the head it was built on.
    let recovered = c.recover(registry_id, access, &NoAuthority)? == Outcome::Recovered;
    let previous = c
        .store
        .store
        .head_envelope(registry_id, access, &NoAuthority)?;
    c.store.expected = previous.as_ref().map(envelope_digest).transpose()?;
    let recorded_at = SystemClock.now();
    let input = Input {
        registry_id,
        scope_id: &scope_id,
        records: &records,
        sync_complete: complete,
        candidates: &extraction.candidates,
        gaps: &extraction.gaps,
        retrieved_at: &extraction.retrieved_at,
        recorded_at: &recorded_at,
    };
    let unmapped = map(previous.as_ref(), &input)?.unmapped;
    let outcome = c.publish(previous.as_ref(), &input, access, &NoAuthority)?;
    Ok((
        json!({
            "schema_version": 1,
            "registry_id": registry_id,
            "outcome": match outcome { Outcome::Unchanged => "unchanged", _ => "published" },
            "recovered_earlier_publish": recovered,
            "sync_complete": complete,
            "unmapped_repositories": unmapped,
            "note": "Registry write path only. Candidates came from a file, not live extraction; sync history is not a current inventory.",
        }),
        complete,
    ))
}
