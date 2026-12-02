#!/usr/bin/env bash
# The live testnet story, start to finish. Run it right after
# scripts/clean-deploy.sh (it expects the oracle at v1).
#
#   A. borrow -> stake -> price drop -> liquidation, all cross-contract
#   B. in-place dependency upgrade: same oracle ID, new code; the vault's
#      code pin halts it until the admin re-pins
#   C. redeploy upgrade: new oracle ID; the vault silently keeps the old one
#      (ctg status stays green) until ctg wire re-points it
#
# Every contract ID comes from caatinga.artifacts.json via `ctg invoke`.
# Numeric and symbol args carry a leading backslash so Caatinga doesn't try
# to resolve them as identity aliases.
#
# Prerequisite: funded identities cbrl-admin, cbrl-alice, cbrl-bob.
set -euo pipefail
cd "$(dirname "$0")/.."

NETWORK="${CAATINGA_NETWORK:-testnet}"
ADMIN="${ADMIN:-cbrl-admin}"
export NODE_USE_ENV_PROXY="${NODE_USE_ENV_PROXY:-1}"

step() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

# Fresh, friendbot-funded borrowers every run, so the numbers below always
# hold (10,000 XLM each) and the script can be re-run.
RUN="$(date +%H%M%S)"
ALICE="cbrl-alice-$RUN"
BOB="cbrl-bob-$RUN"
step "0. fresh testnet users: $ALICE, $BOB"
for who in "$ALICE" "$BOB"; do
  stellar keys generate "$who" >/dev/null
  curl -sf "https://friendbot.stellar.org/?addr=$(stellar keys address "$who")" >/dev/null
  echo "$who = $(stellar keys address "$who") (funded)"
done
# ctg invoke <contract.method> <signer> -- args...
call() {
  local target="$1" signer="$2"; shift 2
  npx ctg invoke "$target" --network "$NETWORK" --source "$signer" "$@" 2>&1 |
    grep -v -e UNDICI -e trace-warnings
}
expect_fail() {
  if out="$(call "$@")"; then echo "$out"; echo "!! expected a failure" >&2; exit 1; fi
  echo "$out" | grep -E "Error\(|HostError" || echo "$out"
}
# set_price returns false (and changes nothing) if the timestamp isn't newer
# than the stored one, so check that the push was applied.
price() {
  sleep 1
  local out
  out="$(call oracle.set_price "$ADMIN" -- --caller "$ADMIN" --asset '\XLM' --price "\\$1" --timestamp "\\$(date +%s)")"
  echo "$out"
  grep -q "true" <<<"$out" || { echo "!! price push was not applied" >&2; exit 1; }
}
oracle_id() { node -e "console.log(require('./caatinga.artifacts.json').networks['$NETWORK'].contracts.oracle.contractId)"; }

version_out="$(call oracle.version "$ADMIN" --)"
if ! grep -q "^ℹ 1$" <<<"$version_out"; then
  echo "!! the oracle is not at version 1: run ./scripts/clean-deploy.sh first" >&2
  exit 1
fi

# amounts use 7 decimals: 10000000000 = 1000.0
step "A1. oracle: 1 XLM = 2.00 BRL"
price 20000000

step "A2. Alice locks 1000 XLM, borrows 1000 cBRL (one signature)"
call cdp_vault.deposit_and_borrow "$ALICE" -- --user "$ALICE" --collateral '\10000000000' --debt '\10000000000'

step "A3. Bob borrows 2000 cBRL and stakes it in the liquidation pool"
call cdp_vault.deposit_and_borrow "$BOB" -- --user "$BOB" --collateral '\50000000000' --debt '\20000000000'
call liquidation_pool.deposit "$BOB" -- --user "$BOB" --amount '\20000000000'

step "A4. XLM falls to 1.40 BRL: Alice drops from 200% to 140% (< 150%)"
call cdp_vault.collateral_ratio_bps "$ADMIN" -- --user "$ALICE"
price 14000000
call cdp_vault.collateral_ratio_bps "$ADMIN" -- --user "$ALICE"
call cdp_vault.is_liquidatable "$ADMIN" -- --user "$ALICE"

step "A5. a keeper liquidates Alice: pool burns 1000 cBRL, takes 1100 BRL of XLM, the rest goes back to Alice"
call liquidation_pool.liquidate "$ADMIN" -- --borrower "$ALICE"
call cdp_vault.position "$ADMIN" -- --user "$ALICE"
call liquidation_pool.reserves "$ADMIN" --
call stable_token.total_supply "$ADMIN" --

step "B1. in-place upgrade: ctg upgrade oracle (same contract ID, v2 code)"
call cdp_vault.pinned_oracle_hash "$ADMIN" --
ORACLE_V2=1 npx ctg upgrade oracle --network "$NETWORK" --source "$ADMIN" --generate 2>&1 | grep -v -e UNDICI -e trace-warnings
call oracle.version "$ADMIN" --
price 20000000

step "B2. the vault refuses the unreviewed oracle code: Error(Contract, #7) OracleCodeChanged"
expect_fail cdp_vault.deposit_and_borrow "$ALICE" -- --user "$ALICE" --collateral '\1000000000' --debt '\100000000'

step "B3. ctg status cannot see this (it never queries the chain)"
npx ctg status --network "$NETWORK" --strict

step "B4. admin reviews v2 and re-pins; borrowing resumes"
call cdp_vault.pin_current_oracle_code "$ADMIN" --
call cdp_vault.deposit_and_borrow "$ALICE" -- --user "$ALICE" --collateral '\1000000000' --debt '\100000000'

step "C1. redeploy upgrade: ctg deploy oracle --upgrade (NEW contract ID)"
ORACLE_V2=1 npx ctg deploy oracle --upgrade --network "$NETWORK" --source "$ADMIN" 2>&1 | grep -v -e UNDICI -e trace-warnings
echo "artifacts say oracle = $(oracle_id)"

step "C2. the vault still reads the OLD oracle, and ctg status is still green"
call cdp_vault.oracle "$ADMIN" --
npx ctg status --network "$NETWORK" --strict

step "C3. ctg wire re-points the vault (set_oracle + re-pin) and re-checks every edge"
npx ctg wire --network "$NETWORK" --source "$ADMIN" 2>&1 | grep -v -e UNDICI -e trace-warnings
call cdp_vault.oracle "$ADMIN" --

step "C4. the new oracle is live: seed a price, borrow through the re-wired graph"
price 20000000
call cdp_vault.deposit_and_borrow "$BOB" -- --user "$BOB" --collateral '\1000000000' --debt '\100000000'

step "final: ctg status --strict and ctg smoke"
npx ctg status --network "$NETWORK" --strict
npx ctg smoke --network "$NETWORK" --source "$ADMIN"
