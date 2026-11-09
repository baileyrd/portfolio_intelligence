# First working slice

Run the four commands in [README](../README.md). The fixture is offline and revision-pinned; refresh is an explicit read-only capture action, never automatic fixture replacement.

Expected import: four repositories; first inserted=true, repeat inserted=false. Report: four projects, five observations, one candidate for cargo-dependency-inventory. Source IDs rusty-mill-0 and converge-2 cite exact code/roadmap excerpts. Confidence is moderate because implemented extraction and a planned analyzer share data needs, but behavior/contracts have not been compared. verified_duplicate=false. Recommendation: compare extraction contracts and reuse observations while retaining change-specific validation policy. Possible loss includes feature/target handling and conservative impact semantics.

Context for converge: purpose is change coordination/safe integration; planned Cargo capability, linked repository/revision, potential reuse relationship and recommended next action are visible. Lifecycle remains unknown. Last meaningful activity, completed/unfinished work, blockers and owner decisions are explicitly missing rather than invented from pushed_at.

Tests cover source artifacts/excerpts/DOCX extraction, invalid references and revisions, many-to-many/repositoryless projects, repeat import, restart, rollback, corruption, future schema, traversal and CLI failure. This is not behavioral proof of duplicate implementations, calibrated confidence, automatic project discovery or a scalability benchmark.

## M1.3 / #1006 reproducible acceptance demonstration

The existing offline CLI is reused. [Full report](demo-report.json) and [Converge context](demo-context.json) are unchanged original examples; the CLI integration test now compares both as parsed JSON against actual output. Five curated observations cover four distinct capability labels (the Cargo label occurs twice), rather than five independently discovered implementations.

| Associated project | Repository | Curated capability observations |
| --- | --- | --- |
| Rusty Mill | Rusty-Mill/rusty_mill | Cargo inventory and MCP server: observed source code/manifest |
| RemindMe | Rusty-Mill/rusty-remind-me | Memory retrieval: observed documentation |
| Converge Continuum | baileyrd/Converge-Continuum | Cargo dependency impact analysis: planned in the roadmap |
| Ledger | baileyrd/ledger | Evidence storage: observed documentation |

Observed source text is not runtime verification. Curated capability/project classifications remain inferred. All four lifecycle values remain unknown. The report carries ten exact source URLs, revisions, SHA-256 digests and retrieval times; observation excerpts and evidence IDs resolve through the preserved [fixture](../fixtures/portfolio-v1.json). The Cargo comparison cites the Rusty Mill helper at `.github/scripts/generate_workspace_map.py` (`rusty-mill-0`) and Converge roadmap (`converge-2`); [original source/blob verification](VALIDATION.md#original-evidence-and-source-locators) records their pins. These are archived inputs, not a fresh scan.

Concise Converge resumption: its purpose is change coordination and safe integration. Cargo impact analysis is documented as planned; compare Rusty Mill's revision-bound extraction contracts before adding overlapping extraction. The inferred potential-reuse relationship is advisory. Lifecycle, last meaningful work, completion, unfinished work, blockers and owner decisions remain unknown or explicitly missing. The fixture's next action is conditional on implementation; it neither assigns work nor approves a canonical implementation.

Run `cargo test -p portfolio-cli --locked --test cli` for ingest, repeat no-op, reopened report, all four project contexts, exact published examples, unknown-project failure and subsequent unchanged report. It also compares fixture/artifact bytes before and after the flow and database bytes before and after queries. These checks establish this bounded demonstration; independent exact-head review and hosted CI are still required. See [validation](VALIDATION.md#m13--mill-board-1006-recommendation-and-continuity-demo).
