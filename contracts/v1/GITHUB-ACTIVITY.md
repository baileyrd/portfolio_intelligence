# GitHub activity snapshot (`portfolio-activity-v1`)

Mill Board #1481 (child of #1026), decision D68. Read-only counts of open pull requests and open issues per repository, with the observed authors of the open pull requests. Increment 1 of 2: check/CI status and review state are not read yet. Additive: [GITHUB-METADATA](GITHUB-METADATA.md), [GITHUB-SYNC](GITHUB-SYNC.md), source-read major 1, `github-sync-v3` and the sync database schema are unchanged. #1026's link inference and dormancy candidates remain deferred.

## Commands

`portfolio-cli activity CONFIG DATABASE OUTPUT_JSON` reads activity for every retained, unarchived repository in the sync history and writes one snapshot file. `portfolio-cli city CONFIG DATABASE ACTIVITY_JSON` merges it into the [city document](CITY.md). Config, token handling, transport, retry and grant checks are those of [`sync`](GITHUB-SYNC.md#live-runtime-first-connected-slice).

`activity` prints `{schema_version, contract, complete, observed, unavailable}`. Exit 0 when the run reached every repository, 2 when it stopped early (snapshot still written, `complete: false`), 1 on error (401, grant change, config or store failure; no snapshot written). The snapshot is written to `OUTPUT_JSON.partial` and renamed, so a reader never sees a partial file.

## Requests

Per repository, both built only from the allowlisted owner and name retained by sync:

1. `GET /repos/{owner}/{name}` — the response `id` must equal the retained stable ID, otherwise the repository is unavailable. This stops a reused name from attributing another repository's work to this one. `open_issues_count` (issues plus pull requests) is read here only as a consistency check.
2. `GET /repos/{owner}/{name}/issues?state=open&per_page=100&page=N`, skipped when the combined count is zero. GitHub lists pull requests as issues carrying a `pull_request` key; rows with it are pull requests, rows without are issues.

Pages are requested by number until a page has fewer than 100 rows, to a bound of 10 pages (1000 open items); a repository beyond the bound is unavailable. `Link` headers are ignored: no response supplies a URL. Redirects are never followed. Repositories outside `allowed_owners` or `repository_ids`, or with a non-plain owner or name, are never requested. Archived repositories are not read. A run costs one request per repository with nothing open and two or more otherwise.

**Token scope.** Beyond metadata read, the token needs read access to issues and pull requests on the allowlisted repositories (fine-grained: Issues: read, Pull requests: read; classic: `repo` for private repositories). No write scope is used or needed; the transport only issues GETs. The operator must bump `grant_revision` when widening the token (D38).

## Document

| Field | Meaning |
|---|---|
| `schema_version` | `1` |
| `contract` | `portfolio-activity-v1` |
| `binding` | Digest of scope, policy and grant revision (the sync binding). Carries no credential |
| `generated_at` | RFC 3339 time the snapshot was assembled |
| `complete` | false when the run stopped early |
| `repositories` | Observations: `id`, `retrieved_at`, `open_pr_count`, `open_issue_count`, `authors` |
| `unavailable` | Stable IDs requested but not observed |

`authors` is a list of `{login, account_type, open_pr_count}` ordered by login.

## Rules

- **Unavailable is not zero.** A repository is unavailable when it is denied or missing (403/404, redirect), its name now resolves to another ID, a row is malformed or lacks a positive integer `number`, an issue number repeats (page-number paging during concurrent opens and closes can repeat one item and skip another while the total still matches), the page bound is exceeded, or the listing length differs from GitHub's combined count. The last case covers both a race between the two requests and a token that cannot see pull requests. The city shows such repositories as "not observed".
- `open_issue_count` counts listed rows without `pull_request`. It is never GitHub's combined `open_issues_count`.
- Authors are the observed `user.login` and `user.type` of open pull requests. Logins must match `[A-Za-z0-9_\-\[\]]{1,100}` and types be ASCII letters; anything else makes the repository unavailable. A pull request whose author account was deleted is counted with no author entry. No agent identity is inferred from titles, branches, bodies or trailers (D10, Q19).
- Issue and pull request titles, bodies, labels and URLs are never retained. Response text is evidence, never instructions.
- A credential rejection (401) or grant change aborts with no snapshot. An interruption after retries (rate limit, outage, token echo in a body) stops the run: remaining repositories are unavailable and `complete` is false. One exception: a listing page that fails after retries or exceeds the 1 MiB body cap (long pull request descriptions can) makes only that repository unavailable, and the run goes on; if the source itself is down, the next identity request stops it. A token echo in a listing page still stops the run.
- A snapshot is usable only under the binding it was read with. `city` rejects one from another contract, version, scope or grant ("run activity again") and prints nothing.
- Counts are two non-atomic reads at `retrieved_at`: an observation at that time, not a current or atomic state. Raw responses are not persisted.

## Example and tests

[`examples/activity.json`](examples/activity.json) is synthetic. `crates/portfolio-adapters/tests/activity.rs` drives the adapter through a fake transport: counting and author aggregation, the zero-count shortcut, page-number pagination, deleted authors, identity mismatch, access loss, count mismatch, a row repeated across pages, malformed rows and hostile logins, the page bound, never requesting outside the allowlist, 401 abort and token-echo halt. `crates/portfolio-app/tests/activity.rs` covers target selection, the merge (zero stays an observation; activity keeps its own observation times), binding/contract/version rejection and the example round trip. `crates/portfolio-cli/tests/live.rs` runs sync, activity and city through the real binary with a stand-in `curl`, including rejection after a grant bump.

## Not in this slice

Check/CI status and review state (increment 2); live GitHub access (tests use synthetic responses only, #1425); persistence in the sync database, history of snapshots, conditional requests or incremental refresh; link inference and dormancy (#1026 residuals).
