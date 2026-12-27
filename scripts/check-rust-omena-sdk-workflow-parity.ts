import { resolveScanSurfaceForScanner } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest";
import { strict as assert } from "node:assert";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import {
  createMessageConnection,
  ResponseError,
  StreamMessageReader,
  StreamMessageWriter,
} from "vscode-jsonrpc/node";
import { nativeRustBuildEnv } from "./lib/native-rust-toolchain";

const evidenceScanSurface = resolveScanSurfaceForScanner(import.meta.url);

type Surface = "napi" | "wasm" | "cli" | "lsp";
type Workflow = "snapshot" | "query" | "diagnostics" | "build" | "explain";
type ErrorCase = "input" | "workspace" | "resolution" | "unsupported";

interface CoverageEntry {
  readonly workflow: Workflow;
  readonly surface: Surface;
  readonly status: "covered";
  readonly evidence: "native-addon" | "webassembly" | "process" | "lsp-stdio";
}

interface InputNormalizationEntry {
  readonly id: "empty-style-path";
  readonly surface: Surface;
  readonly status: "covered" | "not-applicable";
  readonly evidence?: CoverageEntry["evidence"];
  readonly reason?: string;
}

interface ErrorCoverageEntry {
  readonly errorCase: ErrorCase;
  readonly surface: Surface;
  readonly status: "covered";
  readonly evidence: CoverageEntry["evidence"];
}

interface ParityMatrix {
  readonly schemaVersion: "0";
  readonly product: "omena-sdk.workflow-parity-matrix";
  readonly workflows: readonly Workflow[];
  readonly surfaces: readonly Surface[];
  readonly errorCases: readonly ErrorCase[];
  readonly entries: readonly CoverageEntry[];
  readonly errorEntries: readonly ErrorCoverageEntry[];
  readonly inputNormalizationEntries: readonly InputNormalizationEntry[];
}

interface SurfaceResult {
  readonly workflows: Readonly<Record<Workflow, unknown>>;
  readonly errors: Readonly<Record<ErrorCase, unknown>>;
  readonly publicationSnapshotId?: unknown;
  readonly emptyPathNormalization?: unknown;
  readonly replacementEntries?: readonly { readonly adapter: string; readonly operation: string }[];
}

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const matrixPath = path.join(repoRoot, "rust/omena-sdk-workflow-parity-matrix.json");
const workDir = fs.mkdtempSync(path.join(os.tmpdir(), "omena-sdk-workflow-parity-"));
function selectTargetDir(root: string, override: string | undefined): string {
  return override === undefined
    ? path.join(root, "rust/target/sdk-workflow-parity")
    : path.resolve(root, override);
}
assert.equal(
  selectTargetDir(repoRoot, undefined),
  path.join(repoRoot, "rust/target/sdk-workflow-parity"),
);
assert.equal(selectTargetDir(repoRoot, "/owned/parity-target"), "/owned/parity-target");
assert.equal(
  selectTargetDir(repoRoot, "owned/parity-target"),
  path.join(repoRoot, "owned/parity-target"),
);
const targetDir = selectTargetDir(repoRoot, process.env.CARGO_TARGET_DIR);
// A nonexistent root has incomplete coverage and cannot prove a missing
// property. Use one real, isolated workspace on all four surfaces.
const fixture = path.join(repoRoot, "rust/crates/omena-query/tests/fixtures/sdk-workflow-parity");
const styleFile = path.join(fixture, "src", "card.module.scss");
const workspaceRoot = pathToFileURL(fixture).href;
const stylePath = pathToFileURL(styleFile).href;
const styleSource = fs.readFileSync(styleFile, "utf8");
const styleSources = [{ stylePath, styleSource }];
const snapshotId = { value: 1 };
const workflows = ["snapshot", "query", "diagnostics", "build", "explain"] as const;
const surfaces = ["napi", "wasm", "cli", "lsp"] as const;
const errorCases = ["input", "workspace", "resolution", "unsupported"] as const;
const writeMode = process.argv.includes("--write");

void main()
  .finally(() => fs.rmSync(workDir, { recursive: true, force: true }))
  .catch((error: unknown) => {
    console.error(error);
    process.exitCode = 1;
  });

async function main(): Promise<void> {
  assertGeneratedResponseAuthority();
  const cliBinary = buildRustBinary("omena-cli", "omena");
  const lspBinary = buildRustBinary("omena-lsp-server", "omena-lsp-server");
  const napiModule = buildNapiModule();
  const wasmModule = buildWasmModule();

  const results: Record<Surface, SurfaceResult> = {
    napi: runNodeSurface("napi", napiModule),
    wasm: runNodeSurface("wasm", wasmModule),
    cli: runCliSurface(cliBinary),
    lsp: await runLspSurface(lspBinary, cliBinary),
  };

  if (process.env.OMENA_SDK_PARITY_TEST_DROP_FIELD === "1") {
    const diagnostics = results.wasm.workflows.diagnostics as Record<string, unknown>;
    const summary = diagnostics.summary as Record<string, unknown>;
    delete summary.classSelectorCount;
  }
  if (process.env.OMENA_SDK_PARITY_TEST_CHANGE_ERROR === "1") {
    const error = results.wasm.errors.workspace as Record<string, unknown>;
    error.code = "workspace.unregistered-error";
  }
  if (process.env.OMENA_SDK_PARITY_TEST_CHANGE_ERROR_EVIDENCE === "1") {
    const error = results.wasm.errors.input as Record<string, unknown>;
    error.evidence = [
      {
        queryIdentity: "unregisteredQuery",
        inputIdentity: "unregisteredInput",
      },
    ];
  }
  if (process.env.OMENA_SDK_PARITY_TEST_CHANGE_NORMALIZED_PATH === "1") {
    const diagnostics = results.wasm.emptyPathNormalization as Record<string, unknown>;
    const summary = diagnostics.summary as Record<string, unknown>;
    summary.stylePath = "unregistered.css";
  }

  if (process.env.OMENA_SDK_PARITY_TEST_CHANGE_SNAPSHOT === "1") {
    (results.lsp.workflows.build as { snapshotId: typeof snapshotId }).snapshotId = { value: 0 };
  }
  for (const workflow of workflows) {
    const expected = comparableResponse(results.cli, workflow, "cli");
    for (const surface of surfaces) {
      assert.deepEqual(
        comparableResponse(results[surface], workflow, surface),
        expected,
        `${workflow} response diverged on ${surface}`,
      );
    }
  }

  for (const errorCase of errorCases) {
    const expected = canonicalize(results.cli.errors[errorCase]);
    for (const surface of surfaces) {
      assert.deepEqual(
        canonicalize(results[surface].errors[errorCase]),
        expected,
        `${errorCase} error diverged on ${surface}`,
      );
    }
  }

  const canonicalBuild = results.cli.workflows.build as {
    readonly summary: {
      readonly sourceMapV3: { readonly sources: readonly string[]; readonly mappings: string };
    };
  };
  assert.ok(canonicalBuild.summary.sourceMapV3.sources.includes(stylePath));
  assert.ok(canonicalBuild.summary.sourceMapV3.mappings.length > 0);
  const canonicalExplain = results.cli.workflows.explain as {
    readonly report: { readonly sourceIdentity: { readonly originalSource: string } };
  };
  assert.equal(canonicalExplain.report.sourceIdentity.originalSource, stylePath);

  const normalizedEmptyPath = canonicalize(results.cli.emptyPathNormalization);
  for (const surface of ["napi", "wasm"] as const) {
    assert.deepEqual(
      canonicalize(results[surface].emptyPathNormalization),
      normalizedEmptyPath,
      `empty style-path normalization diverged on ${surface}`,
    );
  }
  assert.equal(
    (results.cli.emptyPathNormalization as { summary: { stylePath: string } }).summary.stylePath,
    "style.css",
    "empty style paths must normalize to the shared logical path",
  );

  assert.deepEqual(
    canonicalize(results.lsp.publicationSnapshotId),
    canonicalize((results.lsp.workflows.diagnostics as Record<string, unknown>).snapshotId),
    "LSP diagnostics publication and typed workflow must read the same snapshot",
  );

  for (const surface of ["napi", "wasm"] as const) {
    const entries = results[surface].replacementEntries;
    assert.ok(entries, `${surface} actual replacement evidence is missing`);
    assert.deepEqual(
      entries.map(({ adapter, operation }) => `${adapter}:${operation}`).toSorted(),
      (surface === "napi" ? ["Workspace", "CachedWorkspace"] : ["Workspace"])
        .flatMap((adapter) =>
          ["replaceStyleSources", "replaceStyleResolutionInputs"].map(
            (operation) => `${adapter}:${operation}`,
          ),
        )
        .toSorted(),
      `${surface} replacement coverage must include each real adapter and both methods exactly once`,
    );
  }

  const expectedMatrix = buildMatrix();
  if (writeMode) {
    fs.writeFileSync(matrixPath, `${JSON.stringify(expectedMatrix, null, 2)}\n`);
    execFileSync("pnpm", ["exec", "oxfmt", matrixPath], {
      cwd: repoRoot,
      stdio: "ignore",
    });
  } else {
    const matrix = JSON.parse(fs.readFileSync(matrixPath, "utf8")) as ParityMatrix;
    if (process.env.OMENA_SDK_PARITY_TEST_CLAIM_EXTRA_COVERAGE === "1") {
      (matrix.entries as CoverageEntry[]).push({
        workflow: "query",
        surface: "cli",
        status: "covered",
        evidence: "process",
      });
    }
    assert.deepEqual(matrix, expectedMatrix, "committed SDK workflow coverage matrix drifted");
  }

  process.stdout.write(
    `Omena SDK workflow parity OK: workflows=${workflows.length} surfaces=${surfaces.length} errors=${errorCases.length}\n`,
  );
}

// Revision numbers belong to one workspace owner. Check every response
// against that owner's actual snapshot before substituting a common label.
// Nested IDs, field presence, payloads and revision errors remain observable.
function comparableResponse(result: SurfaceResult, operation: Workflow, surface: Surface): unknown {
  const issued = (result.workflows.snapshot as { snapshotId: typeof snapshotId }).snapshotId;
  assert.ok(
    Number.isSafeInteger(issued?.value) && issued.value > 0,
    surface + " did not issue a revision",
  );
  assert.deepEqual(issued, { value: issued.value });
  if (surface !== "lsp") assert.deepEqual(issued, snapshotId, surface + " initial revision");
  const response = result.workflows[operation] as { snapshotId: typeof snapshotId };
  assert.deepEqual(
    response.snapshotId,
    issued,
    surface + " " + operation + " read a different revision",
  );
  return canonicalize({ ...response, snapshotId: { value: "issued" } });
}

function requests(snapshotId: { value: number }): Readonly<Record<Workflow, unknown>> {
  return {
    snapshot: { workspaceRoot },
    query: {
      snapshotId,
      queryKind: "styleSummary",
      input: { stylePath },
    },
    diagnostics: { snapshotId, stylePath, styleSource },
    build: { snapshotId, stylePath, styleSource, passIds: [] },
    explain: {
      snapshotId,
      stylePath,
      position: { line: 0, character: 1 },
    },
  };
}

function errorRequests(snapshotId: {
  value: number;
}): Readonly<Record<ErrorCase, { operation: Workflow; request: unknown }>> {
  return {
    input: {
      operation: "build",
      request: { snapshotId, stylePath, styleSource, passIds: [], context: "invalid" },
    },
    workspace: {
      operation: "query",
      request: {
        snapshotId: { value: snapshotId.value + 1 },
        queryKind: "styleSummary",
        input: { stylePath },
      },
    },
    resolution: {
      operation: "query",
      request: {
        snapshotId,
        queryKind: "styleSummary",
        input: { stylePath: `${workspaceRoot}/src/missing.css` },
      },
    },
    unsupported: {
      operation: "query",
      request: { snapshotId, queryKind: "unknownQuery", input: { stylePath } },
    },
  };
}

function buildRustBinary(packageName: string, binaryName: string): string {
  run("cargo", [
    "build",
    "--manifest-path",
    "rust/Cargo.toml",
    "-p",
    packageName,
    "--bin",
    binaryName,
  ]);
  return path.join(
    targetDir,
    "debug",
    process.platform === "win32" ? `${binaryName}.exe` : binaryName,
  );
}

function buildNapiModule(): string {
  run("cargo", ["build", "--manifest-path", "rust/Cargo.toml", "-p", "omena-napi", "--release"]);
  const extension =
    process.platform === "darwin" ? "dylib" : process.platform === "win32" ? "dll" : "so";
  const libraryName =
    process.platform === "win32" ? "omena_napi.dll" : `libomena_napi.${extension}`;
  const target = path.join(workDir, "napi", "omena.node");
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.copyFileSync(path.join(targetDir, "release", libraryName), target);
  return target;
}

function buildWasmModule(): string {
  const outputDir = path.join(workDir, "wasm");
  run("wasm-pack", [
    "build",
    "rust/crates/omena-wasm",
    "--target",
    "nodejs",
    "--release",
    "--out-dir",
    outputDir,
  ]);
  return path.join(outputDir, "omena_wasm.js");
}

function runNodeSurface(surface: "napi" | "wasm", modulePath: string): SurfaceResult {
  const inputPath = path.join(workDir, `${surface}-workspace-input.json`);
  fs.writeFileSync(
    inputPath,
    JSON.stringify({
      workspaceRoot,
      styleSources,
      requests: requests(snapshotId),
      errors: errorRequests(snapshotId),
    }),
  );
  const script = `
const fs=require("fs");
const assert=require("node:assert/strict");
const m=require(process.argv[1]);
const input=JSON.parse(fs.readFileSync(process.argv[2],"utf8"));
const isNapi=process.argv[3]==="napi";
const workspace=new m.Workspace(input.workspaceRoot,isNapi?JSON.stringify(input.styleSources):input.styleSources);
const call=(operation,request)=>{
  if(operation==="snapshot") return isNapi?JSON.parse(workspace.snapshotJson()):workspace.snapshot();
  const method=operation;
  const value=isNapi?JSON.stringify(request):request;
  const result=workspace[isNapi?method+"Json":method](value);
  return isNapi?JSON.parse(result):result;
};
const normalizeError=(thrown)=>{
  let value=thrown;
  if(isNapi) value=JSON.parse(thrown.message);
  if(typeof value==="string") value=JSON.parse(value);
  const error=value.error;
  const evidence=(error.context.evidence??[]).map(({queryIdentity,inputIdentity})=>({queryIdentity,inputIdentity}));
  return {class:error.class,code:error.context.code,severity:error.context.severity,recoverability:error.context.recoverability,evidence};
};
const workflows={};
for(const [operation,request] of Object.entries(input.requests)) workflows[operation]=call(operation,request);
const errors={};
for(const [name,spec] of Object.entries(input.errors)) {
  try { call(spec.operation,spec.request); throw new Error("expected typed error"); }
  catch(error) { errors[name]=normalizeError(error); }
}
const emptyStyleSources=[{stylePath:"",styleSource:input.styleSources[0].styleSource}];
const emptyWorkspace=new m.Workspace(input.workspaceRoot,isNapi?JSON.stringify(emptyStyleSources):emptyStyleSources);
const emptyRequest={snapshotId:{value:1},stylePath:"",styleSource:emptyStyleSources[0].styleSource};
const emptyResult=emptyWorkspace[isNapi?"diagnosticsJson":"diagnostics"](isNapi?JSON.stringify(emptyRequest):emptyRequest);
const emptyPathNormalization=isNapi?JSON.parse(emptyResult):emptyResult;
const replacementEntries=[];
for(const adapter of isNapi?["Workspace","CachedWorkspace"]:["Workspace"]) {
  for(const operation of ["replaceStyleSources","replaceStyleResolutionInputs"]) {
    const initialStyles=isNapi?JSON.stringify(input.styleSources):input.styleSources;
    const instance=adapter==="CachedWorkspace"
      ?new m.CachedWorkspace(input.workspaceRoot,"replacement-"+operation,initialStyles)
      :new m.Workspace(input.workspaceRoot,initialStyles);
    const snapshot=()=>isNapi?JSON.parse(instance.snapshotJson()):instance.snapshot();
    const replace=(value)=>{
      const result=instance[isNapi?operation+"Json":operation](isNapi?JSON.stringify(value):value);
      return isNapi?JSON.parse(result):result;
    };
    const before=snapshot();
    assert.deepEqual(before,workflows.snapshot,adapter+":"+operation+" initial complete payload");
    const original=operation==="replaceStyleSources"?input.styleSources:{};
    assert.deepEqual(replace(original),before,adapter+":"+operation+" initial no-op");
    const replacement=operation==="replaceStyleSources"
      ?input.styleSources.map((source)=>({...source,styleSource:".changed { color: blue; }"}))
      :{externalSifCacheFingerprint:"replacement-fixture"};
    const expected={...before,snapshotId:{value:before.snapshotId.value+1}};
    const changed=replace(replacement);
    assert.deepEqual(changed,expected,adapter+":"+operation+" complete changed payload");
    // The cached adapter only exposes replacements here. Exercise its
    // public query peer on both sides of the transition, including V0 stale reads.
    if(adapter==="Workspace") {
      const query=(snapshotId)=>{
        const request={...input.requests.query,snapshotId};
        return isNapi?JSON.parse(instance.queryJson(JSON.stringify(request))):instance.query(request);
      };
      const now=query(changed.snapshotId);
      assert.deepEqual(now.snapshotId,changed.snapshotId);
      const freshStyles=operation==="replaceStyleSources"?replacement:input.styleSources;
      const fresh=new m.Workspace(input.workspaceRoot,isNapi?JSON.stringify(freshStyles):freshStyles);
      const control=isNapi?JSON.parse(fresh.queryJson(JSON.stringify(input.requests.query))):fresh.query(input.requests.query);
      assert.deepEqual(now,{...control,snapshotId:changed.snapshotId},operation+" fresh query");
      if(operation==="replaceStyleSources") assert.notDeepEqual(now,{...workflows.query,snapshotId:changed.snapshotId});
      assert.throws(()=>query(before.snapshotId),e=>normalizeError(e).code==="workspace.snapshot-mismatch");
    }
    const noop=replace(replacement);
    assert.deepEqual(noop,expected,adapter+":"+operation+" complete no-op payload");
    assert.deepEqual(snapshot(),expected,adapter+":"+operation+" current payload");
    // This is a real parsing/transport refusal, distinct from private inner MAX/owner fixtures.
    let parseError;
    try { replace(operation==="replaceStyleSources"?{invalid:true}:17); }
    catch(error) { parseError=isNapi?JSON.parse(error.message):error; }
    assert.ok(parseError&&parseError.error,adapter+":"+operation+" expected parse refusal");
    assert.deepEqual(Object.keys(parseError).sort(),["error"]);
    assert.deepEqual(Object.keys(parseError.error).sort(),["class","context","message"]);
    assert.equal(parseError.error.class,"input");
    assert.equal(typeof parseError.error.message,"string");
    assert.ok(parseError.error.message.startsWith("failed to parse "));
    assert.deepEqual(parseError.error.context,{code:"sdk.request-parse",severity:"error",recoverability:"user-action"});
    const after=snapshot();
    assert.deepEqual(after,expected,adapter+":"+operation+" parse refusal preserves state");
    assert.deepEqual(replace(replacement),expected,adapter+":"+operation+" refused input was not stored");
    replacementEntries.push({adapter,operation,before,changed,noop,after,parseError});
  }
}
process.stdout.write(JSON.stringify({workflows,errors,emptyPathNormalization,replacementEntries}));`;
  return JSON.parse(
    execFileSync(process.execPath, ["-e", script, modulePath, inputPath, surface], {
      cwd: repoRoot,
      encoding: "utf8",
      maxBuffer: 16 * 1024 * 1024,
    }),
  ) as SurfaceResult;
}

function runCliSurface(binary: string): SurfaceResult {
  const workflowOutputs = {} as Record<Workflow, unknown>;
  for (const workflow of workflows) {
    workflowOutputs[workflow] = runCliRequest(
      binary,
      workflow,
      requests(snapshotId)[workflow],
      false,
    );
  }
  const errors = {} as Record<ErrorCase, unknown>;
  for (const [name, spec] of Object.entries(errorRequests(snapshotId)) as [
    ErrorCase,
    { operation: Workflow; request: unknown },
  ][]) {
    errors[name] = runCliRequest(binary, spec.operation, spec.request, true);
  }
  const emptyPathNormalization = runCliRequest(
    binary,
    "diagnostics",
    { snapshotId, stylePath: "", styleSource },
    false,
    [{ stylePath: "", styleSource }],
  );
  return { workflows: workflowOutputs, errors, emptyPathNormalization };
}

function runCliRequest(
  binary: string,
  operation: Workflow,
  request: unknown,
  expectError: boolean,
  sourceEntries: readonly {
    readonly stylePath: string;
    readonly styleSource: string;
  }[] = styleSources,
  bound?: { contractVersion: string; snapshotBinding: unknown; snapshotInputs: unknown },
  root = workspaceRoot,
): unknown {
  const requestPath = path.join(
    workDir,
    `cli-${operation}-${expectError ? "error" : "ok"}-${Math.random()}.json`,
  );
  fs.writeFileSync(
    requestPath,
    JSON.stringify({
      workspaceRoot: root,
      styleSources: sourceEntries,
      operation,
      request,
      ...bound,
    }),
  );
  const result = spawnSync(binary, ["sdk", requestPath], {
    cwd: repoRoot,
    encoding: "utf8",
  });
  if (expectError) {
    assert.notEqual(result.status, 0, `${operation} CLI error fixture unexpectedly succeeded`);
    return normalizedError(JSON.parse(result.stderr.trim()));
  }
  assert.equal(result.status, 0, result.stderr);
  const envelope = JSON.parse(result.stdout) as { product: string; payload: unknown };
  assert.equal(envelope.product, "omena-cli.sdk-workflow");
  return envelope.payload;
}

async function runLspSurface(binary: string, cliBinary: string): Promise<SurfaceResult> {
  const child = spawn(binary, [], {
    cwd: repoRoot,
    stdio: ["pipe", "pipe", "inherit"],
    env: { ...process.env, OMENA_LSP_DISK_CACHE: "off" },
  });
  const closed = new Promise<number | null>((resolve) => child.once("close", resolve));
  const conn = createMessageConnection(
    new StreamMessageReader(child.stdout),
    new StreamMessageWriter(child.stdin),
  );
  const timer = setTimeout(() => child.kill("SIGKILL"), 60_000);
  const publications: { snapshotId: typeof snapshotId }[] = [];
  const indexed = new Promise<void>((resolve) => {
    conn.onNotification("textDocument/publishDiagnostics", ({ uri, diagnostics }) => {
      if (uri !== stylePath) return;
      for (const { code, data } of diagnostics) {
        if (code !== "missingCustomProperty") continue;
        // A diagnostic without an ID is itself a failure, even if a later
        // notification carries the expected ID.
        publications.push({ snapshotId: data?.snapshotId });
        resolve();
      }
    });
  });
  const invoke = (operation: Workflow, request: unknown) =>
    conn.sendRequest("omena/sdkWorkflow", { workspaceRoot, operation, request });
  conn.listen();
  try {
    await conn.sendRequest("initialize", {
      rootUri: workspaceRoot,
      workspaceFolders: [{ uri: workspaceRoot, name: "sdk-workspace" }],
      capabilities: { textDocument: { publishDiagnostics: {} } },
    });
    await conn.sendNotification("initialized", {});
    await conn.sendNotification("textDocument/didOpen", {
      textDocument: { uri: stylePath, languageId: "scss", version: 1, text: styleSource },
    });
    // An interim empty publication while the inventory is being populated
    // does not admit the negative query. Synchronize on the diagnostic.
    await Promise.race([
      indexed,
      closed.then((code) => {
        throw new Error("LSP exited before the indexed diagnostic (" + code + ")");
      }),
    ]);
    const snapshot = (await invoke("snapshot", { workspaceRoot })) as {
      snapshotId: typeof snapshotId;
    };
    const issued = snapshot.snapshotId;
    const workflowOutputs = { snapshot } as Record<Workflow, unknown>;
    const current = requests(issued);
    for (const workflow of workflows) {
      if (workflow !== "snapshot")
        workflowOutputs[workflow] = await invoke(workflow, current[workflow]);
    }
    const errors = {} as Record<ErrorCase, unknown>;
    const invalid = errorRequests(issued);
    for (const kind of errorCases) {
      const spec = invalid[kind];
      try {
        await invoke(spec.operation, spec.request);
        assert.fail("LSP " + kind + " fixture unexpectedly succeeded");
      } catch (e) {
        if (!(e instanceof ResponseError)) throw e;
        errors[kind] = normalizedError(e.data);
      }
    }
    // The transferable V1 owner is LSP. CLI reconstructs from the exact
    // exported input, including the settings and indexed corpus commitment.
    type Binding = {
      workspaceRoot: string;
      snapshotId: typeof snapshotId;
      inputCommitment: unknown;
    };
    type Export = {
      contractVersion: "1";
      snapshotBinding: Binding;
      response: {
        snapshot: typeof snapshot;
        styleSources: typeof styleSources;
        snapshotInputs: unknown;
      };
    };
    const bound = (
      operation: Workflow | "exportSnapshot",
      request: unknown,
      snapshotBinding?: Binding,
      root = workspaceRoot,
    ) =>
      conn.sendRequest("omena/sdkWorkflow", {
        workspaceRoot: root,
        contractVersion: "1",
        operation,
        request,
        snapshotBinding,
      });
    const transfer = (await bound("exportSnapshot", { workspaceRoot })) as Export;
    assert.equal(transfer.contractVersion, "1");
    const { snapshotBinding, response } = transfer;
    assert.deepEqual(response.snapshot.snapshotId, snapshotBinding.snapshotId);
    assert.equal(snapshotBinding.workspaceRoot, workspaceRoot);
    assert.deepEqual(response.styleSources, styleSources);
    const alias = workspaceRoot + "/./";
    assert.deepEqual(
      await bound("exportSnapshot", { workspaceRoot: alias }, undefined, alias),
      transfer,
    );
    const envelope = {
      contractVersion: "1" as const,
      snapshotBinding,
      snapshotInputs: response.snapshotInputs,
    };
    const entitled = requests(snapshotBinding.snapshotId);
    const boundResults = await Promise.all(
      workflows.map((operation) => bound(operation, entitled[operation], snapshotBinding)),
    );
    for (const [index, operation] of workflows.entries()) {
      const expected = boundResults[index];
      const actual = runCliRequest(
        cliBinary,
        operation,
        entitled[operation],
        false,
        response.styleSources,
        envelope,
      );
      assert.deepEqual(actual, expected, "CLI reconstruction of bound LSP " + operation);
    }
    const queryIndex = workflows.indexOf("query");
    assert.deepEqual(
      runCliRequest(
        cliBinary,
        "query",
        entitled.query,
        false,
        response.styleSources,
        envelope,
        alias,
      ),
      boundResults[queryIndex],
      "same project using a lexical file URI alias",
    );
    for (const [root, version, code] of [
      [workspaceRoot + "/other", "1", "workspace.snapshot-binding-mismatch"],
      [workspaceRoot, "2", "workspace.snapshot-contract-version"],
    ] as const) {
      const error = runCliRequest(
        cliBinary,
        "query",
        entitled.query,
        true,
        response.styleSources,
        { ...envelope, contractVersion: version },
        root,
      ) as { code: string };
      assert.equal(error.code, code);
    }
    const obsolete = {
      ...snapshotBinding,
      snapshotId: { value: snapshotBinding.snapshotId.value + 1 },
    };
    await assert.rejects(
      bound("query", entitled.query, obsolete),
      (e: unknown) =>
        e instanceof ResponseError &&
        e.data?.error?.context?.code === "workspace.snapshot-mismatch",
    );
    const altered = runCliRequest(
      cliBinary,
      "query",
      entitled.query,
      true,
      [{ stylePath, styleSource: styleSource + "/* changed */" }],
      envelope,
    ) as { code: string };
    assert.equal(altered.code, "workspace.snapshot-binding-mismatch");
    await conn.sendRequest("shutdown");
    await conn.sendNotification("exit");
    child.stdin.end();
    assert.equal(await closed, 0, "LSP failed to shut down");
    assert.ok(
      publications.length > 0,
      "didOpen must publish diagnostics with a workspace snapshot",
    );
    for (const publication of publications) {
      assert.deepEqual(publication.snapshotId, issued, "LSP published a different revision");
    }
    return {
      workflows: workflowOutputs,
      errors,
      publicationSnapshotId: publications[0].snapshotId,
    };
  } finally {
    clearTimeout(timer);
    conn.dispose();
    if (child.exitCode === null && child.signalCode === null) child.kill();
  }
}

function normalizedError(value: any): unknown {
  const error = value.error;
  return {
    class: error.class,
    code: error.context.code,
    severity: error.context.severity,
    recoverability: error.context.recoverability,
    evidence: (error.context.evidence ?? []).map(
      (reference: { readonly queryIdentity: string; readonly inputIdentity: string }) => ({
        queryIdentity: reference.queryIdentity,
        inputIdentity: reference.inputIdentity,
      }),
    ),
  };
}

function buildMatrix(): ParityMatrix {
  const evidence: Record<Surface, CoverageEntry["evidence"]> = {
    napi: "native-addon",
    wasm: "webassembly",
    cli: "process",
    lsp: "lsp-stdio",
  };
  return {
    schemaVersion: "0",
    product: "omena-sdk.workflow-parity-matrix",
    workflows: [...workflows],
    surfaces: [...surfaces],
    errorCases: [...errorCases],
    entries: workflows.flatMap((workflow) =>
      surfaces.map((surface) => ({
        workflow,
        surface,
        status: "covered" as const,
        evidence: evidence[surface],
      })),
    ),
    errorEntries: errorCases.flatMap((errorCase) =>
      surfaces.map((surface) => ({
        errorCase,
        surface,
        status: "covered" as const,
        evidence: evidence[surface],
      })),
    ),
    inputNormalizationEntries: surfaces.map((surface) =>
      surface === "lsp"
        ? {
            id: "empty-style-path" as const,
            surface,
            status: "not-applicable" as const,
            reason: "LSP document identity requires a non-empty URI",
          }
        : {
            id: "empty-style-path" as const,
            surface,
            status: "covered" as const,
            evidence: evidence[surface],
          },
    ),
  };
}

function assertGeneratedResponseAuthority(): void {
  const sourceFiles = listRustSources(path.join(repoRoot, "rust/crates"));
  const responseDefinitions = sourceFiles.flatMap((sourcePath) => {
    const source = fs.readFileSync(sourcePath, "utf8");
    return [...source.matchAll(/pub struct OmenaSdk[A-Za-z0-9]*ResponseV0\s*\{/gu)].map(
      (match) => ({ sourcePath: path.relative(repoRoot, sourcePath), name: match[0] }),
    );
  });
  if (process.env.OMENA_SDK_PARITY_TEST_INJECT_RESPONSE_PLANE === "1") {
    responseDefinitions.push({
      sourcePath: "rust/crates/omena-wasm/src/injected_response.rs",
      name: "pub struct OmenaSdkInjectedResponseV0 {",
    });
  }
  assert.ok(responseDefinitions.length > 0, "generated SDK response authority is empty");
  assert.deepEqual(
    [...new Set(responseDefinitions.map((definition) => definition.sourcePath))],
    ["rust/crates/omena-query/src/sdk_workflow_contract_idl_generated.rs"],
    "SDK workflow responses must have one generated contract authority",
  );
}

function listRustSources(root: string): string[] {
  return evidenceScanSurface.readdirSync(root, { withFileTypes: true }).flatMap((entry) => {
    const entryPath = path.join(root, entry.name);
    if (entry.isDirectory()) return listRustSources(entryPath);
    return entry.isFile() && entry.name.endsWith(".rs") ? [entryPath] : [];
  });
}

function canonicalize(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(canonicalize);
  if (!value || typeof value !== "object") return value;
  return Object.fromEntries(
    Object.entries(value as Record<string, unknown>)
      .toSorted(([left], [right]) => left.localeCompare(right))
      .map(([key, entry]) => [key, canonicalize(entry)]),
  );
}

function run(command: string, args: readonly string[]): void {
  execFileSync(command, args, {
    cwd: repoRoot,
    env: rustBuildEnv(),
    stdio: "inherit",
  });
}

function rustBuildEnv(): NodeJS.ProcessEnv {
  return nativeRustBuildEnv({ CARGO_TARGET_DIR: targetDir });
}
