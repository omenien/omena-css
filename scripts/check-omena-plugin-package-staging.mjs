#!/usr/bin/env node
import assert from "node:assert/strict";
import { checkPostcssStages } from "./lib/postcss-stage-check.mjs";
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdtempSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { currentPlatformPackage } from "./omena-napi-host-packages.mjs";

const repoRoot = process.cwd();
const workspaceRequire = createRequire(import.meta.url);
const tempRoot = mkdtempSync(path.join(os.tmpdir(), "omena-plugin-package-staging-"));
const stageRoot = path.join(tempRoot, "stage");
const packRoot = path.join(tempRoot, "packs");
const consumerRoot = path.join(tempRoot, "consumer");
const consumerRequire = createRequire(path.join(consumerRoot, "index.cjs"));

const PACKAGES = [
  {
    name: "@omena/css-build-adapter",
    dir: "css-build-adapter",
    exports: [
      "createOmenaBuildState",
      "rebuildAndCache",
      "runOmenaBuild",
      "resolveOmenaModuleDeclaration",
      "composeOmenaSourceMaps",
    ],
    requiredFiles: [
      "semantic-minify-pass-ids.json",
      "bundler-host-contract.generated.d.ts",
      "runtime-bridge.cjs",
    ],
  },
  {
    name: "@omena/typescript-content-mapper",
    requiredFiles: ["host-css.d.ts", "host-text.d.ts", "host-bytes.d.ts"],
    dir: "typescript-content-mapper",
    exports: [],
  },
  {
    name: "@omena/vite-plugin",
    requiredFiles: ["resource-views.cjs", "entry-usage.cjs"],
    dir: "vite-plugin",
    exports: ["omenaCss"],
  },
  {
    name: "@omena/postcss-plugin",
    dir: "postcss-plugin",
    exports: ["omenaPostcss"],
  },
];

try {
  mkdirSync(packRoot, { recursive: true });
  mkdirSync(consumerRoot, { recursive: true });

  const workspaceVersion = readWorkspaceVersion();
  run(process.execPath, ["./scripts/finalize-omena-plugin-pkgs.mjs", "--out", stageRoot], {
    cwd: repoRoot,
  });

  const tarballs = [];
  for (const packageSpec of PACKAGES) {
    const packageRoot = path.join(stageRoot, packageSpec.dir);
    const manifestPath = path.join(packageRoot, "package.json");
    assert.ok(existsSync(manifestPath), `staged package must include ${manifestPath}`);
    assert.ok(
      existsSync(path.join(packageRoot, "README.md")),
      `staged package must include README.md for ${packageSpec.name}`,
    );
    for (const requiredFile of packageSpec.requiredFiles ?? []) {
      assert.ok(
        existsSync(path.join(packageRoot, requiredFile)),
        `staged package must include ${requiredFile} for ${packageSpec.name}`,
      );
    }

    const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
    assert.equal(manifest.name, packageSpec.name);
    assert.equal(manifest.version, workspaceVersion);
    assert.equal(manifest.private, undefined, `${packageSpec.name} must not be private`);
    assert.equal(manifest.publishConfig?.access, "public");
    assertNoWorkspaceProtocol(packageSpec.name, manifest.dependencies);
    assertNoWorkspaceProtocol(packageSpec.name, manifest.peerDependencies);
    assertNoWorkspaceProtocol(packageSpec.name, manifest.optionalDependencies);

    const packed = run("npm", ["pack", "--json", "--pack-destination", packRoot], {
      cwd: packageRoot,
    });
    const packReport = JSON.parse(packed.stdout);
    const fileName = packReport[0]?.filename;
    assert.ok(fileName, `npm pack must report a tarball for ${packageSpec.name}`);
    const packedFiles = new Set(packReport[0]?.files?.map((file) => file.path) ?? []);
    assert.ok(
      packedFiles.has("README.md"),
      `npm pack must include README.md for ${packageSpec.name}`,
    );
    for (const requiredFile of packageSpec.requiredFiles ?? []) {
      assert.ok(
        packedFiles.has(requiredFile),
        `npm pack must include ${requiredFile} for ${packageSpec.name}`,
      );
    }
    const tarball = path.join(packRoot, fileName);
    assert.ok(existsSync(tarball), `npm pack must write ${tarball}`);
    tarballs.push(tarball);
  }

  // Exercise the actual host packages on this platform. A registry fallback
  // carrying the same version number must never qualify a local candidate.
  const nativeRoot = path.join(repoRoot, "rust/crates/omena-napi/pkg");
  const host = currentPlatformPackage();
  const platformRoot = path.join(nativeRoot, "npm", host.dir);
  const native = JSON.parse(readFileSync(path.join(platformRoot, "package.json"), "utf8"));
  assert.equal(native.name, host.name);
  assert.equal(native.main, host.nodeFile);
  assert.deepEqual(native.os, host.os);
  assert.deepEqual(native.cpu, host.cpu);
  assert.deepEqual(native.libc, host.libc);
  for (const dir of [nativeRoot, platformRoot]) {
    const [{ filename, version }] = JSON.parse(
      run("npm", ["pack", "--json", "--pack-destination", packRoot], { cwd: dir }).stdout,
    );
    assert.equal(version, workspaceVersion);
    tarballs.push(path.join(packRoot, filename));
  }
  // Vite's published peer range for Sass is still 1.x. The workspace's
  // separate Sass 2 test cannot stand in for a clean supported install.
  tarballs.push("sass@1.108.2", "less@" + workspaceRequire("less").version.join("."));
  for (const name of ["vite", "typescript"]) {
    const { version } = workspaceRequire(name + "/package.json");
    tarballs.push(name + "@" + version);
  }
  writeFileSync(
    path.join(consumerRoot, "package.json"),
    `${JSON.stringify({ private: true, type: "commonjs" }, null, 2)}\n`,
  );
  run("npm", ["install", "--ignore-scripts", "--no-audit", "--package-lock=false", ...tarballs], {
    cwd: consumerRoot,
  });

  for (const packageSpec of PACKAGES) {
    const imported = requireFromConsumer(packageSpec.name);
    for (const exportName of packageSpec.exports) {
      assert.equal(
        typeof imported[exportName],
        "function",
        `${packageSpec.name} must expose function export ${exportName}`,
      );
    }
  }

  // Verify the actual export map and files from the isolated install.
  // The three host subpaths are type-only and consumed by the tsc gate below.
  const mapper = "@omena/typescript-content-mapper";
  const adapter = "@omena/css-build-adapter";
  const installedRoot = realpathSync(path.join(consumerRoot, "node_modules"));
  for (const spec of PACKAGES) {
    const dir = realpathSync(path.dirname(consumerRequire.resolve(spec.name)));
    assert.equal(dir, path.join(installedRoot, spec.name), spec.name);
    const installed = JSON.parse(readFileSync(path.join(dir, "package.json"), "utf8"));
    assert.equal(installed.version, workspaceVersion);
    for (const [key, branch] of Object.entries(installed.exports)) {
      const name = key === "." ? spec.name : spec.name + key.slice(1);
      const files = typeof branch === "string" ? { default: branch } : branch;
      for (const [condition, target] of Object.entries(files)) {
        assert.ok(["types", "default"].includes(condition), "unverified export condition " + name);
        const file = path.resolve(dir, target);
        assert.ok(file.startsWith(dir + path.sep) && realpathSync(file) === file, file);
        assert.deepEqual(
          readFileSync(file),
          readFileSync(path.join(stageRoot, spec.dir, target)),
          name,
        );
        if (condition === "default")
          assert.equal(realpathSync(consumerRequire.resolve(name)), file, name);
      }
      if (!files.default)
        assert.throws(() => consumerRequire.resolve(name), {
          code: "ERR_PACKAGE_PATH_NOT_EXPORTED",
        });
    }
    assert.throws(() => consumerRequire.resolve(spec.name + "/internal"), {
      code: "ERR_PACKAGE_PATH_NOT_EXPORTED",
    });
  }
  assert.equal(consumerRequire(mapper + "/package.json").version, workspaceVersion);
  assert.equal(consumerRequire(mapper + "/index.cjs"), consumerRequire(mapper));
  const bridge = consumerRequire(adapter + "/runtime-bridge");
  assert.equal(typeof bridge.resolveOmenaNapiBinding, "function");
  assert.throws(() => consumerRequire.resolve(adapter + "/runtime-bridge.cjs"), {
    code: "ERR_PACKAGE_PATH_NOT_EXPORTED",
  });
  console.log(
    "Installed plugin entry points, runtime bridge, mapper subpaths and private path refusals ok",
  );
  const installedBinary = consumerRequire.resolve(native.name);
  assert.ok(
    installedBinary.startsWith(consumerRoot + path.sep) ||
      installedBinary.startsWith(realpathSync(consumerRoot) + path.sep),
  );
  assert.ok(
    readFileSync(installedBinary).equals(readFileSync(path.join(platformRoot, native.main))),
  );
  consumerRequire("@omena/napi");
  assert.ok(
    consumerRequire.cache[installedBinary],
    "The installed native loader did not use the candidate.",
  );
  await checkPostcssStages(
    realpathSync(consumerRoot),
    consumerRequire.resolve("@omena/postcss-plugin"),
  );
  const { runModuleConsumerGate } = await import("./check-vite-plugin-hmr.mjs");
  await runModuleConsumerGate(realpathSync(consumerRoot));
  console.log(
    `Omena plugin package staging ok: ${PACKAGES.map(({ name }) => `${name}@${workspaceVersion}`).join(", ")}`,
  );
} finally {
  rmSync(tempRoot, { recursive: true, force: true });
}

function readWorkspaceVersion() {
  const workspaceCargoToml = readFileSync(path.join(repoRoot, "rust", "Cargo.toml"), "utf8");
  const versionMatch = workspaceCargoToml.match(
    /\[workspace\.package\][\s\S]*?\bversion\s*=\s*"([^"]+)"/,
  );
  assert.ok(versionMatch, "workspace package version must be present in rust/Cargo.toml");
  return versionMatch[1];
}

function assertNoWorkspaceProtocol(packageName, dependencies) {
  if (!dependencies) return;
  for (const [dependencyName, range] of Object.entries(dependencies)) {
    assert.equal(
      typeof range === "string" && range.startsWith("workspace:"),
      false,
      `${packageName} dependency ${dependencyName} must not use ${range}`,
    );
  }
}

function requireFromConsumer(packageName) {
  const requireScript = [
    `const imported = require(${JSON.stringify(packageName)});`,
    `console.log(JSON.stringify(Object.keys(imported).sort()));`,
  ].join("\n");
  run(process.execPath, ["-e", requireScript], { cwd: consumerRoot });
  return consumerRequire(packageName);
}

function run(command, args, options = {}) {
  // Node on Windows cannot launch npm.cmd with execFile. Run the npm
  // entrypoint bundled with the selected Node, preserving literal argv.
  const useCli = process.platform === "win32" && command === "npm";
  const child = spawnSync(
    useCli ? process.execPath : command,
    useCli
      ? [path.join(path.dirname(process.execPath), "node_modules/npm/bin/npm-cli.js"), ...args]
      : args,
    {
      cwd: options.cwd ?? repoRoot,
      encoding: "utf8",
      env: { ...process.env, ...options.env },
    },
  );
  if (child.status !== 0) {
    throw new Error(
      [
        `Command failed: ${command} ${args.join(" ")}`,
        `cwd: ${options.cwd ?? repoRoot}`,
        `status: ${child.status}`,
        `stdout:\n${child.stdout}`,
        `stderr:\n${child.stderr}`,
      ].join("\n"),
    );
  }
  return child;
}
