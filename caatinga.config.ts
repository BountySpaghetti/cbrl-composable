import { defineConfig } from "@caatinga/core";

// cBRL: four Soroban contracts, deployed and wired by Caatinga.
//
//   oracle ─┐
//           ├─> cdp_vault ──> liquidation_pool
//   stable_token ─┘     ^              │
//        ^              └──── wire ────┘   (vault must trust the pool)
//        └────── wire ── cdp_vault         (token must know its minter)
//
// The `dependsOn` graph must be acyclic, so the two back-edges are closed
// after deploy by `postDeploy` hooks (`ctg wire`). Every hook is an
// overwrite-style setter: Caatinga replays all hooks on every full
// `ctg deploy`, so a one-shot `initialize` here would fail on run two.
// One-time setup lives in constructors (`deployArgs`) instead.

// The native XLM token contract on testnet (`stellar contract id asset
// --asset native --network testnet`). Built-in asset contracts can't be
// Caatinga dependencies, so this is the one ID that is not resolved from
// artifacts. See docs/caatinga-friction-log.md.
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

  // ---- `ctg wire`: close the cycles, then prove every edge ----
  // Contract-ID args are written "\\${...}": Caatinga 3.14 resolves the
  // placeholder to a C... address, then its alias heuristic only recognises
  // G... addresses and tries to look the C... ID up as a key name, failing
  // with CAATINGA_ADDRESS_ALIAS_UNRESOLVED. The leading backslash skips that
  // lookup and is stripped before the call. See docs/caatinga-friction-log.md.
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
