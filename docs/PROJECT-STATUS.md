# Project status

## Verified checkpoint

Bootstrap PR #1 merged at `e721c011031e7eef99b24f6f6943fa6dd9348362` from exact head `006452c1c94b2683f32f1221dc11d5c0c5bb4c53`. Its hosted Rust validation succeeded. GitHub showed no submitted independent review for that head, so the merge establishes what is on main while the linked Mill Board acceptance gates still apply.

Implemented: four modular Rust crates, versioned validated fixture, four projects/repositories, five curated capability observations, ten source artifacts, one project relationship, SQLite transactional snapshots, idempotent ingestion, read-only CLI report/context, advisory overlap and uncertainty-aware resumption context. Source hashes and extracted DOCX text are checked. CI configuration is included; consult live head-specific Actions for hosted results.

Planned: full lifecycle/maturity/ownership/decisions model, relational graph projections, incremental GitHub synchronization, automated Cargo/semantic analysis, authenticated source adapters, MCP/API/workbench, behavior-based duplicate comparison and configurable prioritization. The bootstrap implements only the offline first slice. Full-history ChatGPT access, automatic classification and source mutations remain outside its scope.

## Authority and resume

Read CHATGPT_WORKFLOW.md, AGENTS.md, docs/KICKOFF.md, docs/architecture/SPECIFICATION.md, contracts/v1/README.md, docs/discovery/ASSESSMENT.md and docs/roadmap/PLAN.md. Verify current main and active PR; inspect commits after this checkpoint. Record the merged head and the corresponding card acceptance evidence.

Mill Board mapping and alias limitation: docs/roadmap/MILL-BOARD.md. Foundation approved November 9, 2026; repository spelling supplied afterward by owner. Dated milestones are deferred because no target dates were supplied.

## Roadmap resume

Mill Board root #1014 governs leaf order. #1015 is Done. The repository owner confirmed approval of PR #2 head `ab44a2a9025d8f511b37e0db01337af473c4d1b5`, which passed all five required checks and merged as `75b89fb703ba36a3d14fddc77691f6a2f004fb8b`. The [reuse assessment](discovery/ASSESSMENT.md) is on main.

#1016 starts from that verified merge. It defines [scoped read-only source contracts](../contracts/v1/SOURCE-READS.md) for six source families and tests negotiation, scope isolation, stale evidence and distinct failure outcomes. Live integrations remain later work. Consult Mill Board and the PR for exact-head CI and independent acceptance. #1017 is the next leaf once #1016 releases the shared architecture and continuity files.

The #1004–#1006 bootstrap implementation remains subject to its linked prerequisites and independent acceptance. #1004 tracks the bundled SQLite advisory and the rejected future-schema import that changes journal mode from DELETE to WAL. Resolve the advisory before distributing the bootstrap.
