# M7 operator and resume guide

All surfaces are read-only and local. They read one published registry database and one approved
policy file (a reviewed list of readable source references; a `*.draft.json` is refused, D77).

| Need | Command |
|---|---|
| Ask one query | `portfolio-cli agent-query DB REG REQUEST_JSON POLICY_JSON` ([AGENT-QUERY](../contracts/v2/AGENT-QUERY.md)) |
| Serve agents (MCP, stdio) | `portfolio-cli mcp-serve DB REG POLICY_JSON [KNOWLEDGE EFFECTIVE STALE_BEFORE]` ([MCP](../contracts/v2/MCP.md)) |
| Explore as an owner | `portfolio-cli workbench DB REG POLICY_JSON OUT.html [K E S [SOURCES_JSON]]`, then open the file ([WORKBENCH](../contracts/v2/WORKBENCH.md)) |
| Preview a board card | `portfolio-cli plan-preview DB REG POLICY_JSON SELECTION_JSON BOARD_JSON` ([PLANNING-PREVIEW](../contracts/v2/PLANNING-PREVIEW.md)) |

Exit codes: 0 complete, 2 valid but partial (whole-registry gap, e.g. incomplete sync), 1 error.

**Access.** Every call rereads the policy and rechecks the grant. To revoke, edit the policy file: the
next `agent-query`, MCP call or `plan-preview` shows nothing from that source. A workbench page is a
snapshot: regenerate it after any change and delete the old file, because it holds the data it was built with.

**Backup and restore.** Close writers (no `publish` running), copy the registry SQLite file, and keep
the policy file with it. Restore by copying the file back. A truncated or corrupt file gives exit 1 and
no output, never a partial answer; restore, then repeat the query. Re-publishing the same input is a
no-op (see PROJECT-STATUS M5.1).

**Resume after a crash.** Queries hold no state. A crashed `mcp-serve` is restarted by the client; a
crashed `publish` is recovered by rerunning it (journal replay, M5.1b/e). Nothing in M7 writes.

**Cancellation.** Reads are bounded and synchronous, so there is nothing in flight to cancel: closing
the MCP session's stdin ends it cleanly, and `notifications/cancelled` is accepted and ignored.

**Supported sources and limits.** Evidence comes from published registry content (GitHub sync records and
extracted documentation). Similarity and duplicates are label or contract-id candidates, never verified.
Priorities appear only when objective claims exist; none are produced by discovery today. Planning preview
reads an exported card file, not the live board. No query writes, classifies, consolidates or assigns.
