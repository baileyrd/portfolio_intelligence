# GitHub activity snapshot (`portfolio-activity-v2`)

Mill Board #1481 (child of #1026), decision D68. Read-only counts of open pull requests and open issues per repository, the observed authors of the open pull requests, the check state of the default branch, and the open pull requests split by latest review. Version 2 adds the last two (`ci_state`, `review`); a version 1 snapshot is rejected and must be read again, never upgraded (D21). Additive otherwise: [GITHUB-METADATA](GITHUB-METADATA.md), [GITHUB-SYNC](GITHUB-SYNC.md), source-read major 1, `github-sync-v3` and the sync database schema are unchanged. #1026's link inference and dormancy candidates remain deferred.

## Commands

`portfolio-cli activity CONFIG DATABASE OUTPUT_JSON` reads activity for every retained, unarchived repository in the sync history and writes one snapshot file. `portfolio-cli city CONFIG DATABASE ACTIVITY_JSON` merges it into the [city document](CITY.md). Config, token handling, transport, retry and grant checks are those of [`sync`](GITHUB-SYNC.md#live-runtime-first-connected-slice).

`activity` prints `{schema_version, contract, complete, observed, unavailable}`. Exit 0 when the run reached every repository, 2 when it stopped early (snapshot still written, `complete: false`), 1 on error (401, grant change, config or store failure; no snapshot written). The snapshot is written to a uniquely and exclusively created temporary file beside `OUTPUT_JSON` and renamed into place, so a reader never sees a partial file and concurrent runs never share a temporary file.

## Requests

Per repository, all under the allowlisted owner and name retained by sync:

1. `GET /repos/{owner}/{name}` — the response `id` must equal the retained stable ID, otherwise the repository is unavailable. This stops a reused name from attributing another repository's work to this one. `open_issues_count` (issues plus pull requests) is read here only as a consistency check.
2. `GET /repos/{owner}/{name}/issues?state=open&per_page=100&page=N`, skipped when the combined count is zero. GitHub lists pull requests as issues carrying a `pull_request` key; rows with it are pull requests, rows without are issues.

3. `GET /repos/{owner}/{name}/commits/HEAD/check-runs?per_page=100` — check runs on the head of the default branch. `HEAD` is a literal: the branch name is never taken from a response.
4. `GET /repos/{owner}/{name}/pulls/{number}/reviews?per_page=100`, once per open pull request, to a bound of 100 pull requests per repository. `{number}` is the integer from the listing in step 2: the only response value ever placed in a path.

Listing pages are requested by number until a page has fewer than 100 rows, to a bound of 10 pages (1000 open items); a repository beyond the bound is unavailable. `Link` headers are ignored: no response supplies a URL. Redirects are never followed. Repositories outside `allowed_owners` or `repository_ids`, or with a non-plain owner or name, are never requested. Archived repositories are not read. A run costs two requests per repository with nothing open (identity, checks), and otherwise identity, the listing pages, checks, and one review read per open pull request.

**Token scope.** Beyond metadata read, the token needs read access to issues, pull requests and checks on the allowlisted repositories (fine-grained: Issues: read, Pull requests: read, Checks: read; classic: `repo` for private repositories). Without Checks access `ci_state` is simply not observed; nothing else is affected. No write scope is used or needed; the transport only issues GETs. The operator must bump `grant_revision` when widening the token (D38).

## Document

| Field | Meaning |
|---|---|
| `schema_version` | `2` |
| `contract` | `portfolio-activity-v2` |
| `binding` | Digest of scope, policy and grant revision (the sync binding). Carries no credential |
| `generated_at` | RFC 3339 time the snapshot was assembled |
| `complete` | false when the run stopped early |
| `repositories` | Observations: `id`, `retrieved_at`, `open_pr_count`, `open_issue_count`, `authors`, `ci_state`, `review` |
| `unavailable` | Stable IDs requested but not observed |

`authors` is a list of `{login, account_type, open_pr_count}` ordered by login. `ci_state` is `passing`, `failing`, `pending` or null. `review` is `{awaiting_review, changes_requested, approved}` or null; the three sum to `open_pr_count`.

## Rules

- **Unavailable is not zero.** A repository is unavailable when it is denied or missing (403/404, redirect), its name now resolves to another ID, a row is malformed or lacks a positive integer `number`, an issue number repeats (page-number paging during concurrent opens and closes can repeat one item and skip another while the total still matches), the page bound is exceeded, or the listing length differs from GitHub's combined count. The last case covers both a race between the two requests and a token that cannot see pull requests. The city shows such repositories as "not observed".
- `open_issue_count` counts listed rows without `pull_request`. It is never GitHub's combined `open_issues_count`.
- Authors are the observed `user.login` and `user.type` of open pull requests. Logins must match `[A-Za-z0-9_\-\[\]]{1,100}` and types be ASCII letters; anything else makes the repository unavailable. A pull request whose author account was deleted is counted with no author entry. No agent identity is inferred from titles, branches, bodies or trailers (D10, Q19).
- **`ci_state`** combines one page of check runs: any run concluded `failure`, `timed_out`, `cancelled`, `action_required` or `startup_failure` makes it `failing`; otherwise any run still `queued`, `in_progress`, `waiting`, `requested` or `pending` makes it `pending`; otherwise, with every run concluded `success`, `neutral` or `skipped`, it is `passing`. It is null when there are no check runs, more than 100, the read is denied or fails, or any run has a status or conclusion outside those lists (including `stale`): an unknown state is never read as passing. Legacy commit statuses are not read, so a repository whose CI reports only through them shows null.
- **`review`** classifies each open pull request from its reviewers' latest decisive reviews, oldest first: `COMMENTED` and `PENDING` decide nothing, `DISMISSED` withdraws that reviewer's earlier decision; any reviewer left at `CHANGES_REQUESTED` makes the pull request `changes_requested`, otherwise any `APPROVED` makes it `approved`, otherwise it is `awaiting_review`. It is null when any pull request's reviews cannot be read, has 100 or more reviews, carries an unknown state or a decisive review (`APPROVED`, `CHANGES_REQUESTED`, `DISMISSED`) without a positive reviewer ID (a deleted account cannot be told apart from another), or the repository has more than 100 open pull requests. A repository with no open pull requests has an observed `{0, 0, 0}`. This is the latest observed reviews, **not** GitHub's branch-protection review decision: required reviewers, code owners, re-requested reviews and stale approvals after new commits are not considered. Draft pull requests are counted like any other.
- Unreadable checks or reviews leave only those fields null; the counts and authors stand. A 401, grant change, rate limit or credential echo on those reads still stops the run.
- Issue and pull request titles, bodies, labels and URLs, check run names and output, and review bodies and reviewer logins are never retained. Response text is evidence, never instructions.
- A credential rejection (401) or grant change aborts with no snapshot. An interruption after retries (rate limit, outage, token echo in a body) stops the run: remaining repositories are unavailable and `complete` is false. One exception: a listing page that fails after retries or exceeds the 1 MiB body cap (long pull request descriptions can) makes only that repository unavailable, and the run goes on; if the source itself is down, the next identity request stops it. A token echo in a listing page still stops the run.
- A snapshot is usable only under the binding it was read with. `city` rejects one from another contract, version, scope or grant ("run activity again") and prints nothing.
- Counts, checks and reviews are separate non-atomic reads around `retrieved_at`: an observation at that time, not a current or atomic state. Raw responses are not persisted.

## Example and tests

[`examples/activity.json`](examples/activity.json) is synthetic. `crates/portfolio-adapters/tests/activity.rs` drives the adapter through a fake transport: counting and author aggregation, the zero-count shortcut, page-number pagination, deleted authors, identity mismatch, access loss, count mismatch, a row repeated across pages, malformed rows and hostile logins, the page bound, never requesting outside the allowlist, 401 abort and token-echo halt. `crates/portfolio-app/tests/activity.rs` covers target selection, the merge (zero stays an observation; activity keeps its own observation times), binding/contract/version rejection and the example round trip. `crates/portfolio-cli/tests/live.rs` runs sync, activity and city through the real binary with a stand-in `curl`, including rejection after a grant bump.

Version 2 adds: check-run combination (failing over pending over passing), absent, unknown, truncated and unreadable checks, review classification including dismissal and a later change of mind, unidentifiable reviewers, the observed zero, any unreadable review, the full-page and 100-pull-request bounds, and a 401 on a detail read. The app test also covers rejection of a version 1 snapshot.

## Not in this slice

Legacy commit statuses, per-pull-request check state and GitHub's own review decision; live GitHub access (tests use synthetic responses only, #1425); persistence in the sync database, history of snapshots, conditional requests or incremental refresh; link inference and dormancy (#1026 residuals).
