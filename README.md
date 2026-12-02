# cBRL

[![ci](https://github.com/BountySpaghetti/cbrl-composable/actions/workflows/ci.yml/badge.svg)](https://github.com/BountySpaghetti/cbrl-composable/actions/workflows/ci.yml)

A small stablecoin protocol on Soroban, pegged to the Brazilian real. You
lock XLM in a vault and borrow cBRL against it. If XLM falls and your
position drops under 150% collateral, a liquidation pool repays your debt
with deposited cBRL and takes XLM worth the debt plus 10%. The rest of your
XLM comes back to you.

It is four contracts that call each other, deployed and wired with
[Caatinga](https://github.com/Dione-b/caatinga). Built for the
[Caatinga Bounties](https://bounties.grantfox.xyz/events/caatinga-bounties)
"Multi-Contract & Composable DeFi" track.

| Contract | What it does | Testnet ID |
|---|---|---|
| `oracle` | Stores the XLM/BRL price | `CBG5SM7TF5JFLUKXHPE6DW3QTZULJSRJPWIZ46RUXPYIEKF2K35TVWW4` |
| `stable_token` | cBRL, a SEP-41 token. Only the vault can mint | `CC74V6UWR42UI362J2FRSVX76O6NVZXEWSKJ5X4PMRK7MLBGASZGR4PB` |
| `cdp_vault` | Holds XLM, lends cBRL at a 150% minimum ratio | `CB4RXOOG22LQQV6RAELZDLX5KFM6JRRF62CXHJ5G255J245GCWKHX6TW` |
| `liquidation_pool` | Takes cBRL deposits, liquidates unsafe positions | `CAMAOAJIWZJ5NI7L3AR6EPX5HHHQ6TQUL3HBWQCUPPCJ3NPF252HFA3W` |

These IDs are read from [`caatinga.artifacts.json`](caatinga.artifacts.json),
which also keeps the oracle's two upgrades from the demo in its history.

## Deployment and wiring

![deploy graph](docs/diagrams/deploy.png)

`caatinga.config.ts` declares the dependencies (black arrows). Caatinga
deploys `oracle` and `stable_token` first, then `cdp_vault`, whose
constructor receives both of their IDs, then `liquidation_pool`.

Two references go the other way. The token has to know the vault, which
is its only minter, and the vault has to know the pool, which is the only
contract allowed to liquidate. A dependency graph can't have cycles, so
those two (orange) are set after deploy by `postDeploy` hooks, which is
what `ctg wire` runs. Six `postDeployRead` hooks then read each reference
back from the chain, and wiring fails if any of them is wrong.

Caatinga runs every hook again on each full `ctg deploy`, so the hooks are
plain setters that are safe to repeat. Anything that should happen only
once lives in a constructor. `scripts/clean-deploy.sh` checks this by
deploying twice in a row: the second run skips all four contracts and the
hooks run again without errors.

## Calls between contracts

![call graph](docs/diagrams/calls.png)

| Action | Calls | Who has to sign |
|---|---|---|
| Borrow | user → `cdp_vault.deposit_and_borrow` → `oracle.get_price`, `xlm.transfer(user → vault)`, `stable_token.mint` | The user, once. The signature covers the vault call and the XLM transfer inside it. The mint needs nothing, because the vault calls the token directly and is its minter. |
| Repay | user → `cdp_vault.repay_and_withdraw` → `stable_token.burn(user)`, `xlm.transfer(vault → user)` | The user: the vault call and the burn inside it |
| Stake | user → `liquidation_pool.deposit` → `stable_token.transfer(user → pool)` | The user: the pool call and the transfer inside it |
| Liquidate | keeper → `liquidation_pool.liquidate` → `cdp_vault.liquidate` → `oracle.get_price`, `stable_token.burn(pool)`, `xlm.transfer(vault → pool)`, `xlm.transfer(vault → borrower)` | Nobody. See below. |
| Deposit after a liquidation | user → `liquidation_pool.deposit` → `cdp_vault.collateral_price` → `oracle.get_price` | The user. The pool prices its XLM through the vault, so new shares cost what they're worth |

The liquidation path needs some care. The vault burns cBRL that belongs to
the pool, so the token checks the pool's authorization. Soroban only
authorizes a contract automatically for the calls it makes itself, and here
the pool is two calls away from the burn (pool → vault → token). So the
pool calls `authorize_as_current_contract` just before it calls the vault,
allowing exactly one `burn(pool, debt)` for that amount.
[Sequence diagram](docs/diagrams/liquidation-auth.png).

The vault also pins the oracle's code. `pin_current_oracle_code` reads the
oracle's WASM hash on-chain and stores it. Before every price read, the
vault checks that the oracle still runs that code. If someone upgrades the
oracle, the vault stops until the admin looks at the new code and pins it
again.

## Testnet run

[`docs/evidence/demo.log`](docs/evidence/demo.log) is one full run of
[`scripts/demo.sh`](scripts/demo.sh), right after a clean deploy
([`clean-deploy.log`](docs/evidence/clean-deploy.log)):

| Step | Result |
|---|---|
| A2 | Alice locks 1,000 XLM and borrows 1,000 cBRL, one signature |
| A3 | Bob borrows 2,000 cBRL and deposits it in the pool |
| A4 | XLM goes from 2.00 to 1.40 BRL and Alice's ratio from 200% to 140% |
| A5 | A keeper liquidates Alice. The pool burns 1,000 cBRL and gets 785.71 XLM (1,100 BRL at 1.40); the other 214.29 XLM go back to Alice. Supply goes from 3,000 to 2,000 |
| B1, B2 | `ctg upgrade oracle` replaces the oracle's code under the same ID. The vault answers `Error(Contract, #7)` (`OracleCodeChanged`) |
| B3 | `ctg status --strict` still shows every row as fresh, because it doesn't look at the chain |
| B4 | The admin pins the new code and borrowing works again |
| C1, C2 | `ctg deploy oracle --upgrade` creates a new oracle with a new ID. The vault keeps reading the old one, and status still shows nothing wrong |
| C3, C4 | `ctg wire` points the vault at the new oracle, the read checks pass, and Bob borrows through it |

Repaying and withdrawing from the pool are covered by the tests, not by
this run.

## Running it

You need Node 22+, Rust with the `wasm32v1-none` target, and the
Stellar CLI.

```bash
git clone https://github.com/BountySpaghetti/cbrl-composable && cd cbrl-composable
```

```bash
npm ci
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

`make test` builds the contracts (and a second version of the oracle used
by the upgrade tests), then runs the test suite. It doesn't touch the
network. Use it rather than plain `cargo test`, which would pick up
whichever oracle WASM was built last.

`clean-deploy.sh` moves the current `caatinga.artifacts.json` aside and
deploys four new contracts, which also runs the wiring. Then it deploys
again, checks that all four were skipped, and finishes with
`ctg status --strict`, `ctg smoke` and `ctg doctor`.
`ctg deploy` returns 0 even when a hook fails, so the script reads the
output and stops on its own.

`demo.sh` creates two new funded accounts and runs steps A to C. Run it
after a clean deploy, because it expects the oracle to still be at
version 1. Use `CAATINGA_SOURCE` to pick a different signer.

## Tests

The integration tests in
[`tests/integration`](tests/integration/src/lib.rs) link the real
contracts, and load the oracle's real WASM where its code hash matters.
Most auth tests either compare the exact authorization tree or run with
no auth mocking at all, so contract-to-contract authorization is checked
by the Soroban host and not by the test setup.

| Test | Checks |
|---|---|
| `borrow_auth_tree_is_vault_call_plus_nested_xlm_transfer_only` | The user's signature covers the vault call and the XLM transfer, nothing else |
| `borrow_fails_when_user_signs_root_but_not_nested_transfer` | Signing only the top-level call isn't enough |
| `mint_through_vault_needs_no_vault_signature` | The vault authorizes the mint just by being the caller |
| `attacker_cannot_borrow_against_or_withdraw_victims_position` | One account can't act on another's position |
| `only_the_wired_vault_can_mint` | The admin can't mint either |
| `vault_liquidate_rejects_anyone_but_the_wired_pool` | Users and other contracts can't call `cdp_vault.liquidate` |
| `liquidation_without_pre_authorized_burn_fails` | Without `authorize_as_current_contract` the host refuses the burn (matched on the host's error message) |
| `full_liquidation_succeeds_with_no_auth_mocking` | The whole liquidation goes through with no signatures |
| `wiring_and_upgrades_are_admin_only` | Setters and `upgrade` reject other accounts |
| `wiring_hooks_are_safe_to_replay` | Running the wiring three times changes nothing |
| `reentrant_oracle_is_blocked_by_the_host` | An oracle that calls back into the vault fails with `Error(Context, InvalidAction)` |
| `stale_price_halts_borrowing` | Prices older than an hour are refused |
| `in_place_oracle_upgrade_keeps_vault_working` | After an in-place upgrade the ID and the stored prices are the same |
| `pinned_oracle_code_change_halts_vault_until_repinned` | New oracle code stops the vault until it is pinned |
| `redeployed_oracle_is_ignored_until_rewired` | A new oracle is ignored until `set_oracle` |
| `donations_do_not_move_the_share_price` | Sending cBRL straight to the pool doesn't change what new depositors get |
| `deposits_after_a_liquidation_pay_for_the_pools_xlm` | A new depositor can't take part of earlier depositors' XLM |

`make test` runs 26 tests. The rest cover the collateral ratio, repaying,
zero-share deposits, config validation and the oracle on its own. As a sanity check, deleting the `authorize_as_current_contract`
call from the pool makes the liquidation tests fail.

## More

- [`docs/composability-risks.md`](docs/composability-risks.md): what each
  contract trusts the others with, dependency upgrades, reentrancy, and
  the oracle and economic risks.
- [`docs/caatinga-friction-log.md`](docs/caatinga-friction-log.md): what
  we ran into with Caatinga, with the output, the source location and a
  suggested fix for each.

The oracle comes from our earlier Caatinga entry,
[caatinga-price-oracle](https://github.com/zeemscript/caatinga-price-oracle).
Its `initialize` became a constructor, since Caatinga reruns hooks.
Contracts use soroban-sdk 27.0.6.

This is a testnet project. One admin key controls all four contracts, the
oracle price is set by hand, and there is no interest rate.

## License

MIT
