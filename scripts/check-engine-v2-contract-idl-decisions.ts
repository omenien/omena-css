import { strict as assert } from "node:assert";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { engineV2ContractIdlGeneratedFiles } from "./engine-v2-contract-idl-files";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function read(relativePath: string): string {
  return fs.readFileSync(path.join(repoRoot, relativePath), "utf8");
}

function assertIncludes(file: string, content: string, expected: string): void {
  assert.ok(content.includes(expected), `${file} must contain ${expected}`);
}

function assertDoesNotMatch(file: string, content: string, pattern: RegExp): void {
  assert.ok(!pattern.test(content), `${file} must not match ${pattern}`);
}

const decisionDocPath = "contracts/engine-v2/decisions.md";
const rustInputPath = "rust/crates/omena-engine-input-producers/src/lib.rs";
const generatedRustInputPath =
  "rust/crates/omena-engine-input-producers/src/engine_contract_v2_idl_generated.rs";
const shadowRunnerPath = "rust/crates/engine-shadow-runner/src/main.rs";

const decisionDoc = read(decisionDocPath);
const rustInput = read(rustInputPath);
const generatedRustInput = read(generatedRustInputPath);
const shadowRunner = read(shadowRunnerPath);

for (const expected of [
  "workspace",
  "provenance",
  "TypeFactEntryV2",
  "EngineOutputV2",
  "QueryResultV2",
  "code-action query JSON",
  "Rust shadow-runner",
]) {
  assertIncludes(decisionDocPath, decisionDoc, expected);
}

for (const expectedHeading of [
  "## Contract Owner",
  "## Input Decisions",
  "## Output Decisions",
  "## Verification Requirements",
]) {
  assertIncludes(decisionDocPath, decisionDoc, expectedHeading);
}
assertIncludes(decisionDocPath, decisionDoc, "`generatedFiles.length`");
assertDoesNotMatch(decisionDocPath, decisionDoc, /pre-codegen|Codegen must not start/u);
assertDoesNotMatch(decisionDocPath, decisionDoc, /Current drift to resolve/u);

for (const generatedFile of engineV2ContractIdlGeneratedFiles) {
  assert.ok(fs.existsSync(path.join(repoRoot, generatedFile)), `${generatedFile} must exist`);
}

assertIncludes(rustInputPath, rustInput, "pub struct EngineInputV2");
assertIncludes(
  rustInputPath,
  rustInput,
  "pub type EngineInputWireV2 = engine_contract_v2_idl_generated::EngineInputV2Json;",
);
assertIncludes(rustInputPath, rustInput, "impl<'de> Deserialize<'de> for EngineInputV2");
assertIncludes(rustInputPath, rustInput, "EngineInputWireV2::deserialize(deserializer)?");
assertIncludes(
  rustInputPath,
  rustInput,
  "pub type TypeFactEntryV2 = engine_contract_v2_idl_generated::TypeFactEntryV2Json;",
);
assertIncludes(
  rustInputPath,
  rustInput,
  "pub type StringTypeFactsV2 = engine_contract_v2_idl_generated::StringTypeFactsV2Json;",
);
assertIncludes(rustInputPath, rustInput, '#[serde(rename_all = "camelCase")]');
// Traverse named Rust input types, including aliases and nested HIR fields.
// Output DTOs in the same generated module may still carry JSON values.
const inputTypeBodies = new Map<string, string>();
for (const source of [generatedRustInput, rustInput]) {
  for (const match of source.matchAll(/pub (?:struct|enum) (\w+) \{([\s\S]*?)^\}/gmu)) {
    inputTypeBodies.set(match[1]!, match[2]!);
  }
  for (const match of source.matchAll(/pub type (\w+)\s*=\s*([^;]+);/gu)) {
    inputTypeBodies.set(match[1]!, match[2]!);
  }
}
const pendingInputTypes = ["EngineInputV2Json", "EngineInputV2"];
const visitedInputTypes = new Set<string>();
while (pendingInputTypes.length > 0) {
  const name = pendingInputTypes.pop()!;
  if (visitedInputTypes.has(name)) continue;
  visitedInputTypes.add(name);
  const body = inputTypeBodies.get(name);
  assert.ok(body, `missing EngineInput contract type: ${name}`);
  assert.doesNotMatch(body, /\bValue\b/u, `${name} must not contain an opaque JSON Value`);
  for (const token of body.matchAll(/\b[A-Za-z][A-Za-z0-9_]*\b/gu)) {
    if (inputTypeBodies.has(token[0])) pendingInputTypes.push(token[0]);
  }
}
assert.ok(visitedInputTypes.has("EngineBindingGraphV2Json"));
assert.ok(visitedInputTypes.has("EngineComposesRefV2Json"));
assertIncludes(
  "rust/crates/omena-napi/src/engine_napi_contract_idl_generated.rs",
  read("rust/crates/omena-napi/src/engine_napi_contract_idl_generated.rs"),
  "pub type EngineNapiEngineInputV2Json = omena_query::EngineInputWireV2;",
);

assertIncludes(generatedRustInputPath, generatedRustInput, "pub struct TypeFactEntryV2Json");
assertIncludes(generatedRustInputPath, generatedRustInput, "pub struct StringTypeFactsV2Json");
assertIncludes(generatedRustInputPath, generatedRustInput, "pub provenance: Option<String>");

assertIncludes(shadowRunnerPath, shadowRunner, "EngineOutputV2Json as EngineOutputV2");
assertIncludes(shadowRunnerPath, shadowRunner, "QueryResultV2Json as QueryResultV2");
assertDoesNotMatch(shadowRunnerPath, shadowRunner, /struct EngineOutputV2\s*\{/);
assertDoesNotMatch(shadowRunnerPath, shadowRunner, /enum QueryResultV2\s*\{/);

process.stdout.write(
  `${JSON.stringify(
    {
      schemaVersion: "0",
      product: "engine-v2.contract-idl-decisions",
      decisionDoc: decisionDocPath,
      generatedFileCount: engineV2ContractIdlGeneratedFiles.length,
      engineInputTypeCount: visitedInputTypes.size,
      engineInputOpaqueValueCount: 0,
      checkedSurfaces: [rustInputPath, generatedRustInputPath, shadowRunnerPath],
    },
    null,
    2,
  )}\n`,
);
