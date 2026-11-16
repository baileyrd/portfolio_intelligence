//! Read-only GitHub activity snapshot (`portfolio-activity-v2`): open pull
//! requests and issues per repository, the default branch's check state and
//! the review state of the open pull requests. See `contracts/v1/GITHUB-ACTIVITY.md`.
use crate::{
    city_view::{Author, CiState, ReviewCounts},
    sync::SyncRecord,
    sync_view::latest_repositories,
};
use portfolio_domain::source::SourceReadError;
use serde::{Deserialize, Serialize};

/// Contract identifier carried in every snapshot.
pub const CONTRACT: &str = "portfolio-activity-v2";
/// `schema_version` carried with [`CONTRACT`].
pub const SCHEMA_VERSION: u32 = 2;

/// A repository to read, as last observed by metadata sync.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepositoryRef {
    pub id: u64,
    pub owner: String,
    pub name: String,
}

/// Open work observed for one repository in one read.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryActivity {
    pub id: u64,
    pub retrieved_at: String,
    pub open_pr_count: u64,
    /// Open issues that are not pull requests.
    pub open_issue_count: u64,
    /// Observed authors of the open pull requests, ordered by login.
    pub authors: Vec<Author>,
    /// Check runs on the default branch head; `None` when there are none or
    /// they could not be read. Never inferred.
    pub ci_state: Option<CiState>,
    /// Open pull requests by latest review; `None` when any could not be read.
    pub review: Option<ReviewCounts>,
}

/// Outcome of one activity read across the requested repositories.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ActivityReport {
    pub observed: Vec<RepositoryActivity>,
    /// Requested but not observed: inaccessible, renamed, inconsistent or not
    /// reached. Never a claim that the repository has no open work.
    pub unavailable: Vec<u64>,
    /// False when the run stopped early (rate limit, outage, cancellation).
    pub complete: bool,
}

/// Reads open pull requests and issues through an authorized adapter.
pub trait GitHubActivityPort {
    fn activity(&self, repositories: &[RepositoryRef]) -> Result<ActivityReport, SourceReadError>;
}

/// The persisted document. `binding` ties it to the scope and grant it was
/// read under, so it is never shown after either changes (D38).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivitySnapshot {
    pub schema_version: u32,
    pub contract: String,
    pub binding: String,
    pub generated_at: String,
    pub complete: bool,
    pub repositories: Vec<RepositoryActivity>,
    pub unavailable: Vec<u64>,
}

impl ActivitySnapshot {
    pub fn new(binding: String, generated_at: String, report: ActivityReport) -> Self {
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

/// Repositories worth reading: the newest retained version of each, archived
/// ones excluded because their issues and pull requests are frozen.
pub fn targets(records: &[SyncRecord]) -> Result<Vec<RepositoryRef>, SourceReadError> {
    latest_repositories(records)?
        .into_iter()
        .filter(|view| !view.archived)
        .map(|view| {
            let (owner, name) = view
                .full_name
                .split_once('/')
                .ok_or(SourceReadError::Unavailable)?;
            Ok(RepositoryRef {
                id: view.id,
                owner: owner.into(),
                name: name.into(),
            })
        })
        .collect()
}
