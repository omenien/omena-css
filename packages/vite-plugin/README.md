# @omena/vite-plugin

Use the Vite plugin with a matching Omena engine and Vite 8. This page
describes the workspace candidate. The examples require the engine, shared
adapter and plugin from the same build. A previously published package may
lack the module projection needed for linked classes.

## Vite config

```js
import { omenaCss } from "@omena/vite-plugin";

export default {
  plugins: [
    omenaCss({
      passes: ["comment-strip", "whitespace-strip"],
      minify: true,
    }),
  ],
};
```

## Module ownership in development and builds

The default export and `classExports` contain local class names and their full
composed token sequences. `valueExports` contains ICSS values. An unambiguous,
eligible name also has a named export. Use `styles["foo-bar"]` for a class that
cannot be a named identifier. Import `@omena/typescript-content-mapper` through
the TypeScript project's `contentMappers` setting for plain `.module.css` files.
A mapper that sees only the original CSS cannot describe keys invented by
another build plugin.

For a plain, included `.module.css`, `.module.scss` or `.module.less` request,
Omena emits one JavaScript module importing an already scoped, ordinary CSS
asset. Vite handles CSS loading, relative URLs, extraction and HMR. The plugin
uses the in-process native binding or a compatible WASM binding when fallback
is enabled. It never starts a CLI or a Cargo build. Use `sources` and
`packageManifests` for explicit inputs. Vite resolves workspace dependencies for `composes`, `@value` and ICSS
`:import`. The engine resolves their values under the same snapshot as the
entry. An ICSS alias stays private until it is re-exported. A named `@value`
is available through `valueExports` and through an unambiguous named export.
A cycle, missing value, unresolved composition or invalid emitted stylesheet
prevents publishing the affected pair.

### Pruning CSS for one client entry

Use `omenaCss({ treeShake: true, closedStyleWorld: true })` only when the
client program accounts for every consumer. Leave `closedStyleWorld` unset
when separate server builds, HTML, other apps or code using generated token
strings can refer to the same CSS.

The native path supports a single absolute JS or MJS build input, a directly
imported sibling `.module.css` and statically resolved class reads. The engine
checks the actual input bytes and Vite verifies the module graph before
extraction and again at build completion. If the graph changes too late to
restore the full stylesheet, the build fails. Dev, HTML, watch, multi-entry,
plugin-transformed, ambiguous and dynamic inputs keep all rules. Named exports
and types remain available. The class proof does not authorize pruning values,
keyframes or custom properties.

To opt into additional views of the same local module in a browser project,
use `omenaCss({ importAttributes: ["css", "text", "bytes"] })`. Select only the
views the project needs. For example,

```js
import classes from "./button.module.css";
import sheet from "./button.module.css" with { type: "css" };
import source from "./button.module.css" with { type: "text" };
import bytes from "./button.module.css" with { type: "bytes" };
shadowRoot.adoptedStyleSheets = [sheet];
```

The sheet is ordinary Vite-processed CSS for the original selectors. It does
not use the class tokens from `classes`. Text is decoded as UTF-8 and bytes
are a `Uint8Array` of the local input. Enable the corresponding `host-css`,
`host-text` and `host-bytes` types from `@omena/typescript-content-mapper`
in TypeScript projects. The sheet requires browser CSS and a local `.css`
input. Unsupported attributes on Omena-owned requests are errors. Use
literal requests with a static `with` clause or literal dynamic options.

Vite retains ordinary requests with queries, user-defined
CSS Modules policies and non-cooperating pre-transform chains. Set
`devRuntime: false` for host ownership in both modes. In host mode the shape
and output follow Vite and the user's plugins. Omena's separate class and
value namespaces apply only to Omena-owned modules. The build summary at
`virtual:omena-css/build-summary` reports the observed host table when the
standard callback is available. Where a plain CSS transform input can be
observed, `decision.observation` compares that input's declared keys with the
callback keys. For example, a later plugin can replace `primary` with `tail`.
The summary reports the missing and extra names. This observation has no
per-request revision or proof of the token values, source positions or
namespace split. The surface remains `hostOnly`. User CSS Modules callbacks
are left untouched.

## Transform input and hot updates

A cooperating pipeline can implement `styleInput({ id, code, command })`. Return
the complete current `code`, all absolute `dependencies` and an optional V3
`map` to the input document. The default stage is `"source"`. Use
`stage: "css"` for preprocessed bytes. In supported Vite configurations the
plugin invokes Vite's preprocessor for Sass and Less source before the
module step. The original path stays the base for resolution and maps.
A provider supplying CSS skips the source preprocessor. Run the transformation once in the provider.
Omena does not replay Vite plugins. Explicit providers with changed bytes fail
in `requireDiskSource` mode. Without a trustworthy link the emitted asset
has no map back to disk. Non-module transform hooks can consume virtual inputs
directly and skip them in strict mode.

For Omena-owned runtime requests, `decision.mapperSurface` compares the
observed `.module.css` declaration (disk or current Vite overlay) with the runtime module's public
bindings. The comparison reuses the engine's declaration text, namespaces,
canonical names and named-export decisions. `sameSource` means the input bytes
match. When a provider changes bytes, `sameBindings` accepts a matching public
surface and marks coordinates unverified. `differentBindings` lists
`missingAtRuntime` and `addedAtRuntime`. For example, a provider replacing
`.button` with `.action` removes the first class and introduces the second.
The result is `unsupported` for a non-CSS language or unavailable declaration.

Set `requireMapperParity: true` to reject incompatible or unsupported
Omena-owned runtime modules before publication. An unchanged entry may
compose an export introduced by a provider. The check therefore also compares
the local declarations before and after each transformed CSS Module dependency,
without rerunning its provider. `graphCompatible` includes these checks and
`dependencies` identifies changed inputs. The direct transform hook compares
caller-supplied module code with disk when both are available. Host-owned modules and resource
imports remain under their own contracts. This check cannot see unsaved editor
text or authorize edits through a transformed source map. The older
`decision.mapperInput` still reports `sameSource` or `unverified` for input
bytes alone. The same provider must cover transformed dependencies. A matching
opaque hook on a dependency stops that graph before publishing a pair.

CSS-only changes update the ordinary asset. A token or value change also
updates the JavaScript module. Shape changes propagate through importers to
their acceptance boundaries. Consumers that copy class strings into the DOM
must re-render when they accept an update. A failed rebuild retains the last
published pair with `decision.current` set to false. Editing or recreating a
watched dependency retries the affected consumers. Creating a higher-priority
Omena configuration file or removing the selected file also re-evaluates
affected entries.

Each cached build summary reports the input's provenance without introducing a
second source-identity hash:

| Classification     | Meaning                                                       |
| ------------------ | ------------------------------------------------------------- |
| `disk-backed`      | The transform input is byte-identical to the disk file.       |
| `virtual-with-map` | The input differs and has a usable upstream combined map.     |
| `virtual-only`     | The input differs, or has no disk file, without a usable map. |

The summary includes `classification`, a nullable BLAKE3 `inputDigest`, a
nullable `diskDigest`, a nullable `reason`, `upstreamMapPresent`, and
`upstreamMapSources`. The input digest is the target-source digest already owned
by the build-snapshot identity. A disk-backed input still builds when the engine
or a dynamic configuration cannot seal that identity; its digests are `null`
and `reason` names the cache-bypass cause. On an engine without build-snapshot
identity support, disk-backed and virtual inputs still build with
`inputDigest: null`, and `reason` is `engineMissingBuildSnapshotIdentity`.

A source map is accepted as upstream provenance only when one unambiguous
`sources[i]` normalizes to the transformed file, `sourcesContent[i]` is the
matching disk source, and a non-identity mapped segment names that same source.
Foreign-source and identity-only maps remain `virtual-only`; Vite's synthesized
identity fallback is not presented as proof of an upstream transform.

The following census measures pre-transform inputs using the resolved example
configuration. It does not count browser results. The example shares the same
source-marker transform with its explicit provider. The separate browser
gate checks the actual provider, module bindings and applied styles.

<!-- omena-vite-virtual-source-admission-census:start -->

```json
{
  "schemaVersion": "1",
  "product": "omena-vite.virtual-source-admission-census",
  "package": "@omena/vite-plugin",
  "countUnit": "inputs",
  "semverIntent": "next-pre-1.0-minor",
  "laneScope": {
    "build": "resolved Vite pre-transform chain",
    "serveDevRuntime": "explicit styleInput provider or source"
  },
  "rows": [
    {
      "input": "examples/plugin-consumers/src/App.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/01-basic/Button.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/02-multi-binding/Button.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/02-multi-binding/Card.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/03-multiline/MultilineForm.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/04-dynamic/DynamicKeys.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/05-global-local/GlobalLocal.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/06-alias/Alias.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/07-function-scoped/FunctionScoped.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/08-css-only/CssOnly.module.css",
      "population": "examples",
      "included": false,
      "provenanceClass": "not-included",
      "admission": "not-included",
      "upstreamTransforms": []
    },
    {
      "input": "examples/src/scenarios/09-large/Large.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/10-clsx/Clsx.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/11-ts-path/TsPath.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/12-nested-style-facts/NestedStyleFacts.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/13-shadowing/Shadowing.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/14-non-finite-dynamic/NonFiniteDynamic.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/15-composes/Base.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/15-composes/Composes.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/16-diagnostics-recovery/BrokenComposes.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/16-diagnostics-recovery/DiagnosticsRecovery.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/16-diagnostics-recovery/DiagnosticsRecoveryBase.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/17-bracket-access/BracketAccess.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/18-less-module/LessModule.module.less",
      "population": "examples",
      "included": false,
      "provenanceClass": "not-included",
      "admission": "not-included",
      "upstreamTransforms": []
    },
    {
      "input": "examples/src/scenarios/19-keyframes/Keyframes.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/20-value/Value.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "examples/src/scenarios/20-value/ValueTokens.module.scss",
      "population": "examples",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "test/_fixtures/real-project-corpus/AnalyticsGrid.module.less",
      "population": "real-project-corpus",
      "included": false,
      "provenanceClass": "not-included",
      "admission": "not-included",
      "upstreamTransforms": []
    },
    {
      "input": "test/_fixtures/real-project-corpus/ButtonVariants.module.scss",
      "population": "real-project-corpus",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "test/_fixtures/real-project-corpus/MarketingCard.module.scss",
      "population": "real-project-corpus",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "test/_fixtures/real-project-corpus/MarketingCardBase.module.scss",
      "population": "real-project-corpus",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "test/_fixtures/real-project-corpus/StatusChip.module.scss",
      "population": "real-project-corpus",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    },
    {
      "input": "test/_fixtures/real-project-corpus/StatusChipTokens.module.scss",
      "population": "real-project-corpus",
      "included": true,
      "provenanceClass": "virtual-with-map",
      "admission": "newly-admitted",
      "upstreamTransforms": ["examples-upstream-virtual-source"]
    }
  ],
  "totals": {
    "trackedInputs": 32,
    "included": 29,
    "notIncluded": 3,
    "existing": 0,
    "newlyAdmitted": 29,
    "byProvenance": {
      "diskBacked": 0,
      "virtualWithMap": 29,
      "virtualOnly": 0
    }
  }
}
```

<!-- omena-vite-virtual-source-admission-census:end -->
