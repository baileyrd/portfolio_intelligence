# Cargo inventory (version 1)

Mill Board #1029 (M3.2). Additive: no existing v1 file, fixture or schema changes. Types: [`portfolio_domain::cargo`](../../crates/portfolio-domain/src/cargo.rs); bounded reads: [`portfolio_app::cargo`](../../crates/portfolio-app/src/cargo.rs). Analyzer identity `cargo-inventory/1`. Not persisted or published; no CLI wiring.

## Boundary

Manifest text is untrusted evidence (D11). Only `Cargo.toml` files named in the caller's tree listing are read, one file at one exact commit, through the [content-read port](CONTENT-READS.md) (grant rechecked per read, D43). No clone, no `cargo` invocation, no build script, proc macro or repository code ever runs. Reuse assessment: Rusty Mill/Converge extraction was not needed; the `toml` crate was not added (D14), so a bounded hand-written reader covers the subset below.

## Records

Every [`Manifest`] is `observed` (what the file says, not proof it builds) and carries commit, path, blob id, SHA-256 of the exact bytes, and the analyzer. Fields: package name, `[workspace]` presence, `members` and `exclude` as written (unexpanded), dependencies, features as written, and a layout.

A [`Dep`] has the key as written, the real `package` name (`package = "..."` renames), kind (normal/dev/build), the `[target.X.*]` condition, `optional`, whether it is declared in `[workspace.dependencies]`, and its line. Its source is `registry`, `path` (repository-relative, normalized), `git`, `inherited` (`workspace = true`), `unknown` (no source given) or `unsafe` (an absolute path or one leaving the repository: never read, and no other field overrides it, whatever the field order). Dotted keys (`a.path = ".."`), inline tables and `[dependencies.a]` tables are all read.

Layout comes from the tree listing only: `src/lib.rs`, `src/main.rs` (`main`), `src/bin/*.rs` and `tests/*.rs`.

## Reading rules and gaps

The TOML subset is read by one tokenizer over the whole text: tables, array tables, dotted/quoted keys, strings, booleans, arrays, inline tables, `#` comments; nesting depth is capped. Bare values are limited to alphanumerics and `_+-.:`. Basic-string escapes (`\n`, `\t`, `\"`, `\\`, `\uXXXX`, `\UXXXXXXXX`) are decoded; any other escape, and any escape in a basic key, is unreadable. Multi-line strings (`"""`, `'''`) are read as real tokens: the closing delimiter is the first unescaped run of three quotes (a run of 4-5 keeps the extra quotes as content), so their text can never act as a table or key. Parsing fails closed: at the first unreadable or unterminated construct it records one `unsupported` gap at that line and reads nothing further. Gap kinds are the existing content kinds, so no extraction schema changes:

| Gap | When |
| --- | --- |
| `unsupported` | The first construct outside the subset; later content is not read. |
| `unsafe_path` | A path dependency that is absolute or leaves the repository (source becomes `unsafe`, never read), or an unsafe listing path. |
| `missing` | A workspace `members` entry (`*` matches one segment) or path dependency whose directory has no manifest in the listing. |
| `over_file_limit`, `truncated`, `denied`, `unavailable`, `hash_mismatch`, `wrong_revision` | As for content reads; after `denied` nothing more is read and each unread manifest is a `denied` gap. |

Gaps are never evidence of absence. `exclude` is recorded but not applied; expansion and resolution belong to the graph (#1030).

## Not covered

Capability analysis (#1031), `cfg` evaluation, `[patch]`/`[replace]`, `workspace.package` inheritance, edition and publish metadata, persistence, CLI.

## Derived graph (#1030)

[`portfolio_app::depgraph`](../../crates/portfolio-app/src/depgraph.rs) rebuilds a typed graph from inventories; this contract needs no version bump. The graph is persisted and queried through [IMPACT-QUERY.md](IMPACT-QUERY.md) (#1719). Nodes are `(repository_id, package)`. Edges are structural dependencies, not functional equivalence, and carry kind, `cfg`, `optional`, commit, path and line. A `path` edge (directly or via `[workspace.dependencies]`) is `observed`; a registry/git dependency whose package name matches a package in *another* repository is a `name_match`, an inference that counts as a possible dependent only; every candidate is kept when the name is ambiguous. Other registry/git dependencies are `external`; a path dependency with no package is `missing`. Features are not evaluated: optional edges are kept.

`dependencies` and `impact` traverse breadth first, cycle-safe, in sorted edge order, returning the shortest edge chain per package. `impact` also returns `unknown_repositories`: every known repository (inventoried, named by the caller, or the changed package's own), reached by traversal or not, whose inventory has gaps or is missing or stale (a commit other than the caller's current one), plus any repository with a duplicate package name. An unreachable incomplete repository may hold an unobserved dependent, so it is never omitted. A non-empty set means impact is unknown, never "none". There is no scheduling, ordering or merge output.
