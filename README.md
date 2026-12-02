# cBRL: a composable stablecoin protocol, deployed and wired by Caatinga

![Network](https://img.shields.io/badge/network-Stellar%20testnet-7B2FFE)
![Contracts](https://img.shields.io/badge/contracts-4-3b82f6)
![Tests](https://img.shields.io/badge/tests-21%20passing-34D399)
![Caatinga](https://img.shields.io/badge/caatinga-3.14.0-orange)

**cBRL** is a Brazilian-real stablecoin made of four Soroban contracts that
call each other. You lock XLM in a vault and borrow cBRL against it. If the
XLM price falls too far, a liquidation pool repays your debt with staked
cBRL and takes your XLM. Built for the
[GrantFox × NearX Caatinga Bounties](https://bounties.grantfox.xyz/events/caatinga-bounties),
**Multi-Contract & Composable DeFi** lane.

[Caatinga](https://github.com/Dione-b/caatinga) deploys all four contracts in
dependency order, wires them together after deploy with `ctg wire`, and
records every contract ID and upgrade in versioned artifacts. Every
cross-contract call was exercised on real testnet; the full logs are in
[`docs/evidence/`](docs/evidence/).

| Contract | Job | Testnet ID |
|---|---|---|
| `oracle` | Publishes the XLM/BRL price | `CD3ELULPQT4A3N4ZM4ZPCBOJTQIFSZ4K7UEVNHH7VIE2ZAGIU3IZOVIY` |
| `stable_token` | The cBRL token; only the vault can mint | `CBCZIDAFOO5RQ2B3A6JXQXIUTHJ23ZVZBYIC36JUDKELDGJ7EKIS3EYL` |
| `cdp_vault` | Holds XLM collateral, issues cBRL at a 150% minimum ratio | `CBVWMNNXCSU3FZGOIR6QMJJBBDMV6DPV3MEH2INJTL7SGF4DSZYLUAAX` |
| `liquidation_pool` | Stakes cBRL, liquidates unsafe positions | `CA4BRQU3X5LRSQCRGOD6UQDOR3ZDI4KHWD2GZJZPYLV6C2TUWE2TJZMD` |

All four IDs come from [`caatinga.artifacts.json`](caatinga.artifacts.json).
The oracle's entry also records its two upgrades during the demo: one in
place, one redeploy.

## Bounty checklist

| Requirement | Where |
|---|---|
| At least 3 contracts with real cross-contract calls | 4 contracts; every user action crosses at least two of them: [Runtime calls](#runtime-calls) |
| Deployment order and wiring defined in the Caatinga config | `dependsOn` + `postDeploy` + `postDeployRead` in [`caatinga.config.ts`](caatinga.config.ts) |
| Multi-contract deployment and `ctg wire` | One `ctg deploy` deploys all four and runs the wiring; `ctg wire` re-points the graph after a redeploy ([demo C3](docs/evidence/demo.log)) |
| Tests covering cross-contract authorization | 19 integration tests against the real contracts: [Tests](#tests) |
| Composability risks, incl. dependency upgrades and reentrancy | [`docs/composability-risks.md`](docs/composability-risks.md) |
| Architecture diagram | [Below](#how-caatinga-deploys-and-wires-it), sources in [`docs/diagrams/`](docs/diagrams/) |
| `caatinga.config.ts` and generated artifacts | [`caatinga.config.ts`](caatinga.config.ts), [`caatinga.artifacts.json`](caatinga.artifacts.json), [`bindings/`](bindings/) |
| Reproducible clean deployment | [`scripts/clean-deploy.sh`](scripts/clean-deploy.sh), [log](docs/evidence/clean-deploy.log) |
| Testnet demo with consistent `ctg status` | [`scripts/demo.sh`](scripts/demo.sh), [log](docs/evidence/demo.log) |
| Demo video (max 3 min) | Linked in the submission |
| Caatinga friction log | [`docs/caatinga-friction-log.md`](docs/caatinga-friction-log.md): 9 items, including a bug that breaks contract-ID wiring |

## How Caatinga deploys and wires it

![Deploy and wire graph](docs/diagrams/deploy.png)

Solid arrows are `dependsOn`: Caatinga deploys `oracle` and `stable_token`
first, then `cdp_vault` (its constructor gets their IDs through
`${contracts.X.contractId}`), then `liquidation_pool`.

Two references point the other way:
- the token must know the vault, its only minter;
- the vault must know the pool, its only liquidator.

A dependency graph can't contain a cycle, so these two orange edges are set
after deploy by `postDeploy` hooks, which is what `ctg wire` runs. Six
`postDeployRead` checks then read every edge back on-chain and fail the
wiring if any is wrong.

Every hook overwrites rather than initializes, because Caatinga replays all
hooks on every full `ctg deploy`. `scripts/clean-deploy.sh` proves this by
deploying twice: the second run skips all four contracts and replays the
wiring cleanly.

## Runtime calls

![Runtime call graph](docs/diagrams/calls.png)

| Action | Call path | What authorizes each step |
|---|---|---|
| Borrow | user → `cdp_vault.deposit_and_borrow` → `oracle.get_price`, `xlm.transfer(user → vault)`, `stable_token.mint(user)` | The user signs **one** tree: the vault call plus the nested XLM transfer. The mint needs no signature: the vault is the direct caller and the token's minter. |
| Repay | user → `cdp_vault.repay_and_withdraw` → `stable_token.burn(user)`, `xlm.transfer(vault → user)` | User signs the vault call plus the nested burn |
| Stake | user → `liquidation_pool.deposit` → `stable_token.transfer(user → pool)` | User signs the pool call plus the nested transfer |
| Liquidate | keeper → `liquidation_pool.liquidate` → `cdp_vault.liquidate` → `oracle.get_price`, `stable_token.burn(pool)`, `xlm.transfer(vault → pool)` | Nobody signs anything. The vault accepts the pool as its direct caller. The burn is two calls away from the pool, so the pool pre-authorizes exactly that one burn ([diagram](docs/diagrams/liquidation-auth.png)). |

The pool's pre-authorization is the most interesting authorization in the
project. When the pool calls the vault and the vault burns cBRL *from the
pool*, the token asks for the pool's authority. But the pool isn't the
token's direct caller, so Soroban doesn't grant it automatically. Right
before calling the vault, the pool grants exactly one
`burn(pool, debt)` with `authorize_as_current_contract`. The test
`liquidation_without_pre_authorized_burn_fails` shows a pool without that
line being refused by the host.

The vault also checks the oracle's **code**, not just its address. It pins
the oracle's WASM hash on-chain (`pin_current_oracle_code`). If the oracle
is upgraded, the vault refuses to price anything until the admin reviews
the new code and re-pins.

## Live on testnet

[`docs/evidence/demo.log`](docs/evidence/demo.log) is one unedited run of
[`scripts/demo.sh`](scripts/demo.sh) against the contracts above:

| Step | What happened |
|---|---|
| A2 | Alice locks 1,000 XLM and borrows 1,000 cBRL with one signature |
| A3 | Bob borrows 2,000 cBRL and stakes it in the pool |
| A4 | XLM falls from 2.00 to 1.40 BRL; Alice's ratio drops from 200% to 140% |
| A5 | A keeper liquidates Alice: the pool burns 1,000 cBRL and receives 1,000 XLM; supply drops to 2,000 |
| B1–B2 | `ctg upgrade oracle` swaps in new oracle code under the same ID. The vault refuses with `Error(Contract, #7)` OracleCodeChanged. |
| B3 | `ctg status --strict` still shows everything green, because status never checks the chain |
| B4 | The admin re-pins the reviewed code and borrowing resumes |
| C1–C2 | `ctg deploy oracle --upgrade` gives the oracle a **new** ID. The vault keeps reading the old one, and status is still green. |
| C3–C4 | `ctg wire` re-points the vault, the read checks pass, and Bob borrows through the new oracle |

## Reproduce it

You need Node 22+, Rust with the `wasm32v1-none` target, and the Stellar
CLI.

```bash
git clone https://github.com/zeemscript/cbrl-composable && cd cbrl-composable
```

```bash
npm install
```

```bash
make test
```

```bash
stellar keys generate cbrl-admin --network testnet --fund
```

```bash
./scripts/clean-deploy.sh
```

```bash
./scripts/demo.sh
```

- **`make test`** builds both oracle WASMs and runs all 21 tests. It needs
  no network.
- **`clean-deploy.sh`** moves any existing `caatinga.artifacts.json` aside
  and deploys four new contracts. It wires them, deploys a second time to
  prove the wiring replays safely, then runs `ctg status --strict`,
  `ctg smoke` and `ctg doctor`. Because `ctg deploy` exits 0 even when
  wiring fails, the script checks the output and stops itself.
- **`demo.sh`** creates two fresh friendbot-funded borrowers and runs steps
  A to C above. Run it right after a clean deploy.

To use a different signer, set `CAATINGA_SOURCE`.

## Tests

`make test` runs 21 tests. Nineteen are integration tests in
[`tests/integration`](tests/integration/src/lib.rs). They deploy the real
contracts, plus the real oracle WASM where its code identity matters. The
authorization tests check exact auth trees, or run with no auth mocking at
all, so every contract-to-contract step has to be authorized by the Soroban
host itself.

| Test | What it proves |
|---|---|
| `borrow_auth_tree_is_vault_call_plus_nested_xlm_transfer_only` | The user's signature covers exactly the vault call plus the XLM transfer, and the mint needs none |
| `borrow_fails_when_user_signs_root_but_not_nested_transfer` | Signing only the top call is not enough |
| `mint_through_vault_needs_no_vault_signature` | A contract's authority as direct caller is automatic |
| `attacker_cannot_borrow_against_or_withdraw_victims_position` | One user can't act on another's position |
| `only_the_wired_vault_can_mint` | Not the admin, not anyone: only the wired minter |
| `vault_liquidate_rejects_anyone_but_the_wired_pool` | Users and unwired contracts can't liquidate |
| `liquidation_without_pre_authorized_burn_fails` | The two-hop burn needs `authorize_as_current_contract` (checked against the host's own error message) |
| `full_liquidation_succeeds_with_no_auth_mocking` | The whole liquidation works with zero signatures |
| `wiring_and_upgrades_are_admin_only` | Every setter and every `upgrade` rejects non-admins |
| `wiring_hooks_are_safe_to_replay` | Running the wiring three times changes nothing |
| `reentrant_oracle_is_blocked_by_the_host` | A malicious oracle calling back into the vault fails with `Error(Context, InvalidAction)` |
| `stale_price_halts_borrowing` | Prices older than an hour are refused |
| `in_place_oracle_upgrade_keeps_vault_working` | Same ID and same prices after an in-place upgrade |
| `pinned_oracle_code_change_halts_vault_until_repinned` | Upgraded oracle code halts the vault until it is re-pinned |
| `redeployed_oracle_is_ignored_until_rewired` | A redeployed oracle is ignored until `set_oracle`, which `ctg wire` runs |

The other four integration tests cover the minimum ratio, repay round
trips, healthy-position protection and pool coverage; the last two of the
21 are oracle unit tests. We also checked the two key liquidation tests by
deleting the pool's `authorize_as_current_contract` line: they failed, and
restoring the line fixed them.

## Docs

- [`docs/composability-risks.md`](docs/composability-risks.md): every trust
  edge between the contracts, dependency upgrades (both kinds), reentrancy,
  wiring windows, and oracle and economic risks.
- [`docs/caatinga-friction-log.md`](docs/caatinga-friction-log.md): nine
  findings with reproductions. Highlights:
  - hooks can't take contract IDs without an escape;
  - `ctg deploy` exits 0 when wiring fails;
  - a redeployed dependency silently splits the graph;
  - `ctg status` can't see on-chain breakage.

## Notes

- **Credits.** The oracle is adapted from our earlier Caatinga submission,
  [caatinga-price-oracle](https://github.com/zeemscript/caatinga-price-oracle).
  The one-time `initialize` became a constructor, because Caatinga replays
  wiring hooks.
- **SDK version.** soroban-sdk 27.0.6. SDK 28+ renames
  `update_current_contract_wasm` to `update_current_contract`; the contracts
  would need that one-line change to move up.
- **Not production code.** A single admin key runs all four contracts, the
  oracle is admin-fed, and there is no interest. See the risks document.

## License

MIT
