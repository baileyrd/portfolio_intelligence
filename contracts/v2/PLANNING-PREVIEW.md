# portfolio-planning-preview-v1 (#1049)

`portfolio-cli plan-preview DATABASE REGISTRY_ID POLICY_JSON SELECTION_JSON BOARD_JSON`

**Preview only (D1/D9/D19).** The board port (`BoardRead`) has one read method, so create, claim, move
and schedule cannot be expressed. Output carries `actions_taken: []` and a note that any external write
needs separate explicit owner authorization. `BOARD_JSON` is a card export, an array of
`{number,title,project,column}`; a missing or unreadable file is an unavailable board, never an empty one.

`SELECTION_JSON` (unknown fields refused): the owner's explicit choice of one `recommend_next_action`
row: `project`, `key` (the row's `key`), `snapshot` (from the answer it was read from), `board_project`,
`knowledge`, `effective`, `stale_before`.

Outcomes (`outcome`): `not_found` (row gone, project hidden or unknown: one identical answer),
`stale` (the answer's snapshot changed; reread and reselect), `existing` (a card in `board_project`
matches by normalized title (which carries the row key and project id) or by whole-word row key plus project id; no proposal), `proposed` (title, body,
acceptance, `related_cards` as candidate dependencies for a human to confirm, `registry_basis` with row
evidence and snapshot, and a Codex prompt). `board` is `checked`, `unavailable` (the proposal is shown but
duplicates were not ruled out: do not create it) or `not_consulted`. Cards of another board project never
match and never appear. Grant and snapshot are rechecked on every call.
