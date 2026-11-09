# First working slice

Run the four README commands. The fixture is offline and revision-pinned; refresh is an explicit read-only capture action, never automatic fixture replacement.

Expected import: four repositories; first inserted=true, repeat inserted=false. Report: four projects, five observations, one candidate for cargo-dependency-inventory. Source IDs rusty-mill-0 and converge-2 cite exact code/roadmap excerpts. Confidence is moderate because implemented extraction and a planned analyzer share data needs, but behavior/contracts have not been compared. verified_duplicate=false. Recommendation: compare extraction contracts and reuse observations while retaining change-specific validation policy. Possible loss includes feature/target handling and conservative impact semantics.

Context for converge: purpose is change coordination/safe integration; planned Cargo capability, linked repository/revision, potential reuse relationship and recommended next action are visible. Lifecycle remains unknown. Last meaningful activity, completed/unfinished work, blockers and owner decisions are explicitly missing rather than invented from pushed_at.

Tests cover source artifacts/excerpts/DOCX extraction, invalid references and revisions, many-to-many/repositoryless projects, repeat import, restart, rollback, corruption, future schema, traversal and CLI failure. This is not behavioral proof of duplicate implementations, calibrated confidence, automatic project discovery or a scalability benchmark.
