import {PoolError, ContractEvent} from './types.js';
import {Result, Spec, AssembledTransaction, Client as ContractClient, ClientOptions as ContractClientOptions, MethodOptions, ExternalExecutableRef} from '@stellar/stellar-sdk/contract';
import {Address, xdr} from '@stellar/stellar-sdk';

// eslint-disable-next-line @typescript-eslint/no-unsafe-declaration-merging -- intentional: Client is both the typed interface and the ContractClient subclass that dispatches its methods via Proxy.
export interface Client {
  admin(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  vault(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  shares(args: { user: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<bigint>>;
  stable(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  /**
   * One user signature covers this call and the nested
   * `cbrl.transfer(user -> pool)`.
   */
  deposit(args: { user: string | Address; amount: bigint }, options?: MethodOptions): Promise<AssembledTransaction<Result<bigint, PoolError>>>;
  upgrade(args: { new_wasm_hash: Uint8Array }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  version(options?: MethodOptions): Promise<AssembledTransaction<number>>;
  /**
   * Burns `shares` and pays out the same fraction of the pool's cBRL and
   * XLM. The pool pays from its own balance, so it needs no extra auth.
   */
  withdraw(args: { user: string | Address; shares: bigint }, options?: MethodOptions): Promise<AssembledTransaction<Result<[bigint, bigint], PoolError>>>;
  /**
   * Permissionless keeper entry point.
   */
  liquidate(args: { borrower: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<Result<[bigint, bigint], PoolError>>>;
  total_shares(options?: MethodOptions): Promise<AssembledTransaction<bigint>>;
}

// eslint-disable-next-line @typescript-eslint/no-unsafe-declaration-merging -- intentional: Client is both the typed interface and the ContractClient subclass that dispatches its methods via Proxy.
export class Client extends ContractClient {
  constructor(public readonly options: ContractClientOptions) {
    super(
      new Spec(["AAAAAgAAAAAAAAAAAAAAB0RhdGFLZXkAAAAABQAAAAAAAAAAAAAABUFkbWluAAAAAAAAAAAAAAAAAAAFVmF1bHQAAAAAAAAAAAAAAAAAAAZTdGFibGUAAAAAAAAAAAAAAAAAC1RvdGFsU2hhcmVzAAAAAAEAAAAAAAAABlNoYXJlcwAAAAAAAQAAABM=", "AAAAAQAAAC5NaXJyb3JzIGBjZHBfdmF1bHQ6OlBvc2l0aW9uYCBmaWVsZCBmb3IgZmllbGQuAAAAAAAAAAAACFBvc2l0aW9uAAAAAgAAAAAAAAAKY29sbGF0ZXJhbAAAAAAACwAAAAAAAAAEZGVidAAAAAs=", "AAAABAAAAAAAAAAAAAAACVBvb2xFcnJvcgAAAAAAAAQAAAAAAAAADUludmFsaWRBbW91bnQAAAAAAAABAAAAAAAAABJJbnN1ZmZpY2llbnRTaGFyZXMAAAAAAAIAAAAAAAAAEk5vdGhpbmdUb0xpcXVpZGF0ZQAAAAAAAwAAAAAAAAAVSW5zdWZmaWNpZW50UG9vbEZ1bmRzAAAAAAAABA==", "AAAABQAAAAAAAAAAAAAACURlcG9zaXRlZAAAAAAAAAEAAAAJZGVwb3NpdGVkAAAAAAAAAwAAAAAAAAAEdXNlcgAAABMAAAABAAAAAAAAAAZhbW91bnQAAAAAAAsAAAAAAAAAAAAAAAZzaGFyZXMAAAAAAAsAAAAAAAAAAg==", "AAAABQAAAAAAAAAAAAAACVdpdGhkcmF3bgAAAAAAAAEAAAAJd2l0aGRyYXduAAAAAAAABAAAAAAAAAAEdXNlcgAAABMAAAABAAAAAAAAAAZzaGFyZXMAAAAAAAsAAAAAAAAAAAAAAARjYnJsAAAACwAAAAAAAAAAAAAAA3hsbQAAAAALAAAAAAAAAAI=", "AAAABQAAAAAAAAAAAAAAE0xpcXVpZGF0aW9uRXhlY3V0ZWQAAAAAAQAAABRsaXF1aWRhdGlvbl9leGVjdXRlZAAAAAMAAAAAAAAACGJvcnJvd2VyAAAAEwAAAAEAAAAAAAAAC2RlYnRfYnVybmVkAAAAAAsAAAAAAAAAAAAAABNjb2xsYXRlcmFsX3JlY2VpdmVkAAAAAAsAAAAAAAAAAg==", "AAAAAAAAAAAAAAAFYWRtaW4AAAAAAAAAAAAAAQAAABM=", "AAAAAAAAAAAAAAAFdmF1bHQAAAAAAAAAAAAAAQAAABM=", "AAAAAAAAAAAAAAAGc2hhcmVzAAAAAAABAAAAAAAAAAR1c2VyAAAAEwAAAAEAAAAL", "AAAAAAAAAAAAAAAGc3RhYmxlAAAAAAAAAAAAAQAAABM=", "AAAAAAAAAFFPbmUgdXNlciBzaWduYXR1cmUgY292ZXJzIHRoaXMgY2FsbCBhbmQgdGhlIG5lc3RlZApgY2JybC50cmFuc2Zlcih1c2VyIC0+IHBvb2wpYC4AAAAAAAAHZGVwb3NpdAAAAAACAAAAAAAAAAR1c2VyAAAAEwAAAAAAAAAGYW1vdW50AAAAAAALAAAAAQAAA+kAAAALAAAH0AAAAAlQb29sRXJyb3IAAAA=", "AAAAAAAAAAAAAAAHdXBncmFkZQAAAAABAAAAAAAAAA1uZXdfd2FzbV9oYXNoAAAAAAAD7gAAACAAAAAA", "AAAAAAAAAAAAAAAHdmVyc2lvbgAAAAAAAAAAAQAAAAQ=", "AAAAAAAAAIhCdXJucyBgc2hhcmVzYCBhbmQgcGF5cyBvdXQgdGhlIHNhbWUgZnJhY3Rpb24gb2YgdGhlIHBvb2wncyBjQlJMIGFuZApYTE0uIFRoZSBwb29sIHBheXMgZnJvbSBpdHMgb3duIGJhbGFuY2UsIHNvIGl0IG5lZWRzIG5vIGV4dHJhIGF1dGguAAAACHdpdGhkcmF3AAAAAgAAAAAAAAAEdXNlcgAAABMAAAAAAAAABnNoYXJlcwAAAAAACwAAAAEAAAPpAAAD7QAAAAIAAAALAAAACwAAB9AAAAAJUG9vbEVycm9yAAAA", "AAAAAAAAACJQZXJtaXNzaW9ubGVzcyBrZWVwZXIgZW50cnkgcG9pbnQuAAAAAAAJbGlxdWlkYXRlAAAAAAAAAQAAAAAAAAAIYm9ycm93ZXIAAAATAAAAAQAAA+kAAAPtAAAAAgAAAAsAAAALAAAH0AAAAAlQb29sRXJyb3IAAAA=", "AAAAAAAAAAAAAAAMdG90YWxfc2hhcmVzAAAAAAAAAAEAAAAL", "AAAAAAAAAEhgdmF1bHRgIGFuZCBgc3RhYmxlYCBhcnJpdmUgYXMgYCR7Y29udHJhY3RzLlguY29udHJhY3RJZH1gIHBsYWNlaG9sZGVycy4AAAANX19jb25zdHJ1Y3RvcgAAAAAAAAMAAAAAAAAABWFkbWluAAAAAAAAEwAAAAAAAAAFdmF1bHQAAAAAAAATAAAAAAAAAAZzdGFibGUAAAAAABMAAAAA"]),
      options
    );
  }

   static deploy<T = Client>(args: { admin: string | Address; vault: string | Address; stable: string | Address }, options: MethodOptions & Omit<ContractClientOptions, 'contractId'> & { salt?: Uint8Array; address?: string; } & ({ wasmHash: Uint8Array | string; format?: "hex" | "base64"; externalRef?: never; } | { externalRef: ExternalExecutableRef; wasmHash?: never; format?: never; })): Promise<AssembledTransaction<T>> {
    return ContractClient.deploy(args, options);
  }
  public readonly fromJson = {
    admin : this.txFromJson<string>,  vault : this.txFromJson<string>,  shares : this.txFromJson<bigint>,  stable : this.txFromJson<string>,  deposit : this.txFromJson<Result<bigint, PoolError>>,  upgrade : this.txFromJson<void>,  version : this.txFromJson<number>,  withdraw : this.txFromJson<Result<[bigint, bigint], PoolError>>,  liquidate : this.txFromJson<Result<[bigint, bigint], PoolError>>,  total_shares : this.txFromJson<bigint>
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
   * Build a topics filter row for the "Deposited" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  depositedEventFilter(topicValues?: { user?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Deposited", topicValues);
  }
  /**
   * Build a topics filter row for the "Withdrawn" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  withdrawnEventFilter(topicValues?: { user?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Withdrawn", topicValues);
  }
  /**
   * Build a topics filter row for the "LiquidationExecuted" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  liquidationExecutedEventFilter(topicValues?: { borrower?: string | Address }): string[] {
    return this.spec.eventTopicFilter("LiquidationExecuted", topicValues);
  }
}