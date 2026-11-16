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

Sync history is not a current inventory. Candidates for repositories absent from the history are reported as `unmapped_repositories` and never attached.
