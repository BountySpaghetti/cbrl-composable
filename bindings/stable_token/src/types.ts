

    /**
 * Event: Burn
 */
export interface BurnEvent {
  name: "Burn";
  data: {
    from: string;
    amount?: bigint;
  };
}

/**
 * Event: Mint
 */
export interface MintEvent {
  name: "Mint";
  data: {
    to: string;
    amount?: bigint;
  };
}

/**
 * Union: DataKey
 */
 export type DataKey =
  { tag: "Admin"; values: void } |
  { tag: "Minter"; values: void } |
  { tag: "Decimals"; values: void } |
  { tag: "Name"; values: void } |
  { tag: "Symbol"; values: void } |
  { tag: "TotalSupply"; values: void } |
  { tag: "Balance"; values: readonly [string] } |
  { tag: "Allowance"; values: readonly [string, string] };

/**
 * Event: Approve
 */
export interface ApproveEvent {
  name: "Approve";
  data: {
    from: string;
    spender: string;
    amount?: bigint;
    expiration_ledger?: number;
  };
}

/**
 * Event: Transfer
 */
export interface TransferEvent {
  name: "Transfer";
  data: {
    from: string;
    to: string;
    amount?: bigint;
  };
}

/**
 * Event: MinterSet
 */
export interface MinterSetEvent {
  name: "MinterSet";
  data: {
    minter?: string;
  };
}

/**
 * Error Enum: TokenError
 */
export const TokenError = {
  1 : { message: "NegativeAmount" },
  2 : { message: "InsufficientBalance" },
  3 : { message: "InsufficientAllowance" },
  4 : { message: "MinterNotSet" },
  5 : { message: "InvalidExpiration" }
}

export interface TokenError {
  message: string;
}

/**
 * Struct: AllowanceValue
 */
export interface AllowanceValue {
  amount: bigint;
  expiration_ledger: number;
}
    export type ContractEvent = BurnEvent | MintEvent | ApproveEvent | TransferEvent | MinterSetEvent;
    