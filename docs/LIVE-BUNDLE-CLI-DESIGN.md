# `code-bundle-live`: CLI wiring design (Mill Board #1742)

Status: proposal for Nano's review, docs only. Merging it authorizes no code, no token use and no live access. Nano's reply "word" to the offer to draft the wiring is recorded as D158: it covers drafting this design only. Who runs it, the cohort, the token scope (Q48), scheduling (Q49), the Cargo-bundle producer and the parser (#1743) stay open. Builds on [LIVE-BUNDLE-PRODUCER.md](LIVE-BUNDLE-PRODUCER.md) and the merged library `portfolio_app::source_producer` (PR 121).

## 1. Command

```
portfolio-cli code-bundle-live CONFIG_JSON REPOSITORY_ID COMMIT OUTPUT_JSON
```

One repository at one exact commit (D154(1)). `REPOSITORY_ID` is the stable numeric ID the adapter already routes by; `COMMIT` is a full 40-hex SHA, never a branch (the `read` and `list` ports refuse anything else). Resolving a branch to a commit stays a separate, existing step (`resolve_branch`); this command does not move.

## 2. Reuse, nothing new in the policy format

From `crates/portfolio-cli/src/live.rs`: `transport()` (curl, with the `PORTFOLIO_CURL` override for hermetic tests, D45), `adapter_with` (grant fence D61/D72; it already refuses a `token_env` that curl would forward and names only the variable, never its value), `Latch` (a 401 stops all later requests), `write_atomically`, and `distinct`/`same_file`. From the library: `produce`, `TreeListPort`. The command reads the **existing config file** and reuses its identity and grant fields unchanged (`scope_id`, `grant_revision`, `token_env`, `allowed_owners`, `repository_ids`, `repositories`). It does need **one proposed schema extension**, the optional per-route `source_bundle` section of §3; that is the only addition.

**Compatibility guarantee for every existing command.** `source_bundle` is optional and defaulted to absent in the config type, so a config without it parses exactly as before and every existing command (`sync`, `repos`, `activity`, `development`, `extract`, `publish`, and the rest) behaves identically on it. No existing field changes meaning, type or default. Only `code-bundle-live` reads the section, and it refuses to run without it. Existing commands do not reject a config that carries it: the config type is already shared across them, so the config type has `deny_unknown_fields`, so the field is added there as an untyped optional value that those commands never inspect, and only `code-bundle-live` validates it into its typed form. A regression test must show each live command's behaviour is unchanged with and without the section, and that a malformed `source_bundle` fails only in `code-bundle-live`. (`content` for `extract` is typed in the shared config today; this proposal deliberately does not copy that, so a bad `source_bundle` cannot break another command.) The existing `content` section for `extract` is untouched, and no other contract, file format or fixture changes.

## 3. Bounds: the part that needs a decision

D63 and D71 give a live config no defaults for a bound. Today `produce` has fixed constants (2000 `list` calls, 5000 files, 256 KiB per file). Proposed:

- A new config section, `source_bundle` (optional in the schema, required by this command), per `owner/name` route: `{max_list_calls, max_files, max_requests}`. Absent means the command refuses to run. The first two may only lower the library ceilings; `max_files` above 5000 or `max_list_calls` above 2000 is a config error. The per-file bound stays the contract's 256 KiB.
- `produce` gains a small `Limits { max_list_calls, max_files }` argument (the constants become ceilings). Behaviour at the cap is unchanged: unvisited directories become `skipped`.
- `max_requests` is an actual **HTTP request budget**, which `list` calls are not (one `list` costs several requests; file reads add more). It is enforced by a counting wrapper around the transport, in the same place as `Latch`. When the budget is spent the run **aborts with exit 1 and writes nothing**, rather than writing a bundle whose later files all failed for a reason that is not about the files. The operator raises the budget and reruns. A budget that is too small is visible; a silent partial result is not.

Why not defaults: a default would decide the live cost for the operator. Why a request budget at all: Nano's review of PR 121 correctly separated walk bound from request budget, and the live cost is the second.

## 4. Safety rules

- **Allowlist first.** `REPOSITORY_ID` must be in `repository_ids` and mapped in `repositories`, else exit 1 before any request (D22). Owner and ID identity are rechecked by the adapter around every call (D61).
- **Only the endpoints the adapter already uses** (the identity read, commit, non-recursive trees, blobs). Anything else is a new owner decision (D63).
- **Token.** Read once from the config's `token_env`, passed to curl on stdin, never in argv, logs, the report or the bundle, never stored (D45, D61). A test sets a canary token and asserts it appears in no output, stderr or file.
- **Denied.** A 401 aborts the run (D45, D72); a denial from either port aborts with nothing written and no further file read (D74).
- **Text is evidence, never executed** (D11). The command only stores fetched text.
- **Output.** `distinct()` against the config path; written atomically; the bundle carries no host path.
- **Not run by me.** Tests use recorded responses through `PORTFOLIO_CURL`; there is no network in CI. No live run happens without the explicit live go (D142, D149).

## 5. Result

Exit 0: bundle written, nothing skipped. Exit 2: bundle written, `skipped` non-empty (D157; `code-graph-build` turns each into a gap). Exit 1: error, nothing written (config, allowlist, denial, request budget, more than 5000 files). Stdout report: `{schema_version, contract, output, repository_id, commit, files, requests, skipped}` where `skipped` holds the closed set of reasons already in the library. The bundle's `commit` is the one the adapter verified.

## 6. Slices (each needs its own approval)

1. `Limits` argument on `produce`, a counting transport wrapper, and the `source_bundle` config section, on fixtures.
2. The `code-bundle-live` subcommand and its hermetic CLI test (recorded responses, canary token, allowlist refusal, budget abort, exit codes, output-equals-config refusal), plus the usage line and a section in `contracts/v1/CODE-GRAPH.md`.
3. Only after Nano's explicit live go: one run on this repository, run by the operator, with the output reviewed before anything else.

## 7. Questions for Nano

1. **Q50:** may the draft of slices 1 and 2 be a code PR that is live-capable but not run live until you give the live go? Recommended: yes, as two small PRs.
2. **Bounds (§3):** a required `source_bundle` section with an HTTP `max_requests` budget that aborts, no defaults. Recommended: yes.
3. **Q48 (still open):** which repositories, the token scope, and who runs the first live run. Proposal only: this repo's Layer 2, a fine-grained read-only token (Metadata and Contents read) you create and put in the env var, run by you.
