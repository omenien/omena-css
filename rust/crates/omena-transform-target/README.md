# omena-transform-target

`omena-transform-target` maps a target feature matrix to target-sensitive
transform passes. It keeps target lowering explicit: opt-in flattening passes
stay blocked unless the caller enables them, and final ordering is delegated to
`omena-transform-passes`.

Browser thresholds that are not fully covered by the embedded browserslist
snapshot are reviewed data, not inline code. The crate reads
`data/browser-thresholds.toml` and validates `data/pass-feature-bindings.toml`
so target-sensitive passes stay tied to explicit source quorum and pass IDs.

## Checking a release query

Use `omena check app.css --target-query 'chrome 140, firefox 146' --json` to
inspect the outermost ordinary CSS `@supports` conditions. In the language
server, supply `targetQuery` on `omena/rustStyleDiagnostics`. An
`unverifiedTargetCondition` hint carries the current UTF-16 range, document
version, dataset identifier, and condition witness. An unknown condition is
retained. This view does not certify that every declaration in the file works
on those browsers.

The resolver issues one syntax policy for the selected releases. Version
intervals in `data/syntax-intervals.json` record removals, partial and prefixed
forms, and subfeatures. Both endpoints of a grouped release must qualify.
Named profiles declare assumptions. Unresolved targets, missing subfeatures
and browser previews cannot justify eliminating a fallback. The compatibility
table and the interval projection share the pinned BCD source.

Run `pnpm check:rust-omena-transform-target-generated-compat` to verify the
projection. After building the native package, run
`CHROME_BIN=/path/to/chrome node rust/crates/omena-diff-test/examples/target-release.mjs OUTPUT`
from the repository root with a fresh output directory. The independent
release comparison uses raw BCD. Browser observations cover the specified
Chrome executable only.
