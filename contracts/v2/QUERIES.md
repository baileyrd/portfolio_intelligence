# Local registry query contract v1

Mill Board #1021 / M1.6. `portfolio-registry-query-v1` is a separate local request/response family over the unchanged [registry model v2](README.md). The executable request schema is [`Request` / `Query`](../../crates/portfolio-app/src/registry_query.rs). Unknown fields, variants and versions fail closed. This is a local Rust/CLI interface; network API/MCP, authentication services and synchronization remain later work.

## Requests and results

Every request supplies `contract`, RFC3339 `knowledge` and `effective`, `limit` (1–100), optional/null `cursor`, optional/null `stale_before`, and a tagged `query`. Query variants:

- `entities`: optional/null `kind` selects any accepted entity kind, including projects, repositories and capabilities. Only evidence-backed visible declarations appear; a declaration alone is not historical proof. Repositoryless projects remain visible through their other claims.
- `relationships`: optional/null `subject` and `predicate` select typed entity-valued claims. Both observed and planned, outside and superseded historical alternatives remain explicit.
- `external_links`: required `subject` returns exact source references and evidence attached to that subject's visible claims. These are evidence links, not fabricated project URLs or a new relationship predicate.
- `graph`: required `root`, optional/null `predicate`, `direction` (`outgoing`, `incoming`, `both`), `max_depth` (0–32), `max_nodes` (1–1000), `max_edges` (1–2000). Hierarchy uses `predicate: "part_of"`. Traversal includes applicable/uncertain, unsuperseded typed alternatives, with original basis and content status. Plans remain labeled and do not become observed implementation.

Example request (no cursor):

```json
{
  "contract": "portfolio-registry-query-v1",
  "knowledge": "2026-11-10T00:00:00Z",
  "effective": "2026-11-10T00:00:00Z",
  "stale_before": "2026-11-09T00:00:00Z",
  "limit": 20,
  "cursor": null,
  "query": {"type": "entities", "kind": "project"}
}
```

Responses contain `contract`, `snapshot`, the requested times, `availability`, `source_coverage`, `unavailable_sources`, `truncated`, `items`, and nullable `next_cursor`. There are no global totals or denied counts. Entity items contain `entity`, `support`, and visible `missing`. Relationship/graph edge items contain `claims`, `evidence`, independently verified `decisions`, and `conflicts`; graph node items contain `node`. Supporting record references retain original IDs and may point beyond a page or the traversed primary graph. They are not additional traversed edges. Evidence items preserve full authorized evidence, including source identity, revision, locator, raw text, digest and timestamps.

Applicability is `certain`, `uncertain`, or `outside`; selection is `candidate`, `possibly_superseded`, or `superseded`. Conflict state is `outside`, `unresolved`, `resolved`, or `uncertain`. Unknown effective bounds and conflicting alternatives are not collapsed. Freshness uses the explicitly requested retrieval-time cutoff: `stale`, `within_requested_cutoff`, or `unknown` when no cutoff is supplied. `source_time_known` independently marks a missing source timestamp. A cutoff is a caller policy, not evidence of current external truth.

## Pagination, traversal and access

Results sort by stable ID (graph rows by `edge:` / `node:` plus ID). Supporting collections and the visible snapshot projection sort deterministically. Breadth-first traversal orders candidate edges by claim ID and visits each node once, terminating cycles and shared paths without duplicating primary nodes/edges. `truncated` indicates an authorized eligible edge was excluded by a bound. It is independent of page size. Bounds apply to primary traversal results, not evidence bytes, provenance references, validation or full-model scan cost; no scale/byte-budget benchmark is claimed.

A cursor is bound to the version, complete request including filters, times, cutoff, bounds and page size, and complete **authorized visible projection**. Clients must copy it unchanged and repeat the request. Visible content or authorization/authority changes invalidate it with a generic diagnostic; restart without the cursor. `snapshot` is that visible projection's SHA-256, not the raw persisted snapshot digest. Hidden-only updates leave responses/cursors unchanged. Exact persistence hashes and inaccessible IDs are never encoded. Cursor offsets refer only to visible rows; cursors are consistency tokens, not credentials or signed capabilities. Each page rechecks current effective access and exact decision authority, including cached snapshots. In-flight callers must supply a consistent current policy for one query call.

`availability: "missing_or_unavailable"` is shared by absent and inaccessible requested subjects/roots. Unfiltered queries and known subjects use `available_or_unknown`; an empty relationship set does not prove absence. Every result conservatively reports `source_coverage: "unknown"` and `unavailable_sources: "not_enumerated"`, regardless of whether hidden sources exist. No denied-source identity, count or traversal metadata is exposed. Original model missingness appears only for visible subjects. A private source's disappearance is never deletion evidence.

## Persistence and CLI composition

The existing [`RegistryStore`](../../crates/portfolio-app/src/registry_store.rs) gains a narrow `query_snapshot` read. The SQLite implementation validates exact preserved snapshot bytes, lineage and legacy inputs inside a read transaction, then returns a structurally validated model with its envelope private and debug formatting opaque. This does not grant source access or decision authority. Each app query uses `RegistryModel::view` with the current ports. Existing whole-envelope `restore`, publication and rebuild still require all applicable grants/authority. No second registry, projection schema, migration, external read or write is introduced.

```
portfolio-cli registry-query DATABASE REGISTRY_ID REQUEST_JSON POLICY_JSON
```

The CLI opens the v2 destination read-only and calls the shared app query. `POLICY_JSON` is a separate, explicitly operator-maintained local read policy: an array of exact `SourceRef` objects already authorized for local reads. It must never be generated from a discovery payload or request. Empty `[]` denies everything. **Versioned form (D115):** the file may instead be an object `{"contract":"portfolio-read-policy-v2","sources":[SourceRef...],"knowledge_scopes":[...],"memory_scopes":[...]}`. `sources` is exactly the array above. The two scope lists are the reviewed allowlists for `knowledge-read` and `memory-read` (below); a third list, `handoff_repositories`, gates the workbench's handoff history (D119, D120), a fourth, `evidence_scopes`, gates `evidence-read` and the workbench's Evidence view (D125), and a fifth, `impact_repositories`, gates `impact-serve` ([IMPACT-TOOLS](../v1/IMPACT-TOOLS.md), D149). An absent list, and the bare array, grant no knowledge, memory, handoff, evidence or impact records (D116). Unknown fields, another `contract`, or any other shape is refused (D21); the file is re-read on every call. Exact matching includes source kind, scope, record, revision and locator. It is a local operator trust input, not an external permission check or credential. The CLI supplies `NoAuthority`: it cannot approve or expose canonical decisions as verified. Applications needing live authentication or real approval verification must supply independently trusted port implementations. Original v1 commands remain compatible. Invalid requests/stale cursors/corrupt stores exit nonzero with a local stderr diagnostic and no success JSON; diagnostics are not a stable remote error contract.

## Reuse, evidence and limits

The accepted [reuse assessment](../../docs/discovery/ASSESSMENT.md) was re-read. Rusty Mill `adk-graph` at `79c7b4876399cc8bc50415a9d924c6d1843525b9` was inspected again: its [manifest](https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/rusty_adk/crates/adk-graph/Cargo.toml) and [public API](https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/crates/libs/rusty_adk/crates/adk-graph/src/lib.rs) expose async workflow execution with ADK/runtime/stream dependencies. The query loop here operates on existing typed Portfolio claims; no generic graph engine or new external dependency family is added. Existing serde and SHA-256 are reused.

See [app regressions](../../crates/portfolio-app/tests/registry_query.rs), [CLI round-trip](../../crates/portfolio-cli/tests/registry_query.rs) and [validation/traceability](../../docs/VALIDATION.md#m16--mill-board-1021-registry-and-relationship-queries). Synthetic examples are transformed only in tests and confer no real approvals. Original v1 fixtures, artifacts, examples and snapshots are preserved. #1022, live services, external data capture, automatic classification, retirement and parent milestone acceptance are outside this slice. Independent exact-head review and hosted CI remain required.
