import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";

export interface RunOmenaCliCheckerOptions {
  readonly stdout: (message: string) => void;
  readonly stderr: (message: string) => void;
  readonly cwd?: () => string;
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
  if (result.stdout) options.stdout(result.stdout);
  if (result.stderr) options.stderr(result.stderr);
  if (result.error) throw result.error;
  return result.status ?? 1;
}
