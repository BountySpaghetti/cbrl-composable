import { defineConfig } from "@caatinga/core";

// Deploy order comes from dependsOn: oracle and stable_token, then
// cdp_vault, then liquidation_pool.
//
// Two references point backwards and can't be dependsOn edges: the token
// needs the vault (its minter) and the vault needs the pool (its only
// liquidator). The postDeploy hooks below set them after deploy; that's
// what `ctg wire` runs.
//
// Caatinga runs every hook again on each full `ctg deploy`, so hooks are
// setters that can safely run twice. One-time setup goes in constructors.

// Native XLM token contract on testnet, from
// `stellar contract id asset --asset native --network testnet`. Built-in
// asset contracts can't be dependencies, so this ID is written by hand
// (docs/caatinga-friction-log.md, item 8).
const NATIVE_XLM_TESTNET = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";

export default defineConfig({
  project: "cbrl-composable",
  defaultNetwork: "testnet",
  buildRoot: ".",

  contracts: {
    oracle: {
      path: "./contracts/oracle",
      wasm: "./target/wasm32v1-none/release/oracle.wasm",
      // `ORACLE_V2=1 npx ctg upgrade oracle` ships the v2 oracle (same storage,
      // new code) for the dependency-upgrade demo. Features only apply to
      // single-contract builds, which is what `ctg upgrade oracle` runs.
      buildFeatures: process.env.ORACLE_V2 ? ["--features", "v2"] : undefined,
      deployArgs: { admin: "${source.address}" },
    },
    stable_token: {
      path: "./contracts/stable_token",
      wasm: "./target/wasm32v1-none/release/stable_token.wasm",
      deployArgs: {
        admin: "${source.address}",
        decimal: 7,
        name: "Caatinga Real",
        symbol: "cBRL",
      },
    },
    cdp_vault: {
      path: "./contracts/cdp_vault",
      wasm: "./target/wasm32v1-none/release/cdp_vault.wasm",
      dependsOn: ["oracle", "stable_token"],
      deployArgs: {
        admin: "${source.address}",
        oracle: "${contracts.oracle.contractId}",
        stable: "${contracts.stable_token.contractId}",
        collateral: NATIVE_XLM_TESTNET,
        mcr_bps: 15000,
        max_price_age: 3600,
      },
    },
    liquidation_pool: {
      path: "./contracts/liquidation_pool",
      wasm: "./target/wasm32v1-none/release/liquidation_pool.wasm",
      dependsOn: ["cdp_vault", "stable_token"],
      deployArgs: {
        admin: "${source.address}",
        vault: "${contracts.cdp_vault.contractId}",
        stable: "${contracts.stable_token.contractId}",
      },
    },
  },

  networks: {
    testnet: {
      rpcUrl: "https://soroban-testnet.stellar.org",
      networkPassphrase: "Test SDF Network ; September 2015",
    },
  },

  // Required for `ctg status` to report bindings as `fresh` (otherwise every
  // row is `unknown` and `ctg status --strict` always fails).
  frontend: {
    bindingsOutput: "./bindings",
  },

  // Contract IDs in hook args need a leading backslash in Caatinga 3.14.
  // Without it, the C... address is treated as a key alias and the hook fails
  // with CAATINGA_ADDRESS_ALIAS_UNRESOLVED (friction log, item 1). The
  // backslash is removed before the call.
  postDeploy: [
    // token -> vault: only the vault may mint cBRL
    { contract: "stable_token", method: "set_minter", args: { minter: "\\${contracts.cdp_vault.contractId}" } },
    // vault -> pool: only the pool may liquidate
    { contract: "cdp_vault", method: "set_liquidation_pool", args: { pool: "\\${contracts.liquidation_pool.contractId}" } },
    // vault -> oracle: re-points the vault if the oracle is redeployed under a new ID
    { contract: "cdp_vault", method: "set_oracle", args: { oracle: "\\${contracts.oracle.contractId}" } },
    // pin the oracle's current WASM hash, read on-chain (there is no wasmHash placeholder)
    { contract: "cdp_vault", method: "pin_current_oracle_code", args: {} },
  ],
  postDeployRead: [
    { contract: "stable_token", method: "minter", args: {}, expect: { matcher: "contains", value: "${contracts.cdp_vault.contractId}" } },
    { contract: "cdp_vault", method: "liquidation_pool", args: {}, expect: { matcher: "contains", value: "${contracts.liquidation_pool.contractId}" } },
    { contract: "cdp_vault", method: "oracle", args: {}, expect: { matcher: "contains", value: "${contracts.oracle.contractId}" } },
    { contract: "cdp_vault", method: "stable", args: {}, expect: { matcher: "contains", value: "${contracts.stable_token.contractId}" } },
    { contract: "liquidation_pool", method: "vault", args: {}, expect: { matcher: "contains", value: "${contracts.cdp_vault.contractId}" } },
    { contract: "liquidation_pool", method: "stable", args: {}, expect: { matcher: "contains", value: "${contracts.stable_token.contractId}" } },
  ],

  smoke: {
    reads: [
      { contract: "oracle", method: "version", expect: { matcher: "reachable" } },
      { contract: "stable_token", method: "symbol", expect: { matcher: "contains", value: "cBRL" } },
      { contract: "cdp_vault", method: "mcr_bps", expect: "15000" },
      { contract: "liquidation_pool", method: "total_shares", expect: { matcher: "reachable" } },
    ],
  },
});
