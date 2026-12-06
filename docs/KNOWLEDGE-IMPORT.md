# Knowledge import (M4.1, #1033)

Local, read-only import of authorized exports as evidence. Imported text is untrusted data, never instructions (D11). Contract semantics stay in `contracts/v1/SOURCE-READS.md` (`conversation_export`); this page documents the importer and adds no contract file.

## Formats chosen for this slice (builder's conservative set, pending owner confirmation)

| Format | Input | Document | Chunk locator |
| --- | --- | --- | --- |
| `markdown` | One UTF-8 file | One; id supplied by the caller; no timestamps | `L<start>-L<end>` blank-line blocks; `@<byte>` for pieces of an over-long block |
| `chat_gpt_conversations` | ChatGPT export `conversations.json` (JSON array) | One per conversation; id is the conversation `id`; create/update time converted from epoch seconds, else unknown | `message:<id>/<role>`, `@<byte>` for pieces; text parts only, ordered by time then id |

Everything else is rejected, not guessed. No other format parser and no new dependency were added.

## Behaviour

- Each revision keeps the extracted records and the SHA-256 of its source bytes; the artifact digest is recorded on the batch. The original bytes themselves are kept only on explicit opt-in (`Retention::KeepOriginal`, CLI `--retain-original`); by default no raw payload is stored (D95).
- Repeat import of identical bytes is `Unchanged`. Changed bytes append a revision; old revisions are never rewritten.
- Deletion: only an explicit tombstone, or a batch the operator declares `Coverage::Complete`. Coverage defaults to `Unknown` and then nothing is ever tombstoned. Tombstones keep every revision. A reappearing document is `Restored`.
- Cancellation is polled between documents. Stored documents are whole; a `Checkpoint` (digest of scope, artifact and the ordered document sequence, plus a count) resumes only the same batch under the same scope; any other batch, scope or an out-of-range count is refused before anything is written.
- Limits (defaults in `ImportLimits`): bytes, documents, chunks per document, chunk size. Violations are explicit `ImportError`s.
- Conversations with no text parts are still stored as present documents with no chunks (bytes and presence preserved, never tombstoned by a complete export) and are also listed in `skipped_empty` for the reviewer.
- The per-document chunk budget is checked before each chunk is allocated, so an oversized message cannot allocate past it.

## Limits of what this proves

Coverage is only the supplied artifact. ChatGPT history crawling, Project operations and automatic Project creation are unsupported. No classification of the text happens here.

## Persistent store and CLI (D95, D96)

`KnowledgeSqliteStore` (adapter `knowledge_store`) keeps everything in its own SQLite file (application ID `0x50494B53`, schema v1); the sync, registry and development-history files are untouched. Revisions (parsed document, source digest and, only on opt-in, the original bytes) are append-only: triggers refuse UPDATE and DELETE, retained bytes that no longer match the digest are refused on read (a digest-only row has none to check), and a foreign, future or altered file is refused on open. A revision and its cleared tombstone are written in one transaction. The `KnowledgeStore` port is fallible (`ImportError::Store`). By default the file holds extracted records and digests, not the raw export. With the opt-in it also holds raw private conversation bytes. The tool never prunes it.

```
portfolio-cli knowledge-import DATABASE SCOPE_ID FORMAT INPUT [--source-id ID] [--coverage unknown|complete] [--tombstone ID]... [--retain-original]
```

`FORMAT` is `markdown` (source id defaults to the file name) or `chatgpt`. The JSON report (outcomes, tombstoned, skipped_empty) goes to stdout; exit 0 on success, 1 on error. Coverage defaults to `unknown`, so nothing is tombstoned unless `--coverage complete` or `--tombstone` is given. The command cannot be cancelled and persists no checkpoint: re-running skips unchanged documents. Cancellation and checkpoints stay library behaviour.

Retention is per run. Opting in on a rerun of an already-imported, unchanged document is `Unchanged` and adds no bytes after the fact (revisions are append-only); only a new or changed revision keeps them. A checkpoint is bound to the retention mode it was made under.

**Retained bytes are not erased by later runs.** A later default (digest-only) run, a changed document imported without the opt-in, or a tombstone never removes or rewrites bytes an earlier opt-in run kept: revisions are append-only and tombstones only mark a document inactive (D95). Removing retained bytes needs the operator to delete the database file; the tool has no prune command.

## Not built yet

Any other format, a prune command, and surfacing imported knowledge in queries.
