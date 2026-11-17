# Registry publish command

Mill Board #1479 / D55, D56. `portfolio-cli publish` writes sync history plus extracted candidates into the registry database through the recoverable [publish coordinator](../../crates/portfolio-app/src/publish_coordinator.rs). It adds no contract version and changes no existing contract.

```
portfolio-cli publish CONFIG_JSON SYNC_DATABASE REGISTRY_DATABASE REGISTRY_ID EXTRACTION_JSON POLICY_JSON
```

- `CONFIG_JSON` and `SYNC_DATABASE` are the inputs of `sync` and `repos`. The current grant is verified through the configured token variable; persisted history is evidence, never authorization.
- `EXTRACTION_JSON` is `{"schema_version": 2, "retrieved_at": RFC3339, "candidates": [Candidate], "gaps": [[repository_id, Gap]]}`, as [`extract`](EXTRACT-CLI.md) writes it. A file without `schema_version` is read as version 1; any version other than 1 or 2 is rejected (exit 1, D73). Unknown fields fail closed. It is file-backed: the network content reader is a separate card (Q13). This proves the registry write path, **not live extraction**.
- `POLICY_JSON` is the operator's local read policy, as for `registry-query`. Every write and replay is rechecked against it; no grant writes nothing and journals nothing.
- The registry database is created if absent. Intent is journalled beside it in `REGISTRY_DATABASE.journal` (temp file, fsync, atomic rename; no schema change). A crashed earlier publish is finished first, against the head it was built on.
- Writes are compare-and-swap inside the store's single immediate transaction: the registry head must equal the head the writer built on, or nothing is written.

| Case | Exit | Output |
| --- | --- | --- |
| Published, or identical replay (`unchanged`) | 0 | JSON report |
| Sync incomplete: published with an explicit inventory gap | 2 | JSON report, `sync_complete: false` |
| Denied grant, stale head, invalid input, missing sync database | 1 | stderr only |

Sync history is not a current inventory. Candidates for repositories absent from the history are reported as `unmapped_repositories` and never attached. `publish` converts the extraction's decimal repository IDs to registry entity IDs (`repo-gh-<id>`) before mapping; an ID that is not canonical decimal is left unchanged.

## Drafting `POLICY_JSON`: `policy`

```
portfolio-cli policy CONFIG_JSON SYNC_DATABASE EXTRACTION_JSON DRAFT_JSON
```

Hand-writing exact source references (record ids carry blob hashes and line numbers) is not realistic, so this writes a **draft**. It lists the source reference of every record in the sync history under the current binding (the same history `repos` reads) and of every candidate's evidence in `EXTRACTION_JSON`, built by the same functions `publish` uses. It makes no network request; reading the history derives the binding from `token_env` as `repos` does.

`DRAFT_JSON` must be named `*.draft.json`; any other name exits 1 and writes nothing. `publish`, `registry-query` and `capability-query` refuse a `POLICY_JSON` named `*.draft.json` (exit 1, stderr only, nothing read or written), so the draft cannot be used by accident. Stdout lists each source (record id and locator). The operator reads the draft, prunes what should not be readable, and saves the approved list under another name (for example `policy.json`); that act is the approval. The policy rule in [QUERIES.md](QUERIES.md) is unchanged: it stays operator-maintained, and the draft is neither a discovery payload nor a request. Exit 0 with `{schema_version, draft, sources, note}`; 1 on error (missing database, unsupported extraction `schema_version`, wrong name) with no file. Output goes to `DRAFT_JSON.partial` and is renamed. Re-run after every `sync` or `extract`.
