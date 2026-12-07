//! Composition root for live GitHub metadata sync (D39, D45). Nothing here is
//! persisted except the sync database; the token is read once per command from
//! the operator-named environment variable and passed on to curl's stdin.
use portfolio_adapters::{
    development_store::DevelopmentSqliteStore,
    github::{
        safe_branch, sync_binding, CurlTransport, GitHubAccess, GitHubAdapter, GitHubClock,
        GitHubCredential, GitHubPolicy, GitHubTransport, MetadataRequest, MetadataResponse,
        RetryPolicy, SystemClock, SystemPacer, TransportError, CURL_ENV,
    },
    publication_journal::FileJournal,
    registry::{ExpectedHead, RegistrySqliteStore},
    sync::SyncSqliteStore,
};
use portfolio_app::{
    activity::{self, ActivitySnapshot, GitHubActivityPort},
    activity_derive::{self, DevelopmentSnapshot, GitHubDevelopmentPort},
    city_view,
    content::{extract_repository, Limits},
    publication::{candidate_source, map, repository_entity_id, sync_source, Input},
    publish_coordinator::{Coordinator, Outcome, PublicationJournal},
    registry::{envelope_digest, NoAuthority, RegistryAccess},
    sync::{synchronize, EndpointStatus, Interruption, SyncRecord, SyncSource, SyncStore},
    sync_view::latest_repositories,
};
use portfolio_domain::{
    content::{Candidate, Gap, GapKind},
    registry::SourceRef,
    source::{SourceKind, SourceReadError, SourceScope},
    Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cell::Cell,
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
    /// Per `owner/name` route: what `extract` reads. Absent means no content reads.
    #[serde(default)]
    content: BTreeMap<String, ContentConfig>,
}
/// Operator-chosen content scope for one repository (D63, D71): the branch to pin, the exact
/// files to read and the bounds. There is no directory discovery and no default for a bound.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContentConfig {
    branch: String,
    paths: Vec<String>,
    max_files: usize,
    max_bytes_per_file: usize,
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
    adapter_with(config_path, transport())
}
fn adapter_with<T: GitHubTransport>(
    config_path: &Path,
    transport: T,
) -> Result<GitHubAdapter<T, Grant, SystemClock, SystemPacer>> {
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
        github_policy(&config),
        GitHubCredential::new(token).map_err(|e| format!("invalid token: {e:?}"))?,
        transport,
        Grant(config.grant_revision),
        SystemClock,
        retry,
        SystemPacer,
    )
    .map_err(|e| format!("invalid configuration: {e:?}").into())
}
fn github_policy(config: &Config) -> GitHubPolicy {
    GitHubPolicy {
        scope: SourceScope {
            source: SourceKind::GitHub,
            id: config.scope_id.clone(),
        },
        organizations: config.organizations.clone(),
        public_users: config.public_users.clone(),
        allowed_owners: config.allowed_owners.clone(),
        repository_ids: config.repository_ids.clone(),
        repositories: config.repositories.clone(),
    }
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

/// The adapter plus retained inputs under its current scope and grant.
fn history(config: &Path, database: &Path) -> Result<(Live, Vec<SyncRecord>)> {
    if !database.exists() {
        return Err("sync database not found; run sync first".into());
    }
    let source = adapter(config)?;
    let store = SyncSqliteStore::open(database).map_err(failed)?;
    let records = store.inputs(&source).map_err(failed)?;
    Ok((source, records))
}

/// Temporary names within this process; the process ID separates concurrent processes.
static TEMP_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Write to a uniquely named, exclusively created file beside the target, then rename it into
/// place: a reader sees only a complete snapshot, and concurrent runs never share a temporary
/// file. The last rename wins. The temporary file is removed on any failure.
pub fn write_atomically(output: &Path, bytes: &[u8]) -> Result<()> {
    use std::{io::Write, sync::atomic::Ordering};
    let Some(name) = output.file_name() else {
        return Err("the output path has no file name".into());
    };
    let (file, partial) = loop {
        let n = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        // Only the file name changes: the parent, valid or not as UTF-8, is left as given.
        let mut temp = name.to_os_string();
        temp.push(format!(".{}.{n}.partial", std::process::id()));
        let partial = output.with_file_name(temp);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)
        {
            Ok(file) => break (file, partial),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let written = (|| -> std::io::Result<()> {
        let mut file = file;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&partial, output)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::write_atomically;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("portfolio-atomic-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn concurrent_writers_each_publish_a_complete_file_and_leave_no_temporaries() {
        let d = dir("concurrent");
        let out = d.join("snapshot.json");
        let payloads: Vec<Vec<u8>> = (0..16u8).map(|i| vec![b'a' + i; 200_000]).collect();
        let watcher = {
            let (out, payloads) = (out.clone(), payloads.clone());
            std::thread::spawn(move || {
                // A reader never sees a partial file: any content read is one whole payload.
                for _ in 0..2000 {
                    if let Ok(seen) = std::fs::read(&out) {
                        assert!(payloads.contains(&seen), "partial or mixed content");
                    }
                }
            })
        };
        let writers: Vec<_> = payloads
            .iter()
            .map(|p| {
                let (out, p) = (out.clone(), p.clone());
                std::thread::spawn(move || write_atomically(&out, &p).unwrap())
            })
            .collect();
        writers.into_iter().for_each(|w| w.join().unwrap());
        watcher.join().unwrap();
        assert!(payloads.contains(&std::fs::read(&out).unwrap()));
        let names: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["snapshot.json"], "no temporary file may remain");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_parent_directory_keeps_the_temporary_beside_the_target() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let base = dir("non-utf8");
        let parent = base.join(OsStr::from_bytes(b"out-\xff\xfe"));
        std::fs::create_dir(&parent).unwrap();
        let out = parent.join("snapshot.json");
        write_atomically(&out, b"complete").unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"complete");
        let names: Vec<_> = std::fs::read_dir(&parent)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["snapshot.json"]);
        // Nothing was created beside the parent under a lossy name.
        let siblings: Vec<_> = std::fs::read_dir(&base)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(siblings.len(), 1);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_failed_publish_removes_its_temporary_and_keeps_the_existing_file() {
        let d = dir("failed");
        // The target is a directory, so the final rename fails.
        let out = d.join("target");
        std::fs::create_dir(&out).unwrap();
        assert!(write_atomically(&out, b"new").is_err());
        let names: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["target"]);
        // A missing parent directory fails before any file exists.
        assert!(write_atomically(&d.join("missing/x.json"), b"x").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}

/// Read open pull requests and issues for every retained, unarchived
/// repository and write a `portfolio-activity-v2` snapshot (GITHUB-ACTIVITY.md).
/// The bool is false when the run stopped early: the caller should exit non-zero.
pub fn activity(config: &Path, database: &Path, output: &Path) -> Result<(Value, bool)> {
    let (source, records) = history(config, database)?;
    let targets = activity::targets(&records).map_err(failed)?;
    let report = source.activity(&targets).map_err(failed)?;
    let binding = source.binding().map_err(failed)?;
    let snapshot = ActivitySnapshot::new(binding, SystemClock.now(), report);
    write_atomically(output, &serde_json::to_vec_pretty(&snapshot)?)?;
    Ok((
        json!({
            "schema_version": activity::SCHEMA_VERSION,
            "contract": activity::CONTRACT,
            "complete": snapshot.complete,
            "observed": snapshot.repositories.len(),
            "unavailable": snapshot.unavailable.len(),
        }),
        snapshot.complete,
    ))
}

/// Read commit, release and pull request metadata for every retained, unarchived repository and
/// write a `portfolio-development-v1` snapshot (GITHUB-DEVELOPMENT.md). The bool is false when
/// the run stopped early: the caller should exit non-zero.
/// With `store_path`, the snapshot is also appended to that separate store (D90) before the output
/// file is written, so a refused store leaves nothing behind.
pub fn development(
    config: &Path,
    database: &Path,
    output: &Path,
    store_path: Option<&Path>,
) -> Result<(Value, bool)> {
    let mut files = vec![
        ("CONFIG", config),
        ("DATABASE", database),
        ("OUTPUT_JSON", output),
    ];
    files.extend(store_path.map(|p| ("HISTORY_DATABASE", p)));
    distinct(&files)?;
    let (source, records) = history(config, database)?;
    let targets = activity::targets(&records).map_err(failed)?;
    let report = source.development(&targets).map_err(failed)?;
    let binding = source.binding().map_err(failed)?;
    let snapshot = DevelopmentSnapshot::new(binding, SystemClock.now(), report);
    let stored = store_path
        .map(|path| {
            DevelopmentSqliteStore::open(path)
                .and_then(|mut store| store.append(&snapshot, &snapshot.binding))
                .map_err(failed)
        })
        .transpose()?;
    write_atomically(output, &serde_json::to_vec_pretty(&snapshot)?)?;
    let mut summary = json!({
        "schema_version": activity_derive::SCHEMA_VERSION,
        "contract": activity_derive::CONTRACT,
        "complete": snapshot.complete,
        "observed": snapshot.repositories.len(),
        "unavailable": snapshot.unavailable.len(),
    });
    if let Some(stored) = stored {
        summary["history_appended"] = stored.into();
    }
    Ok((summary, snapshot.complete))
}

/// Refuse two named files that are the same destination, before anything is opened or written:
/// the output replace would destroy an input or the history.
fn distinct(files: &[(&str, &Path)]) -> Result<()> {
    for (i, (a, pa)) in files.iter().enumerate() {
        for (b, pb) in &files[i + 1..] {
            if same_file(pa, pb) {
                return Err(format!("{a} and {b} are the same file").into());
            }
        }
    }
    Ok(())
}

/// Whether two paths name the same file: spelled differently (`./x`), not created yet, or reached
/// through symlinks, including dangling ones. The parent directory must exist, as for any write.
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((resolve(a), resolve(b)), (Some(a), Some(b)) if a == b)
}

/// Absolute path with the directory and every symlink in the final name followed. A dangling link
/// resolves to the path it points at.
fn resolve(path: &Path) -> Option<std::path::PathBuf> {
    let mut path = path.to_path_buf();
    for _ in 0..40 {
        let parent = path.parent().filter(|d| !d.as_os_str().is_empty());
        let dir = parent.unwrap_or(Path::new(".")).canonicalize().ok()?;
        let full = dir.join(path.file_name()?);
        match std::fs::symlink_metadata(&full) {
            Ok(m) if m.file_type().is_symlink() => path = dir.join(std::fs::read_link(&full).ok()?),
            _ => return Some(full),
        }
    }
    None
}

/// The sync binding (scope, policy, grant revision) the current config would stamp on a snapshot.
///
/// Needs no token (D93): offline commands check stored documents without holding the credential.
pub fn binding(config: &Path) -> Result<String> {
    Ok(bound(config)?.1)
}

/// The configuration's source scope id and its sync binding, read once (D93).
pub fn bound(config: &Path) -> Result<(String, String)> {
    let config: Config = serde_json::from_slice(&std::fs::read(config)?)?;
    if config.grant_revision.is_empty() {
        return Err("grant_revision must not be empty".into());
    }
    let binding = sync_binding(&github_policy(&config), &config.grant_revision);
    Ok((config.scope_id, binding))
}

/// `portfolio-city-v1` document for `web/city/` (contracts/v1/CITY.md),
/// optionally filled from an activity snapshot taken under the same binding.
pub fn city(config: &Path, database: &Path, activity: Option<&Path>) -> Result<Value> {
    let (source, records) = history(config, database)?;
    let mut city = city_view::city(&records, &SystemClock.now()).map_err(failed)?;
    if let Some(path) = activity {
        let snapshot: ActivitySnapshot = serde_json::from_slice(&std::fs::read(path)?)?;
        snapshot
            .verify(&source.binding().map_err(failed)?)
            .map_err(|_| {
                "activity snapshot is for another contract, scope or grant; run activity again"
            })?;
        city = city_view::with_activity(city, &snapshot);
    }
    Ok(serde_json::to_value(city)?)
}

/// Latest authorized metadata per repository from sync history.
pub fn repos(config: &Path, database: &Path) -> Result<Value> {
    let (_, records) = history(config, database)?;
    Ok(json!({
        "schema_version": 1,
        "view": "sync_input_history",
        "note": "Latest retained metadata version per repository under the current scope and grant. History, not a current inventory: a repository missing here may be unsynced, hidden or deleted; run sync and read its status.",
        "repositories": latest_repositories(&records).map_err(failed)?,
    }))
}

/// File name suffix that marks an unreviewed policy draft; no command reads one as a policy (D77).
pub const DRAFT_SUFFIX: &str = ".draft.json";

/// Write a DRAFT local read policy for the current sync history and an extraction file: the
/// source references `publish` would record, listed so the operator can review them. The draft
/// grants nothing: the operator reads it, prunes it and saves the approved list under a name
/// that does not end in `.draft.json` before any command uses it (QUERIES.md, Q24).
pub fn policy(config: &Path, database: &Path, extraction: &Path, output: &Path) -> Result<Value> {
    if !output.to_string_lossy().ends_with(DRAFT_SUFFIX) {
        return Err("the output must be named *.draft.json; review it, then save the approved list under another name".into());
    }
    let scope_id = serde_json::from_slice::<Config>(&std::fs::read(config)?)?.scope_id;
    let extraction = read_extraction(extraction)?;
    let (_, records) = history(config, database)?;
    let mut sources: Vec<SourceRef> = records
        .iter()
        .map(|r| sync_source(&scope_id, r))
        .chain(
            extraction
                .candidates
                .iter()
                .map(|c| candidate_source(&scope_id, c)),
        )
        .collect();
    let mut seen = Vec::new();
    sources.retain(|s| {
        !seen.contains(s) && {
            seen.push(s.clone());
            true
        }
    });
    let partial = PathBuf::from(format!("{}.partial", output.display()));
    std::fs::write(&partial, serde_json::to_vec_pretty(&sources)?)?;
    std::fs::rename(&partial, output)?;
    let listed: Vec<String> = sources
        .iter()
        .map(|s| format!("{} {}", s.record_id, s.locator.as_deref().unwrap_or("")))
        .collect();
    Ok(json!({
        "schema_version": 1,
        "draft": output.display().to_string(),
        "sources": listed,
        "note": "Draft only. Review and prune it, then save the approved list under another name and pass that to publish or the query commands.",
    }))
}

/// Extraction file version written by `extract` (D73). `publish` also reads version 1 files,
/// which carry no `schema_version`.
const EXTRACTION_VERSION: u32 = 2;

/// Extraction result: written by `extract` from live content reads, or supplied by the operator.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Extraction {
    #[serde(default = "version_one")]
    schema_version: u32,
    /// When the content was read (RFC3339).
    retrieved_at: String,
    candidates: Vec<Candidate>,
    /// `(repository_id, gap)` pairs from the extractor.
    gaps: Vec<(String, Gap)>,
}

/// `extract` keys repositories by their decimal GitHub ID; the registry knows them as
/// `repo-gh-<id>`. Convert on the way in so a live extraction attaches; any other ID (such as
/// an operator-written `repo-gh-1`) is left alone.
fn registry_ids(mut extraction: Extraction) -> Extraction {
    let entity = |id: &str| match id.parse::<u64>() {
        Ok(n) if n.to_string() == id => repository_entity_id(n),
        _ => id.to_string(),
    };
    for c in &mut extraction.candidates {
        c.repository_id = entity(&c.repository_id);
    }
    for (repo, _) in &mut extraction.gaps {
        *repo = entity(repo);
    }
    extraction
}

fn read_extraction(path: &Path) -> Result<Extraction> {
    let extraction: Extraction = serde_json::from_slice(&std::fs::read(path)?)?;
    if !(1..=EXTRACTION_VERSION).contains(&extraction.schema_version) {
        return Err(format!(
            "unsupported extraction schema_version {}",
            extraction.schema_version
        )
        .into());
    }
    Ok(extraction)
}

fn version_one() -> u32 {
    1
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
    let extraction = registry_ids(read_extraction(extraction)?);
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

const TOKEN_REJECTED: &str = "GitHub rejected the token (401); extract stopped and wrote no file";

/// Run-scoped credential latch for `extract` (D72). The content adapter reports 401 and 403
/// alike, so the transport records a 401 and refuses every later request with that token.
struct Latch<'a> {
    inner: CurlTransport,
    rejected: &'a Cell<bool>,
}
impl GitHubTransport for Latch<'_> {
    fn get(
        &self,
        request: &MetadataRequest,
        credential: &GitHubCredential,
    ) -> std::result::Result<MetadataResponse, TransportError> {
        if self.rejected.get() {
            return Err(TransportError::Failed);
        }
        let response = self.inner.get(request, credential)?;
        if response.status == 401 {
            self.rejected.set(true);
        }
        Ok(response)
    }
}

/// Read the configured files of every configured repository through the content adapter and
/// write the file `publish` reads. Per repository the branch is resolved once and the commit
/// pinned for the whole read. The bool is false when a read was denied, unavailable or failed
/// its hash check: the gaps are in the file either way and the caller should exit 2.
pub fn extract(config: &Path, output: &Path) -> Result<(Value, bool)> {
    let parsed: Config = serde_json::from_slice(&std::fs::read(config)?)?;
    if parsed.content.is_empty() {
        return Err("config has no `content` section; nothing to extract".into());
    }
    // A config error exits before any request (EXTRACT-CLI.md, D72), so check every route first.
    for (route, content) in &parsed.content {
        if !parsed.repositories.contains_key(route) {
            return Err(format!("content route {route} is not in `repositories`").into());
        }
        if !safe_branch(&content.branch) {
            return Err(format!("content route {route} has an unsafe branch name").into());
        }
    }
    let rejected = Cell::new(false);
    let latch = Latch {
        inner: transport(),
        rejected: &rejected,
    };
    let source = adapter_with(config, latch)?;
    let scope = SourceScope {
        source: SourceKind::GitHub,
        id: parsed.scope_id.clone(),
    };
    let (mut candidates, mut gaps, mut pinned) = (Vec::new(), Vec::new(), BTreeMap::new());
    let mut complete = true;
    for (route, content) in &parsed.content {
        let id = parsed
            .repositories
            .get(route)
            .ok_or_else(|| format!("content route {route} is not in `repositories`"))?
            .to_string();
        let commit = match source.resolve_branch(&id, &content.branch) {
            Ok(commit) => commit,
            Err(_) if rejected.get() => return Err(TOKEN_REJECTED.into()),
            Err(error) => {
                complete = false;
                let kind = match error {
                    SourceReadError::Unauthorized => GapKind::Denied,
                    _ => GapKind::Unavailable,
                };
                let path = format!("refs/heads/{}", content.branch);
                gaps.push((
                    id,
                    Gap {
                        path,
                        line: None,
                        kind,
                    },
                ));
                continue;
            }
        };
        let limits = Limits {
            max_files: content.max_files,
            max_bytes_per_file: content.max_bytes_per_file,
        };
        let found = extract_repository(&source, &scope, &id, &commit, &content.paths, limits);
        if rejected.get() {
            return Err(TOKEN_REJECTED.into());
        }
        complete &= !found.gaps.iter().any(|g| g.kind.is_failure());
        candidates.extend(found.candidates);
        gaps.extend(found.gaps.into_iter().map(|g| (id.clone(), g)));
        pinned.insert(route.clone(), commit);
    }
    let extraction = Extraction {
        schema_version: EXTRACTION_VERSION,
        retrieved_at: SystemClock.now(),
        candidates,
        gaps,
    };
    // Write beside the target, then rename: `publish` never reads a partial file.
    let partial = PathBuf::from(format!("{}.partial", output.display()));
    std::fs::write(&partial, serde_json::to_vec_pretty(&extraction)?)?;
    std::fs::rename(&partial, output)?;
    Ok((
        json!({
            "schema_version": EXTRACTION_VERSION,
            "complete": complete,
            "pinned_commits": pinned,
            "candidates": extraction.candidates.len(),
            "gaps": extraction.gaps.len(),
        }),
        complete,
    ))
}
