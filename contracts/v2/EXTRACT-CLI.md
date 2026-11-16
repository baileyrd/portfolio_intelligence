# Extract command (extraction file version 2)

Mill Board #1483 (child of #1031), scope default D71. `portfolio-cli extract CONFIG_JSON OUTPUT_JSON` reads the configured files of the configured repositories through the content-read adapter ([CONTENT-READS.md](../v1/CONTENT-READS.md#network-adapter-c0-c3)) and writes the extraction file that [`publish`](PUBLISH-CLI.md) reads, so no file is edited by hand. The registry contracts and every endpoint are unchanged.

## Configuration

`CONFIG_JSON` is the sync configuration plus an optional `content` object keyed by an `owner/name` route that is also in `repositories`:

```json
"content": {"acme/tool": {"branch": "main", "paths": ["README.md", "docs/ARCH.md"], "max_files": 8, "max_bytes_per_file": 65536}}
```

All four keys are required and unknown keys are rejected: a bound has no default, and the operator lists the exact files (no directory discovery, D63). `select_docs` still filters the list, so unsafe or surplus paths become gaps. A config with no `content` section, a route missing from `repositories`, an unsafe branch name, or any other config error exits 1 before any request and writes nothing (D72).

## Behaviour

Per route, in route order: resolve the branch once (C0) and pin that commit for every read of the route; read each selected file at the pinned commit; extract candidates (`docs-capabilities/1`). A branch that cannot be resolved becomes one `denied` or `unavailable` gap (path `refs/heads/{branch}`) and the route is skipped. The output is `{schema_version, retrieved_at, candidates, gaps}` with `schema_version` `2` (D73) and `gaps` as `[repository_id, gap]` pairs, `repository_id` being the decimal stable ID. It is written to `OUTPUT_JSON.partial` and renamed, so `publish` never reads a partial file.

Stdout is `{schema_version, complete, pinned_commits, candidates, gaps}` with `schema_version` `2`; it never contains the token.

## Exit status

0 when every read produced content or a benign gap (`missing`, `truncated`, `unsupported`, `unsafe_path`, `over_file_limit`, `no_capability_section`, `invalid_contract_id`, `no_docs`, `too_many_gaps`). 2 when any gap is `denied`, `unavailable`, `hash_mismatch` or `wrong_revision`; the file is still written and lists every such failure gap, since only benign gaps are capped ([CONTENT-READS.md](../v1/CONTENT-READS.md#selection-and-bounds)). 1 on error, with no output file. A 401 is an error, not a gap: the token was rejected, so the run stops at once, sends no further request and writes no file (D45, D72). A 403, 404 or identity mismatch stays a per-route `denied` gap and the run continues.

## Not covered

Live GitHub (#1425, separately authorized), per-slot request budgets and support manifests (rev 11), and a combined sync, extract and publish command. A pinned commit is recorded only in the report and in each candidate's evidence.
