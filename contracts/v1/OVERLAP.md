# Overlap candidates (version 2)

Mill Board #1038 (MVP subset, child card #1472, D48, D49). Additive: no existing v1 file changes. Types and rules: [`portfolio_domain::overlap`](../../crates/portfolio-domain/src/overlap.rs); access filtering: [`portfolio_app::overlap`](../../crates/portfolio-app/src/overlap.rs). Analyzer `overlap/2` (version 1 was `overlap/1`). There is no CLI or stored output yet.

An overlap candidate points a reviewer at two cited sides worth comparing. It never states that two things are duplicates and never consolidates, retires or approves anything (D9, D19).

## Input and access

Input is the [`docs-capabilities/1`](CONTENT-READS.md) candidates. `CandidatePolicy::can_read` is applied to every candidate **before** matching (D43), so a revoked source leaves no ID, count, rank or citation in the output; the result equals one computed as if that source never existed. `is_stale` marks evidence older than policy: freshness is a label (`stale` flag and a missing-comparison note), not a filter, so stale evidence can still match. Only candidates from different repositories are compared.

## Matching (deterministic, no model)

Names compare after lowercasing and removing non-alphanumerics; a name that normalizes to nothing (e.g. `-`, `_`, `.`) never matches. Only descriptions are compared: a side with no description never agrees, so a name alone can at most give `unverified_name_match`. Tokens are lowercase alphanumeric words of 3+ characters minus a fixed stopword list. Text **agrees** when two or more tokens are shared and the shared share of the union is at least 50%.

| Kind | When |
| --- | --- |
| `supported_overlap` | Both sides described, text agrees and neither side is planned. The names may differ. |
| `planned_overlap` | Text agrees but a side is only planned. Never supported. |
| `unverified_name_match` | Same name and a side has no description (similarity 0). A name is not evidence. |
| `same_name_different_function` | Same name, both described, text disagrees. A labelled negative. |

A candidate carries both sides' exact excerpts, per-side flags (`planned`, `stale`, `conflicting` for differing descriptions of one contract in one repository), the similarity percentage, a rationale, the missing comparisons (behavior is never compared; only documentation text is read), a concrete next review action and the analyzer ID.

## Bounds and order

At most `max` candidates, sorted by kind, then descending similarity, then contract and repository; `truncated` reports that more existed. The result does not depend on input order. Only pairs that share a normalized name or at least two significant words are compared (found through inverted indexes), and intermediate results are trimmed to `max + 1`, so memory is O(`max`) plus the index. Time is still quadratic in the worst case, when many descriptions share the same two words.

## Version 2

Ids that normalize to nothing no longer name-match; in version 1 two such ids gave `unverified_name_match`. The analyzer is `overlap/2`. Pair pruning and early trimming are output-identical to version 1. Types and kinds are unchanged, and there is no stored output to migrate.

## Not covered

Embeddings or any semantic model, code or behavior comparison, continuity (#1037), durable storage, a CLI query, and the curated four-repository oracle (needs the content adapter). The similarity threshold and whether name-only matches are shown are owner taste items for review (Q12). These stay open on #1038.
