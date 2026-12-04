# M7.5 acceptance report (implementer evidence, not acceptance)

Card #1050, owner direction 2026-11-30. Status: **implementer evidence only.** Independent review and exact-head CI are pending;
this report is not an acceptance and the cards are not Done. Stack: PRs #58 (#1046), #61 (#1047),
#68 (#1048), #76 (#1049), and this one (#1050).

## The eight queries

| Query | State | Evidence |
|---|---|---|
| find_existing_capability | implemented | claimed provisions with status, basis, evidence ids, staleness |
| find_similar_projects | implemented, candidates | shared contract ids or exact labels; no score |
| get_project_context | implemented | repositories, provisions, relationships, declared gaps |
| identify_duplicates | implemented, candidates | `verified_duplicate:false` always |
| recommend_consolidation | implemented, advisory | `decision_required:true`; nothing executed |
| get_portfolio_priorities | implemented, evidence-only | empty until objective claims exist (tracked gap: no discovery produces objectives) |
| explain_project_relationships | implemented | one-hop claims with evidence |
| recommend_next_action | implemented, advisory | declared gaps, planned, stale, conflicts |

## Cohort (`crates/portfolio-cli/tests/e2e_m7.rs`, real binary, four repositories)

- Discovery, capability search, comparison, priorities and next actions answer through the API, and the
  MCP answers are byte-equal to the API answers for all eight.
- The workbench page holds the same snapshot and references nothing external.
- Planning preview from a real next-action row is `proposed`, `actions_taken` empty, board file untouched.
- Access: revoking one repository's sources removes it from every surface (API, MCP, workbench); a revoked
  project and an unknown one give the same empty answer.
- Recovery: a copied database answers identically; a truncated file gives exit 1 and no output; restore
  returns the original answer. MCP ends cleanly when stdin closes.

## Resource cost (one local run, debug build, four repositories)

Eight API calls (eight processes) 37 ms; eight MCP calls in one session 23 ms; workbench build 12 ms;
API output 8.8 KB total; workbench page 26 KB. The test asserts only a 20 s smoke bound. Larger
registries are not measured.

## Gaps and limits

- No live GitHub, live board or third-party MCP client was exercised; no independent review yet.
- `rusty_mcp_server` was not available to evaluate; the MCP adapter is hand-written (D14, see MCP.md).
- The browser test (`scripts/test_workbench.js`) is run by hand, not in CI.
- Priorities stay empty on real data until an objective source exists.
- Q29 (does the owner's "stop deferring" cover D79/D80) is settled by D81: yes, both. #1026/#1027 are untouched by M7. Independent M7 acceptance is settled by D82 (Codex receipts plus exact-head CI).

Operator guide: [M7-OPERATOR.md](M7-OPERATOR.md).
