# @omena/css-build-adapter

Shared build adapter for the Omena CSS Vite and PostCSS integrations.

Most consumers should install `@omena/vite-plugin` or `@omena/postcss-plugin`
instead of depending on this package directly. Use this adapter when you are
building a custom integration and want the same in-process Omena CSS pipeline
used by the official build-tool plugins.

## Install

```sh
npm install -D @omena/css-build-adapter @omena/napi
```

`@omena/napi` is the preferred runtime. The adapter can fall back to
`@omena/wasm` when native bindings are unavailable and `wasmFallback` is not
disabled.

## Basic Usage

```js
const { createOmenaBuildState, runOmenaBuild } = require("@omena/css-build-adapter");

const state = createOmenaBuildState({ cwd: process.cwd() });
const result = await runOmenaBuild(
  "src/Button.module.scss",
  ".button { color: var(--brand); }",
  {
    passes: ["scss-module-evaluate"],
    minify: true,
    sourceMap: true,
  },
  state,
);

console.log(result.code);
console.log(result.map);
```

## Options

- `include` limits which files should be transformed. The default is
  `.module.css` and `.module.scss`.
- `passes` provides an explicit pass list.
- For CSS Modules, `legacyEmission` selects the compatibility report. The
  same engine selects the tokens and validates the final selectors in both
  modes. Plain CSS retains the explicit legacy import inliner.
- Use `runtimeNamedExports` to generate JS bindings. The V0 `namedExports`
  list preserves family candidates for older consumers, including ambiguities.
  A class and ICSS value with the same name remain available in their
  respective namespace objects.
- `minify`, `treeShake`, and `bundle` enable the built-in production pass
  presets. Tree shaking is a request. CSS dependency closure, a
  `closedStyleWorld` flag, and caller-provided reachability lists cannot
  establish a complete set of JS readers. Unbound builds keep the selectors.
  For native module builds, `usage` reports the decision and actual removed
  classes. A current owner-published snapshot with complete, supported named
  reads can authorize CSS pruning. The public type surface stays independent
  of those reads. An explicit `false` always vetoes removal.
  A native Vite entry check records the exact client entry in `usage.entryPath`.
  Its result applies just to that build. A diagnostic receipt cannot be reused
  to authorize another query. `usage.preservedPassIds` lists requested pruning
  passes for which the evidence was insufficient.
- `sources` and `packageManifests` add workspace context for bundle-oriented
  transforms.
- `configFile` prefers the reproducible `omena.toml` config plane and keeps
  `omena.config.{ts,js,mjs,cjs,json,toml}` as compatibility inputs. Set it
  to `false` for fully explicit integration tests or build-tool adapters.
- `sourceMap` controls Source Map V3 output.

The package is part of the Omena CSS mode surface. It is not a separate bundler
product boundary.

## Cache identity

`rebuildAndCache` serves a cached result only after the native engine seals the
current target, additional style sources, package manifests, static config,
resolver generation, target-data snapshot, engine ABI, and pass plan into one
BLAKE3 build-snapshot digest. File paths and mtimes are not sufficient cache
identity: changing dependency bytes at the same path forces a rebuild.

JSON and TOML configuration files participate by content. Dynamic JS, MJS,
CJS, and TypeScript configs can read transitive inputs that the adapter cannot
enumerate, so those shapes rebuild instead of taking a hopeful cache hit.

The `engine` option is an advanced custom-integration and test seam. An
injected engine is responsible for returning an authoritative
`buildSnapshotIdentity`, including its own ABI identity. Do not reuse one build
state while replacing it with a different injected engine that reports the same
digest. The official N-API engine binds its ABI in the native receipt; engines
without the identity endpoint rebuild instead of serving a cache hit.

Repeated `sources` paths are deduplicated before sealing. Repeated
`packageManifests` paths currently make native sealing fail closed, so the build
remains fresh but bypasses the cache until the caller removes the duplicate.
