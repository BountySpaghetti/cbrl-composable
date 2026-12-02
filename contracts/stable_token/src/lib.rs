#![no_std]
//! cBRL: a SEP-41 token that only one address (the minter) can mint.
//!
//! The minter is the `cdp_vault`, but the vault depends on this token, so
//! this contract cannot take the vault's ID in its constructor (Caatinga's
//! `dependsOn` graph must be acyclic). `set_minter` closes that loop after
//! deploy, through a `ctg wire` hook. It overwrites, so replaying the hook on
//! every deploy is harmless.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, Address,
    BytesN, Env, String,
};

pub const CONTRACT_VERSION: u32 = 1;

const DAY_IN_LEDGERS: u32 = 17_280;
const INSTANCE_TTL: u32 = 30 * DAY_IN_LEDGERS;
const BALANCE_TTL: u32 = 30 * DAY_IN_LEDGERS;

#[contracttype]
pub enum DataKey {
    Admin,
    Minter,
    Decimals,
    Name,
    Symbol,
    TotalSupply,
    Balance(Address),
    Allowance(Address, Address),
}

#[contracttype]
#[derive(Clone)]
pub struct AllowanceValue {
    pub amount: i128,
    pub expiration_ledger: u32,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum TokenError {
    NegativeAmount = 1,
    InsufficientBalance = 2,
    InsufficientAllowance = 3,
    MinterNotSet = 4,
    InvalidExpiration = 5,
}

#[contractevent]
pub struct Mint {
    #[topic]
    pub to: Address,
    pub amount: i128,
}

#[contractevent]
pub struct Burn {
    #[topic]
    pub from: Address,
    pub amount: i128,
}

#[contractevent]
pub struct Transfer {
    #[topic]
    pub from: Address,
    #[topic]
    pub to: Address,
    pub amount: i128,
}

#[contractevent]
pub struct Approve {
    #[topic]
    pub from: Address,
    #[topic]
    pub spender: Address,
    pub amount: i128,
    pub expiration_ledger: u32,
}

#[contractevent]
pub struct MinterSet {
    pub minter: Address,
}

#[contract]
pub struct StableToken;

fn check_nonnegative(env: &Env, amount: i128) {
    if amount < 0 {
        panic_with_error!(env, TokenError::NegativeAmount);
    }
}

fn balance_of(env: &Env, who: &Address) -> i128 {
    env.storage()
        .persistent()
        .get(&DataKey::Balance(who.clone()))
        .unwrap_or(0)
}

fn set_balance(env: &Env, who: &Address, amount: i128) {
    let key = DataKey::Balance(who.clone());
    env.storage().persistent().set(&key, &amount);
    env.storage()
        .persistent()
        .extend_ttl(&key, BALANCE_TTL - DAY_IN_LEDGERS, BALANCE_TTL);
}

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_TTL - DAY_IN_LEDGERS, INSTANCE_TTL);
}

fn debit(env: &Env, who: &Address, amount: i128) {
    let bal = balance_of(env, who);
    if bal < amount {
        panic_with_error!(env, TokenError::InsufficientBalance);
    }
    set_balance(env, who, bal - amount);
}

fn credit(env: &Env, who: &Address, amount: i128) {
    set_balance(env, who, balance_of(env, who) + amount);
}

fn supply(env: &Env) -> i128 {
    bump_instance(env);
    env.storage().instance().get(&DataKey::TotalSupply).unwrap_or(0)
}

fn spend_allowance(env: &Env, from: &Address, spender: &Address, amount: i128) {
    let key = DataKey::Allowance(from.clone(), spender.clone());
    let current: Option<AllowanceValue> = env.storage().temporary().get(&key);
    let current = match current {
        Some(a) if a.expiration_ledger >= env.ledger().sequence() => a,
        _ => panic_with_error!(env, TokenError::InsufficientAllowance),
    };
    if current.amount < amount {
        panic_with_error!(env, TokenError::InsufficientAllowance);
    }
    env.storage().temporary().set(
        &key,
        &AllowanceValue {
            amount: current.amount - amount,
            expiration_ledger: current.expiration_ledger,
        },
    );
}

#[contractimpl]
impl StableToken {
    pub fn __constructor(env: Env, admin: Address, decimal: u32, name: String, symbol: String) {
        let s = env.storage().instance();
        s.set(&DataKey::Admin, &admin);
        s.set(&DataKey::Decimals, &decimal);
        s.set(&DataKey::Name, &name);
        s.set(&DataKey::Symbol, &symbol);
    }

    // ---- wiring (admin) ----

    /// Overwrites the minter. Called by the `ctg wire` hook with
    /// `${contracts.cdp_vault.contractId}`; safe to replay.
    pub fn set_minter(env: Env, minter: Address) {
        Self::admin(env.clone()).require_auth();
        env.storage().instance().set(&DataKey::Minter, &minter);
        bump_instance(&env);
        MinterSet { minter }.publish(&env);
    }

    pub fn minter(env: Env) -> Result<Address, TokenError> {
        env.storage()
            .instance()
            .get(&DataKey::Minter)
            .ok_or(TokenError::MinterNotSet)
    }

    pub fn admin(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Admin).unwrap()
    }

    // ---- supply ----

    /// Only the wired minter. When the vault calls this directly, its
    /// `require_auth` passes with no signature: the vault is the invoker.
    pub fn mint(env: Env, to: Address, amount: i128) -> Result<(), TokenError> {
        check_nonnegative(&env, amount);
        Self::minter(env.clone())?.require_auth();
        credit(&env, &to, amount);
        env.storage()
            .instance()
            .set(&DataKey::TotalSupply, &(supply(&env) + amount));
        Mint { to, amount }.publish(&env);
        Ok(())
    }

    pub fn total_supply(env: Env) -> i128 {
        supply(&env)
    }

    // ---- SEP-41 ----

    pub fn balance(env: Env, id: Address) -> i128 {
        balance_of(&env, &id)
    }

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        check_nonnegative(&env, amount);
        from.require_auth();
        bump_instance(&env);
        debit(&env, &from, amount);
        credit(&env, &to, amount);
        Transfer { from, to, amount }.publish(&env);
    }

    pub fn transfer_from(env: Env, spender: Address, from: Address, to: Address, amount: i128) {
        check_nonnegative(&env, amount);
        spender.require_auth();
        bump_instance(&env);
        spend_allowance(&env, &from, &spender, amount);
        debit(&env, &from, amount);
        credit(&env, &to, amount);
        Transfer { from, to, amount }.publish(&env);
    }

    pub fn approve(env: Env, from: Address, spender: Address, amount: i128, expiration_ledger: u32) {
        check_nonnegative(&env, amount);
        from.require_auth();
        if amount > 0 && expiration_ledger < env.ledger().sequence() {
            panic_with_error!(&env, TokenError::InvalidExpiration);
        }
        let key = DataKey::Allowance(from.clone(), spender.clone());
        env.storage()
            .temporary()
            .set(&key, &AllowanceValue { amount, expiration_ledger });
        if amount > 0 {
            let live_for = expiration_ledger - env.ledger().sequence();
            env.storage().temporary().extend_ttl(&key, live_for, live_for);
        }
        Approve { from, spender, amount, expiration_ledger }.publish(&env);
    }

    pub fn allowance(env: Env, from: Address, spender: Address) -> i128 {
        let v: Option<AllowanceValue> = env
            .storage()
            .temporary()
            .get(&DataKey::Allowance(from, spender));
        match v {
            Some(a) if a.expiration_ledger >= env.ledger().sequence() => a.amount,
            _ => 0,
        }
    }

    /// `from` must authorize. In a liquidation the holder is the
    /// `liquidation_pool` and the caller is the vault, two hops away, so the
    /// pool pre-authorizes this exact call with `authorize_as_current_contract`.
    pub fn burn(env: Env, from: Address, amount: i128) {
        check_nonnegative(&env, amount);
        from.require_auth();
        debit(&env, &from, amount);
        env.storage()
            .instance()
            .set(&DataKey::TotalSupply, &(supply(&env) - amount));
        Burn { from, amount }.publish(&env);
    }

    pub fn burn_from(env: Env, spender: Address, from: Address, amount: i128) {
        check_nonnegative(&env, amount);
        spender.require_auth();
        spend_allowance(&env, &from, &spender, amount);
        debit(&env, &from, amount);
        env.storage()
            .instance()
            .set(&DataKey::TotalSupply, &(supply(&env) - amount));
        Burn { from, amount }.publish(&env);
    }

    pub fn decimals(env: Env) -> u32 {
        env.storage().instance().get(&DataKey::Decimals).unwrap()
    }

    pub fn name(env: Env) -> String {
        env.storage().instance().get(&DataKey::Name).unwrap()
    }

    pub fn symbol(env: Env) -> String {
        env.storage().instance().get(&DataKey::Symbol).unwrap()
    }

    pub fn version(_env: Env) -> u32 {
        CONTRACT_VERSION
    }

    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        Self::admin(env.clone()).require_auth();
        env.deployer().update_current_contract_wasm(new_wasm_hash);
    }
}
