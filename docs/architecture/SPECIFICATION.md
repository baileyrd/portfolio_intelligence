# Architecture specification v1

## Approved foundation and scope

Owner approved standalone Portfolio Intelligence and the four-repository first slice on November 9, 2026. The subsequently supplied repository is https://github.com/baileyrd/portfolio_intelligence (private). Preserve the kickoff in ../KICKOFF.md. This specification distinguishes foundation approval from later canonical portfolio decisions.

One local Rust process, ports and adapters, deterministic queries, embedded SQLite and versioned JSON. No distributed infrastructure, hosted services or graph database. External systems remain authoritative: GitHub source history; Rusty Mill implementations; Mill Board tasks/priorities; Converge technical coordination; Ledger evidence; RemindMe memory; ChatGPT Projects human conversation organization.

## Domain and dependency direction

portfolio-domain defines Portfolio, Project, Repository, ProjectRepository, Evidence, Observation, Relationship, Recommendation and Context. ProjectRepository is many-to-many. Projects may have no repository links; v1 evidence itself still requires a repository. General non-repository evidence is specified for the M1 follow-on below, not implemented by the snapshot reader. Capability observations name an independent functional label and distinguish observed documentation/code from planned work. Labels are curated inferred classifications, not proof of equivalent behavior. Lifecycle is independent of maturity/activity; current fixture lifecycle is unknown.

portfolio-app owns read-only overlap/context queries and the PortfolioStore and SourceReadPort interfaces. portfolio-adapters implements validated local fixture ingestion and SQLite persistence. portfolio-cli is the composition root. Domain does not depend on adapters, database, transport or AI models.

The initial generic Relationship joins project IDs; parent/child and other project edge kinds can be represented, but general typed implementation/decision/milestone nodes, maturity, ownership and strategic objective fields remain planned. Canonical owner decisions are intentionally not writable through discovery. Do not claim the full kickoff domain is implemented.

## M0.3 identity and evidence design

The [identity/evidence design contract](../../contracts/v1/IDENTITY-EVIDENCE.md) specifies stable registry IDs for initiatives, projects, repositories, components, implementations, capabilities and strategic objectives. It defines many-to-many mappings, typed containment, independent lifecycle/maturity/activity/ownership assertions, observed and inferred claims, explicit approval, conflicts, supersession and separate effective/knowledge times. The closed [illustrative schema](../../contracts/v1/identity-evidence.schema.json) and [synthetic cases](../../contracts/v1/examples/identity-evidence.json) cover repositoryless research, shared repositories, conflicting claims and scoped canonical decisions. Their draft family is separate from runtime snapshot and source versions.

This is a specification for M1 implementation and independent acceptance, not a new executable registry or an owner classification decision. The examples cannot confer real authority. Existing v1 snapshots, source ports and raw artifacts remain unchanged. Adoption needs a new reviewed snapshot contract and transactional migration with a persisted identity crosswalk, immutable v1 inputs, explicit missingness and compatibility/rollback tests. No new dependency is introduced: the accepted [reuse assessment](../discovery/ASSESSMENT.md) remains the bounded ecosystem evidence; this design neither embeds Ledger nor builds a competing execution graph.

## Persistence and recovery

SQLite user_version=1 creates an append-only snapshots table in a migration transaction. Each validated serialized portfolio has a unique SHA-256 digest; duplicate imports are no-ops. The highest inserted snapshot is the current local view; replaying an earlier identical snapshot does not replace it. Transactions preserve the previous snapshot if import fails or a transaction drops before commit. Loading verifies stored bytes/digest and domain references. Query commands open existing databases read-only. Future schema versions are rejected before persistent WAL setup; a rejected closed DELETE-mode database retains its bytes, schema version and journal mode. Standard bundled SQLite uses the supported `rusqlite` 0.41 / `libsqlite3-sys` 0.39 dependency family; [#1004 validation](../VALIDATION.md#m11--mill-board-1004-registry-verification) records the advisory, resolved versions and recovery tests.

Full-snapshot JSON persistence is the smallest vertical slice. Relational entity/edge projections, per-source checkpoints, delta ingestion, retention and scale benchmarks are M1/M2 follow-ons, not implemented incremental synchronization. Local snapshot hashes detect accidental corruption; they do not authenticate a malicious database editor. SQLite/WAL does not claim cross-system atomicity.

## Evidence and inference

Each source records repository identity, exact commit, path, URL, retrieval time, artifact path, SHA-256 and extracted content. Fixture ingestion checks artifact path containment, raw bytes/hash and extracted text (including DOCX). Observations require a matching excerpt, analyzer identity, linked project/repository and existing evidence. Observed means the source contains the quoted code/documentation, not that its behavior or performance was tested here.

Recommendations are derived afresh. A shared capability label across projects creates a candidate only, with moderate qualitative confidence and explicit contract-comparison limitations. No probabilistic calibration or verified duplicate is claimed. Raw evidence and authored observations remain separate. Changed/conflicting observations can remain in distinct snapshots; automated conflict reconciliation is not implemented.

## Security and integration boundaries

Initial runtime is local and has no external mutation commands. Report output inherits all source sensitivity; this prototype has no multi-user authorization or row-level access filtering. Do not expose it as a network service. Keep private evidence within the private repository/owner machine. Never execute repository build scripts during discovery. Never store tokens in artifacts or logs.

The [local source read contract](../../contracts/v1/SOURCE-READS.md) defines scoped references, source-specific version and capability negotiation, pagination, freshness and missingness. Future adapters enforce the effective grant, use least-privilege credentials and recheck access on every read. The local contract adds no live adapter. Do not embed RemindMe stores or depend on Ledger internal tables. Ledger currently lacks a published authenticated service contract. ChatGPT history access is limited to authorized exports/uploads and available connectors; complete history access or Project migration is not assumed.

GitHub discovery must follow pagination links, rate-limit/Retry-After guidance and checkpoint only committed pages. Use ETags and revision/content hashes. Missing private access means unavailable, not deleted. Metadata activity is not meaningful work or abandonment. Future prioritization must expose weights and estimate uncertainty; advisory ranking never overrides Mill Board authority.

## M1.4 executable registry model

The [registry model v2 contract](../../contracts/v2/README.md) now implements the accepted M0.3 shapes in a separate domain module, with application grant/authority ports, immutable acceptance and knowledge/effective-time views. This working increment remains subject to independent review. It does not change the bootstrap `Portfolio`, source ports or snapshot store described above. Entity declarations, evidence-backed claims, observed plans, inferences and verified decisions remain distinct. Current grants apply to cached/raw/derived evidence and a trusted decision verifier must authenticate the exact approval payload; none is wired to external systems in this slice. Default decision authority denies.

The pure v1 transition helper preserves bytes/digest and validates explicit identity mappings. Durable publication, persisted crosswalks, transactional migration and relational projections remain #1020 work before runtime adoption. There is no canonical lifecycle/classification/retirement mutation API; only the approved canonical-implementation decision shape can be recorded through an independently verified boundary. Existing raw artifacts and illustrative examples retain their original meaning and bytes. See [task-specific validation and limits](../VALIDATION.md#m14--mill-board-1019-registry-model).

## M1.5 local relational persistence increment

The [local persistence contract](../../contracts/v2/PERSISTENCE.md) adds a separate registry SQLite destination behind the application persistence seam. It preserves exact snapshot/artifact bytes, explicit identity crosswalks, append-only lineage, relational entity/edge/provenance/conflict projections and numbered recoverable migrations. The preceding snapshot-store description continues to describe the unchanged v1 CLI. Current grant/authority checks apply on restoration and cached model views; derived indexes do not establish authority. This increment remains subject to independent acceptance. Generalized semantic conversion and #1021 query interfaces are deferred.
