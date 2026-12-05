import { spawnSync } from "node:child_process";
import { strict as assert } from "node:assert";

interface TransformContextSummaryV0 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly targetStylePath: string;
  readonly styleCount: number;
  readonly importInlineCount: number;
  readonly classNameRewriteCount: number;
  readonly cssModuleComposesResolutionCount: number;
  readonly cssModuleValueResolutionCount: number;
  readonly designTokenRouteCount: number;
  readonly reachableClassNameCount: number;
  readonly reachableKeyframeNameCount: number;
  readonly reachableValueNameCount: number;
  readonly reachableCustomPropertyNameCount: number;
  readonly context: {
    readonly reachableClassNames: readonly string[];
    readonly reachableKeyframeNames: readonly string[];
    readonly reachableValueNames: readonly string[];
    readonly reachableCustomPropertyNames: readonly string[];
    readonly scssModuleEvaluation?: {
      readonly evaluator: string;
      readonly productOutputSource?: string;
      readonly evaluatedCss: string;
      readonly nativeEditOutput?: string;
    } | null;
    readonly lessModuleEvaluation?: {
      readonly evaluator: string;
      readonly productOutputSource?: string;
      readonly evaluatedCss: string;
      readonly nativeEditOutput?: string;
    } | null;
    readonly importInlines: readonly {
      readonly importSource: string;
      readonly replacementCss: string;
    }[];
    readonly cssModuleComposesResolutions: readonly {
      readonly localClassName: string;
      readonly exportedClassNames: readonly string[];
    }[];
    readonly cssModuleValueResolutions: readonly {
      readonly localName: string;
      readonly resolvedValue: string;
    }[];
    readonly classNameRewrites: readonly {
      readonly originalName: string;
      readonly rewrittenName: string;
    }[];
    readonly designTokenRoutes: readonly {
      readonly tokenName: string;
      readonly routedValue: string;
    }[];
  };
  readonly readySurfaces: readonly string[];
}

const result = spawnSync(
  "cargo",
  [
    "run",
    "--quiet",
    "--manifest-path",
    "rust/Cargo.toml",
    "-p",
    "omena-diff-test",
    "--bin",
    "omena-query-harness",
    "--",
    "transform-context",
  ],
  {
    cwd: process.cwd(),
    encoding: "utf8",
    input: JSON.stringify({
      targetStylePath: "src/Button.module.css",
      styles: [
        {
          stylePath: "src/Button.module.css",
          styleSource:
            '@import "./tokens.css"; .button { composes: base utility; color: var(--brand); } .base { color: blue; } .button-primary { color: red; }',
        },
        {
          stylePath: "src/tokens.css",
          styleSource: ":root { --brand: red; }",
        },
        {
          stylePath: "src/values.module.css",
          styleSource: "@value primary: #fff; @value gap: 8px; @value alias: primary;",
        },
        {
          stylePath: "src/ValueButton.module.css",
          styleSource:
            '@value primary as brand, gap, alias from "./values.module.css"; .valueButton { color: brand; margin: gap; border-color: alias; }',
        },
      ],
    }),
    maxBuffer: 8 * 1024 * 1024,
  },
);

assert.equal(result.status, 0, result.stderr);
assert.equal(result.error, undefined);

const summary = JSON.parse(result.stdout) as TransformContextSummaryV0;

assert.equal(summary.schemaVersion, "0");
assert.equal(summary.product, "omena-query.transform-context");
assert.equal(summary.targetStylePath, "src/Button.module.css");
assert.equal(summary.styleCount, 4);
assert.equal(summary.importInlineCount, 1);
assert.equal(summary.classNameRewriteCount, 3);
assert.equal(summary.cssModuleComposesResolutionCount, 1);
assert.equal(summary.cssModuleValueResolutionCount, 0);
assert.equal(summary.designTokenRouteCount, 1);
assert.equal(summary.reachableClassNameCount, 0);
assert.equal(summary.reachableKeyframeNameCount, 0);
assert.equal(summary.reachableValueNameCount, 0);
assert.equal(summary.reachableCustomPropertyNameCount, 0);
assert.deepEqual(summary.context.reachableClassNames, []);
assert.deepEqual(summary.context.reachableKeyframeNames, []);
assert.deepEqual(summary.context.reachableValueNames, []);
assert.deepEqual(summary.context.reachableCustomPropertyNames, []);
assert.deepEqual(summary.context.importInlines, [
  {
    importSource: "./tokens.css",
    replacementCss: ":root { --brand: red; }",
  },
]);
assert.deepEqual(summary.context.cssModuleComposesResolutions, [
  {
    localClassName: "button",
    exportedClassNames: ["base", "button", "utility"],
  },
]);
assert.deepEqual(summary.context.cssModuleValueResolutions, []);
assertIncludesAll(
  summary.context.classNameRewrites.map((rewrite) => rewrite.originalName),
  ["button", "base", "button-primary"],
  "class rewrite originals",
);
const rewriteByOriginal = new Map(
  summary.context.classNameRewrites.map((rewrite) => [rewrite.originalName, rewrite.rewrittenName]),
);
for (const [originalName, sanitizedLocal] of [
  ["button", "button"],
  ["base", "base"],
  ["button-primary", "button-primary"],
] as const) {
  const rewrittenName = rewriteByOriginal.get(originalName);
  assert.ok(rewrittenName, `class rewrite output must include ${originalName}`);
  assert.match(
    rewrittenName,
    new RegExp(`^_[A-Za-z0-9_-]{6}_${sanitizedLocal}$`, "u"),
    `class rewrite output must carry a module-and-class digest for ${originalName}`,
  );
}
assert.equal(new Set(rewriteByOriginal.values()).size, rewriteByOriginal.size);
assert.deepEqual(summary.context.designTokenRoutes, [
  {
    tokenName: "--brand",
    routedValue: "red",
  },
]);
assertIncludesAll(
  summary.readySurfaces,
  [
    "transformContextProducer",
    "cssModuleClassRewriteProducer",
    "cssModuleComposesResolutionProducer",
    "designTokenRouteProducer",
    "transitiveImportInlineProducer",
  ],
  "transform context ready surfaces",
);

const valueContextResult = spawnSync(
  "cargo",
  [
    "run",
    "--quiet",
    "--manifest-path",
    "rust/Cargo.toml",
    "-p",
    "omena-diff-test",
    "--bin",
    "omena-query-harness",
    "--",
    "transform-context",
  ],
  {
    cwd: process.cwd(),
    encoding: "utf8",
    input: JSON.stringify({
      targetStylePath: "src/ValueButton.module.css",
      styles: [
        {
          stylePath: "src/values.module.css",
          styleSource: "@value primary: #fff; @value gap: 8px; @value alias: primary;",
        },
        {
          stylePath: "src/ValueButton.module.css",
          styleSource:
            '@value primary as brand, gap, alias from "./values.module.css"; .valueButton { color: brand; margin: gap; border-color: alias; }',
        },
      ],
    }),
    maxBuffer: 8 * 1024 * 1024,
  },
);

assert.equal(valueContextResult.status, 0, valueContextResult.stderr);
assert.equal(valueContextResult.error, undefined);

const valueContextSummary = JSON.parse(valueContextResult.stdout) as TransformContextSummaryV0;

assert.equal(valueContextSummary.product, "omena-query.transform-context");
assert.equal(valueContextSummary.targetStylePath, "src/ValueButton.module.css");
assert.equal(valueContextSummary.styleCount, 2);
assert.equal(valueContextSummary.cssModuleValueResolutionCount, 3);
assert.deepEqual(valueContextSummary.context.cssModuleValueResolutions, [
  { localName: "alias", resolvedValue: "#fff" },
  { localName: "brand", resolvedValue: "#fff" },
  { localName: "gap", resolvedValue: "8px" },
]);
assertIncludesAll(
  valueContextSummary.readySurfaces,
  ["cssModuleValueResolutionProducer"],
  "value transform context ready surfaces",
);

const stylesheetEvaluationContextResult = spawnSync(
  "cargo",
  [
    "run",
    "--quiet",
    "--manifest-path",
    "rust/Cargo.toml",
    "-p",
    "omena-diff-test",
    "--bin",
    "omena-query-harness",
    "--",
    "transform-context",
  ],
  {
    cwd: process.cwd(),
    encoding: "utf8",
    input: JSON.stringify({
      targetStylePath: "src/Button.module.scss",
      styles: [
        {
          stylePath: "src/Button.module.scss",
          styleSource: "$brand: red; .button { color: $brand; }",
        },
        {
          stylePath: "src/Button.module.less",
          styleSource: "@brand: blue; .button { color: @brand; }",
        },
      ],
    }),
    maxBuffer: 8 * 1024 * 1024,
  },
);

assert.equal(stylesheetEvaluationContextResult.status, 0, stylesheetEvaluationContextResult.stderr);
assert.equal(stylesheetEvaluationContextResult.error, undefined);

const stylesheetEvaluationContextSummary = JSON.parse(
  stylesheetEvaluationContextResult.stdout,
) as TransformContextSummaryV0;

assert.equal(stylesheetEvaluationContextSummary.product, "omena-query.transform-context");
assert.equal(stylesheetEvaluationContextSummary.targetStylePath, "src/Button.module.scss");
assert.equal(
  stylesheetEvaluationContextSummary.context.scssModuleEvaluation?.evaluator,
  "omena-query-static-scss-variable-evaluator",
);
assert.equal(
  stylesheetEvaluationContextSummary.context.scssModuleEvaluation?.productOutputSource,
  "nativeEditOutput",
);
assert.equal(
  stylesheetEvaluationContextSummary.context.scssModuleEvaluation?.evaluatedCss,
  " .button { color: red; }",
);
assert.equal(
  stylesheetEvaluationContextSummary.context.scssModuleEvaluation?.nativeEditOutput,
  " .button { color: red; }",
);
assert.equal(stylesheetEvaluationContextSummary.context.lessModuleEvaluation, null);
assertIncludesAll(
  stylesheetEvaluationContextSummary.readySurfaces,
  ["stylesheetModuleEvaluationProducer"],
  "stylesheet evaluation transform context ready surfaces",
);

const lessStylesheetEvaluationContextResult = spawnSync(
  "cargo",
  [
    "run",
    "--quiet",
    "--manifest-path",
    "rust/Cargo.toml",
    "-p",
    "omena-diff-test",
    "--bin",
    "omena-query-harness",
    "--",
    "transform-context",
  ],
  {
    cwd: process.cwd(),
    encoding: "utf8",
    input: JSON.stringify({
      targetStylePath: "src/Button.module.less",
      styles: [
        {
          stylePath: "src/Button.module.less",
          styleSource: "@brand: blue; @accent: @brand; .button { color: @accent; }",
        },
        {
          stylePath: "src/Button.module.scss",
          styleSource: "$brand: red; .button { color: $brand; }",
        },
      ],
    }),
    maxBuffer: 8 * 1024 * 1024,
  },
);

assert.equal(
  lessStylesheetEvaluationContextResult.status,
  0,
  lessStylesheetEvaluationContextResult.stderr,
);
assert.equal(lessStylesheetEvaluationContextResult.error, undefined);

const lessStylesheetEvaluationContextSummary = JSON.parse(
  lessStylesheetEvaluationContextResult.stdout,
) as TransformContextSummaryV0;

assert.equal(lessStylesheetEvaluationContextSummary.product, "omena-query.transform-context");
assert.equal(lessStylesheetEvaluationContextSummary.targetStylePath, "src/Button.module.less");
assert.equal(lessStylesheetEvaluationContextSummary.context.scssModuleEvaluation, null);
assert.equal(
  lessStylesheetEvaluationContextSummary.context.lessModuleEvaluation?.evaluator,
  "omena-query-static-less-variable-evaluator",
);
assert.equal(
  lessStylesheetEvaluationContextSummary.context.lessModuleEvaluation?.productOutputSource,
  "nativeEditOutput",
);
assert.equal(
  lessStylesheetEvaluationContextSummary.context.lessModuleEvaluation?.evaluatedCss,
  "  .button { color: blue; }",
);
assert.equal(
  lessStylesheetEvaluationContextSummary.context.lessModuleEvaluation?.nativeEditOutput,
  "  .button { color: blue; }",
);
assertIncludesAll(
  lessStylesheetEvaluationContextSummary.readySurfaces,
  ["stylesheetModuleEvaluationProducer"],
  "Less stylesheet evaluation transform context ready surfaces",
);

process.stdout.write(
  [
    "validated omena-query transform-context runtime:",
    `styles=${summary.styleCount}`,
    `imports=${summary.importInlineCount}`,
    `rewrites=${summary.classNameRewriteCount}`,
    `composes=${summary.cssModuleComposesResolutionCount}`,
    `values=${valueContextSummary.cssModuleValueResolutionCount}`,
    `stylesheetEval=${stylesheetEvaluationContextSummary.context.scssModuleEvaluation ? 1 : 0}`,
    `lessStylesheetEval=${lessStylesheetEvaluationContextSummary.context.lessModuleEvaluation ? 1 : 0}`,
    `reachableClasses=${summary.reachableClassNameCount}`,
  ].join(" "),
);
process.stdout.write("\n");

function assertIncludesAll(actual: readonly string[], expected: readonly string[], label: string) {
  for (const value of expected) {
    assert.ok(actual.includes(value), `${label} must include ${value}`);
  }
}
