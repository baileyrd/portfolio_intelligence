# Implementer Q&A — portfolio_intelligence
Questions the sources settle, each citing its source. `portfolio-intelligence-expert` adds an entry for a question it answers from sources; open items go to OPEN_QUESTIONS.md.

## Process
- **Q:** May I merge my own PR once CI is green? **A:** No: independent review plus exact-head CI plus an authorized merge. D6, D35.
- **Q:** CI failed on an infra problem; do I retry? **A:** Diagnose first, bounded retries, don't call it a code defect. D30, D32.
- **Q:** A reviewer asked for changes; new PR? **A:** No, same branch. D13.
- **Q:** Which card do I take? **A:** Smallest unclaimed, unblocked leaf with accepted prerequisites; check the live board, not docs/PROJECT-STATUS.md. D5; SPEC § Current state.
- **Q:** When is a card Done? **A:** After an authorized merge and verified acceptance on main. D31.
- **Q:** Which checks must pass? **A:** The D8 set plus the Python capture test. D8, D36.

## Architecture
- **Q:** May the domain crate use rusqlite, HTTP or other I/O types? **A:** No; domain is deterministic types and rules (serde is allowed: crates/portfolio-domain/Cargo.toml). D7; AGENTS.md "Dependency direction".
- **Q:** May discovery write a canonical classification or retire something? **A:** No. D9, D19; contracts/v2/README.md (`NoAuthority` denies every decision); D19.
- **Q:** Is a repo with no recent pushes abandoned, or a shared label a duplicate? **A:** No: inactivity isn't abandonment and similarity isn't verified duplication. D10.
- **Q:** A source returns 403/404 for a private repo. **A:** Unavailable metadata, never a deletion; grants are re-checked on every read. contracts/v1/GITHUB-METADATA.md (403/404); D20.
- **Q:** Do I need a new dependency? **A:** Check Rusty Mill capabilities first, then justify the crate. D12, D14.

## B2 / #1031 start (2026-11-15)
- **Q:** Is B2 cleared to start? **A:** Not until a child card of #1031 exists (D41) with the reduced dependency set recorded; `card_trace 1014` shows no child yet, and the Board still lists #1029 as a dep of #1031. Once the child exists the first increment is D47. D40, D41, D47; MVP-V1-DELIVERY-PLAN §B2.

## C / #1038 start (2026-11-15)
- **Q:** Is C cleared, and which prerequisites does its child card list? **A:** Not until a child card of #1038 exists (D41 names #1038; D47 precedent). Prerequisites B1 (D46) and B2 (#1470, PR #22); not #1032/#1037. D48; MVP-V1-DELIVERY-PLAN §C.
- **Q:** What matching basis is acceptable without semantic comparison? **A:** Name match is only `unverified_name_match`; `supported_overlap` needs deterministic documented-text agreement, both sides cited. D49; ACCEPTANCE C3.

## D / #1046 start (2026-11-15)
- **Q:** Is D cleared, and is a content-read network adapter part of it? **A:** A child card of #1046 must exist first (D50, D41 precedent); `card_trace 1014` shows none. No network adapter for content reads exists on main (D47) and plan §A/§D scope does not include one; it is an unowned gap (Q13). Live smoke for E needs it, fixture-based D tests do not (fake `ContentReadPort`). Publication into v2 is D's own scope (plan §D), not yet built.
- **Q:** Smallest safe first increment? **A:** The pure publication mapper without CLI or store (D50); store/ack/replay, then view, then CLI follow.
- **Q:** What exists for the current-grant-filtered capability index, and what is missing? **A:** `RegistryModel::view` filters evidence/claims per call and `taxonomy::index` over the view already drops revoked records (test in crates/portfolio-app/tests/registry_model.rs); missing is a bounded, labelled, non-disclosing app-layer view with Q2 equivalence tests; `registry_query` has no capability query and a new variant would change the query contract (D52).

## Sequencing after owner go (2026-11-16)
- **Q:** Order of A (#1424), the content-read adapter and the live smoke (#1425)? **A:** A, then the adapter child card, then E; the adapter reuses A's transport and grant fence (D61, D57, D60).
- **Q:** What can an agent cloud session not supply for the live smoke? **A:** The least-privilege token, owner/ID/path policy and an unrestricted api.github.com route; the session proxy only allows session-repository API paths (D61, D58).
- **Q:** Does D59 close Q10/Q11? **A:** No; the five #1046 children only, not B1/B2/C (D59).
- **Q:** May the content-read adapter child card be dispatched while PR #34 (package A residual) is open? **A:** Create it, but do not dispatch: D61 puts the adapter after A merges (it reuses A's transport and grant fence), and one change in flight per system. Endpoint set is settled by D63.

## 3D GitHub dashboard (2026-11-16)
- **Q:** Where does a visual front end sit, and is "CLI emits a versioned read-only JSON projection, a static page renders it" consistent? **A:** Yes for the shape: UI composes the same app services as CLI/API/MCP (D7; card prompts "CLI/UI compose ports"), one local process with no hosted service (D15), a new projection gets its own additive contract and leaves existing ones untouched (D47, D53), grants applied before derivation (D43). The JS library and timing are not settled (Q18). D7, D15, D43, D53; Board #1048.
- **Q:** Can GitHub tell agents apart today? **A:** No: every PR, review and comment posts as `baileyrd` (Q5); REST on 2026-11-16 shows PRs #25-#32 authored by `baileyrd`, type User. Interim display in Q19.
- **Q:** What existing work does the dashboard overlap? **A:** #1026 (M2.4, PR/commit/release activity metadata; Backlog, deps Done, deferred past the MVP gate), #1048 (M7.3 workbench; deps #1046, #1032, #1037 not Done), #1046 (query API parent), #1473 (Ready; touches the same GitHub adapter/retry files), and Q13 (another new endpoint family). No open PRs at main `b6dcdc4`. `card_trace 1014`, 2026-11-16; docs/MVP-V1-SCOPE.md §Deferred.

## Contract and analyzer versions on behaviour changes (2026-11-16)
- **Q:** Does a rules-only change (no wire-shape change) to a versioned contract doc need a version bump? **A:** Yes. D21/D42 say any contract change needs a version bump, fixtures, negative tests and docs; D70 and D73 applied it. A behaviour change goes in a new version section of the doc. A non-normative note (performance, a clarification of existing behaviour) needs none. The wire `schema_version` follows the file format's own contract: EXTRACT-CLI.md owns the extraction file, so a CONTENT-READS rules change that leaves the file shape alone leaves it at 2.
- **Q:** When does an analyzer id change (`docs-capabilities/N`, `overlap/N`)? **A:** `docs-capabilities` ids namespace candidate `contract` ids "so a new analyzer cannot reuse old IDs" (CONTENT-READS.md §Extractor), and capability ids derive from them (D46). Change it only when an emitted id would change meaning; dropping candidates, adding gaps or cleaning labels does not (precedent: CONTENT-READS version 2 kept the analyzer, D73). `overlap/N` labels the matching rules (D49) and keys nothing, so a matching-rule change bumps it with OVERLAP.md's version.
- **Q:** PR #45 (a): ids that normalize to nothing no longer name-match. Bump? **A:** Yes: OVERLAP.md version 2 and analyzer `overlap/2` (D21/D42, D49). It costs nothing: there is no CLI or stored output (OVERLAP.md). The inverted-index pruning (b) is output-identical and needs no bump.
- **Q:** PR #46 (a) README selection narrowed and (b) indented, `+` and numbered items now `invalid_contract_id` gaps. Bump? **A:** CONTENT-READS needs a version 3 section listing (a), (b) and the stop-after-denied rule with its gaps (D74). The analyzer stays `docs-capabilities/1`: every candidate still emitted keeps its id and meaning. The extraction file stays `schema_version: 2`: no new kind or field.
- **Q:** PR #46 (d): taxonomy index keeps only Implementation `provides` subjects and visible Repository `located_in` targets. Bump? **A:** No. The index has no versioned contract (D46, domain-only); the capability and implementation id derivation is unchanged. The registry validator already allows only `provides` Implementation→Capability and `located_in` →Repository (registry.rs relation endpoint kinds), so for validated envelopes only the visibility filter changes output, and it narrows output to what the caller can see (D43; QA "current-grant-filtered capability index").

## M7 closure and numbering (2026-12-04)
- **Q:** Do D79/D80 still defer #1026 residuals and #1027? **A:** No: D81 (owner "Yes, both") supersedes their sequencing; D1/D9/D6/D14 still apply. D81; Q29.
- **Q:** Which number is the "stop deferring" question, Q28? **A:** Q29. Main's Q28 is the #1473/PR #38 review question; docs/M7-ACCEPTANCE.md line 43 was stale and is corrected to Q29 in the same change. Q28, Q29.
- **Q:** What closes #1046? **A:** D31 (authorized merge, acceptance verified on main, merged-PR evidence on the card), D6 (independent reviewer plus exact-head CI; a changed head invalidates approval), the card acceptance tests (version mismatch, empty/missing, pagination, cross-scope leakage), D50/D59 (the parent never closes on a subset), and an acceptance ledger row per docs/MVP-V1-ACCEPTANCE.md (SHA, commands, reviewer identity/session). Who gives M7 acceptance is settled by D82 (next entry).
- **Q:** Who gives independent M7 acceptance, and do Codex bot receipts count? **A:** Yes: Codex bot receipts plus exact-head CI on main count, and the owner authorizes closing #1046-#1050 once that evidence is on each card. The two post-merge Codex findings on PR #58 (activity/lifecycle in project context, selection status on relationship claims) must be closed or tracked as gaps on #1046 first. D82; D6, D31.
- **Q:** May #1026's activity/link/dormancy derivation land as a pure app-layer service before the commit/release ingestion adapter? **A:** Yes, as a child card (D41, D81; D68 precedent): #1026 stays open until ingestion lands, which needs additive contract text first. Bot detection, 180-day default window, `unverified_name_match` vocabulary and surfacing deferral are defaults. D83.
- **Q:** What remains for #1657 (M7.1b agent-query), given agent_query.rs, contracts/v2/AGENT-QUERY.md, CLI agent-query and tests are already on main (PR #58, #81)? **A:** An acceptance-test gap audit and hardening, not a re-implementation, as one reviewed PR. Gaps on main 35d9817: pagination is exercised only for find_existing_capability; empty/missing only for get_project_context; the revocation-equals-never-existed loop omits get_portfolio_priorities; contract mismatch is tested only with describe. Add per-query (all eight plus describe) tests for those four criteria, keep unsupported-nothing-silent, and fix any code or contract-doc defect the tests expose. No new crate, dependency or schema change (card scope; D14). Done only per D82/D31/D6: Codex receipt on the exact head plus exact-head CI, owner-authorized close with merged-PR evidence. Card #1657 acceptance; D81, D82.
