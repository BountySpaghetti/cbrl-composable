# Composability risks

The four contracts trust each other in a few specific ways. This page goes
through each one: what could go wrong, what the code does about it, and
which test or demo step covers it. Test names are in
[`tests/integration/src/lib.rs`](../tests/integration/src/lib.rs); demo steps
are in [`evidence/demo.log`](evidence/demo.log).

## Who trusts whom

| Relationship | What is trusted | How it's enforced | Covered by |
|---|---|---|---|
| `stable_token` and `cdp_vault` | Only the vault mints cBRL | `mint` requires the minter's auth; the minter is set by the admin-only `set_minter` hook | `only_the_wired_vault_can_mint`, `mint_through_vault_needs_no_vault_signature` |
| `cdp_vault` and `liquidation_pool` | Only the pool liquidates | `liquidate` requires the stored pool's auth | `vault_liquidate_rejects_anyone_but_the_wired_pool` |
| `cdp_vault` and `oracle` | The price decides every borrow and liquidation | Code-hash pin, one-hour staleness limit, admin-only `set_oracle` | `pinned_oracle_code_change_halts_vault_until_repinned`, `stale_price_halts_borrowing`, demo B2 |
| `liquidation_pool` and `cdp_vault` | The vault's price is used to value the pool's XLM | Same pin and staleness checks, through `collateral_price` | `deposits_after_a_liquidation_pay_for_the_pools_xlm` |
| `cdp_vault` and native XLM | Collateral really moves | The native token's ID is set in the constructor and can't be changed | `borrow_auth_tree_is_vault_call_plus_nested_xlm_transfer_only` |
| User and `cdp_vault` | The vault moves exactly the user's collateral, once | The user signs one tree: `deposit_and_borrow`, then `xlm.transfer(user, vault, amount)` | `borrow_fails_when_user_signs_root_but_not_nested_transfer` |
| `liquidation_pool`, via the vault, and `stable_token` | The vault burns exactly `debt` cBRL from the pool, once | `authorize_as_current_contract` allows one `burn(pool, debt)` | `liquidation_without_pre_authorized_burn_fails`, `full_liquidation_succeeds_with_no_auth_mocking` |
| Admin and every contract | Wiring, pinning, `upgrade` | Admin `require_auth` on each | `wiring_and_upgrades_are_admin_only` |

## Authorization across contracts

Soroban authorizes a contract automatically for the calls it makes itself.
When the vault calls `stable_token.mint`, the token's
`minter.require_auth()` passes with no signature because the vault is the
caller. `mint_through_vault_needs_no_vault_signature` checks this with an
exact auth tree for the user and no mocking for the vault.

It doesn't reach further than one call. In a liquidation the path is
pool → vault → `token.burn(pool, debt)`. The token checks the pool's
authorization, but the pool didn't call the token. So before calling the
vault, the pool allows exactly one call with `authorize_as_current_contract`:
`burn` on the cBRL contract with `(pool, debt)` as arguments.

- The arguments are fixed, so the vault can't burn more than `debt` or
  burn someone else's tokens.
- It only covers the pool's next contract call. Nothing may run between it
  and `vault.liquidate`, and the code comment says so.
- `liquidation_without_pre_authorized_burn_fails` wires in a pool without
  that call, and the host rejects it with "encountered unauthorized call
  for a contract earlier in the call stack, make sure that you have called
  `authorize_as_current_contract()`". Deleting the call from the real pool
  makes four tests fail.

In the tests we avoid `mock_all_auths_allowing_non_root_auth`, which would
have let the broken pool through. Auth tests compare the exact `auths()`
tree, use `mock_auths` with explicit trees, or turn mocking off with
`env.set_auths(&[])`.

## Admin power

One admin key controls all four contracts, and it can do a lot:

- `stable_token.set_minter` can point the minter at any address, including
  the admin itself, which could then mint unlimited cBRL.
- `cdp_vault.set_oracle` can switch to an oracle the admin controls.
- `oracle.set_price` is admin-only, so the admin decides the price.
- Every contract has an `upgrade`, so the admin can replace any code.

That's acceptable for a testnet project, but it means cBRL is only as
trustworthy as that key. For anything real, `set_minter`, `set_oracle` and
`upgrade` should go behind a timelock contract and a multisig, so users can
leave before a change takes effect. Caatinga can't automate multisig or
delayed admin steps in hooks today (`CAATINGA_MULTI_AUTH_REQUIRED`).

## Dependency upgrades

Caatinga has two ways to change a dependency, and they go wrong in
opposite directions. The demo runs both on testnet.

### In-place upgrade (`ctg upgrade oracle`)

The oracle's address and storage stay the same; only its code changes
(`in_place_oracle_upgrade_keeps_vault_working` checks the stored prices
survive). No constructor runs.

The risk is that the new code behaves differently (pricing, decimals,
storage layout) while the vault keeps calling it as before.

The vault pins the oracle's WASM hash. `pin_current_oracle_code` reads it
with `Address::executable()`. Before every price read the vault compares
the oracle's current hash with the pin. If they differ, it returns
`OracleCodeChanged` (#7) without calling the oracle, and borrowing and
liquidation stop until the admin has looked at the new code and pinned
it. Demo steps B1 to B4 do this on testnet. The check also catches code
changed through a shared executable reference (CAP-85, SDK 28+), because
`executable()` resolves those.

There's a catch: `pin_current_oracle_code` is also a `postDeploy` hook, and
`ctg wire` or any full `ctg deploy` runs it again. So after an oracle
upgrade, don't run either until the new code has been reviewed. A
`${contracts.X.wasmHash}` placeholder would let the expected hash live in
the config instead ([friction log, item 6](caatinga-friction-log.md)).

Not covered: storage layout changes between versions, an upgrade that
removes `upgrade` and locks the contract, and upgrades of the vault
itself, which nothing pins.

### Redeploy (`ctg deploy oracle --upgrade`)

Here the vault doesn't change at all. It keeps using the old oracle, which
nobody updates any more, while the artifacts and `ctg status` already show
the new one (demo C1 and C2,
[friction log, item 4](caatinga-friction-log.md)).

- `set_oracle` is a hook, so `ctg wire` points the vault at the new oracle,
  and the read check `cdp_vault.oracle contains ${contracts.oracle.contractId}`
  fails if that step was skipped (demo C3).
- If the vault does keep reading a dead oracle, its prices are older than
  `max_price_age` (one hour) and the vault stops with `StalePrice` (#6)
  instead of using frozen prices.
- `redeployed_oracle_is_ignored_until_rewired` covers the sequence.

## Reentrancy

The Soroban host doesn't allow calling into a contract that's already on
the call stack. It fails with `Error(Context, InvalidAction)` and the
message "Contract re-entry is not allowed", and contracts can't turn this
off. `reentrant_oracle_is_blocked_by_the_host` uses an oracle that calls
back into the vault in the middle of a borrow, and checks for that exact
message. The borrow fails and no position is written.

The order of operations still matters:

- The vault writes the new position before it moves collateral or mints,
  and clears a liquidated position before it burns and pays out. This
  would stay safe if the host rule ever changed (the host has a TODO about
  an opt-in flag).
- In a liquidation the pool reads `vault.position(borrower)`, then calls
  `vault.liquidate(borrower)` in the same transaction. Nothing can change
  the position in between. The vault also reads the position again itself
  and burns what it read.
- No contract here uses `try_` calls, so any failure reverts the whole
  transaction. (A failed `try_` call only rolls back the callee.)
- cBRL has no transfer hooks, and the collateral is always the native XLM
  token, which runs no contract code. A vault accepting any token would
  have to treat every `transfer` as untrusted code.

## Between deploy and wire

Right after `ctg deploy`, before the hooks run:

- The token has no minter, so borrowing fails (`MinterNotSet`).
- The vault has no pool, so liquidation fails (`PoolNotSet`).

Both fail closed. A full `ctg deploy` runs the hooks in the same command,
and `clean-deploy.sh` stops if they fail, because `ctg deploy` itself
exits 0 when they do ([friction log, item 2](caatinga-friction-log.md)).

## Error codes across contracts

A contract error from the vault keeps its code when it passes back through
the pool. The pool's own errors used to start at 1 too, so the vault's
`NotLiquidatable` (#5) read as the pool's `ZeroShares` (#5) to anything
decoding the pool's errors. The pool's codes now start at 101.

## Liquidation pool accounting

- The pool tracks its cBRL and XLM in its own storage (`reserves()`). It
  doesn't use token balances, so sending tokens straight to the pool
  doesn't change the share price
  (`donations_do_not_move_the_share_price`).
- New shares are priced against the whole pool, with its XLM valued at the
  vault's checked oracle price. A deposit made after a liquidation pays for
  its share of the XLM the pool already holds
  (`deposits_after_a_liquidation_pay_for_the_pools_xlm`).
- A deposit that would get 0 shares is rejected (`ZeroShares`).
- Divisions round down, which favours the pool.
- Remaining issue: the pool prices XLM at the oracle price when someone
  deposits. If that price is wrong or manipulated, the share price is too.

## Oracle and economic risks

- **One price source.** Only the oracle admin sets prices. A leaked key can
  push any price up to `MAX_PRICE`, with a timestamp at most 60 seconds
  ahead of the ledger, and trigger liquidations. A real deployment would
  use several feeds or Reflector (SEP-40), with deviation checks.
- **Liquidation.** The pool gets XLM worth the debt plus 10%, and the
  borrower gets the rest. If the collateral is worth less than that, the
  pool takes all of it and absorbs the loss. There is no partial
  liquidation.
- **No interest or fees.** The peg depends only on over-collateralization
  and liquidations.
- **Minimum ratio.** The vault rejects a minimum ratio below 110% (100% plus
  the bonus) in its constructor; this deployment uses 150%.
- **Storage TTL.** Contracts extend the TTL of their instance data and of
  balances, positions, shares and prices whenever they're written, to 30
  days. An entry that isn't written again within that time is archived and
  has to be restored before it can be used.
