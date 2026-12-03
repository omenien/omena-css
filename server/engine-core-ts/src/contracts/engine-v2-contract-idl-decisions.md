# Engine V2 Contract IDL Decisions

This document records the enforced contract decisions for the Engine V2 JSON
wire surface. TypeSpec describes the serde JSON shape that crosses the
TypeScript and Rust boundary rather than napi-derive bindings directly, because
the native bridge accepts and returns JSON strings.

Code generation is complete for the owned wire surfaces below. The generator,
drift gate, cross-language fixtures, and round-trip tests enforce these decisions
across generated schemas, TypeScript declarations, and Rust serde structs. The
generated artifact count is reported from `generatedFiles.length` by the contract
gate instead of being copied into this document.

## Contract Owner

The IDL owns the Engine V2 JSON wire contract.

Owned surfaces:

- `server/engine-core-ts/src/contracts/engine-v2.ts`
- `server/engine-host-node/src/engine-output-v2.ts`
- Engine-query result DTOs returned by `server/engine-host-node/src/engine-query-v2.ts`
- Rust input structs projected in `rust/crates/omena-engine-input-producers`
- Rust output DTOs consumed by `rust/crates/engine-shadow-runner`
- Rust query/code-action DTOs consumed through JSON-string bridge paths

Not owned by the IDL:

- Runtime-only host dependencies such as `DocumentAnalysisCache`, `TypeResolver`,
  `StyleDocumentHIR` lookup callbacks, environment values, and workspace cache
  objects.
- Parser algorithms and runtime HIR objects. Their serialized source/style document
  and binding-graph payloads are owned by the IDL; runtime objects are not relocated.

## Input Decisions

`EngineInputV2` remains the canonical input envelope. Its JSON shape is:

- `version`: required literal `"2"`.
- `workspace`: required object with `root`, `classnameTransform`, and `settingsKey`.
- `sources`: required array.
- `styles`: required array.
- `typeFacts`: required array.

Enforced input invariants:

- Source/style documents, binding graphs, and nested composition references have
  named IDL models. Rust document structs are rendered from the emitted schema
  graph; changing a required field therefore changes both Rust and TypeScript
  contracts and invalidates incompatible producers at compile time.
- Runtime adapters project typed fields directly, without JSON re-deserialization.
  The decisions check traverses both wire and runtime input types and requires
  zero opaque `Value` fields, including indirect aliases. Output JSON is outside
  that input-only check.
- Optional HIR metadata preserves omission; required nullable binding resolution
  IDs preserve explicit null and reject a missing field. Existing sparse input
  fixtures retain their historically required document fields.
- NAPI engine input uses the canonical wire type. SDK style queries instead take
  `{ stylePath }`; they are a separate request surface, not an EngineInput envelope.

- TypeScript requires `workspace`; Rust runtime projection now deserializes
  through the generated `EngineInputV2Json` wire DTO first, so JSON without the
  canonical `workspace` field is rejected before projection.
- TypeScript names the compatibility type fact row `TypeFactTableEntryV2`; the
  IDL model name and generated Rust row are `TypeFactEntryV2`.
- TypeScript `StringTypeFactsV2` carries optional `provenance`; Rust consumes the
  generated `StringTypeFactsV2Json`, so optional provenance participates in the
  shared serde JSON contract.
- TypeScript uses string literal unions for fact kind and constraint kind; the
  IDL records the closed value set, while Rust runtime analysis keeps string
  projection fields where existing downstream analysis intentionally remains
  string-indexed.

Rust construction migration targets the declared pre-1.0 minor release: callers
constructing document, binding-graph, or selector-composition fields must provide
IDL-generated values instead of `serde_json::Value`. Existing `TryFrom` result
signatures remain available. Malformed nested payload rejection is intentional;
valid corpus byte parity does not imply source compatibility for Rust constructors.
The input-producer semver intent records this even when cargo-semver-checks emits
no diagnostic for the field-type change.

Canonical decisions:

- `workspace` is part of the canonical full `EngineInputV2` contract. Native
  optional-input helpers that synthesize an empty input must either populate a
  valid default workspace or use a separate optional helper type before the
  generated contract is enforced.
- The IDL model name is `TypeFactEntryV2`. TypeScript may keep
  `TypeFactTableEntryV2` as a compatibility alias while consumers migrate.
- `StringTypeFactsV2.provenance` is part of the canonical contract and is
  optional with skip-on-absence serialization on Rust.
- String kind fields are closed IDL enums for the currently emitted values. New
  values require schema and round-trip fixture updates.
- Generated `EngineInputV2Json` is the cross-language source of truth for wire
  deserialization, with named IDL models for source/style documents, binding
  graphs, and nested composition references (zero opaque `Value` input fields).

## Output Decisions

`EngineOutputV2` remains the canonical output envelope. Its JSON shape is:

- `version`: required literal `"2"`.
- `queryResults`: required array.
- `rewritePlans`: required array.
- `checkerReport`: required object.

Enforced output invariants:

- `server/engine-core-ts/src/contracts/engine-v2.ts` defines the canonical
  `EngineOutputV2` and `QueryResultV2` union.
- `server/engine-host-node/src/engine-output-v2.ts` does not define a second
  `EngineOutputV2`. Its hand-written builder options DTO owns runtime defaulting
  behavior for `queryResults` and `rewritePlans`, not the wire shape.
- `rust/crates/engine-shadow-runner/src/main.rs` no longer defines a local Rust
  `EngineOutputV2` or local `QueryResultV2` union. It aliases the generated Rust
  output DTOs and parses checker finding details only inside shadow summary
  helpers.
- `server/engine-host-node/src/engine-query-v2.ts` constructs the same
  `QueryResultV2` variants but also contains runtime-only options that are not
  wire DTOs.
- `server/engine-host-node/src/code-action-query.ts` contains a hand-written
  Rust query JSON DTO for code-action plans. The runtime `CodeActionPlan` union
  is host-internal, but the JSON payload from Rust is a contract surface.

Rust construction migration targets the declared pre-1.0 minor release: callers
constructing document, binding-graph, or selector-composition fields must provide
IDL-generated values instead of `serde_json::Value`. Existing `TryFrom` result
signatures remain available. Malformed nested payload rejection is intentional;
valid corpus byte parity does not imply source compatibility for Rust constructors.
The input-producer semver intent records this even when cargo-semver-checks emits
no diagnostic for the field-type change.

Canonical decisions:

- `EngineOutputV2` is generated from the IDL and exported from the core contract
  package.
- `QueryResultV2` is a tagged union on `kind` with these variants:
  `expression-semantics`, `source-expression-resolution`, and `selector-usage`.
- `rewritePlans` stays a required array on the wire. Builder helpers may accept
  optional input and normalize to an empty array, but generated output DTOs must
  not make the wire field optional.
- `CheckerReportV1` and `TextRewritePlan<unknown>` are referenced contract
  dependencies. The IDL must either import their schema fragments or explicitly
  model them as versioned referenced schemas, not duplicate ad-hoc shapes.
- Host builder input DTOs can be generated helper input types, but runtime-only
  dependency bags in `engine-query-v2.ts` stay manual.
- The Rust shadow-runner output mirror is replaced by the shared generated Rust
  output module; shadow-only checker finding summaries remain local analysis
  helpers, not wire DTOs.
- The Rust code-action JSON plan shape must be IDL-owned; the host-internal
  `CodeActionPlan` workspace-edit union stays TypeScript-only.

## Codegen Requirements

The generator produces all of the following from one authoritative IDL:

- TypeScript contract declarations for Engine V2 input and output.
- Rust serde structs for Engine V2 input, re-used by the bridge and query crates.
- Rust serde structs for Engine V2 output, re-used by the shadow runner.
- JSON Schema artifacts for input, output, query result variants, and the
  code-action query JSON surface.
- A drift gate that renders every output and fails when a committed artifact
  differs from the generated source.

## Toolchain Decision

The implementation uses:

- TypeSpec 1.14 with `@typespec/json-schema` 1.14 as the IDL front-end and JSON
  Schema emitter.
- Separate JSON Schema files, not a bundled schema file. The bundled emitter mode
  currently leaves `$ref` values that downstream TypeScript generation treats as
  external files; separate files plus an explicit schema root are deterministic.
- `json-schema-to-typescript` 15.0.4 for generated TypeScript declaration smoke
  checks.
- A repo-owned Rust serde emitter path for generated Rust structs. The toolchain
  smoke gate emits a Rust proof crate from the IDL decisions and checks serde
  round-trips for `workspace`, `provenance`, tagged query results, required
  `rewritePlans`, and code-action query JSON.

The toolchain proof command is `pnpm check:engine-v2-contract-idl-toolchain`.
The production drift gate is `pnpm check:engine-v2-contract-idl-generated`; it
renders every IDL-owned TypeScript and Rust surface in check mode and compares
the result with the committed artifact. The toolchain proof validates the
compiler path, while the drift gate owns stale generated file detection.

The generator must preserve:

- camelCase serde names.
- Optional field omission semantics.
- Required array fields on canonical envelopes.
- Tagged-union discriminants.
- Byte-canonical fixture stability for both TypeScript-produced and
  Rust-produced JSON.

## Verification Requirements

Completion requires tests that cover both directions:

- TypeScript-produced `EngineInputV2` parses in Rust and serializes to the same
  canonical JSON after normalization.
- Rust-produced or Rust-consumed `EngineInputV2` validates against the schema and
  includes the canonical `workspace` and optional `provenance` behavior.
- TypeScript-produced `EngineOutputV2` validates against the schema and
  round-trips through the Rust output DTO.
- Rust shadow payload output validates against the same `EngineOutputV2` schema.
- Query result fixtures cover all `QueryResultV2.kind` variants.
- Code-action query JSON fixtures cover the Rust-produced action plan shape.

Structural or key-set-only comparison is not sufficient. The gate must compare
canonical serialized bytes after one normalization pass so that rename drift,
missing optional omission rules, and optional-vs-required array drift are visible.
