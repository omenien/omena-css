// Exercise the loader and declarations actually shipped by npm pack. This runs
// after both packages have been built. No registry or workspace resolution.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, realpathSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";

import { currentPlatformPackage } from "../omena-napi-host-packages.mjs";
import { scopedOutputWriter } from "../../packages/check-orchestrator/src/evidence/writer-runner.ts";

const repo = path.resolve(import.meta.dirname, "../..");
export function checkInstalledHosts() {
  const host = currentPlatformPackage();
  const native = path.join(repo, "rust/crates/omena-napi/pkg");
  const wasm = path.join(repo, "rust/crates/omena-wasm/pkg");
  const platform = path.join(native, "npm", host.dir);
  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "omena-module-hosts-")));
  const stage = scopedOutputWriter(root, { createOnly: true });
  const requireHere = createRequire(path.join(root, "index.cjs"));
  const run = (bin, args, cwd = root) => {
    try {
      return execFileSync(bin, args, {
        cwd,
        encoding: "utf8",
        stdio: ["ignore", "pipe", "inherit"],
      });
    } catch (error) {
      if (error.stdout) process.stderr.write(error.stdout);
      throw error;
    }
  };
  const npm = (args, cwd) => run("npm", args, cwd);

  try {
    const tarballs = [native, platform, wasm].map((dir) => {
      const [pack] = JSON.parse(
        npm(["pack", "--ignore-scripts", "--json", "--pack-destination", root], dir),
      );
      return path.join(root, pack.filename);
    });
    stage("package.json", JSON.stringify({ private: true, type: "module" }));
    npm([
      "install",
      "--offline",
      "--ignore-scripts",
      "--no-audit",
      "--no-fund",
      "--omit=optional",
      "--package-lock=false",
      ...tarballs,
    ]);
    for (const name of ["@omena/napi", "@omena/wasm", host.name]) {
      const installed = realpathSync(requireHere.resolve(name));
      assert.ok(installed.startsWith(path.join(root, "node_modules") + path.sep), installed);
    }
    const wPath = requireHere.resolve("@omena/wasm");
    for (const [dir, installedDir, files] of [
      [native, path.dirname(requireHere.resolve("@omena/napi")), ["index.d.ts", "index.js"]],
      [platform, path.dirname(requireHere.resolve(host.name)), [host.nodeFile]],
      [
        wasm,
        path.dirname(wPath),
        ["omena_wasm.js", "omena_wasm.d.ts", "omena_wasm_bg.js", "omena_wasm_bg.wasm"],
      ],
    ])
      for (const file of files) {
        assert.ok(
          readFileSync(path.join(dir, file)).equals(readFileSync(path.join(installedDir, file))),
          file,
        );
      }
    stage(
      "consumer.mts",
      `
import * as native from "@omena/napi";
import * as wasm from "@omena/wasm";
declare const plan: wasm.OmenaBundlerHostPlanRequestV0;
declare const input: native.OmenaBundlerHostModuleInputsV0;
declare const entry: native.OmenaBundlerHostEntryQueryV0;
declare const source: wasm.OmenaBundlerHostSourceRequestInputV0;
const n = new native.Workspace(".", "[]");
const w = new wasm.Workspace(".", []);
const proof: native.OmenaSdkModuleBuildResultV0 = n.queryEntryModule(entry).payload;
n.planModuleJson(JSON.stringify(plan));
for (const host of [n,w] as const) {
  const result: native.OmenaBundlerHostInputPlanV0 = host.planModule(plan);
  const snapshot: wasm.OmenaSdkSnapshotResponseV0 = host.replaceModuleInputs(input);
  // @ts-expect-error Unknown stage must not silently acquire a default
  host.planModule({styleSource:"",stylePath:""});
  // @ts-expect-error A file list cannot substitute for a resolution decision
  host.replaceModuleInputs({...input, decisions:["a.css"]});
  // @ts-expect-error A typed result must not allow arbitrary reads
  host.planModule(plan).untracked;
}
for (const host of [native,wasm] as const) {
  const names: native.OmenaBundlerHostSourceRequestsV0 = host.readBundlerSourceRequests(source);
  const out: wasm.EngineNapiConsumerBuildSummaryV0 = host.buildTargetWithPasses("",[],"",{},[],{},[]);
  // @ts-expect-error Source path is required even for a string literal
  host.readBundlerSourceRequests({source:""});
  // @ts-expect-error Passes require an ordered list
  host.buildTargetWithPasses("",[],"",{},true,{},[]);
}
`,
    );
    run(process.execPath, [
      path.join(repo, "node_modules/typescript/bin/tsc"),
      "--noEmit",
      "--strict",
      "--target",
      "es2024",
      "--module",
      "nodenext",
      "consumer.mts",
    ]);
    // A separate process owns the native handle so Windows can clean up the
    // installed addon as soon as it exits.
    stage(
      "probe.mjs",
      `import { verify } from ${JSON.stringify(import.meta.url)};import * as wasm from "@omena/wasm";import native from "@omena/napi";verify(native,wasm,import.meta.dirname);`,
    );
    run(process.execPath, ["probe.mjs"]);
    const wasmFile = path.join(path.dirname(wPath), "omena_wasm_bg.wasm");
    const bytes = readFileSync(wasmFile);
    const write = scopedOutputWriter(root);
    for (const fault of ["missing", "corrupt"]) {
      if (fault === "missing") rmSync(wasmFile);
      else write(wasmFile, "invalid-wasm");
      const result = spawnSync(
        process.execPath,
        ["--input-type=module", "-e", 'import "@omena/wasm";'],
        {
          cwd: root,
          encoding: "utf8",
        },
      );
      assert.ifError(result.error);
      assert.equal(result.status, 1, fault);
      assert.match(
        result.stderr,
        fault === "missing" ? /ERR_MODULE_NOT_FOUND|ENOENT/u : /CompileError|magic word/u,
      );
      console.log("Installed WASM rejected", fault);
    }
    write(wasmFile, bytes);
    run(process.execPath, ["probe.mjs"]);
    console.log(
      "Installed @omena/napi + @omena/wasm typed inputs, serialized compatibility, snapshot, target, CSS, map and literal keys ok",
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}
export function verify(n, w, root) {
  const stylePath = path.join(root, "a.module.css");
  const file = {
    stylePath,
    styleSource: ".__proto__{color:red}.button{color:green}:export{brand:lime}",
  };
  const entry = {
    sourcePath: path.join(root, "index.ts"),
    source: '/* 😀 */ import sheet from "./a.module.css" with {type:"css"}',
  };
  const plan = { ...file, preprocessed: false };
  const inputs = {
    stylePath,
    styleSources: [file],
    packageManifests: [],
    preprocessedCssPaths: [],
    environment: "client",
    conditions: [],
    decisions: [],
  };
  const ws = new n.Workspace(root, "[]"),
    old = new n.Workspace(root, "[]"),
    browser = new w.Workspace(root, []);
  try {
    const requests = n.readBundlerSourceRequests(entry);
    assert.deepEqual(requests, w.readBundlerSourceRequests(entry));
    assert.deepEqual(requests, JSON.parse(n.readBundlerSourceRequestsJson(JSON.stringify(entry))));
    assert.equal(requests.occurrences.length, 1);
    const occurrence = requests.occurrences[0];
    assert.equal(occurrence.kind, "stylesheet");
    assert.equal(
      Buffer.from(entry.source).subarray(occurrence.startByte, occurrence.endByte).toString(),
      "./a.module.css",
    );
    assert.deepEqual(ws.planModule(plan), browser.planModule(plan));
    assert.deepEqual(ws.planModule(plan), JSON.parse(old.planModuleJson(JSON.stringify(plan))));
    for (const host of [ws, browser]) {
      assert.throws(() => host.planModule({ ...plan, preprocessed: "false" }));
      assert.throws(() => host.replaceModuleInputs({ ...inputs, decisions: [stylePath] }));
    }
    const snap = ws.replaceModuleInputs(inputs);
    assert.deepEqual(snap, browser.replaceModuleInputs(inputs));
    assert.deepEqual(snap, JSON.parse(old.replaceModuleInputsJson(JSON.stringify(inputs))));
    const request = {
      snapshotId: snap.snapshotId,
      queryKind: "cssModuleBuild",
      input: { stylePath, view: "runtime", build: { linked: false, passIds: [] } },
    };
    const payload = ws.queryEntryModule({ entry, request });
    assert.deepEqual(
      payload,
      JSON.parse(old.queryEntryModuleJson(JSON.stringify({ entry, request }))),
    );
    const published = browser.query(request);
    assert.deepEqual(published, JSON.parse(ws.queryJson(JSON.stringify(request))));
    for (const result of [payload, published]) {
      const keys = result.payload.moduleInterface.classExports;
      assert.ok(Object.hasOwn(keys, "__proto__"));
      assert.equal(typeof keys.__proto__, "string");
      assert.equal(Object.getPrototypeOf(keys), Object.prototype);
      assert.equal(result.payload.moduleInterface.valueExports.brand, "lime");
    }
    const stale = { ...request, snapshotId: { value: snap.snapshotId.value + 1 } };
    assert.throws(() => ws.queryEntryModule({ entry, request: stale }));
    assert.throws(() => browser.query(stale));
    const args = [stylePath, [file], "chrome 144", {}, [], undefined, []];
    const result = n.buildTargetWithPasses(...args);
    assert.ok(result.execution.outputCss.includes("color:green"));
    assert.ok(result.sourceMapV3?.mappings);
    assert.deepEqual(result, w.buildTargetWithPasses(...args));
    assert.deepEqual(
      result,
      JSON.parse(
        n.buildTargetWithPassesJson(stylePath, JSON.stringify([file]), args[2], "{}", [], "", "[]"),
      ),
    );
  } finally {
    browser.free();
  }
}
