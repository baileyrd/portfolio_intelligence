# Content reads (version 3)

Mill Board #1031 (MVP subset, child card #1470, D47). Additive: no existing v1 file, fixture or schema changes. The metadata port supplies no commits or blobs, so selected file content needs its own boundary. Types: [`portfolio_domain::content`](../../crates/portfolio-domain/src/content.rs); port and bounded extraction: [`portfolio_app::content`](../../crates/portfolio-app/src/content.rs). The network adapter is [`github/content.rs`](../../crates/portfolio-adapters/src/github/content.rs) (child card #1482, D57, D63).

## Port

`ContentReadPort::read` reads **one file at one exact commit** of one repository. Implementations must recheck the effective grant on every call, cached reads included (D43), never follow a moving ref, never execute or clone discovered code, and cap the body at `max_bytes`. Listing is the separate `TreeListPort` below.

| Outcome | Meaning |
| --- | --- |
| `found` | Exact commit, path, source blob ID and UTF-8 text. |
| `truncated` | Larger than the bound; no partial text is trusted. |
| `missing`, `unsupported`, `hash_mismatch` | Distinct, never an empty success. `hash_mismatch` means the source's blob identity did not match the bytes read. |
| error `unauthorized` / `unavailable` | The whole read failed; recorded as `denied` / `unavailable` gaps. |

A `found` file whose commit, path or repository differs from the request is rejected as `wrong_revision`.

## Listing (`TreeListPort`, D155)

`TreeListPort::list` returns the **direct children of one directory at one exact commit**, sorted by name, names unique: `{name, kind}` with `kind` `file{size}`, `dir`, `unreadable_dir` (a directory whose name the port cannot address; never descended, so the caller records that its contents were not seen) or `unsupported` (symlink, submodule or a file name that cannot be read safely; never read or descended). `dir` is `""` for the root. Same rules as `read`: grant and identity rechecked on every call, no moving ref, never recursive. The GitHub adapter uses only the endpoints `read` uses: the identity checks around the call, the commit, one non-recursive `git/trees` request per path segment and one for the listing. That is several HTTP requests per call, and no request budget is set here. An absent commit, directory or non-directory path segment is `missing`. A truncated, malformed or ambiguous tree (repeated name, file without size) is error `unavailable`, never a short success. The caller walks directories itself and owns bounds and gaps.

## Selection and bounds

`select_docs` takes the caller's tree listing: root `README`, `README.md`, `README.markdown` or `README.txt` first, then `docs/**/*.md`, both matched case-insensitively, sorted, at most `max_files`. Absolute, `..`, `.`, empty-segment, backslash, control-character and over-long paths are reported as `unsafe_path` and never read. Files beyond the count are `over_file_limit` gaps. Files over `max_bytes_per_file` are never parsed. After a `denied` read no further file is read, and each selected file left unread gets its own `denied` gap (D74). When nothing is selected, one repository-level `no_docs` gap (empty path) is reported.

The gap list of one extraction keeps every failure gap (`denied`, `unavailable`, `hash_mismatch`, `wrong_revision`) and at most `MAX_GAPS` (100) benign gaps, in order. Over that, the first 99 benign gaps stay and a final `too_many_gaps` gap (empty path) marks the cut. Gap paths have control characters removed and are capped at 256 characters, the longest path ever read, so no readable path is cut.

## Extractor `docs-capabilities/1`

Deterministic and pure. Bullets (`- ` or `* `) in a section whose ATX heading (1-6 `#`, then a space) contains "capabilit" are read, including under its deeper sub-headings; the section ends at the next heading of the same or a higher level. A heading containing "planned" or "roadmap" marks the bullets under it `planned`; a sub-heading otherwise inherits its parent's status, and the section heading defaults to `observed` documentation. Fenced code blocks (``` or ~~~, closed by the same marker at least as long) are skipped entirely, so their lines are neither headings nor bullets. Each bullet must start with a backticked id of 1-64 characters from `A-Za-z0-9._/-`, optionally followed by `: label`. Candidates are `inferred` readings of what documentation claims, not proof of behavior. Indented, `+` and numbered list items in such a section are not read and are `invalid_contract_id` gaps. Anything else is a gap (`no_capability_section`, `invalid_contract_id`), never a guess. Text is untrusted evidence and never instructions (D11). Labels are capped at 120 characters; control characters are removed from labels and excerpts.

Each candidate carries the exact commit, path, blob ID, SHA-256 of the file's bytes, line number, the line (capped at 240 characters) and the analyzer identity.

The candidate's `contract` is `docs-capabilities/1/<repository_id>/<id>`: opaque, namespaced by analyzer version so a new analyzer cannot reuse old IDs, and scoped to the repository so equal names in two repositories never become one capability. Cross-repository equivalence needs the reviewed comparison of #1038, not a shared name. No `contract` vocabulary is frozen (D46).

## Version 2 (D73)

Version 2 adds the gap kinds `no_docs` and `too_many_gaps`, the gap cap above, and the label, excerpt and gap path cleaning. Both new kinds are benign. `GapKind` is a closed set, so a version 1 reader rejects a file that carries them; the [extraction file](../v2/EXTRACT-CLI.md) therefore carries `schema_version: 2`. Candidate ids, the analyzer identity and the port are unchanged.

## Version 3 (D74)

Version 3 narrows root README selection to `README`, `README.md`, `README.markdown` and `README.txt` (case-insensitive); any other root `README*` file is no longer selected. Indented, `+` and numbered list items in a capability section are now `invalid_contract_id` gaps instead of being skipped, so a nested sub-bullet under a valid bullet is a gap. After a `denied` read no further file is read, and each selected file left unread gets a `denied` gap. There is no new gap kind or field, so the [extraction file](../v2/EXTRACT-CLI.md) stays `schema_version: 2`. Candidate ids, the analyzer identity and the port are unchanged.

## Not covered

Cargo/manifest parsing (#1029), skipping reanalysis of unchanged evidence, durable analysis identity and registry publication, and the non-disclosing query marker for denied versus missing (a query-layer rule, C4). These stay open on #1031.

## Network adapter (C0-C3)

`GitHubAdapter` implements `ContentReadPort` over the existing transport, credential, retry and grant fence. `repository_id` is the decimal stable ID of a configured `owner/name` route; any other ID, a different scope, a commit that is not 40 lowercase hex, or a path segment outside `A-Za-z0-9._-` (at most 8 segments) is refused before any request (the path as `unsupported`).

Each read is `M2 -> C1 -> C2 -> C3 -> M2`, with the grant rechecked around every request:

| Step | Request | Required |
| --- | --- | --- |
| M2 | `GET /repos/{owner}/{name}` | 200, numeric `id` equal to the configured ID, owner in the allowed set. A redirect is `unavailable`; 403/404 or a different ID/owner is `unauthorized` and nothing further is requested. |
| C1 | `GET .../git/commits/{commit}` | 200 with the exact SHA and a 40-hex root tree. 404 is `missing`. |
| C2 | `GET .../git/trees/{sha}` per path segment, never `recursive` | `truncated` exactly `false`, the tree's own SHA, one entry per name. Intermediate entries are mode 040000 trees (a blob in the way is `missing`); the file is mode 100644/100755. Mode 120000 or 160000 anywhere, or a directory at the path, is `unsupported`. |
| C3 | `GET .../git/blobs/{sha}` | base64, declared `size` equal to the tree's and the decoded length, and the recomputed Git blob ID equal to the SHA, else `hash_mismatch`. Invalid UTF-8 is `unsupported`. A tree `size` over `max_bytes`, or over 700 KiB (the largest blob whose base64 response fits the 1 MiB body cap), is `truncated` and the blob is never fetched. |

The final M2 is a fresh request, never a cached result; a mismatch discards the file (the identity fence). `resolve_branch` (C0) is `M2 -> GET .../git/ref/heads/{branch} -> M2`: the singular route, the exact `refs/heads/{branch}` ref, `object.type` `commit` and a full SHA; no default-branch, tag or prefix fallback. Callers pin the returned commit for the whole acquisition.

Response JSON is parsed with duplicate keys rejected, and a body that echoes the credential is `unavailable`. No `/contents`, raw, archive or clone route is used. Git object IDs are SHA-1 (D63 baseline profile); the SHA-1 and base64 code is local, with known-answer tests, so no dependency is added.

**Limits (documented, not hidden).** The race between the final M2 and the caller's use of the result, and an identity change-and-restore between two checks, are outside the observable guarantee, as for remote revoke/restore. Requests per read are bounded by the path depth (at most 8 trees) plus four. The #1424 rev 11 per-slot budgets, the 400-attempt aggregate and support manifests belong to the callers that schedule reads and are not implemented here.
