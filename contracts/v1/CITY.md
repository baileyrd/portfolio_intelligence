# City view projection (`portfolio-city-v2`)

> **Paused (D103).** The city view was an experiment; no further city work is planned. What shipped stays as merged. See [docs/UI-PROPOSAL.md](../../docs/UI-PROPOSAL.md).

Mill Board #1480 (child of #1048), decisions D62, D64–D67, D69, D70. A read-only projection of retained GitHub sync history, drawn by the static page in `web/city/` as a 3D city: one building per repository. Additive: source-read major 1, `github-sync-v3`, the sync database schema and every existing contract are unchanged.

## Document

`portfolio-cli city CONFIG DATABASE [ACTIVITY_JSON]` prints one JSON document. With an [activity snapshot](GITHUB-ACTIVITY.md) taken under the same scope and grant, pull request, issue and author fields are filled; a snapshot from another binding is rejected. Arguments, binding, token handling and failure behaviour are those of [`repos`](GITHUB-SYNC.md#live-runtime-first-connected-slice): exit 1 with no JSON on a missing database, token or invalid config. The command only reads.

| Field | Meaning |
|---|---|
| `schema_version` | `2` |
| `contract` | `portfolio-city-v2` |
| `generated_at` | RFC 3339 time the document was produced; the page measures push age against it |
| `activity_generated_at` | `generated_at` of the merged activity snapshot; null when none was given |
| `note` | Human-readable caveat |
| `repositories` | Buildings, ordered by stable GitHub ID |

Each repository: `id`, `full_name`, `private`, `archived`, `fork`, `retrieved_at` (metadata sync time, as in `repos`), plus the activity fields below.

| Activity field | Type | Source today |
|---|---|---|
| `pushed_at` | string or null | `pushed_at` of the newest retained row; null when absent, not a string or not an RFC 3339 time; the page also treats an unreadable time as not observed |
| `activity_retrieved_at` | string or null | when the activity snapshot read this repository (`retrieved_at` there); null exactly when `open_pr_count` is |
| `open_pr_count` | integer or null | activity snapshot; null without one or when the repository was unavailable |
| `open_issue_count` | integer or null | activity snapshot, as above |
| `ci_state` | `passing`, `failing`, `pending` or null | activity snapshot: check runs on the default branch head; null when there are none or they are unreadable or unknown |
| `review` | `{awaiting_review, changes_requested, approved}` or null | activity snapshot: open pull requests by latest review, not GitHub's review decision |
| `authors` | list of `{login, account_type, open_pr_count}` or null | activity snapshot |

## Rules

- **null means not observed, never zero.** Every activity field is always present; consumers must not treat null as empty. The page draws such a repository as an outline and prints "not observed".
- `open_issue_count` is never GitHub's `open_issues_count`, which also counts pull requests.
- `pushed_at` is metadata, not evidence of development activity; age shown from it is observed inactivity, never abandonment or a lifecycle state (D10).
- `authors` carries the observed login and account type only. No agent identity is inferred from branch names, trailers or bodies (Q19).
- Like `repos`, this is authorized history under the current scope and grant, not a current inventory. A repository missing here may be unsynced, hidden or deleted.
- **Activity carries its own time (D10, D70).** Activity counts are dated by `activity_retrieved_at` and `activity_generated_at`, never by `generated_at` or the metadata `retrieved_at`: an older snapshot merged after a newer sync stays recognisably older.
- Unknown fields and unknown `ci_state` values are rejected by the Rust types (`deny_unknown_fields`). A breaking change needs a new contract identifier.

## Versions

`portfolio-city-v2` (D70) adds `activity_generated_at` and `activity_retrieved_at` to v1 and changes nothing else. The Rust types emit and accept v2 only; a v1 document is not read by them (D21). The page still opens a v1 document, showing both activity times as not observed.

## Page

`web/city/index.html` is one static file plus the vendored `three.min.js`. No server, build step, package manager or CDN; it opens by double-click and reads a document through a file picker or drag-and-drop. Served over HTTP beside a `city.json`, it loads that file. It makes no other request and renders all document text as text, never as markup.

Encoding (a night skyline): one floor per open pull request; footprint = open issues; window and parapet colour = CI state; share of lit windows = how recently the repository was pushed; blue beacon on a mast = pull requests awaiting review; empty outlined lot = activity not observed; districts = owners. Window patterns are seeded by repository ID, so a building looks the same on every load. The view orbits slowly until first interaction, and not at all under `prefers-reduced-motion`. Built for zooming: windows are drawn analytically in the fragment shader, so their edges stay sharp at any distance; the canvas renders at full device resolution with up to 2x supersampling inside a 16-megapixel budget that shrinks only when frames get slow; text is rasterised large with mipmaps and anisotropic filtering; the wheel zooms toward the cursor, and repository names appear over nearby buildings. Default filter "active only" keeps repositories with open pull requests or issues, a push within 30 days of `generated_at`, or an unobserved push time; archived repositories are hidden unless requested. The left-hand list carries the same data for keyboard use. The header shows the document and activity snapshot times; the detail panel shows a repository's activity read time apart from its metadata sync time.

**Vendored dependency (D62).** three.js 0.160.1 `build/three.min.js`, unmodified, with SHA-256, upstream tarball URL and integrity in `web/city/CHECKSUMS` and the MIT licence in `web/city/THREE-LICENSE`. `crates/portfolio-cli/tests/web_city.rs` recomputes the hash and fails on any other script source. 0.160.1 is pinned because it is the last release shipping a single classic-script build: later releases are ES modules split across files, which browsers refuse to load from `file://` and which would break both "one file" and "no server". Upgrading means either serving the directory over loopback or revisiting D62.

## Example and tests

[`examples/city.json`](examples/city.json) is synthetic (no real repository or account) and exercises every state, including unobserved activity. `crates/portfolio-app/tests/city_view.rs` covers newest-version selection, unobserved fields, the combined issue count never being copied, malformed rows failing closed, the example round-tripping through the types, and rejection of unknown fields and states. `crates/portfolio-app/tests/activity.rs` checks that merged activity keeps its own observation times apart from metadata and generation times. `crates/portfolio-cli/tests/live.rs` covers the command through the real binary.

## Not in this slice

Live GitHub access; automated browser tests of the page (checked by hand in headless Chrome against the example); any write, classification or recommendation.
