

    /**
 * Union: DataKey
 */
 export type DataKey =
  { tag: "Admin"; values: void } |
  { tag: "Vault"; values: void } |
  { tag: "Stable"; values: void } |
  { tag: "TotalShares"; values: void } |
  { tag: "Shares"; values: readonly [string] };

/**
 * Mirrors `cdp_vault::Position` field for field.
 */
export interface Position {
  collateral: bigint;
  debt: bigint;
}

/**
 * Error Enum: PoolError
 */
export const PoolError = {
  1 : { message: "InvalidAmount" },
  2 : { message: "InsufficientShares" },
  3 : { message: "NothingToLiquidate" },
  4 : { message: "InsufficientPoolFunds" }
}

export interface PoolError {
  message: string;
}

/**
 * Event: Deposited
 */
export interface DepositedEvent {
  name: "Deposited";
  data: {
    user: string;
    amount?: bigint;
    shares?: bigint;
  };
}

/**
 * Event: Withdrawn
 */
export interface WithdrawnEvent {
  name: "Withdrawn";
  data: {
    user: string;
    shares?: bigint;
    cbrl?: bigint;
    xlm?: bigint;
  };
}

/**
 * Event: LiquidationExecuted
 */
export interface LiquidationExecutedEvent {
  name: "LiquidationExecuted";
  data: {
    borrower: string;
    debt_burned?: bigint;
    collateral_received?: bigint;
  };
}
    export type ContractEvent = DepositedEvent | WithdrawnEvent | LiquidationExecutedEvent;
    