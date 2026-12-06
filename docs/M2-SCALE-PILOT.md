# M2.5 — 300-repository discovery cost and recovery (#1027)

Harness and report for metadata discovery only (`sync`/`repos`). No repository code is cloned or analyzed (D22). Implementer evidence; independent acceptance is pending (D6, D31). The live result below was read from the operator's result files, not independently reproduced.

## Synthetic benchmark (no network, no token)

`cargo test -p portfolio-adapters --test scale_300` drives the real adapter, sync service and SQLite store against a deterministic in-process fake of one organization endpoint: 300 repositories, 3 pages of 100, per-page ETags, fault injection. `PI_SCALE_REPORT=<path>` writes the JSON report (hardware, dataset digest, crate version, per-run counters).

Run on 4 logical CPUs, Intel Xeon 2.1 GHz, Linux x86_64, `portfolio-adapters` 0.1.0, dataset rows SHA-256 `f17b8c3d…b683`:

| Scenario | Requests | 304 | Body bytes | New inputs | End state | Elapsed |
| --- | --- | --- | --- | --- | --- | --- |
| cold sync | 3 | 0 | 41,451 | 300 | complete | 55 ms |
| repeat, unchanged | 3 | 3 | 0 | 0 | complete | 40 ms |
| repeat, one repository changed | 3 | 2 | 13,853 | 1 | complete | 41 ms |
| page 2 dropped | 2 | 0 | 13,746 | 100 | stale (unavailable) | 17 ms |
| restart | 2 | 0 | 27,705 | 200 | complete | 38 ms |
| rate limit beyond bounded wait | 1 | 0 | 0 | 0 | stale (rate limited) | 2 ms |
| next run | 3 | 3 | 0 | 0 | complete | 34 ms |
| 403 on page 1 | 1 | 0 | 0 | 0 | stale (inaccessible) | 2 ms |

Reading it:
- A repeat sync does not make fewer requests (conditional requests still go out). It transfers no bodies, writes no new inputs and re-analyzes nothing; a one-repository change transfers one page and adds one input. Whether a 304 counts against GitHub's rate limit is not measured here.
- A restart resumes at the interrupted page; page 1 is not requested again. Totals after restart equal 300 inputs.
- Rate limit, 403 and a revoked grant never delete or empty retained evidence (asserted: 300 inputs remain). A revoked grant refuses the whole run.
- Elapsed time is in-process processing plus SQLite, not network latency. It says nothing about live speed.

## Live pilot result (2026-12-05, 50 repositories)

Run by the operator with the script as of `de2171d` (before the output guard below; it wrote into `OUT_DIR` directly) on a Linux x86_64 host (AMD Ryzen AI MAX+ 395) at `de2171d`, cap 50 owned `baileyrd` repositories (44 private, 2 forks, 1 archived), token Metadata: read. Error files empty; no token in any output.

| Run | Exit | Seconds | Complete | Pages | New inputs | Not modified |
| --- | --- | --- | --- | --- | --- | --- |
| cold | 0 | 16 | yes | 50 | 50 | 0 |
| repeat | 0 | 16 | yes | 50 | 0 | 50 |
| killed mid-run, restart | 0 | 16 | yes | 50 | 40 | 10 |

All pass criteria below are met: every endpoint complete, none stale or missing, 10 pages committed before the kill survived. Limits: 50 repositories, not 300 (the 300-scale evidence is the synthetic table); user-owned only; repeat took as long as cold because every request is still sent; seconds include `curl` start-up per request; request counts are not printed by the CLI.

## Live pilot (operator machine; needs `PI_GH_TOKEN`)

The agent cloud session cannot run this (D61). Token: fine-grained, **Metadata: read** only, set as an environment variable and never pasted, committed or logged. Needs `cargo`, `gh`, `python3`. Outputs name private repositories: keep them in this private boundary.

```
export PI_GH_TOKEN=...                                  # in your shell only
scripts/m2_scale_pilot.sh config 50  ~/pi-pilot         # allowlist: first 50 owned repos by ID
scripts/m2_scale_pilot.sh run        ~/pi-pilot         # cold, repeat, kill mid-run, restart
```

`config` creates `config.json` exclusively (`O_EXCL`): it fails on any existing path, including a dangling symlink, and when two invocations race only one wins. All files and directories are owner-only (`umask 077`) because they name private repositories. `run` never deletes or overwrites: every database and result file goes into a new `OUT_DIR/run-<UTC time>` directory (created without `-p`, so an existing one is an error), and `config.json` is only read. Results are printed with that path.

The cap `N` limits the **allowlist** (the repositories synced). Building it still has `gh api --paginate` read the metadata of *all* repositories you own, once, before the first N by ID are kept. Raise the cap (up to ~300) for the full pilot; nothing outside the allowlist is requested by the sync itself. Set `grant_revision` higher if the token or scope changes.

Send back `summary.txt`, `cold.json`, `repeat.json`, `restart.json` from the new `run-*` directory (no token appears in any of them).

Pass criteria:
- cold: exit 0 (or 2 with every stale endpoint named), `new_inputs` ≈ repositories reached.
- repeat: `new_inputs` 0 and `not_modified` equal to `committed_pages`.
- kill mid-run: restart finishes with exit 0 and `new_inputs` below cold's (committed pages survived), or the kill note says the run finished first.
- Inaccessible repositories are reported stale with a reason, never dropped.
Fail: a 401/grant abort, any token in output, a restart that repeats all pages, or silently missing repositories.

Limits: `committed_pages` is a lower bound on requests (retries are not counted); the pilot covers user-owned repositories only, not other organizations.
