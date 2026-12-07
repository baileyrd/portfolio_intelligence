# Impact tools: MCP stdio surface (#1719 slice 3)

Contract `portfolio-impact-config-v1`. Additive; no existing contract changes except one optional policy list (D21). Advisory and read-only (D1, D9); nothing is executed and no repository content is read (D11).

## Command

`portfolio-cli impact-serve CONFIG_JSON POLICY_JSON` speaks MCP over stdio (same adapter as `mcp-serve`, [MCP](../v2/MCP.md)) with three tools. No token, network or new dependency.

`CONFIG_JSON` is `{"contract":"portfolio-impact-config-v1","graph":"graph.json"?,"code_graphs":["code.json",...]}`. Paths resolve against the config's directory. Unknown fields are refused. Files built by `impact-build` ([IMPACT-QUERY](IMPACT-QUERY.md)) and `code-graph-build` ([CODE-GRAPH](CODE-GRAPH.md)); each digest is verified on load.

`POLICY_JSON` is the v2 read policy ([QUERIES](../v2/QUERIES.md)) with an optional fifth list, `impact_repositories`. Absent, a v1 policy or the bare array grants nothing.

## Grant (D20, D43)

Config and policy are reread on **every call**, so a rebuilt graph or a revoked grant applies at once. A repository not in `impact_repositories` is dropped from the graphs before any query: its symbols, packages and edges (an edge needs both ends readable) leave no trace in an answer, a count or an error. A hidden repository and a nonexistent one give the same error text. A graph or config file that cannot be read or verified is a tool error that names no path.

## Tools

All inputs are closed schemas; unknown or missing arguments are tool errors (`isError: true`), never guesses. Every answer names the commit each graph was built from and says `fresh`, `stale` or `unchecked` (D10). `current` is a map from repository id to the commit the caller considers current (a single commit string is not accepted); it is how the caller states what is current; omitting it is `unchecked`, never fresh.

- `impact`: dependents or dependencies of a package, as `impact` in IMPACT-QUERY, over readable repositories.
- `callers`: callers or callees of a symbol, as `callers` in CODE-GRAPH, over readable code graphs.
- `change_impact`: `{repository_id, paths (1..200), depth (1..5, default 2), current?}`.
  - `code`: symbols defined in the changed files (`changed_symbols`) and their transitive callers by BFS, each with `hops`, nearest first, at most 500 (`truncated` says when cut). Edges from module-level pseudo symbols are not followed. Every edge is inferred.
  - `packages`: each path is mapped to the package whose manifest directory contains it; `changed_packages` and their `dependents` come from the package graph, with `certain` as in IMPACT-QUERY.
  - `unmatched_paths` lists paths no graph could place; `unknown_repositories` lists readable names with no graph. `missing_layers` names the layer (`code`, `packages`) not configured for the repository. `complete` is true only when both layers are present and fresh, nothing is unmatched or truncated, and gaps are empty. A missing layer is reported as missing, never as no impact.

## Not covered

A live bundle producer, other languages, a parser crate or SCIP ingest (D140), a graph database (D136), write tools, and moving card #1719.
