//! Read-only `portfolio-city-v2` projection: one building per repository.
//!
//! Every activity field is `Option`: `None` means *not observed*, never zero.
//! `pushed_at` comes from retained sync rows; pull request, issue,
//! CI, review and author fields come from an activity snapshot when one is
//! supplied (D68). Activity carries its own observation
//! time, distinct from metadata sync and document generation (D10). See
//! `contracts/v1/CITY.md`.
use crate::{
    activity::ActivitySnapshot,
    sync::SyncRecord,
    sync_view::{latest_repositories, RepositoryView},
};
use portfolio_domain::{registry::Instant, source::SourceReadError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Contract identifier carried in every document.
pub const CONTRACT: &str = "portfolio-city-v2";
/// `schema_version` carried with [`CONTRACT`].
pub const SCHEMA_VERSION: u32 = 2;

/// Observed combined check state of the default branch.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CiState {
    Passing,
    Failing,
    Pending,
}

/// Open pull requests by observed review state.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewCounts {
    pub awaiting_review: u64,
    pub changes_requested: u64,
    pub approved: u64,
}

/// Observed author of open pull requests. Login and account type only: no
/// agent identity is inferred from branch names or trailers (D10, Q19).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Author {
    pub login: String,
    /// GitHub account type as observed, e.g. `User` or `Bot`.
    pub account_type: String,
    pub open_pr_count: u64,
}

/// One repository as the city view draws it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Building {
    pub id: u64,
    pub full_name: String,
    pub private: bool,
    pub archived: bool,
    pub fork: bool,
    /// When the repository metadata was synced.
    pub retrieved_at: String,
    /// Last push as GitHub reported it. Metadata only: not development activity.
    pub pushed_at: Option<String>,
    /// When the activity fields below were read; `None` with them.
    pub activity_retrieved_at: Option<String>,
    pub open_pr_count: Option<u64>,
    /// Never GitHub's `open_issues_count`, which also counts pull requests.
    pub open_issue_count: Option<u64>,
    pub ci_state: Option<CiState>,
    pub review: Option<ReviewCounts>,
    pub authors: Option<Vec<Author>>,
}

/// The whole document, ordered by repository ID.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct City {
    pub schema_version: u32,
    pub contract: String,
    pub generated_at: String,
    /// `generated_at` of the merged activity snapshot; `None` without one.
    pub activity_generated_at: Option<String>,
    pub note: String,
    pub repositories: Vec<Building>,
}

/// Project the newest retained version of each repository into a city.
/// Like `latest_repositories`, this is history, not a current inventory.
pub fn city(records: &[SyncRecord], generated_at: &str) -> Result<City, SourceReadError> {
    let raw: BTreeMap<_, _> = records
        .iter()
        .map(|r| {
            (
                (r.id, r.retrieved_at.as_str(), r.content_sha256.as_str()),
                r.raw_json.as_str(),
            )
        })
        .collect();
    let repositories = latest_repositories(records)?
        .into_iter()
        .map(|view| {
            let key = (
                view.id,
                view.retrieved_at.as_str(),
                view.content_sha256.as_str(),
            );
            let pushed_at = raw.get(&key).and_then(|json| pushed_at(json));
            building(view, pushed_at)
        })
        .collect();
    Ok(City {
        schema_version: SCHEMA_VERSION,
        contract: CONTRACT.into(),
        generated_at: generated_at.into(),
        activity_generated_at: None,
        note: "Latest retained metadata per repository under the current scope and grant. \
               null means not observed, never zero. History, not a current inventory."
            .into(),
        repositories,
    })
}

/// Fill pull request, issue, author, CI and review fields, with their observation times,
/// from a verified snapshot. Repositories the snapshot did not observe keep `None`.
pub fn with_activity(mut city: City, snapshot: &ActivitySnapshot) -> City {
    city.activity_generated_at = Some(snapshot.generated_at.clone());
    let observed: BTreeMap<_, _> = snapshot.repositories.iter().map(|a| (a.id, a)).collect();
    for building in &mut city.repositories {
        let Some(activity) = observed.get(&building.id) else {
            continue;
        };
        building.activity_retrieved_at = Some(activity.retrieved_at.clone());
        building.open_pr_count = Some(activity.open_pr_count);
        building.open_issue_count = Some(activity.open_issue_count);
        building.authors = Some(activity.authors.clone());
        building.ci_state = activity.ci_state;
        building.review = activity.review.clone();
    }
    city
}

/// Only an RFC 3339 time is copied; anything else is not observed.
fn pushed_at(raw_json: &str) -> Option<String> {
    let row: Value = serde_json::from_str(raw_json).ok()?;
    let at = row["pushed_at"].as_str()?;
    Instant::parse(at).ok().map(|_| at.to_owned())
}

fn building(view: RepositoryView, pushed_at: Option<String>) -> Building {
    Building {
        id: view.id,
        full_name: view.full_name,
        private: view.private,
        archived: view.archived,
        fork: view.fork,
        retrieved_at: view.retrieved_at,
        pushed_at,
        activity_retrieved_at: None,
        open_pr_count: None,
        open_issue_count: None,
        ci_state: None,
        review: None,
        authors: None,
    }
}
