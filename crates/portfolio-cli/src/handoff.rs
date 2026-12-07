//! `recommend`, `propose` and `proposals`: advisory output for one candidate pair, and its local
//! append-only record (#1040, #1041, D97). Nothing here approves or applies anything.
use portfolio_adapters::handoff_store::HandoffSqliteStore;
use portfolio_app::dossier::DossierPolicy;
use portfolio_app::handoff::outcome_for;
use portfolio_app::overlap::CandidatePolicy;
use portfolio_app::recommendation::recommendation_for;
use portfolio_domain::content::Candidate;
use portfolio_domain::dossier::OwnerDecision;
use portfolio_domain::handoff::Record;
use portfolio_domain::overlap::RepoFacts;
use portfolio_domain::Result;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;

/// Operator-approved read policy: readable repositories and commits whose evidence is stale.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePolicy {
    repositories: BTreeSet<String>,
    #[serde(default)]
    stale_commits: BTreeSet<String>,
}
impl FilePolicy {
    fn readable(&self, repository: &str) -> bool {
        self.repositories.contains(repository)
    }
}
impl CandidatePolicy for FilePolicy {
    fn can_read(&self, c: &Candidate) -> bool {
        self.readable(&c.repository_id)
    }
    fn is_stale(&self, c: &Candidate) -> bool {
        self.stale_commits.contains(&c.evidence.commit)
    }
    fn can_read_facts(&self, f: &RepoFacts) -> bool {
        self.readable(&f.repository_id)
    }
}
impl DossierPolicy for FilePolicy {
    fn can_read_decision(&self, d: &OwnerDecision) -> bool {
        d.repositories.iter().all(|r| self.readable(r))
    }
}

fn load<T: DeserializeOwned>(path: &str) -> Result<T> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

/// The four caller-supplied files every pair command reads. Discovery data is evidence only.
struct Inputs {
    candidates: Vec<Candidate>,
    facts: Vec<RepoFacts>,
    decisions: Vec<OwnerDecision>,
    policy: FilePolicy,
}
impl Inputs {
    fn load(args: &[String]) -> Result<Self> {
        Ok(Self {
            candidates: load(&args[0])?,
            facts: load(&args[1])?,
            decisions: load(&args[2])?,
            policy: load(&args[3])?,
        })
    }
}

/// A denied, unknown or unmatched pair all look the same (C4).
fn not_found() -> (Value, i32) {
    (json!({"schema_version":1,"found":false}), 2)
}

/// `recommend CANDIDATES FACTS DECISIONS POLICY CONTRACT_A CONTRACT_B` (args after the command).
pub fn recommend(args: &[String]) -> Result<(Value, i32)> {
    let i = Inputs::load(args)?;
    let found = recommendation_for(
        &i.candidates,
        &i.facts,
        &i.decisions,
        &i.policy,
        (&args[4], &args[5]),
    );
    Ok(match found {
        Some(r) => (serde_json::to_value(r)?, 0),
        None => not_found(),
    })
}

/// `propose CANDIDATES FACTS DECISIONS POLICY CONTRACT_A CONTRACT_B OWNER_SYSTEM DATABASE`.
/// A proposal exits 0, a refusal 2; both are appended as evidence.
pub fn propose(args: &[String]) -> Result<(Value, i32)> {
    let i = Inputs::load(args)?;
    let Some(outcome) = outcome_for(
        &i.candidates,
        &i.facts,
        &i.decisions,
        &i.policy,
        (&args[4], &args[5]),
        &args[6],
    ) else {
        return Ok(not_found());
    };
    let stored = HandoffSqliteStore::open(Path::new(&args[7]))
        .map_err(|_| "handoff database is unavailable or not a handoff history")?
        .append(&outcome.record, &outcome.repositories)
        .map_err(|_| "cannot append to the handoff database")?;
    let code = if matches!(outcome.record, Record::Proposal(_)) {
        0
    } else {
        2
    };
    let mut out = serde_json::to_value(&outcome.record)?;
    out["stored"] = json!(stored);
    out["schema_version"] = json!(1);
    Ok((out, code))
}

/// `proposals DATABASE POLICY_JSON`: stored records whose repositories the current policy still
/// allows, newest first. Hidden records leave no ids and no counts (D43).
/// Records for the workbench (U4): the handoff history, cut to the repositories the policy lists now.
/// Read-only; a database that is missing is an error, never created.
pub fn list(path: &Path, repositories: &[String]) -> Result<Vec<Value>> {
    if !path.is_file() {
        return Err("handoff database is unavailable".into());
    }
    let records = HandoffSqliteStore::open_existing(path)
        .map_err(|_| "handoff database is unavailable or not a handoff history")?
        .list(&|r| repositories.iter().any(|g| g == r))
        .map_err(|_| "handoff database failed an integrity check")?;
    Ok(records
        .iter()
        .map(serde_json::to_value)
        .collect::<std::result::Result<_, _>>()?)
}

pub fn proposals(args: &[String]) -> Result<Value> {
    let policy: FilePolicy = load(&args[1])?;
    let records = HandoffSqliteStore::open_existing(Path::new(&args[0]))
        .map_err(|_| "handoff database is unavailable or not a handoff history")?
        .list(&|r| policy.readable(r))
        .map_err(|_| "handoff database failed an integrity check")?;
    Ok(json!({"schema_version":1,"records":records}))
}
