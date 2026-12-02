

    /**
 * Union: DataKey
 */
 export type DataKey =
  { tag: "Admin"; values: void } |
  { tag: "Price"; values: readonly [string] };

/**
 * Struct: PriceData
 */
export interface PriceData {
  price: bigint;
  timestamp: bigint;
}

/**
 * Error Enum: OracleError
 */
export const OracleError = {
  1 : { message: "Unauthorized" },
  2 : { message: "AssetNotFound" },
  3 : { message: "InvalidPrice" },
  4 : { message: "TimestampInFuture" }
}

export interface OracleError {
  message: string;
}

/**
 * Event: PriceUpdate
 */
export interface PriceUpdateEvent {
  name: "PriceUpdate";
  data: {
    asset: string;
    price?: bigint;
    timestamp?: bigint;
  };
}
    export type ContractEvent = PriceUpdateEvent;
    