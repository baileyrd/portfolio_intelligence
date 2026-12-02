# Initiative and decision candidates (M4.4, #1036)

Advisory extraction over imported documents ([KNOWLEDGE-IMPORT.md](KNOWLEDGE-IMPORT.md)) and retrieved memories ([REMIND-ME-RETRIEVAL.md](REMIND-ME-RETRIEVAL.md)). Analyzer `initiative-candidates/1`; deterministic, no model, no new dependency.

- **Cues** (first match wins; no cue, no candidate): decision (`decision:`, "we decided"), requirement (`requirement:`, " must "), research, project, idea ("what if", "should we", "let's"). Each candidate keeps the exact line and a locator (`message:<id>/<role>#<line>`, `L<n>#<line>`) or memory id and revision.
- **Stance** keeps proposals apart from decisions: `owner_stated` (human-written decision memory), `user_statement`, `proposal` (assistant or model text), `unattributed`. None means owner *approval*; approval needs an explicit record elsewhere.
- **Flags** for reviewers: `repeated`, `conflicting`, `superseded`, `expired`, `dormant` and `unknown_status` (from memory state; an expired, dormant or unrecognised memory is never presented as active), `never_established` (only proposals back an idea/project/requirement), `ambiguous_ownership` (one name, several stances).
- **Links**: an existing registry id is attached only when its name equals the candidate's normalized name. Nothing creates, classifies, merges or retires a project; repeated names are listed in `groups`, never combined.
- Redacted memories yield no candidates. Output order and ids are stable.

Limits: cue matching is literal and English-only; it misses unmarked intent by design (missing is not guessed).

## Grants

`extract` takes an `EvidenceGrant` and drops every document, memory and registry entity the current grant does not allow before linking, grouping or flagging. A revoked source therefore leaves no candidate, no entity link and no repetition or ownership trace. There is deliberately no allow-all implementation outside tests; callers must state what they may read.
