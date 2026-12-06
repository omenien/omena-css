import { spawnSync } from "node:child_process";
import { existsSync, realpathSync } from "node:fs";
import path from "node:path";
import { listLocalWorkspaceCorpusFiles } from "./oss-corpus-local-workspace-files";

export interface RunOmenaCliCheckerOptions {
  readonly stdout: (message: string) => void;
  readonly stderr: (message: string) => void;
  readonly cwd?: () => string;
  readonly listWorkspaceFiles?: (workspaceRoot: string) => readonly string[];
}

interface OmenaCliLintFindingV0 {
  readonly filePath?: string;
  readonly ruleId?: string;
  readonly severity?: string;
  readonly range?: unknown;
  readonly message?: string;
}

interface OmenaCliLintReportEnvelopeV0 {
  readonly payload?: {
    readonly workspaceRoot?: string;
    readonly tiers?: readonly {
      readonly findings?: readonly OmenaCliLintFindingV0[];
    }[];
  };
}

const STYLE_EXTENSIONS = new Set([".css", ".scss", ".sass", ".less"]);
const SOURCE_EXTENSIONS = new Set([
  ".ts",
  ".tsx",
  ".mts",
  ".cts",
  ".js",
  ".jsx",
  ".mjs",
  ".cjs",
  ".vue",
  ".svelte",
  ".astro",
  ".html",
]);

function isInsideRepoRoot(repoRoot: string, candidatePath: string): boolean {
  if (!existsSync(candidatePath)) return false;
  const canonicalRepo = realpathSync.native(path.resolve(repoRoot));
  const canonicalCandidate = realpathSync.native(path.resolve(candidatePath));
  const relative = path.relative(canonicalRepo, canonicalCandidate);
  return relative !== ".." && !relative.startsWith(`..${path.sep}`) && !path.isAbsolute(relative);
}

function classifyWorkspaceFiles(
  repoRoot: string,
  workspaceRoot: string,
  findings: readonly { readonly filePath: string }[],
  listWorkspaceFiles?: (workspaceRoot: string) => readonly string[],
): {
  readonly sourceFiles: readonly string[];
  readonly styleFiles: readonly string[];
} {
  const candidates = isInsideRepoRoot(repoRoot, workspaceRoot)
    ? listLocalWorkspaceCorpusFiles(repoRoot, workspaceRoot)
    : [
        ...new Set([
          ...(listWorkspaceFiles ? listWorkspaceFiles(workspaceRoot) : []),
          ...findings.map((finding) => finding.filePath).filter(Boolean),
        ]),
      ];
  const sourceFiles: string[] = [];
  const styleFiles: string[] = [];
  for (const filePath of candidates) {
    const extension = path.extname(filePath).toLowerCase();
    if (STYLE_EXTENSIONS.has(extension)) {
      styleFiles.push(filePath);
    } else if (SOURCE_EXTENSIONS.has(extension)) {
      sourceFiles.push(filePath);
    }
  }
  sourceFiles.sort();
  styleFiles.sort();
  return { sourceFiles, styleFiles };
}

function resolveOmenaCliInvocation(repoRoot: string): {
  readonly command: string;
  readonly args: readonly string[];
} {
  const executable = process.platform === "win32" ? "omena.exe" : "omena";
  for (const candidate of [
    process.env.OMENA_CLI_BIN?.trim(),
    path.join(repoRoot, "rust/target/release", executable),
    path.join(repoRoot, "rust/target/debug", executable),
  ]) {
    if (candidate && existsSync(candidate)) {
      return { command: candidate, args: [] };
    }
  }
  return {
    command: "cargo",
    args: [
      "run",
      "--quiet",
      "--manifest-path",
      path.join(repoRoot, "rust/Cargo.toml"),
      "-p",
      "omena-cli",
      "--",
    ],
  };
}

export async function runCheckerCli(
  argv: readonly string[],
  options: RunOmenaCliCheckerOptions,
): Promise<number> {
  const repoRoot = options.cwd ? options.cwd() : process.cwd();
  const targetDir = argv[0] ?? repoRoot;
  const invocation = resolveOmenaCliInvocation(repoRoot);
  const result = spawnSync(invocation.command, [...invocation.args, "lint", targetDir, "--json"], {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.stderr) options.stderr(result.stderr);
  if (result.error) throw result.error;
  const exitCode = result.status ?? 1;
  if (exitCode !== 0 || !result.stdout) {
    if (result.stdout) options.stdout(result.stdout);
    return exitCode;
  }

  let parsed: OmenaCliLintReportEnvelopeV0;
  try {
    parsed = JSON.parse(result.stdout) as OmenaCliLintReportEnvelopeV0;
  } catch {
    options.stdout(result.stdout);
    return exitCode;
  }

  const workspaceRoot = parsed.payload?.workspaceRoot ?? path.resolve(repoRoot, targetDir);
  const findings = (parsed.payload?.tiers ?? []).flatMap((tier) =>
    (tier.findings ?? []).map((finding) => ({
      code: finding.ruleId ?? "",
      severity: finding.severity ?? "warning",
      message: finding.message ?? "",
      filePath: finding.filePath ?? "",
      range: finding.range ?? null,
    })),
  );
  const { sourceFiles, styleFiles } = classifyWorkspaceFiles(
    repoRoot,
    workspaceRoot,
    findings,
    options.listWorkspaceFiles,
  );
  const warnings = findings.filter(
    (finding) => finding.severity === "warning" || finding.severity === "error",
  ).length;
  const hints = findings.filter(
    (finding) =>
      finding.severity === "hint" ||
      finding.severity === "information" ||
      finding.severity === "info",
  ).length;

  options.stdout(
    `${JSON.stringify(
      {
        schemaVersion: "1",
        tool: "omena/checker",
        workspaceRoot,
        sourceFiles,
        styleFiles,
        summary: {
          warnings,
          hints,
          total: findings.length,
        },
        findings,
      },
      null,
      2,
    )}\n`,
  );
  return 0;
}
