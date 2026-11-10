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

The metadata-only paginated GitHub adapter with deterministic fixture server, per-source checkpoint and interruption tests remains an M2 candidate. Select work through the live expanded Mill Board root #1014 and accepted leaf prerequisites; this bootstrap recommendation does not dispatch it ahead of that order. Do not analyze or clone all 300 repositories.

M0.3 / Mill Board #1017 specifies the [identity/evidence semantics](../../contracts/v1/IDENTITY-EVIDENCE.md) and illustrative examples. Accepted through independently reviewed PR #4, merged as `7fab14beaf68f67b6b7f1cc3ea6b424773a8fdf7`; Board #1017 is Done revision 17. M1 implements those semantics through a separately reviewed contract/migration; the existing v1 runtime is unchanged. This task does not authorize starting the metadata adapter or other milestone work.

M0.4 / Mill Board #1018 records the [independent baseline review](../discovery/M0-ACCEPTANCE.md) against main `5b0384e3022108cbcfcf16a2ecafbaf3bef138f2` and the exact bootstrap head. Bounded discovery/design acceptance is recommended; the report itself requires coordinator review and exact-head hosted validation. Parent M0 and later milestones are not closed by this report.

M1.4 / Mill Board #1019 is the bounded executable [registry model](../../contracts/v2/README.md), pure compatibility preparation and model tests. Its prerequisites #1004 and #1018 are accepted; M0 #996 is Done. #1018's report was accepted via PR #7 at merge `5f772bae55e08476dc149b3133dfc67ab9908942`; #1006's offline demonstration was accepted via PR #8 at merge `8772459b9276c50c5f0988cbe70ef2d247b57900`. Earlier pending language above is historical. #1019 itself awaits independent review and exact-head CI; #1020 durable projections/storage transition and later milestones are not implemented or dispatched by it.

## Proposed MVP v1 release boundary

The [MVP scope](../MVP-V1-SCOPE.md), [criteria](../MVP-V1-ACCEPTANCE.md), [evidence matrix](../MVP-V1-GAP-ANALYSIS.md) and [delivery prompts](../MVP-V1-DELIVERY-PLAN.md) propose a smaller cross-milestone CLI release. Mill Board #1425 is its acceptance gate under #1014; #1424 tracks the unimplemented production GitHub runtime. Existing M0/M1 are Done, #1023/#1024 are Done, and #1025 has open PR #16; earlier pending/bootstrap wording is historical.

No original milestone or prerequisite is removed. The shorter #1031/#1038 path needs explicit review and Board dependency/slice reconciliation before dispatch. Full Cargo impact, continuity, behavioral consolidation, prioritization and graphical/agent integrations remain in M2–M7. Do not equate a passed MVP gate with completed milestone parents.
