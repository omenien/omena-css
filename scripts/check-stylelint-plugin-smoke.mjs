import { scopedOutputWriter } from "../packages/check-orchestrator/src/evidence/writer-runner.ts";
import assert from "node:assert/strict";
import { tmpdir } from "node:os";
import { resolveOmenaNapiBinding } from "../packages/css-build-adapter/runtime-bridge.cjs";
import fs from "node:fs";
import path from "node:path";
import stylelint from "stylelint";

const REPO_ROOT = process.cwd();
const WORKSPACE_ROOT = path.join(REPO_ROOT, "test/_fixtures/stylelint-plugin-smoke");
const STYLE_FILE_PATHS = [
  path.join(WORKSPACE_ROOT, "src/App.module.css"),
  path.join(WORKSPACE_ROOT, "src/ComposesMissingModule.module.css"),
  path.join(WORKSPACE_ROOT, "src/ComposesMissingSelector.module.css"),
  path.join(WORKSPACE_ROOT, "src/ValueMissingModule.module.css"),
  path.join(WORKSPACE_ROOT, "src/ValueMissingImported.module.css"),
  path.join(WORKSPACE_ROOT, "src/KeyframesMissing.module.css"),
  path.join(WORKSPACE_ROOT, "src/CustomPropertyMissing.module.css"),
  path.join(WORKSPACE_ROOT, "src/SassSymbolMissing.module.scss"),
];
const PLUGIN_NAME = "@omena/stylelint-plugin";

async function main() {
  assertNoLegacyDiagnosticFallback();
  await assertRecommendedStylelintBridge();
  await assertOmenaQueryStyleDiagnosticsAdapter();
  await assertCurrentSassWorkspace();
}

function assertNoLegacyDiagnosticFallback() {
  const sharedSource = fs.readFileSync(
    path.join(REPO_ROOT, "packages/stylelint-plugin/lib/_shared.cjs"),
    "utf8",
  );
  for (const forbidden of [
    ["read", "StyleCheckReport"].join(""),
    ["STYLE", "CHECK", "REPORT", "CACHE"].join("_"),
    ["check", "workspace"].join(":"),
    ["OMENA", "STYLELINT", "QUERY", "BACKEND"].join("_"),
  ]) {
    if (sharedSource.includes(forbidden)) {
      throw new Error(`Stylelint plugin must not retain legacy diagnostic fallback: ${forbidden}`);
    }
  }
}

async function assertRecommendedStylelintBridge() {
  const result = await stylelint.lint({
    files: STYLE_FILE_PATHS,
    configBasedir: REPO_ROOT,
    config: {
      extends: [`${PLUGIN_NAME}/recommended`],
      customSyntax: "postcss-scss",
      rules: {
        "omena/unused-selector": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-composed-module": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-composed-selector": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-value-module": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-imported-value": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-keyframes": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-custom-property": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-sass-symbol": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
      },
    },
  });

  const warningsByFile = new Map(
    result.results.map((fileResult) => [
      path.basename(fileResult.source ?? ""),
      fileResult.warnings,
    ]),
  );

  assertSingleWarning(
    warningsByFile.get("App.module.css"),
    "Selector '.ghost' is declared but never used.",
  );
  assertSingleWarning(
    warningsByFile.get("ComposesMissingModule.module.css"),
    "Cannot resolve composed CSS Module './Missing.module.css'.",
  );
  assertSingleWarning(
    warningsByFile.get("ComposesMissingSelector.module.css"),
    "Selector '.base' not found in composed module './Base.module.css'.",
  );
  assertSingleWarning(
    warningsByFile.get("ValueMissingModule.module.css"),
    "Cannot resolve imported @value module './MissingTokens.module.css'.",
  );
  assertSingleWarning(
    warningsByFile.get("ValueMissingImported.module.css"),
    "@value 'primary' not found in './Tokens.module.css'.",
  );
  assertSingleWarning(
    warningsByFile.get("KeyframesMissing.module.css"),
    "@keyframes 'fade' not found in this file.",
  );
  assertSingleWarning(
    warningsByFile.get("CustomPropertyMissing.module.css"),
    "CSS custom property '--missing' not found in indexed style tokens.",
  );
  assertSingleWarning(
    warningsByFile.get("SassSymbolMissing.module.scss"),
    "Sass variable '$missing' not found in the visible Sass module graph.",
  );
  assertSingleWarning(
    warningsByFile.get("SassSymbolMissing.module.scss"),
    "Sass mixin '@mixin absent' not found in the visible Sass module graph.",
  );
}

async function assertOmenaQueryStyleDiagnosticsAdapter() {
  const result = await stylelint.lint({
    files: [
      path.join(WORKSPACE_ROOT, "src/App.module.css"),
      path.join(WORKSPACE_ROOT, "src/ComposesMissingModule.module.css"),
      path.join(WORKSPACE_ROOT, "src/ComposesMissingSelector.module.css"),
      path.join(WORKSPACE_ROOT, "src/ValueMissingModule.module.css"),
      path.join(WORKSPACE_ROOT, "src/ValueMissingImported.module.css"),
      path.join(WORKSPACE_ROOT, "src/CustomPropertyMissing.module.css"),
      path.join(WORKSPACE_ROOT, "src/KeyframesMissing.module.css"),
      path.join(WORKSPACE_ROOT, "src/SassSymbolMissing.module.scss"),
    ],
    configBasedir: REPO_ROOT,
    config: {
      customSyntax: "postcss-scss",
      plugins: [PLUGIN_NAME],
      rules: {
        "omena/unused-selector": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-composed-module": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-composed-selector": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-value-module": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-imported-value": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-custom-property": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-keyframes": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
        "omena/missing-sass-symbol": [
          true,
          {
            workspaceRoot: WORKSPACE_ROOT,
          },
        ],
      },
    },
  });
  const warningsByFile = new Map(
    result.results.map((fileResult) => [
      path.basename(fileResult.source ?? ""),
      fileResult.warnings,
    ]),
  );
  assertSingleWarning(
    warningsByFile.get("App.module.css"),
    "Selector '.ghost' is declared but never used.",
  );
  assertSingleWarning(
    warningsByFile.get("ComposesMissingModule.module.css"),
    "Cannot resolve composed CSS Module './Missing.module.css'.",
  );
  assertSingleWarning(
    warningsByFile.get("ComposesMissingSelector.module.css"),
    "Selector '.base' not found in composed module './Base.module.css'.",
  );
  assertSingleWarning(
    warningsByFile.get("ValueMissingModule.module.css"),
    "Cannot resolve imported @value module './MissingTokens.module.css'.",
  );
  assertSingleWarning(
    warningsByFile.get("ValueMissingImported.module.css"),
    "@value 'primary' not found in './Tokens.module.css'.",
  );
  assertSingleWarning(
    warningsByFile.get("CustomPropertyMissing.module.css"),
    "CSS custom property '--missing' not found in indexed style tokens.",
  );
  assertSingleWarning(
    warningsByFile.get("KeyframesMissing.module.css"),
    "@keyframes 'fade' not found in this file.",
  );
  assertSingleWarning(
    warningsByFile.get("SassSymbolMissing.module.scss"),
    "Sass variable '$missing' not found",
  );
  assertSingleWarning(
    warningsByFile.get("SassSymbolMissing.module.scss"),
    "Sass mixin '@mixin absent' not found",
  );
}

async function assertCurrentSassWorkspace() {
  // All generated files and the relative alias belong to one private directory.
  const parent = fs.realpathSync(fs.mkdtempSync(path.join(tmpdir(), "omena-stylelint-sass-")));
  try {
    const root = path.join(parent, "workspace");
    fs.mkdirSync(root);
    const stage = scopedOutputWriter(root);
    const target = path.join(root, "App.module.scss");
    const packageRoot = path.join(root, "node_modules", "kit");
    fs.mkdirSync(packageRoot, { recursive: true });
    const dependency = path.join(packageRoot, "_tokens.scss");
    const text = '/*🚀*/ @use "kit/tokens" as t; .a { color: t.$live }';
    stage(target, ".disk {color:$ghost}");
    stage(path.join(root, "omena.toml"), "extends = 'base.json'");
    stage(path.join(root, "base.json"), JSON.stringify({ sass: { loadPaths: ["node_modules"] } }));
    const lint = async () => {
      const result = await stylelint.lint({
        code: text,
        codeFilename: target,
        configBasedir: REPO_ROOT,
        config: {
          plugins: [PLUGIN_NAME],
          customSyntax: "postcss-scss",
          rules: { "omena/missing-sass-symbol": [true, { workspaceRoot: root }] },
        },
      });
      return result.results[0].warnings.map(({ rule, line, column, endLine, endColumn }) => [
        rule,
        line,
        column,
        endLine,
        endColumn,
      ]);
    };
    // The same lint process sees an edit and an undo with identical stat keys.
    const stamp = new Date(1_700_000_000_000);
    for (const key of ["live", "lost", "live"]) {
      stage(dependency, "$" + key + ":red;");
      fs.utimesSync(dependency, stamp, stamp);
      const start = text.indexOf("$live") + 1;
      assert.deepEqual(
        await lint(),
        key === "lost" ? [["omena/missing-sass-symbol", 1, start, 1, start + 5]] : [],
      );
    }
    const native = resolveOmenaNapiBinding({
      predicate: (api) => typeof api.readLocalStyleDiagnostics === "function",
    });
    if (native) {
      const source = { stylePath: target, styleSource: text };
      const read = (...others) =>
        native.readLocalStyleDiagnostics({
          workspaceRoot: root,
          targetPath: target,
          sources: [source, ...others],
          sourceDocuments: [],
        });
      const shadow = read({ stylePath: dependency, styleSource: "$lost:red;" });
      assert.equal(shadow.targetPath, target);
      assert.deepEqual(
        shadow.diagnostics.map((d) => d.code),
        ["missingSassSymbol"],
      );
      const workspaceRoot = path.join(parent, "logical");
      fs.symlinkSync("workspace", workspaceRoot, "dir");
      assert.equal(fs.realpathSync(workspaceRoot), root);
      const logical = (file) => path.join(workspaceRoot, path.relative(root, file));
      const targetPath = logical(target);
      for (const key of ["live", "edit"]) {
        const report = native.readLocalStyleDiagnostics({
          workspaceRoot,
          targetPath,
          sources: [
            { stylePath: targetPath, styleSource: text.replace("$live", "$" + key) },
            { stylePath: logical(dependency), styleSource: "$edit:blue;" },
          ],
          sourceDocuments: [],
        });
        assert.equal(report.targetPath, targetPath);
        assert.equal(
          report.diagnostics.some((d) => d.code === "missingSassSymbol"),
          key === "live",
        );
      }
      stage(path.join(root, "base.module.css"), ".base{color:red}");
      stage(path.join(root, "tokens.module.css"), "@value brand:blue;");
      for (const [name, value, expected] of [
        ["base", "brand", []],
        ["ghost", "brand", ["missingComposedSelector"]],
        ["base", "lost", ["missingImportedValue"]],
      ]) {
        const styleSource = `@value ${value} from "./tokens.module.css";.card{composes:${name} from "./base.module.css";color:${value}}`;
        const report = native.readLocalStyleDiagnostics({
          workspaceRoot: root,
          targetPath: target,
          sources: [{ stylePath: target, styleSource }],
          sourceDocuments: [],
        });
        assert.deepEqual(
          report.diagnostics.filter((d) => d.code.startsWith("missing")).map((d) => d.code),
          expected,
        );
      }
      assert.throws(() => read(source), /ambiguous or out-of-workspace/);
      assert.throws(
        () => read({ stylePath: path.resolve(root, "..", "outside.scss"), styleSource: "" }),
        /ambiguous or out-of-workspace/,
      );
    }
  } finally {
    fs.rmSync(parent, { recursive: true, force: true });
  }
}

function assertSingleWarning(warnings, expectedText) {
  if (!warnings) {
    throw new Error(`Missing stylelint result for expected warning '${expectedText}'.`);
  }
  if (!warnings.some((warning) => warning.text.includes(expectedText))) {
    throw new Error(
      `Expected warning '${expectedText}', got ${warnings.map((warning) => warning.text).join(" | ")}`,
    );
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
