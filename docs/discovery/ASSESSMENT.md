# Existing capability assessment — November 9, 2026

## Inspected evidence

Connected read-only discovery inspected Rusty-Mill/rusty_mill repository tree, README, consolidation audit, workspace-map generator, rusty_git README, rusty_search/rusty_db READMEs and rusty_mcp_server manifest; Mill Board registry (26 projects, 995 cards including archived before new registration); Converge approved architecture v3 and draft implementation roadmap plus current milestone cards; Ledger README/workspace manifest; RemindMe live search/get, README and Cargo.toml. Targeted portfolio repository searches under baileyrd and Rusty-Mill returned no matches. These bounded searches do not prove global absence.

No existing substantially equivalent portfolio platform was identified. Adjacent work must be consumed, not rebuilt: Converge change/impact intelligence, Mill Board execution authority, Ledger evidence and RemindMe recall. Rusty Meshed has portfolio-oriented simulation concepts, but the inspected card concerns synthetic digital-transformation scenarios.

## Reuse decisions for the first slice

- Cargo dependency extraction: evaluate Rusty Mill generate_workspace_map.py / workspace_edges conventions. Preserve revision and analyzer provenance; do not duplicate Converge's validation/impact policies.
- rusty_mcp_server: first-party stdio server candidate for M7. Manifest uses workspace-relative dependencies and optional HTTP/async stacks. Defer dependency until the query boundary stabilizes.
- rusty-search-core / embedded backends: candidate for richer search; no search engine needed for the five curated observations. No hosted backend justified.
- rusty_db: SQLAlchemy-style abstraction supports multiple engines but adds an async/query-builder layer unnecessary for this snapshot store. Use direct rusqlite with bundled SQLite behind the port, as Ledger's current implementation also does. This is a bounded dependency choice, not a new database implementation.
- rusty_multimodal_db_engine: RemindMe uses it, but no standalone crash/recovery or compatibility assessment was performed for this platform. Do not assume it is a drop-in SQLite replacement.
- rusty_git: documented packfile/remotes and real-object reading gaps disqualify it for initial arbitrary GitHub repository discovery. Use authorized GitHub API now; system Git behind an adapter if later needed.
- RemindMe: reuse live search/get and provenance/entity interfaces through an adapter. Its README has a stale statement claiming no Rusty Mill dependencies; current Cargo.toml pins them to libs-2026.10.0. Manifest governs dependency assessment.
- Ledger: implemented local evidence/event store, not yet authenticated recall/MCP service. Preserve external IDs and await a published contract; do not couple to internal schemas.
- Graph: Converge's change graph is substantially roadmap work. Reuse observations when available, not a speculative shared runtime. Current project relationship list needs no graph engine.
- Scheduling/telemetry: Converge and existing ecosystem systems own execution. This slice needs neither a scheduler nor new telemetry infrastructure.
- Duplicate detection: consolidation audit supplies historical candidates and decisions. It is not evidence that every listed duplicate remains on current main. Source inspector references in that audit were not independently validated as a reusable library.

## What must be built

Independent portfolio identity/model and cross-system links; provenance-aware capability observations; local ingestion/checkpoints; cross-project recommendation logic; continuity queries; later transparent prioritization. Do not recreate source stores, work boards or development orchestration.

## Evaluation fixture

fixtures/portfolio-v1.json records exact commits and ten raw artifacts from four authorized repositories. Five observations are manually curated from cited excerpts. The Cargo overlap pairs an implemented Rusty Mill metadata helper with a planned Converge capability: moderate confidence in overlapping data needs, no verified duplicate. No source code behavior, performance or 300-repository scalability was measured. No repositories were exhaustively cloned for this evaluation.
