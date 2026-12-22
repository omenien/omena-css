# @omena/typescript-content-mapper

Opt in to TypeScript 7.1 checking for plain `.module.css` imports in a trusted
project. Install the matching `@omena/css-build-adapter` and `@omena/napi`
builds that advertise `localDeclaration`. Add this top-level property in
`tsconfig.json`.

```json
{
  "contentMappers": [{ "package": "@omena/typescript-content-mapper" }]
}
```

Inspect the project's configured executables before using `tsc --runExternalCode`.
The flag authorizes external code for the project. Editor trust and execution
settings are separate. The mapper never opts the project in by itself.

Default imports and `classExports` expose local class keys. `valueExports` holds
ICSS values. A named binding is present only if the Omena binding table admits it.
The mapper uses TypeScript's current input, including unsaved changes. It neither
reads an adjacent declaration nor runs Sass, PostCSS, Vite or a project config.
Host-specific query strings and plugins that change public keys require
matching declarations from the build. The mapper does not attest runtime
availability of composed styles.

## Choosing a host for import attributes

A project can add one or more of the following entries to the TypeScript
`compilerOptions.types` list when its runtime or bundler actually implements
the corresponding attribute. Preserve any other types the app uses.

```json
{
  "compilerOptions": {
    "types": [
      "@omena/typescript-content-mapper/host-css",
      "@omena/typescript-content-mapper/host-text",
      "@omena/typescript-content-mapper/host-bytes"
    ]
  }
}
```

These ambient declarations apply to all matching import specifiers within
the project. They give `type: "css"` a `CSSStyleSheet` (requires DOM types),
`type: "text"` a string and `type: "bytes"` a `Uint8Array`. The ordinary
module still gets its precise keys. A wildcard may also match a missing file.
Check existence separately in the workspace and at build time. Enabling a
type does not install a runtime loader or change Vite's support for the request.
