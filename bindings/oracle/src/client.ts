import {PriceData, OracleError, ContractEvent} from './types.js';
import {Result, Spec, AssembledTransaction, Client as ContractClient, ClientOptions as ContractClientOptions, MethodOptions, ExternalExecutableRef} from '@stellar/stellar-sdk/contract';
import {Address, xdr} from '@stellar/stellar-sdk';

// eslint-disable-next-line @typescript-eslint/no-unsafe-declaration-merging -- intentional: Client is both the typed interface and the ContractClient subclass that dispatches its methods via Proxy.
export interface Client {
  admin(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  /**
   * Exactly `upgrade(new_wasm_hash)`: the only signature `ctg upgrade`
   * can call. Authorized by the stored admin's signature.
   */
  upgrade(args: { new_wasm_hash: Uint8Array }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  version(options?: MethodOptions): Promise<AssembledTransaction<number>>;
  decimals(options?: MethodOptions): Promise<AssembledTransaction<number>>;
  get_price(args: { asset: string }, options?: MethodOptions): Promise<AssembledTransaction<Result<PriceData, OracleError>>>;
  /**
   * Admin-gated price push. Idempotent on `timestamp`: a submission that
   * is not strictly newer than the stored one returns `false` and changes
   * nothing, so retries and replays are always safe.
   */
  set_price(args: { caller: string | Address; asset: string; price: bigint; timestamp: bigint }, options?: MethodOptions): Promise<AssembledTransaction<Result<boolean, OracleError>>>;
}

// eslint-disable-next-line @typescript-eslint/no-unsafe-declaration-merging -- intentional: Client is both the typed interface and the ContractClient subclass that dispatches its methods via Proxy.
export class Client extends ContractClient {
  constructor(public readonly options: ContractClientOptions) {
    super(
      new Spec(["AAAAAgAAAAAAAAAAAAAAB0RhdGFLZXkAAAAAAgAAAAAAAAAAAAAABUFkbWluAAAAAAAAAQAAAAAAAAAFUHJpY2UAAAAAAAABAAAAEQ==", "AAAAAQAAAAAAAAAAAAAACVByaWNlRGF0YQAAAAAAAAIAAAAAAAAABXByaWNlAAAAAAAACwAAAAAAAAAJdGltZXN0YW1wAAAAAAAABg==", "AAAABAAAAAAAAAAAAAAAC09yYWNsZUVycm9yAAAAAAQAAAAAAAAADFVuYXV0aG9yaXplZAAAAAEAAAAAAAAADUFzc2V0Tm90Rm91bmQAAAAAAAACAAAAAAAAAAxJbnZhbGlkUHJpY2UAAAADAAAAAAAAABFUaW1lc3RhbXBJbkZ1dHVyZQAAAAAAAAQ=", "AAAABQAAAAAAAAAAAAAAC1ByaWNlVXBkYXRlAAAAAAEAAAAMcHJpY2VfdXBkYXRlAAAAAwAAAAAAAAAFYXNzZXQAAAAAAAARAAAAAQAAAAAAAAAFcHJpY2UAAAAAAAALAAAAAAAAAAAAAAAJdGltZXN0YW1wAAAAAAAABgAAAAAAAAAC", "AAAAAAAAAAAAAAAFYWRtaW4AAAAAAAAAAAAAAQAAABM=", "AAAAAAAAAHhFeGFjdGx5IGB1cGdyYWRlKG5ld193YXNtX2hhc2gpYDogdGhlIG9ubHkgc2lnbmF0dXJlIGBjdGcgdXBncmFkZWAKY2FuIGNhbGwuIEF1dGhvcml6ZWQgYnkgdGhlIHN0b3JlZCBhZG1pbidzIHNpZ25hdHVyZS4AAAAHdXBncmFkZQAAAAABAAAAAAAAAA1uZXdfd2FzbV9oYXNoAAAAAAAD7gAAACAAAAAA", "AAAAAAAAAAAAAAAHdmVyc2lvbgAAAAAAAAAAAQAAAAQ=", "AAAAAAAAAAAAAAAIZGVjaW1hbHMAAAAAAAAAAQAAAAQ=", "AAAAAAAAAAAAAAAJZ2V0X3ByaWNlAAAAAAAAAQAAAAAAAAAFYXNzZXQAAAAAAAARAAAAAQAAA+kAAAfQAAAACVByaWNlRGF0YQAAAAAAB9AAAAALT3JhY2xlRXJyb3IA", "AAAAAAAAALtBZG1pbi1nYXRlZCBwcmljZSBwdXNoLiBJZGVtcG90ZW50IG9uIGB0aW1lc3RhbXBgOiBhIHN1Ym1pc3Npb24gdGhhdAppcyBub3Qgc3RyaWN0bHkgbmV3ZXIgdGhhbiB0aGUgc3RvcmVkIG9uZSByZXR1cm5zIGBmYWxzZWAgYW5kIGNoYW5nZXMKbm90aGluZywgc28gcmV0cmllcyBhbmQgcmVwbGF5cyBhcmUgYWx3YXlzIHNhZmUuAAAAAAlzZXRfcHJpY2UAAAAAAAAEAAAAAAAAAAZjYWxsZXIAAAAAABMAAAAAAAAABWFzc2V0AAAAAAAAEQAAAAAAAAAFcHJpY2UAAAAAAAALAAAAAAAAAAl0aW1lc3RhbXAAAAAAAAAGAAAAAQAAA+kAAAABAAAH0AAAAAtPcmFjbGVFcnJvcgA=", "AAAAAAAAAAAAAAANX19jb25zdHJ1Y3RvcgAAAAAAAAEAAAAAAAAABWFkbWluAAAAAAAAEwAAAAA="]),
      options
    );
  }

   static deploy<T = Client>(args: { admin: string | Address }, options: MethodOptions & Omit<ContractClientOptions, 'contractId'> & { salt?: Uint8Array; address?: string; } & ({ wasmHash: Uint8Array | string; format?: "hex" | "base64"; externalRef?: never; } | { externalRef: ExternalExecutableRef; wasmHash?: never; format?: never; })): Promise<AssembledTransaction<T>> {
    return ContractClient.deploy(args, options);
  }
  public readonly fromJson = {
    admin : this.txFromJson<string>,  upgrade : this.txFromJson<void>,  version : this.txFromJson<number>,  decimals : this.txFromJson<number>,  get_price : this.txFromJson<Result<PriceData, OracleError>>,  set_price : this.txFromJson<Result<boolean, OracleError>>
  };

  /** @deprecated Use fromJson instead. */
  public readonly fromJSON = this.fromJson;

  /**
   * Parse a raw contract event (topics + data) into a typed {@link ContractEvent}.
   */
  parseEvent(topics: xdr.ScVal[] | string[], data: xdr.ScVal | string): ContractEvent | undefined {
    return this.spec.parseEvent(topics, data) as ContractEvent | undefined;
  }
  /**
   * Build a topics filter row for the "PriceUpdate" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  priceUpdateEventFilter(topicValues?: { asset?: string }): string[] {
    return this.spec.eventTopicFilter("PriceUpdate", topicValues);
  }
}