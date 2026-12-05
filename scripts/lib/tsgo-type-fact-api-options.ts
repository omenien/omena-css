import { existsSync } from "node:fs";
import path from "node:path";
import type { APIOptions } from "typescript/async";

export function resolveTsgoBinaryPathForEnv(
  env: NodeJS.ProcessEnv = process.env,
  fileExists: (filePath: string) => boolean = existsSync,
): string {
  const configured = env.OMENA_TSGO_PATH?.trim() || env.OMENA_TSC_PATH?.trim();
  if (configured) {
    return configured;
  }
  const projectRoot = env.OMENA_PROJECT_ROOT?.trim() || process.cwd();
  const tsgoExecutable = process.platform === "win32" ? "tsgo.exe" : "tsgo";
  const distCandidate = path.join(
    projectRoot,
    "dist/bin",
    `${process.platform}-${process.arch}`,
    tsgoExecutable,
  );
  if (fileExists(distCandidate)) {
    return distCandidate;
  }
  const tscExecutable = process.platform === "win32" ? "tsc.exe" : "tsc";
  const binDir = path.join(projectRoot, "node_modules/.bin");
  const tscCandidate = path.join(binDir, tscExecutable);
  if (fileExists(tscCandidate)) {
    return tscCandidate;
  }
  const tsgoCandidate = path.join(binDir, tsgoExecutable);
  if (fileExists(tsgoCandidate)) {
    return tsgoCandidate;
  }
  return tscCandidate;
}

export function buildTsgoTypeFactApiOptions(
  workspaceRoot: string,
  env: NodeJS.ProcessEnv = process.env,
  fileExists: (filePath: string) => boolean = existsSync,
): APIOptions {
  const options: APIOptions = { cwd: workspaceRoot };
  const configured = env.OMENA_TSGO_PATH?.trim() || env.OMENA_TSC_PATH?.trim();
  if (configured) {
    return { ...options, tsserverPath: configured };
  }
  const resolved = resolveTsgoBinaryPathForEnv(env, fileExists);
  if (fileExists(resolved)) {
    return { ...options, tsserverPath: resolved };
  }
  return options;
}
