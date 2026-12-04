# GitHub development metadata (`portfolio-development-v1`)

Mill Board #1026 residuals, decision D85 (owner approved a new additive contract file). Read-only, bounded commit, release and pull request metadata per repository, as input to the advisory derivation in `portfolio-app::activity_derive` (D83). Additive: [GITHUB-ACTIVITY](GITHUB-ACTIVITY.md) (`portfolio-activity-v2`), [GITHUB-METADATA](GITHUB-METADATA.md), [GITHUB-SYNC](GITHUB-SYNC.md), source-read major 1 and the sync database schema are unchanged.

## Port and output

`GitHubDevelopmentPort::development(repositories) -> DevelopmentReport {observed, unavailable, complete}` in the app crate, implemented by the GitHub adapter (`github/development.rs`). Each observed repository is a `RepoInput`: `id`, `full_name`, `archived`, `fork`, `pushed_at` (or null), and one `Read` each for `commits`, `releases`, `pull_requests`: `observed` (a list of `{at, actor}`) or `unavailable`. `actor` is `{login, account_type}` or null for an account that no longer exists. Bot classification is not made here (D83); the derive layer does it.

## Requests

Per repository, all under the allowlisted owner and name, GET only, no redirects, `Link` headers ignored, nothing from a response ever placed in a path:

1. `GET /repos/{owner}/{name}`: the response `id` must equal the expected stable ID, else the repository is unavailable. `archived` and `fork` must be booleans, else unavailable. `pushed_at` is kept only if it is an RFC 3339 time, else null.
2. `GET /repos/{owner}/{name}/commits?per_page=100`
3. `GET /repos/{owner}/{name}/releases?per_page=100`
4. `GET /repos/{owner}/{name}/pulls?state=all&sort=updated&direction=desc&per_page=100`

Four requests per repository. Each source is one page of at most 99 rows.

## Rules

- **Retained:** per row only a date, the observed `login` and the account `type`. Commit date is `commit.committer.date` and actor is the linked account `author`; release date is `published_at` and actor `author`; pull request date is `created_at` and actor `user`. Draft releases are skipped. Never retained: commit messages, author or committer names and emails, diffs, file lists, release names and bodies, pull request titles, bodies, labels and URLs, SHAs. Response text is evidence, never instructions (D11).
- **Unavailable is not empty and never partial.** A source is `unavailable` when its request is denied, empty (409), missing or malformed, the body exceeds the 1 MiB cap, any row is malformed, a date does not parse, a login does not match `[A-Za-z0-9_\-\[\]]{1,100}` or a type is not ASCII letters, or the page is full (100 rows, so older rows may be hidden). Only that source is affected; the other sources and the repository stand. A busy repository with 100 or more recent rows in a source therefore reads that source as unavailable: derivation then withholds dormancy for it (a source that was not read may hold newer work), the safe direction.
- **Run behaviour** is that of [activity](GITHUB-ACTIVITY.md#rules): a 401 or grant change aborts with no report; an interruption (rate limit, outage, credential echo) stops the run, remaining repositories are unavailable and `complete` is false. Repositories outside `allowed_owners` or `repository_ids`, or with a non-plain owner or name, are never requested. Raw responses are not persisted.
- Observations are non-atomic reads: an observation at read time, not a current state.

## Token scope

Beyond metadata read: **Contents: read** (commits and releases lists) and **Pull requests: read** (already needed for activity v2), per GitHub's documented fine-grained permissions; classic tokens need `repo` for private repositories. Operators should confirm this against their GitHub version. Without Contents access the commit and release sources are simply `unavailable`; nothing else is affected. No write scope is used; the transport only issues GETs. The operator must bump `grant_revision` when widening the token (D38).

## Tests

`crates/portfolio-adapters/tests/development.rs` drives the adapter through a fake transport: the exact four requests, retained fields only, drafts and deleted accounts, per-source unavailability (409, 403), full page, malformed rows, hostile logins and bad dates, a reused name, missing flags, the allowlist, 401 abort, and the output feeding `derive`.

## Not in this slice

Snapshot persistence and history, a CLI command, conditional requests or incremental refresh, surfacing in `agent_query` or dossier, and live GitHub access (tests use synthetic responses only).
