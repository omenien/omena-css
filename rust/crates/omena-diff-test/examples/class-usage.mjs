// A bounded independent grammar for class usage. Never derive the population
// from the producer's fact list, reachability, witness, or candidate ordering.
// Run with the class_usage example executable and an output directory.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { posix } from "node:path";
import { performance } from "node:perf_hooks";
const [, , exe, out] = process.argv;
mkdirSync(out, { recursive: true });
const json = JSON.stringify,
  sorted = (x) => x.map((v) => json(v)).sort(),
  span = (start, end) => ({ start, end });
const save = (name, rows) =>
  writeFileSync(posix.join(out, name), rows.map((x) => json(x) + "\n").join(""));
function digest(...parts) {
  const h = createHash("sha256");
  for (const p of parts) {
    const size = Buffer.alloc(8);
    size.writeBigUInt64LE(BigInt(Buffer.byteLength(p)));
    h.update(size);
    h.update(p);
  }
  return "sha256:" + h.digest("hex");
}
const symbol = (module, key) => ({
  module,
  instance: digest(
    "omena-resolver.module-instance.v0",
    digest("omena-resolver.module.v0", module, "", "", ""),
    "with:none",
  ),
  key,
});
const moduleAt = (i) => "/app/M" + i + ".module.css",
  spec = (i) => "./M" + i + ".module.css",
  file = (i) => "/app/f" + i + ".ts";
const lines = (r, i) => 'import s from "' + r + '";console.log(s.' + i + ");";
const cases = [];
function add(id, styles, sources = {}, name = "a", other = {}) {
  const c = { id, styles, sources, query: moduleAt(0), name, closed: true, ...other };
  cases.push(c);
  return c;
}
function network(id, n, edges, roots, key = "a") {
  const styles = {},
    sources = {};
  for (let i = 0; i < n; i++)
    styles[moduleAt(i)] =
      ".a{" +
      edges
        .filter(([u]) => u === i)
        .map(([, v]) => 'composes:a from "' + spec(v) + '";')
        .join("") +
      "color:red}.idle{color:black}";
  for (const [j, i] of roots.entries()) sources[file(j)] = lines(spec(i), "a");
  return add(id, styles, sources, key);
}
for (let n = 0; n <= 12; n++) {
  const edges = Array.from({ length: Math.max(0, n - 1) }, (_, i) => [i + 1, i]);
  network("chain" + n, Math.max(1, n), edges, n ? [n - 1] : []);
  network(
    "independent" + n,
    2,
    [],
    Array.from({ length: n }, (_, i) => (i % 3 === 1 ? 1 : 0)),
  );
  network(
    "detached" + n,
    n + 2,
    Array.from({ length: n }, (_, i) => [i + 1, i]),
    [],
  );
  for (let seed = 0; seed < 4; seed++) {
    let state = n * 179 + seed + 1;
    const next = (m) => {
      state = (state * 16807) % 2147483647;
      return state % m;
    };
    const more = [],
      roots = [];
    for (let i = 0; i < n; i++) {
      if (next(4) === 0 || i === 0) roots.push(next(6));
      else {
        const from = 1 + next(5);
        more.push([from, next(from)]);
      }
    }
    network("dag-" + n + "-" + seed, 6, more, roots);
  }
}
network(
  "diamond",
  4,
  [
    [3, 2],
    [3, 1],
    [2, 0],
    [1, 0],
  ],
  [3],
);
network(
  "short-long",
  4,
  [
    [3, 2],
    [2, 1],
    [1, 0],
  ],
  [3, 0],
);
network("direct", 2, [], [0]);
network("two", 2, [], [0, 0]);
network(
  "duplicates",
  2,
  [
    [1, 0],
    [1, 0],
  ],
  [1, 1],
);
network("missing", 2, [[1, 0]], [1], "absent");
network(
  "large",
  16,
  Array.from({ length: 15 }, (_, i) => [i + 1, i]),
  [15],
);
const a = moduleAt(0),
  b = moduleAt(1),
  one = { [a]: ".a{color:red}" },
  two = { ...one, [b]: ".a{color:blue}" },
  entry = file(0);
for (let n = 1; n <= 6; n++) {
  const cycle = Array.from({ length: n }, (_, i) => [i, (i + 1) % n]);
  network("cycle" + n, n, cycle, []);
  network("seeded" + n, n, cycle, [0]);
  network("outside" + n, n + 1, [...cycle, [n, 0]], [n]);
}
add("local", { [a]: ".a{color:red}.b{composes:a;color:blue}" }, { [entry]: lines(spec(0), "b") });
add("repeated", one, { [entry]: 'import s from "./M0.module.css";console.log(s.a,s.a);' });
add("type", one, { [entry]: 'import type s from "./M0.module.css";' });
add("open", one, {}, "a", { closed: false });
add("open-used", one, { [entry]: lines(spec(0), "a") }, "a", { closed: false });
for (const target of [a, b])
  add("bare" + (target === a ? 0 : 1), two, { [entry]: lines("#ui", "a") }, "a", {
    aliases: { "#ui": target },
  });
const alias = "ui.module.css";
for (const target of [a, b])
  add("select" + (target === a ? 0 : 1), two, { [entry]: lines(alias, "a") }, "a", {
    aliases: { [alias]: target },
  });
add("absent-edit", one, { [entry]: lines(spec(0), "newkey") }, "newkey", {
  edits: [{ [a]: ".a{color:red}.newkey{color:blue}" }, one, two],
});
add("provider", one, { [entry]: lines(spec(1), "a") }, "a", {
  edits: [{ ...one, [b]: '.a{composes:a from "./M0.module.css";color:blue}' }, one],
});
const extra = (id, css, ts, expectedStatus, expectedReason, other = {}) =>
  add(id, { [a]: css }, ts ? { [entry]: ts } : {}, "a", {
    check: [expectedStatus, expectedReason],
    ...other,
  });
extra(
  "dynamic",
  one[a],
  'import s from "./M0.module.css";console.log(s[k])',
  "unknown",
  "dynamicRead",
);
extra(
  "syntax",
  one[a],
  'import s from "./M0.module.css";console.log(s.a',
  "unknown",
  "incompleteSourceReads",
);
extra("bad-css", ".a{color:red", lines(spec(0), "a"), "unknown", "invalidStylesheet");
extra(
  "type-only",
  "@media print{.a{color:red}}",
  'import type s from "./M0.module.css";',
  "unusedInScope",
  "noReadInSourceSet",
);
extra("branch", ":global(.a) .b{color:blue}", null, "noSuchExport", "absentFromClassTable");
extra(
  "escape",
  ".b\\75 tton{color:blue}",
  lines(spec(0), "button"),
  "noSuchExport",
  "absentFromClassTable",
  { name: "button" },
);
extra(
  "ghost",
  '.a{composes:a from "./M1.module.css";color:red}',
  null,
  "unknown",
  "incompleteComposition",
);
extra(
  "commonjs",
  one[a],
  'const s=require("./M0.module.css");console.log(s.a)',
  "unknown",
  "dynamicRead",
);
extra(
  "importEquals",
  one[a],
  'import s=require("./M0.module.css");console.log(s.a)',
  "unknown",
  "dynamicRead",
);
extra(
  "memberRequire",
  one[a],
  'const s=module.require("./M0.module.css");console.log(s.a)',
  "unknown",
  "dynamicRead",
);
extra(
  "observedPlusUnknown",
  one[a],
  'import s from "./M0.module.css";console.log(s.a,s[k])',
  "used",
  "observedRead",
);
extra(
  "observedPlusMissing",
  one[a],
  'import s from "./M0.module.css";import z from "./other.module.css";console.log(s.a)',
  "used",
  "observedRead",
);
extra(
  "missingTypeInformation",
  one[a],
  "const s=require(path);console.log(s.a)",
  "unknown",
  "unresolvedProvider",
);
extra("tsPaths", one[a], lines("#ui", "a"), "used", "observedRead", {
  paths: { "#ui": ["./missing.module.css", "./M0.module.css"] },
});
extra("mixedPaths", one[a], lines("#ui", "a"), "unknown", "unresolvedProvider", {
  paths: { "#ui": ["./entry.js", "./M0.module.css"] },
});
extra("packageImports", one[a], lines("#ui", "a"), "unknown", "unresolvedProvider", {
  manifests: { "/app/package.json": json({ imports: { "#ui": "./M0.module.css" } }) },
});
for (const [id, imports, script] of [
  ["exact", { "#util": "./src/helper.js", "#*": "./*.css" }, true],
  [
    "many",
    { "#util": { default: "./src/helper.js", types: "./util.d.ts", import: "./util.mjs" } },
    true,
  ],
  ["pattern", { "#u*": "./src/*.ts", "#*": "./*.css" }, true],
  ["mixed", { "#util": { default: "./src/helper.js", browser: "./M0.module.css" } }, false],
  ["absent", { "#other": "./helper.js" }, false],
  ["opaque", { "#util": "pkg/helper.js" }, false],
]) {
  extra(
    "subpath-" + id,
    one[a],
    'import { helper } from "#util"; helper()',
    script ? "unusedInScope" : "unknown",
    script ? "noReadInSourceSet" : "unresolvedProvider",
    {
      manifests: { "/app/package.json": json({ imports }) },
    },
  );
}
const dep = "/app/node_modules/ui/index.module.css";
extra("packageExports", one[a], lines("ui", "a"), "unknown", "unresolvedProvider", {
  styles: { [dep]: one[a] },
  query: dep,
  manifests: {
    "/app/node_modules/ui/package.json": json({
      exports: { ".": { style: "./index.module.css", default: "./index.js" } },
    }),
  },
});
const boundReads =
  'import cn from "classnames/bind";import s from "./M0.module.css";const cx=cn.bind(s);cx("a");cx("typo")';
const combined = boundReads.replace("import s from", "import s, { b } from");
extra("mixedUtility", one[a] + ".b{}", combined, "used", "observedRead");
extra("manifestless", one[a], lines("#ui", "a"), "unknown", "unresolvedProvider");
extra("boundUtility", one[a], boundReads, "used", "observedRead");
extra("boundTypo", one[a], boundReads, "noSuchExport", "absentFromClassTable", { name: "typo" });
extra(
  "escapeWithRead",
  ".b\\75 tton{color:blue}",
  'import s from "./M0.module.css";console.log(s["b\\\\75 tton"])',
  "noSuchExport",
  "absentFromClassTable",
  { name: "button" },
);
extra("observedPlusSass", one[a], lines(spec(0), "a"), "used", "observedRead", {
  styles: { ...one, "/app/base.scss": "$primary:red;" },
});
extra("observedPlusInvalid", one[a], lines(spec(0), "a"), "used", "observedRead", {
  styles: { ...one, [b]: ".z{" },
});
extra("observedPlusParseError", one[a], lines(spec(0), "a"), "used", "observedRead", {
  sources: { [entry]: lines(spec(0), "a"), [file(7)]: "let a=(" },
});
extra(
  "absentIncomplete",
  one[a],
  'import s from "./M0.module.css";console.log(s.b',
  "noSuchExport",
  "absentFromClassTable",
  { name: "b" },
);
extra(
  "shadowed",
  one[a],
  'import s from "./M0.module.css";function f(s){return s.a}',
  "unusedInScope",
  "noReadInSourceSet",
);
extra(
  "importOnly",
  one[a],
  'import {a} from "./M0.module.css";',
  "unusedInScope",
  "noReadInSourceSet",
);
extra(
  "limit",
  ".a{}" + Array.from({ length: 300 }, (_, i) => ".u" + i + "{}").join(""),
  lines(spec(0), "a"),
  "used",
  "traceBudget",
);
const padded = Array.from({ length: 300 }, (_, i) => ".u" + i + "{}").join("") + ".a{}";
extra(
  "sortedTail",
  padded.replace(".a{}", ".zzz{}"),
  lines(spec(0), "zzz"),
  "used",
  "traceBudget",
  { name: "zzz" },
);
extra("tail", padded, lines(spec(0), "a"), "used", "traceBudget");
extra("tailMissing", padded, lines(spec(0), "a"), "noSuchExport", "traceBudget", {
  name: "absent",
});
add(
  "tailAndForeign",
  { [a]: padded, "/app/foreign.scss": ".x{}" },
  { [entry]: lines(spec(0), "a") },
  "a",
  { check: ["used", "traceBudget"] },
);
network(
  "scc-limit",
  7,
  Array.from({ length: 7 }, (_, i) => [i, (i + 1) % 7]),
  [0],
).check = ["used", "traceBudget"];
function grammar(c) {
  const definitions = [],
    premises = [],
    lookups = new Map(),
    excluded = [];
  function lookup(importer, specifier, style) {
    const target = c.aliases?.[specifier] ?? posix.join(posix.dirname(importer), specifier);
    const selected = Object.hasOwn(c.styles, target) ? target : null;
    const candidates = [target];
    if (style || !selected)
      candidates.push(posix.join(posix.dirname(target), "_" + posix.basename(target)));
    lookups.set(json([importer, specifier]), { importer, specifier, candidates, selected });
    return selected;
  }
  for (const [path, css] of Object.entries(c.styles)) {
    for (const m of css.matchAll(/\.([a-z]\w*)\{([^{}]*)\}/g)) {
      const key = m[1],
        start = m.index + 1,
        input = symbol(path, key);
      definitions.push({
        class: input,
        publicName: key,
        site: { path, span: span(start, start + key.length) },
      });
      for (const e of m[2].matchAll(/composes:(\w+)(?: from "([^"]+)")?/g)) {
        const specifier = e[2] ?? null,
          target = specifier ? lookup(path, specifier, true) : path;
        if (!target) continue;
        const i = start + key.length + 1 + e.index,
          loc = span(i, i + e[0].length);
        premises.push({
          input,
          conclusion: symbol(target, e[1]),
          occurrence: {
            site: { path, span: loc },
            declarationId: null,
            bindingSpan: null,
            keySpan: loc,
            specifier,
          },
          multiplicity: 1,
        });
      }
    }
  }
  for (const [path, src] of Object.entries(c.sources)) {
    const t = /^import (type )?s from "([^"]+)";/.exec(src);
    assert.ok(t, "unsupported source");
    if (t[1]) {
      excluded.push({ path, span: span(0, t[0].length) });
      continue;
    }
    const specifier = t[2],
      target = lookup(path, specifier, false);
    if (!target) continue;
    for (const r of src.slice(t[0].length).matchAll(/s\.(\w+)/g)) {
      if (!definitions.some((d) => d.site.path === target && d.publicName === r[1])) continue;
      const i = t[0].length + r.index + 2,
        loc = span(i, i + r[1].length);
      premises.push({
        input: null,
        conclusion: symbol(target, r[1]),
        occurrence: {
          site: { path, span: loc },
          declarationId: "rust-decl:import:s:7:8:" + specifier,
          bindingSpan: span(7, 8),
          keySpan: loc,
          specifier,
        },
        multiplicity: 1,
      });
    }
  }
  const reads = [...lookups.values()],
    query = symbol(c.query, c.name);
  return {
    definitions,
    premises,
    reads,
    query,
    excluded,
    indeterminate: reads.some((r) => r.selected === null),
  };
}
// A raw bitset fixed point. Record every mask, including insufficient and
// dominated alternatives. Reachability here does not assume an acyclic graph.
function ground({ premises, query }) {
  const ids = new Map();
  function bit(v) {
    const k = json(v);
    if (!ids.has(k)) ids.set(k, ids.size);
    return 1 << ids.get(k);
  }
  const q = bit(query),
    edges = premises.map((p) => [p.input ? bit(p.input) : 0, bit(p.conclusion)]);
  assert.ok(ids.size < 31 && edges.length < 31);
  function closure(mask, seed = 0, skipRoots = false) {
    let bits = seed,
      old;
    do {
      old = bits;
      for (let i = 0; i < edges.length; i++) {
        const [u, v] = edges[i];
        if (mask & (1 << i) && (u ? u & bits : !skipRoots)) bits |= v;
      }
    } while (old !== bits);
    return bits;
  }
  const full = (1 << edges.length) - 1,
    all = closure(full);
  const reached = (x) => !!(all & bit(x));
  const classes = [...ids.keys()].map((x) => JSON.parse(x)),
    cycle = [],
    seen = new Set();
  for (const m of classes) {
    if (seen.has(json(m))) continue;
    const reachable = closure(full, bit(m), true);
    const group = classes.filter((x) => bit(x) & reachable && bit(m) & closure(full, bit(x), true));
    if (group.length === 1 && !edges.some(([u, v]) => u === v && v === bit(m))) continue;
    for (const x of group) seen.add(json(x));
    cycle.push(group);
  }
  const closures = [],
    minimal = [],
    minimum = [];
  if (edges.length <= 12) {
    let shortest = Infinity;
    for (let k = 0; k <= full; k++) {
      const actual = closure(k);
      closures.push(actual);
      if (!(q & actual)) continue;
      let count = 0,
        min = true;
      for (let i = 0; i < edges.length; i++)
        if (k & (1 << i)) {
          if (closures[k ^ (1 << i)] & q) min = false;
          count++;
        }
      if (min) {
        minimal.push(k);
        if (count < shortest) {
          minimum.length = 0;
          shortest = count;
        }
        if (count === shortest) minimum.push(k);
      }
    }
  }
  return {
    cycle,
    reachable: reached,
    used: !!(q & all),
    sufficient: (k) => !!(q & closure(k)),
    closures,
    classes,
    minimal,
    minimum,
  };
}
function check(c, r, model, oracle, binding) {
  const response = r.response,
    u = response.classUsage,
    t = u.trace;
  const same = (a, b, why) => assert.deepEqual(a, b, why);
  same(u.binding, binding, "snapshot");
  same(t.scope.binding, binding, "snapshot");
  same(response.primaryFact.reference.snapshot, binding, "snapshot");
  same(t.query, model.query, "query");
  same(t.publicName, c.name, "public key");
  same(t.scope.environment, "unconfiguredCss.allBranches", "environment");
  same(t.runtime, oracle.cycle.length ? "cyclicCompositionInScope" : "notEvaluated", "runtime");
  same(
    t.scope.contentDigests,
    Object.fromEntries(
      Object.entries({ ...c.styles, ...c.sources }).map(([f, v]) => [
        f,
        createHash("sha256").update(v).digest("hex"),
      ]),
    ),
    "digest",
  );
  same(t.scope.namespace, "cssModules.class", "namespace");
  same(t.scope.sourceCorpusComplete, c.closed, "universe");
  same(t.scope.styles, Object.keys(c.styles).sort(), "style inventory");
  same(t.scope.sources, Object.keys(c.sources).sort(), "source inventory");
  same(sorted(t.scope.reads), sorted(model.reads), "candidates");
  same(sorted(t.scope.excludedTypeImports), sorted(model.excluded), "guard");
  same(sorted(t.definitions), sorted(model.definitions), "definitions");
  const canonical = t.premises.map(({ applied: _applied, ...p }) => p);
  same(sorted(canonical), sorted(model.premises), "occurrences");
  const ord = canonical.map((p) => model.premises.findIndex((m) => json(m) === json(p)));
  const alternatives = new Map();
  for (const [i, p] of t.premises.entries()) {
    same(p.applied, !p.input || oracle.reachable(p.input), "firing");
    const key = json(p.conclusion);
    if (!alternatives.has(key)) alternatives.set(key, { anyOf: [], class: p.conclusion });
    alternatives.get(key).anyOf.push(i);
  }
  same(sorted(t.rules), sorted([...alternatives.values()]), "alternatives");
  same(t.components.length, oracle.cycle.length, "cycles");
  for (const g of oracle.cycle) {
    const names = new Set(g.map((v) => json(v))),
      group = t.components.find((z) => z.members.some((m) => names.has(json(m))));
    same(sorted(group.members), sorted(g), "members");
    const seeds = [],
      steps = [];
    for (const [i, p] of t.premises.entries()) {
      if (!names.has(json(p.conclusion))) continue;
      if (p.input && names.has(json(p.input))) steps.push(i);
      else if (!p.input || oracle.reachable(p.input)) seeds.push(i);
    }
    same(group.steps, steps, "cycle steps");
    same(group.seeds, seeds, "cycle seeds");
    same(group.grounded, seeds.length > 0, "cycle grounding");
  }
  const found = model.definitions.some((d) => json(d.class) === json(model.query));
  const status = model.indeterminate
    ? "unknown"
    : !found
      ? "noSuchExport"
      : oracle.used
        ? "used"
        : c.closed
          ? "unusedInScope"
          : "unknown";
  const reason = model.indeterminate
    ? "unresolvedProvider"
    : !found
      ? "absentFromClassTable"
      : oracle.used
        ? "observedRead"
        : c.closed
          ? "noReadInSourceSet"
          : "openSourceSet";
  same([u.status, u.reason], [status, reason], "verdict");
  same(
    response.primaryFact.value,
    { kind: "classUsage", status, reason, traceStatus: "available" },
    "compact",
  );
  same(
    t.negativeRead,
    status === "noSuchExport" ? "exportName" : status === "unusedInScope" ? "usageRoot" : undefined,
    "negative",
  );
  const dag = ord.length <= 12 && oracle.cycle.length === 0;
  if (!dag || !oracle.used) same(t.minimumWitness, undefined, "unsupported minimum");
  if (dag || !oracle.used) same(t.witness, undefined, "unexpected witness");
  if (!oracle.used) return;
  const witness = dag ? t.minimumWitness : t.witness;
  let mask = 0,
    previous = null;
  for (const i of witness) {
    const p = model.premises[ord[i]];
    same(p.input, previous, "chain");
    mask |= 1 << ord[i];
    previous = p.conclusion;
  }
  same(previous, model.query, "query support");
  assert.ok(oracle.sufficient(mask), "insufficient");
  if (dag) {
    assert.ok(oracle.minimal.includes(mask), "subset minimal");
    assert.ok(oracle.minimum.includes(mask), "minimum cardinality");
  }
  if (r.diagnostics)
    assert.ok(
      !r.diagnostics.some(
        (d) => d.code === "unusedSelector" && d.message.startsWith("Selector '." + c.name + "'"),
      ),
      "live diagnostic",
    );
}
function batch(name, batch) {
  save(name + "-inputs.jsonl", batch);
  const res = spawnSync(exe, [], {
    input: batch.map((x) => json(x)).join("\n") + "\n",
    encoding: "utf8",
    timeout: 120000,
    maxBuffer: 64 * 1024 * 1024,
  });
  assert.equal(res.status, 0, res.stderr || String(res.error));
  const results = res.stdout
    .trim()
    .split("\n")
    .map((s) => JSON.parse(s));
  save(name + "-results.jsonl", results);
  assert.equal(results.length, batch.length);
  return results;
}
const rust = batch("raw", cases),
  checks = [],
  errors = [],
  masks = [],
  models = new Map();
const verify = (c, r, id) => {
  const at = performance.now();
  const m = grammar(c),
    o = ground(m);
  const computed = performance.now() - at;
  const pass = performance.now();
  check(c, r, m, o, r.binding);
  const elapsed = performance.now() - pass;
  models.set(id, { m, o, r, c });
  masks.push({
    id,
    classes: o.classes,
    ordered: m.premises,
    closures: o.closures,
    minimal: o.minimal,
    minimum: o.minimum,
  });
  return {
    cycles: o.cycle.length,
    facts: m.premises.length,
    masks: o.closures.length,
    computeMs: computed,
    replayMs: elapsed,
  };
};
for (const [i, c] of cases.entries()) {
  const r = rust[i],
    id = c.id;
  try {
    assert.ok(!r.error, r.error);
    assert.ok(r.parity, "warm");
    const u = r.response.classUsage,
      bytes = Buffer.byteLength(json(r.response)),
      traceBytes = u.trace ? Buffer.byteLength(json(u.trace)) : 0;
    assert.ok(bytes <= 192 * 1024 && traceBytes <= 128 * 1024);
    let metrics;
    if (c.check) {
      assert.deepEqual([u.status, u.reason], c.check);
      if (id.startsWith("subpath-"))
        assert.equal(
          r.diagnostics.some((d) => d.code === "unusedSelector"),
          u.status === "unusedInScope",
        );
      if (id.startsWith("observedPlus")) {
        assert.ok(u.trace.scope.gaps.length);
        assert.ok(u.trace.witness);
        assert.equal(u.trace.minimumWitness, undefined);
      }
      if (u.status === "noSuchExport") {
        assert.deepEqual(r.response.relatedSpans, []);
        assert.equal(u.trace?.minimumWitness, undefined);
        assert.equal(u.trace?.witness, undefined);
      }
      if (id === "boundUtility" || id === "boundTypo" || id === "mixedUtility") {
        assert.equal(u.trace.premises.length, 1);
        const { occurrence, conclusion } = u.trace.premises[0];
        assert.equal(conclusion.key, "a");
        assert.ok(occurrence.declarationId);
        assert.equal(occurrence.specifier, "./M0.module.css");
        assert.equal(
          (id === "mixedUtility" ? combined : boundReads).slice(
            occurrence.bindingSpan.start,
            occurrence.bindingSpan.end,
          ),
          "s",
        );
      }
      if (
        [
          "syntax",
          "commonjs",
          "manifestless",
          "memberRequire",
          "importEquals",
          "packageExports",
          "packageImports",
          "mixedPaths",
          "tsPaths",
        ].includes(id)
      )
        assert.equal(
          r.diagnostics.some((d) => d.code === "unusedSelector"),
          false,
          "usage diagnostic",
        );
    } else metrics = verify(c, r, id);
    checks.push({
      id,
      status: u.status,
      trace: u.traceStatus,
      openUs: r.openUs,
      readUs: r.readUs,
      summaryNs: r.summaryNs,
      warmUs: r.warmUs,
      diagnosticsUs: r.diagnosticsUs,
      bytes,
      traceBytes,
      ...metrics,
    });
    for (const [j, s] of r.steps.entries()) {
      assert.equal(s.previous.response.classUsage.reason, "staleSnapshot", "old admission");
      const changed = { ...c, styles: c.edits[j] };
      verify(changed, s.current, id + "-warm" + j);
      verify(changed, s.fresh, id + "-cold" + j);
      assert.equal(
        s.current.binding.inputCommitment,
        s.fresh.binding.inputCommitment,
        "fresh commitment",
      );
      const canon = (x) => JSON.parse(json(x), (k, v) => (k === "snapshotId" ? null : v));
      assert.deepEqual(canon(s.current.response), canon(s.fresh.response));
    }
  } catch (e) {
    errors.push({ id, issue: e.message, actual: e.actual, expected: e.expected });
  }
}
save("metrics.jsonl", checks);
save("oracle.jsonl", masks);
save("errors.jsonl", errors);
const histogram = (ks) =>
  Object.fromEntries([...new Set(ks)].map((k) => [k, ks.filter((x) => x === k).length]));
console.log({
  cases: cases.length,
  masks: masks.reduce((t, row) => t + row.closures.length, 0),
  statuses: histogram(checks.map((x) => x.status)),
  errors: histogram(errors.map((e) => e.issue.split("\n")[0])),
});
if (errors.length) process.exit(1);
// Each mutation must fail its own independent check. A rejected subprocess
// or a changed status alone is never evidence that a bad proof was caught.
const detected = [];
function tamper(id, defect, why, edit) {
  const { r, m, o, c } = models.get(id);
  const bad = structuredClone(r);
  edit(bad.response.classUsage.trace, bad.response.classUsage, bad);
  assert.throws(
    () => check(c, bad, m, o, r.binding),
    (e) => e.name === "AssertionError" && e.message.split("\n")[0] === why,
    "undetected " + defect,
  );
  detected.push({ id, defect, why });
}
tamper("chain2", "other-module", "occurrences", (t) => {
  t.premises[0].conclusion = symbol(a, "a");
});
tamper("chain2", "other-instance", "occurrences", (t) => {
  t.premises[0].conclusion.instance = "other";
});
tamper("chain2", "value", "occurrences", (t) => {
  t.premises[1].conclusion.key = "idle";
});
tamper("chain2", "missing AND premise", "occurrences", (t) => t.premises.pop());
tamper("chain2", "ungrounded composition", "chain", (t) => t.minimumWitness.shift());
tamper("chain2", "deleted conclusion", "query support", (t) => t.minimumWitness.pop());
tamper("chain2", "fabricated", "occurrences", (t) => t.premises.push(t.premises[0]));
tamper("chain2", "fake byte", "occurrences", (t) => t.premises[1].occurrence.site.span.end--);
tamper("chain2", "bad symbol", "occurrences", (t) => {
  t.premises[0].occurrence.declarationId = "rebound";
});
tamper("repeated", "overcount", "occurrences", (t) => t.premises[0].multiplicity++);
tamper("two", "OR to AND", "alternatives", (t) => {
  t.rules[0].allOf = t.rules[0].anyOf;
  delete t.rules[0].anyOf;
});
tamper("duplicates", "collapse locations", "occurrences", (t) => t.premises.pop());
tamper("chain2", "lost activation", "firing", (t) => {
  t.premises[1].applied = false;
});
tamper("cycle3", "self support", "cycle grounding", (t) => {
  t.components[0].grounded = true;
});
tamper("seeded2", "invented seed", "cycle seeds", (t) => t.components[0].seeds.push(1));
tamper("seeded2", "fake minimum for SCC", "unsupported minimum", (t) => {
  t.minimumWitness = [0];
});
tamper("short-long", "longer proof", "minimum cardinality", (t) => {
  let prev = symbol(moduleAt(3), "a"),
    chain = [t.premises.findIndex((p) => !p.input && json(p.conclusion) === json(prev))];
  while (prev.module !== a) {
    const i = t.premises.findIndex((p) => json(p.input) === json(prev));
    chain.push(i);
    prev = t.premises[i].conclusion;
  }
  t.minimumWitness = chain;
});
tamper("select1", "missing candidate", "candidates", (t) => t.scope.reads[0].candidates.pop());
tamper("select1", "changed winner", "candidates", (t) => {
  t.scope.reads[0].selected = a;
});
tamper("missing", "other namespace", "namespace", (t) => {
  t.scope.namespace = "value";
});
tamper("missing", "population", "definitions", (t) => t.definitions.pop());
tamper("missing", "unbound negative", "negative", (t) => {
  delete t.negativeRead;
});
tamper("detached2", "open", "universe", (t) => {
  t.scope.sourceCorpusComplete = false;
});
tamper("detached2", "environment", "environment", (t) => {
  delete t.scope.environment;
});
tamper("type", "excluded branch", "guard", (t) => {
  t.scope.excludedTypeImports = [];
});
tamper("missing", "stale definition", "digest", (t) => {
  t.scope.contentDigests[a] = "unverified";
});
tamper("missing", "wrong generation", "snapshot", (t) => {
  t.scope.binding.snapshotId.value++;
});
tamper("missing", "wrong bytes", "snapshot", (t) => {
  t.scope.binding.inputCommitment = "stale";
});
tamper("missing", "lie in compact view", "compact", (_, __, r) => {
  r.response.primaryFact.value.status = "used";
});
tamper("large", "fake minimum", "unsupported minimum", (t) => {
  t.minimumWitness = t.witness;
});
save("detected.jsonl", detected);
const changes = [];
for (const id of ["select0", "bare0", "direct", "type", "diamond", "open", "absent-edit"]) {
  const { c, r } = models.get(id);
  const next = { ...c, edits: [], expected: r.binding };
  if (c.aliases) next.aliases = { [Object.keys(c.aliases)[0]]: b };
  else if (id === "open") next.closed = true;
  else if (id === "type") next.sources = { [entry]: lines(spec(0), "a") };
  else if (id === "absent-edit") next.styles = c.edits[0];
  else next.sources = {};
  changes.push(next);
}
const stale = batch("stale", changes),
  changed = batch(
    "changed",
    changes.map((x) => ({ ...x, expected: undefined })),
  );
for (const [i, c] of changes.entries()) {
  assert.equal(stale[i].response.classUsage.reason, "staleSnapshot");
  assert.equal(stale[i].response.classUsage.trace, undefined);
  verify(c, changed[i], "edit-" + c.id);
  assert.notEqual(
    models.get(c.id).r.response.classUsage.status,
    changed[i].response.classUsage.status,
  );
}
save("oracle.jsonl", masks);
console.log({ detected: detected.length, editInterventions: changes.length });
