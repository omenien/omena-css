import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { describe, it, expect } from "vitest";
import {
  actionScope,
  hostedSamples,
  distributionRevision,
  sourceRevision,
  planActions,
  checkedReader,
  executeActions,
  checkCoverage,
  type ActionMember,
  type ActionPlan,
  type ActionResult,
} from "../../../packages/check-orchestrator/src/manifest/actions";

const read: ActionMember = {
  member: {
    id: "docs/site-contracts",
    command: "node --import tsx ./scripts/check-docs-site-contracts.ts",
    executor: "direct",
    kind: "gate",
  },
  commands: [
    { executable: "node", args: ["--import", "tsx", "./scripts/check-docs-site-contracts.ts"] },
  ],
};
const build: ActionMember = {
  member: { ...read.member, id: "core/build", command: "cargo build" },
  commands: [{ executable: "cargo", args: ["build", "--features", "x"] }],
};
const scope = {
  revision: "tree",
  environment: "env",
  toolchain: ["node-26"],
  workflow: ["run", "attempt"],
};
const selection = { bundle: "sample", shard: "rest", partition: null };
const cap = { cpu: 3, memoryMiB: 768 };
const plan = (rows: ActionMember[]) => planActions(rows, scope, selection, cap);
const receipts = (p: ActionPlan): ActionResult[] =>
  p.actions.map((a) => ({
    title: a.member,
    status: "pass",
    attempts: a.commandIds.map((commandId, i) => ({
      execution: a.index + "." + i,
      identity: a.identity,
      commandId,
      invocation: p.invocation,
      code: 0,
      outcome: "success",
      durationMs: 1,
    })),
  }));

describe("check action planning and executed obligations", () => {
  it("distinguishes membership, config, source, runtime, profile, features and partitions from scheduling", () => {
    const base = plan([build]);
    expect(planActions([build], scope, selection, { cpu: 1, memoryMiB: 100 }).identity).toBe(
      base.identity,
    );
    for (const changed of [
      plan([build, build]),
      plan([read]),
      ...[
        { revision: "v2" },
        { environment: "env2" },
        { toolchain: ["node-27"] },
        { workflow: ["run", "other"] },
      ].map((delta) => planActions([build], { ...scope, ...delta }, selection, cap)),
      planActions([build], scope, { ...selection, partition: { index: 1, count: 2 } }, cap),
      ...[
        ["build", "--features", "y"],
        ["build", "--features", "x", "--release"],
      ].map((args) => plan([{ ...build, commands: [{ executable: "cargo", args }] }])),
      plan([
        {
          ...build,
          commands: [{ ...build.commands[0]!, envOverrides: { CARGO_PROFILE_DEV_DEBUG: "0" } }],
        },
      ]),
    ])
      expect(changed.identity).not.toBe(base.identity);
    expect(() => planActions([build], { ...scope, environment: "" }, selection, cap)).toThrow(
      /scope/,
    );
    expect(() => plan([])).toThrow(/empty/);
    expect(() => plan([{ ...build, commands: [] }])).toThrow(/empty/);
    expect(checkedReader(read)).toBe(true);
    for (const row of [
      build,
      { ...read, commands: build.commands },
      { ...read, commands: [{ executable: "node", args: [...read.commands[0]!.args, "--write"] }] },
      { ...read, commands: [...read.commands, ...read.commands] },
    ])
      expect(checkedReader(row)).toBe(false);
    expect(
      planActions([read], { ...scope, revision: null }, selection, cap).actions[0]?.policy,
    ).toBe("exclusive");
  });
  it("rejects stale, duplicate, omitted or unexecuted results even at equal totals", () => {
    const p = plan([read, read, { ...build, commands: [...build.commands, ...build.commands] }]);
    const rows = receipts(p);
    checkCoverage(p, rows);
    expect(() => checkCoverage(plan([read, read, build]), rows)).toThrow(/stale/);
    expect(() => checkCoverage(p, rows.slice(1))).toThrow(/incomplete/);
    expect(() => checkCoverage(p, [rows[0]!, rows[0]!, rows[2]!])).toThrow(/stale|repeated/);
    const last = rows[2]!;
    const attempt = last.attempts[0]!;
    const verify = (r: ActionResult) => checkCoverage(p, [...rows.slice(0, 2), r]);
    expect(() => verify({ ...last, attempts: [] })).toThrow(/missing/);
    expect(() => verify({ ...last, attempts: [attempt] })).toThrow(/omitted/);
    expect(() =>
      verify({ ...last, attempts: [{ ...attempt, code: 1 }, last.attempts[1]!] }),
    ).toThrow();
    expect(() => verify({ ...last, attempts: last.attempts.toReversed() })).toThrow(/stale/);
    const timedOut = { ...attempt, code: 124, outcome: "timeout" as const };
    expect(() => verify({ ...last, attempts: [timedOut] })).toThrow(/outcome/);
    verify({ ...last, status: "fail", attempts: [timedOut] });
  });
  it("bounds concurrent resource claims, waits for writers, preserves results in manifest order", async () => {
    const p = plan([read, read, read, build, read, build, build]);
    let live = 0,
      peak = 0;
    const finished: number[] = [];
    const results = await executeActions(
      p,
      async (action) => {
        for (const id of action.after) expect(finished).toContain(id);
        if (action.policy === "exclusive") expect(live).toBe(0);
        live++;
        peak = Math.max(peak, live);
        await new Promise((resolve) => setTimeout(resolve, action.index === 0 ? 20 : 1));
        finished.push(action.index);
        live--;
        return action.index;
      },
      () => "tree",
    );
    expect(peak).toBe(2);
    expect(results).toEqual([0, 1, 2, 3, 4, 5, 6]);
    expect(finished.slice(3)).toEqual([3, 4, 5, 6]);
  });
  it("preflights cycles, resource limits, output races and detects input changes while reading", async () => {
    const p = plan([read, build]);
    let calls = 0;
    const run = async () => ++calls;
    for (const bad of [
      { after: [1] },
      { outputs: p.actions[1]!.outputs },
      { cost: { cpu: 20, memoryMiB: 1 } },
      { after: [999] },
    ]) {
      await expect(
        executeActions(
          { ...p, actions: [{ ...p.actions[0]!, ...bad }, p.actions[1]!] },
          run,
          () => "tree",
        ),
      ).rejects.toThrow();
    }
    expect(calls).toBe(0);
    await expect(executeActions(p, run, () => (calls ? "changed" : "tree"))).rejects.toThrow(
      /changed/,
    );
    expect(calls).toBe(1);
  });
  it("stops launching readers when one completes with changed inputs", async () => {
    const launched: number[] = [];
    let input = "tree";
    await expect(
      executeActions(
        plan([read, read, read]),
        async (action) => {
          launched.push(action.index);
          await new Promise((r) => setTimeout(r, action.index ? 15 : 1));
          input = action.index ? "tree" : "drift";
          return 0;
        },
        () => input,
      ),
    ).rejects.toThrow(/changed/);
    expect(launched).toEqual([0, 1]);
    expect(input).toBe("tree");
    await expect(
      executeActions(
        plan([read]),
        async () => {
          throw new Error("ran");
        },
        () => "moved",
      ),
    ).rejects.toThrow(/changed/);
  });
  it("rejects wrong run, attempt, source, partition, partial and duplicated hosted samples", () => {
    const run = { id: "100", attempt: "2", sha: "a".repeat(40) };
    const actionPlan = planActions(
      [read],
      { ...scope, workflow: [run.sha, run.id, run.attempt, "job"] },
      selection,
      cap,
    );
    const results = receipts(actionPlan).map((r) => ({ ...r, timedOut: false, durationMs: 7 }));
    const summary = {
      schemaVersion: "2",
      actionPlan,
      gitSha: run.sha,
      runId: run.id,
      runAttempt: run.attempt,
      results,
      bundle: selection.bundle,
      shard: selection.shard,
      runnerPartition: null,
      passedCount: 1,
      failedCount: 0,
    };
    const seen = new Set<string>();
    for (const change of [
      { runId: "1" },
      { runAttempt: "1" },
      { gitSha: "b".repeat(40) },
      { schemaVersion: "1" },
      { actionPlan: null },
      { results: [] },
      { runnerPartition: 1 },
      { shard: null },
      { actionPlan: { ...actionPlan, source: "stale" } },
      { actionPlan: { ...actionPlan, scope: { ...actionPlan.scope, environment: "rebased" } } },
      { results: [{ ...results[0], attempts: [] }] },
      { results: [{ ...results[0], durationMs: -1 }] },
      { passedCount: 0 },
    ]) {
      expect(() => hostedSamples({ ...summary, ...change }, run, seen)).toThrow();
    }
    expect(seen.size).toBe(0);
    expect(hostedSamples(summary, run, seen)).toEqual(results);
    expect(() => hostedSamples(summary, run, seen)).toThrow(/duplicate/);
  });
  it("binds the working and staged inputs and isolates summaries from unrelated tracked roots", () => {
    const root = mkdtempSync(path.join(tmpdir(), "omena-command-input-"));
    const git = (...args: string[]) => execFileSync("git", args, { cwd: root, stdio: "pipe" });
    try {
      expect(sourceRevision(root)).toBeNull();
      git("init", "-q");
      const file = path.join(root, "pnpm-lock.yaml");
      writeFileSync(file, "abc");
      git("add", ".");
      git(
        "-c",
        "user.name=fixture",
        "-c",
        "user.email=fixture@example.org",
        "-c",
        "commit.gpgSign=false",
        "commit",
        "-qm",
        "base",
      );
      const revisions = [sourceRevision(root)];
      const hosted = {
        GITHUB_ACTIONS: "true",
        GITHUB_SHA: git("rev-parse", "HEAD").toString().trim(),
      };
      expect(actionScope(root, hosted).revision).toBe(revisions[0]);
      expect(() => actionScope(root, { ...hosted, GITHUB_SHA: "0".repeat(40) })).toThrow(
        /workflow SHA/,
      );
      expect(() => actionScope(root, { GITHUB_ACTIONS: "true" })).toThrow(/verifiable checkout/);
      const absent = distributionRevision(root);
      mkdirSync(path.join(root, "dist", "bin"), { recursive: true });
      const bin = path.join(root, "dist", "bin", "artifact");
      writeFileSync(bin, "A");
      const current = distributionRevision(root);
      writeFileSync(bin, "B");
      expect(new Set([absent, current, distributionRevision(root)]).size).toBe(3);
      rmSync(path.join(root, "dist"), { recursive: true });
      writeFileSync(file, "def");
      revisions.push(sourceRevision(root));
      writeFileSync(file, "ghi");
      revisions.push(sourceRevision(root));
      git("add", ".");
      revisions.push(sourceRevision(root));
      writeFileSync(path.join(root, "new file"), "abc");
      revisions.push(sourceRevision(root));
      rmSync(file);
      revisions.push(sourceRevision(root));
      const nested = path.join(root, "nested");
      mkdirSync(nested);
      git("init", "-q", nested);
      writeFileSync(path.join(nested, "other"), "local");
      expect(sourceRevision(root)).toBeNull();
      rmSync(nested, { recursive: true, force: true });
      expect(revisions).not.toContain(null);
      expect(new Set(revisions).size).toBe(revisions.length);
      expect(actionScope(root, { CARGO_TARGET_DIR: "A" }).environment).not.toBe(
        actionScope(root, { CARGO_TARGET_DIR: "B" }).environment,
      );
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  }, 10000);
});
