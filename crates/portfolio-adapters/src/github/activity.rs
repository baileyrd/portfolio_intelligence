//! Read-only open pull request and issue counts (GITHUB-ACTIVITY v1, D68).
//!
//! Two GET routes per repository, both built from allowlisted owner/name:
//! `/repos/{owner}/{name}` proves the name still belongs to the expected ID,
//! then `/repos/{owner}/{name}/issues?state=open` lists open issues and pull
//! requests. Pages are requested by number; no response supplies a URL.
use super::*;
use portfolio_app::{
    activity::{ActivityReport, GitHubActivityPort, RepositoryActivity, RepositoryRef},
    city_view::Author,
};

/// 100 rows per page: at most 1000 open items are counted per repository.
const MAX_ACTIVITY_PAGES: u32 = 10;

fn login(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'[' | b']'))
}
fn account_type(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Count open items. `None` when any row is not shaped like an issue, or an
/// issue number is missing or repeats: page-number paging during concurrent
/// opens and closes can repeat one item and skip another while the total
/// still matches GitHub's count.
fn tally(id: u64, items: &[Value], retrieved_at: String) -> Option<RepositoryActivity> {
    let mut authors: BTreeMap<(String, String), u64> = BTreeMap::new();
    let mut numbers = BTreeSet::new();
    let (mut pulls, mut issues) = (0, 0);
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
        pulls += 1;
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
    Some(RepositoryActivity {
        id,
        retrieved_at,
        open_pr_count: pulls,
        open_issue_count: issues,
        authors: authors
            .into_iter()
            .map(|((login, account_type), open_pr_count)| Author {
                login,
                account_type,
                open_pr_count,
            })
            .collect(),
    })
}

impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer>
    GitHubAdapter<T, A, C, P>
{
    fn allowlisted(&self, repo: &RepositoryRef) -> bool {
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
    fn observed_json(&self, path: &str, revision: &str) -> Result<Option<Value>, SourceReadError> {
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
    fn page(&self, path: &str, revision: &str) -> Result<Option<Value>, SourceReadError> {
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
        Ok(tally(repo.id, &items, self.clock.now()))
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
