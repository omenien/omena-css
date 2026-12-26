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

- `packages/css-build-adapter/bundler-host-contract.generated.d.ts`
- Rust input structs projected in `rust/crates/omena-engine-input-producers`
- Rust output DTOs consumed by `rust/crates/omena-query` and `rust/crates/omena-lsp-server`
- Rust parse-tree, property-metadata, NAPI boundary, external corpus envelope, and SDK workflow DTOs

Not owned by the IDL:

- Runtime-only host dependencies, environment values, and workspace cache objects.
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
  graph; changing a required field invalidates incompatible producers at compile time.
- Runtime adapters project typed fields directly, without JSON re-deserialization.
  The decisions check traverses both wire and runtime input types and requires
  zero opaque `Value` fields, including indirect aliases. Output JSON is outside
  that input-only check.
- Optional HIR metadata preserves omission; required nullable binding resolution
  IDs preserve explicit null and reject a missing field.
- NAPI engine input uses the canonical wire type. SDK style queries instead take
  `{ stylePath }`; they are a separate request surface, not an EngineInput envelope.
- `TypeFactEntryV2` is the IDL model name and generated Rust row.
- `StringTypeFactsV2` carries optional `provenance` with skip-on-absence serialization.

## Output Decisions

`EngineOutputV2` remains the canonical output envelope. Its JSON shape is:

- `version`: required literal `"2"`.
- `queryResults`: required array.
- `rewritePlans`: required array.
- `checkerReport`: required object.

Enforced output invariants:

- `QueryResultV2` is a tagged union on `kind` with variants:
  `expression-semantics`, `source-expression-resolution`, and `selector-usage`.
- `rewritePlans` stays a required array on the wire.
- Rust query, LSP, and code-action query JSON DTOs alias the generated Rust
  output module rather than maintaining ad-hoc local wire definitions.

## Codegen Requirements

The generator produces all of the following from one authoritative IDL:

- TypeScript bundler-host contract declarations (`packages/css-build-adapter/bundler-host-contract.generated.d.ts`).
- Rust serde structs for Engine V2 input/output, parse-tree, external corpus envelope,
  property metadata, NAPI boundary, and SDK workflow contracts.
- A drift gate that renders every output and fails when a committed artifact
  differs from the generated source.

## Toolchain Decision

The implementation uses:

- TypeSpec 1.19 with `@typespec/json-schema` 1.19 as the IDL front-end and JSON
  Schema emitter.
- Separate JSON Schema files, not a bundled schema file.
- `json-schema-to-typescript` 17.0.1 for TypeScript declarations. The generator
  passes a private copy with TypeSpec's object seal `{"not": {}}` expressed as
  `false` to the renderer. This keeps sealed input models closed and preserves
  typed dictionaries and the original validation schemas.
- A repo-owned Rust serde emitter path for generated Rust structs.

## Verification Requirements

- Rust-produced and Rust-consumed `EngineInputV2` validates against the schema and
  includes the canonical `workspace` and optional `provenance` behavior.
- Query result fixtures cover all `QueryResultV2.kind` variants.
- Code-action query JSON fixtures cover the Rust-produced action plan shape.
- The drift gate (`pnpm check:engine-v2-contract-idl-generated`) compares every
  generated artifact byte-for-byte.
