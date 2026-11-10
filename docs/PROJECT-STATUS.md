# Project status

## Verified checkpoint

Bootstrap PR #1 merged at `e721c011031e7eef99b24f6f6943fa6dd9348362` from exact head `006452c1c94b2683f32f1221dc11d5c0c5bb4c53`. Its hosted Rust validation succeeded. GitHub showed no submitted independent review for that head, so the merge establishes what is on main while the linked Mill Board acceptance gates still apply.

Implemented: four modular Rust crates, versioned validated fixture, four projects/repositories, five curated capability observations, ten source artifacts, one project relationship, SQLite transactional snapshots, idempotent ingestion, read-only CLI report/context, advisory overlap and uncertainty-aware resumption context. Source hashes and extracted DOCX text are checked. CI configuration is included; consult live head-specific Actions for hosted results.

The #1019 working increment below adds the independent in-memory registry model; it is pending independent acceptance. Planned: runtime adoption of that model, durable compatibility migration, relational graph projections, incremental GitHub synchronization, automated Cargo/semantic analysis, authenticated source adapters, MCP/API/workbench, behavior-based duplicate comparison and configurable prioritization. The bootstrap implements only the offline first slice. Full-history ChatGPT access, automatic classification and source mutations remain outside its scope.

## Authority and resume

Read CHATGPT_WORKFLOW.md, AGENTS.md, docs/KICKOFF.md, docs/architecture/SPECIFICATION.md, contracts/v1/README.md, docs/discovery/ASSESSMENT.md and docs/roadmap/PLAN.md. Verify current main and active PR; inspect commits after this checkpoint. Record the merged head and the corresponding card acceptance evidence.

Mill Board mapping and alias limitation: docs/roadmap/MILL-BOARD.md. Foundation approved November 9, 2026; repository spelling supplied afterward by owner. Dated milestones are deferred because no target dates were supplied.

## Roadmap resume

Mill Board root #1014 governs leaf order. #1015 is Done. The repository owner confirmed approval of PR #2 head `ab44a2a9025d8f511b37e0db01337af473c4d1b5`, which passed all five required checks and merged as `75b89fb703ba36a3d14fddc77691f6a2f004fb8b`. The [reuse assessment](discovery/ASSESSMENT.md) is on main.

#1016 is Done after independent review and PR #3 merge. Reviewed head `f7f5516971f76e674b7fb23ffc0cd32225449bf7` passed [hosted validation run 42680884185](https://github.com/baileyrd/portfolio_intelligence/actions/runs/42680884185). [Independent review](https://github.com/baileyrd/portfolio_intelligence/pull/3#issuecomment-6751042075) and expected-head merge produced verified main `7ac23eb6805776dacff4588f912b2019824aef56`, tree `5e42a21425b9680e76a702c79aadd693c90f251c`. It defines [scoped read-only source contracts](../contracts/v1/SOURCE-READS.md) for six source families. Negotiation, scope isolation, stale evidence and distinct failure outcomes are locally tested; live adapters and credential enforcement remain later work.

#1017 is Done at Mill Board revision 17. Its [identity/evidence design](../contracts/v1/IDENTITY-EVIDENCE.md) was independently approved at head `8314112769032a33880e4bc7c540583cfaf49ce7`, tree `32b25f9d80a604d698d217a0a70e56c967114217`. [Independent review](https://github.com/baileyrd/portfolio_intelligence/pull/4#issuecomment-6751734371) and [exact-head validation](https://github.com/baileyrd/portfolio_intelligence/actions/runs/42700883026) preceded PR #4 merge as `7fab14beaf68f67b6b7f1cc3ea6b424773a8fdf7` (same tree). The design specifies identity, provenance and temporal semantics; its synthetic approvals confer no real owner authority. Runtime adoption still needs a reviewed contract/migration.

## M1.1 / #1004 registry foundation increment

Base: verified main `7fab14beaf68f67b6b7f1cc3ea6b424773a8fdf7`. No open Portfolio PR existed at dispatch. Prerequisite #1017 is accepted. Subsequent acceptance: #1004 is Done revision 18 after independently reviewed PR #5 head `d9894f4fab9ce01b2afd3137584b3d8b228a37cf`, successful exact-head run 42709255422 and merge `0fc5c8547033118baeabfee66dbdd5b141ab1c49`. The owner reconciled tracking; no completed-card operation is retried.

The existing bootstrap domain, application port and SQLite snapshot store were inspected and reused. This increment moves persistent WAL setup after future-schema rejection and upgrades bundled SQLite through supported `rusqlite` 0.41 (lockfile: 0.41.1 / `libsqlite3-sys` 0.39.1). Rejection preserves a closed DELETE-mode future-schema database byte-for-byte, its data/version and absence of journal sidecars. Registry tests also round-trip shared repositories and repositoryless projects through `PortfolioStore`, preserving observations and exact evidence. See [validation and acceptance mapping](VALIDATION.md#m11--mill-board-1004-registry-verification).

This is the v1 offline registry foundation, not the richer M1 model: relational projections, lifecycle/maturity/ownership/decision assertions, temporal queries, identity crosswalk/migration and live synchronization remain planned. Runtime contracts, fixtures and raw source artifacts are unchanged. #1005 and #1018 are outside this increment. Select subsequent work only after live Board reconciliation and acceptance gates.

## M1.2 / #1005 fixture verification increment

From main `0fc5c8547033118baeabfee66dbdd5b141ab1c49`, inspected and reused the merged fixture reader/capture helper and verified all ten original artifacts against their exact GitHub commit/path blob identities. The original fixture subtree remains `de6a5a35f235254ff3c627577b2b5a9878d4ab83`. Six Rust regression tests cover the approved inventory and rejection of altered bytes, forged text, missing artifacts/references, schema errors and path/symlink escapes. Three offline Python tests check the bounded revision-pinned helper and overwrite refusal, and run in CI. No production correction or recapture was demonstrated necessary. See [evidence, tests and limits](VALIDATION.md#m12--mill-board-1005-fixture-verification). #1016 is accepted; this increment leaves #1004 tracking untouched. #1005 is Done revision 17 after independent review of PR #6 head `c74390492b1c336ed64cb6d096dec399a64f4d78`, successful exact-head hosted run 42716696700 and merge as `5b0384e3022108cbcfcf16a2ecafbaf3bef138f2`. See [independent review](https://github.com/baileyrd/portfolio_intelligence/pull/6#issuecomment-6753808675).

## M0.4 / #1018 independent baseline review

Reviewed main `5b0384e3022108cbcfcf16a2ecafbaf3bef138f2` and exact bootstrap head `006452c1c94b2683f32f1221dc11d5c0c5bb4c53`. The [M0 acceptance report](discovery/M0-ACCEPTANCE.md) reconciles accepted #1015–#1017 evidence, resolves continuity contradictions and recommends bounded discovery/design acceptance while retaining future implementation and source-authority gaps. Subsequent acceptance: #1018 is Done revision 12 after [independent review](https://github.com/baileyrd/portfolio_intelligence/pull/7#issuecomment-6754416292) of head `3aaf049bc60c47ad41958bcb3465c69b694b6ec4`, successful exact-head run 42721329495 and merge `5f772bae55e08476dc149b3133dfc67ab9908942`. Live M0 #996 is Done. This accepts bounded discovery/design, not future runtime functionality.

## M1.3 / #1006 recommendation and continuity verification

Base: verified main `5f772bae55e08476dc149b3133dfc67ab9908942`, tree `d113b13af334458eb9893ef6f439f9ac0f6986b7`; no open Portfolio PRs at inspection. Live prerequisites #1004 Done revision 18 (claim cleared) and #1005 Done revision 17 have accepted PR #5/#6 outputs on main. #1004's earlier tracking uncertainty above is historical: the owner completed tracking, and its accepted implementation is unchanged. No completed card operation was retried.

The existing CLI/app/store flow already implements the bounded demonstration. This increment extends its end-to-end regression to cover all four project/repository associations, five observations, ten exact evidence locators, the planned Converge versus observed Rusty Mill distinction, moderate qualitative confidence, advisory-only overlap, explicit unknown history, all four contexts and unknown-project failure. Actual report/context JSON matches both unchanged published examples. Fixture, ten artifacts and database query bytes are preserved. No production correction, runtime contract change, recapture or richer M1 model is introduced. See [demo](DEMO.md#m13--1006-reproducible-acceptance-demonstration) and [validation/traceability](VALIDATION.md#m13--mill-board-1006-recommendation-and-continuity-demo).

All five required local checks pass on Rust 1.93.0: 25 Rust tests and three offline Python tests pass. #1006 is Done revision 16 after [independent review](https://github.com/baileyrd/portfolio_intelligence/pull/8#issuecomment-6754785920) of exact head `0326399f6a59d90da32437763a0318d5bf4fa281`, successful exact-head run 42724527915 and merge `8772459b9276c50c5f0988cbe70ef2d247b57900`. This increment does not accept the parent M1 milestone or dispatch follow-on work.

## M1.4 / #1019 registry model increment

Base: verified current main `8772459b9276c50c5f0988cbe70ef2d247b57900`, tree `864a02b2257838d825c2762deee242f17ffaaeba`; no open Portfolio PR at inspection. Live prerequisites #1004 (Done revision 18), #1018 (Done revision 12) and accepted M0.3 #1017 (Done revision 17) were re-read. The dedicated branch is `codex/card-1019-registry-model`. Historical bootstrap/continuity text above records its original inspection state; the acceptance updates here do not retry completed-card operations.

This increment implements the [independent registry model contract](../contracts/v2/README.md) in domain/app: all seven entity kinds, typed relationships, lifecycle/maturity/activity/ownership/objective claims, scoped external evidence links, explicit missingness, decision history and conflicts. Validation enforces references, raw UTF-8 evidence hashes, endpoint types, cycles, interval/knowledge ordering, canonical interval/context binding and immutable successor records. Read-only as-of views retain unknown times and alternatives, filter plans from observed selection, and apply current grants to raw/derived data. Discovery cannot exercise approval; canonical recording uses a separate exact-scope authority port. No live authority verifier is supplied; default authority denies. Retirement/classification commands beyond the approved canonical-implementation decision remain unsupported.

The v1 transition helper preserves original bytes/digest and checks complete explicit digest-scoped project/repository mappings deterministically. It does not produce/publish a v2 snapshot or migrate a store. CLI, SQLite schema, v1/source contracts, original fixture/artifacts and original illustrative/demo bytes are unchanged. #1020 owns durable projections and transactional migration; authenticated source/authority adapters remain separate. The existing reuse assessment was inspected; no Ledger/Converge implementation or graph engine is embedded and no new external dependency family is added.

See [validation and acceptance mapping](VALIDATION.md#m14--mill-board-1019-registry-model). This is implementer evidence pending coordinator independent exact-head review and hosted CI; no self-approval, merge, Done transition or parent milestone acceptance.
