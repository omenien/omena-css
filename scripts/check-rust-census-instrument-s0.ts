import { execFile, spawnSync } from "node:child_process";
import { AsyncLocalStorage } from "node:async_hooks";
import { randomUUID } from "node:crypto";
import { strict as assert } from "node:assert";
import { createHash } from "node:crypto";
import {
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  rmdirSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { DECLARED_CHECK_GATES } from "../packages/check-orchestrator/src/manifest/declared";
import { banGateArgv, matchingRustDelimiter, rustNamedFunctions } from "./lib/rust-write-authority";
import {
  RETIRED_INSTRUMENT,
  CENSUS_ROW_IDS,
  assertCensusPopulation,
  assertNoLiteralRowSelection,
  checkerInventory,
} from "./lib/census-instrument-evidence";

type Home = "compiler" | "clippy" | "instrument";

type FailureMechanism = "cargo-check" | "deny-clippy" | "node-assertion";

type Expected =
  | { readonly code: string; readonly type: string }
  | { readonly methods: readonly string[] }
  | { readonly refusal: string }
  | { readonly refusalPrefix: string };

interface Gate {
  readonly kind:
    | "compiler"
    | "clippy-ban"
    | "precision-authority"
    | "precision-family"
    | "fs-acquisition-census"
    | "write-safety";
  readonly package?: string;
  readonly familyMemberKind?: "production" | "test";
}

interface TextMutation {
  readonly kind: "append" | "create";
  readonly file: string;
  readonly text: string;
}

interface ReplaceMutation {
  readonly kind: "replace";
  readonly file: string;
  readonly match: string;
  readonly replacement: string;
  readonly expectedMatches?: number;
  readonly matchIndex?: number;
  readonly withinFunction?: string;
}

interface JsonSetMutation {
  readonly kind: "json-set";
  readonly file: string;
  readonly valuePath: readonly string[];
  readonly value: unknown;
}

interface JsonSetMatchingMutation {
  readonly kind: "json-set-matching";
  readonly file: string;
  readonly arrayPath: readonly string[];
  readonly match: Readonly<Record<string, unknown>>;
  readonly valuePath: readonly string[];
  readonly value: unknown;
}

type Mutation = TextMutation | ReplaceMutation | JsonSetMutation | JsonSetMatchingMutation;

interface S0Row {
  readonly id: string;
  readonly expected: Expected;
  readonly gate: Gate;
  readonly mutations: readonly Mutation[];
}

interface Authority {
  readonly s0Rows: readonly S0Row[];
  readonly retiredInstrument: {
    readonly path: string;
    readonly baselineSha256: string;
    readonly firstFailureWitness: string;
  };
  readonly countedResidue: readonly {
    readonly identity: string;
    readonly kind: string;
    readonly owner: string;
  }[];
  readonly precision: {
    readonly familyCallSites: readonly RegisteredCallSite[];
    readonly deserializationContainers: readonly {
      readonly identity: string;
      readonly owner: string;
    }[];
    readonly birthFloors: {
      readonly familyCallSites: number;
      readonly deserializationContainers: number;
    };
  };
  readonly baselineWriteSafety: {
    readonly revision: string;
    readonly path: string;
    readonly sha256: string;
  };
}

interface CommandSpec {
  readonly executable: string;
  readonly args: readonly string[];
  readonly argv: readonly string[];
}

interface CommandReceipt {
  readonly executionId: string;
  readonly timing: {
    readonly startedMs: number;
    readonly elapsedMs: number;
    readonly cpuSeconds: number | null;
    readonly maxRssBytes: number | null;
    readonly reportedLockWait: boolean;
  };
  readonly argv: readonly string[];
  readonly cwd: ".";
  readonly environment: Readonly<Record<string, string>>;
  readonly exitCode: number;
  readonly stdout: string;
  readonly stderr: string;
  readonly signal: string | null;
  readonly spawnError: string | null;
}

interface CommandEvidence {
  readonly argv: readonly string[];
  readonly cwd: ".";
  readonly environment: CommandReceipt["environment"];
  readonly exitCode: number;
  readonly stdoutSha256: string;
  readonly stderrSha256: string;
}

interface RegisteredCallSite {
  readonly crate: string;
  readonly file: string;
  readonly item: string;
  readonly member: string;
  readonly ordinal: number;
}

interface FamilyPopulationReceipt {
  readonly command: CommandReceipt;
  readonly newCallSites: readonly RegisteredCallSite[];
}

interface AuthorityValidationReceipt {
  readonly retiredInstrument: {
    readonly path: string;
    readonly sha256: string;
    readonly assertCount: number;
    readonly blockBodyCount: number;
    readonly firstFailureWitness: string;
    readonly command: CommandEvidence;
  };
  readonly demotion: {
    readonly id: "rust/precision-floor";
    readonly ciTier: "manual";
    readonly cadence: "manual";
    readonly strength: "advisory";
    readonly cadenceSource: "derived";
    readonly strengthSource: "derived";
    readonly manifestErrorCount: 0;
    readonly ciWorkflowDirectReferenceCount: 0;
    readonly listCommand: CommandEvidence;
    readonly doctorCommand: CommandEvidence;
  };
  readonly precision: {
    readonly familyCallSiteCount: number;
    readonly deserializationContainerCount: number;
    readonly command: CommandEvidence & Pick<CommandReceipt, "stdout" | "stderr">;
  };
}

interface RowExecutionReceipt {
  readonly rowId: string;
  readonly replay: number;
  readonly home: Home;
  readonly inputFiles: readonly { readonly path: string; readonly sha256: string }[];
  readonly inputTreeDigest: string;
  readonly familyPopulation: FamilyPopulationReceipt | null;
  readonly command: CommandReceipt;
  readonly observedSignature: string;
  readonly baselineWriteSafety: null | {
    readonly checkerSha256: string;
    readonly emptyRoots: readonly string[];
    readonly verdict: "GREEN" | "RED";
    readonly assertion: string | null;
    readonly command: CommandReceipt;
  };
}

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const authorityPath = path.join(repoRoot, "rust/census-instrument-s0.json");

function sha256(input: string | Buffer): string {
  return createHash("sha256").update(input).digest("hex");
}

function compareCodePoint(left: string, right: string): number {
  return left < right ? -1 : left > right ? 1 : 0;
}

function expectedHome(expected: Expected): Home {
  if ("code" in expected) return "compiler";
  if ("methods" in expected) return "clippy";
  return "instrument";
}

function gateHome(gate: Gate): Home {
  if (gate.kind === "compiler") return "compiler";
  if (gate.kind === "clippy-ban") return "clippy";
  return "instrument";
}

function failureMechanism(gate: Gate): FailureMechanism {
  switch (gate.kind) {
    case "compiler":
      return "cargo-check";
    case "clippy-ban":
      return "deny-clippy";
    case "precision-family":
    case "precision-authority":
    case "fs-acquisition-census":
    case "write-safety":
      return "node-assertion";
  }
}

function acceptedExitCodes(mechanism: FailureMechanism): ReadonlySet<number> {
  switch (mechanism) {
    case "cargo-check":
    case "deny-clippy":
      return new Set([101]);
    case "node-assertion":
      return new Set([1]);
  }
}

function validateExitCode(receipt: CommandReceipt, gate: Gate): void {
  const mechanism = failureMechanism(gate);
  const accepted = acceptedExitCodes(mechanism);
  assert.ok(
    accepted.has(receipt.exitCode),
    `${mechanism} exited ${receipt.exitCode}; accepted ${[...accepted].join(",")}`,
  );
}

function validateAuthority(authority: Authority): void {
  assertCensusPopulation(authority.s0Rows.map(({ id }) => id));
  const authorityIds = authority.s0Rows.map(({ id }) => id).toSorted(compareCodePoint);
  assert.equal(new Set(authorityIds).size, authorityIds.length, "duplicate census row id");
  for (const row of authority.s0Rows) {
    assert.match(row.id, /^[a-z][a-z0-9-]*$/u, `invalid census row id ${row.id}`);
    assert.equal(
      expectedHome(row.expected),
      gateHome(row.gate),
      `expected kind and gate disagree ${row.id}`,
    );
    assert.ok(row.mutations.length >= 1, `injection recipe missing ${row.id}`);
    assert.equal(
      row.gate.familyMemberKind === "production" || row.gate.familyMemberKind === "test",
      row.gate.kind === "precision-family",
      `family population mechanism missing or misplaced ${row.id}`,
    );
    if (row.gate.kind === "compiler") {
      assert.ok(row.gate.package, `compiler package missing ${row.id}`);
    } else {
      assert.equal(row.gate.package, undefined, `non-compiler package present ${row.id}`);
    }
  }
  assert.ok(authority.retiredInstrument.path.length >= 1, "retired instrument path is empty");
  assert.match(
    authority.retiredInstrument.baselineSha256,
    /^[0-9a-f]{64}$/u,
    "retired instrument digest is invalid",
  );
  assert.ok(
    authority.retiredInstrument.firstFailureWitness.length >= 1,
    "retired instrument witness is empty",
  );
  assert.ok(authority.countedResidue.length >= 1, "counted residue is empty");
  for (const row of authority.countedResidue) {
    assert.ok(row.identity.length >= 1, "counted residue identity is empty");
    assert.ok(row.owner.trim().length >= 1, `counted residue owner missing ${row.identity}`);
  }
  assert.equal(
    new Set(authority.countedResidue.map(({ identity }) => identity)).size,
    authority.countedResidue.length,
    "counted residue identity is duplicated",
  );
  for (const [name, floor] of Object.entries(authority.precision.birthFloors)) {
    assert.ok(Number.isSafeInteger(floor) && floor >= 1, `precision birth floor invalid ${name}`);
  }
}

function needsBaselineWriteSafety(row: S0Row): boolean {
  return (
    row.gate.kind === "clippy-ban" ||
    row.gate.kind === "fs-acquisition-census" ||
    row.gate.kind === "write-safety"
  );
}

function assertNoPerRowControlFlow(): void {
  assertNoLiteralRowSelection(readFileSync(fileURLToPath(import.meta.url), "utf8"));
}

function safeRelativeFile(root: string, relative: string): string {
  assert.ok(
    relative.length > 0 && !path.isAbsolute(relative),
    `injection path is not relative ${relative}`,
  );
  const absolute = path.resolve(root, relative);
  assert.ok(absolute.startsWith(`${root}${path.sep}`), `injection path escapes tree ${relative}`);
  return absolute;
}

function jsonValueAt(root: unknown, segments: readonly string[]): unknown {
  let current = root;
  for (const segment of segments) {
    assert.ok(
      current && typeof current === "object",
      `JSON path is not an object ${segments.join("/")}`,
    );
    current = (current as Record<string, unknown>)[segment];
  }
  return current;
}

function setJsonValue(root: unknown, segments: readonly string[], value: unknown): void {
  assert.ok(segments.length >= 1, "JSON value path is empty");
  let current = root;
  for (const segment of segments.slice(0, -1)) {
    assert.ok(
      current && typeof current === "object",
      `JSON path is not an object ${segments.join("/")}`,
    );
    const record = current as Record<string, unknown>;
    const next = record[segment] ?? {};
    assert.ok(next && typeof next === "object", `JSON path is not an object ${segments.join("/")}`);
    record[segment] = next;
    current = next;
  }
  assert.ok(current && typeof current === "object");
  (current as Record<string, unknown>)[segments.at(-1)!] = value;
}

function recordMatches(value: unknown, expected: Readonly<Record<string, unknown>>): boolean {
  if (!value || typeof value !== "object") return false;
  const record = value as Record<string, unknown>;
  return Object.entries(expected).every(
    ([key, expectedValue]) => JSON.stringify(record[key]) === JSON.stringify(expectedValue),
  );
}

function matchOffsets(source: string, needle: string): number[] {
  assert.ok(needle.length >= 1, "replacement match is empty");
  const offsets: number[] = [];
  let cursor = 0;
  while (cursor <= source.length - needle.length) {
    const offset = source.indexOf(needle, cursor);
    if (offset < 0) break;
    offsets.push(offset);
    cursor = offset + needle.length;
  }
  return offsets;
}

function applyMutations(root: string, mutations: readonly Mutation[]): string[] {
  const touched = new Set<string>();
  for (const mutation of mutations) {
    const file = safeRelativeFile(root, mutation.file);
    switch (mutation.kind) {
      case "append": {
        assert.ok(existsSync(file), `append target missing ${mutation.file}`);
        writeFileSync(file, readFileSync(file, "utf8") + mutation.text);
        break;
      }
      case "create": {
        assert.ok(!existsSync(file), `create target already exists ${mutation.file}`);
        mkdirSync(path.dirname(file), { recursive: true });
        writeFileSync(file, mutation.text);
        break;
      }
      case "replace": {
        const source = readFileSync(file, "utf8");
        const offsets = matchOffsets(source, mutation.match);
        assert.equal(
          offsets.length,
          mutation.expectedMatches ?? 1,
          `replacement match count changed ${mutation.file}`,
        );
        const selected = mutation.matchIndex ?? 0;
        assert.ok(
          selected >= 0 && selected < offsets.length,
          `replacement index invalid ${mutation.file}`,
        );
        const offset = offsets[selected]!;
        if (mutation.withinFunction) {
          const enclosing = rustNamedFunctions(source, "crate").filter(
            ({ start, end }) => start <= offset && offset < end,
          );
          assert.ok(
            enclosing.some(({ shortName }) => shortName === mutation.withinFunction),
            `replacement is outside function ${mutation.file}#${mutation.withinFunction}`,
          );
        }
        writeFileSync(
          file,
          source.slice(0, offset) +
            mutation.replacement +
            source.slice(offset + mutation.match.length),
        );
        break;
      }
      case "json-set": {
        const value = JSON.parse(readFileSync(file, "utf8")) as unknown;
        setJsonValue(value, mutation.valuePath, mutation.value);
        writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
        break;
      }
      case "json-set-matching": {
        const value = JSON.parse(readFileSync(file, "utf8")) as unknown;
        const collection = jsonValueAt(value, mutation.arrayPath);
        assert.ok(Array.isArray(collection), `JSON match path is not an array ${mutation.file}`);
        const matches = collection.filter((entry) => recordMatches(entry, mutation.match));
        assert.equal(matches.length, 1, `JSON matching row count changed ${mutation.file}`);
        setJsonValue(matches[0], mutation.valuePath, mutation.value);
        writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
        break;
      }
    }
    touched.add(mutation.file);
  }
  return [...touched].toSorted(compareCodePoint);
}

function git(root: string, args: readonly string[]): string {
  const result = spawnSync("git", args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 128 * 1024 * 1024,
  });
  assert.equal(result.status, 0, `git ${args.join(" ")} failed:\n${result.stderr}`);
  return result.stdout;
}

function changedPaths(root: string): string[] {
  return git(root, [
    "status",
    "--porcelain=v1",
    "-z",
    "--no-renames",
    "--untracked-files=all",
    "--ignore-submodules=none",
  ])
    .split("\0")
    .filter(Boolean)
    .map((line) => line.slice(3))
    .filter(
      (relative) =>
        root === repoRoot ||
        relative !== "node_modules" ||
        !lstatSync(path.join(root, relative)).isSymbolicLink(),
    )
    .toSorted(compareCodePoint);
}

// Executions start from a detached HEAD. Do not certify the digest of a
// different working tree. --authority-only deliberately inspects an injected
// worktree and cannot publish a replay receipt.
function assertReplaySource(expectedHead: string): void {
  assert.equal(git(repoRoot, ["rev-parse", "HEAD"]).trim(), expectedHead, "S0 source HEAD changed");
  const changed = changedPaths(repoRoot);
  assert.equal(
    changed.length,
    0,
    "S0 replay needs a clean committed source; changed: " + changed.slice(0, 5).join(", "),
  );
}

function inputFiles(
  root: string,
  touched: readonly string[],
): Array<{ path: string; sha256: string }> {
  return touched.map((relative) => ({
    path: relative,
    sha256: sha256(readFileSync(safeRelativeFile(root, relative))),
  }));
}

function commandFor(root: string, row: S0Row): CommandSpec {
  switch (row.gate.kind) {
    case "compiler": {
      assert.ok(row.gate.package);
      const args = [
        "check",
        "--locked",
        "--manifest-path",
        "rust/Cargo.toml",
        "-p",
        row.gate.package,
        "--lib",
        "--message-format=json",
      ];
      return { executable: "cargo", args, argv: ["cargo", ...args] };
    }
    case "clippy-ban": {
      const args = [...banGateArgv(root).cargoArgs];
      const separator = args.indexOf("--");
      assert.ok(separator >= 0, "clippy command lacks the cargo/rustc separator");
      args.splice(separator, 0, "--message-format=json");
      return { executable: "cargo", args, argv: ["cargo", ...args] };
    }
    case "precision-family":
    case "precision-authority": {
      const args = ["--import", "tsx", "scripts/check-rust-precision-authority.ts"];
      return { executable: process.execPath, args, argv: ["node", ...args] };
    }
    case "fs-acquisition-census": {
      const args = ["--import", "tsx", "scripts/check-rust-fs-acquisition-census.ts"];
      return { executable: process.execPath, args, argv: ["node", ...args] };
    }
    case "write-safety": {
      const args = ["--import", "tsx", "scripts/check-rust-omena-write-safety.ts"];
      return { executable: process.execPath, args, argv: ["node", ...args] };
    }
  }
}

function normalizedOutput(value: string, treeRoot: string): string {
  const roots = [
    [realpathSync(treeRoot), "<TREE>"],
    [treeRoot, "<TREE>"],
    [realpathSync(repoRoot), "<REPO>"],
    [repoRoot, "<REPO>"],
  ] as const;
  let normalized = value;
  for (const [root, replacement] of [...roots].sort(
    ([left], [right]) => right.length - left.length,
  )) {
    normalized = normalized.replaceAll(root, replacement);
  }
  return normalized.replaceAll(os.homedir(), "<USER_HOME>");
}

const began = performance.now();
const attempts = new AsyncLocalStorage<{
  attempt: Record<string, unknown>;
  lane: "reader" | "writer";
  target: string;
}>();
const phases: Array<{
  id: string;
  replay: number;
  prepareMs: number;
  runMs: number;
  cleanupMs: number;
}> = [];
const startedMs = () => Math.round(performance.now() - began);

async function executeCommand(root: string, spec: CommandSpec): Promise<CommandReceipt> {
  const context = attempts.getStore();
  const cargoTargetDir =
    context?.target ??
    path.resolve(process.env.CARGO_TARGET_DIR || path.join(repoRoot, "rust/target"));
  const executionId = randomUUID();
  const start = startedMs();
  const childEnvironment = {
    ...process.env,
    CARGO_INCREMENTAL: "0",
    CARGO_TARGET_DIR: cargoTargetDir,
    CARGO_TERM_COLOR: "never",
    NO_COLOR: "1",
  };
  const meter =
    (process.platform === "darwin" || process.platform === "linux") && existsSync("/usr/bin/time");
  const directory = mkdtempSync(path.join(os.tmpdir(), "omena-command-"));
  const stats = path.join(directory, "time");
  const mac = process.platform === "darwin";
  const flags = mac
    ? ["-lp", "-o", stats]
    : ["-o", stats, "-f", "user %U\nsys %S\n%M maximum resident set size"];
  const run = async () =>
    new Promise<{
      stdout: string;
      stderr: string;
      status: number;
      signal: string | null;
      error: string | null;
    }>((resolve) => {
      execFile(
        meter ? "/usr/bin/time" : spec.executable,
        meter ? [...flags, spec.executable, ...spec.args] : spec.args,
        {
          cwd: root,
          encoding: "utf8",
          env: childEnvironment,
          maxBuffer: 256 * 1024 * 1024,
        },
        (error, stdout, stderr) => {
          resolve({
            stdout,
            stderr,
            status: error ? (typeof error.code === "number" ? error.code : 127) : 0,
            signal: error?.signal ?? null,
            error: error && typeof error.code !== "number" ? error.message : null,
          });
        },
      );
    });
  let info = "";
  const result = await run().finally(() => {
    try {
      if (meter && existsSync(stats)) info = readFileSync(stats, "utf8");
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });
  const cpu = info.match(/^user\s+([0-9.]+)\s+sys\s+([0-9.]+)/mu);
  const rss = info.match(/^\s*(\d+)\s+maximum resident set size/mu);
  const stdout = normalizedOutput(result.stdout, root);
  const stderr = normalizedOutput(result.stderr, root);
  // GNU time returns 128 + signal. BSD time reports signal termination in
  // the measurements. Never credit a killed checker as an expected refusal.
  const interrupted = info.match(
    /(?:Command terminated by signal |terminated abnormally with signal )([0-9]+)/iu,
  );
  const exitCode = result.status;
  const receipt: CommandReceipt = {
    executionId,
    timing: {
      startedMs: start,
      elapsedMs: startedMs() - start,
      cpuSeconds: cpu ? Number(cpu[1]) + Number(cpu[2]) : null,
      maxRssBytes: rss ? Number(rss[1]) * (mac ? 1 : 1024) : null,
      reportedLockWait: stderr.includes("waiting for file lock"),
    },
    argv: spec.argv,
    cwd: ".",
    // Bind inherited compiler, linker, SDK and cache settings handed to spawn.
    // Sensitive values are digest-bound without publishing credentials.
    environment: Object.fromEntries(
      Object.entries(childEnvironment)
        .filter(
          ([key, value]) =>
            value !== undefined &&
            /^(?:RUST(?:C|DOC|UP)(?:_|$)|RUST(?:DOC)?FLAGS$|CARGO_|SCCACHE_|OMENA_(?:SCCACHE|MACOS_NATIVE_DEVELOPER_DIR)$|DEVELOPER_DIR$|SDKROOT$|MACOSX_DEPLOYMENT_TARGET$|(?:CC|CXX|AR|LD|CFLAGS|CXXFLAGS|LDFLAGS)(?:_|$)|NO_COLOR$|PATH$)/u.test(
              key,
            ),
        )
        .toSorted(([left], [right]) => compareCodePoint(left, right))
        .map(([key, value]) => [
          key,
          /TOKEN|SECRET|PASSWORD|CREDENTIAL|ACCESS_KEY|PRIVATE_KEY/iu.test(key)
            ? `<REDACTED_SHA256:${sha256(value!)}>`
            : key === "CARGO_TARGET_DIR" && context?.lane === "reader"
              ? "<ISOLATED_METADATA_TARGET>"
              : normalizedOutput(value!, root),
        ]),
    ),
    exitCode,
    stdout,
    stderr,
    signal: result.signal ?? interrupted?.[1] ?? null,
    spawnError: result.error ? normalizedOutput(String(result.error), root) : null,
  };
  executionJournal.push({ attempt: context?.attempt ?? currentAttempt, command: receipt });
  assert.ok(
    !receipt.signal && !receipt.spawnError && exitCode < 126,
    "S0 child did not complete normally " +
      JSON.stringify({
        argv: receipt.argv,
        signal: receipt.signal,
        error: receipt.spawnError,
        exitCode,
      }) +
      "\n" +
      stderr,
  );
  return receipt;
}

function commandEvidence(receipt: CommandReceipt): CommandEvidence {
  return {
    argv: receipt.argv,
    cwd: receipt.cwd,
    environment: receipt.environment,
    exitCode: receipt.exitCode,
    stdoutSha256: sha256(receipt.stdout),
    stderrSha256: sha256(receipt.stderr),
  };
}

function callIdentity(site: RegisteredCallSite): string {
  return [site.crate, site.file, site.item, site.member, String(site.ordinal)].join("|");
}

async function familyPopulationReceipt(
  root: string,
  row: S0Row,
  authority: Authority,
): Promise<FamilyPopulationReceipt | null> {
  if (row.gate.kind !== "precision-family") return null;

  const args = ["--import", "tsx", "scripts/check-rust-precision-authority.ts", "--print-baseline"];
  const command = await executeCommand(root, {
    executable: process.execPath,
    args,
    argv: ["node", ...args],
  });
  assert.equal(command.exitCode, 0, "family population derivation failed");
  const population = JSON.parse(command.stdout) as {
    familyCallSites: readonly RegisteredCallSite[];
  };
  assert.ok(Array.isArray(population.familyCallSites), "family population is absent");
  const registered = new Set(authority.precision.familyCallSites.map(callIdentity));
  const newCallSites = population.familyCallSites.filter(
    (site) => !registered.has(callIdentity(site)),
  );
  const relevantCallSites =
    row.gate.familyMemberKind === "test"
      ? newCallSites.filter(({ member }) => member === "from_axes_for_tests")
      : newCallSites.filter(({ member }) => member !== "from_axes_for_tests");
  assert.ok(relevantCallSites.length >= 1, "injected family call site is absent");
  const touchedRustFiles = new Set(
    row.mutations.map(({ file }) => file).filter((file) => file.endsWith(".rs")),
  );
  const observedFiles = new Set(relevantCallSites.map(({ file }) => file));
  assert.deepEqual(
    [...observedFiles].toSorted(compareCodePoint),
    [...touchedRustFiles].toSorted(compareCodePoint),
    "injected family call coverage diverged",
  );
  return { command, newCallSites };
}

function validateCompiler(
  receipt: CommandReceipt,
  expected: Extract<Expected, { code: string }>,
): string {
  const diagnostics = receipt.stdout
    .split("\n")
    .filter(Boolean)
    .flatMap((line) => {
      try {
        return [JSON.parse(line) as Record<string, unknown>];
      } catch {
        return [];
      }
    })
    .filter((entry) => entry.reason === "compiler-message")
    .map((entry) => entry.message as Record<string, unknown>)
    .filter((message) => {
      const code = message.code as { code?: string } | null;
      return code?.code === expected.code && JSON.stringify(message).includes(expected.type);
    });
  assert.ok(receipt.exitCode !== 0, `compiler row unexpectedly compiled ${expected.code}`);
  assert.ok(
    diagnostics.length >= 1,
    `compiler diagnostic absent ${expected.code} ${expected.type}`,
  );
  return `${expected.code}:${expected.type}`;
}

function validateClippy(
  receipt: CommandReceipt,
  expected: Extract<Expected, { methods: readonly string[] }>,
): string {
  const output = `${receipt.stdout}\n${receipt.stderr}`;
  assert.equal(
    receipt.exitCode,
    101,
    `clippy row did not fail with exit 101\n${output.slice(-4_000)}`,
  );
  const diagnostics = receipt.stdout.split("\n").flatMap((line) => {
    try {
      const entry = JSON.parse(line);
      return entry.reason === "compiler-message" &&
        entry.message?.code?.code === "clippy::disallowed_methods"
        ? [entry.message]
        : [];
    } catch {
      return [];
    }
  });
  for (const method of expected.methods) {
    assert.ok(
      diagnostics.some(
        (message) =>
          message.level === "error" &&
          message.message === `use of a disallowed method \`${method}\``,
      ),
      `clippy DefId diagnostic absent ${method}\n${output.slice(-4_000)}`,
    );
  }
  return expected.methods.map((method) => `clippy:${method}`).join(",");
}

function validateInstrument(
  receipt: CommandReceipt,
  expected: Exclude<Expected, { code: string } | { methods: readonly string[] }>,
): string {
  assert.ok(receipt.exitCode !== 0, "instrument row unexpectedly passed");
  const output = `${receipt.stdout}\n${receipt.stderr}`;
  if ("refusal" in expected) {
    assert.ok(output.includes(expected.refusal), `instrument refusal absent ${expected.refusal}`);
    return expected.refusal;
  }
  const line = output.split("\n").find((candidate) => candidate.includes(expected.refusalPrefix));
  assert.ok(
    line,
    `instrument refusal prefix absent ${expected.refusalPrefix}\n${output.slice(-4_000)}`,
  );
  return line.slice(line.indexOf(expected.refusalPrefix)).trim();
}

function validateExpected(receipt: CommandReceipt, expected: Expected, gate: Gate): string {
  validateExitCode(receipt, gate);
  if ("code" in expected) return validateCompiler(receipt, expected);
  if ("methods" in expected) return validateClippy(receipt, expected);
  return validateInstrument(receipt, expected);
}

function firstAssertion(receipt: CommandReceipt): string | null {
  if (receipt.exitCode === 0) return null;
  const lines = `${receipt.stderr}\n${receipt.stdout}`.split("\n");
  const index = lines.findIndex((line) => /AssertionError(?:\s+\[[^\]]+\])?:/u.test(line));
  if (index < 0) return null;
  const line = lines[index]!;
  const inline = line.slice(line.indexOf(":") + 1).trim();
  if (inline) return inline;
  return (
    lines
      .slice(index + 1)
      .find((candidate) => candidate.trim().length > 0)
      ?.trim() ?? null
  );
}

async function validateDemotion(): Promise<AuthorityValidationReceipt["demotion"]> {
  const gateId = "rust/precision-floor" as const;
  const declarations = DECLARED_CHECK_GATES.filter(({ id }) => id === gateId);
  assert.equal(declarations.length, 1, `demotion declared not derived ${gateId}`);
  const declaration = declarations[0]!;
  assert.ok(
    declaration.ciTier === "manual" &&
      typeof declaration.ciReason === "string" &&
      declaration.ciReason.trim().length >= 1 &&
      !Object.hasOwn(declaration, "strength") &&
      !Object.hasOwn(declaration, "cadence") &&
      !Object.hasOwn(declaration, "ciGroup"),
    `demotion declared not derived ${gateId}`,
  );

  const cli = "packages/check-orchestrator/src/cli/main.ts";
  const listArgs = ["--import", "tsx", cli, "list", "--json"];
  const listCommand = await executeCommand(repoRoot, {
    executable: process.execPath,
    args: listArgs,
    argv: ["node", ...listArgs],
  });
  assert.equal(listCommand.exitCode, 0, `demotion manifest list failed:\n${listCommand.stderr}`);
  const listed = JSON.parse(listCommand.stdout) as readonly Record<string, unknown>[];
  const lifecycleRows = listed.filter(({ id }) => id === gateId);
  assert.equal(lifecycleRows.length, 1, `demotion declared not derived ${gateId}`);
  const lifecycle = lifecycleRows[0]!;
  assert.ok(
    lifecycle.ciTier === "manual" &&
      lifecycle.cadence === "manual" &&
      lifecycle.strength === "advisory" &&
      lifecycle.cadenceSource === "derived" &&
      lifecycle.strengthSource === "derived",
    `demotion declared not derived ${gateId}`,
  );

  const ciWorkflow = readFileSync(path.join(repoRoot, ".github/workflows/ci.yml"), "utf8");
  const directReferences = [
    ...ciWorkflow.matchAll(/(?:^|[\s"'])rust\/precision-floor(?=$|[\s"'])/gmu),
    ...ciWorkflow.matchAll(/(?:^|[\s"'])check:rust-precision-floor(?=$|[\s"'])/gmu),
  ];
  assert.equal(
    directReferences.length,
    0,
    `demotion declared not derived ${gateId}: ci workflow reference`,
  );

  const doctorArgs = ["--import", "tsx", cli, "doctor", "--json"];
  const doctorCommand = await executeCommand(repoRoot, {
    executable: process.execPath,
    args: doctorArgs,
    argv: ["node", ...doctorArgs],
  });
  assert.equal(
    doctorCommand.exitCode,
    0,
    `demotion manifest doctor failed:\n${doctorCommand.stderr}`,
  );
  const doctor = JSON.parse(doctorCommand.stdout) as { readonly errorCount: number };
  assert.equal(doctor.errorCount, 0, `demotion manifest errors ${doctor.errorCount}`);

  return {
    id: gateId,
    ciTier: "manual",
    cadence: "manual",
    strength: "advisory",
    cadenceSource: "derived",
    strengthSource: "derived",
    manifestErrorCount: 0,
    ciWorkflowDirectReferenceCount: 0,
    listCommand: commandEvidence(listCommand),
    doctorCommand: commandEvidence(doctorCommand),
  };
}

async function validateCurrentAuthority(authority: Authority): Promise<AuthorityValidationReceipt> {
  assert.equal(
    authority.retiredInstrument.path,
    RETIRED_INSTRUMENT.path,
    "retired instrument path drifted",
  );
  const checker = safeRelativeFile(repoRoot, RETIRED_INSTRUMENT.path);
  const checkerBytes = readFileSync(checker);
  const checkerDigest = sha256(checkerBytes);
  const pinnedBytes = git(repoRoot, [
    "show",
    `${RETIRED_INSTRUMENT.pin}:${RETIRED_INSTRUMENT.path}`,
  ]);
  assert.equal(
    checkerDigest,
    sha256(pinnedBytes),
    `retired instrument edited ${RETIRED_INSTRUMENT.path}`,
  );
  assert.equal(
    authority.retiredInstrument.baselineSha256,
    sha256(pinnedBytes),
    "retired instrument metadata digest drifted",
  );

  const inventory = checkerInventory(authority.retiredInstrument.path, checkerBytes.toString());
  const declaredInventory = authority.countedResidue
    .filter(({ kind }) => kind === "assert" || kind === "blockBody")
    .map(({ identity, kind }) => ({ identity, kind }))
    .toSorted((left, right) =>
      compareCodePoint(`${left.kind}\0${left.identity}`, `${right.kind}\0${right.identity}`),
    );
  const inventoryKeys = inventory.map(({ identity, kind }) => `${kind}:${identity}`);
  const declaredKeys = declaredInventory.map(({ identity, kind }) => `${kind}:${identity}`);
  const inventorySet = new Set(inventoryKeys);
  const declaredSet = new Set(declaredKeys);
  const missing = inventoryKeys.find((key) => !declaredSet.has(key));
  const extra = declaredKeys.find((key) => !inventorySet.has(key));
  assert.ok(
    !missing && !extra && inventoryKeys.length === declaredKeys.length,
    `counted residue not enumerated ${missing ?? extra ?? "row-count"}`,
  );

  const checkerArgs = ["--import", "tsx", authority.retiredInstrument.path];
  const checkerCommand = await executeCommand(repoRoot, {
    executable: process.execPath,
    args: checkerArgs,
    argv: ["node", ...checkerArgs],
  });
  assert.equal(checkerCommand.exitCode, 1, "retired instrument witness did not assert");
  const witness = firstAssertion(checkerCommand);
  assert.equal(
    witness,
    authority.retiredInstrument.firstFailureWitness,
    "retired instrument first failure witness drifted",
  );

  const demotion = await validateDemotion();
  const precisionArgs = ["--import", "tsx", "scripts/check-rust-precision-authority.ts"];
  const precisionCommand = await executeCommand(repoRoot, {
    executable: process.execPath,
    args: precisionArgs,
    argv: ["node", ...precisionArgs],
  });
  assert.equal(
    precisionCommand.exitCode,
    0,
    `precision authority baseline failed:\n${precisionCommand.stderr}`,
  );
  const precision = JSON.parse(precisionCommand.stdout) as {
    readonly familyCallSiteCount: number;
    readonly deserializationContainerCount: number;
  };
  assert.equal(
    precision.familyCallSiteCount,
    authority.precision.familyCallSites.length,
    "precision family receipt diverged",
  );
  assert.equal(
    precision.deserializationContainerCount,
    authority.precision.deserializationContainers.length,
    "precision container receipt diverged",
  );

  return {
    retiredInstrument: {
      path: authority.retiredInstrument.path,
      sha256: checkerDigest,
      assertCount: inventory.filter(({ kind }) => kind === "assert").length,
      blockBodyCount: inventory.filter(({ kind }) => kind === "blockBody").length,
      firstFailureWitness: witness,
      command: commandEvidence(checkerCommand),
    },
    demotion,
    precision: {
      familyCallSiteCount: precision.familyCallSiteCount,
      deserializationContainerCount: precision.deserializationContainerCount,
      command: {
        ...commandEvidence(precisionCommand),
        stdout: precisionCommand.stdout,
        stderr: precisionCommand.stderr,
      },
    },
  };
}

function expectedStrings(expected: Expected): string[] {
  if ("code" in expected) return [expected.code, expected.type];
  if ("methods" in expected)
    return expected.methods.map((method) => `use of a disallowed method \`${method}\``);
  return ["refusal" in expected ? expected.refusal : expected.refusalPrefix];
}

function historicalChecker(authority: Authority) {
  assert.match(
    authority.baselineWriteSafety.revision,
    /^[a-f0-9]{40}$/u,
    "invalid historical revision",
  );
  safeRelativeFile(repoRoot, authority.baselineWriteSafety.path);
  const historical = Buffer.from(
    git(repoRoot, [
      "show",
      `${authority.baselineWriteSafety.revision}:${authority.baselineWriteSafety.path}`,
    ]),
  );
  assert.equal(
    sha256(historical),
    authority.baselineWriteSafety.sha256,
    "baseline checker digest drifted",
  );
  return historical;
}

function preflight(authority: Authority, controls: readonly ProofControl[]) {
  const start = performance.now();
  const head = git(repoRoot, ["rev-parse", "HEAD"]).trim();
  const historical = historicalChecker(authority);
  const pinned = git(repoRoot, ["show", RETIRED_INSTRUMENT.pin + ":" + RETIRED_INSTRUMENT.path]);
  assert.equal(
    sha256(pinned),
    authority.retiredInstrument.baselineSha256,
    "retired instrument digest drifted",
  );
  const installed = path.join(repoRoot, "node_modules");
  assert.ok(
    existsSync(installed) && existsSync(path.join(installed, "tsx/package.json")),
    "workspace node_modules is unavailable",
  );
  function run(executable: string, args: string[]) {
    const check = spawnSync(executable, args, { cwd: repoRoot, encoding: "utf8" });
    assert.equal(
      check.status,
      0,
      "prerequisite unavailable " + executable + " " + args[0] + " " + check.stderr,
    );
    return check.stdout.trim();
  }
  const toolchain = readFileSync(path.join(repoRoot, "rust-toolchain.toml"), "utf8").match(
    /channel\s*=\s*"([^"]+)"/u,
  )?.[1];
  const rustc = run("rustc", ["-Vv"]);
  assert.equal(rustc.split(" ")[1], toolchain, "rustc release does not match rust-toolchain");
  const cargo = run("cargo", ["--version"]);
  const clippy = run("cargo", ["clippy", "--version"]);
  const metadata = JSON.parse(
    run("cargo", [
      "metadata",
      "--no-deps",
      "--locked",
      "--all-features",
      "--format-version",
      "1",
      "--manifest-path",
      "rust/Cargo.toml",
    ]),
  );
  const packages = new Set(metadata.packages.map((entry: { name: string }) => entry.name));
  for (const row of authority.s0Rows)
    if (row.gate.package)
      assert.ok(packages.has(row.gate.package), "missing mutation package " + row.gate.package);
  const features = sha256(
    JSON.stringify(
      metadata.packages.map((entry: { name: string; features: unknown }) => [
        entry.name,
        entry.features,
      ]),
    ),
  );
  const recipes = new Map<string, string>();
  const dir = mkdtempSync(path.join(os.tmpdir(), "omena-s0-anchors-"));
  const tree = new Set(git(repoRoot, ["ls-tree", "-r", "-z", "--name-only", head]).split("\0"));
  const contents = new Map<string, string>();
  try {
    for (const recipe of [...authority.s0Rows, ...controls]) {
      assert.match(recipe.id, /^[a-zA-Z0-9_-]+$/u, "invalid scratch label");
      assert.ok(!recipes.has(recipe.id), "duplicate mutation recipe " + recipe.id);
      const target = path.join(dir, recipe.id);
      mkdirSync(target);
      for (const relative of new Set(recipe.mutations.map((m) => m.file))) {
        if (!tree.has(relative)) continue;
        let text = contents.get(relative);
        if (text === undefined) {
          text = git(repoRoot, ["show", head + ":" + relative]);
          contents.set(relative, text);
        }
        applyMutations(target, [{ kind: "create", file: relative, text }]);
      }
      const touched = applyMutations(target, recipe.mutations);
      recipes.set(recipe.id, sha256(JSON.stringify(inputFiles(target, touched))));
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  return {
    head,
    rustc,
    cargo,
    clippy,
    node: process.version,
    features,
    historical: sha256(historical),
    recipes,
    wallMs: Math.round(performance.now() - start),
  };
}

async function baselineReceipt(
  root: string,
  authority: Authority,
  expected: Expected,
): Promise<NonNullable<RowExecutionReceipt["baselineWriteSafety"]>> {
  const checker = safeRelativeFile(root, authority.baselineWriteSafety.path);
  const current = readFileSync(checker);
  const historical = historicalChecker(authority);
  // The pinned scanner walks the former server tree unconditionally. Empty
  // directories have no Git representation. Never invent, mask or remove a
  // tracked entry (including a broken symlink), or touch the live checkout.
  const emptyRoots: string[] = [];
  const legacy = path.join(root, "server");
  if (!lstatSync(legacy, { throwIfNoEntry: false })) {
    assert.equal(
      git(root, ["ls-tree", "HEAD", "--", "server"]),
      "",
      "historical scanner input missing from checkout",
    );
    mkdirSync(legacy);
    emptyRoots.push("server");
  }
  let receipt: CommandReceipt;
  try {
    writeFileSync(checker, historical);
    const args = ["--import", "tsx", authority.baselineWriteSafety.path];
    receipt = await executeCommand(root, {
      executable: process.execPath,
      args,
      argv: ["node", ...args],
    });
  } finally {
    writeFileSync(checker, current);
    if (emptyRoots.length) rmdirSync(legacy);
  }
  const assertion = firstAssertion(receipt);
  if (receipt.exitCode !== 0) {
    assert.ok(assertion, "baseline write-safety RED has no machine-recorded assertion");
  }
  for (const expectedText of expectedStrings(expected)) {
    assert.notEqual(
      assertion,
      expectedText,
      "baseline assertion equals the row's own expected text",
    );
  }
  return {
    checkerSha256: authority.baselineWriteSafety.sha256,
    emptyRoots,
    verdict: receipt.exitCode === 0 ? "GREEN" : "RED",
    assertion,
    command: receipt,
  };
}

function treeDigest(
  files: readonly { path: string; sha256: string }[],
  argv: readonly string[],
): string {
  return sha256(`${JSON.stringify(files)}\0${JSON.stringify(argv)}`);
}

async function withScratchMutation<T>(
  label: string,
  replay: number,
  scratchParent: string,
  mutations: readonly Mutation[],
  run: (root: string, touched: readonly string[]) => Promise<T>,
): Promise<T> {
  const started = startedMs();
  let ready = started;
  const root = path.join(scratchParent, `${String(replay).padStart(2, "0")}-${label}`);
  assert.ok(prepared, "scratch requires preflight");
  git(repoRoot, [
    "-c",
    "core.autocrlf=false",
    "worktree",
    "add",
    "--detach",
    "--quiet",
    root,
    prepared.head,
  ]);
  try {
    assert.deepEqual(changedPaths(root), [], `scratch baseline is dirty ${label}`);
    const nodeModules = path.join(repoRoot, "node_modules");
    assert.ok(existsSync(nodeModules), "workspace node_modules is unavailable");
    symlinkSync(
      nodeModules,
      path.join(root, "node_modules"),
      process.platform === "win32" ? "junction" : "dir",
    );
    const touched = applyMutations(root, mutations);
    assert.deepEqual(changedPaths(root), touched, `injected file set diverged ${label}`);
    assert.equal(
      sha256(JSON.stringify(inputFiles(root, touched))),
      prepared.recipes.get(label),
      "injected inputs differ from preflight " + label,
    );
    ready = startedMs();
    const result = await run(root, touched);
    assert.deepEqual(changedPaths(root), touched, `control mutated injected file set ${label}`);
    return result;
  } finally {
    const cleanup = startedMs();
    git(repoRoot, ["worktree", "remove", "--force", root]);
    assert.ok(!existsSync(root), "scratch checkout retained after cleanup");
    phases.push({
      id: label,
      replay,
      prepareMs: ready - started,
      runMs: cleanup - ready,
      cleanupMs: startedMs() - cleanup,
    });
  }
}

async function runRow(
  row: S0Row,
  replay: number,
  scratchParent: string,
  authority: Authority,
): Promise<RowExecutionReceipt> {
  const context = attempts.getStore()!;
  return withScratchMutation(
    row.id,
    replay,
    scratchParent,
    row.mutations,
    async (root, touched) => {
      const files = inputFiles(root, touched);
      const spec = commandFor(root, row);
      const inputTreeDigest = treeDigest(files, spec.argv);
      Object.assign(context.attempt, { inputFiles: files, inputTreeDigest });
      const familyPopulation = await familyPopulationReceipt(root, row, authority);
      const command = await executeCommand(root, spec);
      const observedSignature = validateExpected(command, row.expected, row.gate);
      assert.deepEqual(inputFiles(root, touched), files, `gate mutated injected inputs ${row.id}`);
      const baselineWriteSafety = needsBaselineWriteSafety(row)
        ? await baselineReceipt(root, authority, row.expected)
        : null;
      assert.deepEqual(
        changedPaths(root),
        touched,
        `baseline replay mutated injected inputs ${row.id}`,
      );
      return {
        rowId: row.id,
        replay,
        home: expectedHome(row.expected),
        inputFiles: files,
        inputTreeDigest,
        familyPopulation,
        command,
        observedSignature,
        baselineWriteSafety,
      };
    },
  );
}

interface ProofControl {
  readonly id: string;
  readonly mutations: readonly Mutation[];
  readonly command: CommandSpec;
  readonly expectedExit: number;
  readonly expectedText: string;
  readonly mustCompile?: CommandSpec;
}

function proofControls(authority: Authority): ProofControl[] {
  const nodeCommand = (script: string, ...options: string[]): CommandSpec => {
    const args = ["--import", "tsx", script, ...options];
    return { executable: process.execPath, args, argv: ["node", ...args] };
  };
  const cargoCommand = (
    operation: string,
    packageName: string,
    ...options: string[]
  ): CommandSpec => {
    const args = [
      operation,
      "--locked",
      "--manifest-path",
      "rust/Cargo.toml",
      "-p",
      packageName,
      ...options,
    ];
    return { executable: "cargo", args, argv: ["cargo", ...args] };
  };
  const authorityCommand = nodeCommand(
    "scripts/check-rust-census-instrument-s0.ts",
    "--authority-only",
  );
  const precisionPath = "rust/crates/omena-evidence-graph/src/analysis_precision.rs";
  const doctests = cargoCommand("test", "omena-evidence-graph", "--doc");
  const controls: ProofControl[] = [
    {
      id: "axis-positive-twins",
      mutations: [],
      command: doctests,
      expectedExit: 0,
      expectedText: "test result: ok.",
    },
  ];
  const casesPath = "scripts/lib/precision-exercise-cases.ts";
  const casesSource = readFileSync(path.join(repoRoot, casesPath), "utf8");
  const firstCase = casesSource.match(
    /  \{\n    id: "([^"]+)",[\s\S]*?    pointId:\s*"([^"]+)"[\s\S]*?\n  \},\n/u,
  );
  assert.ok(firstCase, "precision co-edit control has no authored case");
  const removedId = firstCase[1]!;
  const removedPoint = firstCase[2]!;
  controls.push({
    id: "precision-no-probe-coedit",
    mutations: [
      { kind: "replace", file: casesPath, match: firstCase[0], replacement: "" },
      {
        kind: "replace",
        file: casesPath,
        match: "export const PRECISION_UNOBSERVABLE_POINTS = [",
        replacement:
          "export const PRECISION_UNOBSERVABLE_POINTS = [\n  " + JSON.stringify(removedPoint) + ",",
      },
      {
        kind: "replace",
        file: "scripts/lib/precision-exercise-baseline.ts",
        match: "  " + JSON.stringify(removedId) + ",\n",
        replacement: "",
      },
      {
        kind: "json-set",
        file: "rust/census-instrument-s0.json",
        valuePath: ["countedResidue"],
        value: [
          ...authority.countedResidue,
          {
            identity: "precision-no-probe:" + removedPoint,
            kind: "precision-no-probe",
            owner: "Precision co-edit refusal fixture",
            reason: "Candidate co-edits its former live ratchet operands.",
          },
        ],
      },
    ],
    command: nodeCommand("scripts/check-rust-precision-exercise.ts", "--inventory"),
    expectedExit: 1,
    expectedText: "no-probe population grew " + removedPoint,
  });
  const diagnosticFile = "rust/crates/omena-query/src/types.rs";
  const diagnosticSource = readFileSync(path.join(repoRoot, diagnosticFile), "utf8");
  const diagnosticFn = rustNamedFunctions(diagnosticSource, "crate").find(
    ({ shortName }) => shortName === "source_diagnostic_precision",
  );
  assert.ok(diagnosticFn, "precision emission control has no source producer");
  const extraProducer = diagnosticSource
    .slice(diagnosticFn.start, diagnosticFn.end)
    .replace(/\bsource_diagnostic_precision\b/u, "unregistered_precision_return")
    .replace(/\s+/gu, " ");
  controls.push({
    id: "precision-unregistered-emission",
    mutations: [
      { kind: "append", file: diagnosticFile, text: "\n" + extraProducer + "\n" },
      {
        kind: "json-set",
        file: "rust/census-instrument-s0.json",
        valuePath: ["precision", "familyCallSites"],
        value: [
          ...authority.precision.familyCallSites,
          {
            crate: "omena-query",
            file: diagnosticFile,
            item: "crate::types::unregistered_precision_return",
            member: "from_axes",
            ordinal: 1,
            owner: "Precision emission refusal fixture",
          },
        ],
      },
    ],
    command: nodeCommand("scripts/check-rust-precision-authority.ts"),
    expectedExit: 1,
    expectedText:
      "unregistered precision emission point omena-query::crate::types::unregistered_precision_return",
  });
  const constructorStart = diagnosticSource.indexOf(
    "AnalysisPrecisionV1::from_axes(",
    diagnosticFn.bodyStart,
  );
  assert.ok(
    constructorStart > diagnosticFn.bodyStart && constructorStart < diagnosticFn.end,
    "precision removal control has no constructor",
  );
  const constructorOpen = diagnosticSource.indexOf("(", constructorStart);
  const constructorEnd = matchingRustDelimiter(diagnosticSource, constructorOpen, "(", ")") + 1;
  controls.push({
    id: "precision-removed-emission",
    mutations: [
      {
        kind: "replace",
        file: diagnosticFile,
        match: diagnosticSource.slice(constructorStart, constructorEnd),
        replacement: "AnalysisPrecisionV1::unknown()",
      },
      {
        kind: "json-set",
        file: "rust/census-instrument-s0.json",
        valuePath: ["precision", "familyCallSites"],
        value: authority.precision.familyCallSites.map((site) =>
          site.file === diagnosticFile &&
          site.item === "crate::types::source_diagnostic_precision" &&
          site.member === "from_axes"
            ? { ...site, member: "unknown" }
            : site,
        ),
      },
    ],
    command: nodeCommand("scripts/check-rust-precision-authority.ts"),
    expectedExit: 1,
    expectedText: "precision emission point census drift",
  });
  controls.push({
    id: "precision-emission-nonproduction-decoys",
    mutations: [
      {
        kind: "append",
        file: diagnosticFile,
        text:
          "\n#[cfg(test)]\n" +
          extraProducer +
          "\n/* " +
          extraProducer +
          ' */\nconst PRECISION_CENSUS_DECOY: &str = r#"' +
          extraProducer +
          '"#;\n',
      },
    ],
    command: nodeCommand("scripts/check-rust-precision-authority.ts"),
    expectedExit: 0,
    expectedText: '"product": "rust.precision-authority"',
  });
  for (const [field, type] of [
    ["value_domain", "ValueDomainPrecisionV1"],
    ["flow", "FlowPrecisionV1"],
    ["context", "ContextPrecisionV1"],
    ["provider_completeness", "ProviderCompletenessV1"],
    ["world_assumption", "WorldAssumptionV1"],
    ["revision", "RevisionIdentityV1"],
  ] as const) {
    controls.push({
      id: "axis-public-" + field,
      mutations: [
        {
          kind: "replace",
          file: precisionPath,
          match: "\n    " + field + ": " + type + ",",
          replacement: "\n    pub " + field + ": " + type + ",",
        },
      ],
      mustCompile: cargoCommand("check", "omena-evidence-graph", "--lib"),
      command: doctests,
      expectedExit: 101,
      expectedText: "Test compiled successfully, but it's marked `compile_fail`.",
    });
  }
  for (const [field, type] of [
    ["provider_completeness", "ProviderCompletenessV1"],
    ["world_assumption", "WorldAssumptionV1"],
  ] as const) {
    controls.push({
      id: "semver-declaration-" + field,
      mutations: [
        {
          kind: "replace",
          file: precisionPath,
          match: "\n    " + field + ": " + type + ",",
          replacement: "",
        },
      ],
      command: nodeCommand("scripts/check-rust-release-semver.ts", "--validate-intents-only"),
      expectedExit: 1,
      expectedText: 'is missing evidence "' + field + ": " + type + '"',
    });
  }
  for (const missing of CENSUS_ROW_IDS) {
    controls.push({
      id: "population-without-" + missing,
      mutations: [
        {
          kind: "json-set",
          file: "rust/census-instrument-s0.json",
          valuePath: ["s0Rows"],
          value: authority.s0Rows.filter(({ id }) => id !== missing),
        },
      ],
      command: authorityCommand,
      expectedExit: 1,
      expectedText: "census row missing " + missing,
    });
  }
  const checkerSource = readFileSync(path.join(repoRoot, RETIRED_INSTRUMENT.path), "utf8");
  const assertFrom =
    "assert.match(analysisPrecision, new RegExp(" +
    String.fromCharCode(96) +
    "pub ${field}: ${axisType}" +
    String.fromCharCode(96) +
    ', "u"));';
  const assertTo = 'assert.match(analysisPrecision, new RegExp("", "u"));';
  const mutatedChecker = checkerSource.replace(assertFrom, assertTo);
  assert.notEqual(mutatedChecker, checkerSource, "retired instrument control did not apply");
  controls.push({
    id: "retired-instrument-self-digest",
    mutations: [
      { kind: "replace", file: RETIRED_INSTRUMENT.path, match: assertFrom, replacement: assertTo },
      {
        kind: "json-set",
        file: "rust/census-instrument-s0.json",
        valuePath: ["retiredInstrument", "baselineSha256"],
        value: sha256(mutatedChecker),
      },
    ],
    command: authorityCommand,
    expectedExit: 1,
    expectedText: "retired instrument edited " + RETIRED_INSTRUMENT.path,
  });
  const tick = String.fromCharCode(96);
  for (const [index, selection] of [
    'return row.id == "a1";',
    'return row.id === "a1";',
    'return "a1" === row.id;',
    'return ["a1"].includes((row.id));',
    'switch ((row.id)) { case "a1": return true; }',
    "return " + tick + "f" + tick + " === (row.id);",
    'return row.expected.refusal === "binding does not exercise";',
    'const id = "a1"; return row.id === id;',
    'const ids = ["a1"]; return ids.includes(row.id);',
  ].entries()) {
    controls.push({
      id: "literal-row-selector-" + index,
      mutations: [
        {
          kind: "append",
          file: "scripts/check-rust-census-instrument-s0.ts",
          text:
            "\nfunction injectedSelector() { for (const row of authority.s0Rows) { " +
            selection +
            " } }\n",
        },
      ],
      command: authorityCommand,
      expectedExit: 1,
      expectedText: "per-row literal selection is forbidden",
    });
  }
  controls.push({
    id: "literal-row-shared-constant",
    mutations: [
      {
        kind: "append",
        file: "scripts/check-rust-census-instrument-s0.ts",
        text: '\nconst sharedRowId = "a1";\nfunction injectedSharedSelector() { for (const record of authority.s0Rows) { return record.id === sharedRowId; } }\n',
      },
    ],
    command: authorityCommand,
    expectedExit: 1,
    expectedText: "per-row literal selection is forbidden",
  });
  for (const [index, selection] of [
    'for (const { id: token } of authority.s0Rows) { if (token === "a1") {} }',
    'authority.s0Rows.filter(spectralEntry => spectralEntry.id.startsWith("a"));',
    'authority.s0Rows.filter(record => record.id.endsWith("1"));',
    'authority.s0Rows.filter(record => record.id.indexOf("a") >= 0);',
    'authority.s0Rows.filter(record => record.id.lastIndexOf("a") >= 0);',
    "authority.s0Rows.filter(record => record.id.match(/a/));",
    "authority.s0Rows.filter(record => record.id.search(/a/));",
    "authority.s0Rows.filter(record => /a/.test(record.id));",
    "const dispatch: any = {}; for (const record of authority.s0Rows) dispatch[record.id]();",
  ].entries()) {
    controls.push({
      id: "authority-row-selection-" + index,
      mutations: [
        {
          kind: "append",
          file: "scripts/check-rust-census-instrument-s0.ts",
          text: "\nfunction injectedAuthoritySelector() { " + selection + " }\n",
        },
      ],
      command: authorityCommand,
      expectedExit: 1,
      expectedText: "per-row literal selection is forbidden",
    });
  }
  controls.push({
    id: "staging-destination-rewired",
    mutations: [
      {
        kind: "replace",
        file: "rust/crates/omena-cli/src/workspace_edit_transaction.rs",
        match: "write_staged_product_bytes(\n                stage_path.as_path(),",
        replacement: "write_staged_product_bytes(\n                edit.path.as_path(),",
      },
    ],
    mustCompile: cargoCommand("check", "omena-cli"),
    command: nodeCommand("scripts/check-rust-omena-write-safety.ts"),
    expectedExit: 1,
    expectedText:
      "destination sink lost full-call-graph authority crate::workspace_edit_transaction::write_staged_product_bytes#path",
  });
  return controls;
}

function runProofControl(control: ProofControl, scratchParent: string) {
  return withScratchMutation(
    control.id,
    0,
    scratchParent,
    control.mutations,
    async (root, touched) => {
      const files = inputFiles(root, touched);
      const inputTreeDigest = treeDigest(files, control.command.argv);
      Object.assign(attempts.getStore()!.attempt, { inputFiles: files, inputTreeDigest });
      const compilation = control.mustCompile
        ? await executeCommand(root, control.mustCompile)
        : null;
      if (compilation)
        assert.equal(
          compilation.exitCode,
          0,
          "control stopped compiling " + control.id + "\n" + compilation.stderr,
        );
      const command = await executeCommand(root, control.command);
      assert.equal(
        command.exitCode,
        control.expectedExit,
        "proof control lost refusal " + control.id + "\n" + command.stdout + command.stderr,
      );
      assert.ok(
        (command.stdout + command.stderr).includes(control.expectedText),
        "proof control signature missing " + control.id + "\n" + command.stdout + command.stderr,
      );
      assert.deepEqual(
        inputFiles(root, touched),
        files,
        "proof control mutated its operands " + control.id,
      );
      return {
        id: control.id,
        inputFiles: files,
        inputTreeDigest,
        compilation,
        command,
        expectedExit: control.expectedExit,
        expectedText: control.expectedText,
      };
    },
  );
}

function argumentValues(name: string): string[] {
  const values: string[] = [];
  for (let index = 2; index < process.argv.length; index += 1) {
    if (process.argv[index] !== name) continue;
    const value = process.argv[index + 1];
    assert.ok(value && !value.startsWith("--"), `${name} requires a value`);
    values.push(value);
    index += 1;
  }
  return values;
}

let prepared: ReturnType<typeof preflight> | undefined;
const receipts: RowExecutionReceipt[] = [];
const controlReceipts: Awaited<ReturnType<typeof runProofControl>>[] = [];
let currentAttempt: Record<string, unknown> = { kind: "authority-validation" };
const failedAttempts: { attempt: Record<string, unknown>; message: string }[] = [];
const executionJournal: { attempt: Record<string, unknown>; command: CommandReceipt }[] = [];

function writeReceipt(receipt: unknown, failure = false): void {
  const writeTargets = argumentValues("--write");
  assert.ok(writeTargets.length <= 1, "--write may be specified at most once");
  const relative =
    writeTargets[0] ?? (failure ? ".omena-ci/census-instrument-receipt.json" : undefined);
  if (!relative) return;
  const target = safeRelativeFile(repoRoot, relative);
  mkdirSync(path.dirname(target), { recursive: true });
  writeFileSync(target, `${JSON.stringify(receipt, null, 2)}\n`);
}

async function main(): Promise<void> {
  const only = process.argv.includes("--authority-only");
  const head = only ? undefined : git(repoRoot, ["rev-parse", "HEAD"]).trim();
  if (head) assertReplaySource(head);
  assertNoPerRowControlFlow();
  const authorityBytes = readFileSync(authorityPath);
  const authority = JSON.parse(authorityBytes.toString("utf8")) as Authority;
  validateAuthority(authority);
  const controls = only ? [] : proofControls(authority);
  if (!only) {
    prepared = preflight(authority, controls);
    assert.equal(prepared.head, head, "S0 head changed during preflight");
    if (process.argv.includes("--preflight-only")) {
      process.stdout.write(
        JSON.stringify({
          product: "rust.census-instrument-preflight",
          ...prepared,
          recipes: Object.fromEntries(prepared.recipes),
        }) + "\n",
      );
      return;
    }
  }
  const authorityValidation = await validateCurrentAuthority(authority);
  if (process.argv.includes("--authority-only")) {
    process.stdout.write(
      `${JSON.stringify(
        {
          schemaVersion: "0",
          product: "rust.census-instrument-authority",
          authorityValidation,
        },
        null,
        2,
      )}\n`,
    );
    process.exit(0);
  }
  const authorityIds = new Set(authority.s0Rows.map(({ id }) => id));
  const requested = new Set(argumentValues("--row"));
  for (const id of requested) assert.ok(authorityIds.has(id), `unknown requested row ${id}`);
  const controlsOnly = process.argv.includes("--controls-only");
  assert.ok(!controlsOnly || requested.size === 0, "--controls-only cannot select rows");
  const selectedRows = controlsOnly
    ? []
    : authority.s0Rows.filter(({ id }) => requested.size === 0 || requested.has(id));
  assert.ok(controlsOnly || selectedRows.length >= 1, "no S0 rows selected");
  const explicit = argumentValues("--jobs");
  assert.ok(
    explicit.length <= 1 && (!explicit.length || /^[1-4]$/u.test(explicit[0]!)),
    "--jobs must be one integer from 1 to 4",
  );
  // All compiler-backed commands share one writer. Admit one additional
  // metadata reader only on the measured, resource-bounded CI path.
  const jobs = explicit.length
    ? Number(explicit[0])
    : process.env.OMENA_CENSUS_READ_LANE === "1" &&
        os.availableParallelism() >= 4 &&
        process.availableMemory() >= 4 * 1024 ** 3
      ? 2
      : 1;
  const scratchParent = mkdtempSync(path.join(os.tmpdir(), "omena-census-s0-"));
  const tasks: Array<{
    kind: string;
    id: string;
    replay: number;
    reader: boolean;
    execute: () => Promise<void>;
  }> = [];
  // Only metadata/AST inspectors use the independent lane. Everything that
  // may compile, including scanners invoking Clippy, shares one writer.
  if (requested.size === 0)
    for (const control of controls) {
      const reader =
        !control.mustCompile &&
        control.command.executable === process.execPath &&
        control.command.args.some((arg) =>
          [
            "scripts/check-rust-precision-authority.ts",
            "scripts/check-rust-precision-exercise.ts",
            "scripts/check-rust-census-instrument-s0.ts",
            "scripts/check-rust-release-semver.ts",
          ].includes(arg),
        );
      tasks.push({
        kind: "control",
        id: control.id,
        replay: 0,
        reader,
        execute: async () => {
          const result = await runProofControl(control, scratchParent);
          controlReceipts.push(result);
          process.stderr.write(
            "proof control " +
              control.id +
              " observed declared exit " +
              control.expectedExit +
              "\n",
          );
        },
      });
    }
  for (const row of selectedRows)
    for (const replay of [1, 2]) {
      const reader =
        row.gate.kind === "precision-family" || row.gate.kind === "precision-authority";
      tasks.push({
        kind: "row",
        id: row.id,
        replay,
        reader,
        execute: async () => {
          const result = await runRow(row, replay, scratchParent, authority);
          receipts.push(result);
          process.stderr.write(
            "S0 " + row.id + " replay " + replay + "/2 " + result.observedSignature + "\n",
          );
        },
      });
    }
  let stopped = false;
  const failures: unknown[] = [];
  const writerTarget = path.resolve(
    process.env.CARGO_TARGET_DIR || path.join(repoRoot, "rust/target"),
  );
  const runLane = async (queue: typeof tasks, index: number) => {
    while (!stopped) {
      const task = queue.shift();
      if (!task) break;
      const { id, kind, replay, reader } = task;
      const attempt = { id, kind, replay };
      try {
        await attempts.run(
          {
            attempt,
            lane: reader ? "reader" : "writer",
            target: reader ? path.join(scratchParent, "metadata-" + index) : writerTarget,
          },
          task.execute,
        );
      } catch (error) {
        if (!stopped) currentAttempt = attempt;
        stopped = true;
        failedAttempts.push({
          attempt,
          message: error instanceof Error ? error.message : String(error),
        });
        failures.push(error);
      }
    }
  };
  try {
    const readers = tasks.filter((t) => t.reader);
    const queues =
      jobs === 1
        ? [tasks.slice()]
        : [tasks.filter((t) => !t.reader), ...Array.from({ length: jobs - 1 }, () => readers)];
    await Promise.all(queues.map(runLane));
    if (failures.length) throw failures[0];
    assert.equal(phases.length, tasks.length, "incomplete scratch cleanup");
    assert.equal(receipts.length, selectedRows.length * 2, "missed replay");
    assert.equal(
      controlReceipts.length,
      requested.size === 0 ? controls.length : 0,
      "missed control",
    );
    const executionIds = new Set(executionJournal.map((r) => r.command.executionId));
    assert.equal(executionIds.size, executionJournal.length, "reused execution");
    controlReceipts.sort(
      (a, b) => controls.findIndex((c) => c.id === a.id) - controls.findIndex((c) => c.id === b.id),
    );
    receipts.sort(
      (a, b) =>
        selectedRows.findIndex((row) => row.id === a.rowId) -
          selectedRows.findIndex((row) => row.id === b.rowId) || a.replay - b.replay,
    );
    for (const [ordinal, row] of selectedRows.entries()) {
      const first = receipts[2 * ordinal]!,
        second = receipts[2 * ordinal + 1]!;
      assert.deepEqual(
        [first.rowId, first.replay, second.rowId, second.replay],
        [row.id, 1, row.id, 2],
      );
      assert.notEqual(first.command.executionId, second.command.executionId, "replayed receipt");
      assert.equal(
        second.inputTreeDigest,
        first.inputTreeDigest,
        `clean replay input drifted ${row.id}`,
      );
      assert.equal(
        second.command.exitCode,
        first.command.exitCode,
        `clean replay exit drifted ${row.id}`,
      );
      assert.deepEqual(
        second.command.argv,
        first.command.argv,
        `clean replay argv drifted ${row.id}`,
      );
      assert.deepEqual(
        second.command.environment,
        first.command.environment,
        `clean replay environment drifted ${row.id}`,
      );
      assert.equal(
        second.observedSignature,
        first.observedSignature,
        `clean replay signature drifted ${row.id}`,
      );
      assert.deepEqual(
        second.familyPopulation?.newCallSites ?? null,
        first.familyPopulation?.newCallSites ?? null,
        `clean replay family population drifted ${row.id}`,
      );
      assert.deepEqual(
        second.familyPopulation?.command.argv ?? null,
        first.familyPopulation?.command.argv ?? null,
        `clean replay family population argv drifted ${row.id}`,
      );
      assert.deepEqual(
        second.familyPopulation?.command.environment ?? null,
        first.familyPopulation?.command.environment ?? null,
        `clean replay family population environment drifted ${row.id}`,
      );
      assert.deepEqual(
        second.baselineWriteSafety && {
          verdict: second.baselineWriteSafety.verdict,
          assertion: second.baselineWriteSafety.assertion,
          exitCode: second.baselineWriteSafety.command.exitCode,
          argv: second.baselineWriteSafety.command.argv,
          environment: second.baselineWriteSafety.command.environment,
        },
        first.baselineWriteSafety && {
          verdict: first.baselineWriteSafety.verdict,
          assertion: first.baselineWriteSafety.assertion,
          exitCode: first.baselineWriteSafety.command.exitCode,
          argv: first.baselineWriteSafety.command.argv,
          environment: first.baselineWriteSafety.command.environment,
        },
        `clean replay baseline verdict drifted ${row.id}`,
      );
    }
  } finally {
    rmSync(scratchParent, { recursive: true, force: true });
  }

  const primaryReceipts = receipts.filter(({ replay }) => replay === 1);
  assert.equal(
    new Set(primaryReceipts.map(({ inputTreeDigest }) => inputTreeDigest)).size,
    selectedRows.length,
    "row injection tree digests are not unique",
  );
  const executionEvidenceDigests = primaryReceipts.map((receipt) =>
    sha256(
      JSON.stringify({
        inputFiles: receipt.inputFiles,
        inputTreeDigest: receipt.inputTreeDigest,
        argv: receipt.command.argv,
        environment: receipt.command.environment,
        exitCode: receipt.command.exitCode,
        stdout: receipt.command.stdout,
        stderr: receipt.command.stderr,
        observedSignature: receipt.observedSignature,
      }),
    ),
  );
  assert.equal(
    new Set(executionEvidenceDigests).size,
    selectedRows.length,
    "row execution evidence is not unique",
  );

  assertReplaySource(prepared!.head);
  const fullReceipt = {
    schemaVersion: "0",
    product: "rust.census-instrument-s0-receipt",
    authoritySha256: sha256(authorityBytes),
    executorSha256: sha256(readFileSync(fileURLToPath(import.meta.url))),
    prepared: prepared && { ...prepared, recipes: Object.fromEntries(prepared.recipes) },
    bindingRowCount: authority.s0Rows.length,
    executedRowCount: selectedRows.length,
    executionReceiptCount: receipts.length,
    cleanReplayCount: receipts.filter(({ replay }) => replay === 2).length,
    authorityValidation,
    measurement: {
      jobs,
      elapsedMs: startedMs(),
      phases,
      commands: executionJournal.map(({ attempt, command }) => ({
        attempt,
        executionId: command.executionId,
        argv: command.argv,
        ...command.timing,
      })),
    },
    rows: receipts,
    controls: controlReceipts,
  };
  writeReceipt(fullReceipt);

  process.stdout.write(
    `${JSON.stringify(
      {
        schemaVersion: fullReceipt.schemaVersion,
        product: fullReceipt.product,
        bindingRowCount: fullReceipt.bindingRowCount,
        executedRowCount: fullReceipt.executedRowCount,
        executionReceiptCount: fullReceipt.executionReceiptCount,
        cleanReplayCount: fullReceipt.cleanReplayCount,
        receiptSha256: sha256(JSON.stringify(fullReceipt)),
        executorSha256: fullReceipt.executorSha256,
        controlExecutionCount: controlReceipts.length,
        rows: selectedRows.map(({ id }) => {
          const first = receipts.find((receipt) => receipt.rowId === id && receipt.replay === 1)!;
          return {
            id,
            home: first.home,
            inputTreeDigest: first.inputTreeDigest,
            observedSignature: first.observedSignature,
            newFamilyCallSites:
              first.familyPopulation?.newCallSites.map(callIdentity).toSorted(compareCodePoint) ??
              [],
            preGoalVerdict: first.baselineWriteSafety?.verdict ?? null,
            preGoalAssertion: first.baselineWriteSafety?.assertion ?? null,
          };
        }),
      },
      null,
      2,
    )}\n`,
  );
}

main().catch((error: unknown) => {
  writeReceipt(
    {
      schemaVersion: "0",
      product: "rust.census-instrument-s0-receipt",
      status: "failed",
      authoritySha256: existsSync(authorityPath) ? sha256(readFileSync(authorityPath)) : null,
      executorSha256: sha256(readFileSync(fileURLToPath(import.meta.url))),
      failure:
        error instanceof Error
          ? { name: error.name, message: error.message, stack: error.stack }
          : { message: String(error) },
      currentAttempt,
      failedAttempts,
      executionReceiptCount: receipts.length,
      rows: receipts,
      controls: controlReceipts,
      executionJournal,
      phases,
    },
    true,
  );
  throw error;
});
