import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { parse as parseYaml } from "yaml";
import {
  adoptCiWorkflow,
  checkCiWorkflow,
  renderCiWorkflow,
  resolveCiWorkflowVerdict,
  validateCiWorkflowRegistry,
} from "../../../packages/check-orchestrator/src/manifest/ci-workflow";

const repoRoot = path.resolve(__dirname, "../../..");

const SYNTHETIC = `name: CI
on:
  push:
    branches: [master]
jobs:
  preflight:
    # omena-ci-tier: verify
    # omena-ci-required: false
    runs-on: ubuntu-latest
    steps:
      - id: shards
        run: echo "matrix=$(pnpm --silent omena-check shards rust/closure-fast --json)" >> "$GITHUB_OUTPUT"
  value-matrix:
    # omena-ci-required: false
    needs: preflight
    strategy:
      fail-fast: false
      matrix:
        product-shard: [workspace, differential, benchmarks]
    runs-on: ubuntu-latest
    steps:
      - run: pnpm omena-check run rust/product-test-execution --summary -- \${{ matrix.product-shard }}
  dynamic-matrix:
    # omena-ci-required: false
    needs: preflight
    strategy:
      matrix:
        shard: \${{ fromJSON(needs.preflight.outputs.closure-fast-shards) }}
    runs-on: ubuntu-latest
    continue-on-error: true
    steps:
      - if: \${{ matrix.shard == 'semantic-analysis' }}
        run: cargo build -p omena-diff-test --bin omena-query-harness
      - name: multi-line body
        run: |
          set -euo pipefail
          echo "verbatim body survives"
      - uses: actions/upload-artifact@abc123
        with:
          name: summary-\${{ matrix.shard }}
          path: .omena-ci/
  reusable:
    # omena-ci-required: true
    uses: ./.github/workflows/_reusable.yml
  aggregate:
    # omena-ci-required: true
    needs:
      - value-matrix
      - dynamic-matrix
    if: \${{ always() }}
    runs-on: ubuntu-latest
    steps:
      - run: node ./scripts/check-ci-required-results.mjs
        env:
          OMENA_CI_REQUIRED_RESULTS: \${{ toJson(needs) }}
  ci-required:
    # omena-ci-required: false
    needs:
      - reusable
      - aggregate
    if: \${{ always() }}
    runs-on: ubuntu-latest
    steps:
      - run: node ./scripts/check-ci-required-results.mjs
`;

it("checks the locked staged server before every native handoff", () => {
  const read = (file: string) => readFileSync(path.join(repoRoot, file), "utf8");
  const build = JSON.parse(read("package.json")).scripts["build:omena-lsp-server"];
  const { jobs } = parseYaml(read(".github/workflows/nightly-soak.yml"));
  const windows = jobs["protocol-windows"];
  const addon = jobs["native-api-windows"];
  const native = Object.values<{ steps: { run?: string }[] }>(
    parseYaml(read(".github/workflows/_build-native-binaries.yml")).jobs,
  ).find((job) => job.steps.some((step) => step.run?.includes("prepare-omena-lsp")));
  const commands = (job: { steps: { run?: string }[] }) =>
    job.steps
      .map((step) => step.run)
      .filter(Boolean)
      .join("\n");
  for (const script of [build, commands(windows), commands(native!)]) {
    expect(script).toMatch(
      /cargo build -p omena-lsp-inproc --release --locked[\s\S]+prepare-omena-lsp-server\.mjs(?: && |\n)node \.\/scripts\/check-prepared-lsp-server\.mjs/u,
    );
  }
  expect(commands(native!)).toMatch(/check-prepared-lsp-server\.mjs[\s\S]+tar -czf/u);
  for (const job of [windows, addon]) {
    expect(job["runs-on"]).toBe("windows-latest");
    expect(job.needs).toBeUndefined();
    expect(job["continue-on-error"]).toBeUndefined();
    expect(
      job.steps.some((step: { uses?: string }) => step.uses?.endsWith("escalate-ci-failure")),
    ).toBe(true);
  }
  expect(commands(windows)).toMatch(
    /check-prepared-lsp-server\.mjs[\s\S]+pnpm omena-check run test\/protocol/u,
  );
  expect(
    windows.steps.find((s: { run?: string }) => s.run?.includes("run test/protocol")).env
      .OMENA_PROTOCOL_REQUIRE_PACKAGED,
  ).toBe("1");
  expect(commands(windows)).not.toContain("build/omena-napi");
  expect(commands(addon)).toMatch(
    /run core\/build\/omena-napi[\s\S]+run release\/check\/packaged-omena-napi-crossplatform/u,
  );
  expect(commands(addon)).toContain("-p omena-testkit path_identity");
  expect(commands(addon)).not.toContain("build -p omena-lsp-inproc");
});

describe("nightly custom property coverage", () => {
  it("isolates the precision build token from scheduled failure escalation", () => {
    const { jobs } = parseYaml(
      readFileSync(path.join(repoRoot, ".github/workflows/nightly-soak.yml"), "utf8"),
    );
    const run = jobs["meta-mutations-nightly"];
    const report = jobs["report-meta-mutations"];
    expect(run.permissions).toEqual({ contents: "read" });
    expect(
      run.steps.filter((s: { env?: Record<string, string> }) => s.env?.READ_ONLY_GITHUB_TOKEN),
    ).toEqual([
      {
        run: "pnpm omena-check run rust/precision-exercise --summary",
        env: { READ_ONLY_GITHUB_TOKEN: "${{ github.token }}" },
      },
    ]);
    expect(report.needs).toBe("meta-mutations-nightly");
    expect(report.if).toBe(
      "${{ failure() && github.event_name == 'schedule' && needs.meta-mutations-nightly.result == 'failure' }}",
    );
    expect(report.permissions).toEqual({ contents: "read", issues: "write" });
    expect(report.steps.map((s: { uses?: string }) => s.uses)).toEqual([
      expect.stringMatching(/^actions\/checkout@/u),
      "./.github/actions/escalate-ci-failure",
    ]);
    expect(report.steps[0].with["persist-credentials"]).toBe(false);
    expect(report.steps[1].with["job-name"]).toBe("meta-mutations-nightly");
  });

  it("runs every deferred action exactly once with the same schedule and full failure semantics", () => {
    const nightly = parseYaml(
      readFileSync(path.join(repoRoot, ".github/workflows/nightly-soak.yml"), "utf8"),
    );
    expect(nightly.on.schedule).toEqual([{ cron: "0 6 * * *" }]);
    const jobs = Object.entries(nightly.jobs).filter(
      ([name]) => name === "meta-mutations-nightly" || /^cascade-.*-nightly$/.test(name),
    );
    expect(jobs.length).toBe(4);
    const actions: string[] = [];
    for (const [, job] of jobs as [
      string,
      {
        if?: string;
        steps: { if?: string; run?: string; env?: Record<string, string>; uses?: string }[];
      },
    ][]) {
      expect(job.if).toBeUndefined();
      expect(job).not.toHaveProperty("continue-on-error");
      expect(job.steps.some((step) => step.uses?.startsWith("actions/upload-artifact@"))).toBe(
        true,
      );
      for (const step of job.steps) {
        if (!step.run) continue;
        expect(step.if).toBeUndefined();
        expect(step).not.toHaveProperty("continue-on-error");
        expect(step.run).toMatch(/^pnpm omena-check run rust\/[^ ]+ --summary$/);
        actions.push(step.run.split(" ")[3]!);
        expect(step.env?.OMENA_CUSTOM_PROPERTY_SKIP_MUTATIONS).toBe(
          step.run.includes("/boundary ") ? "1" : undefined,
        );
      }
    }
    expect(actions.sort()).toEqual(
      [
        "rust/precision-exercise",
        ...[
          "boundary",
          "formalization-history",
          "formalization-cli",
          "formalization-mutations",
        ].map((name) => "rust/omena-cascade/" + name),
      ].sort(),
    );
  });
});

describe("scheduled census compute condition", () => {
  it("uses the push workflow compiler-cache policy without changing cadence", () => {
    const scheduled = parseYaml(
      readFileSync(path.join(repoRoot, ".github/workflows/census-instrument.yml"), "utf8"),
    );
    const push = parseYaml(readFileSync(path.join(repoRoot, ".github/workflows/ci.yml"), "utf8"));
    expect(scheduled.env?.OMENA_SCCACHE).toBe(push.env.OMENA_SCCACHE);
    expect(scheduled.on.schedule).toEqual([{ cron: "23 17 * * *" }]);
  });
});

describe("ci-workflow generator (generated workflow)", () => {
  it("NO-OP PROOF: adopt(write(committed ci.yml)) round-trips byte-identically on the real repository", () => {
    const committed = readFileSync(path.join(repoRoot, ".github/workflows/ci.yml"), "utf8");
    const registry = adoptCiWorkflow(committed);
    expect(renderCiWorkflow(registry)).toBe(committed);
    expect(validateCiWorkflowRegistry(registry).errors).toEqual([]);
    expect(checkCiWorkflow(repoRoot).ok).toBe(true);
  });

  it("SHAPE COVERAGE: the six job shapes and five attributes survive the round trip on a synthetic workflow", () => {
    const registry = adoptCiWorkflow(SYNTHETIC);
    expect(registry.jobs.map((job) => job.name)).toEqual([
      "preflight",
      "value-matrix",
      "dynamic-matrix",
      "reusable",
      "aggregate",
      "ci-required",
    ]);
    const rendered = renderCiWorkflow(registry);
    expect(rendered).toBe(SYNTHETIC);
    // Attributes preserved verbatim: value matrix, fromJSON indirection,
    // continue-on-error, conditional step, multi-line run body, per-leg
    // artifact name, aggregator always()+toJson(needs), reusable uses.
    for (const needle of [
      "product-shard: [workspace, differential, benchmarks]",
      "fromJSON(needs.preflight.outputs.closure-fast-shards)",
      "continue-on-error: true",
      "if: ${{ matrix.shard == 'semantic-analysis' }}",
      'echo "verbatim body survives"',
      "name: summary-${{ matrix.shard }}",
      "OMENA_CI_REQUIRED_RESULTS: ${{ toJson(needs) }}",
      "uses: ./.github/workflows/_reusable.yml",
    ]) {
      expect(rendered).toContain(needle);
    }
  });

  it("DELETION FIXTURE: removing one registry entry removes exactly that job block (template-hardcoding killer)", () => {
    const registry = adoptCiWorkflow(SYNTHETIC);
    const survivor = {
      ...registry,
      jobs: registry.jobs.filter((job) => job.name !== "dynamic-matrix"),
    };
    const rendered = renderCiWorkflow(survivor);
    expect(rendered).not.toContain("dynamic-matrix:");
    expect(rendered).not.toContain("verbatim body survives");
    expect(rendered).toContain("value-matrix:");
    expect(rendered).toContain("aggregate:");
    // The deleted block is exactly the byte difference.
    const deletedBlock = registry.jobs.find((job) => job.name === "dynamic-matrix");
    expect(SYNTHETIC.length - rendered.length).toBe(
      (deletedBlock?.block.join("\n").length ?? 0) + 1,
    );
  });

  it("VALIDATION: structured fields must agree with the verbatim block", () => {
    const registry = adoptCiWorkflow(SYNTHETIC);
    const lying = {
      ...registry,
      jobs: registry.jobs.map((job) =>
        job.name === "aggregate" ? { ...job, needs: ["value-matrix"] } : job,
      ),
    };
    expect(validateCiWorkflowRegistry(lying).errors.join(";")).toContain(
      'job "aggregate" needs disagree',
    );
  });

  it("VALIDATION: ci-required needs must equal the required-annotated job set", () => {
    const registry = adoptCiWorkflow(SYNTHETIC);
    const drifted = adoptCiWorkflow(
      SYNTHETIC.replace(
        "  reusable:\n    # omena-ci-required: true",
        "  reusable:\n    # omena-ci-required: false",
      ),
    );
    expect(validateCiWorkflowRegistry(registry).errors).toEqual([]);
    expect(validateCiWorkflowRegistry(drifted).errors.join(";")).toContain(
      "must equal the required-annotated jobs",
    );
  });

  it("RED-PROOF: drift on a scratch root REDs with the sanctioned-edit message; break-glass converts to a warning verdict", () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-ci-workflow-"));
    mkdirSync(path.join(root, ".github/workflows"), { recursive: true });
    mkdirSync(path.join(root, "packages/check-orchestrator"), { recursive: true });
    const registry = adoptCiWorkflow(SYNTHETIC);
    writeFileSync(
      path.join(root, "packages/check-orchestrator/ci-workflow.json"),
      JSON.stringify(registry, null, 2),
    );
    writeFileSync(
      path.join(root, ".github/workflows/ci.yml"),
      SYNTHETIC.replace("verbatim body survives", "hand edit"),
    );
    const outcome = checkCiWorkflow(root);
    expect(outcome.ok).toBe(false);
    expect(outcome.reason).toContain("hand edits to ci.yml are not sanctioned");
    expect(resolveCiWorkflowVerdict(outcome, undefined)).toBe("drift-error");
    expect(resolveCiWorkflowVerdict(outcome, "  ")).toBe("drift-error");
    expect(resolveCiWorkflowVerdict(outcome, "incident-2026-08-20")).toBe("override-warning");
    expect(resolveCiWorkflowVerdict({ ok: true }, undefined)).toBe("ok");
    // Registry-side incoherence is also drift, not silence.
    writeFileSync(path.join(root, ".github/workflows/ci.yml"), renderCiWorkflow(registry));
    expect(checkCiWorkflow(root).ok).toBe(true);
  });
});

it("refuses cycles and duplicate needs before any CI work is emitted", () => {
  const cyclic = adoptCiWorkflow(
    SYNTHETIC.replace("  preflight:\n", "  preflight:\n    needs: value-matrix\n"),
  );
  expect(validateCiWorkflowRegistry(cyclic).errors.join(";")).toContain("dependency cycle");
  const duplicate = adoptCiWorkflow(
    SYNTHETIC.replace("    needs: preflight", "    needs:\n      - preflight\n      - preflight"),
  );
  expect(validateCiWorkflowRegistry(duplicate).errors.join(";")).toContain("repeated need");
});
