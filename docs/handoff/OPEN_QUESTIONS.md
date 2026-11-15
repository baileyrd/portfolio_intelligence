# Open questions — portfolio_intelligence
Append here instead of stopping when a question isn't blocking.
Format: `- [ ] Q<n> (<date>, blocking? y/n): <question> — interim choice: <what you did>`
Resolved items are checked and point to the D#/QA entry that answers them.

## Drift found by the 2026-11-10 harvest (repo and git win over memory)
- [ ] Q1 (2026-11-10, n): docs/PROJECT-STATUS.md ends with #1024 "publication pending owner approval", but PR #14 merged 2026-11-10T11:13Z as `d8899b1` and card #1024 is Done (rev 19). docs/roadmap/PLAN.md and MILL-BOARD.md stop at #1019 "pending". — interim: trust git + Mill Board for current state; the next slice's status update should reconcile.
- [ ] Q2 (2026-11-10, n): Card #1014 body still says "PR #1 remains draft/unmerged" and "All cards remain Backlog". PR #1 merged 2026-11-09; M0/M1 are Done. — interim: ignore those lines; `card_trace 1014` is current.
- [ ] Q3 (2026-11-10, n): remind-me `mem_8c0b6deab7e04819ab6aa8b5c63c7717` / `mem_a143ca31b3d34c2ca60586cec2c2c7e8` (#1015 in V&V) and `mem_c3fa2e6313624cfbaed5754d3610591a` ("resolve active PR #1") are stale; remind-me held nothing on PRs #3–#14 before this harvest. — interim: harvest fact memory records state at `d8899b1`.

## Owner decisions
- [x] Q4 (2026-11-10, y) → D29: Card #1025 (M2.3) is Blocked: the Codex Cloud workspace is read-only and has no Cargo, so no implementer can start. Claude Code cloud sessions can build and test this repo (125 tests pass at `d8899b1`). Should Claude Code threads implement leaf cards under the same gates (D5, D6, D8), or should the Codex environment be fixed and D25 kept? — interim: nothing implemented; asked the owner.
- [ ] Q5 (2026-11-10, n): Every PR, review and comment is posted as `baileyrd` (author_association OWNER), so GitHub can't tell an agent reviewer from the owner. Is agent-attested "independent review" enough for D6, or must the owner (or a separate account, e.g. Dottius D28) submit the approval? — interim: keep the current practice.
- [ ] Q6 (2026-11-10, n): No license selected and public redistribution not approved (D26). — interim: stays private.
- [ ] Q7 (2026-11-10, n): Milestone target dates are unset (D24). — interim: undated.
- [ ] Q8 (2026-11-10, n): Is docs/KICKOFF.md the owner's own text? AGENTS.md calls it part of the approved foundation, but it carries no author marker and the harvest found no owner statement approving it. — interim: its rules are treated as [default] unless a D-row cites U1/U2.
- [x] Q9 → D45 (2026-11-12, y for the first D39 PR): D39 makes the first PR gh transport, but `gh` follows redirects and keeps its own token, while D22 and contracts/v1/GITHUB-METADATA.md forbid redirects and the #1424 prompt (docs/MVP-V1-DELIVERY-PLAN.md §A) says never persist tokens. Where does the token live, and how does the thin wrapper refuse redirects? Not decided by D39 (P1 card message `cmsg_01632CBKCXsWe6RyFWvE9dov5XY52L3fWRgvRp9Q1vPtrd` leaves it open). — interim: nothing decided; ask before the transport PR fixes a token store.
- [ ] Q10 (2026-11-15, n): PR #21 (B1/#1028, D46) merged by baileyrd on his typed "Merge #21" (remind-me `mem_a7d9f71559bd4b0f8a66fab157e0e130`) with no submitted independent review, CI green at c6b0a8e. D6/D31 want independent review; same underlying question as Q5. B2 builds on B1's `taxonomy.rs`, which is domain-only and reversible. — interim: treat B1 as merged by owner authority; keep #1028 open; ask the B2 reviewer to also read taxonomy.rs.
