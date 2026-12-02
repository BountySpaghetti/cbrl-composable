#![no_std]
//! liquidation_pool: depositors stake cBRL; anyone can trigger the
//! liquidation of an under-collateralized vault position. The pool's cBRL is
//! burned to cancel the bad debt and the seized XLM goes to the pool, so
//! depositors swap cBRL for discounted XLM. Withdrawals pay out a pro-rata
//! share of both balances.
//!
//! The interesting part is authorization. The vault burns cBRL *from the
//! pool*, but the call path is pool -> vault -> token, so the token's
//! `pool.require_auth()` is two hops away from the pool. A contract's
//! automatic authority only covers its direct calls, so `liquidate` grants
//! exactly one `burn(pool, debt)` with `authorize_as_current_contract`
//! right before calling the vault.

use soroban_sdk::{
    auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation},
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype,
    token::TokenClient, vec, Address, BytesN, Env, IntoVal, Symbol,
};

pub const CONTRACT_VERSION: u32 = 1;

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
}

#[contracttype]
pub enum DataKey {
    Admin,
    Vault,
    Stable,
    TotalShares,
    Shares(Address),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum PoolError {
    InvalidAmount = 1,
    InsufficientShares = 2,
    NothingToLiquidate = 3,
    InsufficientPoolFunds = 4,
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

fn shares_of(env: &Env, user: &Address) -> i128 {
    env.storage()
        .persistent()
        .get(&DataKey::Shares(user.clone()))
        .unwrap_or(0)
}

fn total_shares(env: &Env) -> i128 {
    env.storage().instance().get(&DataKey::TotalShares).unwrap_or(0)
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
        if amount <= 0 {
            return Err(PoolError::InvalidAmount);
        }
        let stable: Address = get(&env, &DataKey::Stable);
        let token = TokenClient::new(&env, &stable);
        let me = env.current_contract_address();
        let pool_cbrl = token.balance(&me);
        let total = total_shares(&env);
        let minted = if total == 0 || pool_cbrl == 0 {
            amount
        } else {
            amount * total / pool_cbrl
        };
        env.storage()
            .persistent()
            .set(&DataKey::Shares(user.clone()), &(shares_of(&env, &user) + minted));
        env.storage().instance().set(&DataKey::TotalShares, &(total + minted));
        token.transfer(&user, &me, &amount);
        Deposited { user, amount, shares: minted }.publish(&env);
        Ok(minted)
    }

    /// Burns `shares` and pays out the same fraction of the pool's cBRL and
    /// XLM. The pool pays from its own balance, so it needs no extra auth.
    pub fn withdraw(env: Env, user: Address, shares: i128) -> Result<(i128, i128), PoolError> {
        user.require_auth();
        let held = shares_of(&env, &user);
        if shares <= 0 {
            return Err(PoolError::InvalidAmount);
        }
        if shares > held {
            return Err(PoolError::InsufficientShares);
        }
        let me = env.current_contract_address();
        let stable: Address = get(&env, &DataKey::Stable);
        let vault: Address = get(&env, &DataKey::Vault);
        let xlm = VaultClient::new(&env, &vault).collateral();
        let cbrl_token = TokenClient::new(&env, &stable);
        let xlm_token = TokenClient::new(&env, &xlm);
        let total = total_shares(&env);
        let cbrl_out = cbrl_token.balance(&me) * shares / total;
        let xlm_out = xlm_token.balance(&me) * shares / total;
        env.storage()
            .persistent()
            .set(&DataKey::Shares(user.clone()), &(held - shares));
        env.storage().instance().set(&DataKey::TotalShares, &(total - shares));
        if cbrl_out > 0 {
            cbrl_token.transfer(&me, &user, &cbrl_out);
        }
        if xlm_out > 0 {
            xlm_token.transfer(&me, &user, &xlm_out);
        }
        Withdrawn { user, shares, cbrl: cbrl_out, xlm: xlm_out }.publish(&env);
        Ok((cbrl_out, xlm_out))
    }

    /// Permissionless keeper entry point.
    pub fn liquidate(env: Env, borrower: Address) -> Result<(i128, i128), PoolError> {
        let me = env.current_contract_address();
        let vault: Address = get(&env, &DataKey::Vault);
        let stable: Address = get(&env, &DataKey::Stable);
        let vault_client = VaultClient::new(&env, &vault);

        let debt = vault_client.position(&borrower).debt;
        if debt == 0 {
            return Err(PoolError::NothingToLiquidate);
        }
        if TokenClient::new(&env, &stable).balance(&me) < debt {
            return Err(PoolError::InsufficientPoolFunds);
        }

        // Grant exactly one burn of exactly `debt` from this pool. The grant
        // covers only the NEXT contract call, so nothing may sit between
        // this and `vault_client.liquidate`.
        env.authorize_as_current_contract(vec![
            &env,
            InvokerContractAuthEntry::Contract(SubContractInvocation {
                context: ContractContext {
                    contract: stable.clone(),
                    fn_name: Symbol::new(&env, "burn"),
                    args: (me.clone(), debt).into_val(&env),
                },
                sub_invocations: vec![&env],
            }),
        ]);
        let (burned, seized) = vault_client.liquidate(&borrower);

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
        total_shares(&env)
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
