# Live bundle producer: design note (Mill Board #1742)

Status: proposal, docs only. Merging this note authorizes no code, no token use and no live access. Cohort, token scope, the first live run, any scheduled refresh and the parser choice (#1743) are not decided here; they stay open (Q48, Q49, #1743). The only owner answer this note relies on is relayed from outside the PR thread: Nano replied "1. A. Go" to the scope offer in the project thread on 2026-12-07, recorded as D155. It states item 1 only (tree listing option A, §4); everything else below is proposal. Follows [CODE-GRAPH-PROPOSAL.md](CODE-GRAPH-PROPOSAL.md) §4 and [contracts/v1/CODE-GRAPH.md](../contracts/v1/CODE-GRAPH.md).

## 1. Goal

Make the two offline inputs from a live repository at one exact commit, so `impact-build` and `code-graph-build` need no hand-made bundle:

- `portfolio-source-bundle-v1`: `*.rs` file text for Layer 2 (this repo first).
- `portfolio-cargo-bundle-v1`: `Cargo.toml` manifests for Layer 1 (the cohort).

Everything after the bundle is unchanged: graph build, `impact-serve` and the query contracts stay offline and token-free (D93, D151).

## 2. Decided already

| Concern | Rule | Source |
|---|---|---|
| Reach | Four git endpoints only: ref, commit, non-recursive tree, blob. No `/contents`, raw, archive or recursive tree | D57, D63 |
| Transport | `curl` subprocess, no redirects | D45 |
| Token | Operator-named env var, passed on stdin, never stored. 401 aborts; 403 and 404 are per-file gaps | D45, D72 |
| Scope | Allowlisted cohort, no bulk clone | D22 |
| Safety | Fetched text is read, never executed | D11 |
| Output | Existing bundle contracts, so no version bump | D21 |
| Runs where | Operator-run, not in an agent cloud session | D61 |
| Scanner | std-only; no parser crate or SCIP (that is #1743) | D140, D150, D152 |

## 3. Proposal

**One CLI subcommand, one repository at one exact commit per run:**

```
portfolio-cli code-bundle-live REPOSITORY_ID COMMIT OUTPUT_JSON
portfolio-cli cargo-bundle-live REPOSITORY_ID COMMIT OUTPUT_JSON   # or one command, both outputs
```

Flow: check the repository is in the operator's allowlist, resolve nothing (the commit is given, never a moving ref), walk the tree level by level, keep `*.rs` (or `Cargo.toml`) paths, fetch each blob through the existing adapter, hash-check it against the tree's object ID, write the bundle in path order. Exit 0 complete, 2 written with skips, 1 error; the output file is written whole through a temporary file and rename, as the graph file is.

**Skipped files, per bundle (the two contracts differ).**

- *Source bundle:* skipped files go in its existing optional `skipped: [{path, why}]` list. `code-graph-build` already turns each entry into a gap, so a partial fetch can never yield `complete`. This replaces the sidecar idea in D154(3): no contract change, and a sidecar would let a graph be built that forgot its skips. Reasons: size, file count, unreadable, denied or missing, non-UTF-8, symlink, submodule.
- *Cargo bundle:* `portfolio-cargo-bundle-v1` has no `skipped` field and refuses unknown fields. Its `paths` is the full file listing and `manifests` the fetched `Cargo.toml` text, so an unfetched manifest stays in `paths` and is omitted from `manifests`; the existing inventory then records a missing-file gap and the repository is `complete: false`. Nothing is added to the contract.
- *Incomplete discovery (Cargo):* `paths` must be the whole listing, because layout and missing-member checks read it. If the directory-request cap or an error stops the walk, `cargo-bundle-live` writes nothing and exits 1 rather than emit a partial `paths` that would look complete. The source bundle has no such rule: a partial walk lists the unvisited directories under `skipped` and exits 2.

**Stamps.** The bundle's `commit` is the commit the tree was read from, verified by the adapter, not what the operator typed. This closes the offline command's weakness ("the commit is what the operator says it is").

## 4. The one gap: tree listing

`ContentReadPort::read` fetches one known path (commit, then tree chain, then blob). It lists no directories, by design (port docs; D63 excludes directory discovery). A producer must discover which paths exist. Two options:

- **A (recommended):** add a second port method, `list_tree(scope, repository_id, commit, dir) -> Vec<Entry>`, implemented over the same non-recursive trees endpoint the adapter already calls one level at a time. No new endpoint, no recursive tree. It is a new capability on the port, so D63 requires an owner decision. Cost: one request per directory.
- **B:** the operator supplies the path list (for example from a local checkout `git ls-files`). No new port method, but the list is operator-attested and can omit files silently, which weakens the "complete" claim.

Recommendation A: it keeps discovery inside the fenced adapter and the omission risk visible as gaps. Volume bound: at most 5000 files per bundle (existing contract limit), at most 256 KiB per file, with a directory-request cap beyond which the run stops (see §3 for what each bundle does). Rate-limit handling reuses the adapter's retry (D63 area); 401 aborts.

## 5. Grants and privacy

- Fetch time: the adapter's current-access fence (D61, D72) on every call; a repository outside the allowlist is refused before any request.
- Query time: unchanged. `impact-serve` rereads policy per call and drops hidden repositories (D20, D43, D151).
- The token never appears in the bundle, report, logs or a command line. The bundle holds file text of repositories the operator is allowed to read, so it is as sensitive as the repository; it stays on the operator's disk and is not published (D1, D9).
- Bundle paths are repository-relative; the bundle carries no host path.

## 6. Out of scope

Parser or SCIP (#1743), non-Rust languages, any write path to a repository (D9), a daemon, webhook or schedule (Q49, D154(4)), a stored graph database (D136, only if queries need it), cohort-wide fan-out in one command (a shell loop over the allowlist is enough until two real call sites say otherwise).

## 7. Slices (proposed; each needs its own approval, the live ones Q48)

1. `list_tree` on the port plus the adapter implementation, with fixture tests over recorded responses (no network in CI).
2. `code-bundle-live` for one repository: tree walk, fetch, skips, atomic write.
3. `cargo-bundle-live` for the cohort allowlist; one live run on this repository, reviewed by Nano before the cohort.

## 8. Decisions needed from Nano

1. **Q48, open:** the live go. Which repositories (this repo's Layer 2 first, then Layer 1 manifests for the cohort), which token scope (fine-grained, Metadata read and Contents read, read-only, operator-supplied) and who runs it. Proposed, not decided; nothing live happens without it.
2. **Tree listing: answered** (relayed, D155): option A, a new `list_tree` port method.
3. **Skips:** source bundle uses its existing `skipped` field, Cargo bundle uses omit-from-`manifests` plus refuse-on-partial-listing, no sidecar (would amend D154(3)). Proposed, not yet recorded as decided.
4. **Q49, open, non-blocking:** refresh stays an explicit operator run (default D154(4)); a scheduled refresh would be a separate decision.
