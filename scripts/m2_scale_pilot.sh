#!/usr/bin/env bash
# #1027 (M2.5) bounded live pilot. Run on the operator's machine with PI_GH_TOKEN
# set in the environment (fine-grained, Metadata: read). The token is never
# printed, written or passed on a command line; this script only checks it is set.
#   scripts/m2_scale_pilot.sh config N OUT_DIR   write an allowlist config for the first N owned repos
#   scripts/m2_scale_pilot.sh run OUT_DIR        cold sync, repeat sync, interrupted sync, restart
# Needs: cargo, gh, python3. Output files hold repository names: keep them private.
set -euo pipefail
: "${PI_GH_TOKEN:?set PI_GH_TOKEN in the environment (never paste it into chat)}"
cmd=${1:?config|run}; shift
root=$(CDPATH= cd "$(dirname "$0")/.." >/dev/null && pwd)
cli="$root/target/release/portfolio-cli"

case $cmd in
config)
  n=${1:?N (repository cap, e.g. 50)}; out=${2:?OUT_DIR}; mkdir -p "$out"
  GH_TOKEN=$PI_GH_TOKEN gh api --paginate -X GET 'user/repos?affiliation=owner&per_page=100' |
    python3 -c '
import json, sys
n, path = int(sys.argv[1]), sys.argv[2]
rows, dec = [], json.JSONDecoder()
text = sys.stdin.read().strip()
while text:  # gh --paginate prints one JSON array per page
    page, end = dec.raw_decode(text); rows += page; text = text[end:].lstrip()
rows = sorted(rows, key=lambda r: r["id"])[:n]
low = lambda full: full.split("/")[0].lower() + "/" + full.split("/", 1)[1]  # adapter needs lowercase owners
owners = sorted({r["owner"]["login"].lower() for r in rows})
json.dump({"scope_id": "nano-github-pilot", "grant_revision": "1", "token_env": "PI_GH_TOKEN",
           "allowed_owners": owners, "repository_ids": [r["id"] for r in rows],
           "repositories": {low(r["full_name"]): r["id"] for r in rows}},
          open(path, "w"), indent=1)
print(f"{len(rows)} repositories from owners {owners}", file=sys.stderr)
' "$n" "$out/config.json"
  ;;
run)
  out=${1:?OUT_DIR}; cfg="$out/config.json"; [ -f "$cfg" ] || { echo "run config first" >&2; exit 1; }
  (cd "$root" && cargo build --release --locked -p portfolio-cli)
  db="$out/sync.sqlite"; rm -f "$db"
  step() { # name; exit 2 (stale/partial) is data, not failure
    local s=$SECONDS rc=0
    "$cli" sync "$cfg" "$db" >"$out/$1.json" 2>"$out/$1.err" || rc=$?
    echo "$1 exit=$rc seconds=$((SECONDS - s))" | tee -a "$out/summary.txt"
    [ "$rc" = 0 ] || [ "$rc" = 2 ] || { echo "fatal sync error in $1 (see $out/$1.err); stopping" >&2; exit 1; }
  }
  { echo "commit=$(git -C "$root" rev-parse HEAD)"; echo "date=$(date -u +%FT%TZ)"
    echo "os=$(uname -srm)"; echo "cpu=$( (lscpu 2>/dev/null | sed -n 's/^Model name: *//p'; sysctl -n machdep.cpu.brand_string 2>/dev/null) | head -1)"
    echo "repos=$(python3 -c 'import json,sys;print(len(json.load(open(sys.argv[1]))["repository_ids"]))' "$cfg")"
  } >"$out/summary.txt"
  step cold; step repeat
  # Interruption: kill a fresh sync mid-run, then rerun; committed pages must survive.
  rm -f "$db"; "$cli" sync "$cfg" "$db" >/dev/null 2>&1 & pid=$!
  sleep "${PI_PILOT_KILL_AFTER:-3}"; kill -9 "$pid" 2>/dev/null && echo "killed mid-run" | tee -a "$out/summary.txt" || echo "finished before kill (raise load or lower PI_PILOT_KILL_AFTER)" | tee -a "$out/summary.txt"
  wait "$pid" 2>/dev/null || true
  step restart
  "$cli" repos "$cfg" "$db" >"$out/repos.json"
  echo "done: send back $out/summary.txt and $out/{cold,repeat,restart}.json"
  ;;
*) echo "usage: $0 config N OUT_DIR | run OUT_DIR" >&2; exit 1;;
esac
