# Caatinga friction log

Notes from deploying and wiring the four cBRL contracts on testnet with
`@caatinga/cli` 3.14.0. For each item: what we did, what we saw, where it
comes from in Caatinga, and what we'd change. The full runs are in
[`evidence/clean-deploy.log`](evidence/clean-deploy.log) and
[`evidence/demo.log`](evidence/demo.log). Items 1, 2 and 7 quote contract IDs
from our first deployment, where we first hit them; the logs are from the
final one.

## What worked well

- `dependsOn` with `${contracts.X.contractId}` deployed all four contracts
  in the right order on the first try, with constructor arguments taken
  from the artifacts. The only contract ID we copied by hand was the
  native XLM token's (item 8).
- `postDeployRead` with `expect` lets us check every reference between
  contracts after wiring. We pointed one check at the wrong contract on
  purpose and it failed with a clear message:
  `Expected contains "CCPT…" but got ""CAZP…""`.
- The artifacts history tells the two kinds of upgrade apart. After the
  demo the oracle has one `"upgradeType": "in-place"` entry and one
  `"new-contract"` entry, each with its WASM hash and timestamp.
- `ctg upgrade --generate` keeps the contract ID and regenerates the
  bindings in one command.

## 1. Hooks reject contract IDs as arguments

This one breaks the main thing `postDeploy` hooks are for (ADR 0006 gives
`set_minter` as the example). Our first deploy had:

```ts
{ contract: "stable_token", method: "set_minter", args: { minter: "${contracts.cdp_vault.contractId}" } }
```

and printed:

```text
⚠ Deploy succeeded, but post-deploy wiring failed.
⚠   Method arg "minter" looks like a CLI identity alias but could not be resolved to an Address. (CAATINGA_ADDRESS_ALIAS_UNRESOLVED)
⚠   Hint: expected Address (G...), got identity alias "CAZPJCMJY7Z76R47L5TPQHL3J4MSMTYFRFTRYKIZDOPMBCPO3OWXGLCJ". ...
```

The placeholder is resolved first, to a `C…` contract address. Then
`resolveMethodArgs` calls `looksLikeStellarAlias`, which only treats values
matching `STELLAR_ADDRESS_REGEX` (`^G…$`) as addresses. A 56-character
`C…` string matches `/^[A-Za-z0-9_-]+$/`, so Caatinga runs
`stellar keys address C…`, which fails. Any hook that passes a contract ID
as an `Address` argument hits this.

Workaround: put a backslash in front, `"\\${contracts.cdp_vault.contractId}"`.
The escape is checked after placeholder resolution; the backslash is
removed and the alias lookup is skipped. Our
[`caatinga.config.ts`](../caatinga.config.ts) does this, with a comment.

Fix: accept strkeys in general (`^[GCM][A-Z2-7]{55}…`), or skip alias
resolution for values that came from a `${contracts…}` placeholder.

## 2. `ctg deploy` exits 0 when wiring fails

The deploy in item 1 printed `Deploy succeeded, but post-deploy wiring
failed.` and exited 0. We checked this directly by putting the item 1 hook
back and running a full deploy (`ctg deploy exit code = 0`). In a script or
in CI the half-wired system goes unnoticed. In our case the token would
have had no minter and every borrow would revert.

Workaround: [`scripts/clean-deploy.sh`](../scripts/clean-deploy.sh) looks
for the failure message and for `Wire complete` in the output, and exits 1
itself.

Fix: exit non-zero when wiring fails, or add a `--strict-wire` flag.

## 3. A fresh project can't deploy without an artifacts file, and the error doesn't say why

With no `caatinga.artifacts.json`, `ctg deploy` stops with
`CAATINGA_ARTIFACT_NOT_FOUND` and suggests `ctg init`, which is for new
projects. Creating `{"project": "...", "networks": {}}` by hand gives
`CAATINGA_ARTIFACT_INVALID` with "Fix the JSON shape". The missing field
is `"version": 2`. We found it in the zod schema
(`CaatingaArtifactsV2Schema`); the error doesn't pass the zod issues on.

Workaround: `clean-deploy.sh` writes
`{"version": 2, "project": "cbrl-composable", "networks": {}}` first.

Fix: create the file when it's missing, and include the zod issue paths in
`CAATINGA_ARTIFACT_INVALID`.

## 4. Redeploying a dependency leaves the contracts that use it on the old one

Step C of the demo. After `ORACLE_V2=1 npx ctg deploy oracle --upgrade`:

| Where | Oracle ID |
|---|---|
| `caatinga.artifacts.json`, `oracle.contractId` | new (`CBG5S…`) |
| `cdp_vault.oracle()` on-chain | old (`CA4WO…`) |
| `caatinga.artifacts.json`, `cdp_vault.resolvedDeployArgs.oracle` | old |
| `ctg status --strict` | all rows fresh, exit 0 |

Deploying a single contract doesn't run the hooks, and nothing reports
that the vault is still on the old oracle. It keeps reading prices that
nobody updates; only our `max_price_age` check stops it after an hour.

Workaround: every address a contract stores gets a setter hook
(`cdp_vault.set_oracle`), and we run `ctg wire` after any redeploy. The
read check `cdp_vault.oracle contains ${contracts.oracle.contractId}`
fails if we forget.

Fix: after a single-contract redeploy, list the contracts whose
`resolvedDeployArgs` still hold the old ID and offer to run `ctg wire`.

## 5. `ctg status` says everything is fine while the deployment is broken

`ctg status` only reads local files. In the demo it showed four fresh rows
and exited 0 twice while the system wasn't working:

- B3: after `ctg upgrade oracle` the vault refused every call with
  `Error(Contract, #7)`, because the oracle's code no longer matched the
  pin.
- C2: after `ctg deploy oracle --upgrade` the vault was still on the old
  oracle (item 4).

So "consistent `ctg status` output" is easy to get, but it only shows that
the local files agree with each other.

Fix: a `ctg status --check` option that runs the `postDeployRead` hooks as
simulations and adds a WIRED column. The config already has everything it
needs. Until then, `ctg wire` (which reruns the read checks) and
`ctg smoke` are the checks that mean something, and our scripts run both.

## 6. No `wasmHash` placeholder, and rerunning hooks re-approves the pin

To pin the oracle's code the vault needs its WASM hash, but the only
placeholders are `${contracts.X.contractId}` and `${source.address}`. We
read the hash on-chain instead: `cdp_vault.pin_current_oracle_code()`
calls `oracle.executable()`, so the hook doesn't need an argument.

The catch is that `pin_current_oracle_code` is a hook, and every full
`ctg deploy` and every `ctg wire` runs it again. Whatever code the oracle
has at that moment gets pinned. That's what we want after a fresh deploy
or the redeploy in item 4. After an in-place upgrade, though, the pin is
only as good as the rule "review the new code before running `ctg wire`"
([composability-risks.md](composability-risks.md#in-place-upgrade-ctg-upgrade-oracle)).

Fix: a `${contracts.X.wasmHash}` placeholder, so the expected hash can be
written in the config and reviewed with it. A per-hook `once: true`
option, recorded in the artifacts, would also help.

## 7. Read hooks return quoted addresses

`stable_token.minter` comes back as `""CAZP…""`: the Stellar CLI prints the
address as a JSON string, and the message quotes it again. An exact
`expect: "${contracts.cdp_vault.contractId}"` can never match, so all our
address checks use `{ matcher: "contains", value: … }`.

Fix: parse the CLI's JSON before matching, or add an `addressEquals`
matcher.

## 8. The native XLM token can't be a dependency

`cdp_vault` takes the native XLM token contract as collateral. Built-in
asset contracts can't go in `dependsOn` or come from the artifacts, so the
config has the testnet ID `CDLZFC3S…` as a literal, from
`stellar contract id asset --asset native --network testnet`. It's wrong on
any other network.

Fix: something like `${assets.native.contractId}`, resolved per network.

## 9. Generating bindings edits `package.json` but not the lockfile

During deploy, bindings generation added `"buffer": "^6.0.3"` to our
`package.json` (`@caatinga/cli`, "backs the Buffer polyfill in the
bindings"). The lockfile wasn't updated, so the first CI run failed at
`npm ci` with `Missing: buffer@6.0.3 from lock file`. Running
`npm install --package-lock-only` fixed it.

Fix: update the lockfile in the same step, or ask before changing
`package.json`.

## 10. Smaller things

- `buildFeatures` is ignored when `buildRoot` is set (Caatinga warns about
  it). So `ctg build` can't build the v2 oracle; we rely on `ctg upgrade
  oracle` building that one contract on its own, which does use
  `buildFeatures`.
- `ctg doctor` prints `soroban-sdk (not found)` for each contract, because
  they use `soroban-sdk = { workspace = true }`. It should read
  `[workspace.dependencies]`.
- Numbers and short symbols passed to `ctg invoke` still need a backslash
  (`'\XLM'`, `'\10000000000'`), or they're looked up as key names. Same as
  in our two earlier entries.
- `@stellar/stellar-sdk` 17.4.0 triggers `STELLAR_SDK_UNTESTED_VERSION` on
  every bindings run (last tested: 16.0.1). The generated bindings were
  fine.
