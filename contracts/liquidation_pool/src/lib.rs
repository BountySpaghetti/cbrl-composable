#![no_std]
//! liquidation_pool: holders deposit cBRL and anyone can trigger the
//! liquidation of an under-collateralized vault position. The pool's cBRL is
//! burned to cancel the debt and the pool receives XLM worth the debt plus a
//! 10% bonus. Withdrawals pay out a share of both the cBRL and the XLM.
//!
//! Accounting uses internal totals (`PoolCbrl`, `PoolXlm`), not token
//! balances, so tokens sent straight to the pool can't move the share price.
//! New shares are priced against the whole pool, with its XLM valued at the
//! vault's (pinned, non-stale) oracle price.
//!
//! Authorization: the vault burns cBRL *from the pool*, but the call path is
//! pool -> vault -> token, so the token's `pool.require_auth()` is two hops
//! from the pool. A contract is only authorized automatically for calls it
//! makes itself, so `liquidate` allows exactly one `burn(pool, debt)` with
//! `authorize_as_current_contract` right before calling the vault.

use soroban_sdk::{
    auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation},
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype,
    token::TokenClient, vec, Address, BytesN, Env, IntoVal, Symbol,
};

pub const CONTRACT_VERSION: u32 = 1;
const PRICE_SCALE: i128 = 10_000_000;

const DAY_IN_LEDGERS: u32 = 17_280;
const INSTANCE_TTL: u32 = 30 * DAY_IN_LEDGERS;
const SHARES_TTL: u32 = 30 * DAY_IN_LEDGERS;

/// Mirrors `cdp_vault::Position` field for field.
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Position {
    pub collateral: i128,
    pub debt: i128,
}

#[contractclient(name = "VaultClient")]
pub trait VaultInterface {
    fn position(env: Env, user: Address) -> Position;
    fn liquidate(env: Env, borrower: Address) -> (i128, i128);
    fn collateral(env: Env) -> Address;
    fn collateral_price(env: Env) -> i128;
}

#[contracttype]
pub enum DataKey {
    Admin,
    Vault,
    Stable,
    TotalShares,
    PoolCbrl,
    PoolXlm,
    Shares(Address),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
/// Codes start at 101 so they can't be confused with the vault's errors,
/// which pass through `liquidate` unchanged.
pub enum PoolError {
    InvalidAmount = 101,
    InsufficientShares = 102,
    NothingToLiquidate = 103,
    InsufficientPoolFunds = 104,
    ZeroShares = 105,
}

#[contractevent]
pub struct Deposited {
    #[topic]
    pub user: Address,
    pub amount: i128,
    pub shares: i128,
}

#[contractevent]
pub struct Withdrawn {
    #[topic]
    pub user: Address,
    pub shares: i128,
    pub cbrl: i128,
    pub xlm: i128,
}

#[contractevent]
pub struct LiquidationExecuted {
    #[topic]
    pub borrower: Address,
    pub debt_burned: i128,
    pub collateral_received: i128,
}

#[contract]
pub struct LiquidationPool;

fn get<V: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>(env: &Env, key: &DataKey) -> V {
    env.storage().instance().get(key).unwrap()
}

fn read_amount(env: &Env, key: &DataKey) -> i128 {
    env.storage().instance().get(key).unwrap_or(0)
}

fn set_amount(env: &Env, key: &DataKey, value: i128) {
    env.storage().instance().set(key, &value);
}

fn shares_of(env: &Env, user: &Address) -> i128 {
    env.storage()
        .persistent()
        .get(&DataKey::Shares(user.clone()))
        .unwrap_or(0)
}

fn set_shares(env: &Env, user: &Address, shares: i128) {
    let key = DataKey::Shares(user.clone());
    if shares == 0 {
        env.storage().persistent().remove(&key);
    } else {
        env.storage().persistent().set(&key, &shares);
        env.storage()
            .persistent()
            .extend_ttl(&key, SHARES_TTL - DAY_IN_LEDGERS, SHARES_TTL);
    }
}

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_TTL - DAY_IN_LEDGERS, INSTANCE_TTL);
}

#[contractimpl]
impl LiquidationPool {
    /// `vault` and `stable` arrive as `${contracts.X.contractId}` placeholders.
    pub fn __constructor(env: Env, admin: Address, vault: Address, stable: Address) {
        let s = env.storage().instance();
        s.set(&DataKey::Admin, &admin);
        s.set(&DataKey::Vault, &vault);
        s.set(&DataKey::Stable, &stable);
    }

    /// One user signature covers this call and the nested
    /// `cbrl.transfer(user -> pool)`.
    pub fn deposit(env: Env, user: Address, amount: i128) -> Result<i128, PoolError> {
        user.require_auth();
        bump_instance(&env);
        if amount <= 0 {
            return Err(PoolError::InvalidAmount);
        }
        let total = read_amount(&env, &DataKey::TotalShares);
        let pool_cbrl = read_amount(&env, &DataKey::PoolCbrl);
        let pool_xlm = read_amount(&env, &DataKey::PoolXlm);

        // Pool value in cBRL; XLM is only priced when the pool holds some.
        let mut value = pool_cbrl;
        if pool_xlm > 0 {
            let vault: Address = get(&env, &DataKey::Vault);
            let price = VaultClient::new(&env, &vault).collateral_price();
            value += pool_xlm * price / PRICE_SCALE;
        }
        let minted = if total == 0 || value == 0 {
            amount
        } else {
            amount * total / value
        };
        if minted == 0 {
            return Err(PoolError::ZeroShares);
        }

        set_shares(&env, &user, shares_of(&env, &user) + minted);
        set_amount(&env, &DataKey::TotalShares, total + minted);
        set_amount(&env, &DataKey::PoolCbrl, pool_cbrl + amount);
        let stable: Address = get(&env, &DataKey::Stable);
        TokenClient::new(&env, &stable).transfer(&user, &env.current_contract_address(), &amount);
        Deposited { user, amount, shares: minted }.publish(&env);
        Ok(minted)
    }

    /// Burns `shares` and pays out the same fraction of the pool's cBRL and
    /// XLM. The pool pays from its own balance, so it needs no extra auth.
    pub fn withdraw(env: Env, user: Address, shares: i128) -> Result<(i128, i128), PoolError> {
        user.require_auth();
        bump_instance(&env);
        let held = shares_of(&env, &user);
        if shares <= 0 {
            return Err(PoolError::InvalidAmount);
        }
        if shares > held {
            return Err(PoolError::InsufficientShares);
        }
        let total = read_amount(&env, &DataKey::TotalShares);
        let pool_cbrl = read_amount(&env, &DataKey::PoolCbrl);
        let pool_xlm = read_amount(&env, &DataKey::PoolXlm);
        let cbrl_out = pool_cbrl * shares / total;
        let xlm_out = pool_xlm * shares / total;

        set_shares(&env, &user, held - shares);
        set_amount(&env, &DataKey::TotalShares, total - shares);
        set_amount(&env, &DataKey::PoolCbrl, pool_cbrl - cbrl_out);
        set_amount(&env, &DataKey::PoolXlm, pool_xlm - xlm_out);

        let me = env.current_contract_address();
        if cbrl_out > 0 {
            let stable: Address = get(&env, &DataKey::Stable);
            TokenClient::new(&env, &stable).transfer(&me, &user, &cbrl_out);
        }
        if xlm_out > 0 {
            let vault: Address = get(&env, &DataKey::Vault);
            let xlm = VaultClient::new(&env, &vault).collateral();
            TokenClient::new(&env, &xlm).transfer(&me, &user, &xlm_out);
        }
        Withdrawn { user, shares, cbrl: cbrl_out, xlm: xlm_out }.publish(&env);
        Ok((cbrl_out, xlm_out))
    }

    /// Anyone can call this.
    pub fn liquidate(env: Env, borrower: Address) -> Result<(i128, i128), PoolError> {
        bump_instance(&env);
        let me = env.current_contract_address();
        let vault: Address = get(&env, &DataKey::Vault);
        let stable: Address = get(&env, &DataKey::Stable);
        let vault_client = VaultClient::new(&env, &vault);

        let debt = vault_client.position(&borrower).debt;
        if debt == 0 {
            return Err(PoolError::NothingToLiquidate);
        }
        let pool_cbrl = read_amount(&env, &DataKey::PoolCbrl);
        if pool_cbrl < debt {
            return Err(PoolError::InsufficientPoolFunds);
        }

        // Allow exactly one burn of exactly `debt` from this pool. This only
        // covers the NEXT contract call, so nothing may go between this and
        // `vault_client.liquidate`.
        env.authorize_as_current_contract(vec![
            &env,
            InvokerContractAuthEntry::Contract(SubContractInvocation {
                context: ContractContext {
                    contract: stable,
                    fn_name: Symbol::new(&env, "burn"),
                    args: (me, debt).into_val(&env),
                },
                sub_invocations: vec![&env],
            }),
        ]);
        let (burned, seized) = vault_client.liquidate(&borrower);

        set_amount(&env, &DataKey::PoolCbrl, pool_cbrl - burned);
        set_amount(&env, &DataKey::PoolXlm, read_amount(&env, &DataKey::PoolXlm) + seized);
        LiquidationExecuted {
            borrower,
            debt_burned: burned,
            collateral_received: seized,
        }
        .publish(&env);
        Ok((burned, seized))
    }

    // ---- views ----

    pub fn shares(env: Env, user: Address) -> i128 {
        shares_of(&env, &user)
    }

    pub fn total_shares(env: Env) -> i128 {
        read_amount(&env, &DataKey::TotalShares)
    }

    /// `(cBRL, XLM)` the pool accounts for. Tokens sent to the pool directly
    /// are not counted.
    pub fn reserves(env: Env) -> (i128, i128) {
        (read_amount(&env, &DataKey::PoolCbrl), read_amount(&env, &DataKey::PoolXlm))
    }

    pub fn vault(env: Env) -> Address {
        get(&env, &DataKey::Vault)
    }

    pub fn stable(env: Env) -> Address {
        get(&env, &DataKey::Stable)
    }

    pub fn admin(env: Env) -> Address {
        get(&env, &DataKey::Admin)
    }

    pub fn version(_env: Env) -> u32 {
        CONTRACT_VERSION
    }

    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        Self::admin(env.clone()).require_auth();
        env.deployer().update_current_contract_wasm(new_wasm_hash);
    }
}
