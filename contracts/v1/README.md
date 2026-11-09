# Local JSON contracts v1

The executable Rust serde types in portfolio-domain and fixtures/portfolio-v1.json define the initial local interchange contract. Top-level schema_version must be 1. Unknown fields and unknown enum variants are rejected; incompatible additions require a new version or an explicit compatibility migration. This is not a published Ledger, RemindMe or Converge contract.

Portfolio fields: captured_at, projects, repositories, project_repositories, evidence, observations, relationships. IDs are nonempty and unique within an entity kind. Project/repository links are many-to-many. Evidence pins the matching repository revision (40-hex Git commit), URL/path, retrieval time and raw artifact SHA-256. Observation excerpts must exist in artifact-derived content, and project/source-repository association must exist. Relationships require existing project IDs and evidence IDs.

Classification is observed or inferred, not owner approval. Observation status observed or planned describes source evidence, not runtime verification. Lifecycle supports unknown/active/dormant/blocked/completed/superseded but ingestion does not infer state from activity.

Commands:
- ingest FIXTURE DATABASE: local write only, JSON {schema_version, inserted, repositories}; all validation precedes snapshot commit.
- report DATABASE: read-only JSON with capture time, curated-source label, projects, repositories, observations, relationships, evidence locators and recommendations.
- context DATABASE PROJECT_ID: read-only JSON {schema_version,captured_at,context}; context contains source-backed project, linked repositories/capabilities/relationships and explicit missingness.

Invalid input/database/version/project exits nonzero, writes diagnostic to stderr and emits no success JSON. Empty database queries fail. Errors are local CLI diagnostics, not a stable network error-code contract.

Future API/MCP must add permission scopes, request/version negotiation, freshness, pagination/cursors and structured error codes before exposure. No canonical decisions or external mutation surface is defined.

The [read-only source contracts](SOURCE-READS.md) define the local discovery ports and their independently negotiated versions. They do not change the snapshot format.

The [identity/evidence design draft](IDENTITY-EVIDENCE.md), [illustrative schema](identity-evidence.schema.json) and [synthetic examples](examples/identity-evidence.json) specify M0.3 semantics for an M1 follow-on. Their `portfolio-semantics-draft-1` family is independent of this executable snapshot contract. They add no runtime fields, canonical decisions or migration. Do not pass them to the v1 CLI.
