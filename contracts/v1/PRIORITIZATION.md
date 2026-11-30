# Prioritization factors and uncertainty (v1)

Additive contract for #1042 (M6.1). Types: `portfolio_domain::prioritization`. Scope and gate policy (M6 start, upstream waivers, MVP gate #1425) are not decided here; see the separate decision record.
Examples: `examples/prioritization-assessment.json`, `examples/prioritization-config.json`.

## Rules
- Advisory only. An assessment holds no Mill Board priority, and unknown JSON fields are rejected, so
  one cannot be added. Nothing here writes to Mill Board (D1, D9).
- Ten factors: `strategic_value`, `reuse`, `maturity`, `remaining_effort`, `technical_risk`,
  `dependencies`, `duplication_reduction`, `opportunity_cost`, `owner_preference`,
  `evidence_confidence`. Each must appear exactly once.
- Each estimate is `known` (whole-number `value` plus `provenance`) or `unknown` (with a `reason`).
  A missing factor is rejected; unknown is never treated as zero.
- Provenance kinds stay distinct: `measured` (cited `evidence_ids`), `owner_estimate` (`owner`,
  `recorded_at`), `inferred` (`analyzer`, `evidence_ids`).

## Units and normalization
| Factor | Unit | Direction |
|---|---|---|
| `remaining_effort` | whole person-days | cost |
| `dependencies` | count of unresolved prerequisites | cost |
| `technical_risk`, `opportunity_cost` | score 0-100 | cost |
| the other five | score 0-100 | benefit |

Normalized value is 0-100, higher meaning higher priority: cost factors are inverted, and effort
and dependency counts are clamped at the configured ceiling (integer, rounds down).

## Config
Owner-supplied `weights` (one per factor, 0-100, 0 ignores it, not all zero), `effort_ceiling_days`
and `dependency_ceiling` (both > 0). No default weights, ceilings or measurements exist.
`schema_version` must be 1. Scoring, freshness and confidence labelling belong to #1043.

## Scoring (#1043, `portfolio_app::scoring`)
`score = sum(weight * normalized) * 1000 / known_weight`, in thousandths (0-100000). Unknown
weighted factors leave the average and are listed in `unknown`; `coverage_pct` is the known share
of configured weight. Zero-weight factors are ignored. Each contribution carries its raw value,
normalized value, weight, provenance label and a `stale` flag (caller policy over cited evidence
ids; stale evidence is flagged, not dropped). `low_confidence` is set when coverage or the
normalized `evidence_confidence` is below 50, or when nothing is known (no score). Ranking is
score descending, unscored last, ties by subject, with `tied_with_previous` set.

## What-if comparisons (#1044, `portfolio_app::whatif`)
A scenario (`resume`, `consolidate{into}` or `archive` of one subject, plus owner estimate
overrides) is compared with the baseline ranking over a read-only prerequisite graph
(`examples/prioritization-whatif.json`). The report gives baseline and projected rankings, rank
changes, transitive downstream dependents, assumptions and a feasibility state: `blocked`
(unresolved prerequisites), `cyclic`, `unknown` (unknown node, consolidation target or remaining
effort) or `no_known_blocker`, which is an assumption and not a plan. Downstream score impact is
unknown unless an override states it. Nothing is applied, scheduled or written to Mill Board.

## Priority report (#1045, `portfolio_app::priority_report`)
`report(assessments, config, graph, is_stale)` returns a serializable `Report` (`schema_version` 1):
the ranking, at most one `next_action` (resume one subject, only when no known blocker exists),
`why_now`, cited `evidence_ids`, `estimated_factors` (owner estimates and inferences), up to three
`alternatives` with their feasibility, per-factor `factor_coverage` (measured / owner estimate /
inferred / unknown counts) and the owner `knobs` (weights and ceilings). With no unblocked scored
subject, `next_action` is null and `reason` says so. Output is deterministic and independent of
input order. No CLI subcommand or registry `Query` variant exists yet: adding one is a
query-contract decision (D52, D77).
