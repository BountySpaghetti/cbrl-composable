

    /**
 * Event: Repaid
 */
export interface RepaidEvent {
  name: "Repaid";
  data: {
    user: string;
    debt_repaid?: bigint;
    collateral_withdrawn?: bigint;
  };
}

/**
 * Union: DataKey
 */
 export type DataKey =
  { tag: "Admin"; values: void } |
  { tag: "Oracle"; values: void } |
  { tag: "Stable"; values: void } |
  { tag: "Collateral"; values: void } |
  { tag: "Pool"; values: void } |
  { tag: "McrBps"; values: void } |
  { tag: "MaxPriceAge"; values: void } |
  { tag: "PinnedOracle"; values: void } |
  { tag: "Position"; values: readonly [string] };

/**
 * Struct: Position
 */
export interface Position {
  collateral: bigint;
  debt: bigint;
}

/**
 * Event: Borrowed
 */
export interface BorrowedEvent {
  name: "Borrowed";
  data: {
    user: string;
    collateral_added?: bigint;
    debt_added?: bigint;
  };
}

/**
 * Mirrors `oracle::PriceData` field for field, so the value decodes as-is.
 */
export interface PriceData {
  price: bigint;
  timestamp: bigint;
}

/**
 * Error Enum: VaultError
 */
export const VaultError = {
  1 : { message: "PoolNotSet" },
  2 : { message: "InvalidAmount" },
  3 : { message: "NoPosition" },
  4 : { message: "BelowMinimumRatio" },
  5 : { message: "NotLiquidatable" },
  6 : { message: "StalePrice" },
  7 : { message: "OracleCodeChanged" },
  8 : { message: "OracleNotWasm" },
  9 : { message: "ExceedsPosition" },
  10 : { message: "InvalidConfig" }
}

export interface VaultError {
  message: string;
}

/**
 * Event: Liquidated
 */
export interface LiquidatedEvent {
  name: "Liquidated";
  data: {
    borrower: string;
    debt_burned?: bigint;
    collateral_seized?: bigint;
    collateral_returned?: bigint;
  };
}

/**
 * Event: OraclePinned
 */
export interface OraclePinnedEvent {
  name: "OraclePinned";
  data: {
    oracle?: string;
    wasm_hash?: Uint8Array;
  };
}
    export type ContractEvent = RepaidEvent | BorrowedEvent | LiquidatedEvent | OraclePinnedEvent;
    