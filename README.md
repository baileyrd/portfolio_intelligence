# Portfolio Intelligence

Local-first, evidence-backed project and capability discovery. Rusty Mill owns reusable implementations; Mill Board owns execution cards; Converge owns change coordination; Ledger and RemindMe retain their evidence and memory authority.

This first slice is a **curated, revision-pinned discovery demonstration**, not an autonomous analyzer or live GitHub synchronization service. It registers four known repositories, five capability observations and one potential reuse relationship. An overlap is advisory and never a verified duplicate or canonical decision.

## Run

Rust 1.93.0, Cargo, and a C compiler (for bundled SQLite) are required. No token or network is needed after dependency installation.

```sh
cargo run --locked -p portfolio-cli -- ingest fixtures/portfolio-v1.json /tmp/portfolio.sqlite
cargo run --locked -p portfolio-cli -- ingest fixtures/portfolio-v1.json /tmp/portfolio.sqlite
cargo run --locked -p portfolio-cli -- report /tmp/portfolio.sqlite
cargo run --locked -p portfolio-cli -- context /tmp/portfolio.sqlite converge
```

The first import reports `inserted: true`; the second reports `false`. Report/context open the database read-only. Reports include exact source URLs, retrieval times, source digests, excerpts, confidence rationale, tradeoffs and possible functionality loss. All four lifecycle states remain unknown. `pushed_at` is not last meaningful development activity.

## Capabilities

- `registry`: Local registry of repositories, capabilities and evidence-backed relationships
- `github-discovery`: Read-only GitHub repository metadata sync with checkpoints and conditional refresh
- `overlap-candidates`: Advisory overlap candidates between documented capabilities
- `capability-query`: Read-only capability queries filtered by the current grant
- `agent-query`: The eight agent queries (`portfolio-agent-query-v1`, [contract](contracts/v2/AGENT-QUERY.md)): read-only, grant-filtered, paged, candidates and gaps only
- `mcp-serve`: The same eight queries as read-only MCP tools over stdio ([contract](contracts/v2/MCP.md))
- `workbench`: Writes a self-contained local HTML workbench over the agent queries ([contract](contracts/v2/WORKBENCH.md))
- `plan-preview`: Preview-only mapping of one selected recommendation to an existing or proposed board card ([contract](contracts/v2/PLANNING-PREVIEW.md))

## Validate

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
git diff --check
```

Start with [agent rules](AGENTS.md), [workflow](CHATGPT_WORKFLOW.md), [status](docs/PROJECT-STATUS.md), [assessment](docs/discovery/ASSESSMENT.md), [architecture](docs/architecture/SPECIFICATION.md), [roadmap](docs/roadmap/PLAN.md), [Mill Board mapping](docs/roadmap/MILL-BOARD.md), [v1 contracts](contracts/v1/README.md), and [demo](docs/DEMO.md).

Private-source fixtures are authorized for this private repository. Keep this repository and generated reports within the same access boundary; public redistribution has not been approved. No license has been selected for the new platform; embedded source artifacts retain upstream terms.
