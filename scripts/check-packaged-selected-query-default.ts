import { resolveScanSurfaceForScanner } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest";
import { execFileSync } from "node:child_process";
import path from "node:path";
import {
  resolveLspServerRuntimeSelection,
  resolveOmenaLspServerPath,
} from "../client/src/lsp-server-runtime-config";

const evidenceScanSurface = resolveScanSurfaceForScanner(import.meta.url);

const repoRoot = process.cwd();
const vsixFiles = evidenceScanSurface
  .readdirSync(repoRoot)
  .filter((file) => file.endsWith(".vsix"));
if (vsixFiles.length !== 1) {
  throw new Error(`Expected exactly one VSIX in ${repoRoot}, found ${vsixFiles.length}`);
}

const vsixFile = vsixFiles[0]!;
const vsixPath = path.join(repoRoot, vsixFile);
const entries = readVsixEntries(vsixPath);
const platformDir = `${process.platform}-${process.arch}`;
const omenaLspServerBinaryName =
  process.platform === "win32" ? "omena-lsp-server.exe" : "omena-lsp-server";
const minimumOmenaLspServerTargets = Number.parseInt(
  process.env.OMENA_PACKAGED_LSP_SERVER_MIN_TARGETS ?? "1",
  10,
);
const requiredOmenaLspServerPlatforms = (
  process.env.OMENA_PACKAGED_LSP_SERVER_REQUIRED_PLATFORMS ?? ""
)
  .split(",")
  .map((value) => value.trim())
  .filter(Boolean);

if (!Number.isInteger(minimumOmenaLspServerTargets) || minimumOmenaLspServerTargets < 1) {
  throw new Error(
    `OMENA_PACKAGED_LSP_SERVER_MIN_TARGETS must be a positive integer, got ${process.env.OMENA_PACKAGED_LSP_SERVER_MIN_TARGETS}`,
  );
}

for (const entry of [
  "extension/package.json",
  "extension/dist/client/extension.js",
  `extension/dist/bin/${platformDir}/${omenaLspServerBinaryName}`,
]) {
  assertEntry(entries, entry);
}

const omenaLspServerTargets = readPackagedOmenaLspServerTargets(entries);
if (omenaLspServerTargets.length < minimumOmenaLspServerTargets) {
  throw new Error(
    `Expected at least ${minimumOmenaLspServerTargets} packaged omena-lsp-server target(s), found ${omenaLspServerTargets.length}: ${omenaLspServerTargets.join(", ")}`,
  );
}

for (const platform of requiredOmenaLspServerPlatforms) {
  if (!omenaLspServerTargets.some((target) => target.startsWith(`${platform}-`))) {
    throw new Error(
      `VSIX is missing packaged omena-lsp-server for required platform ${platform}; found ${omenaLspServerTargets.join(", ")}`,
    );
  }
}

for (const entry of entries) {
  if (/^extension\/dist\/bin\/[^/]+\/engine-shadow-runner(?:\.exe)?$/u.test(entry)) {
    throw new Error(`VSIX unexpectedly bundles retired legacy shadow runner: ${entry}`);
  }
  if (/^extension\/dist\/bin\/[^/]+\/tsgo(?:\.exe)?$/u.test(entry)) {
    throw new Error(
      `VSIX unexpectedly bundles external tsgo binary (superseded by in-process tsrs): ${entry}`,
    );
  }
  if (/^extension\/dist\/bin\/[^/]+\/lib(?:\.[^/]+)?\.d\.ts$/u.test(entry)) {
    throw new Error(
      `VSIX unexpectedly bundles external TypeScript lib.*.d.ts files (embedded in tsrs_vfs): ${entry}`,
    );
  }
}

for (const prefix of [
  "extension/rust/",
  "extension/client/",
  "extension/dist/server/",
  "extension/test/",
  "extension/scripts/",
  "extension/server/engine-host-node/",
  "extension/server/lsp-server/",
  "extension/.runner-artifacts/",
]) {
  assertNoPrefix(entries, prefix);
}

const packagedRoot = path.join(path.parse(repoRoot).root, "extension");
const fileExists = (filePath: string): boolean => {
  const relative = path.relative(packagedRoot, filePath);
  if (relative.startsWith("..") || path.isAbsolute(relative)) return false;
  return entries.has(`extension/${toPosixPath(relative)}`);
};
const packagedEnv = { OMENA_PROJECT_ROOT: packagedRoot } as NodeJS.ProcessEnv;

const packagedOmenaLspServerPath = resolveOmenaLspServerPath(packagedRoot, packagedEnv, fileExists);
if (!packagedOmenaLspServerPath || !fileExists(packagedOmenaLspServerPath)) {
  throw new Error(
    `VSIX file set did not satisfy packaged omena-lsp-server detection: ${
      packagedOmenaLspServerPath ?? "null"
    }`,
  );
}
const packagedLspRuntime = resolveLspServerRuntimeSelection(
  "auto",
  packagedRoot,
  packagedEnv,
  fileExists,
);
if (
  packagedLspRuntime.runtime !== "omena-lsp-server" ||
  packagedLspRuntime.command !== packagedOmenaLspServerPath
) {
  throw new Error(
    `Expected packaged auto LSP runtime to use ${packagedOmenaLspServerPath}, got ${JSON.stringify(
      packagedLspRuntime,
    )}`,
  );
}

console.log(
  `Packaged single-binary runtime default ok: ${vsixFile} -> lsp=${packagedLspRuntime.runtime} (in-process tsrs) lspTargets=${omenaLspServerTargets.join(",")}`,
);

function readVsixEntries(filePath: string): ReadonlySet<string> {
  const output = execFileSync("unzip", ["-Z1", filePath], {
    cwd: repoRoot,
    encoding: "utf8",
  });
  return new Set(output.split(/\r?\n/u).filter(Boolean));
}

function readPackagedOmenaLspServerTargets(vsixEntries: ReadonlySet<string>): readonly string[] {
  const targetDirs = new Set<string>();
  for (const entry of vsixEntries) {
    const match = /^extension\/dist\/bin\/([^/]+)\/omena-lsp-server(?:\.exe)?$/u.exec(entry);
    if (match) targetDirs.add(match[1]!);
  }
  return [...targetDirs].toSorted();
}

function assertEntry(vsixEntries: ReadonlySet<string>, entry: string): void {
  if (!vsixEntries.has(entry)) {
    throw new Error(`VSIX is missing required entry: ${entry}`);
  }
}

function assertNoPrefix(vsixEntries: ReadonlySet<string>, prefix: string): void {
  const match = [...vsixEntries].find((entry) => entry.startsWith(prefix));
  if (match) {
    throw new Error(`VSIX unexpectedly includes checkout-only entry: ${match}`);
  }
}

function toPosixPath(filePath: string): string {
  return filePath.split(path.sep).join("/");
}
