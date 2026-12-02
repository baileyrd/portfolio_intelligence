# Capability evidence (version 1)

Mill Board #1031 residual. Additive: no existing v1 file, fixture or schema changes; in memory only, no CLI, no persistence. Types: [`portfolio_domain::evidence`](../../crates/portfolio-domain/src/evidence.rs); bounded reads and skipping: [`portfolio_app::capability_evidence`](../../crates/portfolio-app/src/capability_evidence.rs). Analyzer `capability-evidence/1`. It complements the documentation extractor `docs-capabilities/1` ([CONTENT-READS](CONTENT-READS.md)) and builds on [CARGO-INVENTORY](CARGO-INVENTORY.md).

## What a candidate is

Always `inferred` and heuristic: a reading of what manifests and source text suggest, never proof that behavior exists. The type has no "verified" state, and a name, a dependency or a `pub` item cannot make two packages equivalent (D10; equivalence needs the reviewed comparison of #1038). Source text is untrusted data, never executed (D11).

| Heuristic | Evidence | Confidence |
| --- | --- | --- |
| `package` | A package with `src/lib.rs` or a binary in the listing | medium |
| `dependency` | A normal, non-workspace-declared dependency (a use, not a provision) | low |
| `feature` | A `[features]` name | low |
| `export` | A column-0 `pub fn/struct/enum/trait/type/const/static/mod/use` in `src/lib.rs` (`pub use` yields its last path segment) | medium if the package has tests, else low |
| `test` | The `fn` after `#[test]` (or `#[tokio::test`) in `src/lib.rs` or `tests/*.rs` | medium |

The scan is line-based and shallow: comment lines are skipped, but strings, macros and generated code can fool it, which is why nothing is high confidence. Names are `[A-Za-z0-9_]`, at most 64 characters; anything else is dropped. Dev- and build-dependencies are not capabilities.

Each candidate carries repository, package, commit, path, blob id, SHA-256, line and excerpt (cleaned, at most 240 characters). Manifest-derived candidates (`package`, `feature`) use line 0 (whole file) and a normalized rendering; `dependency` uses the dependency line; source-derived ones quote the exact line. The `contract` id is `capability-evidence/1/<repository>/<package>/<heuristic>/<name>`: opaque, scoped to repository and package so equal names never merge, and namespaced by analyzer version.

## Reads, bounds and skipping

Only `src/lib.rs` and `tests/*.rs` of inventoried packages are read, through the content-read port at the pinned commit; at most `max_files` (rest are `over_file_limit` gaps) and `max_bytes_per_file`. Read failures are the usual distinct gaps; after `denied` nothing more is read.

`identity` is a digest of the analyzer, the repository id, every read file's SHA-256, each package's tree-derived layout (lib, bins, tests) and every gap, including inventory gaps, file-limit gaps and failed reads. It excludes the commit. If a caller passes the previous identity and it matches with no failed read (in this analysis or in the inventory it was given: denied, unavailable, hash mismatch, wrong revision, truncated or missing), the outcome is `Reused`: nothing is derived and the previous candidates stand, keeping their original (still valid) commit. A changed file, manifest, layout, analyzer, repository or gap, or any failed read, gives `Fresh`. An inventory gap of kind `denied` stops further reads, each unread file is named `denied`. An inventory whose repository id or manifest commits differ from the requested revision is refused before any read: no candidates, a `wrong_revision` gap per manifest and an empty identity. The saving is derivation, not reads: skipping reads needs blob ids in the tree listing, which the port does not supply.

## Not covered

Rust parsing, macro expansion, trait/impl analysis, doc comments, README claims (see `docs-capabilities/1`), cross-repository comparison, persistence and registry publication.
