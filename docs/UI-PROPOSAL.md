# UI proposal: one UI for all derived data and insights

Status: **proposal.** Three separate owner decisions are recorded and nothing else is approved. **D105 (shape):** extend the workbench snapshot, server later (relayed Hearth card tap, 2026-12-06). **D106 (theme):** direction B "Contact Map" for the design mocks only; it does not restyle the real page. **D107 (relayed separately):** the `portfolio-workbench-v2` bundle (D21) and the `SOURCES_JSON` manifest are approved, so card U1 may start. Still **not decided**: implementation of cards U2-U8, the optional server (U9), and deployment, sharing or hosting. No UI code beyond U1 is built from this document until the owner approves the cards, and this PR (#102) carries docs and static mocks only. **Later, separately:** D108 applied theme B to the real page and approved card U2; D109 approved U3, and D112 puts a read card U3a first. D117 approved U4 (grant per D119), and D121 approved U5. D124 approved U6-U8 (D125, D126), D128 approved browser tests in CI, D127 approved the U9 loopback server card (read-only, loopback only, no new dependency), and D129 approved the optional v2 sections resume, evidence, whatif and `evidence_scopes` (D21). The owner reviews and approves PRs #102-#111 himself (D130). Not approved: sharing, hosting, any write path, any new runtime dependency.

Trigger: the owner paused the city view (D103) and asked for "a UI that provides all the data and insights derived."

## Constraints already recorded

Read-only and advisory (D1, D9); observed, inferred, planned and approved stay visibly distinct (D10); repository content is evidence, never instructions (D11); the grant is rechecked on every read and hidden sources leave no trace (D43); UI, CLI, MCP and API compose the same app services (D7); minimal, justified dependencies (D12, D14); one local process, no hosted service (D15); unknown contract versions fail closed and any change bumps the version (D21); no automatic classify, merge, retire or reprioritise (D9). D62 allows one vendored JS file for the city page only; it approves no other library.

## 1. Inventory: what PI derives, and where it shows

"Workbench" = `portfolio-cli workbench` (#1048, `contracts/v2/WORKBENCH.md`): four views over the registry query layer. Most of the rest is reachable as CLI JSON or MCP today, but not all: scoring, what-if and the priority report (row 15) and the evidence store (row 18) have no CLI, MCP or registry query yet, so a UI could not read them through today's query layer; they need a new query or read command first (a contract decision).

| # | Data or insight | Produced by | Contract | Shown in workbench? |
|---|---|---|---|---|
| 1 | Projects and repositories, context, lifecycle/maturity/activity/ownership claims with basis and evidence | `agent-query get_project_context`, `registry-query` | AGENT-QUERY, QUERIES | **Yes** (Projects) |
| 2 | Relationships between projects (typed, with applicability and selection) | `explain_project_relationships` | AGENT-QUERY | **Yes** (Projects) |
| 3 | Similar projects | `find_similar_projects` | AGENT-QUERY | **Yes** (Projects) |
| 4 | Advisory next steps (declared gaps, stale evidence, conflicts) | `recommend_next_action` | AGENT-QUERY | **Yes** (Projects) |
| 5 | Capabilities and who provides them | `find_existing_capability`, capability query | CAPABILITY-QUERY | **Yes** (Capabilities) |
| 6 | Duplicate candidates and consolidation tradeoffs | `identify_duplicates`, `recommend_consolidation` | AGENT-QUERY, OVERLAP | **Yes** (Duplicates) |
| 7 | Claimed objectives and who pursues them | `get_portfolio_priorities` | AGENT-QUERY | **Yes** (Priorities, claims only) |
| 8 | Activity observations, dormancy candidates, repository-to-project link candidates | `development` then `derive`, served by `get_activity_candidates` (D88-D93) | GITHUB-ACTIVITY, GITHUB-DEVELOPMENT, AGENT-QUERY v2 | **No** |
| 9 | Raw sync state: repositories, freshness, completeness, coverage gaps | `sync`, `repos` | GITHUB-SYNC | **No** (only the Partial banner) |
| 10 | Link inference into continuity (dependencies for resume) | `continuity::from_links` (D94, #1037), `resume` | continuity module | **No** |
| 11 | Resume view: what a dormant project needs to restart | `resume` | continuity module | **No** |
| 12 | Imported knowledge: documents, revisions, tombstones, coverage | `knowledge-import`, knowledge store (D95, D96, #1033) | KNOWLEDGE-IMPORT | **No** |
| 13 | Initiative and decision candidates with stance and flags | knowledge candidates (#1036) | KNOWLEDGE-CANDIDATES | **No** |
| 14 | Retrieved memories as evidence | memory retrieval seam | REMIND-ME-RETRIEVAL | **No** |
| 15 | Scoring, what-if comparisons, priority report (ranking, next action, alternatives, factor coverage) | `scoring`, `whatif`, `priority_report` (M6) | PRIORITIZATION | **No**, and no CLI or query exists yet (D52, D77: adding one is a query-contract decision) |
| 16 | Dossier, recommendation for one candidate pair | `recommend` (D97) | HANDOFF | **No** |
| 17 | Owner-decision proposals and refusal records, history | `propose`, `proposals` (D97) | HANDOFF | **No** |
| 18 | Evidence store: Ledger-style evidence refs with `occurred_at` and `recorded_at` kept apart | evidence store (#1697, D100-D102) | LEDGER-EVIDENCE | **No**, no read command yet |
| 19 | Planning preview for a board card | `plan-preview` | PLANNING-PREVIEW | **No** |
| 20 | GitHub PR, issue and CI per repository | `city` (paused, D103) | CITY | Separate page, paused |

Reading: rows 1-7 are covered. Row 8 is the biggest gap because the data is already derived and served by an agent query. Rows 12-19 sit in separate files or stores with their own grants and have no shared read path yet. Row 15 needs a query-contract decision before any UI can show it. Verify rows 9, 10, 11, 14 and 18 against code when the cards start; the "not shown" claims come from reading `workbench.rs`, which queries only rows 1-7.

## 2. Options

**A. Extend the workbench (static, self-contained HTML snapshot).**
Add views to the existing page; `workbench` gains optional inputs for the extra sources. Same stack: plain HTML, CSS and JS, no dependency, no build step, no network, CSP `default-src 'none'`, `textContent` only.
- For: zero new dependencies; already accepted by the owner (#1048); no listener, so nothing to secure; offline, one file. Regenerating applies the current grants and policy **only to the new snapshot**: it cannot revoke, recall or erase older copies of an earlier snapshot that were saved, copied or sent elsewhere (already documented in `docs/M7-OPERATOR.md`).
- Sensitivity and audience: the file embeds all authorized data in clear text (evidence text, knowledge, proposals), so it is as sensitive as its most sensitive embedded source. Treat it as local operator output for the person who holds the grant. Sharing it is a separate owner decision per audience; a copy given to someone outside the grant cannot be taken back. Each new view that embeds a source (knowledge, evidence, memories) must state that source's audience and show it in the page header.
- Against: a snapshot, not live, so it is stale until regenerated; one command takes many file arguments; the page holds all data it was built with (already documented risk); heavy views (knowledge text, evidence) grow the file.
- Contract: the embedded bundle schema `portfolio-workbench-v1` gains sections. Adding sections to a closed schema is a version bump (D21), so `portfolio-workbench-v2`.

**B. Local read-only server (`portfolio-cli serve`, loopback only).**
A small HTTP server that answers the same queries live and serves the same page.
- For: always current; no regeneration; cursors and paging on large data instead of embedding everything; per-request grant recheck (D43 fits naturally).
- Against: new surface and an unapproved one (D69's "no HTTP server in the CLI" was written for city only; it is not a ban, but nobody approved a server); needs either a dependency (an HTTP crate) or hand-written `std::net` parsing; must defend loopback binding, Host/Origin checks and DNS rebinding; revocation and lifecycle become process concerns; D15 stays satisfied (one local process).
- Contract: the HTTP shape is a new contract family.

**C. Hybrid: A first, then B reusing the same page.**
Ship A. If staleness hurts in real use, add B later behind the same view code, serving the same bundle sections over HTTP. The page code is written once against a `fetch(section)` seam that A fills from embedded JSON.
- For: gets value now with no new surface; the decision on a server is made with evidence of use.
- Against: the seam is a small design cost now; B may never be needed.

**D. Other.** Terminal UI, or a desktop shell: new dependency families and no fit with the existing browser-based workbench. Not recommended.

## 3. Recommendation

**Option C, starting as A.** Extend the workbench, read-only, offline, no new dependency, with views for rows 8-19 in priority order below. Write the page against one data seam so a loopback server can be added later without rewriting views. Do not build the server now; if wanted, it is its own owner-approved card.

Why: it matches D7 (same services), D14 (no dependency), D43 (regenerate after any grant change, for the new snapshot only; older copies stay as they were), and the owner already accepted the workbench. The one real cost is staleness; the header already shows knowledge and effective times on every view, and the new views will show each source's own observation time (D10) so staleness is visible, not hidden.

Needs the owner's call (escalation list): a `workbench-v2` bundle version (D21), whether new sources are read at snapshot time through a single operator manifest file (recommended: one `SOURCES_JSON` argument instead of ten positional arguments), and later any server, library, write path or new query.

## 4. UI shape (for A)

- **Overview** first: counts that matter without ranking anything (projects, dormant candidates, unresolved conflicts, open decision proposals), each linking to its view, plus a freshness table: every source with its own observed-at time, completeness and coverage gaps.
- **Views**: Projects, Capabilities, Duplicates, Priorities (existing); **Activity** (observations, dormancy, link candidates), **Knowledge** (documents, candidates, memories), **Resume** (dormant project restart view with inferred links), **Proposals** (recommendations, proposals, refusals, history), **Evidence** (store browser), **Sources** (sync and coverage).
- **One visual grammar** for provenance (D10): observed, inferred, planned and approved always look different; advisory items carry `decision_required` and never show an action button. Similarity is never shown as a score or as duplication.
- Keep existing keyboard model (`/`, arrows, Enter, `[` `]`, Backspace) and states (loading, empty, unavailable, partial, truncated, conflicting).
- Design process: write a `PRODUCT.md` product record for the UI (users, purpose, tone, anti-goals) and design from it with the owner's design tooling (Impeccable for the product record and design review, agentcanvas for layout mocks). Those tools are not available in cloud sessions, so the mock card (U0) must run in a session on the owner's machine; its output is a design reference, not a runtime dependency.

## 5. Card breakdown (proposed; none started)

Order by value; each card is read-only, additive and ends in one reviewable PR. Names are working titles.

| Card | Scope | Depends on |
|---|---|---|
| U0 | `web/workbench/PRODUCT.md` product record plus design mocks of all views (owner machine, Impeccable and agentcanvas); docs and assets only | owner approves shape |
| U1 | `portfolio-workbench-v2`: bundle sections, `SOURCES_JSON` manifest, data seam in the page, freshness table, Overview and Sources views; browser test extended | U0 |
| U2 | Activity view (row 8): observations, dormancy and link candidates from the `derive` file, with the binding check (D93) | U1 |
| U3a | Read-only knowledge reader (Approved, D114; grant mapping D113, versioned POLICY_JSON D115): read commands over `KnowledgeStore` (documents, revisions, tombstones, coverage), a memory-search file input, and the knowledge-scope and memory grant mapping | owner approved U3a and the versioned policy (D114, D115) |
| U3 | Knowledge view (rows 12-14): documents, revisions, tombstones, candidates with stance and flags, memories as evidence | U1, U3a |
| U4 | Proposals view (rows 16-17): `recommend` output, proposal and refusal history, owner-decision note. Grant check settled (D119, D120): a new `SOURCES_JSON` source kind reads the handoff DATABASE at build time and a reviewed `handoff_repositories` list in `portfolio-read-policy-v2` re-checks the grant (D43). Row 16 (`recommend` output, not persisted) and the owner-decision note stay shown as unavailable | U1 |
| U5 | Resume and link-inference view (rows 10-11). **Approved**, D121. Optional v2 section and a new `SOURCES_JSON` source kind (D122); grant check: visible entities derived from the policy `sources` list, resume input for a non-visible project dropped with no trace (D123, Q42); families with no read path show as unavailable | U1, U2 |
| U6 | Evidence view (row 18): needs a read-only store query first; may need its own small card | U1 |
| U7 | Priorities what-if (row 15): needs a new additive report contract and read-only command (D126, D52, D77); no `agent-query` bump | Approved D124; contract settled D126 (new additive contract, no `agent-query` bump) |
| U8 | Plain-language empty and error copy, accessibility pass (contrast, keyboard, reduced motion), browser tests added to CI if the owner wants Chromium there (today they run by hand) | U1-U6 |
| U9 (optional) | Loopback read-only server behind the data seam. **Approved**, D127 (card only; defaults D131: no HTTP crate, GET only, loopback bind, Host/Origin checks, per-request grant recheck) | Approved D127; data seam from U1 |

Dependencies: none new for U0-U8. Tests follow the workbench pattern: Rust tests for bundle content, revocation and hostile `</script>` input; browser scripts for navigation, empty states and no network.

## 6. Not in scope

City view: paused (D103); nothing deleted, nothing extended. Any write path, approval action, auto-merge or auto-reprioritise. Live Ledger or RemindMe transport (D99, D100). Public hosting.

## 7. Open points for the owner

1. Shape: **decided**, D105 (extend the workbench, server later). Listed only so the four separate approvals stay visible.
2. **Approved**, D107: `portfolio-workbench-v2` and a `SOURCES_JSON` manifest; card U1 may start. **Approved**, D108: theme B on the real page and card U2. **Approved**, D109: card U3 (Knowledge view, rows 12-14; rows with no read path wait on U3a, D112). **Approved**, D117: card U4 (Proposals view, rows 16-17; grant check settled, D119 and D120). **Approved**, D121: card U5 (Resume and link-inference view, rows 10-11; optional v2 section per D122, grant check open, Q42). **Approved**, D124: cards U6, U7 and U8 (each read-only; U6 grant: `evidence_scopes` list and `evidence-read`, D125; U7 contract: new additive report command, no `agent-query` bump, D126; browser tests in CI still open, Q45).
3. Whether row 15 (priority what-if) should get a query now (U7) or wait.
4. **Decided**, D128: browser tests run in CI (Playwright/Chromium as a CI-only tool dependency; shape D132).
5. Audience and sensitivity of each embedded source, and who may receive a snapshot (see Option A).
