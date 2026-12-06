//! Activity observations, project-link candidates and dormancy candidates (#1026, M2.4; D83).
//!
//! Pure and deterministic over bounded per-repository metadata. No network, no registry write: every
//! output is advisory and cites its inputs (D1, D9, D10). `pushed_at` is metadata, never work.
use crate::{activity::RepositoryRef, knowledge_candidates::KnownEntity, registry::RegistryView};
use portfolio_domain::{
    initiative::normalize,
    knowledge::sha256_hex,
    memory::epoch_seconds,
    registry::{ActivityKind, EntityKind},
    source::SourceReadError,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Analyzer identity and version of the rules below.
pub const ANALYZER: &str = "activity-derive/1";
/// Default inactivity window in days; callers may override.
pub const DEFAULT_WINDOW_DAYS: u32 = 180;
const DAY: i64 = 86_400;

/// Who did something, as GitHub reported it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub login: String,
    pub account_type: String,
}

impl Actor {
    /// A bot by account type or `[bot]` login suffix; either signal is enough.
    pub fn is_bot(&self) -> bool {
        self.account_type.eq_ignore_ascii_case("bot") || self.login.ends_with("[bot]")
    }
}

/// One dated commit, release or pull request. `actor` is `None` when the account is unknown
/// (deleted, unattributed): such an event is never counted as work.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub at: String,
    pub actor: Option<Actor>,
}

/// A bounded read of one source. `Unavailable` is not "no events".
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Read {
    Observed(Vec<Event>),
    Unavailable,
}

/// Bounded metadata for one repository, as read by an authorized adapter.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RepoInput {
    pub id: u64,
    pub full_name: String,
    pub archived: bool,
    pub fork: bool,
    pub pushed_at: Option<String>,
    pub commits: Read,
    pub releases: Read,
    pub pull_requests: Read,
}

/// Outcome of one development read across the requested repositories.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DevelopmentReport {
    pub observed: Vec<RepoInput>,
    /// Requested but not observed: inaccessible, renamed, inconsistent or not reached.
    pub unavailable: Vec<u64>,
    /// False when the run stopped early (rate limit, outage, cancellation).
    pub complete: bool,
}

/// Reads bounded commit, release and pull request metadata through an authorized adapter.
pub trait GitHubDevelopmentPort {
    fn development(
        &self,
        repositories: &[RepositoryRef],
    ) -> Result<DevelopmentReport, SourceReadError>;
}

/// Contract identifier carried in every development snapshot.
pub const CONTRACT: &str = "portfolio-development-v1";
/// `schema_version` carried with [`CONTRACT`].
pub const SCHEMA_VERSION: u32 = 1;

/// The persisted document. `binding` ties it to the scope and grant it was read under, so it is
/// never used after either changes (D38).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DevelopmentSnapshot {
    pub schema_version: u32,
    pub contract: String,
    pub binding: String,
    pub generated_at: String,
    pub complete: bool,
    pub repositories: Vec<RepoInput>,
    pub unavailable: Vec<u64>,
}

impl DevelopmentSnapshot {
    pub fn new(binding: String, generated_at: String, report: DevelopmentReport) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            contract: CONTRACT.into(),
            binding,
            generated_at,
            complete: report.complete,
            repositories: report.observed,
            unavailable: report.unavailable,
        }
    }

    /// SHA-256 of the compact JSON: the snapshot's identity in derived output and in history.
    pub fn sha256(&self) -> Result<String, serde_json::Error> {
        serde_json::to_vec(self).map(|b| sha256_hex(&b))
    }

    /// Reject another contract, version, scope or grant.
    pub fn verify(&self, binding: &str) -> Result<(), SourceReadError> {
        if self.schema_version != SCHEMA_VERSION || self.contract != CONTRACT {
            return Err(SourceReadError::UnsupportedVersion);
        }
        if self.binding != binding {
            return Err(SourceReadError::Unauthorized);
        }
        Ok(())
    }
}

/// Caller configuration. `window_days` is the inactivity window for dormancy candidates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Config {
    pub window_days: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            window_days: DEFAULT_WINDOW_DAYS,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    Archived,
    Fork,
    /// More than one known project matches this repository.
    SharedRepository,
    /// This project matches more than one repository.
    MultipleRepositories,
}

/// One derived observation per repository, typed by the registry's [`ActivityKind`].
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Observation {
    pub repo_id: u64,
    pub kind: ActivityKind,
    /// Newest non-bot event for `MeaningfulWork`, `pushed_at` for `Metadata`, else `None`.
    pub occurred_at: Option<String>,
    pub description: String,
    /// True when commits, releases and pull requests were all read.
    pub complete: bool,
    pub flags: Vec<Flag>,
}

/// The only label: a name match, never verified, never a score (D49).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    UnverifiedNameMatch,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct LinkCandidate {
    pub id: String,
    pub repo_id: u64,
    pub project_id: String,
    pub label: Label,
    pub flags: Vec<Flag>,
    /// What a reviewer can open to check: the repository and the registry entity.
    pub evidence: Vec<String>,
}

/// Observed inactivity, not abandonment: the owner decides lifecycle (D10).
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct DormancyCandidate {
    pub repo_id: u64,
    pub last_work_at: String,
    pub idle_days: u64,
    pub window_days: u32,
    pub flags: Vec<Flag>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct Derived {
    /// Each list is ordered by repository ID (then project ID).
    pub observations: Vec<Observation>,
    pub links: Vec<LinkCandidate>,
    pub dormancy: Vec<DormancyCandidate>,
}

#[derive(Debug, Eq, PartialEq)]
pub enum DeriveError {
    /// `now` is not an RFC 3339 timestamp.
    BadNow,
    /// A zero window would make every repository dormant.
    ZeroWindow,
    /// The same repository ID appears twice.
    DuplicateRepo(u64),
    /// A source holds a full page or more: the contract marks those `Unavailable`, so the snapshot
    /// was not produced by `development`.
    OverBound(u64),
    /// The snapshot could not be serialized to hash.
    Unserializable,
}

/// Rows per source request; a source this full is `Unavailable` in a genuine snapshot.
pub const SOURCE_BOUND: usize = 100;

fn sources(r: &RepoInput) -> [&Read; 3] {
    [&r.commits, &r.releases, &r.pull_requests]
}

/// Newest non-bot event and its epoch; `None` when no event counts. An event with an unparseable
/// date makes the history untrustworthy, reported as `Err`.
fn newest_work(r: &RepoInput) -> Result<Option<(i64, &str)>, ()> {
    let mut best: Option<(i64, &str)> = None;
    for read in sources(r) {
        let Read::Observed(events) = read else {
            continue;
        };
        for e in events {
            let t = epoch_seconds(&e.at).ok_or(())?;
            let counts = e.actor.as_ref().is_some_and(|a| !a.is_bot());
            if counts && best.is_none_or(|(b, _)| t > b) {
                best = Some((t, &e.at));
            }
        }
    }
    Ok(best)
}

/// Newest event of any actor (dates already validated by `newest_work`).
fn newest_event(r: &RepoInput) -> Option<&str> {
    sources(r)
        .into_iter()
        .filter_map(|s| {
            if let Read::Observed(e) = s {
                Some(e)
            } else {
                None
            }
        })
        .flatten()
        .filter_map(|e| Some((epoch_seconds(&e.at)?, e.at.as_str())))
        .max()
        .map(|(_, at)| at)
}

fn flags_of(r: &RepoInput) -> Vec<Flag> {
    let mut f = Vec::new();
    if r.archived {
        f.push(Flag::Archived);
    }
    if r.fork {
        f.push(Flag::Fork);
    }
    f
}

fn observe(r: &RepoInput) -> (Observation, Option<i64>) {
    let complete = sources(r).iter().all(|s| matches!(s, Read::Observed(_)));
    let make = |kind, occurred_at: Option<String>, description: &str| Observation {
        repo_id: r.id,
        kind,
        occurred_at,
        description: description.into(),
        complete,
        flags: flags_of(r),
    };
    let Ok(work) = newest_work(r) else {
        return (
            make(ActivityKind::Unknown, None, "an event date did not parse"),
            None,
        );
    };
    if let Some((t, at)) = work {
        let o = make(
            ActivityKind::MeaningfulWork,
            Some(at.into()),
            "newest non-bot commit, release or pull request",
        );
        return (o, Some(t));
    }
    match r
        .pushed_at
        .as_deref()
        .filter(|p| epoch_seconds(p).is_some())
    {
        Some(p) => (
            make(
                ActivityKind::Metadata,
                Some(p.into()),
                "pushed_at only; no non-bot development observed",
            ),
            None,
        ),
        None => match newest_event(r) {
            Some(at) => (
                make(
                    ActivityKind::Metadata,
                    Some(at.into()),
                    "bot-only or unattributed events; no non-bot development observed",
                ),
                None,
            ),
            None => (
                make(
                    ActivityKind::Unknown,
                    None,
                    "no development event and no usable pushed_at",
                ),
                None,
            ),
        },
    }
}

fn links(repos: &[RepoInput], known: &[KnownEntity]) -> Vec<LinkCandidate> {
    let mut pairs: Vec<(&RepoInput, &KnownEntity)> = Vec::new();
    for r in repos {
        let name = r.full_name.rsplit('/').next().unwrap_or(&r.full_name);
        let (short, full) = (normalize(name), normalize(&r.full_name));
        pairs.extend(known.iter().filter_map(|k| {
            let n = normalize(&k.name);
            (!n.is_empty() && (n == short || n == full)).then_some((r, k))
        }));
    }
    let mut per_repo: BTreeMap<u64, usize> = BTreeMap::new();
    let mut per_project: BTreeMap<&str, usize> = BTreeMap::new();
    for (r, k) in &pairs {
        *per_repo.entry(r.id).or_default() += 1;
        *per_project.entry(&k.id).or_default() += 1;
    }
    let mut out: Vec<LinkCandidate> = pairs
        .into_iter()
        .map(|(r, k)| {
            let mut flags = flags_of(r);
            if per_repo[&r.id] > 1 {
                flags.push(Flag::SharedRepository);
            }
            if per_project[k.id.as_str()] > 1 {
                flags.push(Flag::MultipleRepositories);
            }
            LinkCandidate {
                id: sha256_hex(format!("{ANALYZER}\n{}\n{}", r.id, k.id).as_bytes()),
                repo_id: r.id,
                project_id: k.id.clone(),
                label: Label::UnverifiedNameMatch,
                flags,
                evidence: vec![
                    format!("github:repository:{}", r.id),
                    format!("registry:entity:{}", k.id),
                ],
            }
        })
        .collect();
    out.sort_by(|a, b| (a.repo_id, &a.project_id).cmp(&(b.repo_id, &b.project_id)));
    out
}

/// Derive observations, link candidates and dormancy candidates for `repos` at `now`.
///
/// Dormancy needs a real `MeaningfulWork` date, every source read (an unread source may hold newer
/// work) and an unarchived repository. `pushed_at`, `Metadata` and `Unknown` never produce it.
pub fn derive(
    repos: &[RepoInput],
    known: &[KnownEntity],
    config: Config,
    now: &str,
) -> Result<Derived, DeriveError> {
    let now = epoch_seconds(now).ok_or(DeriveError::BadNow)?;
    if config.window_days == 0 {
        return Err(DeriveError::ZeroWindow);
    }
    let mut sorted: Vec<&RepoInput> = repos.iter().collect();
    sorted.sort_by_key(|r| r.id);
    if let Some(w) = sorted.windows(2).find(|w| w[0].id == w[1].id) {
        return Err(DeriveError::DuplicateRepo(w[0].id));
    }
    let mut d = Derived::default();
    for r in &sorted {
        let (o, work) = observe(r);
        if let (Some(t), true, false) = (work, o.complete, r.archived) {
            let idle = (now - t).max(0) / DAY;
            if idle as u64 >= u64::from(config.window_days) {
                d.dormancy.push(DormancyCandidate {
                    repo_id: r.id,
                    last_work_at: o.occurred_at.clone().unwrap_or_default(),
                    idle_days: idle as u64,
                    window_days: config.window_days,
                    flags: o.flags.clone(),
                });
            }
        }
        d.observations.push(o);
    }
    d.links = links(repos, known);
    Ok(d)
}

/// Contract identifier of the derived document.
pub const DERIVED_CONTRACT: &str = "portfolio-development-derived-v1";

/// The derive command's output: advisory candidates and the inputs that shaped them.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DerivedDocument {
    pub schema_version: u32,
    pub contract: String,
    pub analyzer: String,
    /// Always true: nothing here is a lifecycle, mapping or classification decision (D1, D9).
    pub advisory: bool,
    pub now: String,
    pub window_days: u32,
    pub snapshot_generated_at: String,
    /// Binding the snapshot was read under (scope and grant revision).
    pub source_binding: String,
    /// SHA-256 of the snapshot's compact JSON, identifying exactly what was derived from.
    pub snapshot_sha256: String,
    /// False when the source snapshot stopped early.
    pub complete: bool,
    /// Repositories requested but not observed; never read as inactive.
    pub unavailable: Vec<u64>,
    #[serde(flatten)]
    pub derived: Derived,
}

impl DerivedDocument {
    /// The one check every reader of a derived file applies: this contract, schema 1, advisory.
    pub fn check_supported(&self) -> std::result::Result<(), &'static str> {
        if self.contract != DERIVED_CONTRACT || self.schema_version != 1 || !self.advisory {
            return Err("unsupported derived activity document");
        }
        Ok(())
    }
}

/// Visible projects and repositories as link targets. The caller supplies a view built under the
/// current grant, so nothing hidden can be named (D43).
pub fn known_entities(view: &RegistryView) -> Vec<KnownEntity> {
    view.entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Project | EntityKind::Repository))
        .map(|e| KnownEntity {
            id: e.id.clone(),
            name: e.label.clone(),
        })
        .collect()
}

/// Derive from a verified snapshot. Verification of the binding is the caller's: this takes the
/// document as already accepted.
pub fn derive_snapshot(
    snapshot: &DevelopmentSnapshot,
    known: &[KnownEntity],
    config: Config,
    now: &str,
) -> Result<DerivedDocument, DeriveError> {
    for r in &snapshot.repositories {
        if sources(r)
            .iter()
            .any(|s| matches!(s, Read::Observed(e) if e.len() >= SOURCE_BOUND))
        {
            return Err(DeriveError::OverBound(r.id));
        }
    }
    let snapshot_sha256 = snapshot.sha256().map_err(|_| DeriveError::Unserializable)?;
    Ok(DerivedDocument {
        schema_version: 1,
        contract: DERIVED_CONTRACT.into(),
        analyzer: ANALYZER.into(),
        advisory: true,
        now: now.into(),
        window_days: config.window_days,
        snapshot_generated_at: snapshot.generated_at.clone(),
        source_binding: snapshot.binding.clone(),
        snapshot_sha256,
        complete: snapshot.complete,
        unavailable: snapshot.unavailable.clone(),
        derived: derive(&snapshot.repositories, known, config, now)?,
    })
}
