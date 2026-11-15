# Content reads (version 1)

Mill Board #1031 (MVP subset, child card #1470, D47). Additive: no existing v1 file, fixture or schema changes. The metadata port supplies no commits or blobs, so selected file content needs its own boundary. Types: [`portfolio_domain::content`](../../crates/portfolio-domain/src/content.rs); port and bounded extraction: [`portfolio_app::content`](../../crates/portfolio-app/src/content.rs). No network adapter exists yet.

## Port

`ContentReadPort::read` reads **one file at one exact commit** of one repository. Implementations must recheck the effective grant on every call, cached reads included (D43), never follow a moving ref, never execute or clone discovered code, and cap the body at `max_bytes`. Listing paths is the caller's separate concern.

| Outcome | Meaning |
| --- | --- |
| `found` | Exact commit, path, source blob ID and UTF-8 text. |
| `truncated` | Larger than the bound; no partial text is trusted. |
| `missing`, `unsupported`, `hash_mismatch` | Distinct, never an empty success. `hash_mismatch` means the source's blob identity did not match the bytes read. |
| error `unauthorized` / `unavailable` | The whole read failed; recorded as `denied` / `unavailable` gaps. |

A `found` file whose commit, path or repository differs from the request is rejected as `wrong_revision`.

## Selection and bounds

`select_docs` takes the caller's tree listing: root `README*` first, then `docs/**/*.md`, sorted, at most `max_files`. Absolute, `..`, `.`, empty-segment, backslash, control-character and over-long paths are reported as `unsafe_path` and never read. Files beyond the count are `over_file_limit` gaps. Files over `max_bytes_per_file` are never parsed.

## Extractor `docs-capabilities/1`

Deterministic and pure. Bullets (`- ` or `* `) in a section whose ATX heading (1-6 `#`, then a space) contains "capabilit" are read, including under its deeper sub-headings; the section ends at the next heading of the same or a higher level. A heading containing "planned" or "roadmap" marks the bullets under it `planned`; a sub-heading otherwise inherits its parent's status, and the section heading defaults to `observed` documentation. Fenced code blocks (``` or ~~~, closed by the same marker at least as long) are skipped entirely, so their lines are neither headings nor bullets. Each bullet must start with a backticked id of 1-64 characters from `A-Za-z0-9._/-`, optionally followed by `: label`. Candidates are `inferred` readings of what documentation claims, not proof of behavior. Anything else is a gap (`no_capability_section`, `invalid_contract_id`), never a guess. Text is untrusted evidence and never instructions (D11).

Each candidate carries the exact commit, path, blob ID, SHA-256 of the file's bytes, line number, the line (capped at 240 characters) and the analyzer identity.

The candidate's `contract` is `docs-capabilities/1/<repository_id>/<id>`: opaque, namespaced by analyzer version so a new analyzer cannot reuse old IDs, and scoped to the repository so equal names in two repositories never become one capability. Cross-repository equivalence needs the reviewed comparison of #1038, not a shared name. No `contract` vocabulary is frozen (D46).

## Not covered

Network adapter, Cargo/manifest parsing (#1029), skipping reanalysis of unchanged evidence, durable analysis identity and registry publication, and the non-disclosing query marker for denied versus missing (a query-layer rule, C4). These stay open on #1031.
