// A small legal CSS edit universe. All raw edits, costs and winners are
// computed before starting the Rust probe. Each declaration has a distinct
// color. The DOM always matches every edited selector, even the universal one.
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { browser } from "./browser-observations.mjs";
const [, , bin, out] = process.argv;
mkdirSync(out, { recursive: true });
const json = JSON.stringify,
  save = (name, rows) =>
    writeFileSync(out + "/" + name + ".jsonl", rows.map((x) => json(x) + "\n").join(""));
const fragment = (left, right, environment = {}) => ({
  declarations: [left, right].filter(Boolean),
  environment,
});
const decl = (id, layer = null, important = false, classes = 1, guard = null) => ({
  id,
  layer,
  important,
  classes,
  guard,
});
const a = (...args) => decl(11, ...args),
  b = (...args) => decl(21, ...args),
  guard = "@media (min-width: 10px)";
const cases = [
  fragment(a(), b()),
  fragment(a()),
  fragment(a(null, false, 0)),
  fragment(a(null, false, 3), b(null, false, 0)),
];
for (const x of [null, 0, 1]) {
  for (const y of [null, 0, 1]) {
    for (const left of [false, true]) {
      for (const right of [false, true]) {
        cases.push(fragment(a(x, left), b(y, right)));
        cases.push(fragment(a(x, left, 2), b(y, right, 1)));
      }
    }
  }
}
for (const active of [true, false]) {
  for (const args of [
    [null, false, 1],
    [0, true, 1],
    [null, true, 3],
  ])
    cases.push(fragment(a(), b(...args, guard), { [guard]: active }));
}
cases.push(fragment(a(null, false, 1, guard), null, { [guard]: true }));
// Unique source literals and a shared layer order even after moving a rule.
// Switching the independent media input uses an equivalent true/false query
// at the fixed headless viewport.
function cssFor({ declarations, environment }) {
  let text = "@layer l0,l1,l2,l3;",
    positions = [];
  for (const d of declarations) {
    let selector = (d.id === 11 ? ".a" : ".b").repeat(d.classes);
    if (d.attribute) selector += "[data-on]";
    const color = d.id === 11 ? "red" : "blue";
    let rule = (selector || "*") + "{color:" + color + (d.important ? "!important" : "") + "}";
    if (d.guard)
      rule = (environment[d.guard] ? d.guard : "@media (min-width: 100000px)") + "{" + rule + "}";
    if (d.layer !== null) rule = "@layer l" + d.layer + "{" + rule + "}";
    positions.push([
      d.id,
      text.length + rule.indexOf("color:"),
      text.length + rule.indexOf(color) + color.length,
    ]);
    text += rule;
  }
  return { text, positions };
}
// Compare importances, then named layers in source order (reversed if both
// important), then matching selector weights. Ties go to the later rule.
function winner({ declarations, environment }) {
  let best;
  for (const d of declarations) {
    if (d.guard && !environment[d.guard]) continue;
    if (!best) {
      best = d;
      continue;
    }
    if (best.important !== d.important) {
      if (d.important) best = d;
      continue;
    }
    const old = best.layer ?? 999,
      fresh = d.layer ?? 999;
    if (old !== fresh) {
      if (d.important ? fresh < old : fresh > old) best = d;
      continue;
    }
    if (d.classes + Number(!!d.attribute) >= best.classes + Number(!!best.attribute)) best = d;
  }
  return best?.id ?? null;
}
function alphabet(c) {
  const edits = [];
  for (const d of c.declarations) {
    for (const kind of [
      "toggleImportant",
      "moveLayer",
      "moveSourceOrder",
      "increaseSpecificity",
      "addClass",
      ...(d.classes ? ["removeClass"] : []),
    ])
      edits.push({ kind, declarationId: d.id });
  }
  for (const atom of Object.keys(c.environment)) edits.push({ kind: "toggleCondition", atom });
  return edits;
}
function apply(c, edits) {
  const r = structuredClone(c);
  for (const e of edits) {
    const i = r.declarations.findIndex((d) => d.id === e.declarationId),
      d = r.declarations[i];
    switch (e.kind) {
      case "toggleCondition":
        r.environment[e.atom] = !r.environment[e.atom];
        break;
      case "addClass":
        d.classes++;
        break;
      case "removeClass":
        assert.ok(d.classes > 0);
        d.classes--;
        break;
      case "toggleImportant":
        d.important = !d.important;
        break;
      case "increaseSpecificity":
        d.attribute = true;
        break;
      case "moveLayer":
        d.layer = d.layer === null ? 0 : d.layer + 1;
        break;
      case "moveSourceOrder":
        r.declarations.splice(i, 1);
        r.declarations.push(d);
        break;
      default:
        throw Error("unknown edit");
    }
  }
  return r;
}
const price = (seq, cost) =>
  seq.reduce(
    (total, e) =>
      total +
      (cost === "unit" || e.kind === "toggleCondition" || e.kind === "toggleImportant" ? 1 : 2),
    0,
  );
const raws = [],
  rows = [],
  universe = [];
for (const [id, c] of cases.entries()) {
  const atoms = alphabet(c),
    full = cssFor(c),
    base = winner(c);
  assert.ok(atoms.length <= 18 && base !== null);
  const choices = [
    [],
    ...atoms.map((e) => [e]),
    ...atoms.flatMap((e) => atoms.filter((f) => f !== e).map((f) => [e, f])),
  ];
  const edits = choices.map((seq) => {
    const modified = apply(c, seq),
      win = winner(modified),
      css = cssFor(modified);
    const row = {
      id,
      seq,
      css,
      environment: modified.environment,
      winner: win,
      classification: css.text === full.text ? "noop" : win === base ? "preserve" : "flip",
      unit: price(seq, "unit"),
      weighted: price(seq, "weighted"),
    };
    rows.push(row);
    return row;
  });
  for (const cost of ["weighted", "unit"]) {
    const flips = edits.filter((x) => x.winner !== base);
    const minimum = flips.length ? Math.min(...flips.map((x) => x[cost])) : null;
    raws.push({ id, ...c, cost });
    universe.push({ id, base, minimum, edits, cost });
  }
}
save("raw", raws);
const styles = [...new Set(rows.map((x) => x.css.text))],
  chromium = new Map();
for (let i = 0; i < styles.length; i += 1250) {
  const chunk = styles.slice(i, i + 1250);
  const outputs = browser((input) => {
    const el = globalThis.document.createElement("div");
    el.className = "a b";
    el.dataset.on = "";
    globalThis.document.body.append(el);
    globalThis.document.body.style.color = "black";
    const style = globalThis.document.createElement("style");
    globalThis.document.head.append(style);
    return input.map((css) => {
      style.textContent = css;
      return globalThis.getComputedStyle(el).color;
    });
  }, chunk);
  outputs.forEach((val, k) => chromium.set(chunk[k], val));
}
const palette = { "rgb(255, 0, 0)": 11, "rgb(0, 0, 255)": 21, "rgb(0, 0, 0)": null };
const disagreements = [];
for (const row of rows) {
  row.rgb = chromium.get(row.css.text);
  if (row.winner !== palette[row.rgb]) disagreements.push(row);
}
save("edits", rows);
assert.equal(disagreements.length, 0, json(disagreements.slice(0, 1)));
const proc = spawnSync(bin, [], {
  input: raws.map((x) => json(x)).join("\n") + "\n",
  encoding: "utf8",
  timeout: 90000,
  maxBuffer: 64 * 1024 * 1024,
});
assert.equal(proc.status, 0, proc.stderr || String(proc.error));
const reports = proc.stdout
  .trim()
  .split("\n")
  .map((x) => JSON.parse(x));
assert.equal(reports.length, universe.length);
save("reports", reports);
function verify(u, r) {
  const { base, minimum, edits, cost } = u;
  assert.equal(r.publicSafetyClaimReady, false, "safety");
  assert.equal(r.calibrationStage, "schemaOnlyUncalibrated", "calibration");
  assert.equal(r.baselineWinnerDeclarationId, base, "baseline");
  if (r.radius.kind === "infinity") {
    assert.equal(minimum, null, "false infinity");
    assert.deepEqual(r.witness, [], "infinite witness");
    return "noFlipWithinTwo";
  }
  const witness = edits.find((x) => json(x.seq) === json(r.witness));
  assert.ok(witness, "illegal or unverified sequence");
  assert.equal(r.radius.cost, witness[cost], "price");
  assert.equal(witness.classification, "flip", "nonflip");
  assert.equal(palette[witness.rgb], witness.winner, "browser");
  assert.equal(r.radius.cost, minimum, "cheaper");
  return "flip";
}
const discrepancies = [],
  report = [];
for (const [i, u] of universe.entries()) {
  const { report: r, error } = reports[i];
  const row = {
    i,
    id: u.id,
    cost: u.cost,
    expected: u.minimum,
    returned: r?.radius,
    witness: r?.witness,
  };
  try {
    assert.ok(r, error);
    row.result = verify(u, r);
  } catch (e) {
    row.issue = e.message.split("\n")[0];
    discrepancies.push(row);
  }
  report.push(row);
}
save("score", report);
save("discrepancies", discrepancies);
console.log({
  cases: cases.length,
  edits: rows.length,
  distinct: styles.length,
  modelRuns: reports.length,
  discrepancies: discrepancies.length,
  first: discrepancies.slice(0, 1),
});
if (discrepancies.length) process.exit(1);
// Reject both an invalid flip and an actual flip with a cheaper alternative.
const controls = [];
function mutate(index, id, reason, change) {
  const r = structuredClone(reports[index].report);
  change(r);
  assert.throws(
    () => verify(universe[index], r),
    (e) => e.name === "AssertionError" && e.message.split("\n")[0] === reason,
    id,
  );
  controls.push({ index, id, reason });
}
mutate(0, "wrong declaration", "nonflip", (r) => {
  r.witness[0].declarationId = 21;
});
mutate(0, "not applied", "nonflip", (r) => {
  r.witness = [];
  r.radius.cost = 0;
});
mutate(0, "preserving", "nonflip", (r) => {
  r.witness = [{ kind: "addClass", declarationId: 21 }];
  r.radius.cost = 2;
});
mutate(0, "mispriced", "price", (r) => {
  r.radius.cost = 2;
});
mutate(0, "real but dearer", "cheaper", (r) => {
  r.witness = [{ kind: "moveSourceOrder", declarationId: 11 }];
  r.radius.cost = 2;
});
mutate(0, "false infinity", "false infinity", (r) => {
  r.radius = { kind: "infinity" };
  r.witness = [];
});
mutate(0, "authority label", "safety", (r) => {
  r.publicSafetyClaimReady = true;
});
mutate(reports.length - 1, "guard lost", "illegal or unverified sequence", (r) => {
  r.witness[0].atom = "other";
});
save("controls", controls);
const contradiction = "@media (min-width: 1200px) and (max-width: 768px)";
const unsupported = [
  { ...fragment(a(), b(null, false, 1, contradiction), { [contradiction]: true }), cost: "unit" },
  { ...fragment(a(), b()), cost: "zero" },
  { ...fragment(a(), b()), cost: "overflow" },
  { ...fragment(a(), b(null, true)), cost: "overflow" },
  { declarations: [11, 21, 31, 41].map((id) => decl(id)), environment: {}, cost: "unit" },
  { ...fragment(a(null, false, 1, guard), null, { [guard]: false }), cost: "unit" },
  { ...fragment(a(), b(null, false, 1, contradiction), { [contradiction]: false }), cost: "unit" },
];
const more = spawnSync(bin, [], {
  input: unsupported.map((x) => json(x)).join("\n") + "\n",
  encoding: "utf8",
  timeout: 10000,
});
assert.equal(more.status, 0, more.stderr);
const got = more.stdout
  .trim()
  .split("\n")
  .map((x) => JSON.parse(x));
save(
  "boundaries",
  unsupported.map((request, i) => ({ request, response: got[i] })),
);
assert.match(got[0].error, /unrealisable baseline/);
assert.match(got[1].error, /zero cost/);
assert.equal(got[2].report.radius.cost, 4294967295);
assert.match(got[3].error, /cost exceeds/);
assert.match(got[4].error, /capacity 20/);
assert.match(got[5].error, /requires a baseline/);
assert.ok(got[6].report.excludedUnrealisableAssignmentCount > 0);
assert.equal(got[6].report.radius.kind, "infinity");
console.log({ controls: controls.length, boundaries: got.length });
// Width queries share one viewport. Compare the complete guard text against
// actual media evaluation at both boundaries, never a substituted query.
const guards = [
  "@media (min-width: 768px) and (max-width: 1023px)",
  "@media (min-width: 1200px)",
  "@media (max-width: 768px), (min-width: 1200px)",
];
const readings = browser(
  ({ widths, guards }) =>
    widths.map((width) => {
      const frame = globalThis.document.createElement("iframe");
      frame.style.cssText = "border:none;width:" + width + "px;height:50px";
      globalThis.document.body.append(frame);
      const w = frame.contentWindow;
      const env = guards.map((g) => w.matchMedia(g.slice(6)).matches);
      const doc = w.document;
      const style = doc.createElement("style");
      style.textContent =
        "body{color:red}" + guards[0] + "{body{color:blue}}" + guards[1] + "{body{color:green}}";
      doc.head.append(style);
      const rgb = w.getComputedStyle(doc.body).color;
      const measured = w.innerWidth;
      frame.remove();
      return { width, measured, env, rgb };
    }),
  { widths: [375, 767, 768, 769, 900, 1023, 1024, 1199, 1200, 1440], guards },
);
const trials = readings.flatMap(({ env }) => [
  {
    declarations: [a(), b(null, false, 1, guards[0]), decl(31, null, false, 1, guards[1])],
    environment: { [guards[0]]: env[0], [guards[1]]: env[1] },
    cost: "unit",
  },
  { ...fragment(a(), b(null, false, 1, guards[2]), { [guards[2]]: env[2] }), cost: "unit" },
]);
trials.push({ ...trials[0], environment: { [guards[0]]: true, [guards[1]]: true } });
const viewport = spawnSync(bin, [], {
  input: trials.map((r) => json(r)).join("\n") + "\n",
  encoding: "utf8",
  timeout: 30000,
});
assert.equal(viewport.status, 0, viewport.stderr);
const answers = viewport.stdout
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line));
save(
  "widths",
  trials.map((request, i) => ({
    request,
    observation: readings[Math.floor(i / 2)],
    answer: answers[i],
  })),
);
readings.forEach(({ width, measured, env, rgb }, i) => {
  assert.equal(width, measured);
  assert.deepEqual(env, [
    width >= 768 && width <= 1023,
    width >= 1200,
    width <= 768 || width >= 1200,
  ]);
  const wide = answers[2 * i].report,
    either = answers[2 * i + 1].report;
  assert.equal(
    wide?.baselineWinnerDeclarationId,
    { "rgb(255, 0, 0)": 11, "rgb(0, 0, 255)": 21, "rgb(0, 128, 0)": 31 }[rgb],
  );
  assert.equal(wide?.radius.cost, 1);
  assert.equal(either?.baselineWinnerDeclarationId, env[2] ? 21 : 11);
  assert.equal(either?.radius.cost, 1);
});
assert.match(answers.at(-1).error, /unrealisable baseline/);
console.log({ viewports: readings.length, trials: trials.length });
