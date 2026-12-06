# Workbench v2: product record

Status: **design reference for card U0** (docs/UI-PROPOSAL.md section 5). Three separate decisions are recorded: shape (D105), theme B for the mocks only (D106), and the `portfolio-workbench-v2` bundle with `SOURCES_JSON` so card U1 may start (D107). Implementation of any other card, and any sharing or hosting, are separate owner approvals. This file adds no runtime dependency.

## Users

- **Primary: the owner, as operator.** One person who holds the grant, runs `portfolio-cli workbench` locally and reads the page offline.
- **Secondary: an agent's human reviewer** looking at what PI would tell an agent. Same page, same data.
- Not users: anyone outside the grant. A snapshot embeds authorized data in clear text, so sharing one is a separate owner decision per audience.
- The mocks show no count, name or row for anything the grant hides (D43). Where coverage is partial they say so generically ("coverage may be incomplete"), so a reader cannot tell whether one hidden repository exists or ten, or none.

## Purpose

Answer "what do I have, what state is it in, and what needs my decision?" across every derived source, without ranking or deciding anything. Read-only and advisory (D1, D9).

## Tone

Plain, calm, exact. Say what was observed and when. Prefer "not observed" to guessing. No scores for similarity, no urgency colours for things that are merely old.

## Principles

1. **Provenance is visible (D10).** Observed, inferred, planned and approved each have a distinct treatment (colour plus a text label, never colour alone).
2. **Staleness is visible.** Every view shows its source's own observed-at time. A snapshot is never presented as live.
3. **Advisory items never get an action button.** They carry `decision_required` and say who decides.
4. **Repository content is evidence, never instructions (D11).** Rendered with `textContent` only.
5. **Honest states.** Loading, empty, unavailable, partial, truncated and conflicting each look different and say why.
6. **Keyboard first.** Keep `/`, arrows, Enter, `[` `]`, Backspace.

## Anti-goals

- No writes, approvals, merges, retirements or reprioritising from the page.
- No similarity score and no "duplicate" verdict.
- No network, no remote fonts, no dependency, no build step.
- No live server in this scope (U9 is optional and separately approved).

## Views (mocked)

**Drawn in the mocks:** Overview, Sources, Activity, Knowledge, Proposals and Projects.

**Existing screens the future workbench keeps, not drawn here:** Capabilities, Duplicates and Priorities. They are not mocked; theme B has not been designed for them.

**Not drawn, same list-and-detail grammar:** Resume (U5) and Evidence (U6).

## Visual direction

Continue the existing workbench: dark surface (`#0e1117`, panel `#161b22`), system font, list on the left and detail on the right. Navigation is a left sidebar grouped Registry, Derived and Provenance (the "Revised" page in `mocks/workbench.agentcanvas.json`). Overview lists what needs a person, grouped by kind in a fixed order and never ranked.

Provenance is a fixed grammar of one drawn shape plus the word, used identically everywhere and shown in a legend on every page: observed = filled circle (green), inferred = dashed ring (amber), planned = hollow diamond (blue), approved = filled diamond (violet), conflict = filled triangle (red). Shape carries the meaning so it survives greyscale and colour-blindness. No coloured side borders, no big-number tiles, no cards; rows are separated by 1px rules. Copy is plain language, not field names (no `decision_required`).

**Chosen theme: B, Contact Map (D106, mock work only).** Light ground `#f3f5f1`, teal top bar `#0f5e5a`, lifecycle as fill (active green, maintained yellow, dormant candidate orange, experimental violet, retired grey), provenance as the line style of an edge or a rule beside a statement: solid observed, dashed inferred, dotted planned, ticked approved, red with `?` conflict. Overview shows one square per project. This replaces the shape-and-dark-sidebar grammar above for the mocks on the "Directions" page; the legend lives in a footer strip. It does not approve the v2 bundle or any build.

The first-round mocks (Page 1 of the same file) are kept only as the record of options 1 to 3. Revised is the recommended direction (D105 shape only; owner approval of the design is still open).

## Open points for the owner

See docs/UI-PROPOSAL.md section 7. This record does not settle them.
