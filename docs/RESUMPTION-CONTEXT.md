# Project resumption context (M4.5, #1037)

`portfolio-cli resume INPUT_JSON` prints a context for one project from cited observations. Domain `continuity::resume` is pure; `portfolio_app::continuity::from_candidates` feeds decisions and requirements from [M4.4 candidates](KNOWLEDGE-CANDIDATES.md). Analyzer `resumption-context/1`. Golden fixtures: `fixtures/continuity/*.input.json` and `*.golden.json`.

## Input and output

Input carries `as_of`, staleness and dormancy thresholds in days, per-family source status (registry, activity, knowledge, memory, board) and observations: field, text, basis (observed / inferred / planned / owner_stated), a source cite (family + locator) and an optional evidence time. Fields: purpose, goals, implementation status, last meaningful activity, completed, unfinished, blockers, dependencies, decisions, next action.

Each field is exactly one of:
- `known`: items with merged citations (same normalized text from several sources is one item, strongest basis kept) and a `stale` flag when the evidence is older than the threshold; items without a time are not marked stale.
- `conflicting`: purpose, implementation status and next action allow one value; differing evidence lists every candidate and picks none.
- `no_evidence`: nothing established; nothing is invented.
- `source_unavailable`: nothing known and some sources could not be read, so absence proves nothing.

`dormancy` is an advisory hint from the newest `last_meaningful_activity` evidence: `recent`, `dormant`, `dormant_with_open_intent` (a blocker, unfinished work or next action is still on record, so not abandoned) or `unknown`. `last_push` (repository metadata) is shown but never counts as meaningful activity. Nothing is classified, retired or scheduled.

## Not built

Gathering observations from live registry, activity, Mill Board and memory reads: callers build the input today. Board links are cited by locator only; no Board write exists. Exit code 1 and no stdout on bad input.

## Standing

Each observation has a `standing` (`current` by default, omitted from output when current): `historical` for expired, superseded or dormant memories, `uncertain` for conflicting or unknown ones. `from_candidates` derives it from the candidate's memory-state flags. Items with different standing are never merged, even with identical text, so an expired or superseded decision cannot read as a current one. Only current evidence counts toward a single-valued conflict or as open intent (blocker, unfinished work, next action) for the dormancy hint. Memory citations carry the service scope and exact revision (`scope/id@revision`) and document citations the scope and document digest (`scope/source:locator@sha256`), so identical ids from different scopes stay distinct. Each component is percent-escaped (`%`, `/`, `:`, `@`), so opaque ids containing those characters cannot make two different sources share one locator.
