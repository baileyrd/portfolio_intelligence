# Read-only source contracts

Mill Board #1016 defines the local boundary between Portfolio Intelligence and its source adapters. The Rust types in `portfolio_domain::source` and `portfolio_app::SourceReadPort` specify the interface. Each source has its own major version, starting at 1. The same number on two sources implies no compatibility. These contracts are separate from the [v1 snapshot format](README.md) and from any protocol published by a source.

## Source boundaries

| Source kind | Authority and v1 reference scope | Supported evidence and limits |
| --- | --- | --- |
| `github` | GitHub repository identity, source and revision history. Start with repository metadata references within an explicit repository scope. | Authorized GitHub API access is available for the evaluation repositories. The metadata adapter is M2 work. Repository discovery never executes discovered code. |
| `mill_board` | Mill Board cards, milestones, dependencies and progress within an explicit project scope. | The connected board exposes scoped list and trace reads. A Portfolio Intelligence adapter is future work. Card writes, assignments and private backend access are outside this port. |
| `converge` | Converge change and execution observations under an authorized collection. | The baseline CLI and design material supply pinned evidence. Treat live graph and coordination queries as unsupported until a published read interface is verified. |
| `ledger` | Ledger evidence and event references within an approved evidence scope. | The local CLI and implementation were inspected. Authenticated service retrieval is unsupported until a published contract is available. Private tables are outside this boundary. |
| `remind_me` | RemindMe memory references within a configured retrieval scope. | The connected search operation was verified. The adapter must map only supported retrieval operations and preserve access limits. Memory writes and private tables are outside this port. |
| `conversation_export` | The authorized export or upload as evidence of the conversations it contains. | Use a specifically granted artifact or collection. Coverage outside the supplied artifact, automatic ChatGPT Project migration and live history crawling are unsupported. |

See the [revision-pinned assessment](../../docs/discovery/ASSESSMENT.md) for verified source locators and limits. Portfolio Intelligence owns interpretation and recommendations. Source identity, evidence and execution authority stay with the source.

## Negotiation and paging

1. The composition root configures a source and an authorized collection. `SourceScope` combines that source kind with an opaque local scope ID. The ID identifies configuration, carries no credentials and grants no access by itself. An adapter verifies the caller's effective grant before returning capabilities or a page, including cached results.
2. Call `capabilities` for that exact scope. An adapter advertises one entry per supported positive major with the capabilities actually available in that scope. Negotiate the highest offered major that the caller accepts and that provides every required capability. Use `list_references` for enumeration, `cursor_pagination` when the caller needs continuation, and `revision_identifiers` when pinned revisions are required. Missing common versions and missing required capabilities are distinct errors.
3. Pass the negotiated source/scope/major, a positive page limit and an optional opaque cursor to `read_page`. Start with no cursor. The adapter rechecks the grant and contract, caps page size to its supported limit, and binds each cursor to the original grant, scope, version and query. An invalid or expired cursor fails explicitly. If a grant has changed, reject the previous continuation. An adapter unable to enumerate the full scope in one page without continuation reports missing coverage.
4. The response echoes the actual contract and returns opaque references. A record ID is interpreted within its source and scope. A revision, when supplied, identifies the exact source revision. An absent revision stays unknown. Optional locators must remain within the effective grant and omit credentials. A cursor continues the same enumeration and is never interpreted as a record ID.

## Freshness, missingness and failures

`retrieved_at` records when the adapter obtained the returned page. `observed_at` records the evidence time used for the freshness assessment. Report both as RFC 3339 timestamps. For a page with mixed observations, use the oldest known evidence time and mark the page stale if any item is stale. Use unknown freshness when evidence time or the relevant freshness policy is unknown and no item is known stale. A successful fetch alone provides no freshness guarantee.

A successful page carries a list of known coverage gaps as `missing`. An empty list means the adapter found no known omission for that page. A missing continuation means the adapter has no further page to offer under the effective grant. Neither field gives permission to infer absence outside that grant. Records returned from an authorized subset may coexist with a coverage gap. Access denial for the whole request is an error and carries no records. Treat unavailable, unauthorized and unsupported reads as distinct from an empty successful result.

The [fixture](examples/source-reads.json) includes stale data with its original observation time, partial coverage, and distinct unavailable, unauthorized and version mismatch outcomes. The contract tests check those distinctions and scope-bound negotiation. These examples exercise local types. No live connector, credential enforcement implementation, raw payload contract, or public API is introduced in this slice.
