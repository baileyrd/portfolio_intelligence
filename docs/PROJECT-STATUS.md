# Project status

## Verified checkpoint

Bootstrap PR #1 merged at `e721c011031e7eef99b24f6f6943fa6dd9348362` from exact head `006452c1c94b2683f32f1221dc11d5c0c5bb4c53`. Its hosted Rust validation succeeded. GitHub showed no submitted independent review for that head, so the merge establishes what is on main while the linked Mill Board acceptance gates still apply.

Implemented: four modular Rust crates, versioned validated fixture, four projects/repositories, five curated capability observations, ten source artifacts, one project relationship, SQLite transactional snapshots, idempotent ingestion, read-only CLI report/context, advisory overlap and uncertainty-aware resumption context. Source hashes and extracted DOCX text are checked. CI configuration is included; consult live head-specific Actions for hosted results.

Planned: full lifecycle/maturity/ownership/decisions model, relational graph projections, incremental GitHub synchronization, automated Cargo/semantic analysis, authenticated source adapters, MCP/API/workbench, behavior-based duplicate comparison and configurable prioritization. The bootstrap implements only the offline first slice. Full-history ChatGPT access, automatic classification and source mutations remain outside its scope.

## Authority and resume

Read CHATGPT_WORKFLOW.md, AGENTS.md, docs/KICKOFF.md, docs/architecture/SPECIFICATION.md, contracts/v1/README.md, docs/discovery/ASSESSMENT.md and docs/roadmap/PLAN.md. Verify current main and active PR; inspect commits after this checkpoint. Record the merged head and the corresponding card acceptance evidence.

Mill Board mapping and alias limitation: docs/roadmap/MILL-BOARD.md. Foundation approved November 9, 2026; repository spelling supplied afterward by owner. Dated milestones are deferred because no target dates were supplied.

## Roadmap resume

Mill Board root #1014 governs leaf order. Card #1015 updates the [reuse assessment](discovery/ASSESSMENT.md) in a dedicated follow-up based on `e721c011031e7eef99b24f6f6943fa6dd9348362`. The assessment commit on the bootstrap branch missed the PR #1 merge. The assessment records inspected revisions, interface limits and the bundled SQLite dependency finding. It remains pending independent acceptance. Local validation on Rust 1.93.0 passed formatter, locked workspace check, Clippy with warnings denied, all 15 tests and patch whitespace checks. All ten original artifact digests matched. Consult the PR for the current commit and exact-head CI.

After accepted #1015 evidence is verified on main, #1016 (source contracts) and #1017 (identity and evidence semantics) are the next M0 leaves. The existing #1004–#1006 bootstrap implementation remains subject to their linked prerequisites and independent acceptance. The bundled SQLite advisory applies to the already-merged bootstrap. Keep the patch separate from the documentation-only #1015 review and resolve the dependency before distributing the bootstrap. Registry verification also reproduced a rejected future-schema import changing its journal mode from DELETE to WAL. Route that finding through #1004 and preserve its existing prerequisite.
