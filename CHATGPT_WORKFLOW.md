# ChatGPT–Codex workflow

Current main, AGENTS.md and docs/PROJECT-STATUS.md are the resume route. Inspect changes since recorded checkpoints and open PRs before selecting work.

The owner coordinates priorities and authorizes foundation/decisions. ChatGPT inspects the repository and writes bounded implementation prompts; Codex implements, validates and commits. Explicit owner instructions to execute take precedence over the default planning handoff; the initial bootstrap was directly authorized.

For `next`, inspect current main and active PRs, then return one self-contained Codex prompt with objective, authorities, allowed files, invariants, tests, exact validation and completion report. Do not implement during that planning step or start competing work with an active PR.

For `PR created` or `branch updated`, the reviewer examines exact head, full diff, authorities, tests, threads and head-specific CI. The implementer never independently approves or merges their own work. Corrections go in one consolidated @codex comment on the same PR when authorized, instructing it to update that branch without a replacement PR. Otherwise provide the exact comment for the owner to paste. Restart review when head changes.

Merge requires independent approval, current exact-head successful CI and explicit authority; never infer it from older results. Distinguish infrastructure/account failures from code failures. After merge update factual status/checkpoints. A fresh conversation reads this file, AGENTS.md and docs/PROJECT-STATUS.md from current main and inspects active work.
