# RemindMe retrieval (M4.2, #1034)

Narrow, read-only retrieval of memories as cited evidence. The RemindMe service stays authoritative; no private table is read or copied, and nothing is written back.

- **Port** `portfolio_app::memory_retrieval::MemoryPort`: `capabilities`, `search` (offset pages), `original_sha256`. Negotiation uses the existing `source` contract (major 1, `list_references` + `cursor_pagination` + `revision_identifiers`); no contract file changed.
- **Adapter** `portfolio_adapters::remind_me::parse_search` maps the `remind_me_search` JSON envelope (fields observed on 2026-11-30). A transport is not built: only parsing and the fake-service contract tests.
- **Retrieval** `retrieve(port, scope, query, as_of, include_dormant, budget)` pages within `Budget`, never asks for sensitive or raw content, and reports `Truncated`, `ServiceTrimmed` and `PageFailed` gaps. A failing first page or negotiation is an error, never an empty result.
- **States**: active, expired (`valid_until` before `as_of`), dormant (only if requested), superseded, conflicting (two active records with the same subject and predicate but different objects), unknown (unrecognized service status, never active). Order: active, conflicting, expired, others.
- **Redaction**: sensitive memories carry no content; other content has secret-looking tokens (known prefixes, key blocks) replaced before it leaves retrieval.
- **Citation** keeps scope, memory id, service revision (`updated_at`), writer authority (human/model/hook/importer), state, and the original source check: `no_source`, `found{sha256}`, `missing`, `unavailable`. A citation is provenance, not a claim that the text is true (D10, D11).
