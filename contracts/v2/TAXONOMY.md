# Capability taxonomy identity contract v1

Mill Board #1028 residuals, working id `portfolio-capability-taxonomy-v1`. An additive, normative description of the identity rules already executed by [`portfolio_domain::taxonomy`](../../crates/portfolio-domain/src/taxonomy.rs) (D46). It changes no wire type, schema, CLI or existing contract, adds no dependency, and defines no `contract` vocabulary.

## Identity

`stable_id(tag, parts)` is `tag + "-" + first 32 lowercase hex digits of SHA-256(tag bytes, then for each part: its UTF-8 byte length as u64 big-endian, then its bytes)`.

| ID | Tag | Parts, in order |
| --- | --- | --- |
| Capability | `cap` | registry id, `contract` |
| Implementation | `impl` | registry id, repository entity id, in-repository locator (path or `path#symbol`) |

Rules:
- Display labels, names, URLs, crate and project associations are never inputs; relabelling never changes an ID.
- `contract` is an opaque, analyzer-supplied identifier. Equal values are an analyzer assertion backed by claim evidence, not proof of equivalence. Different values are different capabilities, so the same documented name with a different contract stays distinct.
- Each part is 1..=512 bytes with no Cc control characters. Nothing is trimmed, case-folded or Unicode-normalized, so `A` and `a`, or look-alike Cf characters, give different IDs.
- Tags and length prefixes separate kinds and field boundaries; `("ab","c")` and `("a","bc")` cannot collide.
- A move or rename of the locator, or a different repository, is a different implementation; relocation continuity needs an explicit later decision, never inference.

## What the taxonomy does not do

It infers no equivalence, overlap, canonical choice or approval. `taxonomy::index` only groups visible `provides` claims by capability, keeping basis (observed/inferred/owner-approved) and content status (observed/planned) separate. Canonical references exist only as approved `canonical_implementation` decisions in the [registry model](README.md), verified by `DecisionAuthority`. A capability with no provisions means none is known, not none exists.

## Compatibility analysis

| Surface | Effect |
| --- | --- |
| `portfolio-registry-model-v2`, [capability query v1](CAPABILITY-QUERY.md), [publication mapping](PUBLICATION-MAPPING.md), persistence | None. IDs are opaque strings already produced by this algorithm; these contracts gain no field. |
| Persisted and published IDs | Frozen by the [golden vectors](examples/taxonomy-ids.json), checked by `portfolio-domain/tests/taxonomy_contract.rs`. |
| Changing the algorithm, bounds or normalization | Breaking: every capability and implementation ID changes. Needs a new contract id (`-v2`), an explicit crosswalk from old IDs, and owner review. Tightening input bounds alone is also breaking because previously accepted inputs would fail. |
| Adding `contract` vocabulary entries | Compatible, since `contract` stays opaque. The vocabulary is a separate owner decision (D40) and is not defined here. |

## Fixtures and tests

[`examples/taxonomy-ids.json`](examples/taxonomy-ids.json) is illustrative. It holds golden IDs for: one contract in two registries, near-identical contracts (suffix, case), one locator in two repositories, one repository with two locators, plus rejected inputs (empty, over-long, control characters). Same-name/different-contract, multi-repository implementations, planned versus observed and hidden-evidence cases are covered by `portfolio-domain/tests/taxonomy.rs` and `portfolio-app/tests/publication.rs`.
