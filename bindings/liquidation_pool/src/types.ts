

    /**
 * Union: DataKey
 */
 export type DataKey =
  { tag: "Admin"; values: void } |
  { tag: "Vault"; values: void } |
  { tag: "Stable"; values: void } |
  { tag: "TotalShares"; values: void } |
  { tag: "PoolCbrl"; values: void } |
  { tag: "PoolXlm"; values: void } |
  { tag: "Shares"; values: readonly [string] };

/**
 * Mirrors `cdp_vault::Position` field for field.
 */
export interface Position {
  collateral: bigint;
  debt: bigint;
}

/**
 * Codes start at 101 so they can't be confused with the vault's errors,
 * which pass through `liquidate` unchanged.
 */
export const PoolError = {
  101 : { message: "InvalidAmount" },
  102 : { message: "InsufficientShares" },
  103 : { message: "NothingToLiquidate" },
  104 : { message: "InsufficientPoolFunds" },
  105 : { message: "ZeroShares" }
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
    