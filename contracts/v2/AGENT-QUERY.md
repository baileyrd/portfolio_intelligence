# portfolio-agent-query-v2

**v2 (D89, D92):** adds `get_activity_candidates{project?}` and renames the whole contract. `portfolio-agent-query-v1` requests are rejected on every surface (CLI, MCP, workbench, planning preview), never upgraded (D21); the response `schema_version` is 2. The eight v1 queries behave as before. v1 text follows with its name updated.

Additive local contract (owner direction 2026-11-30). `portfolio-cli agent-query DATABASE REGISTRY_ID REQUEST_JSON POLICY_JSON`.
Reads the committed registry only, rechecks the grant on every call, never writes. Exit 0 complete,
2 valid but partial (whole-registry gap, e.g. incomplete sync), 1 error.

Request (`deny_unknown_fields`): `contract`, `knowledge`, `effective`, `stale_before`, `limit` (1..=100),
`cursor` (previous `next_cursor`, opaque), `query` tagged by `type`:
`describe`, `find_existing_capability{capability?}`, `find_similar_projects{project}`,
`get_project_context{project}`, `identify_duplicates`, `recommend_consolidation`,
`get_portfolio_priorities`, `explain_project_relationships{project}`, `recommend_next_action{project}`,
`get_activity_candidates{project?}`.

Response: `contract`, `schema_version`, `snapshot` (hash of the visible answer, paging-independent),
`availability`, `partial`, `items`, `next_cursor`.

`get_project_context` items carry `relationships` (each with `applicability` and `selection`) and `state`: the
project's lifecycle, maturity, activity and ownership claims with value, basis, applicability, selection,
validity bounds and evidence. A claim retained as `possibly_superseded` is labelled, never shown as settled.

Rules: a project is a Project or Repository entity. Hidden, denied and missing projects give the same
empty `missing_or_unavailable` answer. A cursor bound to another request, snapshot or offset gives one
error. Similarity uses shared contract ids or exact labels and carries no score. Duplicates and
consolidation rows are candidates (`verified_duplicate:false`, `decision_required:true`); nothing is
executed or decided. Priorities list claimed `objective` entities and who `pursues` them, empty until
such claims exist. Next actions are declared gaps, undeclared lifecycle/maturity/activity, planned
provisions, stale evidence and unresolved conflicts, advisory only. `describe` states each limit.

## get_activity_candidates (v2)

Advisory activity observations, link candidates and dormancy candidates from a `portfolio-development-derived-v1` document ([GITHUB-DEVELOPMENT](../v1/GITHUB-DEVELOPMENT.md), the `derive` output) supplied to the call. The query reads that file only: no network, no token, no registry write. Without a document, or with a hidden, denied or unknown `project`, the answer is the same empty `missing_or_unavailable` one. With a document but no visible entity and no `project`, the answer is empty and `available_or_unknown`, exactly as for a registry where those entities never existed. A document that is not `portfolio-development-derived-v1` schema 1 and `advisory` is an error.

Each item has `kind` (`activity_observation`, `link_candidate`, `dormancy_candidate`), `basis` (`observed` for observations and dormancy, `inferred` for links), `advisory: true`, `decision_required: true`, `snapshot_generated_at`, `snapshot_complete` and a `detail` with `evidence` (the repository entity and, for links, the project). `snapshot_complete` is scoped to the authorized view: false only if a repository the caller can see was requested but not read. Whole-source provenance (the snapshot digest, the source's own completeness, unread hidden repositories) is never returned, because it can differ solely because a hidden repository is in the source. Links carry only the `unverified_name_match` label and `verified: false`. Their `archived`/`fork` flags come from the file; `shared_repository` and `multiple_repositories` are recomputed from the links the caller is authorized to see (before `project` scoping), because the file's counts span the whole source and a hidden repository or project could change them. Dormancy is observed inactivity for the window, not abandonment (D10), and is shown only where the same document holds a complete `meaningful_work` observation: `unknown` and `metadata` are never dormant.

The grant is rechecked on every call against the registry view and policy: an item appears only if every entity it names (the repository `repo-gh-<id>`, and for links the project) is visible, so hidden entities give the same answer as a dataset where they never existed, byte for byte, even when the derived document was produced from a larger source (tested with separately derived documents). `project` limits items to that project's repositories and links naming it. Items are ordered by key; `snapshot` and cursor rules are unchanged. MCP tools expose the query but `mcp-serve` takes no derived document in this slice, so over MCP it answers `missing_or_unavailable`.

**CLI:** `portfolio-cli agent-query DATABASE REGISTRY_ID REQUEST_JSON POLICY_JSON [CONFIG_JSON DERIVED_JSON]`. With the two optional arguments the derived document's `source_binding` must equal the binding of `CONFIG_JSON` (scope, policy, grant revision); another binding is an error ("run development and derive again"), never an empty answer. The check needs no token (D93): the binding formula is shared with the sync adapter, so the agent-facing process never holds the GitHub credential. `derive` uses the same token-free binding.
