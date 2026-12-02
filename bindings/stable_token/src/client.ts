import {TokenError, ContractEvent} from './types.js';
import {Result, Spec, AssembledTransaction, Client as ContractClient, ClientOptions as ContractClientOptions, MethodOptions, ExternalExecutableRef} from '@stellar/stellar-sdk/contract';
import {Address, xdr} from '@stellar/stellar-sdk';

// eslint-disable-next-line @typescript-eslint/no-unsafe-declaration-merging -- intentional: Client is both the typed interface and the ContractClient subclass that dispatches its methods via Proxy.
export interface Client {
  /**
   * `from` must authorize. In a liquidation the holder is the
   * `liquidation_pool` and the caller is the vault, two hops away, so the
   * pool pre-authorizes this exact call with `authorize_as_current_contract`.
   */
  burn(args: { from: string | Address; amount: bigint }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  /**
   * Only the wired minter. When the vault calls this directly, its
   * `require_auth` passes with no signature: the vault is the invoker.
   */
  mint(args: { to: string | Address; amount: bigint }, options?: MethodOptions): Promise<AssembledTransaction<Result<null, TokenError>>>;
  name(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  admin(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  minter(options?: MethodOptions): Promise<AssembledTransaction<Result<string, TokenError>>>;
  symbol(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  approve(args: { from: string | Address; spender: string | Address; amount: bigint; expiration_ledger: number }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  balance(args: { id: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<bigint>>;
  upgrade(args: { new_wasm_hash: Uint8Array }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  version(options?: MethodOptions): Promise<AssembledTransaction<number>>;
  decimals(options?: MethodOptions): Promise<AssembledTransaction<number>>;
  transfer(args: { from: string | Address; to: string | Address; amount: bigint }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  allowance(args: { from: string | Address; spender: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<bigint>>;
  burn_from(args: { spender: string | Address; from: string | Address; amount: bigint }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  /**
   * Overwrites the minter. Called by the `ctg wire` hook with
   * `${contracts.cdp_vault.contractId}`; safe to replay.
   */
  set_minter(args: { minter: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  total_supply(options?: MethodOptions): Promise<AssembledTransaction<bigint>>;
  transfer_from(args: { spender: string | Address; from: string | Address; to: string | Address; amount: bigint }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
}

// eslint-disable-next-line @typescript-eslint/no-unsafe-declaration-merging -- intentional: Client is both the typed interface and the ContractClient subclass that dispatches its methods via Proxy.
export class Client extends ContractClient {
  constructor(public readonly options: ContractClientOptions) {
    super(
      new Spec(["AAAABQAAAAAAAAAAAAAABEJ1cm4AAAABAAAABGJ1cm4AAAACAAAAAAAAAARmcm9tAAAAEwAAAAEAAAAAAAAABmFtb3VudAAAAAAACwAAAAAAAAAC", "AAAABQAAAAAAAAAAAAAABE1pbnQAAAABAAAABG1pbnQAAAACAAAAAAAAAAJ0bwAAAAAAEwAAAAEAAAAAAAAABmFtb3VudAAAAAAACwAAAAAAAAAC", "AAAAAgAAAAAAAAAAAAAAB0RhdGFLZXkAAAAACAAAAAAAAAAAAAAABUFkbWluAAAAAAAAAAAAAAAAAAAGTWludGVyAAAAAAAAAAAAAAAAAAhEZWNpbWFscwAAAAAAAAAAAAAABE5hbWUAAAAAAAAAAAAAAAZTeW1ib2wAAAAAAAAAAAAAAAAAC1RvdGFsU3VwcGx5AAAAAAEAAAAAAAAAB0JhbGFuY2UAAAAAAQAAABMAAAABAAAAAAAAAAlBbGxvd2FuY2UAAAAAAAACAAAAEwAAABM=", "AAAABQAAAAAAAAAAAAAAB0FwcHJvdmUAAAAAAQAAAAdhcHByb3ZlAAAAAAQAAAAAAAAABGZyb20AAAATAAAAAQAAAAAAAAAHc3BlbmRlcgAAAAATAAAAAQAAAAAAAAAGYW1vdW50AAAAAAALAAAAAAAAAAAAAAARZXhwaXJhdGlvbl9sZWRnZXIAAAAAAAAEAAAAAAAAAAI=", "AAAABQAAAAAAAAAAAAAACFRyYW5zZmVyAAAAAQAAAAh0cmFuc2ZlcgAAAAMAAAAAAAAABGZyb20AAAATAAAAAQAAAAAAAAACdG8AAAAAABMAAAABAAAAAAAAAAZhbW91bnQAAAAAAAsAAAAAAAAAAg==", "AAAABQAAAAAAAAAAAAAACU1pbnRlclNldAAAAAAAAAEAAAAKbWludGVyX3NldAAAAAAAAQAAAAAAAAAGbWludGVyAAAAAAATAAAAAAAAAAI=", "AAAABAAAAAAAAAAAAAAAClRva2VuRXJyb3IAAAAAAAUAAAAAAAAADk5lZ2F0aXZlQW1vdW50AAAAAAABAAAAAAAAABNJbnN1ZmZpY2llbnRCYWxhbmNlAAAAAAIAAAAAAAAAFUluc3VmZmljaWVudEFsbG93YW5jZQAAAAAAAAMAAAAAAAAADE1pbnRlck5vdFNldAAAAAQAAAAAAAAAEUludmFsaWRFeHBpcmF0aW9uAAAAAAAABQ==", "AAAAAQAAAAAAAAAAAAAADkFsbG93YW5jZVZhbHVlAAAAAAACAAAAAAAAAAZhbW91bnQAAAAAAAsAAAAAAAAAEWV4cGlyYXRpb25fbGVkZ2VyAAAAAAAABA==", "AAAAAAAAAMlgZnJvbWAgbXVzdCBhdXRob3JpemUuIEluIGEgbGlxdWlkYXRpb24gdGhlIGhvbGRlciBpcyB0aGUKYGxpcXVpZGF0aW9uX3Bvb2xgIGFuZCB0aGUgY2FsbGVyIGlzIHRoZSB2YXVsdCwgdHdvIGhvcHMgYXdheSwgc28gdGhlCnBvb2wgcHJlLWF1dGhvcml6ZXMgdGhpcyBleGFjdCBjYWxsIHdpdGggYGF1dGhvcml6ZV9hc19jdXJyZW50X2NvbnRyYWN0YC4AAAAAAAAEYnVybgAAAAIAAAAAAAAABGZyb20AAAATAAAAAAAAAAZhbW91bnQAAAAAAAsAAAAA", "AAAAAAAAAIFPbmx5IHRoZSB3aXJlZCBtaW50ZXIuIFdoZW4gdGhlIHZhdWx0IGNhbGxzIHRoaXMgZGlyZWN0bHksIGl0cwpgcmVxdWlyZV9hdXRoYCBwYXNzZXMgd2l0aCBubyBzaWduYXR1cmU6IHRoZSB2YXVsdCBpcyB0aGUgaW52b2tlci4AAAAAAAAEbWludAAAAAIAAAAAAAAAAnRvAAAAAAATAAAAAAAAAAZhbW91bnQAAAAAAAsAAAABAAAD6QAAAAIAAAfQAAAAClRva2VuRXJyb3IAAA==", "AAAAAAAAAAAAAAAEbmFtZQAAAAAAAAABAAAAEA==", "AAAAAAAAAAAAAAAFYWRtaW4AAAAAAAAAAAAAAQAAABM=", "AAAAAAAAAAAAAAAGbWludGVyAAAAAAAAAAAAAQAAA+kAAAATAAAH0AAAAApUb2tlbkVycm9yAAA=", "AAAAAAAAAAAAAAAGc3ltYm9sAAAAAAAAAAAAAQAAABA=", "AAAAAAAAAAAAAAAHYXBwcm92ZQAAAAAEAAAAAAAAAARmcm9tAAAAEwAAAAAAAAAHc3BlbmRlcgAAAAATAAAAAAAAAAZhbW91bnQAAAAAAAsAAAAAAAAAEWV4cGlyYXRpb25fbGVkZ2VyAAAAAAAABAAAAAA=", "AAAAAAAAAAAAAAAHYmFsYW5jZQAAAAABAAAAAAAAAAJpZAAAAAAAEwAAAAEAAAAL", "AAAAAAAAAAAAAAAHdXBncmFkZQAAAAABAAAAAAAAAA1uZXdfd2FzbV9oYXNoAAAAAAAD7gAAACAAAAAA", "AAAAAAAAAAAAAAAHdmVyc2lvbgAAAAAAAAAAAQAAAAQ=", "AAAAAAAAAAAAAAAIZGVjaW1hbHMAAAAAAAAAAQAAAAQ=", "AAAAAAAAAAAAAAAIdHJhbnNmZXIAAAADAAAAAAAAAARmcm9tAAAAEwAAAAAAAAACdG8AAAAAABMAAAAAAAAABmFtb3VudAAAAAAACwAAAAA=", "AAAAAAAAAAAAAAAJYWxsb3dhbmNlAAAAAAAAAgAAAAAAAAAEZnJvbQAAABMAAAAAAAAAB3NwZW5kZXIAAAAAEwAAAAEAAAAL", "AAAAAAAAAAAAAAAJYnVybl9mcm9tAAAAAAAAAwAAAAAAAAAHc3BlbmRlcgAAAAATAAAAAAAAAARmcm9tAAAAEwAAAAAAAAAGYW1vdW50AAAAAAALAAAAAA==", "AAAAAAAAAG5PdmVyd3JpdGVzIHRoZSBtaW50ZXIuIENhbGxlZCBieSB0aGUgYGN0ZyB3aXJlYCBob29rIHdpdGgKYCR7Y29udHJhY3RzLmNkcF92YXVsdC5jb250cmFjdElkfWA7IHNhZmUgdG8gcmVwbGF5LgAAAAAACnNldF9taW50ZXIAAAAAAAEAAAAAAAAABm1pbnRlcgAAAAAAEwAAAAA=", "AAAAAAAAAAAAAAAMdG90YWxfc3VwcGx5AAAAAAAAAAEAAAAL", "AAAAAAAAAAAAAAANX19jb25zdHJ1Y3RvcgAAAAAAAAQAAAAAAAAABWFkbWluAAAAAAAAEwAAAAAAAAAHZGVjaW1hbAAAAAAEAAAAAAAAAARuYW1lAAAAEAAAAAAAAAAGc3ltYm9sAAAAAAAQAAAAAA==", "AAAAAAAAAAAAAAANdHJhbnNmZXJfZnJvbQAAAAAAAAQAAAAAAAAAB3NwZW5kZXIAAAAAEwAAAAAAAAAEZnJvbQAAABMAAAAAAAAAAnRvAAAAAAATAAAAAAAAAAZhbW91bnQAAAAAAAsAAAAA"]),
      options
    );
  }

   static deploy<T = Client>(args: { admin: string | Address; decimal: number; name: string; symbol: string }, options: MethodOptions & Omit<ContractClientOptions, 'contractId'> & { salt?: Uint8Array; address?: string; } & ({ wasmHash: Uint8Array | string; format?: "hex" | "base64"; externalRef?: never; } | { externalRef: ExternalExecutableRef; wasmHash?: never; format?: never; })): Promise<AssembledTransaction<T>> {
    return ContractClient.deploy(args, options);
  }
  public readonly fromJson = {
    burn : this.txFromJson<void>,  mint : this.txFromJson<Result<null, TokenError>>,  name : this.txFromJson<string>,  admin : this.txFromJson<string>,  minter : this.txFromJson<Result<string, TokenError>>,  symbol : this.txFromJson<string>,  approve : this.txFromJson<void>,  balance : this.txFromJson<bigint>,  upgrade : this.txFromJson<void>,  version : this.txFromJson<number>,  decimals : this.txFromJson<number>,  transfer : this.txFromJson<void>,  allowance : this.txFromJson<bigint>,  burn_from : this.txFromJson<void>,  set_minter : this.txFromJson<void>,  total_supply : this.txFromJson<bigint>,  transfer_from : this.txFromJson<void>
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
   * Build a topics filter row for the "Burn" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  burnEventFilter(topicValues?: { from?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Burn", topicValues);
  }
  /**
   * Build a topics filter row for the "Mint" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  mintEventFilter(topicValues?: { to?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Mint", topicValues);
  }
  /**
   * Build a topics filter row for the "Approve" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  approveEventFilter(topicValues?: { from?: string | Address; spender?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Approve", topicValues);
  }
  /**
   * Build a topics filter row for the "Transfer" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  transferEventFilter(topicValues?: { from?: string | Address; to?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Transfer", topicValues);
  }
  /**
   * Build a topics filter row for the "MinterSet" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  minterSetEventFilter(): string[] {
    return this.spec.eventTopicFilter("MinterSet");
  }
}