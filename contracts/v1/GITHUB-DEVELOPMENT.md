# GitHub development metadata (`portfolio-development-v1`)

Mill Board #1026 residuals, decision D85 (owner approved a new additive contract file). Read-only, bounded commit, release and pull request metadata per repository, as input to the advisory derivation in `portfolio-app::activity_derive` (D83). Additive: [GITHUB-ACTIVITY](GITHUB-ACTIVITY.md) (`portfolio-activity-v2`), [GITHUB-METADATA](GITHUB-METADATA.md), [GITHUB-SYNC](GITHUB-SYNC.md), source-read major 1 and the sync database schema are unchanged.

## Port and output

`GitHubDevelopmentPort::development(repositories) -> DevelopmentReport {observed, unavailable, complete}` in the app crate, implemented by the GitHub adapter (`github/development.rs`). Each observed repository is a `RepoInput`: `id`, `full_name`, `archived`, `fork`, `pushed_at` (or null), and one `Read` each for `commits`, `releases`, `pull_requests`: `observed` (a list of `{at, actor}`) or `unavailable`. `actor` is `{login, account_type}` or null for an account that no longer exists. Bot classification is not made here (D83); the derive layer does it.

## Command

`portfolio-cli development CONFIG DATABASE OUTPUT_JSON` (D86) reads development metadata for every retained, unarchived repository in the sync history and writes one `DevelopmentSnapshot` file: `{schema_version: 1, contract: "portfolio-development-v1", binding, generated_at, complete, repositories: [RepoInput], unavailable}`. `binding` is the sync binding (scope, policy, grant revision) and carries no credential; a reader must verify it and reject another contract, version, scope or grant. It prints `{schema_version, contract, complete, observed, unavailable}`. Exit 0 when the run reached every repository, 2 when it stopped early (snapshot still written, `complete: false`), 1 on error (401, grant change, config or store failure; no snapshot written). The snapshot is written to a uniquely and exclusively created temporary file beside `OUTPUT_JSON` (`OUTPUT_JSON.PID.N.partial`), then renamed into place; concurrent runs never share a temporary file, the last rename wins, and a failed run removes its temporary file. Config, token handling, transport, retry and grant checks are those of [`sync`](GITHUB-SYNC.md#live-runtime-first-connected-slice).

## Derive command

`portfolio-cli derive CONFIG_JSON DEVELOPMENT_JSON REGISTRY_DATABASE REGISTRY_ID POLICY_JSON OUTPUT_JSON [--window-days N] [--now RFC3339]` (D88, D91) turns a development snapshot into advisory candidates. It verifies the snapshot against the current config (contract, version, scope and grant; the binding is computed from the config alone, without the token (D93)) and refuses another with "run development again". Link targets are the Project and Repository entities visible through the registry and policy under the current grant (D43); a policy that reads nothing yields no link. `--window-days` defaults to 180 and 0 is refused; `--now` defaults to the snapshot's `generated_at`, so the same inputs give the same bytes. Output is written to a unique temporary file and renamed.

The output is a `portfolio-development-derived-v1` document: `{schema_version: 1, contract, analyzer, advisory: true, now, window_days, snapshot_generated_at, source_binding, snapshot_sha256, complete, unavailable, observations, links, dormancy}`. `observations` are one per repository typed `meaningful_work`, `metadata` or `unknown` (a bot is an account of type `Bot` or a login ending `[bot]`); `links` are `unverified_name_match` only, flagged `fork`, `archived`, `shared_repository` or `multiple_repositories`, never written to the registry; `dormancy` candidates need a non-bot event older than the window, every source read and an unarchived repository, and mean observed inactivity, not abandonment (D10). `source_binding` is the snapshot's binding and `snapshot_sha256` the SHA-256 of its compact JSON, so a derived document names the exact input. A snapshot holding 100 or more events in an `observed` source is refused (the contract marks full pages `unavailable`, so it was not produced by `development`). Exit 0 complete, 2 when the snapshot was incomplete (document still written), 1 on error (nothing written).

## History

`portfolio-cli development CONFIG DATABASE OUTPUT_JSON [HISTORY_DATABASE]` also appends the snapshot to a separate SQLite file when `HISTORY_DATABASE` is given (D90). The file has application ID `0x50494453`, schema version 1 and an exact schema (every table, constraint and index is compared with the expected definitions on open); the sync database (`0x50495331`, `github-sync-v3`), registry databases and every existing schema are untouched, and nothing is migrated. `development_store::DevelopmentSqliteStore::open` refuses a future version, another application ID (including the sync and registry files), an unversioned file that already holds tables and a schema that differs in any object, before any write. The store appends only: rows keyed `(binding, sha256)` are never updated, an identical snapshot is not stored twice, and the tool never deletes. `history(binding)` returns the newest **20** (`HISTORY_LIMIT`) snapshots read under that binding, newest first; rows under another scope or grant revision are invisible (D43), and a row whose SHA-256 or contract check fails aborts the read. Older rows stay until the operator prunes the file. Incomplete snapshots are stored with `complete: false`. The append happens before the output file is written, so a refused history file leaves no output (exit 1). `OUTPUT_JSON` and `HISTORY_DATABASE` naming the same file, however reached (`x` and `./x`, or a symlink, even a dangling one, to the other), is refused before either is touched. The same check covers every pair of `CONFIG`, `DATABASE`, `OUTPUT_JSON` and `HISTORY_DATABASE`, so the output can never replace an input or the history; it runs before any file is opened.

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

`crates/portfolio-adapters/tests/development_store.rs` covers append, dedupe, newest-first limits, other-grant isolation, foreign/future/occupied files refused unchanged, and tamper detection; `crates/portfolio-cli/tests/live.rs` runs the command through the real binary with a stand-in `curl` (atomic write, retained fields only, exit 2 with an incomplete snapshot). `crates/portfolio-adapters/tests/development.rs` drives the adapter through a fake transport: the exact four requests, retained fields only, drafts and deleted accounts, per-source unavailability (409, 403), full page, malformed rows, hostile logins and bad dates, a reused name, missing flags, the allowlist, 401 abort, and the output feeding `derive`.

## Not in this slice

Reading history from a command or `agent_query`, an operator prune command, conditional requests or incremental refresh, surfacing in `agent_query` or dossier, and live GitHub access (tests use synthetic responses only).
