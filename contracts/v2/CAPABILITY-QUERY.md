# Capability query contract v1

Mill Board #1478 / D53, D54. `portfolio-capability-query-v1` is a separate, additive local request/response family over the unchanged [registry model v2](README.md). It does not change `portfolio-registry-query-v1` or any existing contract. The executable types are [`WireRequest` / `Response`](../../crates/portfolio-app/src/capability_query.rs) over [`capability_view`](../../crates/portfolio-app/src/capability_view.rs). Unknown fields and versions fail closed. Local Rust/CLI interface only; no network API or MCP.

```
portfolio-cli capability-query DATABASE REGISTRY_ID REQUEST_JSON POLICY_JSON
```

The database is opened read-only: it is never created, migrated or modified. `POLICY_JSON` is the operator's local read policy (a list of readable source references). The grant is rechecked on every call.

## Request

```json
{
  "contract": "portfolio-capability-query-v1",
  "knowledge": "2026-11-12T00:00:00Z",
  "effective": "2026-11-12T00:00:00Z",
  "stale_before": "2026-11-01T00:00:00Z",
  "limit": 20,
  "max_provisions": 10,
  "capability": null,
  "cursor": null
}
```

`limit` (capabilities per page) and `max_provisions` (per capability) are 1–100. `capability` selects one capability ID. `cursor` is the previous response's `next`.

## Response

`contract`, `schema_version` (1), `snapshot`, `partial`, `capabilities`, `truncated`, `next`, `missing`. `snapshot` is the SHA-256 of the complete visible answer for the request's filters, times and cutoff, across all pages; it is not a persistence digest, and hidden-only changes leave it unchanged. Each capability has `id`, `label`, `provisions_truncated` and `provisions` with `implementation_id`, `implementation_label`, `repositories`, `status` (`observed`/`planned`), `basis` (`observed`/`inferred`/`owner_approved`), `applicability`, `selection`, `claim_id`, `evidence_ids` and `stale` (any cited evidence retrieved before `stale_before`). The same documented name in two repositories is two capabilities; nothing infers equivalence, a canonical choice or approval. There are no totals or denied counts.

## Outcomes

| Case | Exit | Output |
| --- | --- | --- |
| Results, empty result, or no readable records | 0 | Valid JSON; an empty `capabilities` list |
| Denied capability vs nonexistent capability | 0 | Identical empty result |
| Valid but partial: a whole-registry gap (for example an incomplete sync) is visible | 2 | Valid JSON with `partial: true`. Never read as complete or current |
| Invalid request or contract, bounds outside 1–100, invalid or stale cursor, missing or unsupported database, unreadable registry | 1 | Diagnostic on stderr, no JSON on stdout |

A cursor is opaque: copy `next` unchanged into the same request. It is bound to the complete request (every field but `cursor`) and to `snapshot`, as in `portfolio-registry-query-v1`. If the request, the grant, decision authority or the visible data changed between pages, or the cursor is forged or names a hidden or unknown record, the call fails with one generic diagnostic; restart without a cursor. A cursor is a consistency token, not a credential. `truncated` is true exactly when `next` is set.

Not covered: publishing a registry (a separate command), live sync, overlap or evidence-retrieval queries.
