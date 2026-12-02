import {Position, VaultError, ContractEvent} from './types.js';
import {Result, Spec, AssembledTransaction, Client as ContractClient, ClientOptions as ContractClientOptions, MethodOptions, ExternalExecutableRef} from '@stellar/stellar-sdk/contract';
import {Address, xdr} from '@stellar/stellar-sdk';

// eslint-disable-next-line @typescript-eslint/no-unsafe-declaration-merging -- intentional: Client is both the typed interface and the ContractClient subclass that dispatches its methods via Proxy.
export interface Client {
  admin(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  oracle(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  stable(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  mcr_bps(options?: MethodOptions): Promise<AssembledTransaction<number>>;
  upgrade(args: { new_wasm_hash: Uint8Array }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  version(options?: MethodOptions): Promise<AssembledTransaction<number>>;
  position(args: { user: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<Position>>;
  /**
   * Only the wired `liquidation_pool` may call this. Its `require_auth`
   * passes automatically because the pool is the direct invoker. The
   * `burn(pool, debt)` below needs the pool's authority two hops deep,
   * which the pool grants beforehand with `authorize_as_current_contract`.
   *
   * The pool receives XLM worth the debt plus `LIQUIDATION_BONUS_BPS`
   * (or all of it, if there isn't that much); the borrower gets the rest.
   * Returns `(debt burned, XLM sent to the pool)`.
   */
  liquidate(args: { borrower: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<Result<[bigint, bigint], VaultError>>>;
  collateral(options?: MethodOptions): Promise<AssembledTransaction<string>>;
  /**
   * Re-points the vault after `ctg deploy oracle --upgrade` gives the
   * oracle a new contract ID.
   */
  set_oracle(args: { oracle: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  is_liquidatable(args: { user: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<Result<boolean, VaultError>>>;
  /**
   * The current XLM price in BRL (7 decimals), after the pin and staleness
   * checks. The pool uses it to value the XLM it holds.
   */
  collateral_price(options?: MethodOptions): Promise<AssembledTransaction<Result<bigint, VaultError>>>;
  liquidation_pool(options?: MethodOptions): Promise<AssembledTransaction<Result<string, VaultError>>>;
  unpin_oracle_code(options?: MethodOptions): Promise<AssembledTransaction<void>>;
  /**
   * One user signature covers the whole tree: this call plus the nested
   * `xlm.transfer(user -> vault)`. The cBRL mint needs no user signature:
   * the vault is the direct invoker of `mint`.
   */
  deposit_and_borrow(args: { user: string | Address; collateral: bigint; debt: bigint }, options?: MethodOptions): Promise<AssembledTransaction<Result<Position, VaultError>>>;
  pinned_oracle_hash(options?: MethodOptions): Promise<AssembledTransaction<Uint8Array | null>>;
  /**
   * Burns `repay` cBRL from the user (their signature covers the nested
   * `burn`) and returns `withdraw` XLM, if the rest stays healthy.
   */
  repay_and_withdraw(args: { user: string | Address; repay: bigint; withdraw: bigint }, options?: MethodOptions): Promise<AssembledTransaction<Result<Position, VaultError>>>;
  /**
   * Collateral value / debt, in basis points (15000 = 150%).
   * `i128::MAX` when there is no debt.
   */
  collateral_ratio_bps(args: { user: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<Result<bigint, VaultError>>>;
  set_liquidation_pool(args: { pool: string | Address }, options?: MethodOptions): Promise<AssembledTransaction<void>>;
  /**
   * Pins the oracle's current WASM hash, read on-chain, so no hash has to
   * be copied by hand (Caatinga has no wasmHash placeholder).
   */
  pin_current_oracle_code(options?: MethodOptions): Promise<AssembledTransaction<Result<Uint8Array, VaultError>>>;
}

// eslint-disable-next-line @typescript-eslint/no-unsafe-declaration-merging -- intentional: Client is both the typed interface and the ContractClient subclass that dispatches its methods via Proxy.
export class Client extends ContractClient {
  constructor(public readonly options: ContractClientOptions) {
    super(
      new Spec(["AAAABQAAAAAAAAAAAAAABlJlcGFpZAAAAAAAAQAAAAZyZXBhaWQAAAAAAAMAAAAAAAAABHVzZXIAAAATAAAAAQAAAAAAAAALZGVidF9yZXBhaWQAAAAACwAAAAAAAAAAAAAAFGNvbGxhdGVyYWxfd2l0aGRyYXduAAAACwAAAAAAAAAC", "AAAAAgAAAAAAAAAAAAAAB0RhdGFLZXkAAAAACQAAAAAAAAAAAAAABUFkbWluAAAAAAAAAAAAAAAAAAAGT3JhY2xlAAAAAAAAAAAAAAAAAAZTdGFibGUAAAAAAAAAAAAAAAAACkNvbGxhdGVyYWwAAAAAAAAAAAAAAAAABFBvb2wAAAAAAAAAAAAAAAZNY3JCcHMAAAAAAAAAAAAAAAAAC01heFByaWNlQWdlAAAAAAAAAAAAAAAADFBpbm5lZE9yYWNsZQAAAAEAAAAAAAAACFBvc2l0aW9uAAAAAQAAABM=", "AAAAAQAAAAAAAAAAAAAACFBvc2l0aW9uAAAAAgAAAAAAAAAKY29sbGF0ZXJhbAAAAAAACwAAAAAAAAAEZGVidAAAAAs=", "AAAABQAAAAAAAAAAAAAACEJvcnJvd2VkAAAAAQAAAAhib3Jyb3dlZAAAAAMAAAAAAAAABHVzZXIAAAATAAAAAQAAAAAAAAAQY29sbGF0ZXJhbF9hZGRlZAAAAAsAAAAAAAAAAAAAAApkZWJ0X2FkZGVkAAAAAAALAAAAAAAAAAI=", "AAAAAQAAAEhNaXJyb3JzIGBvcmFjbGU6OlByaWNlRGF0YWAgZmllbGQgZm9yIGZpZWxkLCBzbyB0aGUgdmFsdWUgZGVjb2RlcyBhcy1pcy4AAAAAAAAACVByaWNlRGF0YQAAAAAAAAIAAAAAAAAABXByaWNlAAAAAAAACwAAAAAAAAAJdGltZXN0YW1wAAAAAAAABg==", "AAAABAAAAAAAAAAAAAAAClZhdWx0RXJyb3IAAAAAAAoAAAAAAAAAClBvb2xOb3RTZXQAAAAAAAEAAAAAAAAADUludmFsaWRBbW91bnQAAAAAAAACAAAAAAAAAApOb1Bvc2l0aW9uAAAAAAADAAAAAAAAABFCZWxvd01pbmltdW1SYXRpbwAAAAAAAAQAAAAAAAAAD05vdExpcXVpZGF0YWJsZQAAAAAFAAAAAAAAAApTdGFsZVByaWNlAAAAAAAGAAAAAAAAABFPcmFjbGVDb2RlQ2hhbmdlZAAAAAAAAAcAAAAAAAAADU9yYWNsZU5vdFdhc20AAAAAAAAIAAAAAAAAAA9FeGNlZWRzUG9zaXRpb24AAAAACQAAAAAAAAANSW52YWxpZENvbmZpZwAAAAAAAAo=", "AAAABQAAAAAAAAAAAAAACkxpcXVpZGF0ZWQAAAAAAAEAAAAKbGlxdWlkYXRlZAAAAAAABAAAAAAAAAAIYm9ycm93ZXIAAAATAAAAAQAAAAAAAAALZGVidF9idXJuZWQAAAAACwAAAAAAAAAAAAAAEWNvbGxhdGVyYWxfc2VpemVkAAAAAAAACwAAAAAAAAAAAAAAE2NvbGxhdGVyYWxfcmV0dXJuZWQAAAAACwAAAAAAAAAC", "AAAABQAAAAAAAAAAAAAADE9yYWNsZVBpbm5lZAAAAAEAAAANb3JhY2xlX3Bpbm5lZAAAAAAAAAIAAAAAAAAABm9yYWNsZQAAAAAAEwAAAAAAAAAAAAAACXdhc21faGFzaAAAAAAAA+4AAAAgAAAAAAAAAAI=", "AAAAAAAAAAAAAAAFYWRtaW4AAAAAAAAAAAAAAQAAABM=", "AAAAAAAAAAAAAAAGb3JhY2xlAAAAAAAAAAAAAQAAABM=", "AAAAAAAAAAAAAAAGc3RhYmxlAAAAAAAAAAAAAQAAABM=", "AAAAAAAAAAAAAAAHbWNyX2JwcwAAAAAAAAAAAQAAAAQ=", "AAAAAAAAAAAAAAAHdXBncmFkZQAAAAABAAAAAAAAAA1uZXdfd2FzbV9oYXNoAAAAAAAD7gAAACAAAAAA", "AAAAAAAAAAAAAAAHdmVyc2lvbgAAAAAAAAAAAQAAAAQ=", "AAAAAAAAAAAAAAAIcG9zaXRpb24AAAABAAAAAAAAAAR1c2VyAAAAEwAAAAEAAAfQAAAACFBvc2l0aW9u", "AAAAAAAAAcZPbmx5IHRoZSB3aXJlZCBgbGlxdWlkYXRpb25fcG9vbGAgbWF5IGNhbGwgdGhpcy4gSXRzIGByZXF1aXJlX2F1dGhgCnBhc3NlcyBhdXRvbWF0aWNhbGx5IGJlY2F1c2UgdGhlIHBvb2wgaXMgdGhlIGRpcmVjdCBpbnZva2VyLiBUaGUKYGJ1cm4ocG9vbCwgZGVidClgIGJlbG93IG5lZWRzIHRoZSBwb29sJ3MgYXV0aG9yaXR5IHR3byBob3BzIGRlZXAsCndoaWNoIHRoZSBwb29sIGdyYW50cyBiZWZvcmVoYW5kIHdpdGggYGF1dGhvcml6ZV9hc19jdXJyZW50X2NvbnRyYWN0YC4KClRoZSBwb29sIHJlY2VpdmVzIFhMTSB3b3J0aCB0aGUgZGVidCBwbHVzIGBMSVFVSURBVElPTl9CT05VU19CUFNgCihvciBhbGwgb2YgaXQsIGlmIHRoZXJlIGlzbid0IHRoYXQgbXVjaCk7IHRoZSBib3Jyb3dlciBnZXRzIHRoZSByZXN0LgpSZXR1cm5zIGAoZGVidCBidXJuZWQsIFhMTSBzZW50IHRvIHRoZSBwb29sKWAuAAAAAAAJbGlxdWlkYXRlAAAAAAAAAQAAAAAAAAAIYm9ycm93ZXIAAAATAAAAAQAAA+kAAAPtAAAAAgAAAAsAAAALAAAH0AAAAApWYXVsdEVycm9yAAA=", "AAAAAAAAAAAAAAAKY29sbGF0ZXJhbAAAAAAAAAAAAAEAAAAT", "AAAAAAAAAFtSZS1wb2ludHMgdGhlIHZhdWx0IGFmdGVyIGBjdGcgZGVwbG95IG9yYWNsZSAtLXVwZ3JhZGVgIGdpdmVzIHRoZQpvcmFjbGUgYSBuZXcgY29udHJhY3QgSUQuAAAAAApzZXRfb3JhY2xlAAAAAAABAAAAAAAAAAZvcmFjbGUAAAAAABMAAAAA", "AAAAAAAAANBgb3JhY2xlYCBhbmQgYHN0YWJsZWAgYXJyaXZlIGFzIGAke2NvbnRyYWN0cy5YLmNvbnRyYWN0SWR9YCBwbGFjZWhvbGRlcnMKKGJvdGggYXJlIGluIGBkZXBlbmRzT25gKS4gYGNvbGxhdGVyYWxgIGlzIHRoZSBuYXRpdmUgWExNIHRva2VuCmNvbnRyYWN0LCBhIGxpdGVyYWwgSUQ6IGJ1aWx0LWluIGFzc2V0IGNvbnRyYWN0cyBjYW4ndCBiZSBkZXBlbmRlbmNpZXMuAAAADV9fY29uc3RydWN0b3IAAAAAAAAGAAAAAAAAAAVhZG1pbgAAAAAAABMAAAAAAAAABm9yYWNsZQAAAAAAEwAAAAAAAAAGc3RhYmxlAAAAAAATAAAAAAAAAApjb2xsYXRlcmFsAAAAAAATAAAAAAAAAAdtY3JfYnBzAAAAAAQAAAAAAAAADW1heF9wcmljZV9hZ2UAAAAAAAAGAAAAAA==", "AAAAAAAAAAAAAAAPaXNfbGlxdWlkYXRhYmxlAAAAAAEAAAAAAAAABHVzZXIAAAATAAAAAQAAA+kAAAABAAAH0AAAAApWYXVsdEVycm9yAAA=", "AAAAAAAAAHpUaGUgY3VycmVudCBYTE0gcHJpY2UgaW4gQlJMICg3IGRlY2ltYWxzKSwgYWZ0ZXIgdGhlIHBpbiBhbmQgc3RhbGVuZXNzCmNoZWNrcy4gVGhlIHBvb2wgdXNlcyBpdCB0byB2YWx1ZSB0aGUgWExNIGl0IGhvbGRzLgAAAAAAEGNvbGxhdGVyYWxfcHJpY2UAAAAAAAAAAQAAA+kAAAALAAAH0AAAAApWYXVsdEVycm9yAAA=", "AAAAAAAAAAAAAAAQbGlxdWlkYXRpb25fcG9vbAAAAAAAAAABAAAD6QAAABMAAAfQAAAAClZhdWx0RXJyb3IAAA==", "AAAAAAAAAAAAAAARdW5waW5fb3JhY2xlX2NvZGUAAAAAAAAAAAAAAA==", "AAAAAAAAALRPbmUgdXNlciBzaWduYXR1cmUgY292ZXJzIHRoZSB3aG9sZSB0cmVlOiB0aGlzIGNhbGwgcGx1cyB0aGUgbmVzdGVkCmB4bG0udHJhbnNmZXIodXNlciAtPiB2YXVsdClgLiBUaGUgY0JSTCBtaW50IG5lZWRzIG5vIHVzZXIgc2lnbmF0dXJlOgp0aGUgdmF1bHQgaXMgdGhlIGRpcmVjdCBpbnZva2VyIG9mIGBtaW50YC4AAAASZGVwb3NpdF9hbmRfYm9ycm93AAAAAAADAAAAAAAAAAR1c2VyAAAAEwAAAAAAAAAKY29sbGF0ZXJhbAAAAAAACwAAAAAAAAAEZGVidAAAAAsAAAABAAAD6QAAB9AAAAAIUG9zaXRpb24AAAfQAAAAClZhdWx0RXJyb3IAAA==", "AAAAAAAAAAAAAAAScGlubmVkX29yYWNsZV9oYXNoAAAAAAAAAAAAAQAAA+gAAAPuAAAAIA==", "AAAAAAAAAIJCdXJucyBgcmVwYXlgIGNCUkwgZnJvbSB0aGUgdXNlciAodGhlaXIgc2lnbmF0dXJlIGNvdmVycyB0aGUgbmVzdGVkCmBidXJuYCkgYW5kIHJldHVybnMgYHdpdGhkcmF3YCBYTE0sIGlmIHRoZSByZXN0IHN0YXlzIGhlYWx0aHkuAAAAAAAScmVwYXlfYW5kX3dpdGhkcmF3AAAAAAADAAAAAAAAAAR1c2VyAAAAEwAAAAAAAAAFcmVwYXkAAAAAAAALAAAAAAAAAAh3aXRoZHJhdwAAAAsAAAABAAAD6QAAB9AAAAAIUG9zaXRpb24AAAfQAAAAClZhdWx0RXJyb3IAAA==", "AAAAAAAAAFtDb2xsYXRlcmFsIHZhbHVlIC8gZGVidCwgaW4gYmFzaXMgcG9pbnRzICgxNTAwMCA9IDE1MCUpLgpgaTEyODo6TUFYYCB3aGVuIHRoZXJlIGlzIG5vIGRlYnQuAAAAABRjb2xsYXRlcmFsX3JhdGlvX2JwcwAAAAEAAAAAAAAABHVzZXIAAAATAAAAAQAAA+kAAAALAAAH0AAAAApWYXVsdEVycm9yAAA=", "AAAAAAAAAAAAAAAUc2V0X2xpcXVpZGF0aW9uX3Bvb2wAAAABAAAAAAAAAARwb29sAAAAEwAAAAA=", "AAAAAAAAAH9QaW5zIHRoZSBvcmFjbGUncyBjdXJyZW50IFdBU00gaGFzaCwgcmVhZCBvbi1jaGFpbiwgc28gbm8gaGFzaCBoYXMgdG8KYmUgY29waWVkIGJ5IGhhbmQgKENhYXRpbmdhIGhhcyBubyB3YXNtSGFzaCBwbGFjZWhvbGRlcikuAAAAABdwaW5fY3VycmVudF9vcmFjbGVfY29kZQAAAAAAAAAAAQAAA+kAAAPuAAAAIAAAB9AAAAAKVmF1bHRFcnJvcgAA"]),
      options
    );
  }

   static deploy<T = Client>(args: { admin: string | Address; oracle: string | Address; stable: string | Address; collateral: string | Address; mcr_bps: number; max_price_age: bigint }, options: MethodOptions & Omit<ContractClientOptions, 'contractId'> & { salt?: Uint8Array; address?: string; } & ({ wasmHash: Uint8Array | string; format?: "hex" | "base64"; externalRef?: never; } | { externalRef: ExternalExecutableRef; wasmHash?: never; format?: never; })): Promise<AssembledTransaction<T>> {
    return ContractClient.deploy(args, options);
  }
  public readonly fromJson = {
    admin : this.txFromJson<string>,  oracle : this.txFromJson<string>,  stable : this.txFromJson<string>,  mcr_bps : this.txFromJson<number>,  upgrade : this.txFromJson<void>,  version : this.txFromJson<number>,  position : this.txFromJson<Position>,  liquidate : this.txFromJson<Result<[bigint, bigint], VaultError>>,  collateral : this.txFromJson<string>,  set_oracle : this.txFromJson<void>,  is_liquidatable : this.txFromJson<Result<boolean, VaultError>>,  collateral_price : this.txFromJson<Result<bigint, VaultError>>,  liquidation_pool : this.txFromJson<Result<string, VaultError>>,  unpin_oracle_code : this.txFromJson<void>,  deposit_and_borrow : this.txFromJson<Result<Position, VaultError>>,  pinned_oracle_hash : this.txFromJson<Uint8Array | null>,  repay_and_withdraw : this.txFromJson<Result<Position, VaultError>>,  collateral_ratio_bps : this.txFromJson<Result<bigint, VaultError>>,  set_liquidation_pool : this.txFromJson<void>,  pin_current_oracle_code : this.txFromJson<Result<Uint8Array, VaultError>>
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
   * Build a topics filter row for the "Repaid" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  repaidEventFilter(topicValues?: { user?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Repaid", topicValues);
  }
  /**
   * Build a topics filter row for the "Borrowed" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  borrowedEventFilter(topicValues?: { user?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Borrowed", topicValues);
  }
  /**
   * Build a topics filter row for the "Liquidated" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  liquidatedEventFilter(topicValues?: { borrower?: string | Address }): string[] {
    return this.spec.eventTopicFilter("Liquidated", topicValues);
  }
  /**
   * Build a topics filter row for the "OraclePinned" event, for use in `Api.EventFilter.topics` when calling `server.getEvents`. Omitted fields match any value.
   */
  oraclePinnedEventFilter(): string[] {
    return this.spec.eventTopicFilter("OraclePinned");
  }
}