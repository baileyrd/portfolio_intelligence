# Registry publication mapping (v2, additive)

Mill Board #1046 (MVP subset, child card #1474, D50). [`portfolio_app::publication::map`](../../crates/portfolio-app/src/publication.rs) turns sync history and extracted candidates into a `portfolio-registry-model-v2` envelope. It is pure: no store, network, CLI or contract change. A later reviewed step publishes the result through `RegistryStore::publish`, which re-checks current grants and authority.

## Mapping

| Input | Registry output |
| --- | --- |
| Sync records (every retained version) | One `repository` entity per GitHub ID (`repo-gh-<id>`, stable across renames; the label follows the newest version) and one evidence record per version with the exact raw bytes. A record whose bytes do not match its recorded hash fails the whole mapping. |
| `docs-capabilities/1` candidates ([CONTENT-READS](../v1/CONTENT-READS.md)) | A `capability` (ID from the candidate's contract) and an `implementation` (ID from repository and `path#name`), both via [`taxonomy`](../../crates/portfolio-domain/src/taxonomy.rs). Evidence is the exact excerpt, with the file's blob and SHA-256 in the record ID and the commit as revision. Claims: an `observed` `located_in` and an `inferred` `provides` derived from it, both carrying the candidate's observed/planned status. |
| Extraction gaps and an incomplete sync | `missing` records (`unauthorized`, `unavailable`, `unsupported` or `unknown`). Nothing claims inventory completeness. |
| Candidates for a repository not in sync history | Reported as `unmapped`, never attached or guessed. |

All IDs are deterministic. Output is sorted, so input order does not matter.

## Replay and append-only

`map(previous, input)` adds to `previous` and never rewrites it. When everything is already present it returns `previous` unchanged (`changed = false`), so replay creates no duplicate and needs no new recording time. New records must be recorded later than anything in `previous`; backdating is refused by the model's successor check. A repository rename changes only its label; its ID and earlier evidence stay. Missing records are never removed, so a later complete sync adds information but does not retract an earlier gap.

## Not covered

Transactional publish and recovery (crash, stale writer), the current-grant filtered view, CLI queries, the content-read network adapter (Q13), and package A (#1424). Sync history is not a current inventory: absence from it proves nothing. These stay open on #1046.

## Determinism and provenance (review of #26)
- Observation identity includes the exact commit: the same blob at two commits keeps both observations.
- Candidates are processed in a total order, so output never depends on arrival order.
- A capability label is the smallest label among the batch's candidates; once a capability exists its recorded label stays. Every differing description remains in its own evidence record.
- `missing` records are sorted by subject and dimension.

## Sync record hashes (child 5)
`content_sha256` is the sync adapter's analysis identity: the hash of the row's canonical serialization. `raw_json` keeps the exact wire bytes, which may differ in whitespace or key order. The mapper verifies the canonical hash and stores `raw_json` byte-for-byte as evidence whose `sha256` covers those exact bytes. A changed value fails the whole mapping.
