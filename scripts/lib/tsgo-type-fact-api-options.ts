import { existsSync } from "node:fs";
import path from "node:path";
import type { APIOptions } from "@typescript/native-preview/unstable/async";

export function resolveTsgoBinaryPathForEnv(
  env: NodeJS.ProcessEnv = process.env,
  fileExists: (filePath: string) => boolean = existsSync,
): string {
  const configured = env.OMENA_TSGO_PATH?.trim();
  if (configured) {
    return configured;
  }
  const executable = process.platform === "win32" ? "tsgo.exe" : "tsgo";
  const distCandidate = path.join(
    process.cwd(),
    "dist/bin",
    `${process.platform}-${process.arch}`,
    executable,
  );
  if (fileExists(distCandidate)) {
    return distCandidate;
  }
  return path.join(process.cwd(), "node_modules/.bin", executable);
}

export function buildTsgoTypeFactApiOptions(
  workspaceRoot: string,
  env: NodeJS.ProcessEnv = process.env,
  fileExists: (filePath: string) => boolean = existsSync,
): APIOptions {
  const tsgoPath = resolveTsgoBinaryPathForEnv(env, fileExists);
  const options: APIOptions = { cwd: workspaceRoot };
  if (env.OMENA_TSGO_PATH || fileExists(tsgoPath)) {
    return { ...options, tsserverPath: tsgoPath };
  }
  return options;
}
