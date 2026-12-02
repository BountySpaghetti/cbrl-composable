#![cfg(test)]
//! Cross-contract tests against the four real contracts, linked natively,
//! plus the real oracle WASM where code identity matters (hash pin, in-place
//! upgrade). Run `make test`, which builds both oracle WASMs first.
//!
//! The authorization tests deliberately avoid `mock_all_auths` wherever it
//! would hide the property being tested: they use exact `mock_auths` trees,
//! or no auth mocking at all, so contract-to-contract authority has to come
//! from the Soroban host itself.

extern crate std;

use cdp_vault::{CdpVault, CdpVaultClient, Position, VaultError};
use liquidation_pool::{LiquidationPool, LiquidationPoolClient, PoolError, VaultClient};
use oracle::{Oracle, OracleClient, PriceData};
use soroban_sdk::{
    contract, contractimpl, symbol_short,
    testutils::{
        Address as _, AuthorizedFunction, AuthorizedInvocation, Ledger, MockAuth, MockAuthInvoke,
    },
    token::{StellarAssetClient, TokenClient},
    xdr::{ScErrorCode, ScErrorType},
    Address, Env, Error, IntoVal, String, Symbol,
};
use stable_token::{StableToken, StableTokenClient};

mod oracle_wasm {
    soroban_sdk::contractimport!(file = "../../target/wasm32v1-none/release/oracle.wasm");
}
const ORACLE_V2_WASM: &[u8] = include_bytes!("../../../target/oracle_v2.wasm");

const UNIT: i128 = 10_000_000; // 7 decimals
const NOW: u64 = 1_000_000;
const XLM: Symbol = symbol_short!("XLM");

struct World {
    env: Env,
    admin: Address,
    xlm: Address,
    oracle: OracleClient<'static>,
    stable: StableTokenClient<'static>,
    vault: CdpVaultClient<'static>,
    pool: LiquidationPoolClient<'static>,
}

impl World {
    /// Deploys the graph in Caatinga's `dependsOn` order, then runs the same
    /// wiring the `postDeploy` hooks run. `wasm_oracle` deploys the real
    /// oracle WASM instead of the native build.
    fn new(wasm_oracle: bool) -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(NOW);
        let admin = Address::generate(&env);

        let xlm = env.register_stellar_asset_contract_v2(admin.clone()).address();
        let oracle_id = if wasm_oracle {
            env.register(oracle_wasm::WASM, (admin.clone(),))
        } else {
            env.register(Oracle, (admin.clone(),))
        };
        let stable_id = env.register(
            StableToken,
            (
                admin.clone(),
                7u32,
                String::from_str(&env, "Caatinga Real"),
                String::from_str(&env, "cBRL"),
            ),
        );
        let vault_id = env.register(
            CdpVault,
            (
                admin.clone(),
                oracle_id.clone(),
                stable_id.clone(),
                xlm.clone(),
                15_000u32,
                3_600u64,
            ),
        );
        let pool_id = env.register(LiquidationPool, (admin.clone(), vault_id.clone(), stable_id.clone()));

        let w = World {
            oracle: OracleClient::new(&env, &oracle_id),
            stable: StableTokenClient::new(&env, &stable_id),
            vault: CdpVaultClient::new(&env, &vault_id),
            pool: LiquidationPoolClient::new(&env, &pool_id),
            env,
            admin,
            xlm,
        };
        // postDeploy hooks
        w.stable.set_minter(&w.vault.address);
        w.vault.set_liquidation_pool(&w.pool.address);
        w.vault.set_oracle(&w.oracle.address);
        w.set_price(2 * UNIT); // 1 XLM = 2.00 BRL
        w
    }

    /// Moves the ledger clock forward first: the oracle ignores a push whose
    /// timestamp isn't strictly newer than the stored one.
    fn set_price(&self, price: i128) {
        let ts = self.env.ledger().timestamp() + 5;
        self.env.ledger().set_timestamp(ts);
        assert!(self.oracle.set_price(&self.admin, &XLM, &price, &ts));
    }

    fn funded_user(&self, xlm_amount: i128) -> Address {
        let u = Address::generate(&self.env);
        StellarAssetClient::new(&self.env, &self.xlm).mint(&u, &xlm_amount);
        u
    }

    fn xlm_balance(&self, who: &Address) -> i128 {
        TokenClient::new(&self.env, &self.xlm).balance(who)
    }

    /// Alice: 1000 XLM collateral, 1000 cBRL debt (200% at 2.00 BRL).
    /// Bob: borrows 2000 cBRL against 5000 XLM and stakes it in the pool.
    fn with_positions(&self) -> (Address, Address) {
        let alice = self.funded_user(10_000 * UNIT);
        let bob = self.funded_user(10_000 * UNIT);
        self.vault.deposit_and_borrow(&alice, &(1_000 * UNIT), &(1_000 * UNIT));
        self.vault.deposit_and_borrow(&bob, &(5_000 * UNIT), &(2_000 * UNIT));
        self.pool.deposit(&bob, &(2_000 * UNIT));
        (alice, bob)
    }
}

fn auth_error() -> Error {
    Error::from_type_and_code(ScErrorType::Auth, ScErrorCode::InvalidAction)
}

/// What a caller sees when a contract it called (without `try_`) traps: the
/// host reports the failure at the boundary as Context/InvalidAction; the
/// underlying cause is in the diagnostic events.
fn nested_call_failed() -> Error {
    Error::from_type_and_code(ScErrorType::Context, ScErrorCode::InvalidAction)
}

fn diagnostics(env: &Env) -> std::string::String {
    std::format!("{:?}", env.host().get_diagnostic_events())
}

// ---------------------------------------------------------------- borrowing

/// Test 1: one user signature covers the vault call AND the nested XLM pull;
/// the cBRL mint is authorized by the vault as invoker and needs nothing.
#[test]
fn borrow_auth_tree_is_vault_call_plus_nested_xlm_transfer_only() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    let (coll, debt) = (1_000 * UNIT, 1_000 * UNIT);

    w.vault.deposit_and_borrow(&alice, &coll, &debt);

    assert_eq!(
        w.env.auths(),
        std::vec![(
            alice.clone(),
            AuthorizedInvocation {
                function: AuthorizedFunction::Contract((
                    w.vault.address.clone(),
                    Symbol::new(&w.env, "deposit_and_borrow"),
                    (alice.clone(), coll, debt).into_val(&w.env),
                )),
                sub_invocations: std::vec![AuthorizedInvocation {
                    function: AuthorizedFunction::Contract((
                        w.xlm.clone(),
                        Symbol::new(&w.env, "transfer"),
                        (alice.clone(), w.vault.address.clone(), coll).into_val(&w.env),
                    )),
                    sub_invocations: std::vec![],
                }],
            }
        )]
    );
    assert_eq!(w.stable.balance(&alice), debt);
    assert_eq!(w.vault.position(&alice), Position { collateral: coll, debt });
}

/// Test 2: signing only the root call is not enough; the user must also
/// authorize the nested XLM transfer the vault makes on their behalf.
#[test]
fn borrow_fails_when_user_signs_root_but_not_nested_transfer() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    let (coll, debt) = (1_000 * UNIT, 1_000 * UNIT);

    w.env.mock_auths(&[MockAuth {
        address: &alice,
        invoke: &MockAuthInvoke {
            contract: &w.vault.address,
            fn_name: "deposit_and_borrow",
            args: (alice.clone(), coll, debt).into_val(&w.env),
            sub_invokes: &[],
        },
    }]);
    assert_eq!(
        w.vault.try_deposit_and_borrow(&alice, &coll, &debt).unwrap_err().unwrap_err(),
        auth_error().into()
    );
    assert_eq!(w.stable.balance(&alice), 0);
}

/// Test 4 (strict half): with an exact tree for the user and NO mocking for
/// the vault, the mint still succeeds: contract-as-invoker authority.
#[test]
fn mint_through_vault_needs_no_vault_signature() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    let (coll, debt) = (1_000 * UNIT, 1_000 * UNIT);

    w.env.mock_auths(&[MockAuth {
        address: &alice,
        invoke: &MockAuthInvoke {
            contract: &w.vault.address,
            fn_name: "deposit_and_borrow",
            args: (alice.clone(), coll, debt).into_val(&w.env),
            sub_invokes: &[MockAuthInvoke {
                contract: &w.xlm,
                fn_name: "transfer",
                args: (alice.clone(), w.vault.address.clone(), coll).into_val(&w.env),
                sub_invokes: &[],
            }],
        },
    }]);
    w.vault.deposit_and_borrow(&alice, &coll, &debt);
    assert_eq!(w.stable.balance(&alice), debt);
}

/// Test 3: an attacker's own signature cannot open, grow or drain a
/// victim's position.
#[test]
fn attacker_cannot_borrow_against_or_withdraw_victims_position() {
    let w = World::new(false);
    let (alice, _bob) = w.with_positions();
    let attacker = Address::generate(&w.env);

    w.env.mock_auths(&[MockAuth {
        address: &attacker,
        invoke: &MockAuthInvoke {
            contract: &w.vault.address,
            fn_name: "deposit_and_borrow",
            args: (alice.clone(), 0i128, UNIT).into_val(&w.env),
            sub_invokes: &[],
        },
    }]);
    assert_eq!(
        w.vault.try_deposit_and_borrow(&alice, &0, &UNIT).unwrap_err().unwrap_err(),
        auth_error().into()
    );

    w.env.mock_auths(&[MockAuth {
        address: &attacker,
        invoke: &MockAuthInvoke {
            contract: &w.vault.address,
            fn_name: "repay_and_withdraw",
            args: (alice.clone(), 0i128, 100 * UNIT).into_val(&w.env),
            sub_invokes: &[],
        },
    }]);
    assert!(w.vault.try_repay_and_withdraw(&alice, &0, &(100 * UNIT)).is_err());
    assert_eq!(w.vault.position(&alice).collateral, 1_000 * UNIT);
}

/// Test 4 (negative half): nobody but the wired minter can mint, including
/// the token admin and a contract that is not the vault.
#[test]
fn only_the_wired_vault_can_mint() {
    let w = World::new(false);
    let attacker = Address::generate(&w.env);
    w.env.set_auths(&[]);
    assert_eq!(
        w.stable.try_mint(&attacker, &UNIT).unwrap_err().unwrap_err(),
        auth_error().into()
    );

    // Even a correctly signed admin call is rejected: admin != minter.
    w.env.mock_auths(&[MockAuth {
        address: &w.admin,
        invoke: &MockAuthInvoke {
            contract: &w.stable.address,
            fn_name: "mint",
            args: (attacker.clone(), UNIT).into_val(&w.env),
            sub_invokes: &[],
        },
    }]);
    assert_eq!(
        w.stable.try_mint(&attacker, &UNIT).unwrap_err().unwrap_err(),
        auth_error().into()
    );
    assert_eq!(w.stable.total_supply(), 0);
}

#[test]
fn borrow_is_rejected_below_minimum_ratio() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    // 1000 XLM at 2.00 = 2000 BRL; 150% MCR allows at most 1333.33 cBRL.
    assert_eq!(
        w.vault.try_deposit_and_borrow(&alice, &(1_000 * UNIT), &(1_400 * UNIT)),
        Err(Ok(VaultError::BelowMinimumRatio))
    );
}

#[test]
fn repay_and_withdraw_round_trip() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    w.vault.deposit_and_borrow(&alice, &(1_000 * UNIT), &(1_000 * UNIT));
    w.vault.repay_and_withdraw(&alice, &(1_000 * UNIT), &(1_000 * UNIT));
    assert_eq!(w.vault.position(&alice), Position::default());
    assert_eq!(w.xlm_balance(&alice), 10_000 * UNIT);
    assert_eq!(w.stable.total_supply(), 0);
}

// -------------------------------------------------------------- liquidation

/// Test 5: `cdp_vault.liquidate` only obeys the wired pool. A user calling it
/// directly fails, and so does an unwired contract.
#[test]
fn vault_liquidate_rejects_anyone_but_the_wired_pool() {
    let w = World::new(false);
    let (alice, _) = w.with_positions();
    w.set_price(14 * UNIT / 10);
    assert!(w.vault.is_liquidatable(&alice));

    w.env.set_auths(&[]);
    assert_eq!(
        w.vault.try_liquidate(&alice).unwrap_err().unwrap_err(),
        auth_error().into()
    );

    let rogue = w.env.register(BadPool, ());
    let rogue = BadPoolClient::new(&w.env, &rogue);
    assert_eq!(
        rogue.try_liquidate(&w.vault.address, &alice).unwrap_err().unwrap(),
        nested_call_failed()
    );
    assert!(diagnostics(&w.env).contains("Auth"), "rejected by authorization");
    assert_eq!(w.vault.position(&alice).debt, 1_000 * UNIT);
}

/// Test 6: a pool that IS wired but skips `authorize_as_current_contract`
/// cannot liquidate. Strict `mock_all_auths` (not the `_allowing_non_root`
/// variant) reproduces the on-chain failure: the token's
/// `pool.require_auth()` is two hops away from the pool.
#[test]
fn liquidation_without_pre_authorized_burn_fails() {
    let w = World::new(false);
    let (alice, _) = w.with_positions();
    let bad = w.env.register(BadPool, ());
    w.vault.set_liquidation_pool(&bad);
    w.set_price(14 * UNIT / 10);

    let bad = BadPoolClient::new(&w.env, &bad);
    assert_eq!(
        bad.try_liquidate(&w.vault.address, &alice).unwrap_err().unwrap(),
        nested_call_failed()
    );
    assert!(
        diagnostics(&w.env).contains("make sure that you have called `authorize_as_current_contract()`"),
        "the root cause is the missing two-hop burn authorization, nothing else"
    );
    assert_eq!(w.vault.position(&alice).debt, 1_000 * UNIT, "nothing changed");
}

/// Test 7: the real pool liquidates with NO auth mocking at all. Every
/// contract-to-contract step is authorized by the host: pool -> vault
/// (direct invoker), vault -> burn(pool) (pre-authorized by the pool),
/// vault -> xlm.transfer(vault) (direct invoker).
#[test]
fn full_liquidation_succeeds_with_no_auth_mocking() {
    let w = World::new(false);
    let (alice, bob) = w.with_positions();
    let supply_before = w.stable.total_supply();
    w.set_price(14 * UNIT / 10); // 1000 XLM now worth 1400 BRL: 140% < 150%

    let alice_xlm_before = w.xlm_balance(&alice);
    w.env.set_auths(&[]);
    let (burned, seized) = w.pool.liquidate(&alice);

    // Debt 1000 cBRL + 10% bonus = 1100 BRL of XLM at 1.40 = 785.7142857 XLM.
    let expected_seized = 1_000 * UNIT * 11_000 * UNIT / (10_000 * (14 * UNIT / 10));
    assert_eq!((burned, seized), (1_000 * UNIT, expected_seized));
    assert_eq!(w.vault.position(&alice), Position::default());
    assert_eq!(w.stable.total_supply(), supply_before - 1_000 * UNIT);
    assert_eq!(w.pool.reserves(), (1_000 * UNIT, expected_seized));
    assert_eq!(w.xlm_balance(&w.pool.address), expected_seized);
    // The rest of Alice's collateral comes back to her.
    assert_eq!(w.xlm_balance(&alice), alice_xlm_before + 1_000 * UNIT - expected_seized);

    // Bob, the only depositor, exits with 1000 cBRL + the seized XLM
    // (worth 1100 BRL) for the 2000 cBRL he deposited.
    w.env.mock_all_auths();
    let shares = w.pool.shares(&bob);
    assert_eq!(w.pool.withdraw(&bob, &shares), (1_000 * UNIT, expected_seized));
}

/// Sending cBRL straight to the pool must not change the share price: the
/// classic first-depositor / donation attack.
#[test]
fn donations_do_not_move_the_share_price() {
    let w = World::new(false);
    let attacker = w.funded_user(10_000 * UNIT);
    let victim = w.funded_user(10_000 * UNIT);
    w.vault.deposit_and_borrow(&attacker, &(5_000 * UNIT), &(2_000 * UNIT));
    w.vault.deposit_and_borrow(&victim, &(5_000 * UNIT), &(2_000 * UNIT));

    w.pool.deposit(&attacker, &1); // 1 share for 1 stroop
    w.stable.transfer(&attacker, &w.pool.address, &(1_000 * UNIT)); // donation
    let victim_shares = w.pool.deposit(&victim, &(999 * UNIT));

    assert_eq!(victim_shares, 999 * UNIT, "priced on accounted cBRL, not the balance");
    assert_eq!(w.pool.reserves(), (999 * UNIT + 1, 0));
}

/// A deposit made after a liquidation pays for its share of the pool's XLM.
#[test]
fn deposits_after_a_liquidation_pay_for_the_pools_xlm() {
    let w = World::new(false);
    let (alice, bob) = w.with_positions();
    w.set_price(14 * UNIT / 10);
    w.pool.liquidate(&alice);
    // Pool: 1000 cBRL + 785.71 XLM (worth 1100 BRL) = 2100 BRL for 2000 shares.
    let (cbrl, xlm) = w.pool.reserves();
    let value = cbrl + xlm * (14 * UNIT / 10) / UNIT;

    let carol = w.funded_user(10_000 * UNIT);
    w.vault.deposit_and_borrow(&carol, &(5_000 * UNIT), &(1_000 * UNIT));
    let carol_shares = w.pool.deposit(&carol, &(1_000 * UNIT));
    assert_eq!(carol_shares, 1_000 * UNIT * w.pool.shares(&bob) / value);
    assert!(carol_shares < 1_000 * UNIT, "a 1:1 mint would take part of Bob's gain");

    // Carol can't immediately withdraw more value than she put in.
    let (c_out, x_out) = w.pool.withdraw(&carol, &carol_shares);
    assert!(c_out + x_out * (14 * UNIT / 10) / UNIT <= 1_000 * UNIT);
}

#[test]
fn deposit_that_would_mint_zero_shares_is_rejected() {
    let w = World::new(false);
    let (alice, bob) = w.with_positions();
    w.set_price(14 * UNIT / 10);
    w.pool.liquidate(&alice);
    let _ = bob;
    // 2000 shares now stand for ~2100 BRL, so 1 stroop buys 0 shares.
    let dust = w.funded_user(10_000 * UNIT);
    w.vault.deposit_and_borrow(&dust, &(5_000 * UNIT), &UNIT);
    assert_eq!(w.pool.try_deposit(&dust, &1), Err(Ok(PoolError::ZeroShares)));
}

#[test]
#[should_panic]
fn vault_rejects_a_minimum_ratio_below_one_hundred_and_ten_percent() {
    let env = Env::default();
    let a = Address::generate(&env);
    env.register(CdpVault, (a.clone(), a.clone(), a.clone(), a, 10_500u32, 3_600u64));
}

#[test]
fn healthy_position_cannot_be_liquidated() {
    let w = World::new(false);
    let (alice, _) = w.with_positions();
    assert_eq!(
        w.pool.try_liquidate(&alice).unwrap_err().unwrap_err(),
        Error::from_contract_error(VaultError::NotLiquidatable as u32).into()
    );
}

#[test]
fn pool_refuses_liquidation_it_cannot_cover() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    w.vault.deposit_and_borrow(&alice, &(1_000 * UNIT), &(1_000 * UNIT));
    w.set_price(14 * UNIT / 10);
    assert_eq!(w.pool.try_liquidate(&alice), Err(Ok(PoolError::InsufficientPoolFunds)));
}

// -------------------------------------------------------------------- admin

/// Test 8: every wiring setter and every `upgrade` is admin-only, and the
/// admin's authorization is exactly the setter call.
#[test]
fn wiring_and_upgrades_are_admin_only() {
    let w = World::new(false);
    let attacker = Address::generate(&w.env);
    let mock = |contract: &Address, fn_name: &'static str, args: soroban_sdk::Vec<soroban_sdk::Val>| {
        w.env.mock_auths(&[MockAuth {
            address: &attacker,
            invoke: &MockAuthInvoke { contract, fn_name, args, sub_invokes: &[] },
        }]);
    };

    mock(&w.stable.address, "set_minter", (attacker.clone(),).into_val(&w.env));
    assert!(w.stable.try_set_minter(&attacker).is_err());
    mock(&w.vault.address, "set_liquidation_pool", (attacker.clone(),).into_val(&w.env));
    assert!(w.vault.try_set_liquidation_pool(&attacker).is_err());
    mock(&w.vault.address, "set_oracle", (attacker.clone(),).into_val(&w.env));
    assert!(w.vault.try_set_oracle(&attacker).is_err());
    mock(&w.vault.address, "pin_current_oracle_code", ().into_val(&w.env));
    assert!(w.vault.try_pin_current_oracle_code().is_err());
    // A real uploaded WASM, so the admin's upgrade would succeed: only the
    // missing authorization makes these fail.
    let fake = w.env.deployer().upload_contract_wasm(ORACLE_V2_WASM);
    for c in [&w.oracle.address, &w.stable.address, &w.vault.address, &w.pool.address] {
        mock(c, "upgrade", (fake.clone(),).into_val(&w.env));
        let failed = match c {
            c if *c == w.oracle.address => w.oracle.try_upgrade(&fake).is_err(),
            c if *c == w.stable.address => w.stable.try_upgrade(&fake).is_err(),
            c if *c == w.vault.address => w.vault.try_upgrade(&fake).is_err(),
            _ => w.pool.try_upgrade(&fake).is_err(),
        };
        assert!(failed, "non-admin upgrade must fail");
        assert!(
            diagnostics(&w.env).contains("Unauthorized function call for address"),
            "and it fails on the admin check, not on the WASM"
        );
    }

    assert_eq!(w.stable.minter(), w.vault.address);
    assert_eq!(w.vault.liquidation_pool(), w.pool.address);

    w.env.mock_all_auths();
    w.vault.set_oracle(&w.oracle.address);
    assert_eq!(
        w.env.auths(),
        std::vec![(
            w.admin.clone(),
            AuthorizedInvocation {
                function: AuthorizedFunction::Contract((
                    w.vault.address.clone(),
                    Symbol::new(&w.env, "set_oracle"),
                    (w.oracle.address.clone(),).into_val(&w.env),
                )),
                sub_invocations: std::vec![],
            }
        )]
    );
}

/// Caatinga replays every `postDeploy` hook on every full `ctg deploy`, so
/// replaying the whole wiring must change nothing.
#[test]
fn wiring_hooks_are_safe_to_replay() {
    let w = World::new(false);
    let (alice, _) = w.with_positions();
    for _ in 0..3 {
        w.stable.set_minter(&w.vault.address);
        w.vault.set_liquidation_pool(&w.pool.address);
        w.vault.set_oracle(&w.oracle.address);
        assert!(!w.oracle.set_price(&w.admin, &XLM, &(2 * UNIT), &NOW));
    }
    assert_eq!(w.stable.minter(), w.vault.address);
    assert_eq!(w.vault.position(&alice).debt, 1_000 * UNIT);
    assert_eq!(w.oracle.get_price(&XLM).price, 2 * UNIT);
}

// ---------------------------------------------------------------- reentrancy

/// Test 9: a malicious oracle that calls back into the vault mid-borrow is
/// stopped by the host itself: re-entry into a contract already on the call
/// stack is refused with Error(Context, InvalidAction).
#[test]
fn reentrant_oracle_is_blocked_by_the_host() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    let evil = w.env.register(EvilOracle, (w.vault.address.clone(),));
    w.vault.set_oracle(&evil);

    let err = w
        .vault
        .try_deposit_and_borrow(&alice, &(1_000 * UNIT), &UNIT)
        .unwrap_err()
        .unwrap_err();
    assert_eq!(err, nested_call_failed().into());
    assert!(
        diagnostics(&w.env).contains("Contract re-entry is not allowed"),
        "fails because of the re-entry guard, not some other trap"
    );
    assert_eq!(w.vault.position(&alice), Position::default());
}

// ----------------------------------------------------- oracle as dependency

/// Test 10a: a price older than `max_price_age` halts borrowing.
#[test]
fn stale_price_halts_borrowing() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    let priced_at = w.oracle.get_price(&XLM).timestamp;
    w.env.ledger().set_timestamp(priced_at + 3_601);
    assert_eq!(
        w.vault.try_deposit_and_borrow(&alice, &(1_000 * UNIT), &UNIT),
        Err(Ok(VaultError::StalePrice))
    );
}

/// Test 11: an in-place `upgrade` keeps the oracle's contract ID and its
/// stored prices, so an unpinned vault keeps working unchanged.
#[test]
fn in_place_oracle_upgrade_keeps_vault_working() {
    let w = World::new(true);
    let alice = w.funded_user(10_000 * UNIT);
    assert_eq!(w.oracle.version(), 1);

    let before: PriceData = w.oracle.get_price(&XLM);
    let v2 = w.env.deployer().upload_contract_wasm(ORACLE_V2_WASM);
    w.oracle.upgrade(&v2);

    assert_eq!(w.oracle.version(), 2);
    assert_eq!(w.vault.oracle(), w.oracle.address);
    assert_eq!(w.oracle.get_price(&XLM), before, "storage survives the code swap");
    w.vault.deposit_and_borrow(&alice, &(1_000 * UNIT), &(1_000 * UNIT));
}

/// Test 10b: with the oracle's code pinned, the same in-place upgrade halts
/// borrowing and liquidation until the admin reviews and re-pins.
#[test]
fn pinned_oracle_code_change_halts_vault_until_repinned() {
    let w = World::new(true);
    let (alice, _) = w.with_positions();
    let pinned = w.vault.pin_current_oracle_code();
    assert_eq!(w.vault.pinned_oracle_hash(), Some(pinned.clone()));

    let v2 = w.env.deployer().upload_contract_wasm(ORACLE_V2_WASM);
    w.oracle.upgrade(&v2);
    w.set_price(14 * UNIT / 10);

    let bob2 = w.funded_user(10_000 * UNIT);
    assert_eq!(
        w.vault.try_deposit_and_borrow(&bob2, &(1_000 * UNIT), &UNIT),
        Err(Ok(VaultError::OracleCodeChanged))
    );
    assert_eq!(
        w.pool.try_liquidate(&alice).unwrap_err().unwrap_err(),
        Error::from_contract_error(VaultError::OracleCodeChanged as u32).into()
    );

    assert_eq!(w.vault.pin_current_oracle_code(), v2);
    assert_ne!(pinned, v2);
    w.pool.liquidate(&alice);
    assert_eq!(w.vault.position(&alice), Position::default());
}

/// A redeploy (new contract ID) leaves the vault on the OLD oracle until
/// `set_oracle` (the `ctg wire` hook) re-points it: the stale-dependency trap.
#[test]
fn redeployed_oracle_is_ignored_until_rewired() {
    let w = World::new(false);
    let alice = w.funded_user(10_000 * UNIT);
    let new_oracle = OracleClient::new(&w.env, &w.env.register(Oracle, (w.admin.clone(),)));
    new_oracle.set_price(&w.admin, &XLM, &UNIT, &NOW);

    assert_ne!(w.vault.oracle(), new_oracle.address);
    // Still priced by the old oracle (2.00): 1300 cBRL against 1000 XLM is OK.
    w.vault.deposit_and_borrow(&alice, &(1_000 * UNIT), &(1_300 * UNIT));

    w.vault.set_oracle(&new_oracle.address); // what `ctg wire` replays
    assert_eq!(w.vault.oracle(), new_oracle.address);
    assert!(w.vault.is_liquidatable(&alice));
}

// ------------------------------------------------------------ test doubles

/// A pool that forgets `authorize_as_current_contract`.
#[contract]
pub struct BadPool;

#[contractimpl]
impl BadPool {
    pub fn liquidate(env: Env, vault: Address, borrower: Address) -> (i128, i128) {
        VaultClient::new(&env, &vault).liquidate(&borrower)
    }
}

/// An oracle that calls back into the vault while the vault is mid-call.
#[contract]
pub struct EvilOracle;

#[contractimpl]
impl EvilOracle {
    pub fn __constructor(env: Env, vault: Address) {
        env.storage().instance().set(&symbol_short!("vault"), &vault);
    }

    pub fn get_price(env: Env, _asset: Symbol) -> PriceData {
        let vault: Address = env.storage().instance().get(&symbol_short!("vault")).unwrap();
        CdpVaultClient::new(&env, &vault).mcr_bps();
        PriceData { price: 2 * UNIT, timestamp: env.ledger().timestamp() }
    }
}
