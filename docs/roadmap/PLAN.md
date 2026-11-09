# Implementation roadmap

No dates or duration commitments are inferred. Each milestone ends in independently reviewed, exact-head CI-green work.

| Milestone | Dependencies | Acceptance and measurable outcome |
| --- | --- | --- |
| M0 Discovery/architecture | owner foundation approval | Source assessment, boundaries, contracts and evidence limitations recorded |
| M1 Registry/first slice | M0 | Four projects/repositories, five observations, one advisory overlap; repeat import no-op; restart/failure/evidence tests |
| M2 GitHub discovery | M1 | Paginated authorized metadata import; checkpoints, ETag/revision skipping, retry/rate-limit and access-loss tests; bounded 300-repository metadata fixture benchmark |
| M3 Capabilities | M1, M2 for live data | Revision-bound Cargo graph; features/targets/missing manifests explicit; compare reuse of existing metadata contracts |
| M4 Continuity | M1; source-specific contracts | Source-linked purpose/status/decisions/blockers/next action; authorized export and RemindMe adapters; missing context remains explicit |
| M5 Consolidation | M3, relevant M4 evidence | Explainable interface/behavior/test comparisons; retain-separately cases; confidence and possible loss; no source mutation |
| M6 Prioritization | M3–M5 usable evidence | Configurable weights, owner scenarios, dependency effects, missing estimates; deterministic what-if reports |
| M7 Interfaces | stable query contracts; incremental after M1 | Permission-scoped read-only MCP/API then interactive workbench; version/freshness/access tests; approved planning handoff |

M1 follow-on: relational entity/edge projections and richer lifecycle/maturity/ownership/decision model. Do not expand the first fixture into a full analyzer implicitly. M2 live synchronization, M4 service integrations, M5 behavioral equivalence and M6 ranking are not delivered by this bootstrap.

Next recommended bounded increment after independent acceptance: metadata-only paginated GitHub adapter with deterministic fixture server, per-source checkpoint and interruption tests. Do not analyze or clone all 300 repositories.

M0.3 / Mill Board #1017 specifies the [identity/evidence semantics](../../contracts/v1/IDENTITY-EVIDENCE.md) and illustrative examples. Accepted through independently reviewed PR #4, merged as `7fab14beaf68f67b6b7f1cc3ea6b424773a8fdf7`; Board #1017 is Done revision 17. M1 implements those semantics through a separately reviewed contract/migration; the existing v1 runtime is unchanged. This task does not authorize starting the metadata adapter or other milestone work.
