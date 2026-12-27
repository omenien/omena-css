#!/usr/bin/env node
// Post-step for `build:omena-napi`.
//
// `napi build ... -o rust/crates/omena-napi/pkg` emits the loader (index.js),
// types (index.d.ts), and the current platform binary into pkg/. This script
// stamps the publish manifests from the crate-train version and prepares the
// standard optional native-package layout:
//
//   @omena/napi                  -> JS loader + types, optionalDependencies
//   @omena/napi-linux-x64-gnu    -> index.linux-x64-gnu.node
//   @omena/napi-linux-arm64-gnu  -> index.linux-arm64-gnu.node
//   @omena/napi-darwin-x64       -> index.darwin-x64.node
//   @omena/napi-darwin-arm64     -> index.darwin-arm64.node
//   @omena/napi-win32-x64-msvc   -> index.win32-x64-msvc.node
//
// Idempotent: safe to re-run after each matrix artifact download.
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { scopedOutputWriter } from "../packages/check-orchestrator/src/evidence/writer-runner.ts";

import { nativePackageVersion } from "./lib/native-package-version.mjs";

const repoRoot = path.resolve(import.meta.dirname, "..");
const pkgDir = path.join(repoRoot, "rust", "crates", "omena-napi", "pkg");
const pkgJsonPath = path.join(pkgDir, "package.json");
const loaderPath = path.join(pkgDir, "index.js");
const platformRoot = path.join(pkgDir, "npm");

const MAIN_PACKAGE_NAME = "@omena/napi";
const REPOSITORY_URL = "https://github.com/omenien/omena-css";
const DESCRIPTION = "Node native bindings for the Omena CSS parser and transform checks";
const NODE_ENGINE = ">=26";

const PLATFORM_PACKAGES = [
  {
    name: "@omena/napi-linux-x64-gnu",
    dir: "napi-linux-x64-gnu",
    nodeFile: "index.linux-x64-gnu.node",
    target: "x86_64-unknown-linux-gnu",
    os: ["linux"],
    cpu: ["x64"],
    libc: ["glibc"],
  },
  {
    name: "@omena/napi-linux-arm64-gnu",
    dir: "napi-linux-arm64-gnu",
    nodeFile: "index.linux-arm64-gnu.node",
    target: "aarch64-unknown-linux-gnu",
    os: ["linux"],
    cpu: ["arm64"],
    libc: ["glibc"],
  },
  {
    name: "@omena/napi-darwin-x64",
    dir: "napi-darwin-x64",
    nodeFile: "index.darwin-x64.node",
    target: "x86_64-apple-darwin",
    os: ["darwin"],
    cpu: ["x64"],
  },
  {
    name: "@omena/napi-darwin-arm64",
    dir: "napi-darwin-arm64",
    nodeFile: "index.darwin-arm64.node",
    target: "aarch64-apple-darwin",
    os: ["darwin"],
    cpu: ["arm64"],
  },
  {
    name: "@omena/napi-win32-x64-msvc",
    dir: "napi-win32-x64-msvc",
    nodeFile: "index.win32-x64-msvc.node",
    target: "x86_64-pc-windows-msvc",
    os: ["win32"],
    cpu: ["x64"],
  },
];

if (!existsSync(pkgDir)) {
  throw new Error(`Missing ${pkgDir}; run \`napi build ... -o pkg\` (build:omena-napi) first`);
}

if (!existsSync(loaderPath)) {
  throw new Error(`Missing ${loaderPath}; run \`napi build --platform ...\` first`);
}

const workspaceVersion = nativePackageVersion(repoRoot);
rewriteLoader(workspaceVersion);
installModuleContract();
writeMainPackageJson(workspaceVersion);
const preparedPackages = writePlatformPackages(workspaceVersion);

console.log(
  [
    `Finalized ${path.relative(repoRoot, pkgJsonPath)}: ${MAIN_PACKAGE_NAME}@${workspaceVersion}`,
    `Prepared native packages: ${preparedPackages.length ? preparedPackages.join(", ") : "(none)"}`,
  ].join("\n"),
);

// Keep the napi-rs platform selection and static requires. Check the
// manifest of the chosen sidecar before Node initializes it. A later
// finalization after assembling the platform matrix must be idempotent.
function rewriteLoader(expectedVersion) {
  const original = readFileSync(loaderPath, "utf8");
  const expected = expectedVersion.split("+")[0];
  const checks = [
    ...original.matchAll(/__napiStripBuildMetadata\(bindingPackageVersion\) !== '([^']+)'/gu),
  ];
  if (
    !checks.length ||
    checks.some((m) => m[1] !== expected) ||
    original.includes("css-module-explainer")
  ) {
    throw new Error(
      "Generated napi-rs loader uses the wrong package identity. Rebuild @omena/napi.",
    );
  }
  let next = original;
  for (const { name } of PLATFORM_PACKAGES) {
    const load = `const binding = require('${name}')`;
    const check = `if (require('${name}/package.json').version !== require('./package.json').version) throw new Error('Native binding package version mismatch for ${name}')`;
    const pos = next.indexOf(load);
    if (pos < 0 || next.lastIndexOf(load) !== pos)
      throw new Error("Unexpected native loader for " + name);
    const indent = next.slice(next.lastIndexOf("\n", pos) + 1, pos);
    if (indent.trim()) throw new Error("Unexpected native loader statement for " + name);
    const guarded = check + "\n" + indent + load;
    if (!next.includes(guarded)) next = next.replace(load, guarded);
  }
  if (next !== original) writeFileSync(loaderPath, next, "utf8");
}

// Matrix assembly can run more than once. Always replace, never layer, the
// declarations and JS bridge. Only a generated loader for the new native ABI
// may advertise these operations.
function installModuleContract() {
  const types = path.join(path.dirname(loaderPath), "index.d.ts");
  const marker = "// @omena/module-contract-v0";
  const loader = readFileSync(loaderPath, "utf8").split(marker)[0].trimEnd();
  const surface = readFileSync(types, "utf8").split(marker)[0].trimEnd();
  for (const name of [
    "nativePackageVersion",
    "readBundlerSourceRequests",
    "buildTargetWithPasses",
    "planModule",
    "replaceModuleInputs",
    "queryEntryModule",
  ]) {
    if (!surface.includes(name + "(")) throw new Error("Missing native module operation " + name);
  }
  const append = (file, base, parts) => {
    const next = [
      base,
      marker,
      ...parts.map((part) => readFileSync(path.join(repoRoot, part), "utf8").trimEnd()),
      "",
    ].join("\n");
    if (readFileSync(file, "utf8") !== next) scopedOutputWriter(pkgDir)(file, next);
  };
  append(types, surface, [
    "packages/css-build-adapter/bundler-host-contract.generated.d.ts",
    "scripts/lib/napi-module-compat.d.ts",
  ]);
  append(loaderPath, loader, ["scripts/lib/napi-module-compat.cjs"]);
}

function writeMainPackageJson(expectedVersion) {
  const pkg = {
    name: MAIN_PACKAGE_NAME,
    version: expectedVersion,
    description: DESCRIPTION,
    license: "MIT",
    repository: { type: "git", url: REPOSITORY_URL },
    main: "index.js",
    types: "index.d.ts",
    engines: { node: NODE_ENGINE },
    files: ["index.js", "index.d.ts"],
    optionalDependencies: Object.fromEntries(
      PLATFORM_PACKAGES.map((platformPackage) => [platformPackage.name, expectedVersion]),
    ),
    napi: {
      binaryName: "index",
      targets: PLATFORM_PACKAGES.map((platformPackage) => platformPackage.target),
    },
    publishConfig: { access: "public" },
  };

  writeFileSync(pkgJsonPath, `${JSON.stringify(pkg, null, 2)}\n`, "utf8");
}

function writePlatformPackages(expectedVersion) {
  rmSync(platformRoot, { recursive: true, force: true });
  mkdirSync(platformRoot, { recursive: true });

  const prepared = [];
  for (const platformPackage of PLATFORM_PACKAGES) {
    const sourceBinary = path.join(pkgDir, platformPackage.nodeFile);
    if (!existsSync(sourceBinary)) {
      continue;
    }

    const platformDir = path.join(platformRoot, platformPackage.dir);
    mkdirSync(platformDir, { recursive: true });
    copyFileSync(sourceBinary, path.join(platformDir, platformPackage.nodeFile));

    const pkg = {
      name: platformPackage.name,
      version: expectedVersion,
      description: `${DESCRIPTION} (${platformPackage.dir})`,
      license: "MIT",
      repository: { type: "git", url: REPOSITORY_URL },
      main: platformPackage.nodeFile,
      engines: { node: NODE_ENGINE },
      os: platformPackage.os,
      cpu: platformPackage.cpu,
      ...(platformPackage.libc ? { libc: platformPackage.libc } : {}),
      files: [platformPackage.nodeFile],
      publishConfig: { access: "public" },
    };

    writeFileSync(
      path.join(platformDir, "package.json"),
      `${JSON.stringify(pkg, null, 2)}\n`,
      "utf8",
    );
    prepared.push(platformPackage.name);
  }
  return prepared;
}
