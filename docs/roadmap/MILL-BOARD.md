# Mill Board mapping

Project: portfolio_intelligence. Canonical GitHub: https://github.com/baileyrd/portfolio_intelligence . Board logical repository key: portfolio-intelligence (original approved spelling); this is an alias, not another GitHub repository. The additive-only project tool cannot rename it. Do not create a duplicate project to correct spelling.

Milestone parent cards, with no invented target dates:
M0 #996; M1 #997; M2 #998; M3 #999; M4 #1000; M5 #1001; M6 #1002; M7 #1003.

First-slice children of #997: #1004 Registry foundation; #1005 Bounded discovery fixture adapter; #1006 Recommendation and continuity demonstration. Each card contains a bounded Codex-ready prompt and exact validation. These are not Done until independent review, exact-head CI and merge acceptance.

The dated milestone API requires target_ms. Undated parent cards preserve the approved no-date plan without inventing a deadline. Later milestone dates require owner input. Work authority and dependencies remain on Mill Board; this file is a cross-reference.

Expanded roadmap continuity: root #1014; M0.1 #1015 accepted via PR #2; M0.2 #1016 accepted via independently reviewed PR #3 at merge `7ac23eb6805776dacff4588f912b2019824aef56`; M0.3 #1017 is the accepted identity/evidence specification slice (Done revision 17), merged in PR #4 as `7fab14beaf68f67b6b7f1cc3ea6b424773a8fdf7`. Original milestone/first-slice cards above remain separate historical mappings and do not confer acceptance on the expanded leaf cards.

M1.1 #1004 reuses the merged bootstrap registry and corrects the bundled SQLite advisory and future-schema rejection setup order. Its acceptance-to-test mapping is in [VALIDATION.md](../VALIDATION.md#m11--mill-board-1004-registry-verification). This increment does not mark #1004 Done or start #1005/#1018; independent exact-head review/CI and coordinator acceptance remain required.

M1.2 #1005 verifies the existing capture and fixture adapter through six Rust regression tests and three offline capture-helper tests. Exact source/blob checks and original-fixture preservation are recorded in [VALIDATION.md](../VALIDATION.md#m12--mill-board-1005-fixture-verification). Independent review of PR #6 head `c74390492b1c336ed64cb6d096dec399a64f4d78` and successful exact-head run 42716696700 preceded merge as `5b0384e3022108cbcfcf16a2ecafbaf3bef138f2`; live #1005 is Done revision 17. [Review evidence](https://github.com/baileyrd/portfolio_intelligence/pull/6#issuecomment-6753808675).

M0.4 #1018 is the [independent baseline acceptance review](../discovery/M0-ACCEPTANCE.md), dependent on accepted #1016 and #1017. The report reconciles M0.1–M0.3 evidence and recommends bounded design acceptance. Its authored changes remain pending coordinator review and exact-head hosted validation; #1018 and parent M0 are not marked Done. #1004 tracking is not changed or retried.

M1.3 #1006 reuses the existing offline CLI demonstration and expands its acceptance regression; [demo](../DEMO.md#m13--1006-reproducible-acceptance-demonstration) and [validation](../VALIDATION.md#m13--mill-board-1006-recommendation-and-continuity-demo) map the requirements. Fresh prerequisite reads confirm #1004 Done revision 18 and #1005 Done revision 17 with independent PR #5/#6 acceptance evidence. The owner's completed #1004 tracking supersedes the historical uncertainty above. Original fixtures/artifacts/examples are unchanged. #1006 awaits independent exact-head review/CI and coordinator acceptance; no Done or parent-milestone closure is implied.

Current acceptance reconciliation at #1019 dispatch: #1004 Done revision 18, #1005 Done revision 17, #1018 Done revision 12, #1006 Done revision 16 and M0 #996 Done. PR #5/#6/#7/#8 and their exact-head review/CI evidence are recorded in [PROJECT-STATUS.md](../PROJECT-STATUS.md). The earlier pending statements are historical author checkpoints; no completed operation is retried. M1.4 #1019 implements the bounded [registry model contract](../../contracts/v2/README.md), pure v1 compatibility preparation and tests. It remains subject to independent coordinator acceptance; #1020 durable projections/migration and parent M1 acceptance remain separate.
