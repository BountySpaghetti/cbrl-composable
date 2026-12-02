# Caatinga friction log (multi-contract deployment and `ctg wire`)

Everything below was hit while deploying and wiring this four-contract graph
on Stellar testnet with `@caatinga/cli` 3.14.0. Each item has a reproduction,
the output we saw, where in Caatinga it comes from, and a suggested fix. The
full runs are in [`evidence/clean-deploy.log`](evidence/clean-deploy.log) and
[`evidence/demo.log`](evidence/demo.log).

## What worked well

- **The dependency graph is the right abstraction.** `dependsOn` plus
  `${contracts.X.contractId}` deployed four contracts in the right order,
  with constructor arguments resolved from artifacts, on the first attempt.
  No contract ID was copied by hand except the native XLM token's (item 8).
- **`postDeployRead` with `expect` turns wiring into something you can
  check.** Our six read checks verify every edge of the graph after each
  wire. When we deliberately pointed one at the wrong contract, it failed
  with a precise message (`Expected contains "CCPT…" but got ""CAZP…""`).
- **Artifacts history distinguishes the two upgrade kinds.** After the demo
  the oracle's history records both an `"upgradeType": "in-place"` entry and
  a `"new-contract"` entry, with WASM hashes and timestamps.
- **`ctg upgrade` with `--generate`** keeps the contract ID and the bindings
  fresh in one step.

## 1. Hook arguments that are contract IDs are rejected by Caatinga's own alias check

**Impact: high. It breaks the main use case `postDeploy` hooks exist for.**

ADR 0006 describes hooks as the place for `set_minter`-style wiring between
contracts. Our first full deploy did exactly that:

```ts
{ contract: "stable_token", method: "set_minter", args: { minter: "${contracts.cdp_vault.contractId}" } }
```

Output:

```text
⚠ Deploy succeeded, but post-deploy wiring failed.
⚠   Method arg "minter" looks like a CLI identity alias but could not be resolved to an Address. (CAATINGA_ADDRESS_ALIAS_UNRESOLVED)
⚠   Hint: expected Address (G...), got identity alias "CAZPJCMJY7Z76R47L5TPQHL3J4MSMTYFRFTRYKIZDOPMBCPO3OWXGLCJ". ...
```

**Cause.** The placeholder is resolved first, to a `C…` contract address.
Then `resolveMethodArgs` runs `looksLikeStellarAlias`, which only exempts
values matching `STELLAR_ADDRESS_REGEX = ^G…$`. A 56-character `C…` string
matches `/^[A-Za-z0-9_-]+$/`, so Caatinga runs `stellar keys address <C…>`,
which fails (`@caatinga/core` `dist/index.js`, `looksLikeStellarAlias` and
`resolveMethodArgs`). Every hook that passes a contract ID as an `Address`
argument is affected.

**Workaround.** Prefix the value with a backslash,
`"\\${contracts.cdp_vault.contractId}"`. The escape check runs after
placeholder resolution, strips the backslash and skips the alias lookup.
That is what [`caatinga.config.ts`](../caatinga.config.ts) does, with a
comment explaining why.

**Suggested fix.** Treat strkeys as addresses: `^[GC][A-Z2-7]{55}$` (and
`M…` muxed accounts). Even better, skip alias resolution entirely for any
value that came from a `${contracts…}` placeholder.

## 2. A failed wiring step still makes `ctg deploy` exit 0

The deploy in item 1 printed `Deploy succeeded, but post-deploy wiring
failed.` and exited **0**. We checked the exit code directly by
reintroducing the item 1 hook and running a full `ctg deploy`: it printed
`ctg deploy exit code = 0`. In CI, or in any script that chains commands,
the half-wired graph goes unnoticed. In our case the token would have had
no minter, so every borrow would revert.

**Workaround.** [`scripts/clean-deploy.sh`](../scripts/clean-deploy.sh)
greps the output for the failure banner and for `Wire complete`, and exits
non-zero itself.

**Suggested fix.** Exit non-zero when wiring fails, or add `--strict-wire`.
The contracts did deploy, but the system is not usable.

## 3. A clean project can't deploy until an artifacts file exists, and the error doesn't say what's wrong

On a fresh checkout with no `caatinga.artifacts.json`:

```text
caatinga.artifacts.json was not found.   Code: CAATINGA_ARTIFACT_NOT_FOUND
Hint: Run ctg init, or create the artifacts file before deploying ...
```

`ctg init` scaffolds a new project, so it is not the answer for an existing
one. Creating `{"project": "...", "networks": {}}` by hand then gives:

```text
caatinga.artifacts.json is invalid.      Code: CAATINGA_ARTIFACT_INVALID
Hint: Fix the JSON shape before running Caatinga commands.
```

The missing piece is `"version": 2`, which we found by reading the zod
schema (`CaatingaArtifactsV2Schema`). The error swallows the zod issue
list that would have said so.

**Workaround.** `clean-deploy.sh` seeds
`{"version": 2, "project": "cbrl-composable", "networks": {}}`.

**Suggested fix.** Have `ctg deploy` create an empty artifacts file when it
is missing (it writes the file anyway), and include the zod issue paths in
`CAATINGA_ARTIFACT_INVALID`.

## 4. Redeploying a dependency leaves its dependents on the old contract, on-chain and in the artifacts

This is step C of [`evidence/demo.log`](evidence/demo.log).
`ORACLE_V2=1 npx ctg deploy oracle --upgrade` gave the oracle a new ID.
Afterwards:

| Where | Oracle ID it holds |
|---|---|
| `caatinga.artifacts.json` → `oracle.contractId` | **new** (`CD3EL…`) |
| `cdp_vault.oracle()` on-chain | **old** (`CBHJK…`) |
| `caatinga.artifacts.json` → `cdp_vault.resolvedDeployArgs.oracle` | **old** |
| `ctg status --strict` | all four rows `✓ fresh`, exit 0 |

A single-contract deploy doesn't run the wiring hooks, so nothing tells you
the graph is now split. The vault keeps pricing from an oracle nobody
updates. Only our own `max_price_age` check eventually halts it.

**Workaround.** Model every dependency the dependent stores as an overwrite
setter in `postDeploy` (`cdp_vault.set_oracle`), then run `ctg wire` after
any redeploy. Our `postDeployRead` check
`cdp_vault.oracle contains ${contracts.oracle.contractId}` catches the split
as soon as wire runs.

**Suggested fix.** After a single-contract redeploy, list the dependents
whose `resolvedDeployArgs` reference the old ID, and offer to run `ctg wire`
(or do it by default). Recording the superseded ID in the dependents'
artifacts would help too.

## 5. `ctg status` is green while the deployed graph is broken

`ctg status` reads only local files. In our demo it printed four `✓ fresh`
rows and exited 0 in two states where the system was not working:

- **B3.** After `ctg upgrade oracle`, the vault refused every operation with
  `Error(Contract, #7)` because the oracle's code no longer matched its pin.
- **C2.** After `ctg deploy oracle --upgrade`, the vault still pointed at
  the old oracle (item 4).

The bounty asks for "consistent `ctg status` output", and status will
always look consistent, because it cannot see the chain.

**Suggested fix.** Add `ctg status --check` (or `--network-check`) that
runs the configured `postDeployRead` hooks as read-only simulations and
shows a WIRED column. The data is already in the config; status just
doesn't use it. Until then, `ctg wire` (which re-runs the read checks) and
`ctg smoke` are the real consistency checks. Our scripts run both.

## 6. No `wasmHash` placeholder, and replayed hooks re-approve safety-critical state

To pin the oracle's code, the vault needs the oracle's WASM hash. Caatinga
has only `${contracts.X.contractId}` and `${source.address}`, so a hook
can't pass the hash in. We read it on-chain instead:
`cdp_vault.pin_current_oracle_code()` calls `oracle.executable()` and
stores the hash, so the hook needs no arguments.

The side effect: `pin_current_oracle_code` is a `postDeploy` hook, and
**every** full `ctg deploy` replays every hook. So any full deploy, or any
`ctg wire`, silently re-approves whatever code the oracle runs at that
moment. That is fine for a fresh deploy and for the redeploy in item 4.
But it means "re-pin after review" is only as strong as the habit of never
running `ctg wire` before reviewing.
[`composability-risks.md`](composability-risks.md#dependency-upgrades)
covers the operational rule we follow.

**Suggested fix.** Add a `${contracts.X.wasmHash}` placeholder, so a pin
can be stated declaratively in the config and reviewed in code review.
Also add per-hook `once: true` (recorded in artifacts) for hooks that
should not replay.

## 7. Read hooks return addresses with extra quotes, so exact `expect` can never match a contract ID

`stable_token.minter` returns `""CAZP…""` (JSON-quoted by the Stellar CLI,
then quoted again in the message). An exact `expect:
"${contracts.cdp_vault.contractId}"` therefore never matches. We use
`{ matcher: "contains", value: … }` for every address check.

**Suggested fix.** Parse the CLI's JSON output before matching, or add an
`addressEquals` matcher.

## 8. The native XLM token contract can't be a dependency, so its ID is the one hand-copied value

`cdp_vault` needs the native XLM token contract as its collateral token.
Built-in asset contracts can't be listed in `dependsOn` or resolved through
artifacts, so the config carries a literal `CDLZFC3S…` from `stellar
contract id asset --asset native --network testnet`. It is correct on
testnet but wrong on any other network.

**Suggested fix.** Add a placeholder such as `${assets.native.contractId}`
(and `${assets.CODE:ISSUER.contractId}`), resolved per network. That would
make built-in assets first-class in the graph.

## 9. Smaller items

- **`buildFeatures` is ignored when `buildRoot` is set.** That is
  documented with a warning, but it means `ctg build` can't produce the v2
  oracle. We rely on `ctg upgrade oracle` doing a single-contract build,
  which does apply `buildFeatures` (`ORACLE_V2=1` in the config).
- **`ctg doctor` reports `soroban-sdk (not found)`** for every contract,
  because they inherit it with `soroban-sdk = { workspace = true }`. Doctor
  should read the workspace's `[workspace.dependencies]`.
- **Numbers and short symbols in `ctg invoke` arguments still need a
  backslash** (`'\XLM'`, `'\10000000000'`) or they are looked up as key
  aliases. This was also in our two earlier submissions' friction logs.
- **`@stellar/stellar-sdk` 17.4.0 triggers
  `STELLAR_SDK_UNTESTED_VERSION`** on every bindings run (last tested:
  16.0.1). The output was correct for our contracts.
