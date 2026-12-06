# Owner decision handoff: `portfolio-handoff-v1`

Mill Board #1041. A proposal tells an owning system what the analysis suggests about one candidate pair. It is **advice to read, never a command**.

- Additive: no existing contract changes. Version 1; any other `schema_version`, any unknown field and a missing `authorization` are rejected (`deny_unknown_fields`). The type has no approved, applied or executed state, so approval cannot be expressed in it.
- `id` is the SHA-256 of the proposal with an empty `id`; a decision names the `id` it answered.
- `evidence` lists revision-bound citations (repository, commit, path, line, sha256) from the dossier. `potential_loss` and `remaining_validation` are always carried, never trimmed.
- `authorization` is always "Not authorized. Only the owner can approve, and only in the owning system; nothing is applied from this document."
- No proposal is made for conflicting owner decisions, insufficient evidence, or a pair the owner already decided (library `propose` returns a refusal).
- The owner records any decision in the owning system (Mill Board, DECISIONS.md). It re-enters analysis only as an `OwnerDecision`, which governs later recommendations.

Golden example: [examples/handoff-proposal.json](examples/handoff-proposal.json), generated from `fixtures/duplication-eval/v1.json`.

## Evaluation fixture

`fixtures/duplication-eval/v1.json` is an owner-reviewable labelled set (`overlap`, `complementary`, `distinct`, optional `expected_loss`). `evaluation::evaluate` reports true/false positives, misses, undisclosed loss, a fixture digest and analyzer versions. Seven labels are an anecdote, not an estimate, and the report says so. It deliberately contains a false duplicate (`docs`/`apidoc`) and a missed overlap (`auth`/`login`).

## CLI and local record (D97)

Caller-supplied JSON files: `CANDIDATES` (candidates), `FACTS`, `DECISIONS` (owner decisions) and `POLICY` (`{"repositories": [...], "stale_commits": [...]}`, operator-approved; unknown fields rejected).

- `portfolio-cli recommend CANDIDATES FACTS DECISIONS POLICY CONTRACT_A CONTRACT_B` prints the advisory recommendation (exit 0).
- `portfolio-cli propose ... CONTRACT_A CONTRACT_B OWNER_SYSTEM HANDOFF_DATABASE` prints and appends the outcome: a proposal (exit 0) or a refusal record (`already_decided`, `conflicting_decisions`, `insufficient_evidence`; exit 2) holding the pair and the SHA-256 of the dossier it came from.
- `portfolio-cli proposals HANDOFF_DATABASE POLICY` lists stored records, newest first, at most 100.
- A pair that is denied, unknown or unmatched prints `{"schema_version":1,"found":false}` and exits 2 in all three cases; nothing is written. Any error exits 1.

The history is its own SQLite file (application ID `PIHS`, version 1), append-only, deduplicated by content digest, never pruned or updated by the tool. Foreign, future or changed-schema files are refused before any write. Each row remembers the two repositories it rests on (a non-empty scope covering every cited repository, bound into the row digest, so an edited scope fails closed); `proposals` skips, unread, any row for which the current policy no longer allows both (no ids, no counts, D43), and fails if a visible row's digest or contract check fails. Rows carry no approved state; a stored record is evidence, not a decision. The evaluation report is regenerated from its fixture and is not stored.
