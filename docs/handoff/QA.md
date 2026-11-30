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

## M5 / #1038-#1041 status and #1046 children (2026-11-30)
- **Q:** Which of #1038-#1041 can start, and does an approved decision let #1038's residuals start? **A:** #1038 subset (child #1472, PRs #24/#45/#47) is merged; no recorded decision lets the parent's residuals start: D41/D48 allow only the subset child and reject waiving #1032/#1037, which are Ready (not Done). #1039-#1041 are deferred past the MVP in docs/MVP-V1-SCOPE.md §Deferred and chain on #1038 (deps #1038 -> #1039 -> #1040 -> #1041), so they are blocked. Starting the residuals needs an owner decision. D41, D48, D49, D75; Board #1038 rev 11, #1039-#1041.
- **Q:** Is anything left on #1475/#1476/#1478/#1479? **A:** Code is merged; D59 grants owner acceptance of them. What remains is Board housekeeping (cards still show Ready; move to Done with the merged-PR evidence per D31). The #1046 parent stays open (D50); Q10/Q11 stay open for B1/B2/C. D59, D31, D50; Board #1478 comment 2026-11-16.

## Deferrals lifted (2026-11-30)
- **Q:** Does the owner's "stop deferring everything" start #1038's residuals, #1039-#1041, and the #1026 residuals? **A:** D80 (stated, relayed): #1038 beyond the subset, then #1039, #1040, #1041, one PR per card, #1032/#1037 dependencies waived, #1425 treated as passed (Q26 ticked), #1475/#1476/#1478/#1479 to Done on D59. D79 is not reversed: its condition (gate #1425 passed) is now met, but #1026 was not named, so starting it needs the coordinator's call. The #1038 residual shape is D81 (`overlap/3`, [default]). This supersedes the earlier M5 status answer above, which predates D80.
