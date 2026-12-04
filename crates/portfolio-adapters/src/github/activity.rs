//! Read-only open pull request and issue counts (GITHUB-ACTIVITY v1, D68).
//!
//! GET routes per repository, all under the allowlisted owner/name:
//! `/repos/{owner}/{name}` proves the name still belongs to the expected ID,
//! `.../issues?state=open` lists open issues and pull requests,
//! `.../commits/HEAD/check-runs` reads the default branch's checks, and
//! `.../pulls/{number}/reviews` reads each open pull request's reviews.
//! Pages are requested by number; no response supplies a URL. The only
//! response value used in a path is a pull request number, as an integer.
use super::*;
use portfolio_app::{
    activity::{ActivityReport, GitHubActivityPort, RepositoryActivity, RepositoryRef},
    city_view::{Author, CiState, ReviewCounts},
};

/// 100 rows per page: at most 1000 open items are counted per repository.
const MAX_ACTIVITY_PAGES: u32 = 10;
/// Reviews cost one request per open pull request; beyond this, not observed.
const MAX_REVIEWED_PULLS: usize = 100;

/// Combined state of one page of check runs. `None` when there are none,
/// there are more than one page, or any run has a status or conclusion this
/// code does not know: an unknown state is never read as passing.
fn ci_state(body: &Value) -> Option<CiState> {
    let runs = body["check_runs"].as_array()?;
    if runs.is_empty() || body["total_count"].as_u64()? != runs.len() as u64 {
        return None;
    }
    let mut state = CiState::Passing;
    for run in runs {
        let outcome = match (run["status"].as_str()?, run["conclusion"].as_str()) {
            ("completed", Some("success" | "neutral" | "skipped")) => CiState::Passing,
            (
                "completed",
                Some("failure" | "timed_out" | "cancelled" | "action_required" | "startup_failure"),
            ) => CiState::Failing,
            ("queued" | "in_progress" | "waiting" | "requested" | "pending", _) => CiState::Pending,
            _ => return None,
        };
        state = match (state, outcome) {
            (CiState::Failing, _) | (_, CiState::Failing) => CiState::Failing,
            (CiState::Pending, _) | (_, CiState::Pending) => CiState::Pending,
            _ => CiState::Passing,
        };
    }
    Some(state)
}

/// How one pull request stands, from each reviewer's latest decisive review.
#[derive(Clone, Copy)]
enum Verdict {
    Awaiting,
    ChangesRequested,
    Approved,
}
/// Reviews arrive oldest first. Comments and pending drafts decide nothing;
/// a dismissal withdraws that reviewer's earlier decision. A decisive review
/// without a positive reviewer ID (a deleted account, a missing or malformed
/// `user`) makes the verdict unknown: it cannot be told apart from any other
/// reviewer. This is the latest observed reviews, not GitHub's
/// branch-protection review decision.
fn verdict(reviews: &Value) -> Option<Verdict> {
    let reviews = reviews.as_array()?;
    // A full page may be followed by more: not observed, never guessed.
    if reviews.len() >= 100 {
        return None;
    }
    let mut latest: BTreeMap<u64, bool> = BTreeMap::new();
    for review in reviews {
        let approved = match review["state"].as_str()? {
            "APPROVED" => Some(true),
            "CHANGES_REQUESTED" => Some(false),
            "DISMISSED" => None,
            "COMMENTED" | "PENDING" => continue,
            _ => return None,
        };
        let reviewer = review["user"]["id"].as_u64().filter(|id| *id > 0)?;
        match approved {
            Some(approved) => latest.insert(reviewer, approved),
            None => latest.remove(&reviewer),
        };
    }
    Some(if latest.values().any(|approved| !approved) {
        Verdict::ChangesRequested
    } else if latest.is_empty() {
        Verdict::Awaiting
    } else {
        Verdict::Approved
    })
}

pub(super) fn login(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'[' | b']'))
}
pub(super) fn account_type(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Count open items. `None` when any row is not shaped like an issue, or an
/// issue number is missing or repeats: page-number paging during concurrent
/// opens and closes can repeat one item and skip another while the total
/// still matches GitHub's count.
fn tally(id: u64, items: &[Value], retrieved_at: String) -> Option<(RepositoryActivity, Vec<u64>)> {
    let mut authors: BTreeMap<(String, String), u64> = BTreeMap::new();
    let mut numbers = BTreeSet::new();
    let (mut pulls, mut issues) = (Vec::new(), 0);
    for item in items {
        let item = item.as_object()?;
        let number = item.get("number")?.as_u64().filter(|n| *n > 0)?;
        if !numbers.insert(number) {
            return None;
        }
        if item.get("pull_request").is_none_or(Value::is_null) {
            issues += 1;
            continue;
        }
        pulls.push(number);
        // A deleted account leaves `user: null`: counted, but no author observed.
        let user = match item.get("user") {
            None | Some(Value::Null) => continue,
            Some(user) => user,
        };
        let (name, kind) = (user["login"].as_str()?, user["type"].as_str()?);
        if !login(name) || !account_type(kind) {
            return None;
        }
        *authors.entry((name.into(), kind.into())).or_default() += 1;
    }
    let activity = RepositoryActivity {
        id,
        retrieved_at,
        open_pr_count: pulls.len() as u64,
        open_issue_count: issues,
        ci_state: None,
        review: None,
        authors: authors
            .into_iter()
            .map(|((login, account_type), open_pr_count)| Author {
                login,
                account_type,
                open_pr_count,
            })
            .collect(),
    };
    Some((activity, pulls))
}

impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer>
    GitHubAdapter<T, A, C, P>
{
    pub(super) fn allowlisted(&self, repo: &RepositoryRef) -> bool {
        self.policy.repository_ids.contains(&repo.id)
            && self
                .policy
                .allowed_owners
                .contains(&repo.owner.to_ascii_lowercase())
            && plain(&repo.owner)
            && plain(&repo.name)
    }

    /// `Ok(None)`: this repository cannot be read (denied, moved, malformed).
    /// `Err`: stop. 401 is `Unauthorized`; an interruption is `Unavailable`.
    pub(super) fn observed_json(
        &self,
        path: &str,
        revision: &str,
    ) -> Result<Option<Value>, SourceReadError> {
        let response = self.get(path, revision)?;
        match response.status {
            200 => Ok(serde_json::from_slice(&response.body).ok()),
            401 => Err(SourceReadError::Unauthorized),
            _ => Ok(None),
        }
    }

    /// One listing page. A page that fails or exceeds the body cap (long pull
    /// request descriptions can) makes only this repository unavailable: if the
    /// source itself is down, the next repository's identity request stops the
    /// run. A credential echo, 401, rate limit, cancellation or grant change
    /// still stops it here.
    pub(super) fn page(
        &self,
        path: &str,
        revision: &str,
    ) -> Result<Option<Value>, SourceReadError> {
        let request = MetadataRequest {
            url: format!("{ORIGIN}{path}"),
            if_none_match: None,
        };
        let response = match self.send(&request, revision) {
            Ok(response) => response,
            Err(FetchError::Interrupted(Interruption::Unavailable)) => return Ok(None),
            Err(FetchError::Interrupted(_)) => return Err(SourceReadError::Unavailable),
            Err(FetchError::Fatal(error)) => return Err(error),
        };
        if self.echoes_credential(&response) {
            return Err(SourceReadError::Unavailable);
        }
        if response.body.len() > MAX_BODY {
            return Ok(None);
        }
        match response.status {
            200 => Ok(serde_json::from_slice(&response.body).ok()),
            401 => Err(SourceReadError::Unauthorized),
            _ => Ok(None),
        }
    }

    fn read_activity(
        &self,
        repo: &RepositoryRef,
        revision: &str,
    ) -> Result<Option<RepositoryActivity>, SourceReadError> {
        let base = format!("/repos/{}/{}", repo.owner, repo.name);
        let Some(identity) = self.observed_json(&base, revision)? else {
            return Ok(None);
        };
        // A reused name must not attribute another repository's work to this ID.
        if identity["id"].as_u64() != Some(repo.id) {
            return Ok(None);
        }
        let Some(expected) = identity["open_issues_count"].as_u64() else {
            return Ok(None);
        };
        let mut items = Vec::new();
        // Zero combined open items needs no listing.
        for page in 1..=MAX_ACTIVITY_PAGES {
            if expected == 0 {
                break;
            }
            let path = format!("{base}/issues?state=open&per_page=100&page={page}");
            let Some(Value::Array(rows)) = self.page(&path, revision)? else {
                return Ok(None);
            };
            let full = rows.len() == 100;
            if rows.len() > 100 || (full && page == MAX_ACTIVITY_PAGES) {
                return Ok(None);
            }
            items.extend(rows);
            if !full {
                break;
            }
        }
        // The listing must agree with GitHub's own combined count. A mismatch
        // means a race or a token that cannot see pull requests: not observed.
        if items.len() as u64 != expected {
            return Ok(None);
        }
        let Some((mut activity, pulls)) = tally(repo.id, &items, self.clock.now()) else {
            return Ok(None);
        };
        // Checks and reviews are extra detail: failing to read them leaves
        // those fields not observed without discarding the counts above.
        let checks = format!("{base}/commits/HEAD/check-runs?per_page=100");
        activity.ci_state = self.page(&checks, revision)?.as_ref().and_then(ci_state);
        activity.review = self.reviews(&base, &pulls, revision)?;
        Ok(Some(activity))
    }

    /// `Ok(None)` when any open pull request's reviews cannot be read.
    fn reviews(
        &self,
        base: &str,
        pulls: &[u64],
        revision: &str,
    ) -> Result<Option<ReviewCounts>, SourceReadError> {
        if pulls.len() > MAX_REVIEWED_PULLS {
            return Ok(None);
        }
        let mut counts = ReviewCounts {
            awaiting_review: 0,
            changes_requested: 0,
            approved: 0,
        };
        for number in pulls {
            let path = format!("{base}/pulls/{number}/reviews?per_page=100");
            let Some(verdict) = self.page(&path, revision)?.as_ref().and_then(verdict) else {
                return Ok(None);
            };
            match verdict {
                Verdict::Awaiting => counts.awaiting_review += 1,
                Verdict::ChangesRequested => counts.changes_requested += 1,
                Verdict::Approved => counts.approved += 1,
            }
        }
        Ok(Some(counts))
    }
}

impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer> GitHubActivityPort
    for GitHubAdapter<T, A, C, P>
{
    fn activity(&self, repositories: &[RepositoryRef]) -> Result<ActivityReport, SourceReadError> {
        let revision = self.revision()?;
        let mut report = ActivityReport::default();
        let mut halted = false;
        for repo in repositories {
            // Repositories outside the allowlist are never requested.
            if halted || !self.allowlisted(repo) {
                report.unavailable.push(repo.id);
                continue;
            }
            match self.read_activity(repo, &revision) {
                Ok(Some(activity)) => report.observed.push(activity),
                Ok(None) => report.unavailable.push(repo.id),
                Err(SourceReadError::Unavailable) => {
                    halted = true;
                    report.unavailable.push(repo.id);
                }
                Err(error) => return Err(error),
            }
        }
        self.check_revision(&revision)?;
        report.complete = !halted;
        Ok(report)
    }
}
