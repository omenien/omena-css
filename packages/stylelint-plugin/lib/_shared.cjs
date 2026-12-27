const path = require("node:path");
const fs = require("node:fs");
const { execFileSync } = require("node:child_process");
const {
  resolveOmenaCliInvocation: resolveSharedOmenaCliInvocation,
  resolveOmenaNapiBinding: resolveSharedOmenaNapiBinding,
  unwrapOmenaCliResponse,
} = require("../../css-build-adapter/runtime-bridge.cjs");

const STYLE_MODULE_FILE_PATTERN = /\.module\.(css|scss|less)$/;
const REPO_ROOT = path.resolve(__dirname, "../../../");
// A PostCSS result belongs to a single lint traversal. Share its diagnostics
// across rules only. A new traversal may observe new bytes, config or SIFs
// even when all file sizes and modification times are unchanged.
const traversalFindings = new WeakMap();
let resolvedNapiBinding;
const DIRECT_STYLE_DIAGNOSTIC_CODES = new Set([
  "missing-custom-property",
  "missing-keyframes",
  "missing-sass-symbol",
  "missing-composed-module",
  "missing-composed-selector",
  "missing-value-module",
  "missing-imported-value",
  "unused-selector",
]);
const OMENA_QUERY_STYLE_DIAGNOSTIC_CODE_MAP = new Map([
  ["missingCustomProperty", "missing-custom-property"],
  ["missingKeyframes", "missing-keyframes"],
  ["missingSassSymbol", "missing-sass-symbol"],
  ["missingComposedModule", "missing-composed-module"],
  ["missingComposedSelector", "missing-composed-selector"],
  ["missingValueModule", "missing-value-module"],
  ["missingImportedValue", "missing-imported-value"],
  ["unusedSelector", "unused-selector"],
]);

module.exports = {
  STYLE_MODULE_FILE_PATTERN,
  createFindingRule,
  getRuleOptions,
  offsetForRangePosition,
  runStyleChecks,
};

function createFindingRule({ stylelint, ruleName, code, possible = [true] }) {
  const ruleFunction = (primary, secondaryOptions = {}) => {
    return (root, result) => {
      const valid = stylelint.utils.validateOptions(result, ruleName, {
        actual: primary,
        possible,
      });
      if (!valid) return;

      const filePath = root.source?.input?.file;
      if (!filePath || !STYLE_MODULE_FILE_PATTERN.test(filePath)) return;
      const stringifier = result?.opts?.syntax?.stringify ?? result?.opts?.stringifier;
      const sourceText = stringifier ? root.toString(stringifier) : root.toString();

      const ruleOptions = getRuleOptions(filePath, secondaryOptions);
      const findings = runStyleChecks(filePath, ruleOptions, [code], sourceText, result);

      for (const finding of findings) {
        stylelint.utils.report({
          result,
          ruleName,
          message: finding.message,
          node: root,
          index: offsetForRangePosition(sourceText, finding.range.start),
          endIndex: offsetForRangePosition(sourceText, finding.range.end),
        });
      }
    };
  };

  return stylelint.createPlugin(ruleName, ruleFunction);
}

function getRuleOptions(filePath, secondaryOptions = {}) {
  return {
    workspaceRoot: resolveWorkspaceRoot(filePath, secondaryOptions.workspaceRoot),
    classnameTransform: secondaryOptions.classnameTransform ?? "asIs",
    pathAlias: secondaryOptions.pathAlias ?? {},
  };
}

function runStyleChecks(
  filePath,
  ruleOptions,
  includeCodes = ["unused-selector"],
  sourceText = undefined,
  traversal = undefined,
) {
  if (!canUseDirectStyleDiagnostics(includeCodes)) return [];
  const target = path.resolve(filePath);
  const workspaceRoot = path.resolve(ruleOptions.workspaceRoot);
  const cached = traversal && traversalFindings.get(traversal);
  let findings;
  if (
    cached &&
    cached.filePath === target &&
    cached.sourceText === sourceText &&
    cached.workspaceRoot === workspaceRoot
  ) {
    findings = cached.findings;
  } else {
    const { workspaceStylePaths, sourcePaths } = workspaceInputs(workspaceRoot, target);
    const binding = resolveOmenaNapiBinding();
    const report = binding
      ? readOmenaNapiStyleDiagnostics(
          binding,
          workspaceRoot,
          target,
          sourceText,
          workspaceStylePaths,
          sourcePaths,
        )
      : readOmenaCliStyleDiagnostics(
          target,
          ruleOptions,
          workspaceStylePaths,
          sourcePaths,
          sourceText,
        );
    findings = report.diagnostics.flatMap((diagnostic) => {
      const code = OMENA_QUERY_STYLE_DIAGNOSTIC_CODE_MAP.get(diagnostic.code);
      return code
        ? [
            {
              filePath: target,
              code,
              category: "style",
              severity: "warning",
              range: diagnostic.range,
              message: diagnostic.message,
            },
          ]
        : [];
    });
    if (traversal) {
      traversalFindings.set(traversal, { filePath: target, sourceText, workspaceRoot, findings });
    }
  }
  const includeCodeSet = new Set(includeCodes);
  return findings.filter((finding) => includeCodeSet.has(finding.code));
}

function canUseDirectStyleDiagnostics(includeCodes) {
  if (!includeCodes.every((code) => DIRECT_STYLE_DIAGNOSTIC_CODES.has(code))) return false;
  return true;
}

function readOmenaNapiStyleDiagnostics(
  binding,
  workspaceRoot,
  filePath,
  sourceText,
  workspaceStylePaths,
  workspaceSourceDocumentPaths,
) {
  const targetSource =
    typeof sourceText === "string" ? sourceText : fs.readFileSync(filePath, "utf8");
  const styleSources = [
    { stylePath: filePath, styleSource: targetSource },
    ...workspaceStylePaths.map((stylePath) => ({
      stylePath,
      styleSource: fs.readFileSync(stylePath, "utf8"),
    })),
  ];
  const sourceDocuments = workspaceSourceDocumentPaths.map((sourcePath) => ({
    sourcePath,
    sourceSource: fs.readFileSync(sourcePath, "utf8"),
  }));
  return binding.readLocalStyleDiagnostics({
    workspaceRoot,
    targetPath: filePath,
    sources: styleSources,
    sourceDocuments,
  });
}

function resolveOmenaNapiBinding() {
  if (resolvedNapiBinding !== undefined) return resolvedNapiBinding;
  resolvedNapiBinding = resolveSharedOmenaNapiBinding({
    repoRoot: REPO_ROOT,
    predicate: (binding) => typeof binding.readLocalStyleDiagnostics === "function",
  });
  return resolvedNapiBinding;
}

function readOmenaCliStyleDiagnostics(
  filePath,
  ruleOptions,
  workspaceStylePaths,
  workspaceSourceDocumentPaths,
  sourceText = undefined,
) {
  const invocation = resolveOmenaCliInvocation();
  if (!invocation) {
    throw new Error("Unable to find omena CLI. Set OMENA_CLI_BIN to a built omena-cli binary.");
  }

  const args = [
    ...invocation.args,
    "style-diagnostics",
    filePath,
    "--workspace-root",
    ruleOptions.workspaceRoot,
    "--json",
  ];
  if (typeof sourceText === "string") {
    args.push("--stdin");
  }
  for (const sourcePath of workspaceStylePaths) {
    args.push("--source", sourcePath);
  }
  for (const sourceDocumentPath of workspaceSourceDocumentPaths) {
    args.push("--source-document", sourceDocumentPath);
  }
  const stdout = execFileSync(invocation.command, args, {
    cwd: ruleOptions.workspaceRoot,
    encoding: "utf8",
    env: process.env,
    ...(typeof sourceText === "string" ? { input: sourceText } : {}),
  });
  return unwrapOmenaCliResponse(JSON.parse(stdout), "omena-cli.style-diagnostics");
}

function resolveOmenaCliInvocation() {
  return resolveSharedOmenaCliInvocation({ repoRoot: REPO_ROOT });
}

const skippedDirectories = new Set([
  ".git",
  "node_modules",
  "dist",
  "build",
  "coverage",
  ".next",
  "target",
  ".cache",
]);
function workspaceInputs(workspaceRoot, target) {
  const workspaceStylePaths = [];
  const sourcePaths = [];
  const pending = [workspaceRoot];
  while (pending.length) {
    const dir = pending.pop();
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const file = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        if (!skippedDirectories.has(entry.name)) pending.push(file);
      } else if (entry.isFile() && file !== target) {
        if (/\.(?:css|scss|sass|less)$/u.test(file)) workspaceStylePaths.push(file);
        else if (/\.(?:c|m)?(?:jsx?|tsx?)$/u.test(file)) sourcePaths.push(file);
      }
    }
  }
  return { workspaceStylePaths: workspaceStylePaths.sort(), sourcePaths: sourcePaths.sort() };
}

function resolveWorkspaceRoot(filePath, configuredRoot) {
  if (configuredRoot) return path.resolve(configuredRoot);
  return path.dirname(filePath);
}

function offsetForRangePosition(sourceText, position) {
  let line = 0;
  let offset = 0;

  while (line < position.line && offset < sourceText.length) {
    const nextNewline = sourceText.indexOf("\n", offset);
    if (nextNewline === -1) return sourceText.length;
    offset = nextNewline + 1;
    line += 1;
  }

  return Math.min(offset + position.character, sourceText.length);
}
