// Independent type labels from generated trees. The Rust process receives
// authored text only. Keep CSS.supports observations separate from the labels.
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { browser } from "./browser-observations.mjs";
import assert from "node:assert/strict";
const [, , before, after, out] = process.argv;
mkdirSync(out, { recursive: true });
const hash = (s) => createHash("sha256").update(s).digest("hex");
const save = (name, x) => writeFileSync(join(out, name + ".json"), JSON.stringify(x, null, 2));
const dump = (name, x) =>
  writeFileSync(join(out, name + ".jsonl"), x.map((r) => JSON.stringify(r) + "\n").join(""));
const contexts = {
  width: "L",
  opacity: "1P",
  "z-index": "1",
  "animation-duration": "T",
  rotate: "A",
  "border-top-width": "L",
};
const atoms = {
  2: "",
  "1px": "L",
  "3rem": "L",
  "5s": "T",
  "6ms": "T",
  "8deg": "A",
  "25%": "P",
  "2dppx": "R",
  "3Hz": "H",
  "1fr": "F",
};
const ops = ["+", "-", "*", "/"];
const alphabet = Object.keys(atoms);
const props = Object.keys(contexts);
const cases = [];
const source = (t) =>
  typeof t === "string" ? t : "(" + source(t[0]) + " " + t[1] + " " + source(t[2]) + ")";
const expression = (t) => "calc" + source(t);
function count(t) {
  return typeof t === "string" ? 1 : 1 + count(t[0]) + count(t[2]);
}
// Independent normal form: cancel equal letters across the fraction bar.
// Do not erase a percentage premise merely because it cancels.
function typeOf(t, p, mut) {
  if (typeof t === "string") {
    const hint = t === "25%" ? (p === "width" || mut === "hint" ? "L" : "P") : "";
    return [hint || atoms[t], "", hint];
  }
  const x = typeOf(t[0], p, mut),
    y = typeOf(t[2], p, mut);
  if (!x || !y) return null;
  const [a, b, h] = x,
    [c, d, k] = y;
  if (t[1] === "+" || t[1] === "-" || mut === "drop") {
    return a === c && b === d ? [a, b, h || k] : null;
  }
  const div = t[1] === "/" && mut !== "multiply";
  let num = "",
    den = b + (div ? c : d);
  for (const symbol of a + (div ? d : c)) {
    if (den.includes(symbol) && mut !== "cancel") den = den.replace(symbol, "");
    else num += symbol;
  }
  const sorted = (s) => Array.from(s).sort().join("");
  return [sorted(num), sorted(den), h || k];
}
function label(t, p, mut = "") {
  if (mut === "context") p = "width";
  const frac = typeOf(t, p, mut);
  if (!frac) return "invalid";
  const [n, d, h] = frac;
  return !d &&
    (!h || p === "width" || p === "opacity") &&
    n.length <= 1 &&
    contexts[p].includes(n || "1")
    ? "valid"
    : "invalid";
}
function add(row) {
  cases.push({ ...row, id: cases.length });
}
const treeCase = (t, property, kind) =>
  add({ kind, t, property, value: expression(t), expected: label(t, property), nodes: count(t) });
for (const property of props)
  for (const a of alphabet)
    for (const b of alphabet) for (const op of ops) treeCase([a, op, b], property, "pairs");
let seed = 163;
const rand = (n) => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) >>> 8) % n;
const gen = (d) => (d ? [gen(rand(d)), ops[rand(4)], gen(d - 1)] : alphabet[rand(alphabet.length)]);
for (let i = 0; i < 2048; i++) treeCase(gen(2 + rand(3)), props[rand(props.length)], "random");
for (const [property, yes, no, unsupported] of [
  [
    "width",
    [
      "min(1px,2vw)",
      "max(0px,1rem,4%)",
      "clamp(none,1px,none)",
      "calc(1e2px + 1p\\78 )",
      "calc(-.5px + +5em)",
      "c\\61 lc(2PX / 1s * 2ms)",
      "calc((1px + 2%) * 0)",
      "calc(1px /*+*/ + /*-*/ 1px)",
      "calc(PI * 1px)",
      "calc(1px / 0)",
      "calc(1px / 1s * 1s)",
      "calc(1px * (1s / 1s))",
      "calc(1px + 1s * 1px / 1ms)",
    ],
    [
      "calc(1px + 1s)",
      "calc(1px + 0)",
      "calc(1px+ 1px)",
      "calc(1px/**/+/**/1px)",
      "calc(1px/* */+/* */1px)",
      "calc(-(1px))",
      "calc(1px / 1px)",
      "calc(1px / (1s * 1s))",
      "calc(1px + 1s * 0)",
      "calc(1px 2px)",
      "min(1px,)",
      "min(1px,2s)",
      "clamp(1px,none,2px)",
      "calc(1px + (1s - 1s))",
      "calc(0)",
      "calc(1px, 2px)",
      "calc(1px + 1px) red",
    ],
    [
      "calc(var(--a) + 1px)",
      "calc(1qq + 2qq)",
      "calc(sin(1) * 1px)",
      "round(up,1px,1px)",
      "calc(1px + env(foo))",
      "calc(1px + 1s + var(--foo))",
    ],
  ],
  [
    "opacity",
    ["calc(1px / 1rem)", "calc(100% / 3)", "calc(1 / 0)", "calc(2 * 1Hz / 3kHz)"],
    ["calc(1% + 1)", "calc(1px * 1px)", "calc(1px / 1s)"],
    [],
  ],
  ["z-index", ["calc(1.3)", "calc(1s / 1s)"], ["calc(1% / 1%)", "calc(1px)"], []],
  ["rotate", ["calc(1turn - 10deg)"], ["max(1deg,1%)"], []],
  ["border-top-width", ["calc(1px + 1em)"], ["calc(1% - 1px)", "calc(1% / 1% * 1px)"], []],
  ["animation-duration", ["clamp(10ms,1s,none)"], ["calc(1ms / 1s)"], []],
]) {
  for (const [values, expected] of [
    [yes, "valid"],
    [no, "invalid"],
    [unsupported, "notValidatable"],
  ])
    for (const value of values) add({ kind: "spec", value, property, expected });
}
const wpt = JSON.parse(
  readFileSync(new URL("../wpt-corpus/extracted/tier-zero-tuples.json", import.meta.url)),
);
for (const t of wpt.tuples.filter((x) => /(?:calc|min|max|clamp)\(/i.test(x.value)))
  add({
    kind: "wpt",
    property: t.property,
    value: t.value,
    origin: [wpt.source.pin, t.wptPath, t.wptSourceLine, t.id],
    expected: t.expectedValidity,
  });
for (const file of ["bootstrap-reboot-v5.3.3.css", "css-modules-product-grid.module.css"]) {
  const text = readFileSync(
    new URL("../../omena-benchmarks/fixtures/bundler/" + file, import.meta.url),
    "utf8",
  );
  for (const [line, row] of text.split("\n").entries()) {
    const m = row.match(/^\s*([\w-]+):\s*((?:calc|clamp|min|max)\(.*\));/);
    if (m)
      add({
        kind: file.startsWith("bootstrap") ? "oss" : "fixture",
        property: m[1],
        value: m[2],
        origin: [file, hash(text), line + 1],
        expected: m[1].startsWith("--") ? null : "valid",
      });
  }
}
const core = cases.filter((x) => x.t);
const mutants = Object.fromEntries(
  ["drop", "multiply", "cancel", "hint", "context"].map((m) => [
    m,
    core.filter((x) => label(x.t, x.property, m) !== x.expected).length,
  ]),
);
assert.ok(Object.values(mutants).every((x) => x > 0));
const raw = cases
  .map(({ id, value, property }) => JSON.stringify({ id, value, property }) + "\n")
  .join("");
const fingerprint = hash(cases.map((x) => [x.id, x.expected].join("=")).join("\n"));
assert.equal(
  fingerprint,
  "1db3430d4d48cd8b11e30fc00d9b17d3b904bb10beb8aaa26973ae479ea20e31",
  "review changes to the independent corpus and its labels before running the engines",
);
dump("cases", cases);
function run(exe) {
  const r = spawnSync("/usr/bin/time", ["-l", exe], {
    input: raw,
    timeout: 180000,
    encoding: "utf8",
    maxBuffer: 64 << 20,
  });
  if (r.status !== 0) throw Error(String(r.error) + r.stderr);
  const result = r.stdout.trim().split("\n").map(JSON.parse);
  assert.equal(result.length, cases.length);
  result.forEach((j, i) => assert.equal(j.id, i));
  return { result, timing: r.stderr };
}
const records = [];
for (let i = 0; i < 2; i++)
  for (const key of i ? ["after", "before"] : ["before", "after"]) {
    const { timing, result } = run(key === "before" ? before : after);
    records.push({ key, timing });
    if (!i) dump(key, result);
  }
save("timing", records);
const { ua, rows } = browser(
  (rows) => {
    const e = globalThis.document.createElement("div");
    globalThis.document.body.append(e);
    return {
      ua: navigator.userAgent,
      rows: rows.map(({ property: p, value: v }) => {
        e.style.cssText = "";
        const s = globalThis.CSS.supports(p, v);
        if (s) e.style.setProperty(p, v);
        return [s, s ? globalThis.getComputedStyle(e).getPropertyValue(p) : null];
      }),
    };
  },
  cases.map(({ value, property }) => ({ value, property })),
);
save("browser", { ua, rows });
assert.equal(fingerprint, hash(cases.map((x) => [x.id, x.expected].join("=")).join("\n")));
const load = (name) =>
  readFileSync(join(out, name + ".jsonl"), "utf8")
    .trim()
    .split("\n")
    .map(JSON.parse);
const a = load("before"),
  b = load("after");
const browserLabel = (i) => (rows[i][0] ? "valid" : "invalid");
const by = (entries, fn) =>
  Object.fromEntries(Object.entries(Object.groupBy(entries, fn)).map(([k, v]) => [k, v.length]));
const stats = { fingerprint, mutants, ua };
for (const [kind, xs] of Object.entries(Object.groupBy(cases, (e) => e.kind))) {
  const verdicts = (arr) => by(xs, (x) => x.expected + "->" + arr[x.id].class);
  const diffs = xs.filter((x) => x.expected && x.expected !== b[x.id].class);
  const against = xs.filter(
    (x) => b[x.id].class !== "notValidatable" && browserLabel(x.id) !== b[x.id].class,
  );
  const bad = diffs.filter((x) => b[x.id].class !== "notValidatable");
  const detail = (x) => ({ ...x, b: b[x.id], browser: rows[x.id] });
  dump(kind + "-delta", diffs.map(detail));
  dump(kind + "-target", against.map(detail));
  stats[kind] = {
    n: xs.length,
    before: verdicts(a),
    after: verdicts(b),
    false: bad.length,
    browserDisagreements: against.length,
    unsupported: by(diffs, (x) => b[x.id].type?.reason ?? b[x.id].reason),
  };
}
// A type is a separate contract from standard-property validation. The
// latter must respect the registry's supported tier, even on a known type.
const typeChecks = core.map((x) => {
  const t = b[x.id].type;
  const normal = typeOf(x.t, x.property);
  let expectedType = null;
  if (normal) {
    const [n, d, h] = normal;
    const powers = Array.from("LATHRFP", (c) => n.split(c).length - d.split(c).length);
    expectedType = { powers, percentHint: { P: "percent", L: "length" }[h] ?? null };
  }
  const known = t && t.status !== "unknown";
  const error =
    known &&
    (t.status !== x.expected || JSON.stringify(t.result ?? null) !== JSON.stringify(expectedType));
  return {
    id: x.id,
    property: x.property,
    value: x.value,
    expected: x.expected,
    expectedType,
    known,
    t,
    error,
    chrome: browserLabel(x.id),
  };
});
stats.types = {
  all: core.length,
  decided: typeChecks.filter((x) => x.known).length,
  wrong: typeChecks.filter((x) => x.error).length,
  byReason: by(
    typeChecks.filter((x) => !x.known),
    (x) => x.t?.reason,
  ),
  browserDiff: typeChecks.filter((x) => x.known && x.t.status !== x.chrome).length,
};
dump(
  "type-failures",
  typeChecks.filter((x) => x.error),
);
dump(
  "type-target",
  typeChecks.filter((x) => x.known && x.t.status !== x.chrome),
);
const normalized = core.map((x) => b[x.id].typeNs / x.nodes).sort((x, y) => x - y);
stats.nsNode = [0.5, 0.95, 0.99].map((q) => normalized[Math.floor(q * normalized.length)]);
save("summary", stats);
console.log(JSON.stringify(stats));

assert.equal(stats.types.wrong, 0);
assert.ok(stats.types.decided >= 0.95 * stats.types.all);
assert.ok(stats.nsNode[0] <= 5000);
for (const kind of ["pairs", "random", "wpt", "spec", "oss", "fixture"]) {
  assert.equal(stats[kind].false, 0, kind);
  assert.equal(stats[kind].browserDisagreements, 0, kind);
}
