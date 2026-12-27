import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const authority = JSON.parse(
  fs.readFileSync(path.join(repoRoot, "rust/omena-precision-floor-authority.json"), "utf8"),
) as {
  readonly mutationProbes: readonly MutationProbe[];
  readonly executableManifestTest: string;
  readonly gateRederivationTest: string;
  readonly producerGateArms: readonly { id: string }[];
};

interface MutationProbe {
  readonly id: string;
  readonly sourcePath?: string;
  readonly from?: string;
  readonly to?: string;
  readonly changes?: readonly MutationChange[];
  readonly command: readonly string[];
  readonly expectedFailure: string;
}

interface MutationChange {
  readonly sourcePath: string;
  readonly from: string;
  readonly to: string;
}

interface MutationResult {
  readonly schemaVersion: "1";
  readonly product: "omena-transform.precision-floor-source-mutation";
  readonly probeId: string;
  readonly sourcePaths: readonly string[];
  readonly command: readonly string[];
  readonly observedExit: number | null;
  readonly expectedFailure: string;
  readonly restored: true;
  readonly red: true;
}

// Run the real fixture under the default context and a zero-depth challenge.
// A second fixture derives the answer without the manifest's observation path.
function readFixture(test: string, prefix: string, depth: number) {
  const result = spawnSync(
    "cargo",
    [
      "test",
      "--locked",
      "--manifest-path",
      "rust/Cargo.toml",
      "-p",
      "omena-query",
      test,
      "--",
      "--exact",
      "--nocapture",
    ],
    {
      cwd: repoRoot,
      encoding: "utf8",
      env: { ...process.env, OMENA_PRECISION_FLOOR_CONTEXT_DEPTH: String(depth) },
    },
  );
  assert.equal(result.status, 0, test + " failed " + result.stderr);
  const lines = result.stdout.split(/\r?\n/u).filter((line) => line.startsWith(prefix));
  assert.equal(lines.length, 1, test + " must emit one receipt");
  return JSON.parse(lines[0]!.slice(prefix.length)) as unknown;
}

function verifyManifest() {
  type Observation = { readonly output: string; readonly after: string };
  const calibration = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "rust/omena-precision-calibration-report.json"), "utf8"),
  ) as {
    differentialSweep: { rows: readonly Observation[] };
  };
  const manifest = (depth: number) =>
    readFixture(
      authority.executableManifestTest,
      "OMENA_PRECISION_FLOOR_EXECUTABLE_MANIFEST=",
      depth,
    ) as {
      test: string;
      observations: readonly Observation[];
      producerGateArms: readonly { id: string }[];
    };
  const baseline = manifest(2);
  assert.equal(baseline.test, authority.executableManifestTest);
  const byOutput = (rows: readonly Observation[]) => {
    const map = new Map(rows.map((row) => [row.output, row.after]));
    assert.equal(map.size, rows.length, "duplicate precision observation");
    return map;
  };
  const expected = byOutput(calibration.differentialSweep.rows);
  const observed = byOutput(baseline.observations);
  assert.deepEqual([...observed.keys()].sort(), [...expected.keys()].sort());
  for (const [key, value] of expected)
    assert.equal(observed.get(key), value, key + " product observation");
  assert.equal(authority.producerGateArms.length, 6);
  assert.equal(new Set(authority.producerGateArms.map((arm) => arm.id)).size, 6);
  assert.equal(baseline.producerGateArms.length, authority.producerGateArms.length);
  for (const [i, arm] of authority.producerGateArms.entries()) {
    assert.deepEqual(baseline.producerGateArms[i], arm, arm.id + " observed producer gate");
  }
  const challenged = byOutput(manifest(0).observations);
  const derived = readFixture(
    authority.gateRederivationTest,
    "OMENA_PRECISION_FLOOR_GATE_REDERIVATION=",
    0,
  ) as Observation;
  assert.equal(derived.output, "analysisPrecision.contextSensitivity");
  assert.notEqual(derived.after, observed.get(derived.output), "context challenge is vacuous");
  assert.equal(
    challenged.get(derived.output),
    derived.after,
    "challenged executable manifest observation",
  );
  process.stdout.write(
    JSON.stringify({
      product: "rust.precision-manifest",
      observations: observed.size,
      producerGates: baseline.producerGateArms.length,
      derived,
    }) + "\n",
  );
}

if (process.argv[2] === "--verify-manifest") {
  verifyManifest();
  process.exit(0);
}

const requestedArguments = process.argv.slice(2);
assert.equal(
  requestedArguments.length,
  1,
  "usage: check-rust-precision-floor-mutation.ts <probe-id|--all>",
);
const requestedId = requestedArguments[0];
const probes =
  requestedId === "--all"
    ? authority.mutationProbes
    : authority.mutationProbes.filter((candidate) => candidate.id === requestedId);
assert.ok(probes.length > 0, `unknown precision mutation probe: ${requestedId}`);

assert.equal(new Set(probes.map((p) => p.id)).size, probes.length);
const commands = new Map(probes.map(({ command }) => [JSON.stringify(command), command]));
function checkControls() {
  for (const command of commands.values()) {
    const result = spawnSync(command[0]!, command.slice(1), {
      cwd: repoRoot,
      encoding: "utf8",
      maxBuffer: 32 * 1024 * 1024,
    });
    assert.equal(
      result.status,
      0,
      "precision control failed " + command.join(" ") + "\n" + result.stdout + result.stderr,
    );
    if (command[0] === "cargo") assert.match(result.stdout, /test result: ok\. 1 passed;/u);
  }
}
checkControls();
const results = probes.map(runProbe);
checkControls();
const output =
  requestedId === "--all"
    ? {
        schemaVersion: "1",
        product: "omena-transform.precision-floor-source-mutation-suite",
        probeCount: results.length,
        results,
      }
    : results[0];
process.stdout.write(`${JSON.stringify(output, null, 2)}\n`);

function runProbe(probe: MutationProbe): MutationResult {
  assert.ok(probe.command[0] !== undefined, `${probe.id} must declare a command`);
  const changes = mutationChanges(probe);
  const originals = changes.map((change) => {
    const absolutePath = path.join(repoRoot, change.sourcePath);
    const original = fs.readFileSync(absolutePath, "utf8");
    assert.equal(
      original.split(change.from).length - 1,
      1,
      `${probe.id} source must match exactly once before mutation`,
    );
    const mutated = original.replace(change.from, change.to);
    assert.notEqual(mutated, original, `${probe.id} must change the source`);
    return { change, absolutePath, original, mutated };
  });
  assert.equal(
    new Set(originals.map(({ absolutePath }) => absolutePath)).size,
    originals.length,
    `${probe.id} must declare at most one mutation per source path`,
  );
  const mutationPatch = originals
    .map(({ change, original, mutated }) => unifiedPatch(change.sourcePath, original, mutated))
    .join("");

  let transcript = "";
  let status: number | null = null;
  try {
    const apply = spawnSync("git", ["apply", "--whitespace=nowarn", "-"], {
      cwd: repoRoot,
      encoding: "utf8",
      input: mutationPatch,
    });
    assert.equal(apply.status, 0, `${probe.id} mutation apply failed:\n${apply.stderr}`);
    const run = spawnSync(probe.command[0], probe.command.slice(1), {
      cwd: repoRoot,
      encoding: "utf8",
      maxBuffer: 32 * 1024 * 1024,
      env: { ...process.env, OMENA_PRECISION_MUTATION_PROBE: probe.id },
    });
    status = run.status;
    transcript = `${run.stdout ?? ""}\n${run.stderr ?? ""}`;
  } finally {
    const restore = spawnSync("git", ["apply", "--reverse", "--whitespace=nowarn", "-"], {
      cwd: repoRoot,
      encoding: "utf8",
      input: mutationPatch,
    });
    assert.equal(restore.status, 0, `${probe.id} mutation restore failed:\n${restore.stderr}`);
  }

  assert.ok(
    status !== null && status > 0 && status < 126,
    `${probe.id} unexpectedly stayed GREEN:\n${transcript}`,
  );
  const assertion = transcript
    .split(/\r?\n/u)
    .find((line) => line.startsWith("AssertionError [ERR_ASSERTION]: "));
  assert.ok(
    probe.command[0] === "cargo"
      ? transcript
          .split(/\r?\n/u)
          .some(
            (line) =>
              line.startsWith("test ") && line.endsWith(probe.expectedFailure + " ... FAILED"),
          )
      : status === 1 && assertion?.includes(probe.expectedFailure),
    `${probe.id} failed for the wrong reason; expected ${probe.expectedFailure}:\n${transcript}`,
  );
  for (const { absolutePath, original } of originals) {
    assert.equal(
      fs.readFileSync(absolutePath, "utf8"),
      original,
      `${probe.id} source restore failed`,
    );
  }

  return {
    schemaVersion: "1",
    product: "omena-transform.precision-floor-source-mutation",
    probeId: probe.id,
    sourcePaths: changes.map((change) => change.sourcePath),
    command: probe.command,
    observedExit: status,
    expectedFailure: probe.expectedFailure,
    restored: true,
    red: true,
  };
}

function mutationChanges(probe: MutationProbe): readonly MutationChange[] {
  if (probe.changes !== undefined) {
    assert.ok(probe.changes.length > 0, `${probe.id} must mutate at least one source`);
    return probe.changes;
  }
  assert.ok(
    probe.sourcePath !== undefined && probe.from !== undefined && probe.to !== undefined,
    `${probe.id} must declare one source mutation or a changes list`,
  );
  return [{ sourcePath: probe.sourcePath, from: probe.from, to: probe.to }];
}

function unifiedPatch(relativePath: string, before: string, after: string): string {
  const beforeLines = before.split("\n");
  const afterLines = after.split("\n");
  let prefixLength = 0;
  while (
    prefixLength < beforeLines.length &&
    prefixLength < afterLines.length &&
    beforeLines[prefixLength] === afterLines[prefixLength]
  ) {
    prefixLength += 1;
  }
  let suffixLength = 0;
  while (
    suffixLength < beforeLines.length - prefixLength &&
    suffixLength < afterLines.length - prefixLength &&
    beforeLines[beforeLines.length - 1 - suffixLength] ===
      afterLines[afterLines.length - 1 - suffixLength]
  ) {
    suffixLength += 1;
  }

  const context = 3;
  const beforeChangeEnd = beforeLines.length - suffixLength;
  const afterChangeEnd = afterLines.length - suffixLength;
  const beforeStart = Math.max(0, prefixLength - context);
  const afterStart = beforeStart;
  const beforeEnd = Math.min(beforeLines.length, beforeChangeEnd + context);
  const afterEnd = Math.min(afterLines.length, afterChangeEnd + context);
  const lines = [
    `diff --git a/${relativePath} b/${relativePath}`,
    `--- a/${relativePath}`,
    `+++ b/${relativePath}`,
    `@@ -${beforeStart + 1},${beforeEnd - beforeStart} +${afterStart + 1},${afterEnd - afterStart} @@`,
    ...beforeLines.slice(beforeStart, prefixLength).map((line) => ` ${line}`),
    ...beforeLines.slice(prefixLength, beforeChangeEnd).map((line) => `-${line}`),
    ...afterLines.slice(prefixLength, afterChangeEnd).map((line) => `+${line}`),
    ...beforeLines.slice(beforeChangeEnd, beforeEnd).map((line) => ` ${line}`),
  ];
  return `${lines.join("\n")}\n`;
}
