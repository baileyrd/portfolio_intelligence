//! Read-only commit, release and pull request metadata (GITHUB-DEVELOPMENT v1, D85).
//!
//! Per repository, all under the allowlisted owner/name: `/repos/{owner}/{name}` proves the name
//! still belongs to the expected ID and supplies `archived`, `fork` and `pushed_at`; then one page
//! each of `.../commits`, `.../releases` and `.../pulls?state=all&sort=updated`. No response supplies
//! a URL and no response value is placed in a path. Only a date, an observed login and an account
//! type are kept from each row.
use super::activity::{account_type, login};
use super::*;
use portfolio_app::{
    activity::RepositoryRef,
    activity_derive::{Actor, DevelopmentReport, Event, GitHubDevelopmentPort, Read, RepoInput},
};
use portfolio_domain::memory::epoch_seconds;

/// One page of 100 per source. A full page may hide older rows, so it is not observed.
const PAGE: usize = 100;

/// `Ok(None)`: the account was deleted. `Err`: not an account shape this code accepts.
fn actor(account: &Value) -> Result<Option<Actor>, ()> {
    if account.is_null() {
        return Ok(None);
    }
    match (account["login"].as_str(), account["type"].as_str()) {
        (Some(l), Some(t)) if login(l) && account_type(t) => Ok(Some(Actor {
            login: l.into(),
            account_type: t.into(),
        })),
        _ => Err(()),
    }
}

fn event(date: &Value, account: &Value) -> Result<Event, ()> {
    let at = date
        .as_str()
        .filter(|d| epoch_seconds(d).is_some())
        .ok_or(())?;
    Ok(Event {
        at: at.into(),
        actor: actor(account)?,
    })
}

/// Parse one page into events with `row`; `None` rows (drafts) are skipped.
/// Any malformed row, a non-array body or a full page makes the source unavailable.
fn events(body: Option<Value>, row: impl Fn(&Value) -> Result<Option<Event>, ()>) -> Read {
    let Some(Value::Array(rows)) = body else {
        return Read::Unavailable;
    };
    if rows.len() >= PAGE {
        return Read::Unavailable;
    }
    let parsed: Result<Vec<_>, ()> = rows.iter().map(row).collect();
    match parsed {
        Ok(found) => Read::Observed(found.into_iter().flatten().collect()),
        Err(()) => Read::Unavailable,
    }
}

fn commit(row: &Value) -> Result<Option<Event>, ()> {
    event(&row["commit"]["committer"]["date"], &row["author"]).map(Some)
}
/// Drafts are not published work; a published release needs a date.
fn release(row: &Value) -> Result<Option<Event>, ()> {
    match row["draft"].as_bool() {
        Some(true) => Ok(None),
        Some(false) => event(&row["published_at"], &row["author"]).map(Some),
        None => Err(()),
    }
}
/// The date a pull request was opened, by whoever opened it.
fn pull(row: &Value) -> Result<Option<Event>, ()> {
    event(&row["created_at"], &row["user"]).map(Some)
}

impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer>
    GitHubAdapter<T, A, C, P>
{
    fn read_development(
        &self,
        repo: &RepositoryRef,
        revision: &str,
    ) -> Result<Option<RepoInput>, SourceReadError> {
        let base = format!("/repos/{}/{}", repo.owner, repo.name);
        let Some(identity) = self.observed_json(&base, revision)? else {
            return Ok(None);
        };
        // A reused name must not attribute another repository's work to this ID.
        if identity["id"].as_u64() != Some(repo.id) {
            return Ok(None);
        }
        let (Some(archived), Some(fork)) =
            (identity["archived"].as_bool(), identity["fork"].as_bool())
        else {
            return Ok(None);
        };
        // An unparseable `pushed_at` is the same as none: metadata that proves nothing.
        let pushed_at = identity["pushed_at"]
            .as_str()
            .filter(|p| epoch_seconds(p).is_some())
            .map(str::to_owned);
        // Each source stands alone: failing to read one leaves only it unavailable.
        let read = |path: String, row: fn(&Value) -> Result<Option<Event>, ()>| {
            self.page(&path, revision).map(|body| events(body, row))
        };
        Ok(Some(RepoInput {
            id: repo.id,
            full_name: format!("{}/{}", repo.owner, repo.name),
            archived,
            fork,
            pushed_at,
            commits: read(format!("{base}/commits?per_page=100"), commit)?,
            releases: read(format!("{base}/releases?per_page=100"), release)?,
            pull_requests: read(
                format!("{base}/pulls?state=all&sort=updated&direction=desc&per_page=100"),
                pull,
            )?,
        }))
    }
}

impl<T: GitHubTransport, A: GitHubAccess, C: GitHubClock, P: GitHubPacer> GitHubDevelopmentPort
    for GitHubAdapter<T, A, C, P>
{
    fn development(
        &self,
        repositories: &[RepositoryRef],
    ) -> Result<DevelopmentReport, SourceReadError> {
        let revision = self.revision()?;
        let mut report = DevelopmentReport::default();
        let mut halted = false;
        for repo in repositories {
            // Repositories outside the allowlist are never requested.
            if halted || !self.allowlisted(repo) {
                report.unavailable.push(repo.id);
                continue;
            }
            match self.read_development(repo, &revision) {
                Ok(Some(input)) => report.observed.push(input),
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
