import { execFileSync, spawnSync } from "node:child_process";
import { homedir } from "node:os";
import path from "node:path";

export const RUST_API_TOOLS = {
  "public-api": { version: "0.53.0", flag: "-V" },
  "semver-checks": { version: "0.52.0", flag: "--version" },
} as const;

type RustApiTool = keyof typeof RUST_API_TOOLS;

// A successful exit alone can be an older binary on PATH. Keep version-specific
// installs separate so historical API comparisons can still use their own pins.
export function ensureRustApiTool(repoRoot: string, subcommand: RustApiTool): string {
  const { version, flag } = RUST_API_TOOLS[subcommand];
  const crate = `cargo-${subcommand}`;
  const matches = (env: NodeJS.ProcessEnv): boolean => {
    const result = spawnSync("cargo", [subcommand, flag], {
      cwd: repoRoot,
      env,
      encoding: "utf8",
    });
    return result.status === 0 && result.stdout.trim() === `${crate} ${version}`;
  };
  if (matches(process.env)) return version;

  const root = path.join(homedir(), ".cache", "omena", "rust-api-tools", crate, version);
  const toolPath = [path.join(root, "bin"), process.env.PATH].filter(Boolean).join(path.delimiter);
  const env = { ...process.env, PATH: toolPath };
  if (!matches(env)) {
    execFileSync(
      "cargo",
      ["install", crate, "--version", `=${version}`, "--locked", "--root", root],
      {
        cwd: repoRoot,
        stdio: "inherit",
      },
    );
    if (!matches(env)) {
      throw new Error(`Expected ${crate} ${version} after installing it into ${root}`);
    }
  }
  process.env.PATH = toolPath;
  return version;
}
