# Impact graph and impact query (version 1)

Mill Board #1719 slice 1 (D138, D141, D142). Additive: no existing contract, fixture or schema changes. Code: [`portfolio_app::impact_graph`](../../crates/portfolio-app/src/impact_graph.rs) over [`portfolio_app::depgraph`](../../crates/portfolio-app/src/depgraph.rs) (#1030) and the [Cargo inventory](CARGO-INVENTORY.md). Contract ids `portfolio-cargo-bundle-v1` (input), `portfolio-impact-graph-v1` (stored graph), `portfolio-impact-query-v1` (answer). Fixture: [`fixtures/impact/bundle.json`](../../fixtures/impact/bundle.json).

Layer 2 (symbols and callers inside one repository) is [CODE-GRAPH.md](CODE-GRAPH.md). Advisory and read-only (D1, D9). Nothing here schedules, orders, merges or acts on a result. Layer 2 (symbols and callers) and the MCP tool are separate, unapproved slices (D141).

## Boundary

Both commands are offline and need no token (D93). Nothing is fetched, cloned or executed; manifest text is evidence only (D11). The bundle is an operator-supplied file, the same pattern as the Ledger export (D99): a live producer for it is a later slice that needs live authorization. The graph is derived data, rebuildable from the bundle alone.

## Bundle (`portfolio-cargo-bundle-v1`)

`{contract, repositories: [{repository_id, commit, paths, manifests: [{path, blob_id, text}]}]}`. `paths` is the repository's full file listing at `commit` (layout and missing-member checks use it); `manifests` holds the text of each `Cargo.toml` in it. Unknown fields, a foreign contract, a repeated `repository_id` and a repeated manifest `path` within one repository are refused (even when the records are identical): which record is authoritative cannot be decided, so the build fails with no graph rather than choosing by input order. Reads reuse `inventory_repository` unchanged (bounds: 200 manifests, 64 KiB each), so every inventory gap rule applies.

## Graph file (`portfolio-impact-graph-v1`)

`{contract, analyzer, built_at, digest, repositories, nodes, edges}`, written whole through a temporary file and rename. `repositories` is `[{repository_id, commit, complete}]`: the exact commit each repository was built from, and whether its inventory was complete (false for gaps, duplicate package names, unresolved dependencies, or no manifest at all). `nodes` are `{repository_id, package, path}`; `edges` are the #1030 edges with commit, path and line. Everything is sorted. `digest` is SHA-256 over `repositories`, `nodes` and `edges` only, so two builds of one bundle differ only in `built_at`, which the CLI injects. Loading checks the contract and recomputes the digest: a foreign version or an edited file is refused, never upgraded or trusted (D21).

## Commands

`portfolio-cli impact-build BUNDLE_JSON GRAPH_JSON [--now RFC3339]` writes the graph file and prints `{schema_version, contract, output, digest, repositories, packages, edges, incomplete_repositories}`. The output may not be the bundle or a link to it. Exit 1 on any error, with no file written.

`portfolio-cli impact GRAPH_JSON REPOSITORY_ID PACKAGE [--current CURRENT_JSON] [--direction dependents|dependencies]` prints the answer below. `CURRENT_JSON` is `{repository_id: commit}`: the caller's current commit per repository. Flags may appear once each.

## Answer (`portfolio-impact-query-v1`)

`{contract, graph_digest, built_at, built_from, reached, unknown_repositories, complete}`.

- `built_from`: per repository `{repository_id, commit, complete, freshness, current?}`. `freshness` is `fresh` (built at the caller's current commit), `stale` (another commit; `current` shows it) or `unchecked` (the caller gave none). No `--current` means every repository is `unchecked`; an answer is never served as current without being compared.
- `reached`: `{repository_id, package, certain, via}`, breadth first in sorted edge order, shortest chain first. `certain` is true only when every edge on `via` is observed (a path dependency); a cross-repository `name_match` is a possible dependent or dependency only (D10).
- `unknown_repositories`: every repository that is incomplete, stale or unchecked, plus any #1030 impact unknown (a duplicate package name, or a repository the caller names that is not in the graph). Non-empty means impact is unknown, never "none".
- `complete` is true only when `unknown_repositories` is empty.

Exit 0 when `complete`; 2 when valid but partial; 1 on error. An unknown package, a foreign or edited graph, an unreadable file and an unknown flag are errors with a stderr message and no stdout, never an empty success.

## Not covered

- Grant filtering (D20, D43). The graph is an operator-owned local file and these commands read no registry, so no per-repository grant is applied. Before the graph is exposed through MCP or any shared surface, repositories must be filtered by the current grant and hidden ones must leave no trace; that belongs to the surface slice.
- `change_impact`, the MCP tool, a live bundle producer, SQLite history or a graph database (D136).
- Feature evaluation, `cfg` evaluation and registry resolution, as for #1030.
