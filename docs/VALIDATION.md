# Initial slice validation

Local validation on Rust 1.93.0: formatter, workspace/all-targets check, Clippy with warnings denied, 15 tests and diff whitespace checks pass. Tests are hermetic after dependency installation and do not call GitHub. Tests comprise 12 persistence/domain/evidence integration cases and 3 CLI cases including the full ingest/repeat/report/context flow.

Measured demo: 4 projects/repositories, 10 revision-pinned source artifacts, 5 curated capability observations, 1 overlap candidate. First import inserted=true; identical second import inserted=false. Context for Converge retains unknown lifecycle and missing historical details. No performance/scalability benchmark or duplicate-behavior validation was run.

See live PR Actions for hosted exact-head results and independent review. Local checks are not independent approval or permission to merge. No self-merge.

## M0.3 / Mill Board #1017 design verification

Base: main `7ac23eb6805776dacff4588f912b2019824aef56`, tree `5e42a21425b9680e76a702c79aadd693c90f251c`. The connected GitHub read supplied the exact 45 blobs; local Git SHA-1 checks and the reconstructed signed base commit/tree matched. Command-line cloning lacked GitHub authentication; publication uses the authorized connected GitHub interface. No credentials were copied.

Commands/results for the documentation, schema and example-only increment:

- `python3 -B /workspace/scratch/2ce9dd46a989/card1017-verify.py`: passed JSON Schema 2020-12 meta-validation and all four synthetic cases. The scratch checker uses the environment's existing `jsonschema` with an explicit RFC 3339 format checker; no application or Cargo dependency is added.
- Passed fixture ID/reference/endpoint checks, SHA-256 checks over synthetic UTF-8 raw content, temporal interval/cycle checks, exact synthetic decision selections/contexts, supersession and missingness. Passed repositoryless research, shared repositories, observed-plan/inference distinctions, unresolved conflicts and canonical-decision replacement scenarios. These checks do not authenticate a real owner or enforce production grants.
- Rejected 16 schema mutations and 13 cross-record mutations, including unknown version/fields, invalid timestamps, unsupported lifecycle, empty evidence, inferred claims without inputs, unapproved canonical choice, missing/mismatched approval, planned support used as implemented, dangling/duplicate IDs, invalid endpoints/digests/intervals and hierarchy/derivation/supersession cycles.
- Checked all local Markdown link targets in the six changed contract/architecture/status/roadmap documents. Confirmed the cited PR #3 merged the recorded exact head and hosted run 42680884185 succeeded for that head. `example://` locators identify synthetic evidence inside the new example; they are intentionally not claims about real external records.
- `git diff --check` and `git diff --cached --check`: passed before commit. Verify the final published tree and exact head for independent acceptance.

`cargo fmt --all -- --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` are inapplicable to the local design-only verification: no Rust source, manifests, lockfile, runtime fixture, source-read contract or storage behavior changes. They were not run locally. Fresh hosted validation and independent exact-head review remain coordinator gates; do not infer new-head CI from the prior #1016 run.

The semantic checks above inspect only these illustrative fixtures. M1 still must implement and test production identity, temporal query, source access/authority enforcement, migration and rollback obligations in the [design contract](../contracts/v1/IDENTITY-EVIDENCE.md). The scratch checker is execution evidence, not a shipped validator.

### PR #4 temporal-provenance correction

Independent review [6751523006](https://github.com/baileyrd/portfolio_intelligence/pull/4#issuecomment-6751523006) identified a P2 in head `2e5af6a540096527f4385dde044a0d780af06b3a`. The same branch corrects only the design: draft 2 requires decision/conflict recording times, conflict supersession records, explicit knowledge/effective visibility and exact canonical claim/decision effective-interval binding. Draft 1 is intentionally rejected by the revised illustrative schema. No runtime contract or stored snapshot changes.

`python3 -B /workspace/scratch/2ce9dd46a989/card1017-temporal-verify.py` passed the existing schema/four-case checks and 29 negative mutations, plus six additional schema and nine temporal/reference negative mutations. The fixture oracle checked November 3/4/5/6 knowledge cutoffs for a late-discovered approval, later conflict recognition and an appended resolution; half-open effective cutoffs; and unknown bounds retained as uncertain. It also checked no forward-time record references, correct conflict lineage and the canonical interval binding. All ten prior synthetic evidence records, including raw text/hashes, remain unchanged; two synthetic approval records were appended. The scratch oracle is a design-example check, not an M1 query or authority implementation.

Local Markdown references and whitespace checks passed. Local Rust checks remain inapplicable and were not run because this correction changes only design/schema/examples and continuity docs. Prior hosted results belong to the old head; the updated exact head requires fresh hosted CI and independent re-review. No self-approval, merge or Done transition is performed.
