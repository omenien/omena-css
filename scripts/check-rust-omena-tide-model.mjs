// Exhaust the finite Tide configurations, keeping failing traces distinct
// from TLC/tool failures. No network, checkout writes or ambient Java classpath.
import assert from "node:assert/strict";
import { scopedOutputWriter } from "../packages/check-orchestrator/src/evidence/writer-runner.ts";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL("../tools/tide/", import.meta.url));
const pins = ["tla2tools.sha256", "tla2tools-rebuilt.sha256"].map((file) => {
  const digest = readFileSync(join(dir, file), "utf8").trim();
  assert.match(digest, /^[a-f0-9]{64}$/u);
  return digest;
});
const sha = (x) => createHash("sha256").update(x).digest("hex");
const jar = process.env.TLA2TOOLS_JAR;
assert.ok(jar, "Set TLA2TOOLS_JAR to the artifact built by tools/tide/build_tlc.py");
const jarDigest = sha(readFileSync(jar));
assert.ok(pins.includes(jarDigest), "TLC artifact does not match the pin");
const java = process.env.JAVA_HOME ? join(process.env.JAVA_HOME, "bin", "java") : "java";
const source = (file) => readFileSync(join(dir, file), "utf8");
const tla = source("Tide.tla"),
  cfg = source("Tide.cfg"),
  matrix = source("cases.json");
const data = JSON.parse(matrix);
const out = process.env.OMENA_TIDE_EVIDENCE ? resolve(process.env.OMENA_TIDE_EVIDENCE) : null;
if (out) mkdirSync(out, { recursive: true });
const save = out ? scopedOutputWriter(out, { createOnly: true }) : () => {};
const trials = [
  ...data.baseline.map((mode) => ["pass-" + mode, mode, "none", null]),
  ...Object.entries(data.faults).map(([f, [m, p]]) => ["fault-" + f, m, f, p]),
  ...Object.entries(data.cover).map(([k, [m, p]]) => ["cover-" + k, m, "none", p]),
];
const rows = [],
  traces = {};
function run([id, mode, fault, expected]) {
  const work = mkdtempSync(join(tmpdir(), "omena-tide-"));
  try {
    const config = cfg
      .replace('Mode = "bounded"', "Mode = " + JSON.stringify(mode))
      .replace('Fault = "none"', "Fault = " + JSON.stringify(fault))
      .replace("INVARIANTS ", "INVARIANTS " + (id.startsWith("cover-") ? expected + " " : ""));
    const stage = scopedOutputWriter(work, { createOnly: true });
    stage("Tide.tla", tla);
    stage("Tide.cfg", config);
    save(id + ".cfg", config);
    const time = process.platform === "darwin" ? ["-lp"] : ["-v"];
    const args = [
      ...time,
      java,
      "-XX:+UseParallelGC",
      "-Xmx512m",
      "-cp",
      resolve(jar),
      "tlc2.TLC",
      "-noGenerateSpecTE",
      "-dumpTrace",
      "json",
      "trace.json",
      "-workers",
      "1",
      "-fp",
      "0",
      "-seed",
      "164",
      "-metadir",
      "states",
      "Tide.tla",
    ];
    const result = spawnSync("/usr/bin/time", args, {
      cwd: work,
      timeout: 180000,
      encoding: "utf8",
      maxBuffer: 32 * 1024 * 1024,
    });
    const raw = result.stdout + "\n" + result.stderr;
    save(id + ".txt", raw);
    const counts = raw.match(
      /([\d,]+) states generated, ([\d,]+) distinct states found, ([\d,]+) states left on queue/,
    );
    const row = {
      id,
      mode,
      fault,
      expected,
      configSha256: sha(config),
      rawSha256: sha(raw),
      exit: result.status,
      states: counts?.slice(1).map((x) => Number(x.replaceAll(",", ""))),
      depth: Number(raw.match(/depth of the complete state graph search is (\d+)/)?.[1]) || null,
      outcome: "error",
    };
    rows.push(row);
    if (result.error) throw result.error;
    assert.match(raw, /TLC2 Version 2026\.12\.26\.220436 \(rev: 26dcc43\)/u);
    if (!expected) {
      assert.equal(result.status, 0, raw.slice(-1750));
      assert.match(raw, /Model checking completed\. No error has been found/);
      assert.equal(row.states?.[2], 0);
      assert.ok(row.depth > 0);
      row.outcome = "complete";
    } else {
      if (expected === "Eventual") {
        assert.equal(result.status, 13, raw.slice(-1200));
        assert.match(
          raw,
          /Temporal properties were violated|Temporal property Eventual was violated/,
        );
      } else {
        assert.equal(result.status, 12, raw.slice(-1200));
        assert.ok(
          raw.includes("Error: Invariant " + expected + " is violated."),
          raw.match(/^Error: .*/gm)?.join(" "),
        );
      }
      const trace = readFileSync(join(work, "trace.json"), "utf8");
      save(id + ".json", trace);
      const c = JSON.parse(trace).counterexample;
      assert.ok(c.state.length > 0);
      const ordered = [...c.action].sort((a, b) => a[0][0] - b[0][0]);
      const path = ordered.map(([start, event, end]) => [start[0], event.name, end[0]]);
      row.actions = path.map((a) => a[1]);
      if (expected !== "Eventual") {
        const steps = [...c.state].sort((a, b) => a[0] - b[0]).map(([, x]) => x.v);
        assert.equal(steps.length, path.length + 1);
        assert.ok(path.every(([a, , b], i) => a === i + 1 && b === i + 2));
        if (expected === "Deadline") assert.equal(steps.at(-1).clock, 16, "must reach B+1");
        if (id.startsWith("cover-"))
          traces[id] = steps.map((s, i) => [
            i ? path[i - 1][1] : "Init",
            s.index,
            s.s,
            s.r,
            s.gen,
            s.watch,
            s.scope.sort().join(""),
            s.frozen.sort().join(""),
            s.q,
            s.applied,
            s.frames,
            s.sa,
            s.ra,
            s.stray,
          ]);
      }
      row.outcome = id.startsWith("cover-") ? "reached" : "detected";
    }
    console.log(id, row.outcome, expected ?? row.states);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}
for (const t of trials) {
  try {
    run(t);
  } catch (e) {
    console.error(t[0], e.message);
    process.exitCode = 1;
  }
}
const summary = {
  jarDigest,
  model: sha(tla),
  base: sha(cfg),
  matrix: sha(matrix),
  attempts: trials.length,
  rows,
};
save("results.json", JSON.stringify(summary, null, 2) + "\n");
const fixture = JSON.stringify(traces, null, 2) + "\n";
save("replay.json", fixture);
if (!process.exitCode) {
  if (process.argv.includes("--write-replay")) scopedOutputWriter(dir)("replay.json", fixture);
  else
    assert.deepEqual(
      traces,
      JSON.parse(source("replay.json")),
      "Rust replay input does not match this exploration",
    );
}
