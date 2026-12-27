import { execFileSync } from "node:child_process";
import { strict as assert } from "node:assert";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { typescriptSchemaRenderer } from "./lib/engine-typescript-schema";

import { loadDerivedPropertyMetadataRows } from "./property-metadata-registry";
import { engineV2ContractIdlGeneratedFiles } from "./engine-v2-contract-idl-files";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const checkOnly = process.argv.includes("--check");
const writeMode = process.argv.includes("--write") || !checkOnly;
const workDir = fs.mkdtempSync(path.join(os.tmpdir(), "omena-engine-v2-idl-generate-"));
const schemaDir = path.join(workDir, "schema");
let formatCounter = 0;
const packageJson = JSON.parse(fs.readFileSync(path.join(repoRoot, "package.json"), "utf8")) as {
  dependencies?: Record<string, string>;
  devDependencies?: Record<string, string>;
};
const webrefCssVersion =
  packageJson.devDependencies?.["@webref/css"] ??
  packageJson.dependencies?.["@webref/css"] ??
  "unknown";

const propertyMetadataRows = loadDerivedPropertyMetadataRows(repoRoot);

const generatedFiles = engineV2ContractIdlGeneratedFiles;

compileTypespecContract("contracts/engine-v2");
compileTypespecContract("contracts/parse-tree");
compileTypespecContract("contracts/external-corpus-envelope");
compileTypespecContract("contracts/property-metadata");
compileTypespecContract("contracts/engine-napi");
compileTypespecContract("contracts/engine-sdk-workflow");

const renderSchema = typescriptSchemaRenderer(schemaDir);
void main().catch((error: unknown) => {
  console.error(error);
  process.exitCode = 1;
});

async function main(): Promise<void> {
  const outputs = new Map<string, string>([
    [
      "packages/css-build-adapter/bundler-host-contract.generated.d.ts",
      await renderBundlerHostTypescript(),
    ],
    [
      "rust/crates/omena-engine-input-producers/src/engine_contract_v2_idl_generated.rs",
      formatRust(renderRustContractModule()),
    ],
    [
      "rust/crates/omena-parser/src/parse_tree_contract_idl_generated.rs",
      formatRust(renderRustParseTreeContractModule()),
    ],
    [
      "rust/crates/omena-diff-test/src/external_corpus_envelope_idl_generated.rs",
      formatRust(renderRustExternalCorpusEnvelopeModule()),
    ],
    [
      "rust/crates/omena-cascade/src/property_metadata_idl_generated.rs",
      formatRust(renderRustPropertyMetadataModule()),
    ],
    [
      "rust/crates/omena-napi/src/engine_napi_contract_idl_generated.rs",
      formatRust(renderRustEngineNapiBoundaryModule()),
    ],
    [
      "rust/crates/omena-query/src/sdk_workflow_contract_idl_generated.rs",
      formatRust(renderRustSdkWorkflowContractModule()),
    ],
  ]);

  assert.deepEqual([...outputs.keys()], [...generatedFiles]);

  const staleFiles: string[] = [];
  for (const [relativePath, source] of outputs) {
    const absolutePath = path.join(repoRoot, relativePath);
    if (checkOnly) {
      const actual = fs.existsSync(absolutePath) ? fs.readFileSync(absolutePath, "utf8") : "";
      if (actual !== source) {
        staleFiles.push(relativePath);
      }
    } else if (
      writeMode &&
      (!fs.existsSync(absolutePath) || fs.readFileSync(absolutePath, "utf8") !== source)
    ) {
      fs.mkdirSync(path.dirname(absolutePath), { recursive: true });
      fs.writeFileSync(absolutePath, source, "utf8");
    }
  }

  if (staleFiles.length > 0) {
    assert.fail(
      `Engine V2 IDL generated files are stale:\n${staleFiles.map((file) => `- ${file}`).join("\n")}`,
    );
  }

  process.stdout.write(
    `${JSON.stringify(
      {
        schemaVersion: "0",
        product: "engine-v2.contract-idl-generator",
        mode: checkOnly ? "check" : "write",
        source: [
          "contracts/engine-v2/main.tsp",
          "contracts/parse-tree/main.tsp",
          "contracts/external-corpus-envelope/main.tsp",
          "contracts/property-metadata/main.tsp",
          "contracts/engine-napi/main.tsp",
          "contracts/engine-sdk-workflow/main.tsp",
        ],
        generatedFiles,
      },
      null,
      2,
    )}\n`,
  );
}

function run(command: string, args: readonly string[]): void {
  execFileSync(command, [...args], { cwd: repoRoot, stdio: "inherit" });
}

function compileTypespecContract(contractDir: string): void {
  run("pnpm", [
    "exec",
    "tsp",
    "compile",
    contractDir,
    "--emit",
    "@typespec/json-schema",
    "--option",
    `@typespec/json-schema.emitter-output-dir=${schemaDir}`,
    "--option",
    "@typespec/json-schema.file-type=json",
    "--option",
    "@typespec/json-schema.emitAllModels=true",
    "--option",
    "@typespec/json-schema.polymorphic-models-strategy=oneOf",
    "--option",
    "@typespec/json-schema.seal-object-schemas=true",
  ]);
}

async function renderGeneratedTypescript(
  schemaFile: string,
  sourceContract = "contracts/engine-v2/main.tsp",
): Promise<string> {
  const generated = await renderSchema(schemaFile);
  const body = generated
    .replace(/^\/\* eslint-disable \*\/\n\/\*\*[\s\S]*?\*\/\n\n/u, "")
    .replace(/\bany\[\]/gu, "unknown[]")
    .replace(/\bany\b/gu, "unknown");
  return formatTypescript(
    withGeneratedHeader(applyReadonlyTypescriptSurface(body), sourceContract),
  );
}

async function renderBundlerHostTypescript(): Promise<string> {
  const source = await renderGeneratedTypescript(
    "OmenaBundlerHostBindingContractV0.json",
    "contracts/engine-sdk-workflow/main.tsp",
  );
  const renamed = source
    .replaceAll("RecordStringJson", "OmenaBundlerHostStringRecordV0")
    .replace(/export interface RecordUnknownJson \{\s*\[k: string\]: unknown;\s*\}/u, "")
    .replace("readonly summary?: RecordUnknownJson;", "summary?: { [k: string]: unknown };")
    .replace(/\b([A-Za-z][A-Za-z0-9]*)Json\b/gu, "$1")
    .replace(
      /export interface OmenaBundlerHostStringRecordV0 \{\s*\[k: string\]: string;\s*\}/u,
      "export type OmenaBundlerHostStringRecordV0 = Readonly<Record<string, string>>;",
    );
  assert.ok(
    renamed.includes("summary?: { [k: string]: unknown };") && !renamed.includes("RecordUnknown"),
  );
  assert.ok(renamed !== source, "bundler-host package contract must expose generated public names");
  assert.ok(
    !/\b[A-Za-z][A-Za-z0-9]*Json\b/u.test(renamed),
    "bundler-host package contract must not retain schema transport suffixes",
  );
  assert.ok(
    renamed.includes(
      "export type OmenaBundlerHostStringRecordV0 = Readonly<Record<string, string>>;",
    ),
  );
  // The adapter re-exports every generated name. json2ts 17 now interns
  // annotated references, so retain the two former declaration names.
  return formatTypescript(`${renamed}
// Compatibility names for consumers of the original V0 declarations.
export interface OmenaBundlerHostDiagnosticSourceAnchorV0Json1 extends OmenaBundlerHostDiagnosticSourceAnchorV0 {}
export interface OmenaWorkspaceSnapshotBindingV0Json1 extends OmenaWorkspaceSnapshotBindingV0 {}
`);
}

function withGeneratedHeader(
  body: string,
  sourceContract = "contracts/engine-v2/main.tsp",
): string {
  return `/* eslint-disable */
// @generated by scripts/generate-engine-v2-contract-idl.ts from ${sourceContract}.
// Do not edit this file by hand.

${body.trimEnd()}
`;
}

function applyReadonlyTypescriptSurface(source: string): string {
  return source
    .split("\n")
    .map((line) => {
      const property = /^(\s{2})([A-Za-z_$][\w$]*\??): (.+);$/u.exec(line);
      if (!property) {
        return line;
      }
      const [, indent, name, type] = property;
      return `${indent}readonly ${name}: ${readonlyArrayType(type)};`;
    })
    .join("\n");
}

function readonlyArrayType(type: string): string {
  return type.replace(/\b([A-Za-z_$][\w$]*)\[\]/gu, "readonly $1[]");
}

function formatTypescript(source: string): string {
  formatCounter += 1;
  return execFileSync(
    "pnpm",
    ["exec", "oxfmt", "--stdin-filepath", `generated-${formatCounter}.ts`],
    {
      cwd: repoRoot,
      encoding: "utf8",
      input: source,
      maxBuffer: 64 * 1024 * 1024,
    },
  );
}

function formatRust(source: string): string {
  formatCounter += 1;
  const tempFile = path.join(workDir, `generated-${formatCounter}.rs`);
  fs.writeFileSync(tempFile, source, "utf8");
  run("rustfmt", ["--edition", "2024", tempFile]);
  return fs.readFileSync(tempFile, "utf8");
}

function rustString(value: string): string {
  return JSON.stringify(value);
}

function rustBool(value: boolean): string {
  return value ? "true" : "false";
}

function rustOptionBool(value: boolean | null): string {
  return value === null ? "None" : `Some(${rustBool(value)})`;
}

function rustOptionString(value: string | null): string {
  return value === null ? "None" : `Some(${rustString(value)})`;
}

function rustStringSlice(values: readonly string[]): string {
  return `&[${values.map(rustString).join(", ")}]`;
}

interface EngineDocumentSchema {
  readonly $ref?: string;
  readonly type?: string | readonly string[];
  readonly properties?: Readonly<Record<string, EngineDocumentSchema>>;
  readonly required?: readonly string[];
  readonly items?: EngineDocumentSchema;
  readonly allOf?: readonly EngineDocumentSchema[];
  readonly anyOf?: readonly EngineDocumentSchema[];
}

function referenceName(reference: string): string {
  assert.match(reference, /^[A-Za-z][A-Za-z0-9]*\.json$/u);
  return reference.slice(0, -5);
}

// Read the emitted IDL graph rather than maintaining a second document schema
// in a Rust template. Unsupported schema constructs fail generation explicitly.
function renderRustEngineDocumentInputs(): string {
  const definitions = new Map<string, EngineDocumentSchema>();
  const read = (name: string): EngineDocumentSchema => {
    if (!definitions.has(name)) {
      assert.match(name, /^[A-Za-z][A-Za-z0-9]*$/u);
      definitions.set(
        name,
        JSON.parse(fs.readFileSync(path.join(schemaDir, `${name}.json`), "utf8")),
      );
    }
    return definitions.get(name)!;
  };
  const rustType = (schema: EngineDocumentSchema): string => {
    if (schema.$ref) {
      const name = referenceName(schema.$ref);
      read(name);
      return `${name}Json`;
    }
    // TypeSpec 1.19 emits compact JSON Schema type arrays for primitive
    // unions. Keep the same required-nullable contract for either spelling.
    const arms =
      schema.anyOf ??
      (Array.isArray(schema.type)
        ? schema.type.map((type: string) => ({ ...schema, type }))
        : undefined);
    if (arms) {
      const nonNull = arms.filter((entry) => entry.type !== "null");
      assert.equal(arms.length, 2, "only explicit nullable document unions are supported");
      assert.equal(nonNull.length, 1, "document unions must have exactly one null arm");
      return `Option<${rustType(nonNull[0])}>`;
    }
    switch (schema.type) {
      case "string":
        return "String";
      case "integer":
        return "usize";
      case "boolean":
        return "bool";
      case "array":
        assert.ok(schema.items, "document arrays require typed items");
        return `Vec<${rustType(schema.items)}>`;
      default:
        throw new Error(`unsupported EngineInput document schema: ${JSON.stringify(schema)}`);
    }
  };
  const objectFields = (
    schema: EngineDocumentSchema,
  ): {
    properties: Record<string, EngineDocumentSchema>;
    required: Set<string>;
  } => {
    assert.equal(schema.type, "object");
    const properties: Record<string, EngineDocumentSchema> = {};
    const required = new Set<string>();
    for (const parent of schema.allOf ?? []) {
      assert.ok(parent.$ref, "document inheritance must reference a named IDL model");
      const inherited = objectFields(read(referenceName(parent.$ref)));
      Object.assign(properties, inherited.properties);
      for (const name of inherited.required) required.add(name);
    }
    Object.assign(properties, schema.properties);
    for (const name of schema.required ?? []) required.add(name);
    return { properties, required };
  };
  read("SourceAnalysisInputV2");
  read("StyleAnalysisInputV2");
  const rendered = new Map<string, string>();
  // Referenced models are added while their parent fields are rendered.
  for (const [name, schema] of definitions) {
    if (schema.type !== "object") {
      rendered.set(name, `pub type ${name}Json = ${rustType(schema)};`);
      continue;
    }
    const { properties, required } = objectFields(schema);
    const fields = Object.entries(properties).map(([field, shape]) => {
      assert.match(field, /^[A-Za-z][A-Za-z0-9]*$/u);
      const fieldName = field.replace(/([a-z0-9])([A-Z])/gu, "$1_$2").toLowerCase();
      const fieldType = rustType(shape);
      const optional = !required.has(field);
      const attributes = optional
        ? '    #[serde(skip_serializing_if = "Option::is_none")]\n'
        : fieldType.startsWith("Option<")
          ? '    #[serde(deserialize_with = "deserialize_required_nullable")]\n'
          : "";
      return `${attributes}    pub ${fieldName}: ${optional ? `Option<${fieldType}>` : fieldType},`;
    });
    rendered.set(
      name,
      `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]\n#[serde(rename_all = "camelCase")]\npub struct ${name}Json {\n${fields.join("\n")}\n}`,
    );
  }
  return [...rendered]
    .toSorted(([a], [b]) => a.localeCompare(b))
    .map(([, body]) => body)
    .join("\n\n");
}

function renderRustContractModule(): string {
  return String.raw`// @generated by scripts/generate-engine-v2-contract-idl.ts from contracts/engine-v2/main.tsp.
// Do not edit this file by hand.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineWorkspaceV1Json {
    pub root: String,
    pub classname_transform: ClassnameTransformModeJson,
    pub settings_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClassnameTransformModeJson {
    #[serde(rename = "asIs")]
    AsIs,
    #[serde(rename = "camelCase")]
    CamelCase,
    #[serde(rename = "camelCaseOnly")]
    CamelCaseOnly,
    #[serde(rename = "dashes")]
    Dashes,
    #[serde(rename = "dashesOnly")]
    DashesOnly,
}

fn deserialize_required_nullable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

${renderRustEngineDocumentInputs()}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StringTypeFactKindV2Json {
    #[serde(rename = "unknown")]
    Unknown,
    #[serde(rename = "exact")]
    Exact,
    #[serde(rename = "finiteSet")]
    FiniteSet,
    #[serde(rename = "constrained")]
    Constrained,
    #[serde(rename = "top")]
    Top,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StringConstraintKindV2Json {
    #[serde(rename = "prefix")]
    Prefix,
    #[serde(rename = "suffix")]
    Suffix,
    #[serde(rename = "prefixSuffix")]
    PrefixSuffix,
    #[serde(rename = "charInclusion")]
    CharInclusion,
    #[serde(rename = "composite")]
    Composite,
}

/// A JavaScript-compatible string length measured in UTF-16 code units.
pub type Utf16CodeUnitLengthV2Json = usize;

/// The historical signed carrier used by generated engine-output payloads,
/// still measured in UTF-16 code units.
pub type Utf16CodeUnitLengthOutputV2Json = i32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StringTypeFactsV2Json {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constraint_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_len: Option<Utf16CodeUnitLengthV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_len: Option<Utf16CodeUnitLengthV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub may_include_other_chars: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeFactControlFlowBlockV2Json {
    pub id: String,
    pub kind: String,
    pub transfer_kind: String,
    pub successor_block_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_ordinal: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expression_kind: Option<String>,
    pub boundary_effect: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<StringTypeFactsV2Json>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeFactControlFlowGraphV2Json {
    pub entry_block_id: String,
    pub blocks: Vec<TypeFactControlFlowBlockV2Json>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeFactEntryV2Json {
    pub file_path: String,
    pub expression_id: String,
    pub facts: StringTypeFactsV2Json,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_flow_graph: Option<TypeFactControlFlowGraphV2Json>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInputV2Json {
    pub version: String,
    pub workspace: EngineWorkspaceV1Json,
    pub sources: Vec<SourceAnalysisInputV2Json>,
    pub styles: Vec<StyleAnalysisInputV2Json>,
    pub type_facts: Vec<TypeFactEntryV2Json>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValueDomainKindV2Json {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "exact")]
    Exact,
    #[serde(rename = "finiteSet")]
    FiniteSet,
    #[serde(rename = "constrained")]
    Constrained,
    #[serde(rename = "top")]
    Top,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CertaintyShapeKindV2Json {
    #[serde(rename = "exact")]
    Exact,
    #[serde(rename = "boundedFinite")]
    BoundedFinite,
    #[serde(rename = "constrained")]
    Constrained,
    #[serde(rename = "unknown")]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueDomainDerivationStepV2Json {
    pub operation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refinement_kind: Option<String>,
    pub result_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_provenance: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueDomainDerivationV2Json {
    pub schema_version: String,
    pub product: String,
    pub input_fact_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_constraint_kind: Option<String>,
    pub input_value_count: i32,
    pub reduced_kind: String,
    pub steps: Vec<ValueDomainDerivationStepV2Json>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueDomainProvenanceNodeV2Json {
    pub operation: String,
    pub result_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_provenance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub reason: String,
    pub children: Vec<ValueDomainProvenanceNodeV2Json>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueDomainProvenanceTreeV2Json {
    pub schema_version: String,
    pub product: String,
    pub value_kind: String,
    pub value: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_provenance: Option<String>,
    pub root: ValueDomainProvenanceNodeV2Json,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpressionSemanticsPayloadV2Json {
    pub expression_id: String,
    pub expression_kind: String,
    pub style_file_path: Option<String>,
    pub selector_names: Vec<String>,
    pub candidate_names: Vec<String>,
    pub finite_values: Option<Vec<String>>,
    pub value_domain_kind: ValueDomainKindV2Json,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_constraint_kind: Option<StringConstraintKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthOutputV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthOutputV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_domain_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_domain_derivation: Option<ValueDomainDerivationV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_domain_provenance_tree: Option<ValueDomainProvenanceTreeV2Json>,
    pub selector_certainty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_certainty_shape_kind: Option<CertaintyShapeKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_constraint_kind: Option<StringConstraintKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_certainty_shape_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_certainty_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_shape_kind: Option<CertaintyShapeKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_constraint_kind: Option<StringConstraintKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_shape_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceExpressionResolutionPayloadV2Json {
    pub expression_id: String,
    pub style_file_path: Option<String>,
    pub selector_names: Vec<String>,
    pub finite_values: Option<Vec<String>>,
    pub selector_certainty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_certainty_shape_kind: Option<CertaintyShapeKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_constraint_kind: Option<StringConstraintKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_certainty_shape_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector_certainty_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_shape_kind: Option<CertaintyShapeKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_constraint_kind: Option<StringConstraintKindV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_min_len: Option<Utf16CodeUnitLengthOutputV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_max_len: Option<Utf16CodeUnitLengthOutputV2Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_must: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_char_may: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_may_include_other_chars: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_shape_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_certainty_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorUsagePayloadV2Json {
    pub canonical_name: String,
    pub total_references: i32,
    pub direct_reference_count: i32,
    pub editable_direct_reference_count: i32,
    pub exact_reference_count: i32,
    pub inferred_or_better_reference_count: i32,
    pub has_expanded_references: bool,
    pub has_style_dependency_references: bool,
    pub has_any_references: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[allow(clippy::large_enum_variant)]
pub enum QueryResultV2Json {
    #[serde(rename = "expression-semantics")]
    ExpressionSemantics {
        file_path: String,
        query_id: String,
        payload: ExpressionSemanticsPayloadV2Json,
    },
    #[serde(rename = "source-expression-resolution")]
    SourceExpressionResolution {
        file_path: String,
        query_id: String,
        payload: SourceExpressionResolutionPayloadV2Json,
    },
    #[serde(rename = "selector-usage")]
    SelectorUsage {
        file_path: String,
        query_id: String,
        payload: SelectorUsagePayloadV2Json,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPositionJsonV2Json {
    pub line: i32,
    pub character: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRangeJsonV2Json {
    pub start: TextPositionJsonV2Json,
    pub end: TextPositionJsonV2Json,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedTextEditJsonV2Json {
    pub uri: String,
    pub range: TextRangeJsonV2Json,
    pub new_text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRewritePlanJsonV2Json {
    pub target: serde_json::Value,
    pub edits: Vec<PlannedTextEditJsonV2Json>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckerReportJsonV1Json {
    pub version: String,
    pub findings: Vec<serde_json::Value>,
    pub summary: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineOutputV2Json {
    pub version: String,
    pub query_results: Vec<QueryResultV2Json>,
    pub rewrite_plans: Vec<TextRewritePlanJsonV2Json>,
    pub checker_report: CheckerReportJsonV1Json,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CodeActionPlanKindJson {
    #[serde(rename = "quickfix")]
    Quickfix,
    #[serde(rename = "refactor.extract")]
    RefactorExtract,
    #[serde(rename = "refactor.inline")]
    RefactorInline,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryWorkspaceTextEditV0Json {
    pub uri: String,
    pub range: serde_json::Value,
    pub new_text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCodeActionV0Json {
    pub title: String,
    pub kind: CodeActionPlanKindJson,
    pub edits: Vec<OmenaQueryWorkspaceTextEditV0Json>,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCodeActionPlanV0Json {
    pub schema_version: String,
    pub product: String,
    pub file_uri: String,
    pub file_kind: String,
    pub action_count: i32,
    pub actions: Vec<OmenaQueryCodeActionV0Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready_surfaces: Option<Vec<String>>,
}
`
    .trimEnd()
    .concat("\n");
}

function renderRustParseTreeContractModule(): string {
  return String.raw`// @generated by scripts/generate-engine-v2-contract-idl.ts from contracts/parse-tree/main.tsp.
// Do not edit this file by hand.

//! Rust projection of the parse-tree contract IDL used by parser boundaries.

#![allow(dead_code)]

use crate::{ParserByteSpanV0, ParserRangeV0};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
/// Recursive parse-tree node projected from the parse-tree contract IDL.
pub struct ParseTreeNodeV0 {
    pub kind: String,
    pub byte_span: ParserByteSpanV0,
    pub range: ParserRangeV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bogus: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub children: Vec<ParseTreeNodeV0>,
}
`
    .trimEnd()
    .concat("\n");
}

function renderRustExternalCorpusEnvelopeModule(): string {
  return String.raw`//! Generated external-corpus envelope contract types (sass-spec differential lanes).
// @generated by scripts/generate-engine-v2-contract-idl.ts from contracts/external-corpus-envelope/main.tsp.
// Do not edit this file by hand.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternalCorpusStageV1Json {
    #[serde(rename = "stage1-advisory")]
    Stage1Advisory,
    #[serde(rename = "stage2-blocking")]
    Stage2Blocking,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternalCorpusDialectV1Json {
    #[serde(rename = "css")]
    Css,
    #[serde(rename = "scss")]
    Scss,
    #[serde(rename = "sass")]
    Sass,
    #[serde(rename = "less")]
    Less,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternalCorpusExpectationKindV1Json {
    #[serde(rename = "static-must-match")]
    StaticMustMatch,
    #[serde(rename = "expected-sound-bail")]
    ExpectedSoundBail,
    #[serde(rename = "parser-recovery")]
    ParserRecovery,
    #[serde(rename = "out-of-scope")]
    OutOfScope,
    #[serde(rename = "finding-census")]
    FindingCensus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ExternalCorpusSourceV1Json {
    #[serde(rename = "pinned-repository")]
    PinnedRepository {
        repository: String,
        pin: String,
        #[serde(rename = "sparsePaths")]
        sparse_paths: Vec<String>,
        #[serde(rename = "helperClasses")]
        helper_classes: Vec<String>,
        #[serde(rename = "layoutDependentHelpersExcluded")]
        layout_dependent_helpers_excluded: Vec<String>,
    },
    #[serde(rename = "local-workspace")]
    LocalWorkspace {
        #[serde(rename = "workspacePath")]
        workspace_path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusKnownFailurePolicyRefV1Json {
    pub path: String,
    pub schema_version: String,
    pub stage2_blocking: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusGenerationProvenanceV1Json {
    pub tool: String,
    pub selection_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oracle_pin_refs: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusSparsePathFixtureCountV1Json {
    pub sparse_path: String,
    pub fixture_count: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusChunkV1Json {
    pub chunk_id: String,
    pub path: String,
    pub stage: ExternalCorpusStageV1Json,
    pub sha256: String,
    pub fixture_count: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sparse_path_fixture_counts: Vec<ExternalCorpusSparsePathFixtureCountV1Json>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusProvenanceV1Json {
    pub generation_tool: String,
    pub selection_path: String,
    pub oracle_pin_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusGreenRunV1Json {
    pub date: String,
    pub commit: String,
    pub fixture_count: i32,
    pub chunk_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome_olw: Option<i32>,
    pub critical_regression_count: i32,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusEnvelopeV1Json {
    pub schema_version: String,
    pub product: String,
    pub stage: ExternalCorpusStageV1Json,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialect: Option<ExternalCorpusDialectV1Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expectation_kind: Option<ExternalCorpusExpectationKindV1Json>,
    pub source: ExternalCorpusSourceV1Json,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_failure_policy: Option<ExternalCorpusKnownFailurePolicyRefV1Json>,
    pub generation: ExternalCorpusGenerationProvenanceV1Json,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<ExternalCorpusProvenanceV1Json>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sparse_path_fixture_counts: Vec<ExternalCorpusSparsePathFixtureCountV1Json>,
    pub chunks: Vec<ExternalCorpusChunkV1Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub green_runs: Option<Vec<ExternalCorpusGreenRunV1Json>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusDifferentialManifestV1Json {
    pub schema_version: String,
    pub product: String,
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_verified: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compilers: Option<serde_json::Value>,
    pub fixtures: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalCorpusDisagreementLedgerV1Json {
    pub schema_version: String,
    pub product: String,
    pub allowlist_count: i32,
    pub entries: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalCorpusSeedPolicyV1Toml {
    #[serde(rename = "schema_version")]
    pub schema_version: String,
    #[serde(rename = "corpus_manifest")]
    pub corpus_manifest: String,
    pub stage: String,
    #[serde(rename = "stage2_blocking")]
    pub stage2_blocking: bool,
    #[serde(rename = "source_pin")]
    pub source_pin: String,
    #[serde(rename = "review_interval_days")]
    pub review_interval_days: i32,
    #[serde(rename = "required_min_fixture_count_for_stage2")]
    pub required_min_fixture_count_for_stage2: i32,
    #[serde(rename = "required_consecutive_green_runs")]
    pub required_consecutive_green_runs: i32,
    #[serde(rename = "consecutive_green_runs")]
    pub consecutive_green_runs: i32,
    #[serde(default)]
    pub green_run: Vec<ExternalCorpusSeedPolicyGreenRunV1Toml>,
    #[serde(default)]
    pub subtest: Vec<ExternalCorpusSeedPolicySubtestV1Toml>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalCorpusSeedPolicyGreenRunV1Toml {
    pub date: String,
    pub commit: String,
    #[serde(rename = "fixture_count")]
    pub fixture_count: i32,
    #[serde(rename = "chunk_sha256")]
    pub chunk_sha256: String,
    #[serde(rename = "outcome_olw")]
    pub outcome_olw: i32,
    #[serde(rename = "critical_regression_count")]
    pub critical_regression_count: i32,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalCorpusSeedPolicySubtestV1Toml {
    pub fixture: String,
    pub name: String,
    pub status: String,
    pub reason: String,
    pub issue: String,
    pub since: String,
    #[serde(rename = "review_after")]
    pub review_after: String,
}
`
    .trimEnd()
    .concat("\n");
}

function renderRustPropertyMetadataModule(): string {
  const rows = propertyMetadataRows
    .map(
      (row) => `    CssPropertyMetadataRecordStaticV1 {
        property_id: ${rustString(row.propertyId)},
        canonical_name: ${rustString(row.canonicalName)},
        href: ${rustString(row.href)},
        syntax: ${rustOptionString(row.syntax)},
        upstream_inherited: ${rustOptionString(row.upstreamInherited)},
        upstream_initial: ${rustOptionString(row.upstreamInitial)},
        inherited: ${rustOptionBool(row.inherited)},
        initial_value: ${rustOptionString(row.initialValue)},
        applies_to: ${rustOptionString(row.appliesTo)},
        percentages: ${rustOptionString(row.percentages)},
        computed_value: ${rustOptionString(row.computedValue)},
        animation_type: ${rustOptionString(row.animationType)},
        longhands: ${rustStringSlice(row.longhands)},
        legacy_alias_of: ${rustOptionString(row.legacyAliasOf)},
        boundary_classification: ${rustString(row.boundaryClassification)},
        boundary_reason: ${rustString(row.boundaryReason)},
        override_reason: ${rustOptionString(row.overrideReason)},
    },`,
    )
    .join("\n");

  return String.raw`//! Generated CSS property-metadata contract types.
// @generated by scripts/generate-engine-v2-contract-idl.ts from contracts/property-metadata/main.tsp.
// Do not edit this file by hand.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CssPropertyMetadataV1Json {
    pub schema_version: String,
    pub product: String,
    pub source: CssPropertyMetadataSourceV1Json,
    pub custom_property_policy: CssCustomPropertyPolicyV1Json,
    pub properties: Vec<CssPropertyMetadataRecordV1Json>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CssPropertyMetadataSourceV1Json {
    pub package: String,
    pub version: String,
    pub source_path: String,
    pub tool: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CssCustomPropertyPolicyV1Json {
    pub inherited: bool,
    pub initial_value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CssPropertyMetadataRecordV1Json {
    pub property_id: String,
    pub canonical_name: String,
    pub href: String,
    pub syntax: Option<String>,
    pub upstream_inherited: Option<String>,
    pub upstream_initial: Option<String>,
    pub inherited: Option<bool>,
    pub initial_value: Option<String>,
    pub applies_to: Option<String>,
    pub percentages: Option<String>,
    pub computed_value: Option<String>,
    pub animation_type: Option<String>,
    pub longhands: Vec<String>,
    pub legacy_alias_of: Option<String>,
    pub boundary_classification: String,
    pub boundary_reason: String,
    pub override_reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CssPropertyMetadataStaticV1 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub source: CssPropertyMetadataSourceStaticV1,
    pub custom_property_policy: CssCustomPropertyPolicyStaticV1,
    pub properties: &'static [CssPropertyMetadataRecordStaticV1],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CssPropertyMetadataSourceStaticV1 {
    pub package: &'static str,
    pub version: &'static str,
    pub source_path: &'static str,
    pub tool: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CssCustomPropertyPolicyStaticV1 {
    pub inherited: bool,
    pub initial_value: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CssPropertyMetadataRecordStaticV1 {
    pub property_id: &'static str,
    pub canonical_name: &'static str,
    pub href: &'static str,
    pub syntax: Option<&'static str>,
    pub upstream_inherited: Option<&'static str>,
    pub upstream_initial: Option<&'static str>,
    pub inherited: Option<bool>,
    pub initial_value: Option<&'static str>,
    pub applies_to: Option<&'static str>,
    pub percentages: Option<&'static str>,
    pub computed_value: Option<&'static str>,
    pub animation_type: Option<&'static str>,
    pub longhands: &'static [&'static str],
    pub legacy_alias_of: Option<&'static str>,
    pub boundary_classification: &'static str,
    pub boundary_reason: &'static str,
    pub override_reason: Option<&'static str>,
}

/// Generated property metadata derived from the pinned Webref registry.
pub const CSS_PROPERTY_METADATA_V1: CssPropertyMetadataStaticV1 = CssPropertyMetadataStaticV1 {
    schema_version: "1",
    product: "omena-cascade.property-metadata",
    source: CssPropertyMetadataSourceStaticV1 {
        package: "@webref/css",
        version: ${rustString(webrefCssVersion)},
        source_path: "rust/crates/omena-spec-audit/data/webref-grammar.json",
        tool: "scripts/generate-engine-v2-contract-idl.ts",
    },
    custom_property_policy: CssCustomPropertyPolicyStaticV1 {
        inherited: true,
        initial_value: "guaranteed-invalid",
    },
    properties: CSS_PROPERTY_METADATA_RECORDS_V1,
};

/// Generated per-property records backing [CSS_PROPERTY_METADATA_V1].
pub const CSS_PROPERTY_METADATA_RECORDS_V1: &[CssPropertyMetadataRecordStaticV1] = &[
${rows}
];
`
    .trimEnd()
    .concat("\n");
}
function renderRustEngineNapiBoundaryModule(): string {
  return String.raw`// @generated by scripts/generate-engine-v2-contract-idl.ts from contracts/engine-napi/main.tsp.
// Do not edit this file by hand.

#![allow(dead_code)]

use napi_derive::napi;
use serde::{Deserialize, Serialize};

#[napi(object, object_to_js = false)]
pub struct EngineNapiSourceDocumentInputV0 {
    pub source_path: String,
    pub source_source: String,
    pub has_unresolved_style_import: Option<bool>,
}

#[napi(object, object_to_js = false)]
pub struct EngineNapiLocalStyleWorkspaceV0 {
    pub workspace_root: String,
    pub target_path: String,
    pub sources: Vec<crate::OmenaNapiBuildSnapshotStyleSourceInputV0>,
    pub source_documents: Vec<EngineNapiSourceDocumentInputV0>,
}

#[napi(object, object_from_js = false)]
pub struct EngineNapiPositionV0 {
    pub line: i32,
    pub character: i32,
}

#[napi(object, object_from_js = false)]
pub struct EngineNapiRangeV0 {
    pub start: EngineNapiPositionV0,
    pub end: EngineNapiPositionV0,
}

#[napi(object, object_from_js = false)]
pub struct EngineNapiStyleFindingV0 {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub range: EngineNapiRangeV0,
}

#[napi(object, object_from_js = false)]
pub struct EngineNapiLocalStyleReportV0 {
    pub target_path: String,
    pub diagnostics: Vec<EngineNapiStyleFindingV0>,
}

pub type EngineNapiQueryTransformExecutionContextV0Json =
    omena_query::OmenaQueryTransformExecutionContextV0;
pub type EngineNapiTargetTransformOptionsV0Json =
    omena_query::OmenaQueryTargetTransformOptionsV0;
pub type EngineNapiStyleSourceInputV0Json = omena_query::OmenaQueryStyleSourceInputV0;
pub type EngineNapiStylePackageManifestV0Json =
    omena_query::OmenaQueryStylePackageManifestV0;
pub type EngineNapiSourceDocumentInputV0Json = omena_query::OmenaQuerySourceDocumentInputV0;
pub type EngineNapiSourceMissingSelectorDiagnosticCandidateV0Json =
    omena_query::OmenaQuerySourceMissingSelectorDiagnosticCandidateV0;
pub type EngineNapiQueryConsumerBuildSummaryV0Json =
    omena_query::OmenaQueryConsumerBuildSummaryV0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineNapiBoundaryErrorKindV0Json {
    #[serde(rename = "parse-error")]
    ParseError,
    #[serde(rename = "serialize-error")]
    SerializeError,
    #[serde(rename = "unsupported-mode")]
    UnsupportedMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineNapiBoundaryErrorV0Json {
    pub kind: EngineNapiBoundaryErrorKindV0Json,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function_name: Option<String>,
}

fn boundary_error(
    kind: EngineNapiBoundaryErrorKindV0Json,
    message: String,
    function_name: &'static str,
) -> napi::Error {
    let fallback = format!("{kind:?}: {message}");
    let body = EngineNapiBoundaryErrorV0Json {
        kind,
        message,
        function_name: Some(function_name.to_string()),
    };
    napi::Error::from_reason(serde_json::to_string(&body).unwrap_or(fallback))
}

fn parse_boundary_value<T: serde::de::DeserializeOwned>(
    value: serde_json::Value,
    function_name: &'static str,
) -> napi::Result<T> {
    serde_json::from_value(value).map_err(|error| {
        boundary_error(
            EngineNapiBoundaryErrorKindV0Json::ParseError,
            error.to_string(),
            function_name,
        )
    })
}

fn serialize_boundary_value<T: Serialize>(
    value: &T,
    function_name: &'static str,
) -> napi::Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|error| {
        boundary_error(
            EngineNapiBoundaryErrorKindV0Json::SerializeError,
            error.to_string(),
            function_name,
        )
    })
}

fn parse_boundary_json<T: serde::de::DeserializeOwned>(
    value: serde_json::Value,
    function_name: &'static str,
) -> napi::Result<T> {
    parse_boundary_value(value, function_name)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[napi(object)]
#[serde(default, rename_all = "camelCase")]
pub struct EngineNapiTransformExecutionContextV0Json {
    #[napi(js_name = "closedStyleWorld")]
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub closed_style_world: Option<bool>,
    #[napi(js_name = "dropDarkModeMediaQueries")]
    pub drop_dark_mode_media_queries: Option<bool>,
    #[napi(js_name = "supportsTargetCapability")]
    pub supports_target_capability: Option<serde_json::Value>,
    #[napi(js_name = "vendorPrefixPolicy")]
    pub vendor_prefix_policy: Option<serde_json::Value>,
    #[napi(js_name = "reachableClassNames")]
    pub reachable_class_names: Option<Vec<String>>,
    #[napi(js_name = "reachableKeyframeNames")]
    pub reachable_keyframe_names: Option<Vec<String>>,
    #[napi(js_name = "reachableValueNames")]
    pub reachable_value_names: Option<Vec<String>>,
    #[napi(js_name = "reachableCustomPropertyNames")]
    pub reachable_custom_property_names: Option<Vec<String>>,
    #[napi(js_name = "scssModuleEvaluation")]
    pub scss_module_evaluation: Option<serde_json::Value>,
    #[napi(js_name = "lessModuleEvaluation")]
    pub less_module_evaluation: Option<serde_json::Value>,
    #[napi(js_name = "importInlines")]
    pub import_inlines: Option<Vec<serde_json::Value>>,
    #[napi(js_name = "bundleWorkspaceRoot")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_workspace_root: Option<String>,
    #[napi(js_name = "emitModuleCss")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emit_module_css: Option<bool>,
    #[napi(js_name = "preprocessedCssPaths")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preprocessed_css_paths: Option<Vec<String>>,
    #[napi(js_name = "classNameRewrites")]
    pub class_name_rewrites: Option<Vec<serde_json::Value>>,
    #[napi(js_name = "cssModuleComposesResolutions")]
    pub css_module_composes_resolutions: Option<Vec<serde_json::Value>>,
    #[napi(js_name = "cssModuleValueResolutions")]
    pub css_module_value_resolutions: Option<Vec<serde_json::Value>>,
    #[napi(js_name = "designTokenRoutes")]
    pub design_token_routes: Option<Vec<serde_json::Value>>,
    #[napi(js_name = "cascadeEnvironment")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cascade_environment: Option<serde_json::Value>,
}

impl EngineNapiTransformExecutionContextV0Json {
    pub fn from_boundary_value(value: serde_json::Value) -> napi::Result<Self> {
        parse_boundary_value(value, "buildStyleSourceWithContext")
    }

    pub fn try_into_query(
        self,
        function_name: &'static str,
    ) -> napi::Result<EngineNapiQueryTransformExecutionContextV0Json> {
        let value = serialize_boundary_value(&self, function_name)?;
        parse_boundary_json(value, function_name)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[napi(object)]
#[serde(rename_all = "camelCase")]
pub struct EngineNapiConsumerBuildSummaryV0Json {
    #[napi(js_name = "schemaVersion")]
    pub schema_version: String,
    pub product: String,
    #[napi(js_name = "stylePath")]
    pub style_path: String,
    pub dialect: String,
    #[napi(js_name = "requestedPassIds")]
    pub requested_pass_ids: Vec<String>,
    #[napi(js_name = "effectivePassIds")]
    pub effective_pass_ids: Vec<String>,
    #[napi(js_name = "targetQuery")]
    pub target_query: serde_json::Value,
    #[napi(js_name = "unknownPassIds")]
    pub unknown_pass_ids: Vec<String>,
    pub execution: serde_json::Value,
    #[napi(js_name = "semanticRemovalCount")]
    pub semantic_removal_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle: Option<serde_json::Value>,
    #[napi(js_name = "bundleEmissionPath", ts_type = "'linkedOrder' | 'importInlineLegacy'")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle_emission_path: Option<String>,
    #[napi(js_name = "sourceMapV3")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_map_v3: Option<serde_json::Value>,
    #[napi(js_name = "openWorldSnapshot")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_world_snapshot: Option<serde_json::Value>,
    #[napi(js_name = "readySurfaces")]
    pub ready_surfaces: Vec<String>,
}

impl EngineNapiConsumerBuildSummaryV0Json {
    pub fn from_query(
        value: EngineNapiQueryConsumerBuildSummaryV0Json,
        function_name: &'static str,
    ) -> napi::Result<Self> {
        let value = serialize_boundary_value(&value, function_name)?;
        parse_boundary_value(value, function_name)
    }
}

pub type EngineNapiEngineInputV2Json = omena_query::EngineInputWireV2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineNapiSourceStyleImportResolutionV0Json {
    pub declaration_id: String,
    pub style_uri: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineNapiBoundarySurfaceV0Json {
    pub context: EngineNapiTransformExecutionContextV0Json,
    pub target_options: EngineNapiTargetTransformOptionsV0Json,
    pub input: EngineNapiEngineInputV2Json,
    pub sources: Vec<EngineNapiStyleSourceInputV0Json>,
    pub package_manifests: Vec<EngineNapiStylePackageManifestV0Json>,
    pub source_documents: Vec<EngineNapiSourceDocumentInputV0Json>,
    pub candidates: Vec<EngineNapiSourceMissingSelectorDiagnosticCandidateV0Json>,
    pub style_import_resolutions: Vec<EngineNapiSourceStyleImportResolutionV0Json>,
    pub build_summary: serde_json::Value,
    pub boundary_error: EngineNapiBoundaryErrorV0Json,
}
`
    .trimEnd()
    .concat("\n");
}

function renderRustSdkWorkflowContractModule(): string {
  return String.raw`// @generated by scripts/generate-engine-v2-contract-idl.ts from contracts/engine-sdk-workflow/main.tsp.
// Do not edit this file by hand.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaWorkspaceSnapshotSourceV0 {
    pub source_path: String,
    pub source_source: String,
    pub language_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_inputs: Option<crate::OmenaWorkspaceSourceProviderInputsV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaWorkspaceSnapshotTransferV0 {
    pub sources: Vec<OmenaWorkspaceSnapshotSourceV0>,
    pub package_manifests: Vec<crate::OmenaQueryStylePackageManifestV0>,
    pub resolution_inputs: crate::OmenaQueryStyleResolutionInputsV0,
    pub settings: crate::OmenaWorkspaceSnapshotSettingsV0,
    pub source_corpus_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaWorkspaceBoundRequestV1 {
    pub contract_version: String,
    pub snapshot_binding: crate::OmenaWorkspaceSnapshotBindingV0,
    pub request: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaWorkspaceBoundResponseV1 {
    pub contract_version: String,
    pub snapshot_binding: crate::OmenaWorkspaceSnapshotBindingV0,
    pub response: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaWorkspaceBoundHandshakeV1 {
    pub contract_version: String,
    pub snapshot_binding: crate::OmenaWorkspaceSnapshotBindingV0,
    pub snapshot_inputs: OmenaWorkspaceSnapshotTransferV0,
    pub request: OmenaWorkspaceSessionHandshakeRequestV0,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaSdkResponsePartitionV0 {
    Public,
    Debug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaErrorClassV0 {
    Input,
    Workspace,
    Resolution,
    Analysis,
    Transform,
    Unsupported,
    Internal,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaErrorSeverityV0 {
    Error,
    Warning,
    Information,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OmenaErrorRecoverabilityV0 {
    #[serde(rename = "retry")]
    Retry,
    #[serde(rename = "user-action")]
    UserAction,
    #[serde(rename = "not-recoverable")]
    NotRecoverable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaErrorEvidenceReferenceV0 {
    pub query_identity: String,
    pub input_identity: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaErrorContextV0 {
    pub code: String,
    pub severity: OmenaErrorSeverityV0,
    pub recoverability: OmenaErrorRecoverabilityV0,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<OmenaErrorEvidenceReferenceV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaErrorV0 {
    pub class: OmenaErrorClassV0,
    pub message: String,
    pub context: OmenaErrorContextV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkErrorEnvelopeV0 {
    pub error: OmenaErrorV0,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaCliResponseEnvelopeV0 {
    pub schema_version: String,
    pub product: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_content_digest: Option<String>,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkSnapshotRequestV0 {
    pub workspace_root: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkSnapshotResponseV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub partition: OmenaSdkResponsePartitionV0,
    pub workspace_root: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkModuleUsageDecisionV0 {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preserved_pass_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_path: Option<String>,
    pub reason: String,
    pub source_count: u64,
    pub retained_classes: Vec<String>,
    pub removed_classes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding: Option<crate::OmenaWorkspaceSnapshotBindingV0>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkModuleBuildResultV0 {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<OmenaSdkModuleUsageDecisionV0>,
    pub module_interface: OmenaBundlerHostResolveModuleResponseV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaSdkModuleBuildInputV0 {
    pub usage_binding: Option<crate::OmenaWorkspaceSnapshotBindingV0>,
    pub legacy_emission: Option<bool>,
    pub linked: bool,
    pub pass_ids: Vec<String>,
    pub context: Option<crate::OmenaQueryTransformExecutionContextV0>,
    pub target_query: Option<String>,
    pub target_options: Option<crate::OmenaQueryTargetTransformOptionsV0>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaBundlerHostEntryQueryV0 {
    pub entry: OmenaBundlerHostSourceRequestInputV0,
    pub request: OmenaSdkQueryRequestV0,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkQueryRequestV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub query_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkQueryResponseV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub partition: OmenaSdkResponsePartitionV0,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkDiagnosticsRequestV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub style_path: String,
    pub style_source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaSdkSourceDiagnosticsRequestV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub source_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkDiagnosticsSummaryV0 {
    pub schema_version: String,
    pub product: String,
    pub style_path: String,
    pub dialect: String,
    pub token_count: u64,
    pub parser_error_count: u64,
    pub class_selector_count: u64,
    pub custom_property_count: u64,
    pub keyframe_count: u64,
    pub ready_surfaces: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkDiagnosticsResponseV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub partition: OmenaSdkResponsePartitionV0,
    pub summary: OmenaSdkDiagnosticsSummaryV0,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkDiagnosticsDebugReportV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub partition: OmenaSdkResponsePartitionV0,
    pub public_response: OmenaSdkDiagnosticsResponseV0,
    pub analysis: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaSdkBuildVerificationProfileV0 {
    Descriptive,
    Strict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaSdkBuildVerificationReasonV0 {
    RequiredAxisUnavailable,
    CascadeEnvironmentUnavailable,
    WinnerChanged,
    ObservationUnavailable,
    UnknownPass,
    ClosedWorldEvidenceUnavailable,
    DecisionCoverageIncomplete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkBuildVerificationEventV0 {
    pub pass_id: String,
    pub reasons: Vec<OmenaSdkBuildVerificationReasonV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkBuildVerificationSummaryV0 {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    pub refused_count: u64,
    pub rolled_back_count: u64,
    pub refusal_reasons: Vec<OmenaSdkBuildVerificationEventV0>,
    pub rollback_reasons: Vec<OmenaSdkBuildVerificationEventV0>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkBuildRequestV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub style_path: String,
    pub style_source: String,
    pub pass_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_profile: Option<OmenaSdkBuildVerificationProfileV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<crate::OmenaQueryTransformExecutionContextV0>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkBuildResponseV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub partition: OmenaSdkResponsePartitionV0,
    pub verification: OmenaSdkBuildVerificationSummaryV0,
    pub summary: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkExplainPositionV0 {
    pub line: i32,
    pub character: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkExplainRequestV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub style_path: String,
    pub position: OmenaSdkExplainPositionV0,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaSdkExplainResponseV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub partition: OmenaSdkResponsePartitionV0,
    pub report: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaWorkspaceSessionOperationV0 {
    Diagnostics,
    Format,
    Lint,
    Check,
    Explain,
    ReplaceStyleSources,
    Cancel,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaWorkspaceSessionLimitsV0 {
    pub deadline_ms: u64,
    pub max_response_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaWorkspaceSessionHandshakeRequestV0 {
    pub protocol_version: String,
    pub workspace_root: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_content_digest: Option<String>,
    pub style_sources: Vec<crate::OmenaQueryStyleSourceInputV0>,
    pub limits: OmenaWorkspaceSessionLimitsV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaWorkspaceSessionHandshakeResponseV0 {
    pub protocol_version: String,
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub partition: OmenaSdkResponsePartitionV0,
    pub workspace_root: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_content_digest: Option<String>,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaWorkspaceSessionRequestV0 {
    pub request_id: String,
    pub protocol_version: String,
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub operation: OmenaWorkspaceSessionOperationV0,
    pub limits: OmenaWorkspaceSessionLimitsV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaWorkspaceSessionResponseV0 {
    pub request_id: String,
    pub protocol_version: String,
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub partition: OmenaSdkResponsePartitionV0,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<OmenaErrorV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaBundlerHostSourceRequestInputV0 {
    pub source_path: String,
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaBundlerHostResourceKindV0 {
    Stylesheet,
    Text,
    Bytes,
    UnsupportedPhase,
    UnknownAttributes,
    UnknownQualifier,
    DynamicOptions,
    NonLiteral,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaBundlerHostSourceOccurrenceV0 {
    pub kind: OmenaBundlerHostResourceKindV0,
    pub specifier: String,
    pub dynamic: bool,
    pub start_byte: u64,
    pub end_byte: u64,
    pub source_end_byte: u64,
    pub attributes_end_byte: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaBundlerHostSourceRequestsV0 {
    pub protocol_version: String,
    pub complete: bool,
    pub occurrences: Vec<OmenaBundlerHostSourceOccurrenceV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostCapabilitiesV0 {
    pub protocol_version: String,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaBundlerHostViewV0 {
    Plan,
    Declaration,
    Runtime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostResolveModuleRequestV0 {
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub workspace_root: String,
    pub style_path: String,
    pub style_sources: Vec<crate::OmenaQueryStyleSourceInputV0>,
    pub package_manifests: Vec<crate::OmenaQueryStylePackageManifestV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostProjectModuleRequestV0 {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<OmenaBundlerHostViewV0>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preprocessed_css_paths: Option<Vec<String>>,
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub workspace_root: String,
    pub style_path: String,
    pub style_sources: Vec<crate::OmenaQueryStyleSourceInputV0>,
    pub package_manifests: Vec<crate::OmenaQueryStylePackageManifestV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostComposesEdgeV0 {
    pub exported_name: String,
    pub module_id: String,
    pub class_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaBundlerHostExportKindV0 {
    Class,
    Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostNamedExportV0 {
    pub exported_name: String,
    pub kind: OmenaBundlerHostExportKindV0,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostDiagnosticSourceAnchorV0 {
    pub style_path: String,
    pub kind: OmenaBundlerHostExportKindV0,
    pub start_byte: u64,
    pub end_byte: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostDiagnosticV0 {
    pub code: String,
    pub message: String,
    pub source_anchors: Vec<OmenaBundlerHostDiagnosticSourceAnchorV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostBindingV0 {
    pub name: String,
    pub canonical_name: String,
    pub kind: OmenaBundlerHostExportKindV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_export: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_rejection: Option<String>,
    pub origins: Vec<OmenaBundlerHostDiagnosticSourceAnchorV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostDeclarationSpanV0 {
    pub binding_index: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<OmenaBundlerHostDiagnosticSourceAnchorV0>,
    pub start_byte: u64,
    pub end_byte: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostClassTokenV0 {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global: Option<bool>,
    pub module_id: String,
    pub class_name: String,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostClassEmissionV0 {
    pub exported_name: String,
    pub local: OmenaBundlerHostClassTokenV0,
    pub composed: Vec<OmenaBundlerHostClassTokenV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostModuleProjectionV0 {
    pub view: OmenaBundlerHostViewV0,
    pub bindings: Vec<OmenaBundlerHostBindingV0>,
    pub declaration_spans: Vec<OmenaBundlerHostDeclarationSpanV0>,
    pub emissions: Vec<OmenaBundlerHostClassEmissionV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaBundlerHostDependencyV0 {
    pub kind: String,
    pub specifier: String,
    pub ordinal: u64,
    pub start_byte: u64,
    pub end_byte: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaBundlerHostDecisionV0 {
    pub importer: String,
    pub request: OmenaBundlerHostDependencyV0,
    pub target: String,
    pub phase: String,
    pub target_stage: String,
    pub watch_paths: Vec<String>,
    pub missing_candidates: Vec<String>,
    pub complete_reads: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaBundlerHostModuleInputsV0 {
    pub style_path: String,
    pub style_sources: Vec<crate::OmenaQueryStyleSourceInputV0>,
    pub package_manifests: Vec<crate::OmenaQueryStylePackageManifestV0>,
    pub preprocessed_css_paths: Vec<String>,
    pub environment: String,
    pub conditions: Vec<String>,
    pub decisions: Vec<OmenaBundlerHostDecisionV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OmenaBundlerHostPlanRequestV0 {
    pub style_path: String,
    pub style_source: String,
    pub preprocessed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostInputPlanV0 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requests: Option<Vec<OmenaBundlerHostDependencyV0>>,
    pub dialect: String,
    pub planned_pass_ids: Vec<String>,
    pub composition_imports: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_imports: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stylesheet_imports: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaBundlerHostResolveModuleResponseV0 {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_plan: Option<OmenaBundlerHostInputPlanV0>,
    pub snapshot_id: crate::OmenaWorkspaceSnapshotIdV0,
    pub protocol_version: String,
    pub module_id: String,
    pub class_exports: BTreeMap<String, String>,
    pub value_exports: BTreeMap<String, String>,
    pub named_exports: Vec<OmenaBundlerHostNamedExportV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_projection: Option<OmenaBundlerHostModuleProjectionV0>,
    pub typescript_declaration: String,
    pub composes_edges: Vec<OmenaBundlerHostComposesEdgeV0>,
    pub diagnostics: Vec<OmenaBundlerHostDiagnosticV0>,
    pub ready: bool,
}
`
    .trimEnd()
    .concat("\n");
}
