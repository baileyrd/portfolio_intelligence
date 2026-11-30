# Owner decision handoff: `portfolio-handoff-v1`

Mill Board #1041 / D80. A proposal tells an owning system what the analysis suggests about one candidate pair. It is **advice to read, never a command**.

- Additive: no existing contract changes. Version 1; any other `schema_version`, any unknown field and a missing `authorization` are rejected (`deny_unknown_fields`). The type has no approved, applied or executed state, so approval cannot be expressed in it.
- `id` is the SHA-256 of the proposal with an empty `id`; a decision names the `id` it answered.
- `evidence` lists revision-bound citations (repository, commit, path, line, sha256) from the dossier. `potential_loss` and `remaining_validation` are always carried, never trimmed.
- `authorization` is always "Not authorized. Only the owner can approve, and only in the owning system; nothing is applied from this document."
- No proposal is made for conflicting owner decisions, insufficient evidence, or a pair the owner already decided (library `propose` returns a refusal).
- The owner records any decision in the owning system (Mill Board, DECISIONS.md). It re-enters analysis only as an `OwnerDecision`, which governs later recommendations.

Golden example: [examples/handoff-proposal.json](examples/handoff-proposal.json), generated from `fixtures/duplication-eval/v1.json`. Library only: no CLI subcommand writes or sends proposals.

## Evaluation fixture

`fixtures/duplication-eval/v1.json` is an owner-reviewable labelled set (`overlap`, `complementary`, `distinct`, optional `expected_loss`). `evaluation::evaluate` reports true/false positives, misses, undisclosed loss, a fixture digest and analyzer versions. Seven labels are an anecdote, not an estimate, and the report says so. It deliberately contains a false duplicate (`docs`/`apidoc`) and a missed overlap (`auth`/`login`).
