# Portfolio Intelligence — spec index
Harvested: 2026-11-10 @ d8899b1 · remind-me project `portfolio_intelligence` (aliases: Portfolio Intelligence, portfolio-intelligence) · expert `portfolio-intelligence-expert`
Tags: [stated] [default] [open]. Pointers only: the expert opens the listed docs at call time.
Design chat: unknown (ChatGPT, 2026-11-09). Closest record: remind-me captures `cap_31af6b49cd574dd496f66809053b389a` (architecture), `cap_ac524ad1791947818bae01b71c30a931` (roadmap execution prompt, verbatim).

## Intent
Stop re-building things already built across ~300 repos. Inventory projects and capabilities, find overlap, preserve continuity of dormant work, and recommend reuse/next action. Read-only and advisory: other systems keep their authority (DECISIONS D1).

## Index
| Subsystem | Docs | Code | Status |
|---|---|---|---|
| Authority, rules, workflow | AGENTS.md, CHATGPT_WORKFLOW.md, docs/KICKOFF.md | — | stable |
| Architecture | docs/architecture/SPECIFICATION.md | — | stable |
| Reuse assessment (M0.1) | docs/discovery/ASSESSMENT.md | — | done |
| Source-read contracts (M0.2) | contracts/v1/SOURCE-READS.md | crates/portfolio-domain/src/source.rs | done |
| Identity/evidence semantics (M0.3) | contracts/v1/IDENTITY-EVIDENCE.md, identity-evidence.schema.json | — | done |
| v1 snapshot store + CLI demo (M1.1–1.3) | contracts/v1/README.md, docs/DEMO.md | portfolio-adapters/src/registry.rs, portfolio-cli | done |
| v2 registry model (M1.4) | contracts/v2/README.md | portfolio-domain/src/registry.rs, portfolio-app/src/registry*.rs | done |
| Relational projections + migrations (M1.5) | contracts/v2/PERSISTENCE.md | portfolio-adapters/src/migrations, registry.rs | done |
| Registry queries (M1.6) | contracts/v2/QUERIES.md | portfolio-app/src/registry_query.rs | done |
| M0/M1 acceptance | docs/discovery/M0-ACCEPTANCE.md, M1-ACCEPTANCE.md | — | done |
| GitHub metadata discovery (M2.1) | contracts/v1/GITHUB-METADATA.md | portfolio-adapters/src/github.rs, portfolio-app/src/github.rs | done |
| Incremental sync (M2.2) | contracts/v1/GITHUB-SYNC.md | portfolio-adapters/src/github/incremental.rs, sync.rs | done |
| API limits / access loss (M2.3, card #1025) | card #1025 prompt | — | **blocked** (Q4) |
| M2.4–M7 | docs/roadmap/PLAN.md, Mill Board #1014 tree | — | planned |
| Status / traceability | docs/PROJECT-STATUS.md, docs/VALIDATION.md, docs/roadmap/MILL-BOARD.md | — | **stale after #1023** (Q1) |

Owner: baileyrd (sole merged-PR author; agents act through this account, Q5). Activity: 14 PRs merged 2026-11-09 → 2026-11-10.

## Current state (verify live before relying on it)
- main `d8899b1` = PR #14 merge. 125 Rust tests pass on Rust 1.93.0 (rerun 2026-11-10 by this harvest).
- Mill Board `portfolio_intelligence`, root #1014: M0 #996 and M1 #997 Done; M2 #998 2/5 (#1023, #1024 Done; #1025 Blocked; #1026, #1027 Backlog); M3–M7 (#999–#1003) Backlog, 23 leaf cards, each with a prompt.
- Live state lives in git, GitHub and Mill Board (`card_trace 1014`). Repo status docs lag them.

## Shape
```
portfolio-cli  ──► portfolio-adapters ──► portfolio-app ──► portfolio-domain
(composition)      (SQLite, fixtures,     (ports, queries,   (types, validation;
                    GitHub transport)      acceptance)        no I/O)
```
