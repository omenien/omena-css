// Independent finite domain for whole-module flattening. The input source
// defines the population. Never consume Omena's declarations or winners.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { writeFileSync, mkdirSync } from "node:fs";
import { join, basename } from "node:path";
import postcss from "postcss";
import { browser } from "./browser-observations.mjs";

const [out, ...bins] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
function save(name, rows) {
  writeFileSync(join(out, name + ".jsonl"), lines(rows));
}
function lines(rows) {
  return rows.map((row) => JSON.stringify(row) + "\n").join("");
}
function run(bin, rows) {
  const proc = spawnSync(bin, [], {
    input: lines(rows),
    encoding: "utf8",
    timeout: 180000,
    maxBuffer: 100 << 20,
  });
  assert.equal(proc.status, 0, String(proc.error ?? proc.stderr));
  const result = proc.stdout
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line));
  assert.deepEqual(
    result.map((r) => r.id),
    rows.map((r) => r.id),
  );
  return result;
}
const cells = Array.from({ length: 512 }, (_, i) => ({
  classes: i % 16,
  guards: (i >> 4) % 8,
  depth: i >> 7,
}));
const rows = [];
for (const count of [0, 1, 2, 4])
  for (const stronger of [false, true])
    for (const important of [false, true])
      for (const reverse of [false, true])
        for (const group of ["basic", "guards", "disjoint", "conditional"]) {
          const id = [count, +stronger, +important, +reverse, group].join("/");
          const decl = (n) =>
            " { color: rgb(0, 0, " + n + ")" + (important ? " !important" : "") + "; }";
          const target = ".a" + decl(1);
          let competition = "";
          for (let j = 0; j < count; j++) {
            let sel = (stronger ? ".a" : "") + "." + "bcda"[j];
            const depth = 1 + (j % 3);
            if (group === "guards")
              sel =
                ":where(" +
                Array(depth).fill(".lvl").join(" ") +
                ") " +
                sel +
                ":where([data-g" +
                (j % 3) +
                "])";
            if (group === "disjoint") sel = "div" + sel;
            competition += sel + decl(j + 2);
          }
          const a = (group === "disjoint" ? "span" : "") + target;
          const b =
            group === "conditional" && count ? "@media all {" + competition + "}" : competition;
          let source = "@layer " + (reverse ? "hi, lo" : "lo, hi") + "; @layer hi { " + a + " }";
          if (count) source += " @layer lo { " + b + " }";
          const ast = postcss.parse(source);
          // Each replacement mutates the parent. Walk the original siblings once.
          for (const layer of ast.nodes.slice()) layer.replaceWith(...(layer.nodes ?? []));
          rows.push({
            id,
            path: "App.css",
            closed: true,
            source,
            passes: ["layer-flatten"],
            flat: ast.toString(),
          });
        }
save("matrix", rows);
function reference(css) {
  const root = postcss.parse(css);
  const order = [],
    rules = [];
  root.walkAtRules((at) => {
    if (at.name === "layer")
      for (const layer of at.params.split(",").map((s) => s.trim()))
        if (!order.includes(layer)) order.push(layer);

    if (at.name !== "layer") assert.equal(at.name + " " + at.params, "media all");
  });
  root.walkDecls((decl) => {
    assert.equal(decl.prop, "color");
    let layer;
    for (let p = decl.parent; p; p = p.parent) if (p.name === "layer") layer = p.params;
    const selector = decl.parent.selector;
    const body = selector.replaceAll(/:where\([^)]*\)/gu, "").trim();
    assert.match(body, /^(?:span|div)?(?:\.[a-d])+$/u);
    const guard = selector.match(/data-g([012])/u)?.[1];
    const depth = selector.match(/\.lvl/gu)?.length ?? 0;
    const classes = body.split(".").slice(1);
    const bits = classes.reduce((m, c) => m | (1 << "abcd".indexOf(c)), 0);
    const layerRank = layer === undefined ? order.length : order.indexOf(layer);
    const key = [
      +Boolean(decl.important),
      decl.important ? -layerRank : layerRank,
      classes.length,
      +/^(?:span|div)/u.test(body),
      rules.length,
    ];
    rules.push({
      key,
      guard,
      depth,
      bits,
      tag: body.split(".")[0],
      color: Number(decl.value.match(/, (\d+)\)$/u)[1]),
    });
  });
  rules.sort((a, b) => a.key.reduce((v, val, k) => v || val - b.key[k], 0));
  const values = [];
  for (const tag of ["span", "div"])
    for (const c of cells) {
      let val = 0;
      for (const r of rules)
        if (
          (!r.tag || r.tag === tag) &&
          (r.bits & c.classes) === r.bits &&
          r.depth <= c.depth &&
          (r.guard === undefined || c.guards & (1 << r.guard))
        )
          val = r.color;
      values.push(val);
    }
  return values;
}
const matrix = new Map();
for (const row of rows)
  for (const css of [row.source, row.flat]) if (!matrix.has(css)) matrix.set(css, reference(css));
const results = bins.map((bin) => {
  const evaluated = run(bin, rows);
  const repeated = run(
    bin,
    rows.map((r, i) => ({ ...r, source: evaluated[i].output })),
  );
  const chained = run(
    bin,
    rows.map((r) => ({ ...r, passes: ["rule-merging", "layer-flatten", "media-static-eval"] })),
  );
  const reverse = run(
    bin,
    rows.map((r) => ({ ...r, passes: ["media-static-eval", "layer-flatten", "rule-merging"] })),
  );
  for (const group of [evaluated, repeated, chained, reverse]) {
    for (const r of group) if (!matrix.has(r.output)) matrix.set(r.output, reference(r.output));
  }
  return { bin: basename(bin), evaluated, repeated, chained, reverse };
});
const observed = browser(
  ({ cells, styles }) => {
    const style = globalThis.document.createElement("style");
    globalThis.document.head.append(style);
    globalThis.document.body.style.color = "rgb(0, 0, 0)";
    const nodes = [];
    for (const tag of ["span", "div"])
      for (const c of cells) {
        let parent = globalThis.document.body;
        for (let i = 0; i < c.depth; i++) {
          const e = globalThis.document.createElement("section");
          e.className = "lvl";
          parent.append(e);
          parent = e;
        }
        const el = globalThis.document.createElement(tag);
        for (let j = 0; j < 4; j++) if (c.classes & (1 << j)) el.classList.add("abcd"[j]);
        for (let j = 0; j < 3; j++) if (c.guards & (1 << j)) el.setAttribute("data-g" + j, "");
        parent.append(el);
        nodes.push(el);
      }
    return styles.map((css) => {
      style.textContent = css;
      return nodes.map((n) => Number(globalThis.getComputedStyle(n).color.match(/, (\d+)\)$/)[1]));
    });
  },
  { cells, styles: [...matrix.keys()] },
);
const delta = (a, b) => a.reduce((n, v, i) => n + (v !== b[i]), 0);
let n = 0;
for (const [css, expected] of matrix) {
  const mismatch = delta(expected, observed[n++]);
  assert.equal(mismatch, 0, "reference disagreement in " + css);
}
const stats = [];
for (const { bin, evaluated, repeated, chained, reverse } of results) {
  const details = rows.map(({ id, source, flat }, i) => {
    const e = evaluated[i],
      c = chained[i];
    const base = matrix.get(source);
    const decision = (css) =>
      css !== source && !postcss.parse(css).nodes.some((n) => n.name === "layer" && n.nodes);
    const unsafe = delta(base, matrix.get(flat)) > 0;
    return {
      id,
      unsafe,
      admitted: decision(e.output),
      changed: delta(base, matrix.get(e.output)),
      admissibleCompound: decision(c.output),
      compoundChanged: delta(base, matrix.get(c.output)),
      order: reverse[i].output !== c.output,
      reapplied: repeated[i].output !== e.output,
      edits: e.mutations,
      secondEdits: repeated[i].mutations,
      secondPlan: repeated[i].plan,
      secondDelta: delta(base, matrix.get(repeated[i].output)),
      output: e.output,
      compoundOutput: c.output,
    };
  });
  save(bin + "-observations", details);
  const count = (pred) => details.filter(pred).length;
  const agg = {
    bin,
    inputs: details.length,
    uniqueCSS: matrix.size,
    cellsPerInput: cells.length * 2,
    correctAccept: count((d) => !d.unsafe && d.admitted),
    incorrectAccept: count((d) => d.unsafe && d.admitted),
    correctRefuse: count((d) => d.unsafe && !d.admitted),
    falseRefuse: count((d) => !d.unsafe && !d.admitted),
    sourceDelta: count((d) => d.changed),
    compoundDelta: count((d) => d.compoundChanged),
    order: count((d) => d.order),
    reapplied: count((d) => d.reapplied),
    secondEdits: count((d) => d.secondEdits !== 0),
    secondDelta: count((d) => d.secondDelta),
  };
  stats.push(agg);
  console.log(agg);
}
save("summary", stats);
for (const s of stats) {
  assert.ok(s.correctAccept > 0);
  assert.equal(
    s.incorrectAccept +
      s.sourceDelta +
      s.compoundDelta +
      s.order +
      s.secondEdits +
      s.secondDelta +
      s.reapplied,
    0,
  );
}
