# Existing capability assessment

Mill Board #1015 | Checked November 9, 2026 at 12:52 p.m. CST | Inspected bootstrap head `006452c1c94b2683f32f1221dc11d5c0c5bb4c53`

## Source coverage and freshness

| Source | Revision and access | What was checked |
| --- | --- | --- |
| Rusty Mill | Public main at `79c7b4876399cc8bc50415a9d924c6d1843525b9`. The demo remains pinned to `0f323eced0cc3ff288e817e933fc6b1002fa752e`. | Targeted source files and direct manifest dependencies at current main. No transitive dependency or runtime audit. |
| Mill Board | Authenticated read via `board_whoami`, `board_projects`, `board_list` and `card_trace` for root #1014. [Source README][board] at the Rusty Mill revision above. | Roadmap, milestone rollups, dependencies and claims visible to the connected identity. The deployed server build and private storage were outside this inspection. |
| Converge Continuum | Authorized private main at `dfefa9094d599a2fe4a3e5569557a21408e1df3b`, matching the demo pin. | [README][converge], pinned architecture and roadmap artifacts `converge-1` and `converge-2`, and the Converge Mill Board project. The checkout's README describes a Git numstat baseline CLI. Board #873 still tracks the dependency and change intelligence graph. |
| Ledger | Authorized private main at `78ac10db50a01518edf7827d4c2e2b6f84592510`, matching the demo pin. | [CLI][ledger-cli], [store manifest][ledger-store] and board milestones #838, #841 and #842. The CLI exposes local evidence operations. Exact/temporal recall and authenticated MCP remain roadmap work. |
| RemindMe | Public main at `39ac16e277d3280d31018f28c93bf33e61e7e652`, matching the demo pin. The connected service answered a scoped search. | [Workspace][remind] and [MCP manifest][remind-mcp]. The workspace pins Rusty Mill dependencies to `libs-2026.10.0`. A successful search confirms the connected operation only. The deployed build revision and authorization contract were outside this inspection. |
| GitHub and ChatGPT | GitHub connector reads succeeded for the four evaluation repositories. | GitHub remains the history authority. No portfolio-wide permissions or 300-repository scan were measured. ChatGPT input is limited to authorized exports/uploads and available connectors. |

No equivalent portfolio platform surfaced in the bounded bootstrap search. Current findings concern the inspected revisions and interfaces.

## Reuse and gaps

| Capability | Observed interface and direct dependency footprint | Portfolio Intelligence boundary |
| --- | --- | --- |
| Git repository inspection | [`rusty_git`][git] supports loose objects, refs and index operations. Its [manifest][git-manifest] uses `rusty_diff`, `rpath`, `rusty_sha1` and `rusty_compress`. The README describes packfile and compressed-object limitations. | Use authorized GitHub metadata discovery for M2. Consider a Git adapter only when a concrete local inspection needs it. |
| Cargo dependency inventory | [`generate_workspace_map.py`][workspace-map] uses the Python standard library to transform supplied `cargo metadata` JSON into a workspace map with `workspace_edges`. The tool expects metadata generated separately. | Evaluate the edge format as a reuse seam. Derive data from authorized manifests or trusted captures and preserve analyzer and revision provenance. Repository builds and scripts are outside discovery. |
| Search | [`rusty-search-core`][search-core] defines an async backend trait and uses `async-trait`, `rusty_serde` and `rusty_err`. The [embedded FTS5 backend][search-fts] adds `rusty_sqlite` and `rusty_tokio` among its direct dependencies. | Defer a search backend until the retrieval workload justifies it. Five curated observations need no dedicated search service. |
| Local persistence | [`rusty_sqlite`][sqlite] wraps bundled `rusqlite` 0.41 and offers typed FTS5 and connection lifecycle support. [`rusty-db`][db] adds a query abstraction and optional engine adapters, with a declared Rust minimum of 1.94 versus the bootstrap pin of 1.93. RemindMe's engine is a [Rusty Mill git dependency][remind]. | Keep the current storage port. Compare the wrapper's migration and native SQLite requirements in the storage slice. A standalone recovery or compatibility assessment of the multimodal engine remains open. See the dependency finding below. |
| MCP | [`rusty_mcp_server`][mcp] provides a tool registry, sans-I/O dispatcher and stdio. Its default features are empty. It uses first-party MCP, JSON, base64, randomness and time crates, with separate opt-in HTTP and async integrations. | Evaluate stdio in M7 after the scoped read-only query contract stabilizes. |
| Graph and impact | [`adk-graph`][graph] is an async workflow execution engine built on ADK, Rusty Tokio and stream crates. The Converge evidence describes a baseline CLI and planned dependency impact analysis. | Model portfolio relationships in the domain and later consume supported Converge observations. Workflow execution belongs to Converge. |
| Work and execution | [Mill Board][board] exposes `board_list`, `card_get` and `card_trace` through MCP. Its server uses [Rusty Tick][tick], whose manifest includes the multimodal engine, serving and OAuth dependencies. | Use the supported service contract through the connected identity. Cards, priorities and execution history stay in Mill Board. |
| Telemetry | [Meshed observability][telemetry] declares lineage, metrics and SLO capabilities. Its manifest brings Meshed core, SQLite, Kafka and an async runtime. No neutral portfolio telemetry feed was verified. | Defer runtime telemetry. Consume supported, revision-bound execution observations when required by a later slice. |
| Evidence and memory | Ledger has a local [SQLite/WAL store][ledger-store] backed by `rusqlite` and SHA-256. RemindMe's [MCP crate][remind-mcp] wraps its core plus JSON, and the connected search was observed live. | Preserve external IDs. Use RemindMe through scoped retrieval. Ledger integration waits for a supported evidence contract. Their private tables stay outside Portfolio Intelligence. |
| Duplication analysis | The [consolidation audit][audit] records historical candidates and decisions. Its own stated base predates the current source check. | Use it to locate evidence. Claims of current overlap or behavioral equivalence require verification against exact revisions and contracts. |

## Bootstrap dependency finding

Historical finding below is preserved. The #1004 increment upgrades the supported dependency family to `rusqlite` 0.41, resolving `libsqlite3-sys` 0.39.1 with standard bundled SQLite 3.54.1; see [verification and acceptance limits](../VALIDATION.md#m11--mill-board-1004-registry-verification). This is a proposed correction pending independent acceptance, not a rewrite of the bootstrap evidence.

The bootstrap lockfile resolves bundled `libsqlite3-sys` 0.36.0 via `rusqlite` 0.38.0. The advisory covers that bundled version when the process opens a crafted database/WAL pair. Recommend a separate bounded correction to the merged bootstrap to update the bundled dependency to patched `libsqlite3-sys` 0.39 or newer, for example through `rusqlite` 0.41. Validate the resolved version and rerun registry and CLI checks before distributing the bootstrap. The dependency remains a review finding outside #1015's assessment scope. [RUSTSEC-2026-0459][sqlite-advisory]

## Evaluation fixture

[`fixtures/portfolio-v1.json`](../../fixtures/portfolio-v1.json) preserves the original four repositories, ten artifacts and five curated observations. All ten local artifact SHA-256 digests were rechecked. Its Cargo candidate compares an implemented Rusty Mill metadata helper with a documented Converge plan. Confidence in overlapping data needs is qualitative. Behavior, performance and portfolio-wide coverage remain unmeasured.

[git]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/rusty_git/README.md
[git-manifest]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/rusty_git/Cargo.toml
[workspace-map]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/.github/scripts/generate_workspace_map.py
[search-core]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/storage/rusty_search/crates/rusty-search-core/Cargo.toml
[search-fts]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/storage/rusty_search/crates/rusty-search-sqlite-fts5/Cargo.toml
[sqlite]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/storage/rusty_sqlite/Cargo.toml
[db]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/storage/rusty_db/rusty_db/Cargo.toml
[mcp]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/protocol/rusty_mcp_server/Cargo.toml
[graph]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/rusty_adk/crates/adk-graph/Cargo.toml
[board]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/apps/rusty_mill_board/README.md
[tick]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/apps/rusty_tick/Cargo.toml
[telemetry]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/apps/rusty_meshed/crates/rusty-meshed-observability/Cargo.toml
[audit]: https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/docs/research/CONSOLIDATION-AUDIT.md
[converge]: https://github.com/baileyrd/Converge-Continuum/blob/dfefa9094d599a2fe4a3e5569557a21408e1df3b/README.md
[ledger-cli]: https://github.com/baileyrd/ledger/blob/78ac10db50a01518edf7827d4c2e2b6f84592510/crates/ledger-cli/src/main.rs
[ledger-store]: https://github.com/baileyrd/ledger/blob/78ac10db50a01518edf7827d4c2e2b6f84592510/crates/ledger-store-sqlite/Cargo.toml
[remind]: https://github.com/Rusty-Mill/rusty-remind-me/blob/39ac16e277d3280d31018f28c93bf33e61e7e652/Cargo.toml
[remind-mcp]: https://github.com/Rusty-Mill/rusty-remind-me/blob/39ac16e277d3280d31018f28c93bf33e61e7e652/crates/remind_me_mcp/Cargo.toml
[sqlite-advisory]: https://rustsec.org/advisories/RUSTSEC-2026-0459.html
