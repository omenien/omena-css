// Independent oracle for a small, generated CSS Variables fragment. It never
// reads the product syntax tree. The same *inputs*, serialized to CSS, are
// sent to the Rust product boundary only after computing the expected result.
import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { browser } from "./browser-observations.mjs";
const driver = process.argv[2];
const out = process.argv[3];
const seed = 162;
let state = seed;
function random() {
  state = (Math.imul(1664525, state) + 1013904223) >>> 0;
  return state;
}
function run(rows) {
  const r = spawnSync(driver, [], {
    input: rows.map((v) => JSON.stringify(v)).join("\n") + "\n",
    encoding: "utf8",
    maxBuffer: 96 << 20,
    timeout: 180000,
  });
  if (r.status !== 0) throw new Error([r.status, r.error, r.stderr.slice(-1100)].join(" "));
  const results = r.stdout
    .trim()
    .split("\n")
    .map((v) => JSON.parse(v));
  assert.deepEqual(
    rows.map((v) => v.id),
    results.map((v) => v.id),
  );
  return results;
}
const invalid = ["invalid"],
  unknown = ["unknown"];
const lit = (v) => ["literal", v];
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const join = (a, b) => (same(a, b) ? a : unknown);
const ref = (name, alt) => ({ name, alt });
const css = (v) =>
  typeof v === "string" ? v : "var(" + v.name + (v.alt === undefined ? "" : "," + css(v.alt)) + ")";
const declarations = (defs) =>
  Object.entries(defs)
    .map(([k, v]) => k + ":" + css(v) + ";")
    .join("");
const regText = (r) =>
  r ? '@property --a{syntax:"<length>";inherits:' + r.inherits + ";initial-value:4px;}" : "";
const sheet = ({ root, child, reg }, extra = "") =>
  regText(reg) +
  ":root{" +
  declarations(root) +
  "}" +
  extra +
  ".probe{" +
  declarations(child) +
  "padding-left:var(--a,88px)}";
const keys = (v) => (typeof v === "string" || v === undefined ? [] : [v.name, ...keys(v.alt)]);
// Published Variables 1: compute reachability including unselected fallbacks.
// Deliberately use transitive closure, not the product SCC algorithm.
function cyclic(defs) {
  const reach = new Map(Object.entries(defs).map(([n, v]) => [n, new Set(keys(v))]));
  for (const k of reach.keys())
    for (const deps of reach.values()) if (deps.has(k)) for (const d of reach.get(k)) deps.add(d);
  return new Set([...reach.keys()].filter((k) => reach.get(k).has(k)));
}
// Draft substitution arm: evaluate only demanded fallbacks with a call stack.
// Invalid at computed-value time uses unset for a registered value.
// We generate only whole literal px integers, color keywords and whole var().
function concrete(defs, parent, reg, allEdges) {
  const cycles = allEdges ? cyclic(defs) : new Set();
  const trace = {},
    stack = [],
    values = {};
  const names = new Set([...Object.keys(defs), ...Object.keys(parent), ...(reg ? ["--a"] : [])]);
  function compute(n) {
    if (!names.has(n)) return invalid;
    if (n in values) return values[n];
    if (stack.includes(n)) {
      for (const key of stack.slice(stack.indexOf(n))) cycles.add(key);
      return invalid;
    }
    const initial = reg && n === "--a" ? lit("4px") : invalid;
    const inherit = parent[n] ?? initial;
    const unset = reg && n === "--a" && !reg.inherits ? initial : inherit;
    stack.push(n);
    const v = defs[n] ?? "unset";
    const reads = new Set();
    function get(x) {
      if (typeof x === "string") return lit(x);
      reads.add(x.name);
      const t = compute(x.name);
      return same(t, invalid) && x.alt !== undefined ? get(x.alt) : t;
    }
    let value =
      v === "unset" ? unset : v === "initial" ? initial : v === "inherit" ? inherit : get(v);
    if (cycles.has(n)) value = reg && n === "--a" ? unset : invalid;
    else if (reg && n === "--a" && !["initial", "unset", "inherit"].includes(v)) {
      if (same(value, invalid) || value[1] === "red") value = unset;
      else if (!/^\d+px$/u.test(value[1])) value = unknown;
    }
    stack.pop();
    trace[n] = { references: [...new Set(keys(v))].sort(), reads: [...reads].sort() };
    values[n] = value;
    return value;
  }
  for (const n of names) compute(n);
  return { values, cycles: [...cycles].sort(), trace };
}
function oracle({ root, child, reg }, allEdges) {
  const p = concrete(root, {}, reg, allEdges),
    c = concrete(child, p.values, reg, allEdges);
  const fromParent = !Object.hasOwn(child, "--a") && (!reg || reg.inherits);
  const at = fromParent ? p : c;
  return {
    value: c.values["--a"] ?? invalid,
    cycle: at.cycles.includes("--a"),
    edges: at.trace["--a"],
  };
}

const variants = [
  "chain",
  "diamond",
  "self",
  "twoCycle",
  "cycleOuter",
  "skippedFallback",
  "missingNested",
  "empty",
  "inherits",
  "initial",
  "regInherit",
  "regNoInherit",
  "regSubstitute",
  "regCycle",
  "parentShadow",
  "parentMissing",
  "mutuallyExclusive",
  "validFallback",
  "sharedIndependent",
];
function build(k, mask, shape) {
  const bit = (i) => Boolean(mask & (1 << i));
  const answer = bit(0) ? "12px" : "8px";
  const root = {},
    child = {};
  let reg;
  for (let i = k - 1; i >= 0; i--) {
    root["--p" + i] = bit(i) ? (i === k - 1 ? "23px" : ref("--p" + (i + 1))) : i + 1 + "px";
  }
  const cycle = () => {
    root["--a"] = ref("--b");
    root["--b"] = bit(0) ? ref("--a") : ref("--p0");
  };
  switch (shape) {
    case "chain":
      root["--a"] = ref("--p0");
      break;
    case "diamond":
      root["--a"] = ref("--b", ref("--c"));
      root["--b"] = ref(bit(0) ? "--p1" : "--none");
      root["--c"] = ref("--p1");
      break;
    case "self":
      root["--a"] = bit(0) ? ref("--a", answer) : ref("--p0");
      break;
    case "twoCycle":
      cycle();
      break;
    case "cycleOuter":
      root["--b"] = ref("--c");
      root["--c"] = bit(1) ? ref("--b") : ref("--p0");
      root["--a"] = ref("--b", answer);
      break;
    case "skippedFallback":
      root["--a"] = ref(bit(0) ? "--p1" : "--missing", ref("--a"));
      break;
    case "missingNested":
      root["--a"] = ref("--x", ref("--y", ref(bit(0) ? "--p1" : "--missing", answer)));
      break;
    case "empty":
      root["--a"] = ref(bit(0) ? "--none" : "--p1", "");
      break;
    case "inherits":
      root["--a"] = ref("--p0");
      child["--a"] = bit(1) ? "inherit" : "unset";
      break;
    case "initial":
      root["--a"] = ref("--p0");
      child["--a"] = bit(1) ? "initial" : "inherit";
      break;
    case "regInherit":
    case "regNoInherit":
      reg = { inherits: shape === "regInherit" };
      root["--a"] = "9px";
      child["--a"] = bit(0) ? (bit(1) ? "red" : ref("--p1")) : bit(1) ? "initial" : "unset";
      break;
    case "regCycle":
      root["--a"] = "9px";
      reg = { inherits: bit(0) };
      child["--a"] = bit(1) ? ref("--a") : ref("--none");
      break;
    case "regSubstitute":
      reg = { inherits: false };
      child["--v"] = bit(0) ? "red" : ref("--p1");
      child["--a"] = ref("--v", "5px");
      break;
    case "parentShadow":
      root["--a"] = ref("--p0");
      child["--p0"] = "30px";
      break;
    case "parentMissing":
      root["--a"] = ref("--none", answer);
      child["--none"] = "30px";
      break;
    case "mutuallyExclusive":
      root["--a"] = bit(0) ? ref("--b") : ref("--p1");
      root["--b"] = bit(0) ? ref("--p1") : ref("--a");
      break;
    case "validFallback":
      root["--a"] = ref("--absent", ref("--p0"));
      break;
    case "sharedIndependent":
      root["--a"] = ref("--p0");
      child["--a"] = bit(0) ? "5px" : "inherit";
      child["--p0"] = "19px";
      break;
    default:
      throw Error(shape);
  }
  return { root, child, reg };
}
function queryInference(q) {
  if (q.referenceCustomPropertyFixedPointStatus === "indeterminate") return unknown;
  if (q.referenceCustomPropertyFixedPointStatus === "guaranteedInvalid") return invalid;
  if (q.referenceCustomPropertyFixedPointValue !== undefined)
    return lit(q.referenceCustomPropertyFixedPointValue);
  return null;
}
function pct(a, p) {
  return a.slice().sort((a, b) => a - b)[Math.min(a.length - 1, Math.floor(a.length * p))];
}
function main() {
  const counts = {
    seed,
    shapes: variants.length,
    assignments: {},
    comparable: 0,
    disagree: 0,
    deterministic: 0,
    unknown: 0,
    baselineMismatch: 0,
    exact: 0,
    invalid: 0,
    falseCycle: 0,
    falseResolution: 0,
    edgeChecks: 0,
    positionChecks: 0,
    mutations: {
      dropFallback: 0,
      assumeMissing: 0,
      collapseGuards: 0,
      ignoreRegistration: 0,
      ignoreSelector: 0,
    },
  };
  const results = [],
    errors = [],
    times = {};
  for (let k = 2; k <= 8; k++) {
    const rows = [],
      cases = [];
    for (const shape of variants) {
      for (let m = 0; m < 1 << k; m++) {
        const model = build(k, m, shape);
        const all = oracle(model, true),
          read = oracle(model, false);
        const expected = join(all.value, read.value);
        const id = [k, shape, m].join("/");
        const source = sheet(model);
        rows.push({ id, source, query: m === 0 || m === (1 << k) - 1 || random() % 31 === 0 });
        cases.push({ shape, model, all, read, expected });
      }
    }
    counts.assignments[k] = rows.length;
    assert.equal(rows.length, variants.length * (1 << k));
    const outputs = run(rows);
    const reverse = run(
      rows
        .slice()
        .reverse()
        .filter((_, i) => i % 23 === 0),
    );
    const byId = new Map(outputs.map((v) => [v.id, v]));
    for (const other of reverse) {
      const a = byId.get(other.id);
      assert.deepEqual(
        [other.product, other.cycles, other.evidence],
        [a.product, a.cycles, a.evidence],
      );
      counts.deterministic++;
    }
    times[k] = [0.5, 0.95, 1].map((p) =>
      Math.round(
        pct(
          outputs.map((v) => v.productNs),
          p,
        ) / 1000,
      ),
    );
    for (const [i, r] of outputs.entries()) {
      const { all, read, expected, shape, model } = cases[i];
      const problems = [];
      if (same(all.value, read.value)) counts.comparable++;
      else counts.disagree++;
      if (same(r.product, unknown)) counts.unknown++;
      else if (same(r.product, invalid)) counts.invalid++;
      else counts.exact++;
      if (!same(r.baseline, expected)) counts.baselineMismatch++;
      if (!same(r.product, expected)) {
        problems.push("value");
        if (r.product[0] === "literal") counts.falseResolution++;
      }
      if (r.cycles.includes("--a") && (!all.cycle || !read.cycle)) {
        counts.falseCycle++;
        problems.push("cycle");
      }
      const a = r.evidence["--a"];
      if (
        a &&
        read.edges &&
        ![
          "inherits",
          "initial",
          "regInherit",
          "regNoInherit",
          "regSubstitute",
          "regCycle",
          "sharedIndependent",
        ].includes(shape)
      ) {
        counts.edgeChecks++;
        if (!same(a.references, read.edges.references) || !same(a.reads, read.edges.reads))
          problems.push("edges");
      }
      if (r.query) {
        counts.positionChecks++;
        if (!same(queryInference(r.query), expected)) problems.push("query");
      }
      // Apply each fault to the input relation or its substitution
      // policy, and compare actual outcomes using the same join.
      const mutant = (m) => join(oracle(m, true).value, oracle(m, false).value);
      if (shape === "skippedFallback" && !same(expected, read.value))
        counts.mutations.dropFallback++;
      if (
        shape === "missingNested" &&
        !same(expected, mutant({ ...model, root: { ...model.root, "--a": ref("--x") } }))
      )
        counts.mutations.assumeMissing++;
      if (
        shape === "mutuallyExclusive" &&
        !same(
          expected,
          mutant({ ...model, root: { ...model.root, "--a": ref("--b"), "--b": ref("--a") } }),
        )
      )
        counts.mutations.collapseGuards++;
      if (model.reg && !same(expected, mutant({ ...model, reg: undefined })))
        counts.mutations.ignoreRegistration++;
      if (
        shape === "parentShadow" &&
        !same(expected, mutant({ root: { ...model.root, ...model.child }, child: {} }))
      )
        counts.mutations.ignoreSelector++;
      const result = { ...rows[i], expected, all, read, ...r, problems };
      if (problems.length) errors.push(result);
      results.push(result);
    }
  }
  const data = results.map((r) => JSON.stringify(r)).join("\n") + "\n";
  writeFileSync(out + "/positions.jsonl", data);
  counts.sha256 = createHash("sha256").update(data).digest("hex");
  counts.errors = errors.length;
  counts.microseconds = times;
  writeFileSync(out + "/summary.json", JSON.stringify(counts, null, 2));
  console.log(JSON.stringify(counts));
  if (errors.length) {
    console.log(JSON.stringify(errors.slice(0, 1)).slice(0, 1200));
    process.exitCode = 1;
  }
  for (const n of Object.values(counts.mutations)) assert.ok(n > 0);
}
main();

// Keep guards in the CSS under test. Independently enumerate all models of k
// opaque media predicates and compare their join to the abstract query result.
function guardCases() {
  const evidence = [],
    inputs = [],
    checked = [];
  const profiles = [
    "chain",
    "identical",
    "toggleCycle",
    "xorDefinitions",
    "withFallback",
    "initial",
    "register",
  ];
  for (let k = 2; k <= 8; k++) {
    for (const profile of profiles) {
      const x = { root: { "--a": ref("--v0") }, child: {} };
      const edits = [];
      for (let i = 0; i < k; i++) {
        const key = "--v" + i;
        const next = i + 1 === k ? "3px" : ref("--v" + (i + 1));
        x.root[key] = next;
        edits.push({
          [key]: profile === "identical" || profile === "xorDefinitions" ? next : i + 4 + "px",
        });
      }
      switch (profile) {
        case "toggleCycle":
          edits[k - 1]["--v" + (k - 1)] = ref("--a");
          break;
        case "xorDefinitions":
          x.root["--b"] = ref("--a");
          edits[0]["--a"] = ref("--b");
          edits[0]["--b"] = "3px";
          break;
        case "withFallback":
          edits[k - 1]["--v" + (k - 1)] = ref("--missing", "3px");
          break;
        case "initial":
          edits[0]["--a"] = "initial";
          break;
        case "register":
          x.reg = { inherits: true };
          edits[0]["--a"] = "red";
          break;
      }
      const source = sheet(
        x,
        edits
          .map((arm, i) => "@media (--gate" + i + "){ :root{" + declarations(arm) + "}}")
          .join(""),
      );
      let expected, first;
      const id = k + "/" + profile;
      for (let mask = 0; mask < 1 << k; mask++) {
        const root = Object.assign({}, x.root, ...edits.filter((_, i) => mask & (1 << i)));
        const all = oracle({ ...x, root }, true),
          read = oracle({ ...x, root }, false);
        const result = join(all.value, read.value);
        if (mask === 0) first = result;
        expected = expected ? join(expected, result) : result;
        evidence.push({ id, mask, all, read });
      }
      checked.push({
        id,
        expected,
        partitions: 1 << k,
        omitGuardWouldDiffer: !same(first, expected),
      });
      inputs.push({ source, id, query: true });
    }
  }
  const fixed = [
    [
      "incompatible",
      ":root{--a:1px}@media(min-width:40rem){:root{--a:var(--x,1px)}}@media(max-width:20rem){:root{--x:2px}}",
      lit("1px"),
      3,
    ],
    [
      "sameColorScheme",
      ":root{--a:1px}@media(prefers-color-scheme:dark){:root{--a:var(--x,1px)}}@media(prefers-color-scheme:light){:root{--x:2px}}",
      lit("1px"),
      3,
    ],
    [
      "conditionalParent",
      ":root{--b:9px;--a:var(--b)}@media(--x){.probe{--b:12px}}",
      lit("9px"),
      2,
    ],
    ["indirectCritical", ":root{--a:var(--b);--b:1px}@media(--x){:root{--b:12px}}", unknown, 2],
    ["self", ":root{--a:if(style(--a:ok):1px;else:3px)}", unknown, 1],
    [
      "relative",
      '@property --a{syntax:"<length>";inherits:true;initial-value:5px}.probe{--a:1em;font-size:var(--a)}',
      unknown,
      1,
    ],
    [
      "overflow",
      ":root{--a:1px}" +
        Array.from({ length: 9 }, (_, i) => "@media(--v" + i + "){ :root{--a:" + i + "px}}").join(
          "",
        ),
      unknown,
      1,
    ],
    [
      "independent",
      ":root{--a:7px}" +
        Array.from({ length: 10 }, (_, i) => "@media(--v" + i + "){ :root{--b:" + i + "px}}").join(
          "",
        ),
      lit("7px"),
      1,
    ],
  ];
  for (const [id, css, expected, partitions] of fixed) {
    inputs.push({ id, source: css + ".probe{padding-left:var(--a,88px)}", query: true });
    checked.push({ id, expected, partitions });
  }
  const results = run(inputs);
  const mismatches = [];
  for (const [i, v] of results.entries()) {
    const r = checked[i];
    if (
      !same(v.product, r.expected) ||
      !same(queryInference(v.query), r.expected) ||
      v.partitions !== r.partitions
    )
      mismatches.push([
        v.id,
        v.product,
        r.expected,
        v.partitions,
        r.partitions,
        queryInference(v.query),
      ]);
    Object.assign(r, v, inputs[i], { query: v.query });
  }
  const summary = {
    profiles: profiles.length,
    guardFaultsDetected: checked.filter((v) => v.omitGuardWouldDiffer).length,
    guarded: inputs.length - fixed.length,
    concrete: evidence.length,
    others: fixed.length,
    retained: results.filter((r) => r.product[0] !== "unknown").length,
    productP95: pct(
      results.map((r) => r.productNs),
      0.95,
    ),
    queryP95: pct(
      results.map((r) => r.queryNs),
      0.95,
    ),
    mismatches,
  };
  writeFileSync(
    out + "/guards.json",
    JSON.stringify({ summary, checks: checked, assignments: evidence }),
  );
  console.log(JSON.stringify(summary));
  if (mismatches.length) process.exitCode = 1;
  return inputs;
}

function measured(input) {
  const all = readFileSync(out + "/positions.jsonl", "utf8")
    .trim()
    .split("\n")
    .map((s) => JSON.parse(s));
  const selected = all.filter((r) => {
    const [k, , m] = r.id.split("/");
    return Number(m) < 4 || Number(m) === (1 << Number(k)) - 1;
  });
  const actual = browser(
    (rows) => {
      const el = globalThis.document.createElement("div"),
        style = globalThis.document.createElement("style");
      globalThis.document.body.append(el);
      globalThis.document.head.append(style);
      el.className = "probe";
      return rows.map((source) => {
        style.textContent =
          source + ".probe{--sentinel:var(--a,missing);--observation:var(--sentinel)}";
        const s = globalThis.getComputedStyle(el);
        const value = s.getPropertyValue("--observation").trim();
        return {
          value: value === "missing" ? ["invalid"] : ["literal", value],
          padding: s.paddingLeft,
        };
      });
    },
    selected.map((a) => a.source),
  );
  const comparisons = selected.map((r, i) => ({
    id: r.id,
    source: r.source,
    expected: r.expected,
    all: r.all,
    read: r.read,
    actual: actual[i],
  }));
  const comparable = comparisons.filter((v) => v.expected[0] !== "unknown");
  const errors = comparable.filter((v) => !same(v.expected, v.actual.value));
  const draft = comparisons.filter((v) => !same(v.all.value, v.read.value));
  const observed = browser(
    (rows) => {
      const style = globalThis.document.createElement("style");
      globalThis.document.head.append(style);
      const el = globalThis.document.createElement("div");
      el.className = "probe";
      globalThis.document.body.append(el);
      return rows.map((src) => {
        style.textContent = src;
        const s = globalThis.getComputedStyle(el);
        return [s.fontSize, s.paddingLeft, s.getPropertyValue("--a").trim()];
      });
    },
    input.slice(-8).map((r) => r.source),
  );
  const wpt = JSON.parse(
    readFileSync(new URL("../wpt-corpus/extracted/tier-zero-tuples.json", import.meta.url), "utf8"),
  );
  const tuples = wpt.tuples.filter((r) => r.moduleId === "css-variables");
  const css = tuples.map((t) => ({
    id: t.id,
    source: ":root{--x:9px;--a:" + t.value + "}.probe{width:var(--a,17px)}",
    query: true,
  }));
  const outs = run(css);
  const observations = browser(
    (rows) => {
      const el = globalThis.document.createElement("div"),
        style = globalThis.document.createElement("style");
      globalThis.document.body.append(el);
      globalThis.document.head.append(style);
      el.className = "probe";
      return rows.map((src) => {
        style.textContent = src;
        return globalThis.getComputedStyle(el).width;
      });
    },
    css.map((v) => v.source),
  );
  const wptCases = tuples.map((t, i) => ({
    pin: wpt.source.pin,
    tuple: t,
    computedWidth: observations[i],
    result: outs[i].product,
  }));
  const wptErrors = wptCases.filter((v) =>
    v.tuple.expectedValidity === "valid"
      ? v.computedWidth !== "9px" || !same(v.result, lit("9px"))
      : v.computedWidth !== "17px" || v.result[0] === "literal",
  );
  const summary = {
    cases: actual.length,
    comparable: comparable.length,
    mismatch: errors.length,
    specSplit: draft.length,
    draftMatches: draft.filter((v) => same(v.read.value, v.actual.value)).length,
    wpt: tuples.length,
    wptErrors: wptErrors.length,
  };
  writeFileSync(
    out + "/browser.json",
    JSON.stringify({
      summary,
      comparisons,
      wptCases,
      boundaries: input.slice(-8).map((v, i) => ({ ...v, observed: observed[i] })),
    }),
  );
  console.log(JSON.stringify(summary), errors.slice(0, 1), wptErrors.slice(0, 1));
  if (errors.length || wptErrors.length) process.exitCode = 1;
}

function performanceArms(inputs) {
  const groups = [inputs[0], inputs.at(-9), inputs.at(-2), inputs.at(-1)];
  const rows = [];
  for (let i = -5; i < 20; i++)
    for (const v of i % 2 === 0 ? groups : groups.slice().reverse())
      rows.push({ ...v, id: i + "/" + v.id });
  const output = run(rows);
  const times = groups.map((v) => {
    const values = output.filter(
      (r) => r.id.slice(r.id.indexOf("/") + 1) === v.id && !r.id.startsWith("-"),
    );
    assert.equal(values.length, 20);
    const measure = (k) =>
      [0.5, 0.95, 1].map((p) =>
        Math.round(
          pct(
            values.map((r) => r[k]),
            p,
          ) / 1000,
        ),
      );
    return {
      id: v.id,
      baselineUs: measure("baselineNs"),
      productUs: measure("productNs"),
      queryUs: measure("queryNs"),
    };
  });
  writeFileSync(out + "/times.json", JSON.stringify({ times, output }));
  console.log(JSON.stringify(times));
}
const inputs = guardCases();
measured(inputs);
performanceArms(inputs);
