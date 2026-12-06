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

## Rusty Mill and Converge comparison

Added 2026-12-05 as docs-only evidence (no code, fixture or contract change; `cargo` checks are inapplicable, link and diff checks apply). Pinned to the revisions the [reuse assessment](discovery/ASSESSMENT.md) inspected. Planned and observed are kept apart (D10).

**Rusty Mill, observed.** Revision [`79c7b48`](https://github.com/Rusty-Mill/rusty_mill/tree/79c7b4876399cc8bc50415a9d924c6d1843525b9) (public; two files read: [`generate_workspace_map.py`](https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/.github/scripts/generate_workspace_map.py), [`check_workspace_layers.py`](https://github.com/Rusty-Mill/rusty_mill/blob/79c7b4876399cc8bc50415a9d924c6d1843525b9/.github/scripts/check_workspace_layers.py)). Nothing was executed.

| Concern | Rusty Mill helper | This repository (#1029-#1031) | Decision |
| --- | --- | --- | --- |
| Input | `cargo metadata --format-version=1 --all-features --locked` JSON for one workspace (command in the helper's generated header; no `--filter-platform`), generated separately | Raw `Cargo.toml` text per repository through the content-read port, no `cargo` run | Keep ours. The helper does not need a build, but its input comes from running `cargo` on the repository, which discovery must not do. |
| Edge set | `workspace_edges`: the resolved graph collapsed to distinct (caller, target) pairs among workspace members, dev and build included | Edges carry kind, `cfg`, `optional`, commit, path, line and a basis (`observed` path, `name_match`, `external`, `missing`) | Comparable at the pair level only. The sets are selected differently (resolved graph vs manifest-declared edges) and are not equivalent; ours carries more provenance. |
| Resolution | Cargo's resolver with all features enabled; no platform filter, so edges are not narrowed to one target and platform `cfg` is not settled to a single platform | Unresolved: optional edges kept, no `cfg`, `[patch]` or feature analysis | Gap, below. A trusted captured `cargo metadata` could later supply resolved edges as a separately labelled, pinned input; not built. |
| Scope | One workspace; crate-to-layer/family map for architecture checks | Many repositories; cross-repository `name_match` as possible dependents; `unknown_repositories` | No equivalent in the helper; no reuse. |
| Output | Markdown map and per-crate dependents counts, no provenance or gaps | Typed graph, shortest edge chain, explicit unknowns | No reuse. The helper's rule that counts are printed on demand, not committed, is consistent with our in-memory graph. |

Reuse verdict: no code reuse. Pair-level edges are comparable but selected differently, and the helper is a possible later *source* of resolved edges, not an implementation to adopt. Repository layout conventions (`rusty_mill.layer` metadata, `crates/<family>`) are Rusty Mill's own and are not assumed for other repositories.

**Converge Continuum, observed (summary only).** The owner authorized one read-only assessment of this private project (Q35, D98). This repository is public, so the section records the conclusion and its scope, not private source: no revision, file list, links, names or implementation details. Nothing was executed and nothing was written there.

Scope: whether it has a dependency graph or dependency-impact interface that this repository's graph (#1029-#1031) could reuse. Not assessed: anything else.

Finding: no dependency-impact interface exists to compare; the graph is planned (Mill Board #873), not built. Nothing is claimed as reuse.

Reuse verdict: no reuse today. Re-assess when #873 lands a graph contract, comparing node identity, edge provenance and unknown handling against the graph above, and only with fresh owner approval to read the private project again. Any publication of private details needs the owner's explicit approval.

## Semantic coverage gaps (explicit)

- The cohort is fixtures, not live repositories. No live GitHub run was made, and no CLI or persistence exposes inventory, graph or evidence yet.
- Cargo: no `cfg` evaluation, `[patch]`/`[replace]`, `workspace.package` inheritance, feature-activation analysis (optional edges are kept as possible), build scripts, or non-Cargo ecosystems. `exclude` is recorded, not applied.
- Evidence scan is line-based: strings, macros, generated code, re-exports through globs and doc comments are not understood, so confidence tops out at medium.
- Cross-repository links are name matches only; whether they are the same package (registry identity) is unknown.
- Skipping unchanged content saves derivation, not reads, until the port exposes blob ids in listings.
- Capability equivalence across repositories remains the reviewed comparison of #1038; nothing here establishes it.

## Checks run

`cargo fmt --all -- --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `python3 -B -m unittest discover -s scripts -p test_capture_github.py` and `git diff --check`, locally per PR. Current exact-head CI is still required.
