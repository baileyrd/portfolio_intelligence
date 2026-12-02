# M3 capability inventory and reuse seams: acceptance report (#1032)

Prepared 2026-11-30 by the implementing thread. **This is evidence for review, not an acceptance.** D6 and D41 require independent review of the full diffs and current exact-head CI before #1032 can move to Done; the implementer records neither.

## Scope evaluated

Cohort: five synthetic fixture repositories read from the working tree under one synthetic commit label `c1` (`fixtures/cargo/`: `virtual-nested`, `consumer`, `exports`, `cycle`, `deps-zoo`). Pipeline, all in memory and read-only: Cargo inventory ([#1029](../contracts/v1/CARGO-INVENTORY.md), PR #60) -> dependency/impact graph (#1030, PR #65) -> capability evidence ([#1031 residual](../contracts/v1/CAPABILITY-EVIDENCE.md)) -> impact and dependency queries. The test is `crates/portfolio-app/tests/m3_acceptance.rs`.

## Results against the acceptance criteria

| Criterion | Result | Evidence |
| --- | --- | --- |
| Deterministic over the supplied fixture bytes | The whole pipeline run twice gives equal inventories, candidates and edges. Golden counts: 12 manifests, 9 packages, 24 edges, 40 candidates. This is determinism for these bytes only. Binding to a real source commit is **not established**: the test reader echoes the requested commit and repository id, and no fixture identity (blob id or hash) is checked against a captured revision. | `cohort_results_are_deterministic_over_synthetic_fixtures` |
| Observed / inferred / planned / approved distinctions | Manifest facts are `observed`; every capability candidate is `inferred`; path edges are certain, cross-repository name matches are only possible dependents. Nothing in the cohort is verified or owner-approved, and no type can express that. Planned status exists only in the documentation extractor (`docs-capabilities/1`), which this cohort does not exercise. | `observed_inferred_and_unapproved_stay_distinct` |
| False-overlap fixtures | A dependency shared by several repositories (`serde`) stays a low-confidence `dependency` candidate with a distinct contract per package; an unrelated package gains no dependents. | `false_overlaps_do_not_become_shared_capabilities`, `same_names_in_two_repositories_never_share_a_contract` |
| Unknowns explicit | Missing members, escaping paths, stale or unlisted commits and failed reads surface as gaps or `unknown_repositories`; an empty dependents list is never "no impact". | `unknown_impact_is_reported_not_hidden`, #1029 and #1030 tests |
| Independent acceptance | **Not recorded.** Needed from a reviewer other than the implementer. | D6, D41 |

## Reuse seams

Reused from this repository: `ContentReadPort` (grant rechecked per read), the shared `read_file` classification (factored out of the docs extractor in #1029), the `Gap`/`GapKind` vocabulary (no new kinds, so the v2 extraction schema is unchanged), `Excerpt` provenance, and `bound_gaps`. All three new modules call the same port and none opens a second read path. No dependency was added (D14): the TOML subset reader is hand-written.

**Not assessed:** Rusty Mill extraction conventions and Converge analyzer contracts. Their interfaces were not available to this thread, so the card's comparison against them is open and the "reuse decision" in the contract text covers only this repository's seams.

## Semantic coverage gaps (explicit)

- The cohort is fixtures, not live repositories. No live GitHub run was made, and no CLI or persistence exposes inventory, graph or evidence yet.
- Cargo: no `cfg` evaluation, `[patch]`/`[replace]`, `workspace.package` inheritance, feature-activation analysis (optional edges are kept as possible), build scripts, or non-Cargo ecosystems. `exclude` is recorded, not applied.
- Evidence scan is line-based: strings, macros, generated code, re-exports through globs and doc comments are not understood, so confidence tops out at medium.
- Cross-repository links are name matches only; whether they are the same package (registry identity) is unknown.
- Skipping unchanged content saves derivation, not reads, until the port exposes blob ids in listings.
- Capability equivalence across repositories remains the reviewed comparison of #1038; nothing here establishes it.

## Checks run

`cargo fmt --all -- --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `python3 -B -m unittest discover -s scripts -p test_capture_github.py` and `git diff --check`, locally per PR. Current exact-head CI is still required.
