# Composability risks

cBRL is four contracts that trust each other in specific, narrow ways. This
document lists every one of those trust edges, what can go wrong at each,
what the code does about it, and which test or demo step shows it. Test
names refer to [`tests/integration/src/lib.rs`](../tests/integration/src/lib.rs).
Demo steps refer to [`evidence/demo.log`](evidence/demo.log).

## The trust edges

| Edge | Who is trusted to do what | How it is enforced | Evidence |
|---|---|---|---|
| `stable_token` → `cdp_vault` | Only the vault may mint cBRL | `mint` runs `minter.require_auth()`. The minter is set by the admin-only `set_minter` hook. | `only_the_wired_vault_can_mint`, `mint_through_vault_needs_no_vault_signature` |
| `cdp_vault` → `liquidation_pool` | Only the pool may liquidate | `liquidate` runs `pool.require_auth()` against the stored pool | `vault_liquidate_rejects_anyone_but_the_wired_pool` |
| `cdp_vault` → `oracle` | The oracle sets the price that decides every borrow and liquidation | Code-hash pin, staleness bound, admin-only `set_oracle` | `pinned_oracle_code_change_halts_vault_until_repinned`, `stale_price_halts_borrowing`, demo B2 |
| `cdp_vault` → native XLM token | Collateral really moves | Literal native-token ID set in the constructor, never settable afterwards | `borrow_auth_tree_is_vault_call_plus_nested_xlm_transfer_only` |
| user → `cdp_vault` | The vault moves exactly the user's collateral, once | The user signs one tree: `deposit_and_borrow → xlm.transfer(user, vault, amount)` | `borrow_fails_when_user_signs_root_but_not_nested_transfer` |
| `liquidation_pool` → `stable_token` (through the vault) | The vault may burn exactly `debt` cBRL from the pool, once | `authorize_as_current_contract` grants one `burn(pool, debt)` with exact args | `liquidation_without_pre_authorized_burn_fails`, `full_liquidation_succeeds_with_no_auth_mocking` |
| admin → every contract | Wiring, re-pinning and `upgrade` | `admin.require_auth()` on each | `wiring_and_upgrades_are_admin_only` |

## Cross-contract authorization

**A contract automatically authorizes only its own direct calls.** When the
vault calls `stable_token.mint`, the token's `minter.require_auth()` passes
without any signature, because the vault is the direct invoker. The test
`mint_through_vault_needs_no_vault_signature` proves this with an exact
auth tree for the user and no mocking at all for the vault.

**Two hops away, that stops working.** In a liquidation the call path is
`pool → vault → token.burn(pool, debt)`. The token asks for the pool's
authority, but the pool is not the token's direct invoker. So before
calling the vault, the pool grants exactly one call with
`env.authorize_as_current_contract`: `burn` on the cBRL contract, args
`(pool, debt)`. Three properties keep this grant narrow:

- **Exact arguments.** The vault cannot burn more than `debt`, or burn from
  anyone else.
- **Next call only.** The grant covers only the pool's very next contract
  call. Nothing may sit between the grant and `vault.liquidate`; the code
  comment in `liquidation_pool::liquidate` says so.
- **Proven both ways.** `liquidation_without_pre_authorized_burn_fails`
  wires in a pool that skips the grant, and the host refuses with
  "encountered unauthorized call for a contract earlier in the call stack,
  make sure that you have called `authorize_as_current_contract()`". We
  also deleted the grant from the real pool, and the liquidation tests
  failed; restoring it fixed them.

**Testing pitfall avoided.** `mock_all_auths_allowing_non_root_auth` would
have let the broken pool pass. Our suite uses strict `mock_all_auths`
together with exact `env.auths()` assertions, or `mock_auths` trees, or no
mocking at all (`env.set_auths(&[])`).

**Residual risk.** The vault holds the minter role, so a bug in the vault
can mint unlimited cBRL. The same applies to anyone who can upgrade the
vault. The minter role is as strong as the vault's code and its admin key.

## Dependency upgrades

Caatinga offers two ways to change a dependency, and they fail in opposite
ways. We demonstrate both on testnet.

### In place: `ctg upgrade oracle` (same contract ID, new code)

What changes: the code behind the oracle's address. What doesn't: the
address, its storage (prices survive, as
`in_place_oracle_upgrade_keeps_vault_working` shows), and the dependents'
references. No constructor runs.

**The risk is that the new code silently changes behaviour** (pricing
logic, decimals, storage layout) while every dependent keeps calling it.

**Mitigation: code pinning.** The vault stores the oracle's WASM hash,
read on-chain with `pin_current_oracle_code` (via `Address::executable()`).
Before every price read, it checks that the oracle still runs that code.
If it doesn't, the vault fails with `OracleCodeChanged` (#7) **before**
calling the new code. Borrowing and liquidations halt until the admin
reviews the new code and re-pins. Demo steps B1–B4 do this live on
testnet; `pinned_oracle_code_change_halts_vault_until_repinned` tests it.
The same check also catches the oracle's code being changed through a
shared executable reference (CAP-85, SDK 28+), because `executable()`
resolves through it.

**Operational rule.** `pin_current_oracle_code` is also a `postDeploy`
hook, so `ctg wire` and every full `ctg deploy` re-pin whatever code is
live at that moment. Run either only **after** reviewing an oracle
upgrade. A `${contracts.X.wasmHash}` placeholder would let us declare the
expected hash in config instead
([friction log item 6](caatinga-friction-log.md)).

**Not covered:**
- storage-layout drift between versions (no migration framework);
- an upgrade that removes the `upgrade` entry point and locks the contract;
- the vault's own upgrade, which nothing pins.

### Redeploy: `ctg deploy oracle --upgrade` (new contract ID)

**The risk is the opposite: the dependents don't change at all.** The
vault keeps using the old oracle, which nobody updates any more. Caatinga's
artifacts and `ctg status` already show the new ID, and nothing flags the
split. Demo steps C1–C2 show this live.
[Friction log item 4](caatinga-friction-log.md) has the details.

**Mitigations:**
- **`set_oracle` as a wiring hook.** `ctg wire` re-points the vault, and
  the read check `cdp_vault.oracle contains ${contracts.oracle.contractId}`
  fails if anyone forgets (demo C3).
- **`max_price_age` (3600 s).** If the vault keeps reading a dead oracle,
  its prices go stale within an hour and the vault halts with `StalePrice`
  (#6) rather than using frozen prices indefinitely
  (`stale_price_halts_borrowing`).
- `redeployed_oracle_is_ignored_until_rewired` tests the whole sequence.

### Who can upgrade

Every contract has an admin-gated `upgrade`, and all four admins are the
same deployer key here. That is acceptable on testnet. For production, put
`upgrade` and `set_oracle` behind a timelock contract and a multisig, so
users can exit before a change lands. Caatinga can't automate multisig or
delayed admin steps in hooks today (`CAATINGA_MULTI_AUTH_REQUIRED`).
Production protocols range from immutable core contracts (Blend v2 pools,
Soroswap pairs) to admin-upgradable ones (Phoenix). cBRL is in the
upgradable group, and this section is the price of that.

## Reentrancy

**The Soroban host forbids re-entry.** A call into any contract already on
the call stack fails with `Error(Context, InvalidAction)` ("Contract
re-entry is not allowed"), and contracts cannot opt out.
`reentrant_oracle_is_blocked_by_the_host` proves it with a malicious
oracle that calls back into the vault mid-borrow. The borrow is refused
and no position is written.

That does not make ordering irrelevant. The rest of the reentrancy surface,
and what we do about it:

- **Effects before interactions.** The vault writes the new position before
  it pulls collateral or mints, and clears a liquidated position before it
  burns and transfers. If the host's rule ever relaxed (it carries a TODO
  for an opt-in flag), these paths would still be safe.
- **Stale reads through a third contract.** In a liquidation the pool reads
  `vault.position(borrower)` and then calls `vault.liquidate(borrower)` in
  the same transaction. Nothing can change the position between the two
  calls, because no other code runs in between and re-entry is impossible.
  The vault also re-reads the position itself and burns only what it read.
- **`try_` calls.** A failed `try_` sub-call rolls back the callee's
  writes, not the caller's. No contract here uses `try_` calls, so every
  failure reverts the whole transaction.
- **Token callbacks.** cBRL has no transfer hooks. Collateral is fixed to
  the native XLM token, which runs no user code. A vault that accepted
  arbitrary tokens would need to treat every `transfer` as a call into
  untrusted code.

## Wiring windows

Between `ctg deploy` and `ctg wire`, the graph exists but is not connected:

- The token has no minter yet, so borrowing fails (`MinterNotSet`).
- The vault has no pool yet, so liquidation fails (`PoolNotSet`).

Both states fail closed. A full `ctg deploy` runs the wiring in the same
command, and `clean-deploy.sh` refuses to continue if wiring failed. That
matters because Caatinga itself exits 0 in that case
([friction log item 2](caatinga-friction-log.md)).

## Oracle and economic risks

- **One price pusher.** The oracle admin is the only source of prices. A
  compromised key can push any price inside `(0, MAX_PRICE]` and trigger
  liquidations. Production would use several feeds, deviation checks, or
  Reflector (SEP-40).
- **Whole-position liquidation.** A liquidation burns the whole debt and
  seizes all collateral. There is no partial liquidation and no explicit
  bonus: the depositors' gain is the collateral surplus. At 140% that is
  40% of the debt, as `full_liquidation_succeeds_with_no_auth_mocking`
  shows.
- **No interest or fees.** cBRL holds its peg only through
  over-collateralization and liquidation; there is no stability fee.
- **Pool share accounting is simplified.** New shares are priced against
  the pool's cBRL balance only. A deposit made while the pool also holds
  liquidated XLM therefore receives a share of that XLM. Production would
  use a product–sum scheme like Liquity's. Integer division rounds in the
  pool's favour.
- **Bad debt.** If collateral falls below the debt before anyone
  liquidates, the pool still burns the full debt and takes a loss. Nothing
  socialises it further.
