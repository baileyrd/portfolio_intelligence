# portfolio-agent-query-v1

Additive local contract (owner direction 2026-11-30). `portfolio-cli agent-query DATABASE REGISTRY_ID REQUEST_JSON POLICY_JSON`.
Reads the committed registry only, rechecks the grant on every call, never writes. Exit 0 complete,
2 valid but partial (whole-registry gap, e.g. incomplete sync), 1 error.

Request (`deny_unknown_fields`): `contract`, `knowledge`, `effective`, `stale_before`, `limit` (1..=100),
`cursor` (previous `next_cursor`, opaque), `query` tagged by `type`:
`describe`, `find_existing_capability{capability?}`, `find_similar_projects{project}`,
`get_project_context{project}`, `identify_duplicates`, `recommend_consolidation`,
`get_portfolio_priorities`, `explain_project_relationships{project}`, `recommend_next_action{project}`.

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
