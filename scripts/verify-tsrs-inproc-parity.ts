import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, realpathSync } from "node:fs";
import path from "node:path";

interface TsrsCliOutput {
  readonly providerId: string;
  readonly engineFingerprint: string;
  readonly typeFactEntries: readonly {
    readonly filePath: string;
    readonly expressionId: string;
    readonly resolvedType: {
      readonly kind: string;
      readonly values: readonly string[];
    };
  }[];
  readonly spanTypeFactEntries: readonly {
    readonly filePath: string;
    readonly expressionId: string;
    readonly outcome: string;
    readonly reason: string;
    readonly spanExact: boolean;
    readonly nonNullishMemberCount: number;
    readonly resolvedMemberCount: number;
    readonly resolvedType: {
      readonly kind: string;
      readonly values: readonly string[];
    };
  }[];
}

const repoRoot = process.cwd();
const binaryName = process.platform === "win32" ? "omena-lsp-inproc.exe" : "omena-lsp-inproc";
const binaryPath = process.env.OMENA_LSP_INPROC_PATH
  ? path.resolve(repoRoot, process.env.OMENA_LSP_INPROC_PATH)
  : path.join(repoRoot, "rust", "inproc-host", "target", "release", binaryName);

if (!existsSync(binaryPath)) {
  throw new Error(
    `Missing ${binaryPath}; build with: cargo +1.100.0 build --release --manifest-path rust/inproc-host/Cargo.toml -p omena-lsp-inproc`,
  );
}

function invokeTsrs(payload: Record<string, unknown>): TsrsCliOutput {
  const startedAt = performance.now();
  const result = spawnSync(binaryPath, ["--collect-type-facts-json"], {
    cwd: repoRoot,
    input: JSON.stringify(payload),
    encoding: "utf8",
  });
  if (result.error) {
    throw result.error;
  }
  assert.equal(
    result.status,
    0,
    `omena-lsp-inproc --collect-type-facts-json failed (status=${result.status}):\n${result.stderr}`,
  );
  const parsed = JSON.parse(result.stdout) as TsrsCliOutput;
  assert.equal(parsed.providerId, "tsrs-inproc");
  const elapsedMs = Math.round(performance.now() - startedAt);
  return Object.assign(parsed, { elapsedMs });
}

function lastUtf16Span(
  source: string,
  needle: string,
): { startPosition: number; endPosition: number } {
  const index = source.lastIndexOf(needle);
  assert.ok(index >= 0, `Could not locate needle ${JSON.stringify(needle)}`);
  return { startPosition: index, endPosition: index + needle.length };
}

const fixturesRoot = path.join(repoRoot, "test", "_fixtures", "type-fact-backend-parity");

// 1. literal-union + 5 exact-span shapes
const literalWs = realpathSync(path.join(fixturesRoot, "literal-union"));
const literalFile = path.join(literalWs, "src", "App.ts");
const literalSource = readFileSync(literalFile, "utf8");
const literalOut = invokeTsrs({
  workspaceRoot: literalWs,
  configPath: path.join(literalWs, "tsconfig.json"),
  targets: [
    {
      filePath: literalFile,
      expressionId: "literal-union:variant",
      position: lastUtf16Span(literalSource, "variant").startPosition,
    },
  ],
  spanTargets: [
    {
      filePath: literalFile,
      expressionId: "call",
      ...lastUtf16Span(literalSource, "pickTone()"),
    },
    {
      filePath: literalFile,
      expressionId: "computed",
      ...lastUtf16Span(literalSource, "themeByKey[themeKey]"),
    },
    {
      filePath: literalFile,
      expressionId: "nested-template",
      ...lastUtf16Span(literalSource, "`nested-${nestedVariant}` as const"),
    },
    {
      filePath: literalFile,
      expressionId: "arithmetic",
      ...lastUtf16Span(literalSource, '"arithmetic-" + variant'),
    },
    {
      filePath: literalFile,
      expressionId: "logical",
      ...lastUtf16Span(literalSource, "enabled && logicalTone()"),
    },
  ],
});

assert.deepEqual(literalOut.typeFactEntries[0]?.resolvedType.values, [
  "button-primary",
  "button-secondary",
]);
const byId = new Map(literalOut.spanTypeFactEntries.map((entry) => [entry.expressionId, entry]));
assert.deepEqual(byId.get("call")?.resolvedType.values, ["call-primary", "call-secondary"]);
assert.deepEqual(byId.get("computed")?.resolvedType.values, ["computed-alpha", "computed-beta"]);
assert.deepEqual(byId.get("nested-template")?.resolvedType.values, [
  "nested-large-strong",
  "nested-small-soft",
]);
assert.equal(byId.get("arithmetic")?.outcome, "refused");
assert.equal(byId.get("arithmetic")?.reason, "nonExactDomain");
assert.equal(byId.get("logical")?.outcome, "refused");
assert.equal(byId.get("logical")?.reason, "nonExactUnionMember");
assert.equal(byId.get("logical")?.nonNullishMemberCount, 2);
assert.equal(byId.get("logical")?.resolvedMemberCount, 1);

// 2. path-alias
const aliasWs = realpathSync(path.join(fixturesRoot, "path-alias"));
const aliasFile = path.join(aliasWs, "src", "App.ts");
const aliasSource = readFileSync(aliasFile, "utf8");
const aliasOut = invokeTsrs({
  workspaceRoot: aliasWs,
  configPath: path.join(aliasWs, "tsconfig.json"),
  targets: [
    {
      filePath: aliasFile,
      expressionId: "path-alias:buttonClass",
      position: lastUtf16Span(aliasSource, "buttonClass").startPosition,
    },
  ],
});
assert.deepEqual(aliasOut.typeFactEntries[0]?.resolvedType.values, [
  "button-primary",
  "button-secondary",
]);

// 3. non-ascii-exact-span (UTF-16 offsets following Korean + Unicode arrow)
const nonAsciiWs = realpathSync(path.join(fixturesRoot, "non-ascii-exact-span"));
const nonAsciiFile = path.join(nonAsciiWs, "src", "App.ts");
const nonAsciiSource = readFileSync(nonAsciiFile, "utf8");
const nonAsciiOut = invokeTsrs({
  workspaceRoot: nonAsciiWs,
  configPath: path.join(nonAsciiWs, "tsconfig.json"),
  spanTargets: [
    {
      filePath: nonAsciiFile,
      expressionId: "non-ascii:tone",
      ...lastUtf16Span(nonAsciiSource, "tone"),
    },
  ],
});
assert.equal(nonAsciiOut.spanTypeFactEntries[0]?.spanExact, true);
assert.deepEqual(nonAsciiOut.spanTypeFactEntries[0]?.resolvedType.values, [
  "card-large",
  "card-small",
]);

// 4. composite (10-member template-literal union)
const compositeWs = realpathSync(path.join(fixturesRoot, "composite"));
const compositeFile = path.join(compositeWs, "src", "App.ts");
const compositeSource = readFileSync(compositeFile, "utf8");
const compositeOut = invokeTsrs({
  workspaceRoot: compositeWs,
  configPath: path.join(compositeWs, "tsconfig.json"),
  targets: [
    {
      filePath: compositeFile,
      expressionId: "composite:className",
      position: lastUtf16Span(compositeSource, "className").startPosition,
    },
  ],
});
assert.equal(compositeOut.typeFactEntries[0]?.resolvedType.values.length, 10);
assert.equal(compositeOut.typeFactEntries[0]?.resolvedType.values[0], "btn-a-active");
assert.equal(compositeOut.typeFactEntries[0]?.resolvedType.values[9], "btn-j-active");

process.stdout.write(
  `${JSON.stringify(
    {
      schemaVersion: "0",
      product: "omena.tsrs-inproc-parity",
      providerId: literalOut.providerId,
      engineFingerprint: literalOut.engineFingerprint,
      fixturesVerified: [
        "literal-union",
        "literal-union:exact-span(5)",
        "path-alias",
        "non-ascii-exact-span",
        "composite(10)",
      ],
      parityStatus: "exact",
    },
    null,
    2,
  )}\n`,
);
