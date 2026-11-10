# MVP v1 evidence-backed gap analysis

Investigated November 10, 2026 against main `d8899b1eb04b218d9c178348d7d6fce164f76a75` (tree `2581304728948ab30b6fe2fa75152f0e64c027f2`). Repository implementation and contracts win over stale status prose; Mill Board is the work registry. Readiness labels below assess the full MVP criterion, not whether a smaller historical card was accepted.

## Current implementation and work

M0 #996 and M1 #997, including #1015–#1022 and #1004–#1006, are Done. #1023 Done revision 16 (PR #13), #1024 Done revision 19 (PR #14). M2–M7 remain open. All visible project cards were inspected including archived cards; no current card claim or structured execution link was present at inspection. This does not prove all external agent sessions are idle.

| Evidence | Verified meaning |
| --- | --- |
| PR #13 merged implementation `905d6b0039e03562bbcee4d62d57c43b5e666444`, main merge `775cc044c8fb09480030127faf1e428c17327f6f` | Injected-transport scoped metadata policy, not a socket/credential runtime. `contracts/v1/GITHUB-METADATA.md`. |
| PR #14 merged as baseline main above; implementation `7e821e2b1963582bfee78439462b880f95c30faf` | Transactional page evidence, checkpoints, ETag/content dedup and parser hardening. `contracts/v1/GITHUB-SYNC.md`. No live runtime, analyzer or current-state query view. |
| Main hosted validation [42805660300](https://github.com/baileyrd/portfolio_intelligence/actions/runs/42805660300) | Success on exact baseline main. Local baseline validation is recorded below; neither is MVP acceptance. |
| [PR #16](https://github.com/baileyrd/portfolio_intelligence/pull/16), head `59976f4c59b9a3681f0bdca8ab9037f549860553` | Open recovery implementation for #1025. Full changed-file list, retry/sync contracts and status semantics inspected. [CI 42824111462](https://github.com/baileyrd/portfolio_intelligence/actions/runs/42824111462) succeeds on this head. Submitted COMMENTED review at this head attests separate Claude session, full diff and 142 passing tests, verdict no blockers. Not merged or independently re-accepted by this planning author. Same GitHub account as author; do not mistake COMMENTED for GitHub APPROVED. |
| PR #16 review follow-ups | Past reset can cause zero wait (still attempt-bounded), config errors are source-unavailable, unusual denied response body can fail conservatively, discovery cancellation is generic. First CLI caller must check `is_complete()`. Assess a small follow-up on existing ownership; do not duplicate #1025. |
| [PR #15](https://github.com/baileyrd/portfolio_intelligence/pull/15), head `a2c8c6b0959bcb334252af73076fd0adbb111f5a` | Open agent/design pack. [CI 42840051927](https://github.com/baileyrd/portfolio_intelligence/actions/runs/42840051927) succeeds; no submitted review at inspection. Decision/open-question pack inspected as proposed evidence, not authority over main. Not an extraction/runtime implementation. |
| #1025 Blocked revision 18, unclaimed | Board comments supersede earlier blocked Codex startup: admin records owner-directed Claude takeover and PR #16; original task `01a1c530-a149-738f-a28d-ae75187fd0e3` is superseded, no new dispatch. Board has not yet recorded the later PR review. Preserve state pending coordinator reconciliation/merge. |

No independent review or merge was performed in this planning task. Existing PR heads, CI and claims must be refreshed before any dispatch/merge. `PROJECT-STATUS.md`, architecture and roadmap contain historical pending statements for already accepted work; this report and appended status checkpoint disambiguate without rewriting history.

## Criterion matrix

Effort is additional engineer-days, including focused tests/docs but excluding queue/owner/network delays. Rows sharing a work package are not additive. H/M/L are relative risks; dependencies and task estimates are expanded in [delivery plan](MVP-V1-DELIVERY-PLAN.md).

| ID | Existing implementation / supporting evidence | Readiness | Remaining work; card; dependency; risk / effort |
| --- | --- | --- | --- |
| D1 | `adapters/src/github.rs`, `tests/github.rs::paginated_fixture_deduplicates_by_id_and_preserves_transfer_metadata_scope_and_digest`; accepted #1023 | Partial | Actual transport/policy/grant/CLI enumeration; #1424 after #1025; H / 2–4d package A |
| D2 | `tests/github.rs` malicious pagination, private route/name reuse and transfer tests, #1023 | Partial | Repeat through production transport/current projection; #1424/#1046 after A; M / A+D |
| D3 | Main rejects failures safely, `tests/github.rs::redirects_rate_limits_and_transport_failures_are_not_empty_success`; PR #16 adds retry/cancel/endpoint states | Partial | Accept existing #1025 PR; wire status and test real transport boundaries; #1424; H / 0.5–1d review plus A |
| P1 | `tests/sync.rs::interruption_restart_overlap_and_replay_preserve_all_inputs`, `tests/registry.rs`, `tests/projections.rs`; #1020/#1024 accepted | Partial | Persist extracted capabilities and prove one CLI dataset restart/idempotence; #1046 after B/C; H / 2–4d D |
| P2 | `tests/sync.rs` atomic checkpoint/input failure, stale writer, damaged checkpoint tests; accepted #1024 | Partial | Integrated transport-to-projection crash/replay and publication acknowledgment; #1046/#1425; H / D+E |
| P3 | `tests/sync.rs::cache_revalidation_preserves_evidence_and_records_check_time`, shrinking enumeration; history contract explicitly forbids current-inventory interpretation | Partial | Current authorized per-repository selection/freshness view, partial-state propagation; #1046 after A/C; H / D |
| C1 | `fixtures/portfolio-v1.json` has five authored observations, no automatic extractor; v2 model accepts evidence-backed claims | Missing | Minimal taxonomy #1028; bounded evidence reader/extractor #1031 (Cargo seam #1029 as needed); depends on reviewed MVP dependency decision; H / 3–6d B |
| C2 | Fixture reader hashes/artifact/excerpt tests; v2 `tests/registry_model.rs`; metadata hashes are not commits | Partial | Authorized commit-pinned content read + analyzer provenance and invalid-evidence rejection; #1031 after #1028/read-contract review; H / B |
| C3 | `app/src/lib.rs::identify_overlaps` groups curated labels, always advisory/unverified; `cli/tests/cli.rs` proves demo. It does not compare functions | Partial | Non-name-only support/counterexample oracle and access-filtered current candidates; #1038 subset after B; M / 1–2d C |
| C4 | v2 missingness and `registry_query.rs`; source contracts, sync access-loss tests | Partial | Extractor truncation/unsupported/missing and denied-output E2E; #1031/#1046 after B; M / B+D |
| Q1 | `cli/src/main.rs`: ingest/report/context(v1), registry-query(v2); `cli/tests/registry_query.rs`; #1021/#1022 accepted | Partial | Connect sync/extraction to v2 registry and repository/capability/overlap CLI; #1046 after A/B/C; H / D |
| Q2 | v2 grant-filtered queries/cursors and `app/tests/registry_query.rs`; local policy is only operator input, v1 report is unfiltered | Partial | Trusted current-grant composition, invalidation and no bypass through v1/derived results for live data; #1424/#1046; H / A+D |
| F1 | PR #16 endpoint Complete/Stale/Skipped, not on main | Missing | Expose truthful CLI status/exit/freshness; #1424/#1046 after accepted #1025; H / A+D |
| R1 | Baseline hosted CI green; required checks defined in AGENTS/CI, prior independent acceptance recorded in Board | Partial | Final integrated exact-head checks and separate reviewer; #1425 after all packages; M / 1–3d E |
| R2 | README offline demo and `cli/tests/cli.rs` four-repository roundtrip; no clean-install live workflow | Partial | Independent clean-install full cohort, command docs and measured limits; #1425 (reuse #1032/#1027 fixtures, not full milestone closure); M / E |
| R3 | GitHub read credentials available; `gh`/connector access succeeded for investigation only. No production product transport/CLI exists | Blocked | Separately authorized scope/content cohort and product smoke after A–D; #1425; M / 0.5–1d within E, access delay unbounded |
| R4 | Accepted registry schema/migration/rollback/corruption tests, future-schema refusal; sync transaction tests | Partial | Integrated failed publication, consistent backup/restore and operator recovery demonstration; #1046/#1425; H / D+E |

Nothing in this matrix claims that storage and identity must be rebuilt. The critical gap is composition plus evidence extraction and independent whole-workflow acceptance. Broader Cargo/continuity/graph work is not technically necessary for documentation-backed candidate discovery, but the existing Board prerequisites require an explicit reviewed change before that shorter sequence is dispatchable.

## Investigation validation

Pinned Rust 1.93.0 was installed into the existing workspace-owned toolchain location because Rust was absent from PATH. All five AGENTS checks passed locally on unchanged baseline Rust code: fmt, workspace/all-targets locked check, warnings-denied clippy, workspace locked tests and diff check. The three offline Python capture tests also passed. These are investigation checks, not independent release acceptance; planning-head hosted results are reported on the PR. No live product smoke was run: the binary cannot invoke live sync. No whole-account enumeration was authorized or performed by this investigation.
