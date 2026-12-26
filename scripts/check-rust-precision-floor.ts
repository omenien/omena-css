import {
  PRECISION_EXERCISE_CASES,
  PRECISION_UNOBSERVABLE_POINTS,
} from "./lib/precision-exercise-cases";
import { resolveScanSurfaceForScanner } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest";
import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const evidenceScanSurface = resolveScanSurfaceForScanner(import.meta.url);

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function read(relativePath: string): string {
  return fs.readFileSync(path.join(repoRoot, relativePath), "utf8");
}

function rustSources(relativeDirectory: string): string[] {
  const directory = path.join(repoRoot, relativeDirectory);
  return evidenceScanSurface
    .readdirSync(directory, { recursive: true, encoding: "utf8" })
    .filter((entry) => entry.endsWith(".rs"))
    .map((entry) => fs.readFileSync(path.join(directory, entry), "utf8"));
}

interface RustSourceEntry {
  readonly relativePath: string;
  readonly source: string;
}

function rustSourceEntries(relativeDirectory: string): RustSourceEntry[] {
  const directory = path.join(repoRoot, relativeDirectory);
  return evidenceScanSurface
    .readdirSync(directory, { recursive: true, encoding: "utf8" })
    .filter((entry) => entry.endsWith(".rs"))
    .map((entry) => ({
      relativePath: path.posix.join(relativeDirectory, entry.replaceAll(path.sep, "/")),
      source: fs.readFileSync(path.join(directory, entry), "utf8"),
    }));
}

function productionRustSource(entry: RustSourceEntry): string | undefined {
  if (entry.relativePath.endsWith("/tests.rs") || entry.relativePath.includes("/tests/")) {
    return undefined;
  }
  const characters = entry.source.split("");
  const pattern = /#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]\s*mod\s+[A-Za-z0-9_]+\s*\{/gu;
  for (const match of entry.source.matchAll(pattern)) {
    const open = entry.source.indexOf("{", match.index);
    let depth = 1;
    let cursor = open + 1;
    while (cursor < entry.source.length && depth > 0) {
      if (entry.source[cursor] === "{") depth += 1;
      if (entry.source[cursor] === "}") depth -= 1;
      cursor += 1;
    }
    for (let index = match.index; index < cursor; index += 1) {
      if (characters[index] !== "\n" && characters[index] !== "\r") characters[index] = " ";
    }
  }
  return characters.join("");
}

interface StructLiteralEntry {
  readonly body: string;
  readonly start: number;
}

interface CallEntry {
  readonly body: string;
  readonly start: number;
}

function structLiteralEntries(source: string, typeName: string): StructLiteralEntry[] {
  const entries: StructLiteralEntry[] = [];
  const pattern = new RegExp(`\\b${typeName}\\s*\\{`, "gu");
  for (const match of source.matchAll(pattern)) {
    const open = source.indexOf("{", match.index);
    let depth = 1;
    let cursor = open + 1;
    while (cursor < source.length && depth > 0) {
      if (source[cursor] === "{") depth += 1;
      if (source[cursor] === "}") depth -= 1;
      cursor += 1;
    }
    assert.equal(depth, 0, `unterminated ${typeName} literal`);
    entries.push({ body: source.slice(open + 1, cursor - 1), start: match.index });
  }
  return entries;
}

function precisionStructLiteralEntries(source: string): StructLiteralEntry[] {
  const aliases = new Set(["AnalysisPrecisionV1"]);
  for (const match of source.matchAll(/\bAnalysisPrecisionV1\s+as\s+([A-Z][A-Za-z0-9_]*)/gu)) {
    if (match[1] !== undefined) aliases.add(match[1]);
  }
  for (const match of source.matchAll(
    /\btype\s+([A-Z][A-Za-z0-9_]*)\s*=\s*AnalysisPrecisionV1\s*;/gu,
  )) {
    if (match[1] !== undefined) aliases.add(match[1]);
  }
  return [...aliases].flatMap((typeName) =>
    structLiteralEntries(source, typeName).filter(({ start }) => {
      const prefix = source.slice(Math.max(0, start - 32), start);
      return !/(?:struct|enum|union|impl)\s*$/u.test(prefix) && !/->\s*$/u.test(prefix);
    }),
  );
}

function functionCallEntries(source: string, functionName: string): CallEntry[] {
  const entries: CallEntry[] = [];
  const pattern = new RegExp(`\\b${functionName}\\s*\\(`, "gu");
  for (const match of source.matchAll(pattern)) {
    const prefix = source.slice(Math.max(0, match.index - 32), match.index);
    if (/(?:const\s+)?fn\s*$/u.test(prefix)) continue;
    const open = source.indexOf("(", match.index);
    let depth = 1;
    let cursor = open + 1;
    while (cursor < source.length && depth > 0) {
      if (source[cursor] === "(") depth += 1;
      if (source[cursor] === ")") depth -= 1;
      cursor += 1;
    }
    assert.equal(depth, 0, `unterminated ${functionName} call`);
    entries.push({ body: source.slice(open + 1, cursor - 1), start: match.index });
  }
  return entries;
}

function enclosingFunctionName(source: string, offset: number): string {
  const prefix = source.slice(0, offset);
  const functions = [
    ...prefix.matchAll(/(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?fn\s+([A-Za-z0-9_]+)/gu),
  ];
  const name = functions.at(-1)?.[1];
  assert.ok(
    name !== undefined,
    `precision constructor at byte ${offset} must be inside a function`,
  );
  return name;
}

function normalizedExpression(expression: string): string {
  return expression.replaceAll(/\s+/gu, "");
}

function topLevelSegments(body: string): string[] {
  let start = 0;
  let round = 0;
  let square = 0;
  let curly = 0;
  const segments: string[] = [];
  for (let index = 0; index <= body.length; index += 1) {
    const character = body[index];
    if (character === "(") round += 1;
    if (character === ")") round -= 1;
    if (character === "[") square += 1;
    if (character === "]") square -= 1;
    if (character === "{") curly += 1;
    if (character === "}") curly -= 1;
    if (
      (character === "," || index === body.length) &&
      round === 0 &&
      square === 0 &&
      curly === 0
    ) {
      segments.push(body.slice(start, index).trim());
      start = index + 1;
    }
  }
  return segments.filter((segment) => segment.length > 0);
}

function blockBody(source: string, marker: string): string {
  const start = source.indexOf(marker);
  assert.ok(start >= 0, `missing ${marker}`);
  const open = source.indexOf("{", start);
  assert.ok(open >= 0, `missing body for ${marker}`);
  let depth = 0;
  for (let index = open; index < source.length; index += 1) {
    if (source[index] === "{") depth += 1;
    if (source[index] === "}") depth -= 1;
    if (depth === 0) return source.slice(open + 1, index);
  }
  throw new Error(`unterminated body for ${marker}`);
}

function topLevelEnumVariants(source: string, enumName: string): string[] {
  const body = blockBody(source, `pub enum ${enumName}`);
  const variants: string[] = [];
  let depth = 0;
  for (const line of body.split("\n")) {
    const trimmed = line.trim();
    if (depth === 0) {
      const match = trimmed.match(/^([A-Z][A-Za-z0-9]*)\b/u);
      if (match?.[1]) variants.push(match[1]);
    }
    depth += [...line].filter((char) => char === "{").length;
    depth -= [...line].filter((char) => char === "}").length;
  }
  return [...new Set(variants)];
}

function callBodies(source: string, marker: string): string[] {
  const bodies: string[] = [];
  let searchFrom = 0;
  while (true) {
    const start = source.indexOf(marker, searchFrom);
    if (start < 0) return bodies;
    const open = source.indexOf("(", start);
    let depth = 0;
    for (let index = open; index < source.length; index += 1) {
      if (source[index] === "(") depth += 1;
      if (source[index] === ")") depth -= 1;
      if (depth === 0) {
        bodies.push(source.slice(open + 1, index));
        searchFrom = index + 1;
        break;
      }
    }
  }
}

const abstractTypes = read("rust/crates/omena-abstract-value/src/types.rs");
const abstractDomain = read("rust/crates/omena-abstract-value/src/domain.rs");
const evidenceGraph = read("rust/crates/omena-evidence-graph/src/lib.rs");
const axisOwner = read("rust/crates/omena-evidence-graph/src/analysis_precision.rs").replace(
  /^[ \t]*\/\/\/.*$/gmu,
  "",
);
const queryCore = read("rust/crates/omena-query-core/src/lib.rs");
const queryTypes = read("rust/crates/omena-query/src/types.rs");
const queryTransform = read("rust/crates/omena-query/src/style/transform.rs");
const queryTransformContext = read("rust/crates/omena-query/src/style/transform/context.rs");
const checkerFixSafety = read("rust/crates/omena-checker/src/fix_safety.rs");
const bridgeStyleIntelligence = read("rust/crates/omena-bridge/src/style_intelligence.rs");
const transformModel = read("rust/crates/omena-transform-passes/src/model.rs");
const transformExecutor = read("rust/crates/omena-transform-passes/src/runtime/executor.rs");
const transformTreeShakeTests = read(
  "rust/crates/omena-transform-passes/src/tests/tree_shake_classes.rs",
);
const precisionCalibration = JSON.parse(read("rust/omena-precision-calibration-report.json")) as {
  readonly cases: readonly {
    readonly precisionLabelDrops?: readonly {
      readonly output: string;
      readonly before: string;
      readonly after: string;
      readonly loweringAxis: string;
    }[];
  }[];
  readonly differentialSweep: {
    readonly baselinePin: string;
    readonly method: string;
    readonly baselineObservations: readonly {
      readonly output: string;
      readonly before: string;
    }[];
    readonly rows: readonly {
      readonly caseId: string;
      readonly output: string;
      readonly before: string;
      readonly after: string;
      readonly loweringAxes: readonly string[];
      readonly disposition: "disclosed" | "reverted";
      readonly semverIntentId: string | null;
    }[];
  };
};
interface PrecisionEmissionLiteral {
  readonly axis: string;
  readonly expression: string;
}
interface PrecisionEmissionPoint {
  readonly id: string;
  readonly kind: "analysisPrecisionConstructor" | "sourceDiagnosticArgumentSite";
  readonly sourcePath: string;
  readonly function: string;
  readonly literals: readonly PrecisionEmissionLiteral[];
  readonly disposition: { readonly kind: "probeBinding"; readonly bindingId: string };
  readonly reason: string;
}
interface ProducerGateArm {
  readonly id: string;
  readonly axis: string;
  readonly producerPath: string;
  readonly observed: string;
  readonly effective: string;
  readonly requiredFloor: string;
  readonly gateOpen: boolean;
}
interface MutationChange {
  readonly sourcePath: string;
  readonly from: string;
  readonly to: string;
}
interface MutationProbe {
  readonly id: string;
  readonly sourcePath?: string;
  readonly from?: string;
  readonly to?: string;
  readonly changes?: readonly MutationChange[];
  readonly command: readonly string[];
  readonly expectedFailure: string;
}
const precisionAuthority = JSON.parse(read("rust/omena-precision-floor-authority.json")) as {
  readonly schemaVersion: string;
  readonly executableManifestTest: string;
  readonly gateRederivationTest: string;
  readonly precisionEmissionPoints: readonly PrecisionEmissionPoint[];
  readonly producerGateArms: readonly ProducerGateArm[];
  readonly mutationProbes: readonly MutationProbe[];
  readonly bindingProbes: readonly (MutationChange & { readonly id: string })[];
};
const semverIntent = JSON.parse(read("rust/omena-rust-semver-intent.json")) as {
  readonly intents: readonly {
    readonly crate: string;
    readonly expectedRuntimeValueChanges?: readonly { readonly id: string }[];
  }[];
};

const factPrecisionVariants = topLevelEnumVariants(abstractTypes, "FactPrecision");
assert.deepEqual(factPrecisionVariants, ["Exact", "Conservative", "Heuristic", "Unknown"]);

const classValueVariants = topLevelEnumVariants(abstractTypes, "AbstractClassValueV0");
const classValueAdapter = blockBody(
  abstractDomain,
  "pub fn analysis_precision_from_class_value_with_witness",
);
const mappedClassValueVariants = [
  ...new Set(
    [...classValueAdapter.matchAll(/AbstractClassValueV0::([A-Z][A-Za-z0-9]*)/gu)].map(
      (match) => match[1],
    ),
  ),
].toSorted();
assert.deepEqual(mappedClassValueVariants, classValueVariants.toSorted());
assert.ok(!/(^|[^\w])_\s*=>/u.test(classValueAdapter), "class-value adapter must not catch all");

const precisionAxisTypes = [
  "ValueDomainPrecisionV1",
  "FlowPrecisionV1",
  "ContextPrecisionV1",
  "ProviderCompletenessV1",
  "WorldAssumptionV1",
  "RevisionIdentityV1",
] as const;
for (const axisType of precisionAxisTypes) {
  assert.ok(
    evidenceGraph.includes(`pub enum ${axisType}`),
    `${axisType} must be owned by omena-evidence-graph`,
  );
  const declarations = rustSources("rust/crates").reduce(
    (count, source) =>
      count + [...source.matchAll(new RegExp(`pub enum ${axisType}\\s*\\{`, "gu"))].length,
    0,
  );
  assert.equal(declarations, 1, `${axisType} must have one authority`);
}
const precisionAxisFields = [
  "value_domain",
  "flow",
  "context",
  "provider_completeness",
  "world_assumption",
  "revision",
] as const;
const analysisPrecision = blockBody(axisOwner, "pub struct AnalysisPrecisionV1");
const analysisPrecisionImpl = blockBody(axisOwner, "impl AnalysisPrecisionV1");
const analysisPrecisionSelfConstructors = structLiteralEntries(analysisPrecisionImpl, "Self")
  .filter(
    ({ start }) => !/->\s*$/u.test(analysisPrecisionImpl.slice(Math.max(0, start - 16), start)),
  )
  .map(({ body, start }) => [
    enclosingFunctionName(analysisPrecisionImpl, start),
    topLevelSegments(body).map(normalizedExpression),
  ]);
assert.deepEqual(
  analysisPrecisionSelfConstructors,
  [
    ["from_axes", precisionAxisFields],
    ...precisionAxisFields.map((field) => ["with_" + field, [field, "..self"]]),
  ],
  "AnalysisPrecisionV1 Self constructor census must preserve the six private axes and single-axis updates",
);
assert.equal(
  normalizedExpression(blockBody(analysisPrecisionImpl, "pub const fn unknown(")),
  "Self::from_axes(" + precisionAxisTypes.map((axis) => axis + "::Unknown").join(",") + ",)",
  "the canonical non-emission Self constructor must remain the all-Unknown floor",
);
for (const [index, field] of precisionAxisFields.entries()) {
  const axisType = precisionAxisTypes[index];
  assert.match(analysisPrecision, new RegExp("^\\s*" + field + ": " + axisType + ",", "mu"));
  assert.equal(
    normalizedExpression(
      blockBody(analysisPrecisionImpl, "pub const fn " + field + "(self) -> " + axisType),
    ),
    "self." + field,
  );
}
const effectivePrecision = blockBody(
  analysisPrecisionImpl,
  "pub const fn effective_precision(self)",
);
for (const field of [
  "value_domain",
  "flow",
  "context",
  "provider_completeness",
  "world_assumption",
  "revision",
]) {
  assert.ok(effectivePrecision.includes(`self.${field}`), `meet must consume ${field}`);
}
assert.ok(effectivePrecision.includes(".meet("), "effective precision must be a meet");
assert.ok(
  evidenceGraph.includes("precision_meet_obeys_lattice_laws_and_unknown_absorbs"),
  "lattice laws must stay executable",
);

const precisionConsumerCrates = [
  "omena-abstract-value",
  "omena-query-core",
  "omena-query",
  "omena-bridge",
  "omena-checker",
  "omena-transform-passes",
] as const;
const precisionAuthorityAndConsumerEntries = [
  ...rustSourceEntries("rust/crates/omena-evidence-graph/src"),
  ...precisionConsumerCrates.flatMap((crateName) =>
    rustSourceEntries(`rust/crates/${crateName}/src`),
  ),
];
// Account for test-only out-of-line fixture modules just as for inline #[cfg(test)].
const precisionTestModules = new Set(
  precisionAuthorityAndConsumerEntries.flatMap((entry) =>
    [...entry.source.matchAll(/#\[cfg\(test\)\]\s*#\[path = "([^"]+\.rs)"\]\s*mod [a-z_]+;/gu)].map(
      (match) => path.posix.join(path.posix.dirname(entry.relativePath), match[1]!),
    ),
  ),
);
const productionPrecisionEntries = precisionAuthorityAndConsumerEntries.flatMap((entry) => {
  if (precisionTestModules.has(entry.relativePath)) return [];
  const source = productionRustSource(entry);
  return source === undefined ? [] : [{ ...entry, source }];
});
for (const crateName of precisionConsumerCrates) {
  assert.ok(
    productionPrecisionEntries.some((entry) =>
      entry.relativePath.startsWith(`rust/crates/${crateName}/src/`),
    ),
    `precision producer/consumer census must include ${crateName}`,
  );
}
// The constructor is positional. A closed-world witness can update three axes
// of its receiver, and must preserve the other three by construction.
const analysisPrecisionConstructors = productionPrecisionEntries.flatMap((entry) => {
  const source = entry.source.replace(/^[ \t]*\/\/\/.*$/gmu, "");
  assert.equal(
    precisionStructLiteralEntries(source).length,
    0,
    entry.relativePath + " bypasses private precision axes",
  );
  const constructors = functionCallEntries(source, "AnalysisPrecisionV1::from_axes").map(
    ({ body, start }) => {
      const args = topLevelSegments(body);
      assert.equal(args.length, precisionAxisFields.length, entry.relativePath + " axis count");
      return {
        sourcePath: entry.relativePath,
        constructor: enclosingFunctionName(source, start),
        fields: new Map<string, string>(
          precisionAxisFields.map((axis, index) => [axis, args[index]!]),
        ),
      };
    },
  );
  if (entry.relativePath === "rust/crates/omena-abstract-value/src/domain.rs") {
    const witness = blockBody(
      blockBody(source, "impl OmenaClosedWorldPrecisionWitnessV1"),
      "pub const fn apply_to(",
    );
    const fields = new Map<string, string>();
    for (const axis of precisionAxisFields) {
      for (const { body } of functionCallEntries(witness, "with_" + axis)) {
        assert.ok(!fields.has(axis), "duplicate witness axis " + axis);
        const args = topLevelSegments(body);
        assert.equal(args.length, 1);
        fields.set(axis, args[0]!);
      }
    }
    assert.deepEqual(
      [...fields.keys()],
      ["value_domain", "provider_completeness", "world_assumption"],
    );
    constructors.unshift({ sourcePath: entry.relativePath, constructor: "apply_to", fields });
  }
  return constructors;
});
const typedProducerValueDomains = new Set(
  analysisPrecisionConstructors.flatMap(({ fields }) =>
    [
      ...(fields.get("value_domain") ?? "").matchAll(
        /ValueDomainPrecisionV1::([A-Z][A-Za-z0-9]*)/gu,
      ),
    ].map((match) => match[1]!),
  ),
);
assert.ok(typedProducerValueDomains.size > 0, "typed value-domain producers must be non-vacuous");
const analysisPrecisionAxisAssignments = analysisPrecisionConstructors.flatMap((constructor) =>
  precisionAxisFields.flatMap((field) => {
    const expression = constructor.fields.get(field);
    return expression === undefined ? [] : [{ ...constructor, field, expression }];
  }),
);
const typedJustifiedAxisAssignments = analysisPrecisionAxisAssignments.filter(({ expression }) =>
  /^(?:ValueDomainPrecisionV1|FlowPrecisionV1|ContextPrecisionV1|ProviderCompletenessV1|WorldAssumptionV1|RevisionIdentityV1)::[A-Z][A-Za-z0-9]*$/u.test(
    expression,
  ),
);
const sourceDiagnosticArgumentSites = productionPrecisionEntries.flatMap((entry) =>
  functionCallEntries(entry.source, "source_diagnostic_precision").map(({ body, start }) => ({
    sourcePath: entry.relativePath,
    function: enclosingFunctionName(entry.source, start),
    arguments: topLevelSegments(body),
  })),
);
assert.equal(
  analysisPrecisionConstructors.length,
  7,
  `production constructor census drifted: ${JSON.stringify(
    analysisPrecisionConstructors.map(({ sourcePath, constructor }) => ({
      sourcePath,
      constructor,
    })),
  )}`,
);
assert.equal(
  sourceDiagnosticArgumentSites.length,
  9,
  "source diagnostic argument-site census drifted",
);

function isTypedAxisLiteral(expression: string): boolean {
  return /^(?:(?:[a-z_][A-Za-z0-9_]*|crate|super)::)*(?:ValueDomainPrecisionV1|FlowPrecisionV1|ContextPrecisionV1|ProviderCompletenessV1|WorldAssumptionV1|RevisionIdentityV1)::[A-Z][A-Za-z0-9]*$/u.test(
    normalizedExpression(expression),
  );
}

const pointOrdinals = new Map<string, number>();
function emissionPointId(
  kind: PrecisionEmissionPoint["kind"],
  sourcePath: string,
  functionName: string,
): string {
  const base = `${kind}:${sourcePath}:${functionName}`;
  const ordinal = (pointOrdinals.get(base) ?? 0) + 1;
  pointOrdinals.set(base, ordinal);
  return `${base}:${ordinal}`;
}

const discoveredPrecisionEmissionPoints = [
  ...analysisPrecisionConstructors.map(({ sourcePath, constructor, fields }) => ({
    id: emissionPointId("analysisPrecisionConstructor", sourcePath, constructor),
    kind: "analysisPrecisionConstructor" as const,
    sourcePath,
    function: constructor,
    literals: precisionAxisFields.flatMap((axis) => {
      const expression = fields.get(axis);
      return expression !== undefined && isTypedAxisLiteral(expression)
        ? [{ axis, expression: normalizedExpression(expression) }]
        : [];
    }),
  })),
  ...sourceDiagnosticArgumentSites.map(
    ({ sourcePath, function: functionName, arguments: args }) => ({
      id: emissionPointId("sourceDiagnosticArgumentSite", sourcePath, functionName),
      kind: "sourceDiagnosticArgumentSite" as const,
      sourcePath,
      function: functionName,
      literals: ["value_domain", "flow", "context"].flatMap((axis, index) => {
        const expression = args[index];
        return expression !== undefined && isTypedAxisLiteral(expression)
          ? [{ axis, expression: normalizedExpression(expression) }]
          : [];
      }),
    }),
  ),
];
assert.equal(discoveredPrecisionEmissionPoints.length, 16);
assert.equal(precisionAuthority.schemaVersion, "2");
const canonicalEmissionPoint = (point: {
  readonly id: string;
  readonly kind: PrecisionEmissionPoint["kind"];
  readonly sourcePath: string;
  readonly function: string;
  readonly literals: readonly PrecisionEmissionLiteral[];
}) => ({
  id: point.id,
  kind: point.kind,
  sourcePath: point.sourcePath,
  function: point.function,
  literals: point.literals.map(({ axis, expression }) => ({
    axis,
    expression: normalizedExpression(expression),
  })),
});
assert.deepEqual(
  discoveredPrecisionEmissionPoints
    .map(canonicalEmissionPoint)
    .toSorted((left, right) => left.id.localeCompare(right.id)),
  precisionAuthority.precisionEmissionPoints
    .map(canonicalEmissionPoint)
    .toSorted((left, right) => left.id.localeCompare(right.id)),
  "production precision emission point census must be a bijective authority",
);
for (const point of precisionAuthority.precisionEmissionPoints) {
  assert.equal(point.disposition.kind, "probeBinding");
  assert.equal(
    point.reason,
    "boundTo:" + point.disposition.bindingId,
    point.id + " literal reason must be machine-bound",
  );
  const exercise = PRECISION_EXERCISE_CASES.find((item) => item.pointId === point.id);
  const probe = precisionAuthority.bindingProbes.find(
    (item) => item.id === point.disposition.bindingId,
  );
  assert.ok(probe && probe.sourcePath === point.sourcePath, point.id + " must bind its producer");
  if (exercise)
    assert.deepEqual(
      probe,
      exercise.mutation,
      point.id + " must bind its independent product fixture",
    );
  else {
    // The aggregate FactPrecision loses axis identity. Keep this census-only point explicit.
    assert.ok(PRECISION_UNOBSERVABLE_POINTS.some((id) => id === point.id));
    assert.equal(probe.id, "unresolved-export-usage-keeps-provider-unresolved");
    assert.equal(read(point.sourcePath).split(probe.from).length, 2);
  }
}
assert.equal(
  new Set(precisionAuthority.bindingProbes.map((probe) => probe.id)).size,
  precisionAuthority.precisionEmissionPoints.length,
);
assert.equal(
  precisionAuthority.precisionEmissionPoints.length,
  PRECISION_EXERCISE_CASES.length + PRECISION_UNOBSERVABLE_POINTS.length,
);
const derivedAxisAssignments = analysisPrecisionAxisAssignments.filter(
  (assignment) => !typedJustifiedAxisAssignments.includes(assignment),
);
assert.ok(
  analysisPrecisionConstructors.length > 0,
  "precision constructor census must be non-vacuous",
);
assert.equal(
  typedJustifiedAxisAssignments.length + derivedAxisAssignments.length,
  analysisPrecisionAxisAssignments.length,
  "every production typed-axis assignment must be classified",
);
assert.ok(
  analysisPrecisionAxisAssignments.some((assignment) =>
    assignment.sourcePath.includes("/omena-bridge/"),
  ),
  "producer census must measure bridge metadata assignments",
);
assert.equal(
  analysisPrecisionAxisAssignments.some(
    (assignment) =>
      assignment.sourcePath.includes("/omena-checker/") &&
      !assignment.sourcePath.includes("/tests/"),
  ),
  false,
  "omena-checker consumes precision but must not become a production axis producer",
);
function literalConstantAxisAssignments(sources: readonly string[]): string[] {
  const pattern =
    /(?:value_domain|flow(?:_sensitivity)?|context(?:_sensitivity)?|provider_completeness|world_assumption|revision(?:_axis)?):\s*(?:String::from\s*\(\s*)?"[^"]+"/gu;
  return sources.flatMap((source) => [...source.matchAll(pattern)].map((match) => match[0]));
}
const precisionIdentitySources = [
  evidenceGraph,
  abstractDomain,
  queryCore,
  queryTypes,
  bridgeStyleIntelligence,
  checkerFixSafety,
  ...rustSources("rust/crates/omena-query/src"),
];
const literalAxisAssignments = literalConstantAxisAssignments(precisionIdentitySources);
assert.deepEqual(
  literalAxisAssignments,
  [],
  "precision axes must be computed by typed producers, not assigned literal labels",
);
assert.equal(
  literalConstantAxisAssignments(['flow_sensitivity: "incrementalDataflow"']).length,
  1,
  "the literal-axis falsifier must be detected",
);
function stringKeyedPrecisionDerivations(sources: readonly string[]): string[] {
  const patterns = [
    /OMENA_QUERY_ANALYSIS_FACT_PRECISION_BY_VALUE_DOMAIN/gu,
    /source_diagnostic_precision\(\s*"/gu,
    /(?:value_domain|flow_sensitivity|context_sensitivity|revision_axis):\s*(?:String|"[^"]+")/gu,
    /precision\.value_domain\s*==/gu,
  ];
  return sources.flatMap((source) =>
    patterns.flatMap((pattern) => [...source.matchAll(pattern)].map((match) => match[0])),
  );
}
const stringKeyedDerivations = stringKeyedPrecisionDerivations(precisionIdentitySources);
assert.deepEqual(
  stringKeyedDerivations,
  [],
  "precision identity and gates must not use String axes",
);
assert.equal(
  stringKeyedPrecisionDerivations([
    "const OMENA_QUERY_ANALYSIS_FACT_PRECISION_BY_VALUE_DOMAIN: &[(&str, FactPrecision)] = &[];",
  ]).length,
  1,
  "the String-keyed derivation falsifier must be detected",
);

const analysisAdapter = blockBody(queryCore, "pub fn fact_precision_from_analysis_precision");
assert.ok(
  analysisAdapter.includes("project_fact_precision_from_analysis_precision(&precision.axes)"),
  "query precision must project the complete typed axes through the abstract-value authority",
);
assert.ok(
  queryTypes.includes("pub fn fact_precision_from_evidence_analysis_precision"),
  "evidence precision must reuse the query-side precision adapter",
);
assert.ok(queryTypes.includes("precision.axes"), "the evidence bridge must carry every axis");
assert.ok(queryCore.includes("pub struct OmenaQueryExpressionDomainSelectorPrecisionV0"));
assert.ok(queryCore.includes("pub precision: AnalysisPrecisionV1"));
assert.ok(queryCore.includes("precision: analysis_precision_from_class_value(&node.value)"));
assert.ok(
  transformExecutor.includes(
    "execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_and_precision",
  ),
);
assert.ok(
  queryTransformContext.includes(
    "summarize_omena_query_expression_domain_selector_projection_with_precision",
  ),
);
assert.ok(queryTransformContext.includes("reachability_precisions.push(projection_precision)"));
assert.ok(
  queryTransform.includes(
    "closed_world_precision_witness_from_class_value(&value, Some(&witness))",
  ),
);
assert.ok(queryTransform.includes("witnessed.apply_to(*precision)"));
assert.equal(
  (evidenceGraph + axisOwner).includes("with_closed_world_witness"),
  false,
  "the evidence graph must not expose an arbitrary closed-world axis raiser",
);
const destructiveConsumerSensitivityArmCandidates = [
  [checkerFixSafety, "fix_safety_closes_when_any_meet_axis_lowers_an_exact_domain"],
  [
    bridgeStyleIntelligence,
    "provider_precision_backing_consumes_completeness_not_only_value_domain",
  ],
  [transformTreeShakeTests, "tree_shake_precision_floor_consumes_the_full_axis_meet"],
  [queryTransform, "sealed_bundle_content_binds_finite_reachability_precision"],
] as const;
const destructiveConsumerSensitivityArms = destructiveConsumerSensitivityArmCandidates.filter(
  ([source, arm]) => source.includes(arm),
);
assert.equal(
  destructiveConsumerSensitivityArms.length,
  destructiveConsumerSensitivityArmCandidates.length,
  "every destructive precision consumer must retain its measured sensitivity arm",
);
for (const [, arm] of destructiveConsumerSensitivityArms) {
  assert.ok(arm.length > 0);
}
const treeShakeMeetSensitivityBody = blockBody(
  transformTreeShakeTests,
  "fn tree_shake_precision_floor_consumes_the_full_axis_meet",
);
const literalFixtureGateAxes = new Set<string>();
for (const match of treeShakeMeetSensitivityBody.matchAll(/\bexact\.with_([a-z_]+)\(/gu)) {
  literalFixtureGateAxes.add(match[1]!);
}
assert.deepEqual(
  [...literalFixtureGateAxes].toSorted(),
  [...precisionAxisFields].toSorted(),
  "the destructive gate fixture must lower each of the six axes",
);
assert.ok(
  queryTransform.includes(
    "execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_precision_and_policy",
  ),
);
const precisionLabelDrops = precisionCalibration.cases.flatMap(
  (calibrationCase) => calibrationCase.precisionLabelDrops ?? [],
);
assert.ok(
  precisionLabelDrops.every(
    (drop) =>
      drop.output.length > 0 &&
      drop.before !== drop.after &&
      precisionAxisTypes.some((axis) =>
        axis.toLowerCase().startsWith(drop.loweringAxis.toLowerCase()),
      ),
  ),
  "every precision label drop must name its lowering axis",
);
assert.equal(
  precisionCalibration.differentialSweep.baselinePin,
  "db5a53366e8ab695457d23dad6535450bcf84cd1",
);
assert.equal(
  precisionCalibration.differentialSweep.method,
  "pinnedBaselineObservationTranscriptionPlusExecutableProductFixtureManifest",
);
const semverRuntimeChangeIds = new Set(
  semverIntent.intents.flatMap((intent) =>
    (intent.expectedRuntimeValueChanges ?? []).map((change) => `${intent.crate}:${change.id}`),
  ),
);
const precisionSweepRows = precisionCalibration.differentialSweep.rows;
assert.equal(
  new Set(precisionSweepRows.map((row) => row.output)).size,
  precisionSweepRows.length,
  "differential sweep outputs must be unique",
);
function validateDifferentialSweepRows(
  rows: typeof precisionCalibration.differentialSweep.rows,
): void {
  for (const row of rows) {
    const changed = row.before !== row.after;
    if (changed) {
      assert.equal(row.disposition, "disclosed", `${row.output} changed without disclosure`);
      assert.ok(row.loweringAxes.length > 0, `${row.output} must name its lowering axis`);
      assert.ok(row.semverIntentId !== null, `${row.output} must name a semver intent`);
      assert.ok(
        row.semverIntentId !== null && semverRuntimeChangeIds.has(row.semverIntentId),
        `${row.output} names a missing semver intent`,
      );
    } else {
      assert.equal(row.disposition, "reverted", `${row.output} must be marked reverted`);
      assert.deepEqual(row.loweringAxes, [], `${row.output} reverted row must not claim a drop`);
      assert.equal(
        row.semverIntentId,
        null,
        `${row.output} reverted row must not claim semver drift`,
      );
    }
  }
}
validateDifferentialSweepRows(precisionSweepRows);
const baselineObservations = precisionCalibration.differentialSweep.baselineObservations;
assert.equal(
  new Set(baselineObservations.map((observation) => observation.output)).size,
  baselineObservations.length,
  "pinned baseline observation outputs must be unique",
);
assert.equal(
  new Set(precisionAuthority.producerGateArms.map((arm) => arm.id)).size,
  precisionAuthority.producerGateArms.length,
  "producer-to-gate receipt ids must be unique",
);
assert.deepEqual(
  precisionAuthority.producerGateArms.map((arm) => arm.axis).toSorted(),
  ["context", "flow", "providerCompleteness", "revision", "valueDomain", "worldAssumption"],
  "the executable producer manifest must cover every precision axis exactly once",
);
for (const arm of precisionAuthority.producerGateArms) {
  assert.equal(arm.gateOpen, false, `${arm.id} must close the conservative gate`);
  assert.equal(arm.requiredFloor, "conservative", `${arm.id} must exercise the product floor`);
}
assert.equal(
  new Set(precisionAuthority.mutationProbes.map((probe) => probe.id)).size,
  precisionAuthority.mutationProbes.length,
  "precision mutation probe ids must be unique",
);
function mutationChanges(probe: MutationProbe): readonly MutationChange[] {
  if (probe.changes !== undefined) {
    assert.ok(probe.changes.length > 0, `${probe.id} must mutate at least one source`);
    return probe.changes;
  }
  assert.ok(
    probe.sourcePath !== undefined && probe.from !== undefined && probe.to !== undefined,
    `${probe.id} must declare one source mutation or a changes list`,
  );
  return [{ sourcePath: probe.sourcePath, from: probe.from, to: probe.to }];
}
for (const probe of precisionAuthority.mutationProbes) {
  for (const change of mutationChanges(probe)) {
    const source = read(change.sourcePath);
    if (process.env.OMENA_PRECISION_MUTATION_PROBE === probe.id) {
      assert.ok(source.includes(change.to), `${probe.id} active mutation must be present`);
    } else {
      assert.equal(
        source.split(change.from).length - 1,
        1,
        `${probe.id} mutation source must match exactly once`,
      );
    }
    assert.notEqual(change.from, change.to, `${probe.id} mutation must change its source`);
  }
  assert.ok(probe.command.length > 0, `${probe.id} mutation command must be executable`);
  assert.ok(probe.expectedFailure.length > 0, `${probe.id} must bind an expected failure`);
}

const executableManifestPrefix = "OMENA_PRECISION_FLOOR_EXECUTABLE_MANIFEST=";
interface ExecutableManifest {
  readonly schemaVersion: string;
  readonly test: string;
  readonly observations: readonly { readonly output: string; readonly after: string }[];
  readonly producerGateArms: readonly ProducerGateArm[];
  readonly fixtures: readonly { readonly id: string; readonly observed: string }[];
}
function runExecutableManifest(
  extraEnvironment: Readonly<Record<string, string>> = {},
): ExecutableManifest {
  const run = spawnSync(
    "cargo",
    [
      "test",
      "--manifest-path",
      "rust/Cargo.toml",
      "-p",
      "omena-query",
      precisionAuthority.executableManifestTest,
      "--",
      "--exact",
      "--nocapture",
    ],
    {
      cwd: repoRoot,
      encoding: "utf8",
      maxBuffer: 16 * 1024 * 1024,
      env: { ...process.env, ...extraEnvironment },
    },
  );
  const transcript = `${run.stdout ?? ""}\n${run.stderr ?? ""}`;
  assert.equal(run.status, 0, `executable precision manifest failed:\n${transcript}`);
  const lines = transcript
    .split(/\r?\n/gu)
    .filter((line) => line.startsWith(executableManifestPrefix));
  assert.equal(lines.length, 1, "the executable precision manifest must emit once");
  return JSON.parse(lines[0]!.slice(executableManifestPrefix.length)) as ExecutableManifest;
}

const executableManifest = runExecutableManifest();
assert.equal(executableManifest.schemaVersion, "1");
assert.equal(executableManifest.test, precisionAuthority.executableManifestTest);
assert.deepEqual(
  executableManifest.producerGateArms,
  precisionAuthority.producerGateArms,
  "executed producer-to-gate receipts must exactly match their reviewed authority",
);
assert.equal(
  new Set(executableManifest.observations.map((observation) => observation.output)).size,
  executableManifest.observations.length,
  "executable observation outputs must be unique",
);
const baselineByOutput = new Map(
  baselineObservations.map((observation) => [observation.output, observation.before]),
);
const rowsByOutput = new Map(precisionSweepRows.map((row) => [row.output, row]));
const executableByOutput = new Map(
  executableManifest.observations.map((observation) => [observation.output, observation.after]),
);
assert.equal(
  new Set(executableManifest.fixtures.map((fixture) => fixture.id)).size,
  executableManifest.fixtures.length,
  "executable fixture ids must be unique",
);
const exactObservationKeys = [...rowsByOutput.keys()].toSorted();
assert.deepEqual(
  [...baselineByOutput.keys()].toSorted(),
  exactObservationKeys,
  "pinned baseline transcription must cover the exact differential output set",
);
assert.deepEqual(
  [...executableByOutput.keys()].toSorted(),
  exactObservationKeys,
  "executable product fixtures must cover the exact differential output set",
);
for (const [output, row] of rowsByOutput) {
  assert.equal(
    baselineByOutput.get(output),
    row.before,
    `${output} before value must match the pinned baseline transcription`,
  );
  assert.equal(
    executableByOutput.get(output),
    row.after,
    `${output} executable observation changed without a matching disclosure row`,
  );
}

const challengeEnvironment = { OMENA_PRECISION_FLOOR_CONTEXT_DEPTH: "0" };
const challengedManifest = runExecutableManifest(challengeEnvironment);
const challengedManifestObservation = challengedManifest.observations.find(
  (observation) => observation.output === "analysisPrecision.contextSensitivity",
);
assert.ok(challengedManifestObservation !== undefined);
const gateRederivationRun = spawnSync(
  "cargo",
  [
    "test",
    "--manifest-path",
    "rust/Cargo.toml",
    "-p",
    "omena-query",
    precisionAuthority.gateRederivationTest,
    "--",
    "--exact",
    "--nocapture",
  ],
  {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
    env: { ...process.env, ...challengeEnvironment },
  },
);
const gateRederivationTranscript = `${gateRederivationRun.stdout ?? ""}\n${gateRederivationRun.stderr ?? ""}`;
assert.equal(
  gateRederivationRun.status,
  0,
  `precision gate re-derivation failed:\n${gateRederivationTranscript}`,
);
const gateRederivationPrefix = "OMENA_PRECISION_FLOOR_GATE_REDERIVATION=";
const gateRederivationLines = gateRederivationTranscript
  .split(/\r?\n/gu)
  .filter((line) => line.startsWith(gateRederivationPrefix));
assert.equal(gateRederivationLines.length, 1, "the gate re-derivation must emit once");
const gateRederivation = JSON.parse(
  gateRederivationLines[0]!.slice(gateRederivationPrefix.length),
) as { readonly output: string; readonly after: string };
assert.equal(gateRederivation.output, challengedManifestObservation.output);
assert.equal(
  gateRederivation.after,
  challengedManifestObservation.after,
  "challenged executable manifest observation must equal the gate's independent fixture re-derivation",
);
const sweptPrecisionChanges = precisionSweepRows
  .filter(
    (row) => row.before !== row.after && row.output !== "analysisPrecision.contextSensitivity",
  )
  .map(({ output, before, after }) => ({ output, before, after }))
  .toSorted((left, right) => left.output.localeCompare(right.output));
const calibratedPrecisionChanges = precisionLabelDrops
  .map(({ output, before, after }) => ({ output, before, after }))
  .toSorted((left, right) => left.output.localeCompare(right.output));
assert.deepEqual(
  calibratedPrecisionChanges,
  sweptPrecisionChanges,
  "the calibration disclosure must be keyed to the differential sweep output",
);

const factPrecisionDeclarations = rustSources("rust/crates").reduce(
  (count, source) => count + [...source.matchAll(/pub enum FactPrecision\s*\{/gu)].length,
  0,
);
assert.equal(factPrecisionDeclarations, 1, "FactPrecision must have one authority");

const structuralHandlersStart = transformExecutor.indexOf("static STRUCTURAL_PASS_HANDLERS");
assert.ok(structuralHandlersStart >= 0, "missing structural handler manifest");
const structuralHandlersEnd = transformExecutor.indexOf("];", structuralHandlersStart);
assert.ok(
  structuralHandlersEnd > structuralHandlersStart,
  "unterminated structural handler manifest",
);
const structuralHandlersBody = transformExecutor.slice(
  structuralHandlersStart,
  structuralHandlersEnd,
);
const structuralHandlers = [
  ...structuralHandlersBody.matchAll(
    /kind:\s*TransformPassKind::([A-Za-z0-9]+),\s*run:\s*([a-z0-9_]+)/gu,
  ),
].map((match) => ({ pass: match[1]!, run: match[2]! }));
assert.ok(structuralHandlers.length > 0, "structural handler census must be non-vacuous");

const policyStart = transformModel.indexOf("pub const TRANSFORM_STRUCTURAL_DECISION_POLICIES_V0");
assert.ok(policyStart >= 0, "missing structural decision policy manifest");
const policyEnd = transformModel.indexOf("];", policyStart);
assert.ok(policyEnd > policyStart, "unterminated structural decision policy manifest");
const policyBody = transformModel.slice(policyStart, policyEnd);
const policyCalls = callBodies(policyBody, "TransformStructuralDecisionPolicyV0::new(");
const policies = [
  ...policyBody.matchAll(
    /TransformStructuralDecisionPolicyV0::new\(\s*TransformPassKind::([A-Za-z0-9]+),\s*TransformStructuralDecisionClassV0::([A-Za-z0-9]+)/gu,
  ),
].map((match) => ({ pass: match[1]!, className: match[2]! }));

assert.deepEqual(
  policies.map((policy) => policy.pass).toSorted(),
  structuralHandlers.map((handler) => handler.pass).toSorted(),
  "every structural handler must have exactly one decision policy",
);
const classCounts = Object.fromEntries(
  ["FactConsuming", "StaticExact", "ObligationDischarge", "NonRemovalRewrite"].map((className) => [
    className,
    policies.filter((policy) => policy.className === className).length,
  ]),
);
assert.deepEqual(classCounts, {
  FactConsuming: 4,
  StaticExact: 8,
  ObligationDischarge: 2,
  NonRemovalRewrite: 7,
});
const factConsumingPolicies = policyCalls.filter((call) =>
  call.includes("TransformStructuralDecisionClassV0::FactConsuming"),
);
assert.equal(factConsumingPolicies.length, 4);
for (const policy of factConsumingPolicies) {
  assert.ok(
    policy.includes("required_precision: FactPrecision::Conservative"),
    "each fact-consuming policy must declare a conservative floor",
  );
}

const reachabilityConsumers = structuralHandlers.filter((handler) => {
  const body = blockBody(transformExecutor, `fn ${handler.run}`);
  return body.includes(".reachability()");
});
const reachabilityCallCount = reachabilityConsumers.reduce(
  (total, handler) =>
    total + blockBody(transformExecutor, `fn ${handler.run}`).split(".reachability()").length - 1,
  0,
);
assert.equal(reachabilityConsumers.length, 4);
assert.equal(reachabilityCallCount, 9);
for (const consumer of reachabilityConsumers) {
  const policy = policies.find((entry) => entry.pass === consumer.pass);
  assert.equal(policy?.className, "FactConsuming", `${consumer.pass} must declare a biting floor`);
  const body = blockBody(transformExecutor, `fn ${consumer.run}`);
  assert.ok(
    body.indexOf("input.precision_blocker()") >= 0 &&
      body.indexOf("input.precision_blocker()") < body.indexOf(".reachability()"),
    `${consumer.pass} must enforce its floor before consuming reachability`,
  );
}
assert.ok(
  topLevelEnumVariants(transformModel, "TransformBlockedReasonV0").includes("PrecisionBelowFloor"),
);

process.stdout.write(
  `${JSON.stringify(
    {
      schemaVersion: "0",
      product: "omena-transform.precision-floor",
      factPrecisionVariants,
      classValueVariantCount: classValueVariants.length,
      mappedClassValueVariantCount: mappedClassValueVariants.length,
      unmappedClosedCurrencyVariantCount:
        classValueVariants.length - mappedClassValueVariants.length,
      precisionAxisTypes,
      typedProducerValueDomains: [...typedProducerValueDomains].toSorted(),
      typedAxisProducerCount: executableManifest.producerGateArms.length,
      precisionConsumerCrateCount: precisionConsumerCrates.length,
      analysisPrecisionConstructorCount: analysisPrecisionConstructors.length,
      sourceDiagnosticArgumentSiteCount: sourceDiagnosticArgumentSites.length,
      precisionEmissionPointCount: discoveredPrecisionEmissionPoints.length,
      productionAxisAssignmentCount: analysisPrecisionAxisAssignments.length,
      typedJustifiedAxisAssignmentCount: typedJustifiedAxisAssignments.length,
      derivedAxisAssignmentCount: derivedAxisAssignments.length,
      literalConstantAxisAssignmentCount: literalAxisAssignments.length,
      stringKeyedPrecisionDerivationCount: stringKeyedDerivations.length,
      destructiveConsumerSensitivityArms: destructiveConsumerSensitivityArms.length,
      literalFixtureGateSensitivityArms: literalFixtureGateAxes.size,
      producerToClosedGateAxisArms: executableManifest.producerGateArms.length,
      disclosedPrecisionLabelDropCount: precisionLabelDrops.length,
      executableDifferentialObservationCount: executableManifest.observations.length,
      executablePrecisionFixtureCount: executableManifest.fixtures.length,
      independentlyRederivedObservationCount: 1,
      registeredSourceMutationProbeCount: precisionAuthority.mutationProbes.length,
      differentialSweepRowCount: precisionSweepRows.length,
      differentialSweepChangedRowCount: precisionSweepRows.filter((row) => row.before !== row.after)
        .length,
      differentialSweepRevertedRowCount: precisionSweepRows.filter(
        (row) => row.disposition === "reverted",
      ).length,
      belowFloorCauseClasses: ["heuristicReachability", "unknownReachability"],
      structuralPassCount: structuralHandlers.length,
      structuralDecisionClassCounts: classCounts,
      reachabilityConsumerCount: reachabilityConsumers.length,
      reachabilityCallCount,
      complete: true,
    },
    null,
    2,
  )}\n`,
);
