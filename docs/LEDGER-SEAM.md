# Ledger seam (M4.3, #1035)

Ledger stays the authority for evidence. At the pinned assessment (docs/discovery/ASSESSMENT.md, Ledger `78ac10d`) it exposes a local CLI and store only; authenticated service retrieval and exact/temporal recall are roadmap work. The Ledger repository is outside this session's access scope, so interfaces were not re-inspected beyond that pin; re-inspect before writing a live adapter.

## What exists

- `portfolio_app::ledger::LedgerPort` and `DisabledLedger`: negotiation goes through the existing source contract. `ledger_status` returns `disabled` (with the stated prerequisite), `unavailable`, `denied` (grant or scope refused, never an outage), `version_mismatch{offered}` or `available{major}`. Disabled is never reported as integrated.
- `portfolio_adapters::ledger_export::parse_export`: reads an operator-supplied evidence export into `EvidenceSet`, preserving Ledger's ids, `occurred_at` vs `recorded_at`, payload digest and access scope exactly; unknown stays `None`. The export shape is local to this project (fixture/export path), not a Ledger contract.
- `portfolio_adapters::evidence_store::EvidenceSqliteStore` (D100/D101, #1697): append-only local store for validated exports, per [LEDGER-EVIDENCE.md](../contracts/v1/LEDGER-EVIDENCE.md). The seam stays `disabled`; the store does not make live integration complete.
- Never read: private Ledger tables or its store files.

## Prerequisite for live integration

A published, supported read-only Ledger evidence contract. Until then live integration is not complete and must not be reported as such.
