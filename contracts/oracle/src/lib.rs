#![no_std]
//! XLM/BRL price oracle. Ported from the earlier caatinga-price-oracle
//! submission, with one change that matters for Caatinga: the admin is set
//! in `__constructor` (via `deployArgs`) instead of a one-shot `initialize`,
//! because Caatinga replays every `postDeploy` hook on every full deploy and
//! a second `initialize` would fail.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, Address, BytesN, Env, Symbol,
};

/// Bump when shipping new WASM via `ctg upgrade oracle`. A compile-time
/// constant, so the upgraded code reports its own version with no migration.
/// The `v2` feature builds the "upgraded" oracle used by the dependency-upgrade
/// tests and the live `ctg upgrade oracle` demo: same storage, different code.
#[cfg(not(feature = "v2"))]
pub const CONTRACT_VERSION: u32 = 1;
#[cfg(feature = "v2")]
pub const CONTRACT_VERSION: u32 = 2;

/// Prices use 7 decimals, like XLM and cBRL: 10_000_000 = 1.0 BRL.
pub const DECIMALS: u32 = 7;
pub const MAX_PRICE: i128 = 1_000_000_000 * 10_000_000;
/// A price can't claim to be from further in the future than this. Without
/// it, a future timestamp would never go stale in the vault, and u64::MAX
/// would block every later update.
pub const MAX_FUTURE_SKEW: u64 = 60;

const DAY_IN_LEDGERS: u32 = 17_280;
const INSTANCE_TTL: u32 = 30 * DAY_IN_LEDGERS;
const PRICE_TTL: u32 = 30 * DAY_IN_LEDGERS;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceData {
    pub price: i128,
    pub timestamp: u64,
}

#[contracttype]
pub enum DataKey {
    Admin,
    Price(Symbol),
}

#[contractevent]
pub struct PriceUpdate {
    #[topic]
    pub asset: Symbol,
    pub price: i128,
    pub timestamp: u64,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum OracleError {
    Unauthorized = 1,
    AssetNotFound = 2,
    InvalidPrice = 3,
    TimestampInFuture = 4,
}

#[contract]
pub struct Oracle;

#[contractimpl]
impl Oracle {
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
    }

    pub fn admin(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Admin).unwrap()
    }

    /// Admin-gated price push. Idempotent on `timestamp`: a submission that
    /// is not strictly newer than the stored one returns `false` and changes
    /// nothing, so retries and replays are always safe.
    pub fn set_price(
        env: Env,
        caller: Address,
        asset: Symbol,
        price: i128,
        timestamp: u64,
    ) -> Result<bool, OracleError> {
        caller.require_auth();
        if caller != Self::admin(env.clone()) {
            return Err(OracleError::Unauthorized);
        }
        if price <= 0 || price > MAX_PRICE {
            return Err(OracleError::InvalidPrice);
        }
        if timestamp > env.ledger().timestamp() + MAX_FUTURE_SKEW {
            return Err(OracleError::TimestampInFuture);
        }
        env.storage().instance().extend_ttl(INSTANCE_TTL - DAY_IN_LEDGERS, INSTANCE_TTL);
        let key = DataKey::Price(asset.clone());
        if let Some(existing) = env.storage().persistent().get::<_, PriceData>(&key) {
            if timestamp <= existing.timestamp {
                return Ok(false);
            }
        }
        env.storage().persistent().set(&key, &PriceData { price, timestamp });
        env.storage().persistent().extend_ttl(&key, PRICE_TTL - DAY_IN_LEDGERS, PRICE_TTL);
        PriceUpdate { asset, price, timestamp }.publish(&env);
        Ok(true)
    }

    pub fn get_price(env: Env, asset: Symbol) -> Result<PriceData, OracleError> {
        env.storage()
            .persistent()
            .get(&DataKey::Price(asset))
            .ok_or(OracleError::AssetNotFound)
    }

    pub fn decimals(_env: Env) -> u32 {
        DECIMALS
    }

    pub fn version(_env: Env) -> u32 {
        CONTRACT_VERSION
    }

    /// Exactly `upgrade(new_wasm_hash)`: the only signature `ctg upgrade`
    /// can call. Authorized by the stored admin's signature.
    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        Self::admin(env.clone()).require_auth();
        env.deployer().update_current_contract_wasm(new_wasm_hash);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::{testutils::{Address as _, Ledger}, symbol_short};

    #[test]
    fn set_price_is_idempotent_on_timestamp() {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(1_000);
        let admin = Address::generate(&env);
        let id = env.register(Oracle, (&admin,));
        let c = OracleClient::new(&env, &id);
        let xlm = symbol_short!("XLM");
        assert!(c.set_price(&admin, &xlm, &20_000_000, &100));
        assert!(!c.set_price(&admin, &xlm, &1, &100));
        assert_eq!(c.get_price(&xlm).price, 20_000_000);
    }

    #[test]
    fn rejects_timestamps_from_the_future() {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(1_000);
        let admin = Address::generate(&env);
        let id = env.register(Oracle, (&admin,));
        let c = OracleClient::new(&env, &id);
        let xlm = symbol_short!("XLM");
        assert_eq!(
            c.try_set_price(&admin, &xlm, &1, &u64::MAX),
            Err(Ok(OracleError::TimestampInFuture))
        );
        assert!(c.set_price(&admin, &xlm, &1, &(1_000 + MAX_FUTURE_SKEW)));
    }

    #[test]
    fn rejects_non_admin_price_push() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let id = env.register(Oracle, (&admin,));
        let c = OracleClient::new(&env, &id);
        let stranger = Address::generate(&env);
        assert_eq!(
            c.try_set_price(&stranger, &symbol_short!("XLM"), &1, &1),
            Err(Ok(OracleError::Unauthorized))
        );
    }
}
