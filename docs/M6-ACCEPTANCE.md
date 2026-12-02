# M6 prioritization acceptance report (#1042-#1045)

Status: implemented, awaiting independent review. Not Done.

| Card | PR | Evidence |
|---|---|---|
| #1042 factors and uncertainty | #56 | `portfolio_domain::prioritization`, 11 tests, `contracts/v1/PRIORITIZATION.md` |
| #1043 scoring | #59 | `portfolio_app::scoring`, 8 tests (golden, monotonicity, sensitivity, ties) |
| #1044 what-if | #63 | `portfolio_app::whatif`, 7 tests (cycles, blockers, unknowns, overrides) |
| #1045 reports | this PR | `portfolio_app::priority_report`, 5 tests |

Checks per PR: fmt, check, clippy `-D warnings`, test --workspace, `git diff --check` pass.

Factor coverage: all ten factors modelled with fixed units and direction. Missing factors reject;
unknown stays unknown and is excluded from the score, never zero.

## Gaps for the reviewer
- No CLI subcommand or `Query` variant yet (D52/D77 owner-visible decision). JSON is app-level.
- Cohort validation uses synthetic and example assessments only. No real cohort assessments exist,
  because upstream cards (#1030-#1041) were waived, not delivered. Measured values need those.
- The prerequisite `Graph` is caller-supplied, not yet projected from the M3.3 dependency graph.
- Thresholds (low confidence below 50, 3 alternatives) are documented constants, not owner config.

## Policy note
Starting M6 ahead of the MVP gate, waiving upstream dependencies and the status of gate #1425 are
owner direction relayed in the project thread. They are not recorded in the decision log by this
stack, and #1425 is not treated as independently accepted. Reviewers should not read these PRs as
evidence that the gate passed.
