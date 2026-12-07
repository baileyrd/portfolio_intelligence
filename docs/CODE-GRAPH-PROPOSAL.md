# Repo map and code graph proposal (#1719)

Status: **proposal, docs only.** Nothing here is approved and no code follows until the owner approves the slice plan. Recorded: D136 (a graph database may be added if needed), D137 (pilot scope), D138 (query surface), D139 (build our own, adopt no external product) and D140 (default: std-only scanner first). Storage, freshness and refresh are defaults still to record once the owner approves slice 1.

Intent: an orchestrator or expert agent asks PI what a change will touch before making it. Answers are derived, rebuildable from the repos alone, read-only, and stamped with the commit they were built from.

## 1. Constraints already recorded

Read-only and advisory (D9); observed, inferred, planned and approved stay distinct, with freshness and missingness carried (D10); repository content is evidence, never executed, so no `cargo metadata`, builds or build scripts (D11, `docs/MVP-V1-SCOPE.md`); check existing capability before building or adding a dependency (D12); minimal, justified dependencies (D14); embedded SQLite and versioned JSON, one local process, no hosted service (D15; D136 relaxes the no-graph-DB part for the code graph, not the rest); contract changes bump the version with fixtures and negative tests (D21); no bulk clone, allowlisted metadata only (D22); the grant is rechecked on every read, derived data included (D20, D43); query-side checks need no token (D93); PI owns derived analysis only and must rebuild it from sources.

## 2. Layer 1 already exists

`portfolio_app::cargo` reads each repo's manifests at one exact commit through the content-read port (`contracts/v1/CARGO-INVENTORY.md`). `portfolio_app::depgraph` (#1030) builds a typed graph from those inventories and answers `dependencies` and `impact`. Edges carry commit, path and line; cross-repo edges are `observed` (path dependency) or `name_match` (inferred). `impact` returns `unknown_repositories`, so a gap, a stale commit or a duplicate package name means "unknown", never "none".

What is missing is persistence, a stamped per-repo commit in every answer, and any CLI, query or MCP surface: the graph is in memory only. "From Cargo metadata" in the card therefore means "from the existing manifest inventory". Running `cargo metadata` would execute repository-controlled build logic and breach D11.

## 3. Layer 2: code graph inside a repo

Scope: Rust only; definitions, `use` and path references, and calls resolved by name; one pilot repo first. Every edge is labelled `inferred` unless resolved exactly, and unresolved references are listed as gaps, never dropped.

### Build versus adopt

| Option | Fit | Cost |
|---|---|---|
| a. Std-only scanner over fetched files | No new dependency (D14); runs on the content-read port; approximate callers, honest gaps | We own the scanner; weaker on macros and trait dispatch |
| b. Rust parser crate (`syn` class) | Better precision | New dependency family and audit burden |
| c. Ingest rust-analyzer or SCIP output as an operator-supplied index file | Best precision; PI executes nothing (D11 holds); same shape as the Ledger export (D99-D101) | Producing the index runs build scripts and proc macros on the operator's machine, outside PI; needs a format reader |
| d. Adopt Graphify, Omnigraph, GitNexus or CodeGraphContext | Mature tooling | A graph store is now permitted if needed, but a product still has to pass D12 (check existing capability first), D14 (justified dependency) and D1 (sovereignty); not evaluated for licence or footprint here |

**Decided:** D139, the owner wants PI's own implementation of what GitNexus and Graphify provide, so **d** is out. D140 (default): **a** for the first slice, behind a port so **b** or **c** can replace or complement it later under D14. Earlier recommendation, kept for the record: adopt none of **d**: D136 allows a graph database if needed, so revisit once slice 2 shows where SQLite tables stop being enough (multi-hop caller queries are the likely trigger). An operator can run those tools outside PI and compare meanwhile. Before building, check Rusty Mill and Converge for reusable dependency-impact code (D12).

## 3a. Reference tools (read for ideas, not adopted: D139)

Read from each project's public README on 2026-12-07; parts of two pages were read through a model summary, so check details before relying on them. Licences matter because we build our own.

| Tool | Parses with | Stores | Agent queries | Freshness | Licence |
|---|---|---|---|---|---|
| GitNexus | tree-sitter; Rust supported | embedded graph DB (LadybugDB) | `context` (callers, dependencies), `impact`, `trace`, `detect_changes` (diff impact) | `analyze`, optional `--watch`, `status` | PolyForm Noncommercial |
| Graphify | tree-sitter, about 40 languages (Rust unconfirmed); LLM pass for docs only | `graph.json` file | `query`, `path`, `explain`; MCP `affected` (reverse impact), neighbours, shortest path | optional watch | Apache-2.0 / MIT |
| codebase-memory-mcp | tree-sitter plus a type-resolution layer; Rust supported | SQLite (WAL); optional committed compressed snapshot | `trace_path` (callers, inbound or outbound), `search_graph`, read-only Cypher subset, `detect_changes` | background watcher, `index_status`, `check_index_coverage` | MIT |
| Serena | language servers over LSP, not an index | none documented | symbol lookup, find referencing symbols, symbol-level edits | not addressed | GPL-3.0 app, MIT language-server layer |

Takeaways for our build:

- **Precision options:** tree-sitter is the common parser, so option b should mean tree-sitter rather than `syn`, with the dependency justified under D14. Serena's LSP route is the same idea as option c (rust-analyzer), but it runs the server live, which D11 forbids for repository code, so only an operator-supplied index fits.
- **Storage:** codebase-memory-mcp shows a SQLite-only graph with fast call-path traces, which supports starting on SQLite (D136). GitNexus's embedded graph DB is the shape to revisit if multi-hop queries outgrow SQLite.
- **Query shape worth copying:** callers with a direction, reverse impact, and diff-to-impact (`detect_changes`): given a changed file or commit range, list affected symbols and repos. Add diff-to-impact to the slice 3 contract.
- **Honest coverage:** codebase-memory-mcp reports indexed, skipped and partial paths and words a clean result as "no recorded gap, not proof of completeness". That matches our `unknown_repositories` rule and should be reused for Layer 2 gaps.
- **What we do differently:** every answer carries its build commit and is reported stale on mismatch; no watcher or hooks (D9, D15); no LLM in the graph path; read-only query with grant recheck.
- **Licences:** GitNexus is noncommercial and Serena's app is GPL, so neither can be embedded or copied; treat them as design references only.

## 4. Storage, freshness, refresh

- **Storage (recommended):** a separate SQLite file with its own application ID and schema version, keyed by repo and commit, append-only, foreign or future versions refused before any write, pruning operator-only. Same pattern as D90, D95 and D101. Not the sync or registry database. The first slice may stay in memory, as #1030 did. A graph database is allowed if needed (D136); the recommendation is to start on SQLite and choose an embedded graph store only when caller queries need it, behind the same store port, and to justify it under D14 then.
- **Freshness:** every answer lists, per repo, the commit it was built from and the build time (injected at the CLI edge, never in the digest). It is compared with the caller's current commit. A mismatch or absence is reported `stale` or `unknown` with a partial exit, never as current. Output is sorted and hashed with no wall-clock input, so a rebuild on a fixture is byte-identical.
- **Refresh:** an explicit operator-run build command on an exact commit. The query path never rebuilds, never touches the network, and needs no token. No daemon, webhook or auto-refresh (D9, D15). A scheduled trigger would be a separate decision.

## 5. Query surface

**Decided (D138):** a new additive contract (working name `portfolio-impact-query-v1`) with a read-only CLI command, grant rechecked per call, exit 0 complete, 2 valid but partial, 1 error, as `agent-query` does. An MCP tool follows in a later slice, amending `contracts/v2/MCP.md`. `agent-query-v2` stays frozen, matching the D53, D84 and D126 precedent. The alternative is an `impact` query type in `agent-query` v3, which rejects v2 requests on every surface (D21, D89).

Requests: `impact{repo, package}` (Layer 1), `callers{repo, symbol}` (Layer 2), `change_impact{repo, base, head}` (symbols and repos affected by a commit range, slice 3). Response: results with basis (`observed` or `inferred`), the stamped commit per repo, `unknown_repositories` or gaps, and a `snapshot` hash. An unknown symbol returns a typed not-found, not an empty success.

## 6. Slice plan (each needs owner approval first)

1. Persist the Layer 1 graph from #1030 inventories; add a read-only impact command; stamp commits; stale reporting; fixture rebuild test (acceptance 2, 4, 5).
2. Layer 2 symbol scanner and callers query for one pilot repo, behind the extraction port (acceptance 3).
3. Agent surface: the contract file, CLI command and later the MCP tool, with tests for happy path, unknown symbol and stale graph (acceptance 6).

## 7. Decisions for the owner

1. **Layer 2 extraction: decided, D139 and D140.** Build our own; scanner first. A parser crate (b) or SCIP ingest (c) still needs an owner decision when precision requires it.
2. **Query surface: decided, D138.** Additive contract plus read-only CLI.
3. **Repos first: decided, D137.** Layer 1 across the existing cohort, Layer 2 on this repo.

Defaults to record once answered: storage, freshness and refresh as in section 4; code placement (Layer 1 in `portfolio-app`, Layer 2 types in a new `portfolio-domain` module with no I/O, store in `portfolio-adapters`). Non-blocking: Q38 (repo private or public) decides how much of the cohort later documents may name; this one is written public-safe.

## 8. Out of scope

Acting on results, write paths, non-Rust languages unless the pilot needs them, the Wheelhouse tab view (#1707), the city view (D103), and the data-ownership split (#1718).
