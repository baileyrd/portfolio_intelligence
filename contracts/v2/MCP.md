# MCP stdio server (#1047)

`portfolio-cli mcp-serve DATABASE REGISTRY_ID POLICY_JSON [KNOWLEDGE EFFECTIVE STALE_BEFORE]`

Newline-delimited JSON-RPC 2.0 on stdin/stdout, protocol revision `2024-11-05`. Methods: `initialize`,
`ping`, `tools/list`, `tools/call`; notifications get no reply. Eight read-only tools, one per
`portfolio-agent-query-v2` query ([AGENT-QUERY.md](AGENT-QUERY.md)); results are `structuredContent`
plus a text copy. Bad arguments are tool errors (`isError:true`); unknown tools and methods are JSON-RPC
errors; a bad line gets one parse error and the session continues. There is no write tool, no resource
or prompt surface, no HTTP and no network.

Every call reopens the registry read-only and rereads the policy file, so a revoked grant applies on the
next call. Time defaults come from the arguments (now, now, and the epoch when omitted) and a call may
override them. Reads are bounded and synchronous: `notifications/cancelled` cannot reach a running call
and is accepted and ignored, which the protocol allows.

Reuse decision (D14): `rusty_mcp_server` is not in this repository, its lockfile or any pinned source, so
its footprint was not evaluated. The adapter is about 80 lines on `serde_json`, already a dependency.
Swapping in a shared server later means replacing `portfolio_adapters::mcp` only; the tool definitions
and call mapping live in `portfolio_app::agent_query`.

A second, separate server, `impact-serve`, offers three read-only impact tools (`impact`, `callers`, `change_impact`) over operator-built graph files; see [IMPACT-TOOLS](../v1/IMPACT-TOOLS.md). It is not part of the tool list above.
