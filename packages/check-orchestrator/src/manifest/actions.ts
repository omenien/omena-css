import { createHash, randomUUID } from "node:crypto";
import { spawnSync } from "node:child_process";
import { lstatSync, readFileSync, readlinkSync, realpathSync } from "node:fs";
import path from "node:path";
import type { CheckGate } from "./types";

// Only these direct entrypoints were inspected for immutable inputs and absence
// of writes (including nested tools). New gates, arguments and compound commands
// are exclusive until explicitly classified. This list grants no cached success.
const readers = new Map([
  ["docs/site-contracts", "check-docs-site-contracts"],
  ["docs/publication-material", "check-docs-publication-material"],
  ["rust/core-layer-hygiene", "check-rust-core-layer-hygiene"],
  ["rust/cst-typed-egress-closure", "check-rust-cst-typed-egress-closure"],
  ["rust/evidence-graph-single-authority", "check-rust-evidence-graph-single-authority"],
  ["rust/obligation-family-closure", "check-rust-obligation-family-closure"],
  ["rust/no-split-repo-residue", "check-rust-no-split-repo-residue"],
  ["rust/omena-sass-intelligence", "check-rust-omena-sass-intelligence"],
  ["rust/omena-workspace-session-routing", "check-rust-omena-workspace-session-routing"],
  ["rust/omena-verification-targets", "check-rust-omena-verification-targets"],
  ["rust/omena-cli-verb-census", "check-rust-omena-cli-verb-census"],
  ["rust/omena-js-bundler-host-plugin-kind", "check-js-bundler-host-plugin-kind"],
  [
    "rust/omena-transform-cst/observation-census",
    "check-rust-omena-transform-cst-observation-census",
  ],
  [
    "rust/omena-cascade/layer-rank-construction",
    "check-rust-omena-cascade-layer-rank-construction",
  ],
  ["rust/omena-bundler/linked-emission-default-surfaces", "check-linked-emission-default-surfaces"],
]);
export interface ActionCommand {
  readonly executable: string;
  readonly args: readonly string[];
  readonly timeoutMs?: number;
  readonly envOverrides?: NodeJS.ProcessEnv;
}
export interface ActionMember {
  readonly member: Pick<
    CheckGate,
    "id" | "executor" | "kind" | "command" | "timeoutMinutes" | "referencedTargets"
  >;
  readonly commands: readonly ActionCommand[];
}
export function checkedReader({ member, commands }: ActionMember): boolean {
  const stem = readers.get(member.id);
  const command = commands[0];
  return (
    !!stem &&
    member.executor === "direct" &&
    member.kind === "gate" &&
    !member.referencedTargets?.length &&
    commands.length === 1 &&
    command?.executable === "node" &&
    JSON.stringify(command.args) ===
      JSON.stringify(["--import", "tsx", "./scripts/" + stem + ".ts"])
  );
}

export function inputDigest(value: unknown): string {
  return createHash("sha256").update(JSON.stringify(value)).digest("hex");
}

// HEAD supplies committed membership and blobs. Hash the working copy for
// every changed/untracked input without accidentally following symlinks.
// Outside a repository we still execute every occurrence, exclusively.
export function sourceRevision(root: string): string | null {
  const git = (args: string[]) =>
    spawnSync("git", args, {
      cwd: root,
      encoding: "utf8",
      shell: false,
      maxBuffer: 32 * 1024 * 1024,
      env: { ...process.env, GIT_OPTIONAL_LOCKS: "0" },
    });
  const tree = git(["rev-parse", "--show-toplevel", "HEAD"]);
  if (tree.status !== 0) return null;
  const [top, head] = tree.stdout.trim().split("\n");
  if (!top || !head || realpathSync.native(top) !== realpathSync.native(root)) return null;
  const status = git([
    "status",
    "--porcelain=v1",
    "-z",
    "--untracked-files=all",
    "--no-renames",
    "--ignore-submodules=none",
  ]);
  if (status.status !== 0)
    throw new Error("cannot establish check input membership: " + status.stderr);
  const dirty = status.stdout
    .split("\0")
    .filter(Boolean)
    .sort()
    .map((record) => {
      const file = path.resolve(root, record.slice(3));
      const st = lstatSync(file, { throwIfNoEntry: false });
      if (!st) return [record, null];
      if (st.isSymbolicLink()) return [record, st.mode, readlinkSync(file)];
      if (!st.isFile()) throw new Error("unsupported check input " + record);
      return [record, st.mode, createHash("sha256").update(readFileSync(file)).digest("hex")];
    });
  const staged = git(["diff", "--cached", "--raw", "--no-abbrev", "-z", "--no-renames", "HEAD"]);
  if (staged.status !== 0) throw new Error("cannot establish staged inputs: " + staged.stderr);
  return inputDigest([realpathSync.native(root), head, staged.stdout, dirty]);
}

export interface InputScope {
  readonly revision: string | null;
  readonly workflow: readonly (string | null)[];
  readonly toolchain: readonly (string | null)[];
  readonly environment: string;
}
export function actionScope(root: string, env: NodeJS.ProcessEnv): InputScope {
  const revision = sourceRevision(root);
  // No secrets, PATH or command text go into uploaded summaries. Do not
  // authorize replays across sessions using a handpicked environment subset.
  const environment = inputDigest(
    Object.entries(env)
      .filter(
        ([k]) =>
          /^(?:RUST|CARGO|NODE_|NPM_CONFIG_|OMENA_|CI$|LANG$|LC_|TZ$)/iu.test(k) &&
          !/TOKEN|KEY|PASSWORD|SECRET|AUTH|CREDENTIAL/iu.test(k),
      )
      .sort(([a], [b]) => a.localeCompare(b)),
  );
  return {
    revision,
    environment,
    toolchain: [
      process.version,
      process.platform,
      process.arch,
      env.npm_config_user_agent ?? null,
      env.RUSTUP_TOOLCHAIN ?? null,
    ],
    workflow: [
      env.GITHUB_SHA ?? null,
      env.GITHUB_RUN_ID ?? null,
      env.GITHUB_RUN_ATTEMPT ?? null,
      env.GITHUB_JOB ?? null,
    ],
  };
}

export interface PlannedAction {
  readonly index: number;
  readonly member: string;
  readonly identity: string;
  readonly commandIds: readonly string[];
  readonly after: readonly number[];
  readonly outputs: readonly string[];
  readonly policy: "read" | "exclusive";
  readonly cost: { readonly cpu: number; readonly memoryMiB: number };
}
export interface ActionPlan {
  readonly invocation: string;
  readonly source: string | null;
  readonly identity: string;
  readonly capacity: { readonly cpu: number; readonly memoryMiB: number };
  readonly actions: readonly PlannedAction[];
}

export function planActions(
  members: readonly ActionMember[],
  scope: InputScope,
  selection: {
    readonly bundle: string;
    readonly shard: string | null;
    readonly partition: unknown;
  },
  capacity: ActionPlan["capacity"],
): ActionPlan {
  if (!members.length) throw new Error("empty action set");
  if (![capacity.cpu, capacity.memoryMiB].every((n) => Number.isSafeInteger(n) && n > 0))
    throw new Error("invalid action budget");
  if (
    !scope.environment ||
    !scope.toolchain.length ||
    !selection.bundle ||
    !Object.hasOwn(selection, "partition")
  )
    throw new Error("action scope is incomplete");
  const identity = inputDigest([
    scope,
    selection,
    members.map(({ member, commands }) => [
      member.id,
      member.command,
      member.timeoutMinutes,
      commands,
    ]),
  ]);
  let priorWriter: number | null = null;
  let frontier: number[] = [];
  const actions = members.map(({ member, commands }, index): PlannedAction => {
    if (!commands.length || commands.some((c) => !c.executable || !Array.isArray(c.args)))
      throw new Error("empty command obligation: " + member.id);
    const reader =
      scope.revision !== null && capacity.memoryMiB >= 384 && checkedReader({ member, commands });
    const after =
      reader || !frontier.length ? (priorWriter === null ? [] : [priorWriter]) : frontier;
    if (reader) frontier.push(index);
    else {
      priorWriter = index;
      frontier = [];
    }
    const commandIds = commands.map((command, ordinal) =>
      inputDigest([identity, index, ordinal, command]),
    );
    return {
      index,
      member: member.id,
      identity: inputDigest([identity, index, member.id, commandIds]),
      commandIds,
      after,
      outputs: commands.map((_, i) => index + "-" + i + ".log"),
      policy: reader ? "read" : "exclusive",
      cost: reader ? { cpu: 1, memoryMiB: 384 } : capacity,
    };
  });
  return { invocation: randomUUID(), identity, source: scope.revision, capacity, actions };
}

export interface AttemptReceipt {
  readonly invocation: string;
  readonly identity: string;
  readonly commandId: string;
  readonly execution: string;
  readonly outcome: "success" | "failure" | "timeout" | "launch-error" | "deadline";
  readonly code: number | null;
  readonly durationMs: number;
}
export interface ActionResult {
  readonly title: string;
  readonly status: "pass" | "fail";
  readonly attempts: readonly AttemptReceipt[];
}

// Failure short-circuits later commands within that member. A partial prefix
// can explain a failure but can never satisfy a successful obligation.
export function checkCoverage(plan: ActionPlan, results: readonly ActionResult[]): void {
  if (results.length !== plan.actions.length) throw new Error("incomplete member coverage");
  validateActions(plan);
  const executions = new Set<string>();
  for (const action of plan.actions) {
    const row = results[action.index];
    if (
      !row ||
      (row.status !== "pass" && row.status !== "fail") ||
      row.title !== action.member ||
      !row.attempts.length ||
      row.attempts.length > action.commandIds.length
    )
      throw new Error("missing or mismatched action: " + action.member);
    for (const [i, attempt] of row.attempts.entries()) {
      if (
        !attempt.execution ||
        !["success", "failure", "timeout", "launch-error", "deadline"].includes(attempt.outcome) ||
        (attempt.outcome === "success" && attempt.code !== 0) ||
        (attempt.outcome === "failure" && attempt.code === 0) ||
        !Number.isFinite(attempt.durationMs) ||
        attempt.durationMs < 0 ||
        executions.has(attempt.execution) ||
        attempt.invocation !== plan.invocation ||
        attempt.identity !== action.identity ||
        attempt.commandId !== action.commandIds[i]
      )
        throw new Error("stale or repeated command receipt: " + action.member);
      executions.add(attempt.execution);
      const success = attempt.outcome === "success" && attempt.code === 0;
      if (success !== (row.status === "pass" || i < row.attempts.length - 1))
        throw new Error("wrong outcome: " + action.member);
    }
    if (row.status === "pass" && row.attempts.length !== action.commandIds.length)
      throw new Error("omitted command: " + action.member);
  }
}

function validateActions(plan: ActionPlan): void {
  if (!plan.actions.length || !plan.invocation || !plan.identity)
    throw new Error("empty action plan");
  const finished = new Set<number>(),
    active = new Set<number>(),
    outputs = new Set<string>();
  function visit(index: number): void {
    if (finished.has(index)) return;
    const step = plan.actions[index];
    if (!step || step.index !== index) throw new Error("invalid predecessor or action index");
    if (active.has(index)) throw new Error("action dependency cycle");
    if (step.policy !== "read" && step.policy !== "exclusive")
      throw new Error("missing action policy");
    if (step.identity !== inputDigest([plan.identity, index, step.member, step.commandIds]))
      throw new Error("stale action identity");
    if (
      !Number.isSafeInteger(step.cost.cpu) ||
      step.cost.cpu < 1 ||
      step.cost.cpu > plan.capacity.cpu ||
      !Number.isSafeInteger(step.cost.memoryMiB) ||
      step.cost.memoryMiB < 1 ||
      step.cost.memoryMiB > plan.capacity.memoryMiB
    )
      throw new Error("unschedulable action: " + step.member);
    if (step.commandIds.length !== step.outputs.length || !step.outputs.length)
      throw new Error("missing action outputs");
    if (new Set(step.after).size !== step.after.length)
      throw new Error("duplicate action predecessor");
    active.add(index);
    for (const dependency of step.after) visit(dependency);
    for (const output of step.outputs) {
      if (outputs.has(output)) throw new Error("action output collision: " + output);
      outputs.add(output);
    }
    active.delete(index);
    finished.add(index);
  }
  for (const index of plan.actions.keys()) visit(index);
}

// Edges here are ordering constraints. Separate checks still run after a
// failed check. An exception from the harness drains all active processes.
export async function executeActions<T>(
  plan: ActionPlan,
  run: (action: PlannedAction) => Promise<T>,
  snapshot: () => string | null,
): Promise<T[]> {
  validateActions(plan);
  const results = new Map<number, T>();
  const active = new Map<number, Promise<{ action: PlannedAction; value: T }>>();
  const pending = new Set(plan.actions);
  let cpu = plan.capacity.cpu,
    memory = plan.capacity.memoryMiB;
  let writer = false;
  let baseline: string | null = null;
  try {
    while (pending.size || active.size) {
      for (const action of pending) {
        if (
          writer ||
          (action.policy === "exclusive" && active.size) ||
          action.cost.cpu > cpu ||
          action.cost.memoryMiB > memory ||
          !action.after.every((key) => results.has(key))
        )
          continue;
        if (action.policy === "read" && !active.size) {
          baseline = snapshot();
          if (baseline === null) throw new Error("read-only batch lost source membership");
        }
        writer = action.policy === "exclusive";
        pending.delete(action);
        cpu -= action.cost.cpu;
        memory -= action.cost.memoryMiB;
        active.set(
          action.index,
          run(action).then((value) => ({ action, value })),
        );
      }
      if (!active.size) throw new Error("no runnable check");
      // Only one completion advances the dependencies and resource counters.
      // oxlint-disable-next-line eslint/no-await-in-loop
      const { action, value } = await Promise.race(active.values());
      active.delete(action.index);
      results.set(action.index, value);
      cpu += action.cost.cpu;
      memory += action.cost.memoryMiB;
      writer = false;
      if (!active.size && baseline !== null) {
        if (snapshot() !== baseline) throw new Error("check inputs changed during read-only batch");
        baseline = null;
      }
    }
  } finally {
    await Promise.allSettled(active.values());
  }
  return plan.actions.map((a) => {
    if (!results.has(a.index)) throw new Error("missing check: " + a.member);
    return results.get(a.index)!;
  });
}
