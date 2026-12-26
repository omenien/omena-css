import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import type { CheckDiagnostic } from "./types";
import assert from "node:assert/strict";
import { parse as parseYaml } from "yaml";
import { inputDigest, type ActionPlan, type HostedRun } from "./actions";
import { bundleShardNames } from "./shards";
import { loadCiWorkflowRegistry, renderCiWorkflow } from "./ci-workflow";

// g131-S1: the committed CI cost ledger. Written LOCALLY (gh credentials, no
// CI commit path, no `actions:` grant) by `omena-check cost-ledger --write`
// from real green-run receipts; checked in CI as an ordinary reachable gate
// so the escape-hatch population is untouched. The digest is a TRANSCRIPTION
// seal over the file's own records (an edit without a deliberate re-seal is
// loud) — it does NOT prove provenance: a forger who re-runs the exported
// digest helper passes it. Provenance rests on the pinned sourceRunIds being
// auditable against the GitHub API, which the check does not do (disclosed).

export interface CostLedgerGateRecord {
  readonly gateId: string;
  readonly p50Ms: number;
  readonly p95Ms: number;
  readonly sampleCount: number;
}

export interface MeasuredJobCost {
  readonly jobName: string;
  readonly wallP50Ms: number;
  readonly wallP95Ms: number;
  readonly queueP50Ms: number;
  readonly queueP95Ms: number;
  readonly sampleCount: number;
}

// A split starts with auditable old step timings, never an invented hosted
// wall or queue duration. The first measured run retires the predecessor.
export const DARWIN_NAPI_STEPS = [
  "Run pnpm omena-check run core/build/omena-napi --summary",
  "Run pnpm omena-check run release/check/packaged-omena-napi-crossplatform --summary",
] as const;

interface ImportedJobSteps {
  readonly jobName: "verify-native-darwin";
  readonly predecessor: "protocol-matrix (macos-latest)";
  readonly steps: readonly string[];
  readonly stepTotalP50Ms: number;
  readonly stepTotalP95Ms: number;
  readonly sampleCount: number;
  readonly wallP50Ms: null;
  readonly wallP95Ms: null;
  readonly queueP50Ms: null;
  readonly queueP95Ms: null;
}

export type CostLedgerJobRecord = MeasuredJobCost | ImportedJobSteps;

export interface HostedJobTiming {
  readonly run_id?: number;
  readonly head_sha?: string;
  readonly run_attempt?: number;
  readonly name: string;
  readonly conclusion: string | null;
  readonly created_at: string;
  readonly started_at: string;
  readonly completed_at: string | null;
  readonly steps?: readonly Pick<
    HostedJobTiming,
    "name" | "conclusion" | "started_at" | "completed_at"
  >[];
}

export function predecessorCost(job: HostedJobTiming): number | null {
  if (job.name !== "protocol-matrix (macos-latest)" || job.conclusion !== "success") return null;
  let total = 0;
  let previous = Date.parse(job.started_at);
  const orderedNames = job.steps
    ?.filter((step) => DARWIN_NAPI_STEPS.some((name) => step.name === name))
    .map((step) => step.name);
  if (JSON.stringify(orderedNames) !== JSON.stringify(DARWIN_NAPI_STEPS)) return null;
  for (const name of DARWIN_NAPI_STEPS) {
    const matches = job.steps?.filter((step) => step.name === name);
    const step = matches?.[0];
    if (!step || matches?.length !== 1 || step.conclusion !== "success" || !step.completed_at)
      return null;
    const start = Date.parse(step.started_at),
      end = Date.parse(step.completed_at);
    if (!(previous <= start && start < end && end <= Date.parse(job.completed_at ?? "")))
      return null;
    total += end - start;
    previous = end;
  }
  return total;
}

export function darwinPredecessor(samples: readonly number[]): ImportedJobSteps {
  if (!samples.length || samples.some((value) => !Number.isSafeInteger(value) || value <= 0))
    throw new Error("Missing predecessor timings");
  return {
    jobName: "verify-native-darwin",
    predecessor: "protocol-matrix (macos-latest)",
    steps: DARWIN_NAPI_STEPS,
    stepTotalP50Ms: percentile(samples, 0.5),
    stepTotalP95Ms: percentile(samples, 0.95),
    sampleCount: samples.length,
    wallP50Ms: null,
    wallP95Ms: null,
    queueP50Ms: null,
    queueP95Ms: null,
  };
}

export interface CostLedger {
  readonly schemaVersion: string;
  readonly product: string;
  readonly generatedAt: string;
  readonly sourceRunIds: readonly string[];
  readonly gates: readonly CostLedgerGateRecord[];
  readonly jobs: readonly CostLedgerJobRecord[];
  readonly recordsDigest: string;
}

export function costLedgerPath(rootDir: string): string {
  return path.join(rootDir, "packages/check-orchestrator/ci-cost-ledger.json");
}

export function loadCostLedger(rootDir: string): CostLedger | null {
  const ledgerPath = costLedgerPath(rootDir);
  if (!existsSync(ledgerPath)) return null;
  return JSON.parse(readFileSync(ledgerPath, "utf8")) as CostLedger;
}

export function costLedgerToday(): string {
  return process.env.OMENA_COST_LEDGER_TODAY ?? new Date().toISOString().slice(0, 10);
}

export function computeCostLedgerDigest(
  ledger: Pick<CostLedger, "generatedAt" | "sourceRunIds" | "gates" | "jobs">,
): string {
  return createHash("sha256")
    .update(
      JSON.stringify({
        generatedAt: ledger.generatedAt,
        sourceRunIds: [...ledger.sourceRunIds].toSorted(),
        gates: [...ledger.gates].toSorted((left, right) => left.gateId.localeCompare(right.gateId)),
        jobs: [...ledger.jobs].toSorted((left, right) => left.jobName.localeCompare(right.jobName)),
      }),
    )
    .digest("hex");
}

export function percentile(samples: readonly number[], fraction: number): number {
  if (samples.length === 0) return 0;
  const sorted = [...samples].toSorted((left, right) => left - right);
  const index = Math.min(sorted.length - 1, Math.ceil(fraction * sorted.length) - 1);
  return sorted[Math.max(0, index)] ?? 0;
}

export interface MeasuredMember {
  readonly id: string;
  readonly p95Ms: number;
}

export interface MeasuredPartition {
  readonly named: readonly {
    readonly p95TotalMs: number;
    readonly members: readonly string[];
    // A single member larger than the target forces an over-target bin; the
    // pack cannot split a member, so it FLAGS instead of hiding it (stage-5
    // lens: a 10m member at an 8m target used to emit silently).
    readonly overTarget: boolean;
  }[];
  readonly rest: { readonly p95TotalMs: number; readonly members: readonly string[] };
}

// g131-S2: first-fit-decreasing pack into bins of targetMs. The LAST bin is
// the implicit rest shard; the pack REFUSES a result whose rest would be
// empty (single-bin packs included) — the shard resolver hard-fails on an
// empty rest, so the writer must never propose one.
export function packMeasuredPartition(
  members: readonly MeasuredMember[],
  targetMs: number,
): MeasuredPartition {
  if (members.length === 0) throw new Error("cannot partition an empty member set");
  const sorted = [...members].toSorted((left, right) => right.p95Ms - left.p95Ms);
  const bins: { totalMs: number; members: string[] }[] = [];
  for (const member of sorted) {
    const fit = bins.find((bin) => bin.totalMs + member.p95Ms <= targetMs);
    if (fit) {
      fit.totalMs += member.p95Ms;
      fit.members.push(member.id);
    } else {
      bins.push({ totalMs: member.p95Ms, members: [member.id] });
    }
  }
  if (bins.length < 2) {
    throw new Error(
      `pack fits a single ${Math.round((bins[0]?.totalMs ?? 0) / 60_000)}m shard at this target; ` +
        "the rest shard would be empty (the resolver hard-fails on that) — widen the member set or lower the target.",
    );
  }
  const rest = bins[bins.length - 1]!;
  if (rest.members.length === 0) {
    throw new Error("proposed partition empties the rest shard; refusing to emit.");
  }
  return {
    named: bins.slice(0, -1).map((bin) => ({
      p95TotalMs: bin.totalMs,
      members: [...bin.members],
      overTarget: bin.totalMs > targetMs,
    })),
    rest: { p95TotalMs: rest.totalMs, members: [...rest.members] },
  };
}

const ISO_DATE = /^\d{4}-\d{2}-\d{2}/;

export function summaryInstrumentedJobNames(rootDir: string): readonly string[] {
  const registry = loadCiWorkflowRegistry(rootDir);
  if (!registry) return [];
  return registry.jobs
    .filter((job) =>
      job.block.some((line) => line.includes("omena-check") && line.includes("--summary")),
    )
    .map((job) => job.name);
}

// Compare the actual workflow, artifact name and the executed invocation.
// Neither a green job nor an internally self-consistent summary is a receipt
// for another matrix leg. Unknown matrix shapes need an explicit interpretation.
export interface SummaryObligation {
  job: string;
  hostedName: string;
  artifact: string;
  leg: string | null;
  bundle: string;
  shard: string | null;
  args: readonly string[];
}

interface SummaryJob {
  name?: string;
  env?: Record<string, string>;
  strategy?: { matrix?: Record<string, unknown> };
  steps?: {
    if?: unknown;
    run?: string;
    uses?: string;
    with?: Record<string, unknown>;
    env?: Record<string, string>;
  }[];
}

export function summaryObligations(rootDir: string): readonly SummaryObligation[] {
  const registry = loadCiWorkflowRegistry(rootDir);
  assert(registry, "missing workflow registry");
  const workflow = parseYaml(renderCiWorkflow(registry)) as { jobs: Record<string, SummaryJob> };
  const result: SummaryObligation[] = [];
  const uploads = new Set<string>();
  for (const [job, definition] of Object.entries(workflow.jobs)) {
    const steps = definition.steps ?? [];
    const commands = steps.filter(
      (s) => s.run?.includes("--summary") && s.run.includes("omena-check"),
    );
    if (!commands.length) continue;
    assert(!definition.name, "unsupported custom summary job name: " + job);
    const matrix = Object.entries(definition.strategy?.matrix ?? {});
    assert(matrix.length <= 1, "cannot establish matrix coverage: " + job);
    const [axis, raw] = matrix[0] ?? [null, null];
    const legs =
      axis === null
        ? [null]
        : Array.isArray(raw)
          ? raw
          : axis === "shard" &&
              raw === "${{ fromJSON(needs.preflight.outputs.closure-fast-shards) }}"
            ? bundleShardNames("rust/closure-fast")
            : [];
    assert(
      legs.length > 0 && new Set(legs).size === legs.length,
      "empty, unknown or repeated matrix: " + job,
    );
    const variable = axis === null ? undefined : "${{ matrix." + axis + " }}";
    assert.equal(definition.env?.OMENA_CI_MATRIX_LEG, variable, "unbound summary leg: " + job);
    const upload = steps.filter(
      (s) =>
        s.uses?.startsWith("actions/upload-artifact@") &&
        String(s.with?.path).includes("check-summary-*.json"),
    );
    assert.equal(upload.length, 1, "summary upload coverage: " + job);
    assert.equal(
      upload[0]!.with?.["if-no-files-found"],
      "error",
      "optional summary upload: " + job,
    );
    const template = upload[0]!.with?.name;
    assert(
      typeof template === "string" && template.includes("summary"),
      "unaddressable summary upload: " + job,
    );
    for (const value of legs) {
      assert(
        axis === null
          ? value === null
          : typeof value === "string" && /^[A-Za-z0-9._-]+$/u.test(value),
        "unsupported matrix binding: " + job,
      );
      const leg: string | null = value;
      const expand = (text: string) => (variable && leg ? text.replaceAll(variable, leg) : text);
      const artifact = expand(template);
      assert(
        /^[A-Za-z0-9._-]+$/u.test(artifact) && !uploads.has(artifact),
        "ambiguous summary artifact: " + artifact,
      );
      uploads.add(artifact);
      for (const step of commands) {
        assert.equal(step.if, undefined, "conditional summary requires an explicit coverage rule");
        const command = expand(step.run!);
        const closureVar = command.includes('"$CLOSURE_FAST_SHARD"');
        if (closureVar) {
          assert.equal(step.env?.CLOSURE_FAST_SHARD, variable);
          assert(leg);
        }
        const match =
          /^(?:xvfb-run -a )?pnpm omena-check (?:run|bundle) ([\w./-]+) --summary(?: --shard=([\w.-]+)| -- ([\w.-]+))?$/u.exec(
            closureVar ? command.replace('"$CLOSURE_FAST_SHARD"', leg!) : command,
          );
        assert(match, "unsupported summary invocation: " + command);
        result.push({
          job,
          hostedName: leg ? job + " (" + leg + ")" : job,
          artifact,
          leg,
          bundle: match[1]!,
          shard: match[2] ?? null,
          args: match[3] ? [match[3]] : [],
        });
      }
    }
  }
  assert(result.length, "workflow has no summary obligations");
  return result;
}

export function requireSummaryJobs(
  expected: readonly SummaryObligation[],
  jobs: readonly HostedJobTiming[],
  run: HostedRun,
) {
  for (const name of new Set(expected.map((e) => e.hostedName))) {
    const matches = jobs.filter((job) => job.name === name);
    const row = matches[0];
    assert(
      matches.length === 1 &&
        row &&
        row.conclusion === "success" &&
        row.completed_at &&
        String(row.run_id) === run.id &&
        String(row.run_attempt) === run.attempt &&
        row.head_sha === run.sha,
      "missing, failed or stale hosted job: " + name,
    );
  }
}

export function bindSummaryCoverage(expected: readonly SummaryObligation[]) {
  const remaining = [...expected];
  return {
    take(artifact: string, plan: ActionPlan) {
      const [, , , job, leg] = plan.scope.workflow;
      const at = remaining.findIndex(
        (row) =>
          row.artifact === artifact &&
          row.job === job &&
          row.leg === leg &&
          row.bundle === plan.selection.bundle &&
          row.shard === plan.selection.shard &&
          plan.selection.partition === null &&
          inputDigest(row.args) === plan.selection.extraArgsDigest,
      );
      if (at < 0)
        throw new Error(
          "unexpected or duplicate job, leg or invocation: " + artifact + " / " + String(job),
        );
      return remaining.splice(at, 1)[0]!;
    },
    finish() {
      if (remaining.length)
        throw new Error(
          "missing hosted summaries: " +
            remaining.map((r) => r.artifact + "/" + r.bundle).join(", "),
        );
    },
  };
}

export function findCostLedgerDiagnostics(rootDir: string): readonly CheckDiagnostic[] {
  const diagnostics: CheckDiagnostic[] = [];
  const ledger = loadCostLedger(rootDir);
  if (!ledger) {
    if (existsSync(path.join(rootDir, "packages/check-orchestrator"))) {
      diagnostics.push({
        severity: "error",
        code: "ci-cost-ledger-missing",
        message:
          "packages/check-orchestrator/ci-cost-ledger.json is absent; run `pnpm omena-check cost-ledger --write` from a credentialed checkout.",
      });
    }
    return diagnostics;
  }

  const shapeErrors: string[] = [];
  if (!ISO_DATE.test(ledger.generatedAt ?? "")) shapeErrors.push("generatedAt must be an ISO date");
  if (!Array.isArray(ledger.sourceRunIds) || ledger.sourceRunIds.length === 0) {
    shapeErrors.push("sourceRunIds must pin at least one source run");
  }
  if (!Array.isArray(ledger.gates) || ledger.gates.length === 0) {
    shapeErrors.push("gates must carry at least one per-gate record");
  }
  if (!Array.isArray(ledger.jobs) || ledger.jobs.length === 0) {
    shapeErrors.push("jobs must carry at least one per-job record");
  }
  if (typeof ledger.recordsDigest !== "string" || !/^[0-9a-f]{64}$/.test(ledger.recordsDigest)) {
    shapeErrors.push("recordsDigest must be a sha256 hex digest");
  }
  if (shapeErrors.length > 0) {
    for (const shapeError of shapeErrors) {
      diagnostics.push({
        severity: "error",
        code: "ci-cost-ledger-invalid-shape",
        message: `ci-cost-ledger.json ${shapeError}.`,
      });
    }
    return diagnostics;
  }

  const digest = computeCostLedgerDigest(ledger);
  if (digest !== ledger.recordsDigest) {
    diagnostics.push({
      severity: "error",
      code: "ci-cost-ledger-digest-drift",
      message:
        `ci-cost-ledger.json records digest to ${digest} but the file pins ${ledger.recordsDigest}; ` +
        "the seal marks a transcription edit without a deliberate re-seal (it does not prove provenance; audit sourceRunIds against the run API for that).",
    });
  }

  // Coverage floor: every summary-instrumented CI job must carry a job row —
  // a lane silently missing from the ledger is a cost nobody is watching.
  const coveredJobs = new Set<string>();
  for (const job of ledger.jobs) {
    const validCount = Number.isSafeInteger(job.sampleCount) && job.sampleCount > 0;
    const validRange = (low: number, high: number) =>
      Number.isSafeInteger(low) && Number.isSafeInteger(high) && low >= 0 && high >= low;
    const valid =
      "predecessor" in job
        ? job.jobName === "verify-native-darwin" &&
          job.predecessor === "protocol-matrix (macos-latest)" &&
          ledger.jobs.some(
            (old) => old.jobName === "protocol-matrix" && old.sampleCount >= job.sampleCount,
          ) &&
          JSON.stringify(job.steps) === JSON.stringify(DARWIN_NAPI_STEPS) &&
          job.wallP50Ms === null &&
          job.wallP95Ms === null &&
          job.queueP50Ms === null &&
          job.queueP95Ms === null &&
          validRange(job.stepTotalP50Ms, job.stepTotalP95Ms) &&
          job.stepTotalP50Ms > 0
        : validRange(job.wallP50Ms, job.wallP95Ms) &&
          job.wallP50Ms > 0 &&
          validRange(job.queueP50Ms, job.queueP95Ms);
    if (!validCount || !valid || coveredJobs.has(job.jobName)) {
      diagnostics.push({
        severity: "error",
        code: "ci-cost-ledger-invalid-shape",
        message: `Invalid or duplicate timing for ${job.jobName}`,
      });
      continue;
    }
    coveredJobs.add(job.jobName);
    if ("predecessor" in job)
      diagnostics.push({
        severity: "warning",
        code: "ci-cost-ledger-predecessor",
        message: `${job.jobName} has measured predecessor steps only. Refresh the ledger after the first successful hosted run.`,
      });
  }
  for (const jobName of summaryInstrumentedJobNames(rootDir)) {
    if (!coveredJobs.has(jobName)) {
      diagnostics.push({
        severity: "error",
        code: "ci-cost-ledger-coverage-gap",
        message: `summary-instrumented CI job "${jobName}" has no ci-cost-ledger.json row; re-run the writer over runs that include it.`,
      });
    }
  }
  return diagnostics;
}
