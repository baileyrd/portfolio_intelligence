# Initial slice validation

Local validation on Rust 1.93.0: formatter, workspace/all-targets check, Clippy with warnings denied, 15 tests and diff whitespace checks pass. Tests are hermetic after dependency installation and do not call GitHub. Tests comprise 12 persistence/domain/evidence integration cases and 3 CLI cases including the full ingest/repeat/report/context flow.

Measured demo: 4 projects/repositories, 10 revision-pinned source artifacts, 5 curated capability observations, 1 overlap candidate. First import inserted=true; identical second import inserted=false. Context for Converge retains unknown lifecycle and missing historical details. No performance/scalability benchmark or duplicate-behavior validation was run.

See live PR Actions for hosted exact-head results and independent review. Local checks are not independent approval or permission to merge. No self-merge.

## M0.3 / Mill Board #1017 design verification

Base: main `7ac23eb6805776dacff4588f912b2019824aef56`, tree `5e42a21425b9680e76a702c79aadd693c90f251c`. The connected GitHub read supplied the exact 45 blobs; local Git SHA-1 checks and the reconstructed signed base commit/tree matched. Command-line cloning lacked GitHub authentication; publication uses the authorized connected GitHub interface. No credentials were copied.

Commands/results for the documentation, schema and example-only increment:

- `python3 -B /workspace/scratch/2ce9dd46a989/card1017-verify.py`: passed JSON Schema 2020-12 meta-validation and all four synthetic cases. The scratch checker uses the environment's existing `jsonschema` with an explicit RFC 3339 format checker; no application or Cargo dependency is added.
- Passed fixture ID/reference/endpoint checks, SHA-256 checks over synthetic UTF-8 raw content, temporal interval/cycle checks, exact synthetic decision selections/contexts, supersession and missingness. Passed repositoryless research, shared repositories, observed-plan/inference distinctions, unresolved conflicts and canonical-decision replacement scenarios. These checks do not authenticate a real owner or enforce production grants.
- Rejected 16 schema mutations and 13 cross-record mutations, including unknown version/fields, invalid timestamps, unsupported lifecycle, empty evidence, inferred claims without inputs, unapproved canonical choice, missing/mismatched approval, planned support used as implemented, dangling/duplicate IDs, invalid endpoints/digests/intervals and hierarchy/derivation/supersession cycles.
- Checked all local Markdown link targets in the six changed contract/architecture/status/roadmap documents. Confirmed the cited PR #3 merged the recorded exact head and hosted run 42680884185 succeeded for that head. `example://` locators identify synthetic evidence inside the new example; they are intentionally not claims about real external records.
- `git diff --check` and `git diff --cached --check`: passed before commit. Verify the final published tree and exact head for independent acceptance.

`cargo fmt --all -- --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` are inapplicable to the local design-only verification: no Rust source, manifests, lockfile, runtime fixture, source-read contract or storage behavior changes. They were not run locally. Fresh hosted validation and independent exact-head review remain coordinator gates; do not infer new-head CI from the prior #1016 run.

The semantic checks above inspect only these illustrative fixtures. M1 still must implement and test production identity, temporal query, source access/authority enforcement, migration and rollback obligations in the [design contract](../contracts/v1/IDENTITY-EVIDENCE.md). The scratch checker is execution evidence, not a shipped validator.

### PR #4 temporal-provenance correction

Independent review [6751523006](https://github.com/baileyrd/portfolio_intelligence/pull/4#issuecomment-6751523006) identified a P2 in head `2e5af6a540096527f4385dde044a0d780af06b3a`. The same branch corrects only the design: draft 2 requires decision/conflict recording times, conflict supersession records, explicit knowledge/effective visibility and exact canonical claim/decision effective-interval binding. Draft 1 is intentionally rejected by the revised illustrative schema. No runtime contract or stored snapshot changes.

`python3 -B /workspace/scratch/2ce9dd46a989/card1017-temporal-verify.py` passed the existing schema/four-case checks and 29 negative mutations, plus six additional schema and nine temporal/reference negative mutations. The fixture oracle checked November 3/4/5/6 knowledge cutoffs for a late-discovered approval, later conflict recognition and an appended resolution; half-open effective cutoffs; and unknown bounds retained as uncertain. It also checked no forward-time record references, correct conflict lineage and the canonical interval binding. All ten prior synthetic evidence records, including raw text/hashes, remain unchanged; two synthetic approval records were appended. The scratch oracle is a design-example check, not an M1 query or authority implementation.

Local Markdown references and whitespace checks passed. Local Rust checks remain inapplicable and were not run because this correction changes only design/schema/examples and continuity docs. Prior hosted results belong to the old head; the updated exact head requires fresh hosted CI and independent re-review. No self-approval, merge or Done transition is performed.

## M1.1 / Mill Board #1004 registry verification

Inspected current main `7fab14beaf68f67b6b7f1cc3ea6b424773a8fdf7`, tree `32b25f9d80a604d698d217a0a70e56c967114217`, before editing domain/store behavior. GitHub showed no open Portfolio PRs; linked prerequisite #1017 is Done revision 17 following independently reviewed PR #4 and exact-head hosted run 42700883026. The CLI had no GitHub credentials, so the connected GitHub read supplied the signed main commit; reconstruction matched its exact SHA and the existing local tree. No old merged branch was edited. New branch: `codex/card-1004-registry-foundation`.

The existing `Portfolio`, `ProjectRepository`, evidence validation, `PortfolioStore` port and transactional digest-keyed snapshot implementation already provide the bounded registry slice. Reused them rather than introducing a second registry. The accepted [reuse assessment](discovery/ASSESSMENT.md) evaluates `rusty_sqlite`/`rusty-db` and their footprint; this fix retains the existing port and upgrades its narrow supported dependency. It introduces no ecosystem adapter or access grant.

Verified two findings before correction:

- `cargo test -p portfolio-adapters --locked rejected_future_schema_preserves_database_and_journal_mode` **failed as expected** on the original store/dependency: a future-schema rejection changed database bytes. After moving the schema check before WAL setup it passes. Two repeated writable/read-only rejections preserve a closed DELETE-mode database byte-for-byte, user_version=2, arbitrary future-table content and absence of WAL/SHM/journal sidecars. This is not a guarantee that opening arbitrary hot WAL databases cannot invoke SQLite recovery.
- Read the current [RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2026-0459.html) and its [authoritative source](https://github.com/RustSec/advisory-db/blob/main/crates/libsqlite3-sys/RUSTSEC-2026-0459.md). Standard bundled `libsqlite3-sys >=0.39.0` fixes CVE-2026-119375; the SQLCipher caveat remains separate. The supported [rusqlite 0.41 manifest](https://github.com/rusqlite/rusqlite/blob/v0.41.0/Cargo.toml) declares this dependency family and Rust 1.89 (sys: 1.88), compatible with the repository's unchanged Rust 1.93.0 pin. The resulting lockfile resolves rusqlite 0.41.1, libsqlite3-sys 0.39.1 and hashlink 0.12.2. Downloaded manifests retain those minimum Rust versions. Bundled C source identifies SQLite 3.54.1. `cargo tree --locked -e features -i libsqlite3-sys` confirms standard bundled SQLite, with no SQLCipher feature; the new runtime-version test requires SQLite >=3.54.0. No crafted vulnerability exploit or full dependency advisory audit was run.

Acceptance-to-test mapping (existing tests preserved unless noted):

| Acceptance | Registry/CLI evidence |
| --- | --- |
| Restart and idempotency | `persists_across_restart_and_repeat_import`; full CLI ingest/repeat/report/context flow |
| Many-to-many and projects without repository links | Expanded `supports_many_to_many_and_repositoryless_projects` round-trips the complete portfolio through a `dyn PortfolioStore`, closes/reopens, rejects duplicate insertion and compares all serialized fields, including exact provenance and observations |
| Rejected import and interrupted transaction preserve committed state | `invalid_import_does_not_replace_valid_snapshot`; `interrupted_transaction_preserves_previous_snapshot` |
| Corrupt snapshots and future schema | `corrupted_snapshot_is_rejected`; `rejects_future_fixture_and_database_schemas`; new `rejected_future_schema_preserves_database_and_journal_mode` |
| Patched native runtime | New `bundled_sqlite_includes_page_cache_disclosure_fix` |
| Evidence and source safety | Existing pinned-evidence, wrong-source, forged-DOCX, traversal, duplicate-ID and unsupported-claim tests; missing-database read-only CLI test |

Final code validation ran locally on pinned Rust 1.93.0; all commands below **passed**:

```
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
git diff --check
```

All 19 tests passed: 14 registry, 3 CLI and 2 source-contract tests; no ignored tests. The focused registry suite passed after correction before the final native-version test was added; the full workspace run includes that test. Local Markdown targets, whitespace, the complete diff and unchanged original contracts/fixtures/raw evidence were checked before commit. Hosted CI for the published exact head and independent review remain required; these local checks are implementer evidence, not acceptance.

Snapshot JSON/schema version 1 and database user_version=1 are unchanged; no migration or source recapture. This increment validates the bootstrap foundation only. The richer accepted #1017 semantics (identity crosswalk, lifecycle/maturity/ownership/decisions, temporal queries and compatibility migration) and relational projections remain later work. #1005/#1018, live source access and canonical decisions are outside scope. Coordinator owns review, merge and #1004 Done; no self-approval, merge or card closure.
