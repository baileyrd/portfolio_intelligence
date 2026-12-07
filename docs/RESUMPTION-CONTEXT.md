# Project resumption context (M4.5, #1037)

`portfolio-cli resume INPUT_JSON` prints a context for one project from cited observations. Domain `continuity::resume` is pure; `portfolio_app::continuity::from_candidates` feeds decisions and requirements from [M4.4 candidates](KNOWLEDGE-CANDIDATES.md). Analyzer `resumption-context/1`. Golden fixtures: `fixtures/continuity/*.input.json` and `*.golden.json`.

## Input and output

Input carries `as_of`, staleness and dormancy thresholds in days, per-family source status (registry, activity, knowledge, memory, board) and observations: field, text, basis (observed / inferred / planned / owner_stated), a source cite (family + locator) and an optional evidence time. Fields: purpose, goals, implementation status, last meaningful activity, completed, unfinished, blockers, dependencies, decisions, next action.

Each field is exactly one of:
- `known`: items with merged citations (same normalized text from several sources is one item, strongest basis kept) and a `stale` flag when the evidence is older than the threshold; items without a time are not marked stale.
- `conflicting`: purpose, implementation status and next action allow one value; differing evidence lists every candidate and picks none.
- `no_evidence`: nothing established; nothing is invented.
- `source_unavailable`: nothing known and some sources could not be read, so absence proves nothing.

`dormancy` is an advisory hint from the newest `last_meaningful_activity` evidence: `recent`, `dormant`, `dormant_with_open_intent` (a blocker, unfinished work or next action is still on record, so not abandoned), `dormant_intent_unchecked` (old activity and nothing open found, but a source that could hold open intent was unavailable, so "none on record" is not claimed) or `unknown`. `last_push` (repository metadata) is shown but never counts as meaningful activity. Nothing is classified, retired or scheduled.

## Link material (D94)

`portfolio_app::continuity::from_links` turns already-derived link material into `dependencies` observations; it matches nothing itself. Inputs: `derive` link candidates ([GITHUB-DEVELOPMENT](../contracts/v1/GITHUB-DEVELOPMENT.md); `unverified_name_match` only) become `inferred`, `uncertain` observations citing `github:repository:ID` with fork and archived flags, plus shared-repository and multiple-repository flags recomputed from the visible links only, in the text; grant-visible registry relations and caller-supplied Board card links (`depends on`, `related to`, `child of`, cited by `board:card:N`) are `observed`. Only the project's own links are kept, and nothing is emitted unless the project, and for registry relations the target, is in the grant-visible entity list; a candidate also needs its repository entity (`repo-gh-ID`) and its project visible, so a hidden repository or project changes neither rows nor flags (D43, as `get_activity_candidates`). No new field, contract or version; README/doc cross-references, repository URL matching and live reads stay unbuilt. Fixture `fixtures/continuity/links.*.json`, tests `crates/portfolio-app/tests/continuity_links.rs`.

## Not built

Commit/release observations and richer link evidence. Gathering observations from live registry, activity, Mill Board and memory reads: callers build the input today. Board links are cited by locator only; no Board write exists. Exit code 1 and no stdout on bad input.

## Standing

Each observation has a `standing` (`current` by default, omitted from output when current): `historical` for expired, superseded or dormant memories, `uncertain` for conflicting or unknown ones. `from_candidates` derives it from the candidate's memory-state flags. Items with different standing are never merged, even with identical text, so an expired or superseded decision cannot read as a current one. Only current evidence counts toward a single-valued conflict or as open intent (blocker, unfinished work, next action) for the dormancy hint. Memory citations carry the service scope and exact revision (`scope/id@revision`) and document citations the scope and document digest (`scope/source:locator@sha256`), so identical ids from different scopes stay distinct. Each component is percent-escaped (`%`, `/`, `:`, `@`), so opaque ids containing those characters cannot make two different sources share one locator.
