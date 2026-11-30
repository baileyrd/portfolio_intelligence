# Knowledge import (M4.1, #1033)

Local, read-only import of authorized exports as evidence. Imported text is untrusted data, never instructions (D11). Contract semantics stay in `contracts/v1/SOURCE-READS.md` (`conversation_export`); this page documents the importer and adds no contract file.

## Formats chosen for this slice (builder's conservative set, pending owner confirmation)

| Format | Input | Document | Chunk locator |
| --- | --- | --- | --- |
| `markdown` | One UTF-8 file | One; id supplied by the caller; no timestamps | `L<start>-L<end>` blank-line blocks; `@<byte>` for pieces of an over-long block |
| `chat_gpt_conversations` | ChatGPT export `conversations.json` (JSON array) | One per conversation; id is the conversation `id`; create/update time converted from epoch seconds, else unknown | `message:<id>/<role>`, `@<byte>` for pieces; text parts only, ordered by time then id |

Everything else is rejected, not guessed. No other format parser and no new dependency were added.

## Behaviour

- Original bytes are kept per revision with their SHA-256; the artifact digest is recorded on the batch.
- Repeat import of identical bytes is `Unchanged`. Changed bytes append a revision; old revisions are never rewritten.
- Deletion: only an explicit tombstone, or a batch the operator declares `Coverage::Complete`. Coverage defaults to `Unknown` and then nothing is ever tombstoned. Tombstones keep every revision. A reappearing document is `Restored`.
- Cancellation is polled between documents. Stored documents are whole; a `Checkpoint` (artifact digest + count) resumes the same artifact and is refused for another one.
- Limits (defaults in `ImportLimits`): bytes, documents, chunks per document, chunk size. Violations are explicit `ImportError`s.
- Empty conversations are listed in `skipped_empty`, not dropped silently.

## Limits of what this proves

Coverage is only the supplied artifact. ChatGPT history crawling, Project operations and automatic Project creation are unsupported. No classification of the text happens here.

## Not built yet

A persistent (SQLite) `KnowledgeStore`; only the port and an in-memory store exist. A CLI command is not wired.
