import {
  planActions,
  inputDigest,
} from "../../../packages/check-orchestrator/src/manifest/actions";
import { execFileSync, spawnSync } from "node:child_process";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import {
  computeCostLedgerDigest,
  bindSummaryCoverage,
  requireSummaryJobs,
  summaryObligations,
  predecessorCost,
  darwinPredecessor,
  DARWIN_NAPI_STEPS,
  findCostLedgerDiagnostics,
  packMeasuredPartition,
  summaryInstrumentedJobNames,
} from "../../../packages/check-orchestrator/src/manifest/cost-ledger";

const repoRoot = path.resolve(__dirname, "../../..");

function ledgerRoot(): string {
  const root = mkdtempSync(path.join(os.tmpdir(), "omena-cost-ledger-"));
  mkdirSync(path.join(root, "packages/check-orchestrator"), { recursive: true });
  cpSync(
    path.join(repoRoot, "packages/check-orchestrator/ci-workflow.json"),
    path.join(root, "packages/check-orchestrator/ci-workflow.json"),
  );
  return root;
}

function coherentLedger(root: string): Record<string, unknown> {
  const body = {
    generatedAt: "2026-08-20",
    sourceRunIds: ["1111111111"],
    gates: [{ gateId: "docs/smoke", p50Ms: 77, p95Ms: 80, sampleCount: 3 }],
    jobs: summaryInstrumentedJobNames(root).map((jobName) => ({
      jobName,
      wallP50Ms: 60_000,
      wallP95Ms: 90_000,
      queueP50Ms: 5_000,
      queueP95Ms: 9_000,
      sampleCount: 3,
    })),
  };
  return {
    schemaVersion: "1",
    product: "omena.check-orchestrator.ci-cost-ledger",
    ...body,
    recordsDigest: computeCostLedgerDigest(body),
  };
}

function writeLedger(root: string, ledger: Record<string, unknown> | null): void {
  const target = path.join(root, "packages/check-orchestrator/ci-cost-ledger.json");
  if (ledger) writeFileSync(target, JSON.stringify(ledger));
}

function codesFor(root: string, today = "2026-08-20"): string[] {
  process.env.OMENA_COST_LEDGER_TODAY = today;
  return findCostLedgerDiagnostics(root).map(
    (diagnostic) => `${diagnostic.severity}:${diagnostic.code}`,
  );
}

function withWriterFixture(
  results: readonly Record<string, unknown>[],
  verify: (fixture: {
    root: string;
    downloads: string;
    run: () => ReturnType<typeof spawnSync>;
  }) => void,
): void {
  const temporaryRoot = mkdtempSync(path.join(os.tmpdir(), "omena-cost-writer-"));
  const root = path.join(temporaryRoot, "repo");
  const bin = path.join(temporaryRoot, "bin");
  const downloads = path.join(temporaryRoot, "downloads.jsonl");
  try {
    execFileSync("git", ["worktree", "add", "--detach", root, "HEAD"], {
      cwd: repoRoot,
      stdio: "ignore",
    });
    for (const file of ["cli/main.ts", "manifest/actions.ts", "manifest/cost-ledger.ts"]) {
      cpSync(
        path.join(repoRoot, "packages/check-orchestrator/src", file),
        path.join(root, "packages/check-orchestrator/src", file),
      );
    }
    symlinkSync(
      path.join(repoRoot, "node_modules"),
      path.join(temporaryRoot, "node_modules"),
      "dir",
    );
    const runId = "1111111111",
      gitSha = "c".repeat(40),
      runAttempt = "2";
    const block = [
      "  fixture:",
      "    steps:",
      "      - run: pnpm omena-check run docs/smoke --summary",
      "      - uses: actions/upload-artifact@v7",
      "        with:",
      "          name: fixture-summary",
      "          path: .omena-ci/check-summary-*.json",
      "          if-no-files-found: error",
    ];
    writeFileSync(
      path.join(root, "packages/check-orchestrator/ci-workflow.json"),
      JSON.stringify({ header: ["jobs:"], jobs: [{ name: "fixture", block }] }),
    );
    const actionPlan = planActions(
      results.map((r) => ({
        member: { id: String(r.title), kind: "gate", command: "echo", executor: "direct" },
        commands: [{ executable: "echo", args: [] }],
      })),
      {
        revision: "fixture",
        environment: "env",
        toolchain: ["node"],
        workflow: [gitSha, runId, runAttempt, "fixture", null],
      },
      { bundle: "docs/smoke", shard: null, partition: null, extraArgsDigest: inputDigest([]) },
      { cpu: 1, memoryMiB: 768 },
    );
    const summary = {
      schemaVersion: "2",
      gitSha,
      runId,
      runAttempt,
      actionPlan,
      bundle: "docs/smoke",
      shard: null,
      runnerPartition: null,
      passedCount: results.filter((r) => r.status === "pass").length,
      failedCount: results.filter((r) => r.status === "fail").length,
      results: results.map((r, index) => ({
        ...r,
        attempts: [
          {
            execution: String(index),
            durationMs: r.durationMs,
            invocation: actionPlan.invocation,
            identity: actionPlan.actions[index]!.identity,
            commandId: actionPlan.actions[index]!.commandIds[0],
            outcome: r.status === "pass" ? "success" : "failure",
            code: r.status === "pass" ? 0 : 1,
          },
        ],
      })),
    };
    mkdirSync(bin);
    writeFileSync(
      path.join(bin, "gh"),
      `#!/usr/bin/env node
const fs = require("node:fs");
const path = require("node:path");
const args = process.argv.slice(2);
if (args[0] === "run" && args[1] === "list") {
  process.stdout.write(JSON.stringify([{ databaseId: 1111111111, headSha:"c".repeat(40),attempt:2 }]));
} else if (args[0] === "api") {
  process.stdout.write(JSON.stringify({ jobs: [{name:"fixture",run_id:1111111111,run_attempt:2,head_sha:"c".repeat(40),conclusion:"success",created_at:"2026-10-01T00:00:00Z", started_at:"2026-10-01T00:00:03Z",completed_at:"2026-10-01T00:00:04Z"}] }));
} else if (args[0] === "run" && args[1] === "download") {
  const dir = args[args.indexOf("--dir") + 1];
  const summary = path.join(dir, "fixture-summary", "check-summary-fixture.json");
  if (fs.existsSync(summary)) process.exit(1);
  fs.mkdirSync(path.dirname(summary), { recursive: true });
  fs.writeFileSync(summary, JSON.stringify(${JSON.stringify(summary)}));
  fs.appendFileSync(${JSON.stringify(downloads)}, JSON.stringify(dir) + "\\n");
} else {
  process.stderr.write("unexpected fixture command: " + JSON.stringify(args));
  process.exit(2);
}
`,
      { mode: 0o755 },
    );
    verify({
      root,
      downloads,
      run: () =>
        spawnSync(
          process.execPath,
          [
            "--import",
            "tsx",
            "./packages/check-orchestrator/src/cli/main.ts",
            "cost-ledger",
            "--write",
            "--",
            "--runs=1",
          ],
          {
            cwd: root,
            encoding: "utf8",
            env: { ...process.env, PATH: `${bin}${path.delimiter}${process.env.PATH ?? ""}` },
            timeout: 60_000,
          },
        ),
    });
  } finally {
    spawnSync("git", ["worktree", "remove", "--force", root], { cwd: repoRoot });
    rmSync(temporaryRoot, { recursive: true, force: true });
  }
}

afterEach(() => {
  delete process.env.OMENA_COST_LEDGER_TODAY;
});

describe("ci cost ledger (g131-S1)", () => {
  it("is quiet on a coherent, fresh, covering ledger", () => {
    const root = ledgerRoot();
    writeLedger(root, coherentLedger(root));
    expect(codesFor(root)).toEqual([]);
  });

  it("RED-PROOF: a missing ledger in an orchestrator-bearing root REDs", () => {
    const root = ledgerRoot();
    expect(codesFor(root)).toContain("error:ci-cost-ledger-missing");
  });

  it("RED-PROOF: a forged duration without a writer re-run is a digest drift", () => {
    const root = ledgerRoot();
    const ledger = coherentLedger(root);
    (ledger["gates"] as { p50Ms: number }[])[0]!.p50Ms = 1;
    writeLedger(root, ledger);
    expect(codesFor(root)).toContain("error:ci-cost-ledger-digest-drift");
  });

  it("NO-WALL-CLOCK: calendar age alone never fails or warns on an otherwise valid ledger", () => {
    const root = ledgerRoot();
    writeLedger(root, coherentLedger(root));
    expect(codesFor(root, "2026-09-20")).toEqual([]);
    expect(codesFor(root, "2026-11-19")).toEqual([]);
    expect(codesFor(root, "2099-01-01")).toEqual([]);
  });

  it("RED-PROOF: a summary-instrumented job with no ledger row is a coverage gap", () => {
    const root = ledgerRoot();
    const ledger = coherentLedger(root);
    (ledger["jobs"] as { jobName: string }[]).shift();
    const body = {
      generatedAt: ledger["generatedAt"],
      sourceRunIds: ledger["sourceRunIds"],
      gates: ledger["gates"],
      jobs: ledger["jobs"],
    };
    ledger["recordsDigest"] = computeCostLedgerDigest(body as never);
    writeLedger(root, ledger);
    expect(codesFor(root)).toContain("error:ci-cost-ledger-coverage-gap");
  });

  it("PARTITION: measured pack respects the target, keeps rest non-empty, and REFUSES single-bin packs", () => {
    const minutes = (value: number) => value * 60_000;
    const partition = packMeasuredPartition(
      [
        { id: "a", p95Ms: minutes(6) },
        { id: "b", p95Ms: minutes(5) },
        { id: "c", p95Ms: minutes(3) },
        { id: "d", p95Ms: minutes(2) },
        { id: "e", p95Ms: minutes(1) },
      ],
      minutes(8),
    );
    // Every named bin respects the target; rest is structurally non-empty.
    for (const bin of partition.named) expect(bin.p95TotalMs).toBeLessThanOrEqual(minutes(8));
    expect(partition.rest.members.length).toBeGreaterThanOrEqual(1);
    // Partition property: named ∪ rest == input, disjoint.
    const all = [...partition.named.flatMap((bin) => bin.members), ...partition.rest.members];
    expect([...all].toSorted()).toEqual(["a", "b", "c", "d", "e"]);
    // A single member larger than the target is FLAGGED, never silent
    // (R2-confirm: neutering overTarget to false must fail here).
    const oversized = packMeasuredPartition(
      [
        { id: "huge", p95Ms: minutes(10) },
        { id: "small-a", p95Ms: minutes(2) },
        { id: "small-b", p95Ms: minutes(3) },
      ],
      minutes(8),
    );
    expect(oversized.named.some((bin) => bin.overTarget)).toBe(true);
    expect(oversized.named.find((bin) => bin.members.includes("huge"))?.overTarget).toBe(true);
    // ...and fitting bins are NOT flagged (no false positive).
    expect(partition.named.every((bin) => !bin.overTarget)).toBe(true);
    // RED: a pack that fits one bin would empty rest — the writer refuses.
    expect(() =>
      packMeasuredPartition(
        [
          { id: "a", p95Ms: minutes(1) },
          { id: "b", p95Ms: minutes(1) },
        ],
        minutes(8),
      ),
    ).toThrow(/rest shard would be empty/u);
    expect(() => packMeasuredPartition([], minutes(8))).toThrow(/empty member set/u);
  });

  it("RED-PROOF: deleting the digest key is a governed shape error, not silence", () => {
    const root = ledgerRoot();
    const ledger = coherentLedger(root);
    delete ledger["recordsDigest"];
    writeLedger(root, ledger);
    expect(codesFor(root)).toContain("error:ci-cost-ledger-invalid-shape");
  });
});

describe("hosted cost completeness", () => {
  const expected = summaryObligations(repoRoot);
  const run = { id: "12", attempt: "4", sha: "b".repeat(40) };
  const jobs = [...new Set(expected.map((row) => row.hostedName))].map((name) => ({
    name,
    run_id: 12,
    run_attempt: 4,
    head_sha: run.sha,
    conclusion: "success",
    created_at: "2026-12-01T01:02:03Z",
    started_at: "2026-12-01T01:02:04Z",
    completed_at: "2026-12-01T01:03:04Z",
  }));
  const action = (row: (typeof expected)[number]) =>
    planActions(
      [
        {
          member: { id: row.bundle, command: "echo", kind: "gate", executor: "direct" },
          commands: [{ executable: "echo", args: row.args }],
        },
      ],
      {
        revision: "candidate",
        toolchain: ["node"],
        workflow: [run.sha, run.id, run.attempt, row.job, row.leg],
        environment: "env",
      },
      {
        bundle: row.bundle,
        shard: row.shard,
        partition: null,
        extraArgsDigest: inputDigest(row.args),
      },
      { cpu: 1, memoryMiB: 512 },
    );
  it("accounts for every summary in a green run independent of download order", () => {
    expect(expected).toHaveLength(53);
    expect(jobs).toHaveLength(27);
    expect([...new Set(expected.map((row) => row.job))].toSorted()).toEqual(
      [...summaryInstrumentedJobNames(repoRoot)].toSorted(),
    );
    requireSummaryJobs(expected, jobs, run);
    const coverage = bindSummaryCoverage(expected);
    for (const row of expected.toReversed())
      expect(coverage.take(row.artifact, action(row))).toEqual(row);
    coverage.finish();
  });
  it("rejects a missing job, a repeated job, stale attempts and failed legs", () => {
    const [first, ...others] = jobs;
    for (const replacement of [
      { run_id: 23 },
      { run_attempt: 2 },
      { head_sha: "d".repeat(40) },
      { conclusion: "cancelled" },
      { completed_at: "" },
    ]) {
      expect(() =>
        requireSummaryJobs(expected, [{ ...first!, ...replacement }, ...others], run),
      ).toThrow(/hosted job/);
    }
    expect(() => requireSummaryJobs(expected, others, run)).toThrow(/hosted job/);
    expect(() => requireSummaryJobs(expected, [...jobs, first!], run)).toThrow(/hosted job/);
  });
  it("refuses a single summary, duplicate invocations, swapped legs and parameter drift", () => {
    const row = expected.find(
      (x) => x.bundle === "rust/product-test-execution" && x.args[0] === "benchmarks",
    )!;
    const other = expected.find((x) => x.bundle === row.bundle && x.args[0] === "workspace")!;
    const closure = expected.find((x) => x.shard === "query-core")!;
    const coverage = bindSummaryCoverage(expected);
    expect(() => coverage.take(row.artifact, action(other))).toThrow(/unexpected/);
    expect(() => coverage.take(row.artifact, action({ ...row, args: other.args }))).toThrow(
      /unexpected/,
    );
    expect(() => coverage.take(closure.artifact, action({ ...closure, shard: "rest" }))).toThrow(
      /unexpected/,
    );
    expect(() => coverage.take(other.artifact, action(row))).toThrow(/unexpected/);
    expect(() => coverage.take(row.artifact, action({ ...row, job: "other" }))).toThrow(
      /unexpected/,
    );
    coverage.take(row.artifact, action(row));
    expect(() => coverage.take(row.artifact, action(row))).toThrow(/duplicate/);
    expect(() => coverage.finish()).toThrow(/missing hosted summaries/);
  });
  it("fails closed on a missing matrix binding and ambiguous uploads", () => {
    const base = ledgerRoot();
    const file = path.join(base, "packages/check-orchestrator/ci-workflow.json");
    const registry = readFileSync(file, "utf8");
    for (const [needle, replacement] of [
      ["OMENA_CI_MATRIX_LEG", "OMENA_WRONG_BINDING"],
      ["if-no-files-found: error", "if-no-files-found: warn"],
      ["rust-contracts-summary-${{ matrix.contracts-shard }}", "same-summary"],
      [
        "fromJSON(needs.preflight.outputs.closure-fast-shards)",
        "fromJSON(needs.unknown.outputs.shards)",
      ],
    ] as const) {
      expect(registry).toContain(needle);
      writeFileSync(file, registry.replace(needle, replacement));
      expect(() => summaryObligations(base)).toThrow();
    }
  });
});

describe("cost ledger writer receipts", () => {
  it("reads summaries downloaded after the initial scan snapshot and isolates repeated downloads", () => {
    withWriterFixture(
      [{ title: "docs/smoke", durationMs: 77, status: "pass", timedOut: false }],
      ({ root, downloads, run }) => {
        const ledgerPath = path.join(root, "packages/check-orchestrator/ci-cost-ledger.json");
        const first = run();
        expect(first.status, String(first.stderr)).toBe(0);
        const bytes = readFileSync(ledgerPath);
        expect(JSON.parse(bytes.toString()).gates).toEqual([
          { gateId: "docs/smoke", p50Ms: 77, p95Ms: 77, sampleCount: 1 },
        ]);
        const second = run();
        expect(second.status, String(second.stderr)).toBe(0);
        expect(readFileSync(ledgerPath)).toEqual(bytes);
        const directories = readFileSync(downloads, "utf8")
          .trim()
          .split("\n")
          .map((line) => JSON.parse(line));
        expect(directories).toHaveLength(2);
        expect(new Set(directories).size).toBe(2);
        for (const directory of directories) expect(existsSync(directory)).toBe(false);
      },
    );
  }, 120_000);

  it("refuses zero passing samples without replacing existing ledger bytes", () => {
    withWriterFixture(
      [
        { title: "docs/failed", durationMs: 77, status: "fail", timedOut: false },
        { title: "docs/timeout", durationMs: 88, status: "pass", timedOut: true },
      ],
      ({ root, run }) => {
        const ledgerPath = path.join(root, "packages/check-orchestrator/ci-cost-ledger.json");
        const before = readFileSync(ledgerPath);
        const result = run();
        expect(result.status).toBe(1);
        expect(String(result.stderr)).toContain(
          "no passing gate summary receipts were read; refusing to replace the cost ledger",
        );
        expect(readFileSync(ledgerPath)).toEqual(before);
      },
    );
  }, 120_000);
});

it("carries only matching Darwin steps until the split job has observed durations", () => {
  const start = (n: number) => new Date(n * 1000).toISOString();
  const steps = DARWIN_NAPI_STEPS.map((name, i) => ({
    name,
    conclusion: "success",
    started_at: start(i * 9 + 4),
    completed_at: start(i * 9 + 7),
  }));
  const job = {
    name: "protocol-matrix (macos-latest)",
    conclusion: "success",
    created_at: start(0),
    started_at: start(1),
    completed_at: start(30),
    steps,
  };
  expect(predecessorCost(job)).toBe(6000);
  for (const input of [
    { ...job, name: "protocol-matrix (windows-latest)" },
    { ...job, conclusion: "cancelled" },
    { ...job, steps: steps.slice(1) },
    { ...job, steps: [...steps, ...steps] },
    { ...job, steps: steps.toReversed() },
    { ...job, steps: steps.map((s) => ({ ...s, conclusion: "skipped" })) },
  ]) {
    expect(predecessorCost(input)).toBeNull();
  }
  const row = darwinPredecessor([6000, 8000, 7000]);
  expect(row).toMatchObject({
    wallP50Ms: null,
    queueP95Ms: null,
    stepTotalP50Ms: 7000,
    stepTotalP95Ms: 8000,
    sampleCount: 3,
  });
  expect(() => darwinPredecessor([])).toThrow();
  const root = ledgerRoot();
  try {
    const ledger = coherentLedger(root);
    const rows = ledger.jobs as Record<string, unknown>[];
    const i = rows.findIndex((job) => job.jobName === "verify-native-darwin");
    rows[i] = { ...row };
    const seal = () => {
      ledger.recordsDigest = computeCostLedgerDigest(
        ledger as unknown as Parameters<typeof computeCostLedgerDigest>[0],
      );
      writeLedger(root, ledger);
      return codesFor(root);
    };
    expect(seal()).toEqual(["warning:ci-cost-ledger-predecessor"]);
    rows[i] = { ...row, wallP50Ms: 0 };
    expect(seal()).toContain("error:ci-cost-ledger-invalid-shape");
    rows[i] = { ...row, steps: row.steps.slice(1) };
    expect(seal()).toContain("error:ci-cost-ledger-coverage-gap");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
