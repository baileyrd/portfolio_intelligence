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

## M1.2 / Mill Board #1005 fixture verification

Base: verified main `0fc5c8547033118baeabfee66dbdd5b141ab1c49`, tree `489c943b206cd026a6a007a3be840c957ad8f721`. GitHub showed no open Portfolio PRs. Board #1016 is Done revision 17 with PR #3 acceptance evidence. #1005 has no dependency on #1004; the coordinator's #1004 tracking-transition error was left untouched. The new branch is `codex/card-1005-fixture-validation`. The clean worktree was set to main after reconstructing the connector-supplied signed commit and verifying its exact Git object SHA and matching tree. No prior merged branch was edited. No checkout `.agents/skills` or nested agent instructions were present.

Inspected the merged capture helper, fixture reader, domain validation, existing tests and the accepted [reuse assessment](discovery/ASSESSMENT.md). Reused their existing behavior; no reader, capture algorithm, contract, dependency or production implementation changes were demonstrated necessary. The gap addressed here is acceptance regression coverage, including every raw artifact and a digest-matching symlink escape. The original four-repository boundary is a golden capture check; the general local reader is not turned into a live-source access gate.

### Original evidence and source locators

PR #1 is merged from head `006452c1c94b2683f32f1221dc11d5c0c5bb4c53`. Its GitHub fixture subtree is `de6a5a35f235254ff3c627577b2b5a9878d4ab83`, identical to current main and this increment. All original JSON, retrieval timestamps, curated observations, private flags and ten raw files are preserved. This fixture uses Rusty Mill `0f323eced0cc3ff288e817e933fc6b1002fa752e`; the later assessment revision `79c7b4876399cc8bc50415a9d924c6d1843525b9` is separate evidence.

Authorized read-only GitHub file checks at each recorded commit returned the blob identities below. Each was compared with `SHA1("blob " + byte_length + NUL + local_raw_bytes)`; all ten matched. Local SHA-256 checks also match every recorded digest. The reader verifies raw UTF-8 text and both DOCX extractions against the stored content, plus all five observation excerpts. No source repository was cloned, built, imported or executed; no accepted artifact was recaptured. Binary DOCX checks used the connector's base64 file read because its generic text fetch does not support those binaries.

| Evidence | Exact source locator | Verified Git blob |
| --- | --- | --- |
| rusty-mill-0 | [Rusty-Mill/rusty_mill: .github/scripts/generate_workspace_map.py](https://github.com/Rusty-Mill/rusty_mill/blob/0f323eced0cc3ff288e817e933fc6b1002fa752e/.github/scripts/generate_workspace_map.py) | `25c7a0b934ac065bc0a00d234dee43dd95357ffb` |
| rusty-mill-1 | [Rusty-Mill/rusty_mill: crates/libs/rusty_git/README.md](https://github.com/Rusty-Mill/rusty_mill/blob/0f323eced0cc3ff288e817e933fc6b1002fa752e/crates/libs/rusty_git/README.md) | `64fefdc5f25ba0090b2e38c3bb884ea6682b15e7` |
| rusty-mill-2 | [Rusty-Mill/rusty_mill: crates/libs/protocol/rusty_mcp_server/Cargo.toml](https://github.com/Rusty-Mill/rusty_mill/blob/0f323eced0cc3ff288e817e933fc6b1002fa752e/crates/libs/protocol/rusty_mcp_server/Cargo.toml) | `571b54fdc92470263571f01bb15ce4c286430723` |
| rusty-mill-3 | [Rusty-Mill/rusty_mill: docs/research/CONSOLIDATION-AUDIT.md](https://github.com/Rusty-Mill/rusty_mill/blob/0f323eced0cc3ff288e817e933fc6b1002fa752e/docs/research/CONSOLIDATION-AUDIT.md) | `c0b37c50dcf5384e13d3f6578bd11690f8e5e03a` |
| remindme-0 | [Rusty-Mill/rusty-remind-me: README.md](https://github.com/Rusty-Mill/rusty-remind-me/blob/39ac16e277d3280d31018f28c93bf33e61e7e652/README.md) | `0ac053efb436583d8667d964c0e266a3e0a7f9e5` |
| remindme-1 | [Rusty-Mill/rusty-remind-me: Cargo.toml](https://github.com/Rusty-Mill/rusty-remind-me/blob/39ac16e277d3280d31018f28c93bf33e61e7e652/Cargo.toml) | `4f567b48c0f40a2fcd435c206d68653f56f439a7` |
| converge-0 | [baileyrd/Converge-Continuum: README.md](https://github.com/baileyrd/Converge-Continuum/blob/dfefa9094d599a2fe4a3e5569557a21408e1df3b/README.md) | `756ef0ee6245391c68fb8e3292841f4e54b22496` |
| converge-1 | [baileyrd/Converge-Continuum: docs/converge_continuum_architecture_v3.docx](https://github.com/baileyrd/Converge-Continuum/blob/dfefa9094d599a2fe4a3e5569557a21408e1df3b/docs/converge_continuum_architecture_v3.docx) | `ea012a862a33336492b69c39836a32e8d974e18e` |
| converge-2 | [baileyrd/Converge-Continuum: docs/converge_continuum_implementation_roadmap_draft.docx](https://github.com/baileyrd/Converge-Continuum/blob/dfefa9094d599a2fe4a3e5569557a21408e1df3b/docs/converge_continuum_implementation_roadmap_draft.docx) | `1ec5e6cff3d78e3ea08bf5c1bbcf1ec48736b5b4` |
| ledger-0 | [baileyrd/ledger: README.md](https://github.com/baileyrd/ledger/blob/78ac10db50a01518edf7827d4c2e2b6f84592510/README.md) | `ceb6b4639393955b5226ff833f8d77a781f9103d` |

### Acceptance regression coverage

| Acceptance | Verification |
| --- | --- |
| Only four approved repositories, exact revisions and ten original artifacts | `original_capture_has_only_approved_revisions_and_artifacts` pins stable IDs, names, privacy flags, commits, paths and raw SHA-256 digests; normal reader validation checks matching URLs, extracted content and observation references |
| Forged text, altered bytes and missing files | `every_artifact_rejects_changed_bytes_missing_file_and_forged_text`: all three mutations for every artifact, including both DOCX files |
| Missing references, bad locators and digest | `locator_and_reference_mutations_reject`: ten rejection cases across projects, links, observations, relationships and evidence |
| Schema errors | `malformed_schema_rejects_before_artifact_access`: future/wrong-type version, null evidence, unsupported enums, four unknown-field locations and a missing required URL |
| Path escapes | `absolute_and_parent_artifact_paths_reject`; on Unix, `artifact_symlink_escape_rejects_even_with_matching_bytes_and_digest` checks canonical containment with otherwise valid bytes |
| Bounded read-only capture, original preservation | Three stdlib Python tests run the existing helper with mocked `gh api` reads only. Exactly 18 approved metadata/commit/file calls; file calls pin revisions. Output goes to a new temporary directory, raw bytes and extraction match the original, and existing output/invalid usage are refused before API access |

Inspected the helper's subprocess boundary: it invokes only `gh api` reads for its fixed repository/path list; the Rust reader uses local file reads, hashing and ZIP/XML parsing. Captured code is treated as text. No credentials were copied or provided to the tests. A local scan of the fixture, helper, ten artifacts and DOCX XML members found no GitHub token, common AWS access-key, private-key header or URL-userinfo patterns. This bounded scan and review found no credentials; it is not a universal secret detector or production authorization implementation. Private Converge and Ledger evidence remains in this private repository and authorized owner environment.

### Commands and results

Pinned Rust 1.93.0; all required checks **passed**:

```
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
git diff --check
```

All 25 Rust tests passed (6 new fixture, 14 registry, 3 CLI, 2 source-contract tests); zero failures or ignored tests. The focused command `cargo test -p portfolio-adapters --locked --test fixtures` also passed. `python3 -B -m unittest discover -s scripts -p 'test_capture_github.py' -v` passed all three offline tests. CI now runs that Python suite alongside the required Rust checks. No live capture was run; the GitHub source checks above were read-only verification, not a replacement capture. No code validation was treated as inapplicable.

Local Markdown targets, source locators, full changed-file scope, unchanged fixture subtree and whitespace were checked before publication. Independent technical review, fresh published-head CI and coordinator acceptance remain required. No self-approval, merge or Done transition. Live synchronization, source-grant enforcement, a richer schema/migration and parent-milestone work remain outside #1005.

## M1.3 / Mill Board #1006 recommendation and continuity demo

Inspected current main `5f772bae55e08476dc149b3133dfc67ab9908942`, tree `d113b13af334458eb9893ef6f439f9ac0f6986b7`, authorities, accepted reuse assessment, domain/app/adapter/CLI code and tests, and both original demo JSON files. GitHub showed no open Portfolio PRs. The signed main commit was reconstructed from the connected GitHub read and matched its exact SHA; its tree matched the existing accepted PR #7 checkout before creating the isolated `codex/card-1006-continuity-demo` branch. No prior merged branch was edited.

Prerequisites were read live: #1004 Done revision 18 with no claim, #1005 Done revision 17. Their independent acceptance records cite [PR #5 review](https://github.com/baileyrd/portfolio_intelligence/pull/5#issuecomment-6752843359) of head `d9894f4fab9ce01b2afd3137584b3d8b228a37cf` and run 42709255422, and [PR #6 review](https://github.com/baileyrd/portfolio_intelligence/pull/6#issuecomment-6753808675) of head `c74390492b1c336ed64cb6d096dec399a64f4d78` and run 42716696700. Their accepted registry/fixture behavior is present on main. The owner reconciled #1004 tracking; no claim or move was retried. Prerequisite CI is historical evidence for those heads only.

No production gap was demonstrated. Reused the original read-only queries, validated fixture reader and snapshot store, without a new implementation or dependency. Expanded `full_cli_flow_persists_and_reports_without_mutating_sources` provides this acceptance mapping:

| Requirement | Executable assertion |
| --- | --- |
| Offline ingest/repeat/restart | Separate CLI processes; first inserted=true, repeat=false; four repositories; reopened report and every context succeed |
| Four repositories and associated projects, five curated observations | Exact source project/repository/observation/relationship fields; every project's context selects its fixture-associated repositories and observations |
| Cited evidence | All ten report evidence IDs retain exact URL, revision, digest and retrieval time; report and Converge context equal original published JSON examples |
| Planned versus implemented extraction | `converge-cargo` is planned at `converge-2`; `mill-cargo` is observed at `rusty-mill-0`; curated classification stays inferred; observed source is not runtime verification |
| Plausible overlap and qualitative confidence | Exactly one Cargo candidate with the two projects/evidence IDs, moderate confidence, explicit documented-plan limit, tradeoffs/possible loss, verified_duplicate=false and no canonical-decision assertion |
| Resumption and missing history | All four projects retain unknown lifecycle and explicit metadata-only activity/completion/blocker/unfinished-work/owner-decision missingness; Converge example preserves purpose and conditional next action |
| Read-only query and source preservation | Unknown project fails with stderr and no success JSON; subsequent report unchanged; database query bytes, original fixture and all ten artifact bytes unchanged |

Pinned Rust 1.93.0; all required checks **passed**:

```
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
git diff --check
```

All 25 Rust tests passed: six fixture, fourteen registry, three CLI and two source-contract cases, zero failures or ignored tests. The focused `cargo test -p portfolio-cli --locked --test cli` passed all three CLI tests. `python3 -B -m unittest discover -s scripts -p 'test_capture_github.py' -v` passed all three offline capture tests. No code check is inapplicable.

The original fixture subtree remains `de6a5a35f235254ff3c627577b2b5a9878d4ab83`; both demo JSON examples retain their original bytes. Source locators and excerpts were checked against the preserved fixture and previously accepted #1005 blob verification; no new live recapture or portfolio scan was performed. Local Markdown targets, full diff and whitespace were checked. This bounded test is not behavioral equivalence, calibrated probability, live source authorization or richer lifecycle/history acceptance. Private derived output remains inside the existing private repository/authorized environment. Independent review and fresh exact-head hosted validation are still required before coordinator merge/Done; no self-approval or closure occurs.

## M1.4 / Mill Board #1019 registry model

Inspected verified current main `8772459b9276c50c5f0988cbe70ef2d247b57900` and its exact tree `864a02b2257838d825c2762deee242f17ffaaeba`, current instructions, kickoff/specification/roadmap, v1 and source-read contracts, accepted draft 2 design, accepted reuse assessment, production code and existing tests. No Portfolio PR was open. Live #1004 and #1018 prerequisites were Done with independent PR #5/#7 acceptance evidence; M0.3 #1017 is accepted. No competing implementation or completed-card operation was started. Command-line GitHub access lacked authentication; the connected GitHub read supplied the signed base commit, whose reconstructed SHA and cached tree matched exactly. No credentials were copied.

The existing v1 model, ports, fixture reader and SQLite store are retained. The separate domain/app model adds no framework, graph engine or external dependency family: SHA-256 and JSON reuse the workspace's existing dependencies. Original v1/source contracts, complete fixture/artifact subtree and original illustrative/demo examples remain byte-identical to base. The new illustrative model example is separate and cannot confer production authority.

| Acceptance | Executable evidence |
| --- | --- |
| Repositoryless research and shared repositories | Domain test validates all four original draft 2 cases after in-memory contract translation; zero repository entities for research; two projects share one repository and one project spans two; independent dimensions and scoped ownership retained |
| Closed contract, identity, references and evidence | Unknown family/field/variant and missing nullable fields rejected; duplicate/dangling IDs, wrong endpoints/value shapes, empty evidence, modified raw bytes/digest, invalid source refs and wrong epistemic basis rejected |
| Hierarchy and temporal revisions | Self/overlapping temporal hierarchy cycles rejected; disjoint half-open intervals accepted; derivation and all supersession families validated; original history/missingness preserved; new batches cannot backdate the prior knowledge watermark |
| Decision authorization | Discovery rejects approval; no/wrong registry, principal, scope, context, choice, effective/approval time or substituted source evidence fails; illustrative production input rejected; default verifier denies. Test-only exact allowlist is not an external authorization service |
| Conflict and historical decisions | Actual app query tests November 3/4/5/6 cutoffs: late contender, later recognition, later append-only resolution; prior null resolution and old evidence retained; half-open effective boundary, unknown support/time, reopening and concurrent successors remain alternatives |
| Applicable support and source loss | Plans do not establish behavior; missing, superseded or inapplicable support cannot establish a canonical choice; revocation suppresses raw data, derived claims, decisions and conflicts without hidden-record tombstones; each query rechecks authorization |
| No inferred lifecycle mutation | Metadata activity and a ten-year query gap leave lifecycle unchanged; plans stay separate; a retirement mention is evidence, while owner-approved retirement mutations are unsupported |
| Compatibility preparation | V1 and registry-model wire families reject each other; original v1 continues validating and CLI regressions pass. Pure transition preserves exact bytes/digest, deterministic explicit mappings; rejects collisions, wrong snapshot, duplicate/incomplete/unreviewed mappings without touching input |

The implementation uses an explicit RFC3339 profile (known offsets, years 0001–9999, arbitrary fractional precision, no leap seconds or unknown offset). Normalized offsets, leap-day/calendar rejection, fractional ordering, half-open intervals and null-bound uncertainty are tested. Recording times must be genuinely assigned by a trusted ingestion host; this in-memory API does not supply a live clock/source adapter. Hierarchy validation conservatively rejects potential cyclic assertions rather than choosing an owner hierarchy from disputed alternatives.

Required local checks run on pinned Rust 1.93.0 (none inapplicable):

```
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
git diff --check
python3 -B -m unittest discover -s scripts -p 'test_capture_github.py' -v
```

All five required checks and the offline Python suite passed: 45 Rust tests and three Python tests, zero failures or ignored cases. All 40 local Markdown targets in the changed documents resolve. Original fixture subtree `de6a5a35f235254ff3c627577b2b5a9878d4ab83`, v1/source contracts and original illustrative/demo bytes match base. This is implementer verification, not independent acceptance. #1019 has no live source/grant/authority adapter, persistent v2 storage, transactional migration, relational projection, cross-snapshot identity continuity inference or network endpoint. #1020 must validate persisted crosswalk/replay, rollback/interruption and continued v1 readability before durable adoption. No source artifact was recaptured, source code executed, canonical decision inferred, self-approval, merge or Done transition performed.

### PR #9 authorization and conflict-overlap correction

[Independent review 6755988162](https://github.com/baileyrd/portfolio_intelligence/pull/9#issuecomment-6755988162) identified two P2s in exact head `96b99308f6ef3377b570719b7ebeb59d0b994789`, tree `70eb52a49e9efb9c01d7a086c7975f46039e9cc1`. Its successful hosted run 42733726740 is historical evidence for that head only. Reconciled the clean local branch and live existing draft PR before correcting; no replacement branch/PR or competing implementation.

Before implementation changes, `cargo test -p portfolio-app --locked --test registry_model review_ --offline` **failed all four new regression tests as expected**: claim-only canonical supersession was accepted, authorized decision replacement without a claim edge remained a candidate, mixed unknown overlap became resolved, and an outside resolution erased overlap uncertainty. The same four tests pass after correction.

- `review_claim_only_canonical_supersession_cannot_borrow_approval` constructs trusted authority from the unchanged envelope, then alters only the untrusted contender claim's supersession. Both structural validation and application acceptance reject the unsupported replacement.
- `review_verified_decision_lineage_controls_replacement_without_claim_edges` uses independently approved decision supersession with the redundant claim edge omitted. Known, partial and unknown effective intervals return definite, outside or possible replacement appropriately. An earlier knowledge cutoff and revoked successor access/authority retain the predecessor; revoked predecessor access hides dependent successors without leaking records.
- `review_known_resolution_preserves_unknown_conflict_overlap` tests missing start, missing end and both unknown on the competing claim/decision while support and resolution are known. Resolution remains uncertain and predecessor recognition only possibly superseded. Losing resolution access retains the original uncertain recognition; losing a contender hides dependent conflicts. Known outside overlap remains outside.
- `review_outside_or_unknown_resolution_does_not_erase_overlap_uncertainty` tests a partially applicable resolution outside the queried instant plus unknown resolution bounds. Neither changes uncertain overlap into resolved or unresolved certainty. Existing fully known resolution, half-open boundary and unknown-support tests remain.

The trusted verifier contract explicitly includes decision supersession lineage. The domain binds every canonical claim supersession edge to that lineage; the application selects only through currently visible, verified decisions and applicable canonical support. No new record shape/version, original contract/fixture/artifact/example mutation, source adapter or #1020 storage work is introduced. All five required local checks and the offline Python suite passed for the correction: 49 Rust tests and three Python tests, zero failures or ignored cases. The six-file correction preserves original evidence/contracts/examples and all 22 local Markdown targets in its changed documents resolve. The exact published correction head is reported in the completion handoff. Independent re-review and current exact-head hosted validation remain required.

## M1.5 / Mill Board #1020 relational projections and migrations

Traceability: [dedicated storage contract](../contracts/v2/PERSISTENCE.md), [`RegistryStore` application seam](../crates/portfolio-app/src/registry_store.rs), [SQLite adapter](../crates/portfolio-adapters/src/registry.rs), [numbered migrations](../crates/portfolio-adapters/src/migrations/registry-1.sql) and [task regressions](../crates/portfolio-adapters/tests/projections.rs).

| Acceptance | Regression evidence |
| --- | --- |
| Deterministic snapshot projection, stable IDs and indexes | Exact input BLOBs, two revision projections, older replay no-op, repeated rebuild/restart equality, all seven kinds, same-label distinct IDs, shared repositories and repair of a corrupted index |
| Migration/restart/failure safety | Checksummed numbered schema upgrade, failure rollback with original database byte equality, future/v1 family rejection without byte/journal changes, publication/rebuild SQL-trigger failures, dropped writer transaction and read-only publication refusal |
| Provenance and conflict history | Exact snapshot/source/revision/retrieval/raw evidence records, canonical decision/uncertain conflict equality with in-memory model, reopening retains predecessors, decision lineage and denied authority |
| Explicit v1 compatibility | Complete persisted digest-scoped crosswalk/checksum, all ten verified artifact BLOBs including original DOCX, exact fixture bytes, restart/replay, source SQLite byte equality/readability, incomplete/changed mappings, collision, missingness/provenance rejection and artifact insertion rollback |
| Corruption and current access | Tampered snapshots/digests/lineage/registry/artifacts/crosswalks fail closed; revoked access on publication/replay/restore/rebuild, cached model filtering and revoked decision authority; stale capture times remain exact evidence rather than fresh observations |

Required validation uses the repository's pinned Rust 1.93.0 and existing supported bundled `rusqlite` 0.41.1 / SQLite family; no manifest or lockfile change. All five required commands passed: `cargo fmt --all -- --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` and `git diff --check`. All 62 Rust tests (including 13 new persistence tests) and three offline Python capture tests passed with no failures or ignored cases. Local Markdown targets in the changed documents resolve; exact commit/publication evidence is recorded in the implementation handoff. Original v1 fixture/artifact/illustrative/example bytes are preserved by Git diff inspection. These checks do not establish live adapter authorization, production canonical decisions, scale, hardware power-loss behavior or generalized automatic semantic conversion. Independent exact-head review and hosted CI remain acceptance gates.

## M1.6 — Mill Board #1021 registry and relationship queries

Base: `2767cc12eb54d26dd7fc42ce215f157ef105babd`, tree `a6d8350d96cf710586a9fb7f310ee11c88f7a764`. Prerequisite #1020 accepted through PR #10 / Done revision 15. The [local query contract](../contracts/v2/QUERIES.md), [application implementation](../crates/portfolio-app/src/registry_query.rs) and CLI use the existing registry model and persistence seam. The only adapter addition loads an integrity/lineage-checked query snapshot; it adds no storage family or schema. Rusty Mill workflow-graph manifest/API were rechecked at the exact assessment revision before retaining the task-specific query traversal.

| Acceptance | Evidence |
| --- | --- |
| Shared repositories, repositoryless projects, capabilities and hierarchy | [Application query regressions](../crates/portfolio-app/tests/registry_query.rs): accepted synthetic shapes, kind/predicate filters, hierarchy graph; original examples stay unchanged |
| Deterministic paginated versioned reads | Same suite: shuffled-input stability, complete ordered page collection, no duplicates/omissions, request/time/visible-snapshot/policy changes and malformed cursors rejected; unknown fields/variants/contracts rejected |
| Bounded traversal, cycles, missing nodes | Same suite: shared-path/undirected cycles terminate, depth/node/edge bounds, directional predicates, missing/inaccessible root equivalence, invalid endpoints refused by existing model |
| Provenance/freshness/conflict uncertainty | Same suite: exact revision/source links, stale retrieval cutoff, unknown source time, retained conflict/uncertain/planned/inferred markers |
| Denied/private-source isolation | Same suite: hidden-only additions leave full responses, visible versions, cursors and graph metadata identical; revoked current access/authority invalidates cursors; default authority suppresses canonical decisions |
| Existing store/app reused through read-only CLI | [CLI regression](../crates/portfolio-cli/tests/registry_query.rs): actual persisted snapshot, explicit policy excludes private evidence, CLI equals shared app query, cached/denied/revoked reads, unchanged DB bytes/no WAL, missing registry fails |
| Integrity and original evidence preserved | [Projection regression](../crates/portfolio-adapters/tests/projections.rs): corrupt stored bytes refuse query load using existing checks; original v1 fixture and published examples remain unchanged |

All five required checks passed with pinned Rust 1.93.0 and cached dependencies: 74 Rust tests and three offline Python tests passed. Required commands: `cargo fmt --all -- --check`; `cargo check --workspace --all-targets --locked`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --workspace --locked`; `git diff --check`. Also run the existing three offline Python capture tests. Local results are implementer evidence, not independent acceptance. No live-service authentication, source freshness claim, canonical approval, scale benchmark, automatic v1 semantic conversion, #1022 or parent milestone acceptance is implied.

### PR #11 deterministic missingness correction

[Independent review](https://github.com/baileyrd/portfolio_intelligence/pull/11#issuecomment-6757419769) of `048bed094e72f27fbe80ba2bd19f7d57dd389992` identified entity missingness returned in envelope order while snapshot hashing canonicalized that same collection. The new full-response shuffle regression failed on that head after matching snapshot/cursor tokens, reproducing the review finding. Entity-row missingness now uses the same deterministic serialization ordering as other supporting collections. The regression reverses entities, evidence, claims, decisions, conflicts and missingness across all four existing synthetic shapes; all four query types and every entity cursor page remain identical, including independently verified synthetic decisions. Original fixtures/evidence and current authorization semantics are preserved. All five required checks, 75 Rust tests and three offline Python tests pass after the correction. Fresh exact-head hosted CI and independent re-review remain required.


## M1.7 — Mill Board #1022 independent registry and slice acceptance

The [acceptance report](discovery/M1-ACCEPTANCE.md) records independently executed scenarios on main `b1a011f65c2fb41de2616e7058572ea40629fdf8` / tree `7933666c7ce794dc741a847b06e9235653dfc580`, verified prerequisites and accepted-head evidence for M1.1–M1.6. The original baseline independently passes all required commands with 75 Rust and three offline Python tests.

Added [clean-versus-upgrade integration regression](../crates/portfolio-adapters/tests/projections.rs), `m1_acceptance_clean_and_upgraded_stores_have_identical_paginated_provenance_after_restart`: real earlier destination schema, immutable successor and replay, rebuild, read-only restart, all four query types, complete paginated-response/cursor equivalence, exact provenance and revoked access. Existing failure/rollback, original v1 artifact/crosswalk, full four-repository CLI and model/query negative suites are rerun rather than replaced. Original source fixtures, contracts, illustrative examples and published demo JSON remain byte-identical.

All five required commands pass after this increment: `cargo fmt --all -- --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `git diff --check`; also `python3 -B -m unittest discover -s scripts -p 'test_capture_github.py' -v`. Pinned Rust 1.93.0, offline cached dependencies, 76 Rust/three Python tests, no failures/ignored tests. Report links/source locators and accepted-head ancestry checked. This independently supports the bounded baseline; coordinator review and exact-head hosted CI are required for this authored acceptance increment. The report retains #1020's trusted-local-store observations and absent live authorization/synchronization/scale evidence. No production implementation, source recollection, self-approval or milestone closure.

## M2.1 — Mill Board #1023 scoped GitHub metadata discovery

[Adapter contract and limits](../contracts/v1/GITHUB-METADATA.md), [implementation](../crates/portfolio-adapters/src/github.rs), [application port](../crates/portfolio-app/src/github.rs), [synthetic raw fixture](../crates/portfolio-adapters/tests/fixtures/github-pages.json) and [16 deterministic transport regressions](../crates/portfolio-adapters/tests/github.rs). Base is live main `2c9292f128706f90fb3ca4cd20af9518859403aa`, tree `731350b30bd30aea8ff5814767b8b107c8b32177`. Accepted #1016 source contracts and #1022 M1 acceptance are preserved; no active competing PR was found.

Coverage: multi-page duplicate/rename/transfer with stable IDs and exact response digest/scope/URL; private/public/archived/fork status; both owner and ID filtering; explicit private-user and public-user routes; unavailable instead of deletion; interrupted collections/later route denials discard earlier rows; 401 and revoked/changing grants disclose no records; source negotiation, opaque continuation and invalid scope/version/view/grant; token Debug/body/link and escaped-JSON reflection; off-origin, credential-bearing, path/owner/query/port/cycle/duplicate malicious next links; redirects, transport failures, 429/5xx, malformed/oversized responses, row/page bounds. No network server, socket, live token, clone or source execution is used.

Required validation uses pinned Rust 1.93.0 and cached locked dependencies, plus the existing offline Python capture tests. Completion reports record exact commands/results/commit/tree; local success remains implementer evidence until independent review and current exact-head CI. Full M2 synchronization, concrete transport/grant enforcement, persistence/checkpoints/backoff and scale remain deferred.

Final local results: `cargo fmt --all -- --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `git diff --check`, and `python3 -B -m unittest discover -s scripts -p 'test_capture_github.py' -v` all pass: **92 Rust tests (16 added), three Python tests**, no failures/ignored tests. Changed-document local links and original fixtures/registry v2/source-example trees checked. Full log is retained outside the repository as `card1023-final-validation.log`; it contains synthetic/local test output, with no live credential or enumeration.

## M2.2 — Mill Board #1024 incremental sync and conditional refresh

[Contract and limitations](../contracts/v1/GITHUB-SYNC.md), [application service/ports](../crates/portfolio-app/src/sync.rs), [existing GitHub adapter extension](../crates/portfolio-adapters/src/github/incremental.rs), [SQLite adapter](../crates/portfolio-adapters/src/sync.rs) and [synthetic regressions](../crates/portfolio-adapters/tests/sync.rs). Accepted prerequisites #1023/#1020 were freshly verified; current main `775cc044c8fb09480030127faf1e428c17327f6f` has no competing PR at dispatch. Existing assessed Rusty Mill transport/SQLite seams and merged local implementations are reused/evaluated, without a new dependency family.

| Acceptance | Regression evidence |
| --- | --- |
| Interruption/restart, overlapping pages, stable identity/replay | Three-page failure and reopened destination resume page two; repeated IDs deduplicate; changed name retains same stable identity; refresh through 304/200 adds no duplicates |
| Checkpoint only after committed data | SQLite triggers abort input or final checkpoint writes; all rows/cache/evidence roll back while previous checkpoint/data survive; retry succeeds after fault removal |
| Concurrent writers and current access | Two connections reject stale expected checkpoint; grant revoked by transport or before final commit rolls back; denied history fails closed; revoke/restore uses a new binding and no old ETag |
| Conditional cache consistency | 304 retains original raw rows, retrieval time, hash and continuation; records check time/replacement weak ETag; no cache/sent validator, body, Link or corrupted cache/checkpoint fails closed; 200 without ETag clears validator |
| Content/revision hashes, unchanged analysis inputs | Identical canonical JSON with different raw formatting deduplicates; changed metadata timestamp creates a new version; exact raw variants/response hashes remain in page evidence |
| Private scope, provenance and compatibility | Only authorized raw rows persist; outside-owner IDs are unavailable; decoded credential echoes/header injection fail; scope/policy change isolates cache; explicit route identity reuse is rejected; future/other databases stay byte-identical |
| No false deletion/coverage | 403/404/429/5xx/redirects leave checkpoint/data unchanged; shrinking enumeration preserves historical inputs; page-number source consistency limit is explicit |

Run all five required commands and the existing offline Python capture tests. Exact local results/logs and final commit/tree are reported at completion; independent acceptance and exact-head hosted CI remain required. Tests do not exercise a live HTTP stack, remote grants, upstream snapshot consistency or downstream analysis. Unchanged v1/v2 fixture/artifact/example trees and changed-document relative links are checked separately.

Final local validation: all five required commands, staged diff whitespace check and the existing offline Python suite pass on pinned Rust 1.93.0: **110 Rust tests (18 added), three Python tests**, no failures or ignored tests. Full command/output log: `card1024-final-validation.log` outside the repository. Changed-document relative links resolve; original fixture/artifact, registry v2 and source-example trees are unchanged. These results are implementer evidence, not independent acceptance.

### #1024 duplicate-key credential preservation correction

Independent review of local commit `d4f73e9a7e875146c6e076a8943edd8edf056700` found that overwritten JSON members remained in preserved `RawValue` bytes while escaping the decoded `Value` credential scan. Before changing production code, seven new Rust regressions failed: each ambiguous row successfully committed two inputs, one page cache, one evidence page and one checkpoint. The raw synthetic credential starts with a literal JSON Unicode escape; no real credential is used. Full failure output is retained separately as `card1024-duplicate-key-reproduction.log`, with the original final-validation log preserved.

The parser now rejects duplicate decoded keys recursively before the lossy `Value` parse. Tests cover top-level/nested duplicates, escaped-equivalent keys, overwritten string/object values, arrays and harmless duplicates; every rejected page leaves inputs/cache/evidence/checkpoints empty even when preceded by a valid row. A valid-row regression preserves exact raw bytes and deduplicates equivalent key ordering/escapes. A separate cache test seeds the old parser binding and proves the corrected parser starts unconditionally without exposing/reusing its inputs, ETag or checkpoint, while preserving the old evidence. Internal binding `github-sync-v2` is independent of unchanged source major 1, registry v2 and sync schema 1. No dependency changes or live calls occur.

Corrected local validation passes: focused sync suite **27/27**, full workspace **119 Rust tests**, and **three Python tests**, with no failures/ignored tests. All five required commands pass, as do changed-document relative links and unchanged original evidence/contract-tree checks. Complete corrected output is retained in `card1024-duplicate-key-final-validation.log` alongside the initial failure log and untouched original `card1024-final-validation.log`. No GitHub writes or publication attempts occurred during this correction; independent final review and hosted exact-head CI remain pending.

### #1024 reserved RawValue marker correction

Source review of local head `55d3689fd2ea7e895fe6c4166832a9ec1883d5a8` identified an additional credential-preservation path: pinned serde_json 1.0.154 `src/value/de.rs` reparses the string under a first `$serde_json::private::RawValue` object key when `raw_value` is enabled. Its inner duplicate members bypassed outer unique-key validation and were overwritten before the credential scan. Five actual adapter regressions failed before production changes, each committing two inputs, one page, one evidence record and one checkpoint. Distinct initial failure output is retained in `card1024-reserved-marker-reproduction.log`; previous duplicate-key red/green and original validation logs are unchanged.

The bounded fix rejects that decoded reserved object key at every depth, before canonical `Value` parsing. Regressions cover top-level/nested markers, escaped-equivalent marker names, arrays, marker strings wrapping duplicate string/object members and a harmless marker control that would otherwise alter JSON semantics. Every rejected page commits no state. Ordinary JSON-looking strings, including strings containing marker-looking JSON, stay opaque data and preserve exact raw bytes. Existing canonical deduplication/authorization/transaction regressions remain intact. Parser binding `github-sync-v3` rejects reuse of both v1/v2 parser caches, inputs and checkpoints without erasing evidence or changing source major 1, registry v2 or sync schema 1. No new dependency family, live call or GitHub write is introduced.

Reserved-marker corrected local validation passes: focused sync **33/33**, full workspace **125 Rust tests**, and **three Python tests**, no failures or ignored tests. All five required commands pass. Complete corrected command output is retained separately in `card1024-reserved-marker-final-validation.log`. Changed-document relative links resolve and original evidence/contract trees remain unchanged. All earlier logs are preserved; no GitHub write or publication attempt occurred. Independent review and hosted exact-head CI remain pending.

## M2.3 — Mill Board #1025 API limits and access changes

[Contract section](../contracts/v1/GITHUB-SYNC.md#api-limits-and-access-changes), [retry policy](../crates/portfolio-adapters/src/github/retry.rs), [sync outcome](../crates/portfolio-app/src/sync.rs) and [synthetic fixtures](../crates/portfolio-adapters/tests/retry.rs).

| Acceptance | Regression evidence |
| --- | --- |
| 429 / rate-limited 403 | Retry-After 7s and reset +30s each wait exactly once, then complete (5 requests); reset beyond the per-wait cap makes 1 request, no wait, halts with later endpoints skipped; discovery retries and never reports a limit as missing |
| 403 / 404 / redirect access loss | Inaccessible endpoints are stale, not retried (1 request each); other endpoints complete; earlier inputs for the lost owner stay in history |
| 5xx and timeouts | 500/502/503/504 make exactly 4 requests with 1s/2s/4s waits, then stale; a timeout retries once; a hard transport failure is not retried |
| Cancellation | Before a request (0 requests), during a rate-limit wait (1) and inside the transport (1): endpoint stale, rest skipped |
| Preserved checkpoints | Stale runs leave the checkpoint byte-equal; a later run resumes at page 2 |
| Access changes | 401 aborts after 1 request; a grant change during backoff aborts before the next request |
| No secret logging | HTTP-date or token-bearing rate headers stop without waiting; Debug of outcomes and policy never contains the token |
| Bounds | Unit tests validate policy limits (1–10 attempts, ≤1h budget), exponential cap, header parsing and wait budgeting |

Local validation on Rust 1.93.0: all five required commands pass; **142 Rust tests** (17 added), three Python tests, no failures or ignored tests. Existing sync and discovery fixtures were updated only for the new outcome type and constructor arguments. Independent review and exact-head hosted CI remain required.

## First live slice (D39/D45)

| Check | Evidence |
| --- | --- |
| Child curl environment cleared (token variable and an unrelated secret absent, PATH and Windows `SYSTEMROOT`/`WINDIR` kept, stdin auth intact) | `portfolio-cli/tests/live.rs` |
| `token_env` aliasing a forwarded name (`NO_PROXY`, `no_proxy`, `PATH`, `Https_Proxy`, `SystemRoot`) refused before spawn, token never printed | `portfolio-cli/tests/live.rs` |
| Token never in argv; flags forbid redirects/non-HTTPS | `tests/curl.rs` stand-in curl records argv and stdin |
| 304, redirect, 401, timeout/connect/other exits, oversize body, missing program | `tests/curl.rs` |
| Header parser fails closed (duplicates, no terminator, HTTP/2, bad status, body bound) | `tests/curl.rs` |
| RFC 3339 clock | known instants incl. a leap day |
| Latest-version view: order, tie-break determinism, malformed rows | `portfolio-app/tests/sync_view.rs` |
| Process-level sync → repos, repeat no-op, exit 2 on stale, missing token/database, no token in output | `portfolio-cli/tests/live.rs` |

Not covered: real TLS/network (separately authorized live smoke), a revoked token against GitHub.

## M3.1 — Mill Board #1028 capability taxonomy (B1)

| Check | Evidence |
| --- | --- |
| IDs depend on registry, contract and location only; case, registry, repository and locator changes give new IDs; field framing and kind domain separation prevent collisions | `portfolio-domain/tests/taxonomy.rs` |
| Hostile identity input (empty, control characters, over 512 bytes) rejected | same |
| Same label/different contract stays two capabilities; one capability with implementations in two repositories | same |
| Planned versus observed and inferred versus observed stay distinct; a location must match its provision's status | same |
| Label edit keeps IDs; relocation changes the implementation ID (documented consequence) | same |
| No canonical or owner-approved claim without a decision | same |
| Revoked evidence leaves no capability, provision or count through the registry view | `portfolio-app/tests/registry_model.rs` |

Residual increment: [TAXONOMY.md](../contracts/v2/TAXONOMY.md) golden vectors and negative inputs are checked by `portfolio-domain/tests/taxonomy_contract.rs`. Not covered: a reviewed `contract` vocabulary (residual of #1028). The five required checks and three Python capture tests pass locally on Rust 1.93.0.

## M3.2a — Mill Board #1031 subset (#1470) content reads and extractor (B2)

| Check | Evidence |
| --- | --- |
| Observed/planned candidates with exact commit, path, blob, SHA-256, line, excerpt, analyzer; deterministic | `portfolio-domain/tests/content.rs` |
| Same name in two repositories gets distinct contracts | same |
| Unsupported shapes are gaps; hostile text inert; excerpt and id bounded | same |
| Fenced code is skipped: a `#` line inside a fence neither ends the section nor yields a candidate | same |
| Bullets under sub-headings count; status inherits from the nearest heading; a sibling heading ends the section | same |
| Selection: safe paths, README first, sorted, file cap | same |
| Denied, unavailable, missing, truncated, unsupported, hash mismatch and wrong revision stay distinct; oversize file never parsed; no usable files invents nothing | `portfolio-app/tests/content.rs` |

Not covered: live adapter, Cargo parsing, reanalysis skipping, durable publication, the non-disclosing denied/missing query marker, the four-repository golden oracle (needs the adapter). Required checks pass locally on Rust 1.93.0.

## M4.1a — Mill Board #1038 subset (#1472) overlap candidates (C)

| Check | Evidence |
| --- | --- |
| Differently named supported overlap cites both sides, behavior-not-compared and a next action | `portfolio-domain/tests/overlap.rs` |
| Same name alone never supported: unverified name match; same name with disagreeing text is a labelled negative | same |
| Undescribed sides never agree, even with multi-word or reordered names | same |
| One contract described two ways keeps one output order for every input rotation and reversal | same |
| Unrelated pairs yield nothing; same-repository pairs are skipped | same |
| Planned side labelled and never supported | same |
| Stale and conflicting inputs flagged with missing-comparison text | same |
| Bounded, truncation reported, independent of input order | same |
| Revoked source leaves no trace and equals a world where it never existed | `portfolio-app/tests/overlap.rs` |

Not covered: the curated four-repository oracle (needs the content adapter), stored output, CLI query, threshold tuning. Required checks pass locally on Rust 1.93.0.

## M5.1a — Mill Board #1046 subset (#1474) registry publication mapper (D)

| Check | Evidence |
| --- | --- |
| Valid envelope; repository-scoped capabilities; observed/planned kept; raw sync bytes and exact excerpts retained; round trip through `taxonomy::index` | `portfolio-app/tests/publication.rs` |
| Replay returns `previous` unchanged; output independent of input order and byte-identical | same |
| Changed content appends, keeps every prior record, passes the successor check; backdating refused | same |
| Rename keeps ID, updates label, adds a version | same |
| Unmapped repository not attached; tampered sync bytes rejected before publication | same |
| Incomplete sync and extraction gaps stay explicit `missing` records | same |

Not covered: transactional publish, crash/stale-writer recovery, grant-filtered view, CLI, live data. Required checks pass locally on Rust 1.93.0.

## M5.1b — #1475 transactional publish coordinator (local implementer evidence)

`crates/portfolio-app/tests/publish_coordinator.rs` (10 tests, in-memory store and journal that enforce the real store's validation): ack and idempotent replay; crash before the write, after the write before the mark, and after the ack; an error after a landed write still acks; stale writer and stale recovery refused with no write; store failure, corrupt sync bytes and unsupported schema leave the accepted state byte-identical; grants rechecked on write and replay; provenance and gap labels append-only. Concurrency safety is not claimed (no compare-and-swap).

## M5.1c — #1476 current-grant-filtered capability view (local implementer evidence)

`crates/portfolio-app/tests/capability_view.rs` (8 tests, mapper-built registry): labels and no cross-repository equivalence; revocation (after publish, between calls, on a cached model) equals the never-existed dataset and leaks no ids; denied and nonexistent lookups are identical; no grant shows nothing; bounds and explicit truncation; stale evidence and declared gaps labelled; an incomplete sync's whole-registry `repository_inventory` gap is shown to any caller who sees at least one entity (also on a lookup that matches nothing) and to a caller with no access the output equals a complete sync's. Not covered: CLI, query contract, live data.

## M5.1d — #1478 capability-query CLI (local implementer evidence)

`crates/portfolio-cli/tests/capability_query.rs` runs the real binary against temp SQLite registries populated through the library (7 tests): stable labelled JSON and byte-identical database after a query; pagination visits each capability once; a cursor is rejected with one diagnostic when the request, the grant or the visible data changed between pages, or its binding is forged; a revoked grant equals a dataset that never had the records, and no grant gives an empty exit 0; a partial registry exits 2 with a valid body; bad bounds, wrong contract, bad cursor and a missing database exit 1 with no stdout and create nothing; help lists the command. `crates/portfolio-app/tests/capability_view.rs` adds the cursor test (hidden and unknown IDs give one error). Not covered: publish command (child 5), live data.

## M5.1e — #1479 publish command (local implementer evidence)

`crates/portfolio-adapters/tests/publish_cas.rs` (4 tests): compare-and-swap refuses a moved head and a stale recovery with no write; the coordinator over SQLite and the file journal recovers a crash before the write in a fresh process; the journal is atomic, prunes finished intents and rejects corruption. `crates/portfolio-cli/tests/publish.rs` (4 tests, real binary, stand-in curl): sync, publish and capability-query with no hand-edited fixture; identical replay is a no-op; denied grant, unknown fields and a missing sync database write and journal nothing; incomplete sync publishes an explicit gap and exits 2. The mapper regression test covers wire bytes that differ from the canonical hash. Not covered: live extraction, live GitHub.

## M5.1f — #1424 live runtime residual (local implementer evidence)

`crates/portfolio-adapters/tests/curl_tls.rs` (5 tests, real `curl`, loopback TLS): a 200 with ETag is framed and carries the bearer token; a matching validator gives 304; a redirect is reported inaccessible and never requested; a body over the bound is refused; 401 aborts; an untrusted certificate fails closed before any request reaches the server. Covers D3 and F1 transport behaviour against the real binary. Not covered: live GitHub (#1425, separately authorized), request timeouts against a real stall, signal cancellation reporting, Windows.

## M5.1g — #1482 content-read adapter (local implementer evidence)

`crates/portfolio-adapters/tests/content_read.rs` (19 tests, scripted transport, no network): the exact request sequence with no recursive, `/contents` or raw route; extraction over the adapter; branch resolution inside the fence and rejection of wrong ref, tag, short SHA, list bodies and unsafe branch names with zero requests; a replaced, transferred, hidden or redirected repository stops after the first request; an identity change during acquisition discards the fetched file; missing path and commit; symlink, submodule, directory and mid-route symlink unsupported; truncated, no-flag, wrong-SHA and duplicate-entry trees fail closed; an oversized file, and one too large for a single 1 MiB response whatever `max_bytes` allows, is truncated without fetching the blob; same-length tampered bytes, a short decoded body, a blob size other than the tree's, wrong SHA, wrong encoding and bad base64 are all `hash_mismatch`; non-UTF-8 unsupported; 403/500/304; a grant change mid-read stops the next request; unconfigured scope, ID, commit and path reach no network; duplicate JSON keys and a credential echo. `src/github/gitobject.rs` unit tests: SHA-1 known answers (empty, "abc", the 56-byte padding case, one million `a`), Git blob IDs, strict base64. Not covered: live GitHub (#1425), a CLI extraction command, per-slot budgets.

## M5.1h — #1483 extract command (local implementer evidence)

`crates/portfolio-cli/tests/extract.rs` (6 tests, real binary, URL-routed stand-in curl): extract pins the resolved commit, writes exactly the `publish` file shape with the expected contract IDs and commit in evidence, never requests recursive, `/contents` or raw routes and never writes the token; a re-run is identical except the read time; an absent file is a listed `missing` gap with exit 0; a denied repository exits 2, writes the gap and requests nothing further; an unavailable blob exits 2; no `content` section, an unknown route, a missing bound and an unknown key exit 1 with no output file and no request. Not covered: live GitHub, a chained sync-extract-publish run.

## M7.1 — #1046 remainder agent query (local implementer evidence)

`crates/portfolio-app/tests/agent_query.rs` (8 tests): describe, label-only similarity/duplicates, evidence-only context/relationships/priorities/next actions, hidden = missing = absent, revocation equals never-existed across seven queries (no hidden IDs), paging covers each row once with a stable snapshot and one cursor error, contract/limit refusal, partial marking. `crates/portfolio-cli/tests/agent_query.rs` (2 tests, real binary): read-only, exit 2 when partial, revoked source and bad cursor. Not covered: live data, hosted API.

## M7.2 — #1047 MCP stdio (local implementer evidence)

`crates/portfolio-adapters/tests/mcp.rs` (5): discovery and version negotiation, structured calls and in-band tool errors, JSON-RPC error codes with the session surviving, silent cancellation, no write methods. `crates/portfolio-cli/tests/mcp_serve.rs` (1, real process over stdio): discover, call, argument errors, revoke a repository mid-session and see no trace. `agent_query` tool mapping test in the app crate. Not covered: a third-party MCP client, in-flight cancellation (none possible).

## M7.3 — #1048 workbench (local implementer evidence)

`crates/portfolio-cli/tests/workbench.rs` (2): self-contained page with no external reference, bundle content, revoked source leaves no trace, partial exit 2, hostile `</script>` escaped, template marker check. `scripts/test_workbench.js` (Chromium, run by hand, passed): list and scope, arrow keys, view switching with persistent scope, filter empty state, relationship navigation and Backspace, no page errors, no network. `scripts/test_workbench_qualifiers.js` (Chromium, synthetic bundle, run by hand, passed; fails on the template before the fix): Priorities shows `dates uncertain` and `stale` for the uncertain, stale claim and neither for the certain, fresh one. Not covered: CI browser run, screen-reader testing.

## M7.4 — #1049 planning preview (local implementer evidence)

`crates/portfolio-app/tests/planning_preview.rs` (5): proposal with evidence and prompt with exactly one board read, existing-card match, other-project cards ignored, unavailable board labelled, stale/hidden/unknown selection and the board not consulted. `crates/portfolio-cli/tests/plan_preview.rs` (1, real binary): board export untouched, missing board unavailable, unknown field refused. Not covered: live board.

## M7.5 — #1050 end-to-end (local implementer evidence)

`crates/portfolio-cli/tests/e2e_m7.rs` (3): see [M7-ACCEPTANCE.md](M7-ACCEPTANCE.md). Not covered: live sources, third-party client, large registries.

## M4.1 — #1033 knowledge import

`crates/portfolio-adapters/tests/knowledge_import.rs` and unit tests in `portfolio-domain::knowledge` cover repeat import, revision append, malformed/oversize/duplicate/wrong-scope input, cancellation with resume and stale checkpoints, unknown-coverage no-delete, complete-coverage tombstones with byte retention, restore, and chunking of large messages. Python checks are inapplicable.

## M4.2 — #1034 RemindMe retrieval

`crates/portfolio-adapters/tests/remind_me.rs` (fake service) covers expired, dormant, conflicting, superseded/unknown states, redaction of sensitive and secret-looking content, record/page budgets, service trimming, unavailable/unauthorized/version/capability failures, a failing later page, and found/missing/unavailable originals. Unit tests cover scrubbing and timestamp parsing. Python checks are inapplicable.

## M4.3 — #1035 Ledger seam

`crates/portfolio-adapters/tests/ledger.rs`: disabled status with prerequisite, available/unavailable/version-mismatch fixtures, exact id/temporal/scope preservation, and malformed/wrong-scope/duplicate/empty-id/bad-digest exports. Python checks are inapplicable.

## M4.4 — #1036 candidates

`crates/portfolio-adapters/tests/candidates.rs`: proposal vs decision stance, exact quotes and locators, repeated names, ambiguous ownership, never-established ideas, superseded/conflicting memories, link-only ids, redacted memories, determinism. Python checks are inapplicable.

## M4.5 — #1037 resumption context

`crates/portfolio-cli/tests/resume.rs` runs the CLI against golden fixtures: dormant-but-not-abandoned, conflicting evidence, unavailable sources, citation merging, staleness, missing fields not invented, bad input. A candidates test covers the feed. Python checks are inapplicable.

## Independent review follow-up (M3-M5, PRs #57-#75)

Fixes for `/mnt/project-files/reviews/independent-review-m3-m5.md`, each with a regression test: RemindMe `returned` overflow (`remind_me.rs`); depgraph marks a repository incomplete when a dependency has no usable source (`depgraph.rs`); unreadable `as_of` or `valid_until` is a `RetrievalGap`; `scrub` covers more token families; memory-derived resumption items carry the revision time; inline `package = { name }` is read and a nameless one is a gap; Ledger `Unauthorized` is `denied`, not `unavailable`; owner decisions attach to a pair only when they name nothing outside it; M3 golden counts are pinned to a fixture digest. Not fixed here: store `record()` cloning (#57), Ledger export validation (latent, no consumer), the Interfaces dimension staying `Unknown` (#72), and the contract-file approval question.
