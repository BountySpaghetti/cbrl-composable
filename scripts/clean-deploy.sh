#!/usr/bin/env bash
# Reproducible clean deployment of all four contracts.
#
#   1. moves any existing caatinga.artifacts.json aside (kept as a backup)
#   2. seeds an empty artifacts file (ctg deploy refuses to run without one)
#   3. builds every contract with ctg build
#   4. full-graph ctg deploy: dependsOn order + postDeploy wiring + read checks
#   5. a SECOND full ctg deploy: every contract must be skipped and every
#      wiring hook must replay cleanly (proves the hooks are idempotent)
#   6. ctg status --strict, ctg smoke, ctg doctor --network
#
# ctg deploy exits 0 even when wiring fails, so this script greps for the
# failure banner and stops on it.
#
# Prerequisite: a funded identity (default "cbrl-admin"):
#   stellar keys generate cbrl-admin --network testnet --fund
set -euo pipefail
cd "$(dirname "$0")/.."

SOURCE="${CAATINGA_SOURCE:-cbrl-admin}"
NETWORK="${CAATINGA_NETWORK:-testnet}"
export NODE_USE_ENV_PROXY="${NODE_USE_ENV_PROXY:-1}"

step() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

deploy_all() {
  local log expect_skipped="${1:-0}"
  log="$(mktemp)"
  npx ctg deploy --network "$NETWORK" --source "$SOURCE" 2>&1 | tee "$log"
  if grep -q "post-deploy wiring failed" "$log"; then
    echo "!! wiring failed (ctg deploy still exited 0) -- stopping" >&2
    exit 1
  fi
  grep -q "Wire complete" "$log" || { echo "!! no 'Wire complete' in deploy output" >&2; exit 1; }
  if [ "$expect_skipped" -gt 0 ]; then
    local skipped
    skipped="$(grep -c "\[skipped\]" "$log" || true)"
    [ "$skipped" -eq "$expect_skipped" ] || { echo "!! expected $expect_skipped skipped contracts, got $skipped" >&2; exit 1; }
  fi
}

step "1/6 back up and reset artifacts"
if [ -f caatinga.artifacts.json ]; then
  backup="caatinga.artifacts.$(date +%Y%m%d-%H%M%S).bak.json"
  mv caatinga.artifacts.json "$backup"
  echo "previous artifacts -> $backup"
fi
printf '{\n  "version": 2,\n  "project": "cbrl-composable",\n  "networks": {}\n}\n' > caatinga.artifacts.json

step "2/6 ctg build"
npx ctg build

step "3/6 full deploy #1: four contracts in dependsOn order, then ctg wire"
deploy_all

step "4/6 full deploy #2: all skipped, wiring replays cleanly"
deploy_all 4

step "5/6 ctg status --strict"
npx ctg status --network "$NETWORK" --strict

step "6/6 ctg smoke + ctg doctor"
npx ctg smoke --network "$NETWORK" --source "$SOURCE"
npx ctg doctor --network "$NETWORK"

step "clean deployment complete"
