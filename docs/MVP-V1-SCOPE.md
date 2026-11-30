# Portfolio Intelligence MVP v1 scope

Status: proposed for review, not implementation authorization or release acceptance.
Evidence cutoff: November 10, 2026. Baseline main: `d8899b1eb04b218d9c178348d7d6fce164f76a75`.
Work registry: Mill Board project `portfolio_intelligence`, root #1014; gate #1425.

## Useful first release

An owner can configure an explicitly authorized GitHub scope, discover permitted repository metadata, synchronize it into local SQLite, restart safely, extract a small capability inventory from selected revision-pinned evidence, and inspect repositories, capabilities and advisory overlap through a local read-only CLI. Findings show what to inspect next, source links, evidence versus inference, freshness, unavailable evidence and uncertainty. No external project data changes.

A complete release is one connected workflow, not the union of separately passing metadata, registry and curated-demo tests. The current offline four-repository demo is useful and independently accepted for M1, but is not this MVP.

| Included | Minimum boundary |
| --- | --- |
| Authorized discovery | Existing owner AND stable repository-ID allowlists; organization/public-user enumeration and explicit private-user routes. No implicit whole-account grant. Pagination, rename/transfer and denied access remain explicit. |
| Local persistence | Reuse accepted sync store and registry store; no new competing registry. Committed-page recovery, content deduplication, current-access checks and non-destructive failure. |
| Incremental freshness | Distinguish original retrieval, last check, incomplete endpoint and stale historical evidence. A 304 is not new content; sync history is not current inventory. |
| Capability inventory | Deterministic extraction from selected authorized README/interface/test/manifest evidence at exact commit/path/hash. Bounded cohort: at least four repositories; proposed defaults at most 10 selected text files/repository and 256 KiB/file, with explicit truncation/unsupported states. Review limits before implementation. Metadata-only or denied repositories remain inspectable with missing capability evidence. |
| Overlap | Evidence-backed candidates, counterevidence and missing comparisons. Name/dependency similarity alone cannot establish functional equivalence. Planned capability remains planned; no automatic canonical decision. |
| Exploration | Repository, capability, evidence, sync status and overlap queries compose existing app services, applying access before retrieval/derivation. Machine-readable versioned JSON plus usable help/examples. No GUI, MCP or hosted API required. |
| Reviewable action | Each candidate suggests a concrete comparison/reuse investigation, cites both sources and states uncertainty. It cannot assign work or consolidate repositories. |

The existing operator-supplied v2 local policy is not live GitHub authorization. Runtime composition must define a trusted current-grant boundary, credential rotation/revocation and fail-closed behavior on cached/derived queries. Source metadata hashes must never be presented as Git revisions. Repository content retrieval needs a separately reviewed, revision-bound read contract; the metadata port alone does not provide it.

## Architecture and reuse

Retain the local Rust process, ports/adapters, SQLite, versioned contracts and dependency direction in AGENTS.md. Reuse `GitHubAdapter`, `SyncSqliteStore`, `RegistrySqliteStore`, v2 evidence/model/query types and accepted migrations. Preserve v1 demo bytes and compatibility. A sync-to-registry publication adapter needs deterministic stable identities, explicit mappings and transactional recovery; do not silently reinterpret the v1 migration crosswalk as a general live-sync mechanism.

Inspect existing Rusty Mill HTTP/SQLite/Cargo seams from [ASSESSMENT](discovery/ASSESSMENT.md) and [metadata contract](../contracts/v1/GITHUB-METADATA.md) before new dependencies. Document exact inspected revisions and why a wrapper is adopted or insufficient. Do not build a generic search/graph engine or execute discovered repositories, Cargo builds or build scripts.

## Decisions required at planning review

Recommended: accept a documentation/interface-evidence inventory first, with Cargo parsing supported only where necessary for the chosen cohort. Preserve full Cargo and dependency-impact work as later deliverables. Alternatives: keep all existing M3 prerequisites (more complete coverage, longer path), or permit curated imports only (fast offline demonstration, fails the requested discovered-portfolio release).

Recommended: permit the bounded #1031/#1038 MVP subsets without requiring full #1029/#1030/#1032/#1037 first. Today #1031 depends on #1029, #1038 on #1032 and #1037. These are real Board constraints, not automatically waived by this document. Approve and record revised slice/dependency boundaries before dispatch; do not mark a broader card Done when only its MVP subset passes. Full original outcomes stay in the roadmap or explicitly tracked residual work.

Recommended: local operator authorization with least-privilege GitHub credentials, refreshed current grants and no multi-user service. Review the concrete revocation model before runtime work; an immutable permissive grant is insufficient. These are proposed decisions, not silent architecture changes.

## Deferred, preserved roadmap

| Deferred capability | Existing cards |
| --- | --- |
| Rich activity/link inference and 300-repository scale acceptance | #1026, #1027 (four-repository recovery is mandatory now) |
| Comprehensive Cargo features/targets/workspaces and impact graph | #1029, #1030; full #1032 milestone acceptance |
| Full ChatGPT export/history, RemindMe, Ledger and advanced continuity | #1033–#1037; no assumption of comprehensive ChatGPT access |
| Deep behavioral equivalence and automated consolidation recommendations | #1039–#1041; advisory candidate subset of #1038 is required now |
| Portfolio scoring, weights, priorities and scenarios | #1042–#1045 |
| Full agent API, MCP, graphical workbench, planning integration | remainder #1046, #1047–#1050 |

> 2026-11-30 update (DECISIONS.md D82): the owner lifted these deferrals; #1026-#1027, the M3 pieces M4 needs, and #1033-#1037 are now buildable, one PR per card, in order. The table above is preserved as the roadmap record. D1/D9/D6 limits below are unchanged.

M0/M1 remain accepted. MVP gate completion does not close M2–M7, remove their children or authorize consolidation, retirement, deletion, scheduling or changes to external authoritative data. See [acceptance](MVP-V1-ACCEPTANCE.md), [gaps](MVP-V1-GAP-ANALYSIS.md) and [delivery](MVP-V1-DELIVERY-PLAN.md).
