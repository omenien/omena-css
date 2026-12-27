import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { nativePackageVersion } from "./lib/native-package-version.mjs";
import { nativeRustBuildEnv } from "./lib/native-rust-toolchain";
import { pnpmCliCommand } from "./lib/pnpm-cli";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const packageDir = path.join(repoRoot, "rust/crates/omena-napi/pkg");
const version = nativePackageVersion(repoRoot);
// napi-rs otherwise reads the unrelated editor extension package.json.
const env = nativeRustBuildEnv({ npm_new_version: version });
const loadCandidate = [
  "-e",
  "const addon = require(process.argv[1]); if (addon.nativePackageVersion() !== process.argv[2]) throw new Error('Stale native addon');",
  packageDir,
  version,
];

const prebuiltReuseRequested = process.env.OMENA_USE_PREBUILT_NAPI_ARTIFACT === "1";
let hasPrebuiltPackage = false;
if (prebuiltReuseRequested && existsSync(path.join(packageDir, "index.js"))) {
  try {
    const prebuiltCheckEnv = { ...env };
    delete prebuiltCheckEnv.NAPI_RS_NATIVE_LIBRARY_PATH;
    execFileSync(process.execPath, loadCandidate, {
      cwd: repoRoot,
      env: prebuiltCheckEnv,
      stdio: "ignore",
    });
    hasPrebuiltPackage = true;
  } catch {
    hasPrebuiltPackage = false;
  }
}

if (hasPrebuiltPackage) {
  console.log("Reusing prebuilt @omena/napi artifact from rust/crates/omena-napi/pkg");
} else {
  const buildCommand = pnpmCliCommand(
    [
      "exec",
      "napi",
      "build",
      "--manifest-path",
      "rust/crates/omena-napi/Cargo.toml",
      "--platform",
      "--js-package-name",
      "@omena/napi",
      "--release",
      "-o",
      "rust/crates/omena-napi/pkg",
    ],
    { env },
  );

  if (process.platform === "darwin") {
    const xcodeVersion = execFileSync("xcodebuild", ["-version"], {
      env,
      encoding: "utf8",
    })
      .trim()
      .replaceAll("\n", "; ");
    console.log(`Building @omena/napi with ${xcodeVersion}`);
  }

  execFileSync(buildCommand.executable, [...buildCommand.args], {
    cwd: repoRoot,
    env,
    stdio: "inherit",
  });

  execFileSync(process.execPath, ["./scripts/finalize-omena-napi-pkg.mjs"], {
    cwd: repoRoot,
    env,
    stdio: "inherit",
  });
}

// A successful linker exit is insufficient if dyld rejects the generated Mach-O image.
const loadVerificationEnv = { ...env };
delete loadVerificationEnv.NAPI_RS_NATIVE_LIBRARY_PATH;
execFileSync(process.execPath, loadCandidate, {
  cwd: repoRoot,
  env: loadVerificationEnv,
  stdio: "inherit",
});
console.log("Verified @omena/napi native module loading");
