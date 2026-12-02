#![no_std]
//! cdp_vault: lock XLM, borrow cBRL against it at a minimum collateral
//! ratio, priced by `oracle`. Under-collateralized positions can only be
//! liquidated by the wired `liquidation_pool`, which burns its own cBRL to
//! cover the debt and receives the XLM.
//!
//! Every price read first checks that the oracle is still running the exact
//! code that was pinned (`pin_current_oracle_code`). An upgraded or swapped
//! oracle therefore halts borrowing and liquidations instead of silently
//! changing their behaviour. Re-pinning is an explicit admin step.

use soroban_sdk::{
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype,
    panic_with_error, symbol_short, token::TokenClient, Address, BytesN, Env, Executable, Symbol,
};

pub const CONTRACT_VERSION: u32 = 1;
pub const COLLATERAL_ASSET: Symbol = symbol_short!("XLM");
/// Oracle prices and both tokens use 7 decimals.
pub const PRICE_SCALE: i128 = 10_000_000;
pub const BPS: i128 = 10_000;
/// A liquidation takes XLM worth the debt plus this bonus (10%); whatever is
/// left goes back to the borrower.
pub const LIQUIDATION_BONUS_BPS: i128 = 1_000;

const DAY_IN_LEDGERS: u32 = 17_280;
const INSTANCE_TTL: u32 = 30 * DAY_IN_LEDGERS;
const POSITION_TTL: u32 = 30 * DAY_IN_LEDGERS;

// ---- what the vault needs from its dependencies ----

/// Mirrors `oracle::PriceData` field for field, so the value decodes as-is.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceData {
    pub price: i128,
    pub timestamp: u64,
}

#[contractclient(name = "OracleClient")]
pub trait OracleInterface {
    fn get_price(env: Env, asset: Symbol) -> PriceData;
}

#[contractclient(name = "MintClient")]
pub trait Mintable {
    fn mint(env: Env, to: Address, amount: i128);
}

// ---- state ----

#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Position {
    pub collateral: i128,
    pub debt: i128,
}

#[contracttype]
pub enum DataKey {
    Admin,
    Oracle,
    Stable,
    Collateral,
    Pool,
    McrBps,
    MaxPriceAge,
    PinnedOracle,
    Position(Address),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VaultError {
    PoolNotSet = 1,
    InvalidAmount = 2,
    NoPosition = 3,
    BelowMinimumRatio = 4,
    NotLiquidatable = 5,
    StalePrice = 6,
    OracleCodeChanged = 7,
    OracleNotWasm = 8,
    ExceedsPosition = 9,
    InvalidConfig = 10,
}

#[contractevent]
pub struct Borrowed {
    #[topic]
    pub user: Address,
    pub collateral_added: i128,
    pub debt_added: i128,
}

#[contractevent]
pub struct Repaid {
    #[topic]
    pub user: Address,
    pub debt_repaid: i128,
    pub collateral_withdrawn: i128,
}

#[contractevent]
pub struct Liquidated {
    #[topic]
    pub borrower: Address,
    pub debt_burned: i128,
    pub collateral_seized: i128,
    pub collateral_returned: i128,
}

#[contractevent]
pub struct OraclePinned {
    pub oracle: Address,
    pub wasm_hash: BytesN<32>,
}

#[contract]
pub struct CdpVault;

fn get<V: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>(env: &Env, key: &DataKey) -> V {
    env.storage().instance().get(key).unwrap()
}

fn load_position(env: &Env, user: &Address) -> Position {
    env.storage()
        .persistent()
        .get(&DataKey::Position(user.clone()))
        .unwrap_or_default()
}

fn store_position(env: &Env, user: &Address, pos: &Position) {
    let key = DataKey::Position(user.clone());
    if pos.collateral == 0 && pos.debt == 0 {
        env.storage().persistent().remove(&key);
    } else {
        env.storage().persistent().set(&key, pos);
        env.storage()
            .persistent()
            .extend_ttl(&key, POSITION_TTL - DAY_IN_LEDGERS, POSITION_TTL);
    }
}

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_TTL - DAY_IN_LEDGERS, INSTANCE_TTL);
}

/// Checks the pin BEFORE calling the oracle, so code that no longer matches
/// the pin never runs inside a vault operation.
fn read_price(env: &Env) -> Result<i128, VaultError> {
    let oracle: Address = get(env, &DataKey::Oracle);
    let pinned: Option<BytesN<32>> = env.storage().instance().get(&DataKey::PinnedOracle);
    if let Some(pin) = pinned {
        match oracle.executable() {
            Some(Executable::Wasm(hash)) if hash == pin => {}
            _ => return Err(VaultError::OracleCodeChanged),
        }
    }
    let data = OracleClient::new(env, &oracle).get_price(&COLLATERAL_ASSET);
    let max_age: u64 = get(env, &DataKey::MaxPriceAge);
    if env.ledger().timestamp() > data.timestamp.saturating_add(max_age) {
        return Err(VaultError::StalePrice);
    }
    Ok(data.price)
}

fn collateral_value(collateral: i128, price: i128) -> i128 {
    collateral * price / PRICE_SCALE
}

fn is_healthy(env: &Env, pos: &Position, price: i128) -> bool {
    let mcr: u32 = get(env, &DataKey::McrBps);
    pos.debt == 0 || collateral_value(pos.collateral, price) * BPS >= pos.debt * mcr as i128
}

#[contractimpl]
impl CdpVault {
    /// `oracle` and `stable` arrive as `${contracts.X.contractId}` placeholders
    /// (both are in `dependsOn`). `collateral` is the native XLM token
    /// contract, a literal ID: built-in asset contracts can't be dependencies.
    pub fn __constructor(
        env: Env,
        admin: Address,
        oracle: Address,
        stable: Address,
        collateral: Address,
        mcr_bps: u32,
        max_price_age: u64,
    ) {
        // Below 100% + the liquidation bonus, a liquidation could not cover it.
        if (mcr_bps as i128) < BPS + LIQUIDATION_BONUS_BPS || max_price_age == 0 {
            panic_with_error!(&env, VaultError::InvalidConfig);
        }
        let s = env.storage().instance();
        s.set(&DataKey::Admin, &admin);
        s.set(&DataKey::Oracle, &oracle);
        s.set(&DataKey::Stable, &stable);
        s.set(&DataKey::Collateral, &collateral);
        s.set(&DataKey::McrBps, &mcr_bps);
        s.set(&DataKey::MaxPriceAge, &max_price_age);
    }

    // ---- wiring (admin, overwrite-style: safe for `ctg wire` to replay) ----

    pub fn set_liquidation_pool(env: Env, pool: Address) {
        Self::admin(env.clone()).require_auth();
        env.storage().instance().set(&DataKey::Pool, &pool);
    }

    /// Re-points the vault after `ctg deploy oracle --upgrade` gives the
    /// oracle a new contract ID.
    pub fn set_oracle(env: Env, oracle: Address) {
        Self::admin(env.clone()).require_auth();
        env.storage().instance().set(&DataKey::Oracle, &oracle);
    }

    /// Pins the oracle's current WASM hash, read on-chain, so no hash has to
    /// be copied by hand (Caatinga has no wasmHash placeholder).
    pub fn pin_current_oracle_code(env: Env) -> Result<BytesN<32>, VaultError> {
        Self::admin(env.clone()).require_auth();
        let oracle: Address = get(&env, &DataKey::Oracle);
        match oracle.executable() {
            Some(Executable::Wasm(hash)) => {
                env.storage().instance().set(&DataKey::PinnedOracle, &hash);
                OraclePinned { oracle, wasm_hash: hash.clone() }.publish(&env);
                Ok(hash)
            }
            _ => Err(VaultError::OracleNotWasm),
        }
    }

    pub fn unpin_oracle_code(env: Env) {
        Self::admin(env.clone()).require_auth();
        env.storage().instance().remove(&DataKey::PinnedOracle);
    }

    // ---- user entry points ----

    /// One user signature covers the whole tree: this call plus the nested
    /// `xlm.transfer(user -> vault)`. The cBRL mint needs no user signature:
    /// the vault is the direct invoker of `mint`.
    pub fn deposit_and_borrow(
        env: Env,
        user: Address,
        collateral: i128,
        debt: i128,
    ) -> Result<Position, VaultError> {
        user.require_auth();
        bump_instance(&env);
        if collateral < 0 || debt < 0 || (collateral == 0 && debt == 0) {
            return Err(VaultError::InvalidAmount);
        }
        let mut pos = load_position(&env, &user);
        pos.collateral += collateral;
        pos.debt += debt;
        if debt > 0 && !is_healthy(&env, &pos, read_price(&env)?) {
            return Err(VaultError::BelowMinimumRatio);
        }
        // Effects before interactions.
        store_position(&env, &user, &pos);
        let me = env.current_contract_address();
        if collateral > 0 {
            let xlm: Address = get(&env, &DataKey::Collateral);
            TokenClient::new(&env, &xlm).transfer(&user, &me, &collateral);
        }
        if debt > 0 {
            let stable: Address = get(&env, &DataKey::Stable);
            MintClient::new(&env, &stable).mint(&user, &debt);
        }
        Borrowed { user, collateral_added: collateral, debt_added: debt }.publish(&env);
        Ok(pos)
    }

    /// Burns `repay` cBRL from the user (their signature covers the nested
    /// `burn`) and returns `withdraw` XLM, if the rest stays healthy.
    pub fn repay_and_withdraw(
        env: Env,
        user: Address,
        repay: i128,
        withdraw: i128,
    ) -> Result<Position, VaultError> {
        user.require_auth();
        bump_instance(&env);
        if repay < 0 || withdraw < 0 || (repay == 0 && withdraw == 0) {
            return Err(VaultError::InvalidAmount);
        }
        let mut pos = load_position(&env, &user);
        if pos.collateral == 0 && pos.debt == 0 {
            return Err(VaultError::NoPosition);
        }
        if repay > pos.debt || withdraw > pos.collateral {
            return Err(VaultError::ExceedsPosition);
        }
        pos.debt -= repay;
        pos.collateral -= withdraw;
        if withdraw > 0 && pos.debt > 0 && !is_healthy(&env, &pos, read_price(&env)?) {
            return Err(VaultError::BelowMinimumRatio);
        }
        store_position(&env, &user, &pos);
        if repay > 0 {
            let stable: Address = get(&env, &DataKey::Stable);
            TokenClient::new(&env, &stable).burn(&user, &repay);
        }
        if withdraw > 0 {
            let xlm: Address = get(&env, &DataKey::Collateral);
            TokenClient::new(&env, &xlm).transfer(&env.current_contract_address(), &user, &withdraw);
        }
        Repaid { user, debt_repaid: repay, collateral_withdrawn: withdraw }.publish(&env);
        Ok(pos)
    }

    /// Only the wired `liquidation_pool` may call this. Its `require_auth`
    /// passes automatically because the pool is the direct invoker. The
    /// `burn(pool, debt)` below needs the pool's authority two hops deep,
    /// which the pool grants beforehand with `authorize_as_current_contract`.
    ///
    /// The pool receives XLM worth the debt plus `LIQUIDATION_BONUS_BPS`
    /// (or all of it, if there isn't that much); the borrower gets the rest.
    /// Returns `(debt burned, XLM sent to the pool)`.
    pub fn liquidate(env: Env, borrower: Address) -> Result<(i128, i128), VaultError> {
        let pool: Address = env
            .storage()
            .instance()
            .get(&DataKey::Pool)
            .ok_or(VaultError::PoolNotSet)?;
        pool.require_auth();
        bump_instance(&env);
        let pos = load_position(&env, &borrower);
        if pos.debt == 0 {
            return Err(VaultError::NoPosition);
        }
        let price = read_price(&env)?;
        if is_healthy(&env, &pos, price) {
            return Err(VaultError::NotLiquidatable);
        }
        let owed = pos.debt * (BPS + LIQUIDATION_BONUS_BPS) * PRICE_SCALE / (BPS * price);
        let seized = owed.min(pos.collateral);
        let returned = pos.collateral - seized;

        store_position(&env, &borrower, &Position::default());
        let stable: Address = get(&env, &DataKey::Stable);
        TokenClient::new(&env, &stable).burn(&pool, &pos.debt);
        let xlm = TokenClient::new(&env, &get::<Address>(&env, &DataKey::Collateral));
        let me = env.current_contract_address();
        xlm.transfer(&me, &pool, &seized);
        if returned > 0 {
            xlm.transfer(&me, &borrower, &returned);
        }
        Liquidated {
            borrower,
            debt_burned: pos.debt,
            collateral_seized: seized,
            collateral_returned: returned,
        }
        .publish(&env);
        Ok((pos.debt, seized))
    }

    // ---- views ----

    pub fn position(env: Env, user: Address) -> Position {
        load_position(&env, &user)
    }

    /// Collateral value / debt, in basis points (15000 = 150%).
    /// `i128::MAX` when there is no debt.
    pub fn collateral_ratio_bps(env: Env, user: Address) -> Result<i128, VaultError> {
        let pos = load_position(&env, &user);
        if pos.debt == 0 {
            return Ok(i128::MAX);
        }
        let price = read_price(&env)?;
        Ok(collateral_value(pos.collateral, price) * BPS / pos.debt)
    }

    /// The current XLM price in BRL (7 decimals), after the pin and staleness
    /// checks. The pool uses it to value the XLM it holds.
    pub fn collateral_price(env: Env) -> Result<i128, VaultError> {
        read_price(&env)
    }

    pub fn is_liquidatable(env: Env, user: Address) -> Result<bool, VaultError> {
        let pos = load_position(&env, &user);
        Ok(pos.debt > 0 && !is_healthy(&env, &pos, read_price(&env)?))
    }

    pub fn admin(env: Env) -> Address {
        get(&env, &DataKey::Admin)
    }

    pub fn oracle(env: Env) -> Address {
        get(&env, &DataKey::Oracle)
    }

    pub fn stable(env: Env) -> Address {
        get(&env, &DataKey::Stable)
    }

    pub fn collateral(env: Env) -> Address {
        get(&env, &DataKey::Collateral)
    }

    pub fn liquidation_pool(env: Env) -> Result<Address, VaultError> {
        env.storage()
            .instance()
            .get(&DataKey::Pool)
            .ok_or(VaultError::PoolNotSet)
    }

    pub fn pinned_oracle_hash(env: Env) -> Option<BytesN<32>> {
        env.storage().instance().get(&DataKey::PinnedOracle)
    }

    pub fn mcr_bps(env: Env) -> u32 {
        get(&env, &DataKey::McrBps)
    }

    pub fn version(_env: Env) -> u32 {
        CONTRACT_VERSION
    }

    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        Self::admin(env.clone()).require_auth();
        env.deployer().update_current_contract_wasm(new_wasm_hash);
    }
}
