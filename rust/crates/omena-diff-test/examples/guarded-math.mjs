// Drive a real cascade cursor. Expected branches are derived from the
// generated subject's CSS and explicit media state, never from the product.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { browser } from "./browser-observations.mjs";
const [, , exe, out] = process.argv;
mkdirSync(out, { recursive: true });
const rows = [];
const prop = {
  width: "1px",
  opacity: "2",
  "animation-duration": "1s",
  rotate: "1deg",
  "z-index": "2",
  "border-top-width": "1px",
};
const operator = ["+", "-", "*", "/"];
const leaves = [
  ["3", "n"],
  ["4px", "l"],
  ["2rem", "l"],
  ["3ms", "t"],
  ["5s", "t"],
  ["9deg", "a"],
  ["10%", "p"],
  ["1dpi", "r"],
  ["2Hz", "h"],
  ["1fr", "f"],
];
const want = {
  width: "l",
  opacity: "np",
  "animation-duration": "t",
  rotate: "a",
  "z-index": "n",
  "border-top-width": "l",
};
const render = (property, name, op) => {
  const rhs = op === "*" || op === "/" ? "2" : prop[property];
  return "calc(" + name + " " + op + " " + rhs + ")";
};
function expected(property, t, op) {
  const correct = t === "p" && property === "width" ? "l" : t;
  if ((op === "+" || op === "-") && correct !== want[property][0]) return "invalid";
  return want[property].includes(correct) ? "valid" : "invalid";
}
function add(prefix, property, value, arms, kind, op, terminal, extra = {}) {
  const source = prefix + ".probe{" + property + ":" + value + "}";
  rows.push({
    id: rows.length,
    source,
    property,
    value,
    needle: "--a",
    arms,
    kind,
    op,
    terminal,
    ...extra,
  });
}
const reg = '@property --a{syntax:"<length>";initial-value:8px;inherits:false}';
for (const property of Object.keys(prop))
  for (const op of operator)
    for (const [literal, t] of leaves) {
      const expectedFor = (x) => expected(property, x, op);
      const actual = expectedFor(t);
      const expr = render(property, "var(--a)", op);
      add(":root{--a:" + literal + "}", property, expr, [actual], "known", op, literal);
      add(
        ":root{--b:" + literal + ";--a:var(--b)}",
        property,
        expr,
        [actual],
        "chain",
        op,
        literal,
      );
      add("", property, expr, ["invalidSubstitution"], "missing", op, literal);
      add(
        "",
        property,
        render(property, "var(--a," + literal + ")", op),
        [actual],
        "fallback",
        op,
        literal,
      );
      add(
        ".probe{--a:var(--a)}",
        property,
        render(property, "var(--a," + literal + ")", op),
        [actual],
        "cycle",
        op,
        literal,
      );
      add(
        ":root{--a:" + literal + "}@media(min-width:800px){:root{--a:1s}}",
        property,
        expr,
        [actual, expectedFor("t")],
        "guard",
        op,
        literal,
      );
      add(
        reg + ".probe{--a:" + literal + "}",
        property,
        expr,
        literal === "2rem" ? ["indeterminateBinding"] : [expectedFor("l")],
        "registered",
        op,
        literal,
      );
      add(
        "@media print{" + reg + "}:root{--a:" + literal + "}",
        property,
        expr,
        ["indeterminateBinding"],
        "unknown",
        op,
        literal,
      );
    }
for (const [initial, local] of [
  ["calc(1 / 3)", ""],
  ["calc(-3 / 2)", ""],
  ["calc(3 / 2)", ""],
  ["0", ".probe{--a:calc(3 / 2)}"],
  ["calc(3 / 2)", ".probe{--a:1px}"],
])
  add(
    '@property --a{syntax:"<integer>";inherits:false;initial-value:' + initial + "}" + local,
    "margin-left",
    "calc(var(--a) * 10px)",
    ["valid"],
    "integer",
  );
for (const s of [
  "20px !",
  "20px !bad",
  "20px !important",
  "20px!important",
  "20px !/**/important",
  "20px !important trailing",
])
  add(":root{--a:2px;--a:" + s + "}", "width", "calc(var(--a,10px) + 1px)", ["valid"], "priority");
for (const [prefix, property, v, expected, kind] of [
  [
    ":root{--a:4px}@media (min-width:800px){:root{--a:1s}}",
    "margin",
    "calc(var(--a) + 2px) 8px",
    ["valid", "invalid"],
    "shorthand",
  ],
  [
    ":root{--a:4px}@media (min-width:800px){:root{--a:1s}}",
    "transform",
    "translateX(calc(var(--a) + 2px))",
    ["valid", "invalid"],
    "transform",
  ],
  [
    ":root{--a:1s}@media (min-width:800px){:root{--a:2deg}}",
    "width",
    "calc(var(--a) + 1px)",
    ["invalid", "invalid"],
    "allInvalid",
  ],
  [
    "@media (min-width:800px){:root{--a:2px}}",
    "width",
    "calc(var(--a) + 1px)",
    ["invalidSubstitution", "valid"],
    "conditionallyMissing",
  ],
  [
    ":root{--a:1px;--b:1px}@media (width > 800px){:root{--a:2s;--b:2s}}",
    "opacity",
    "calc(var(--a) / var(--b))",
    ["valid", "valid"],
    "correlated",
  ],
  [
    ":root{--a:1px;--b:1px}@media (width > 800px){:root{--a:2s;--b:2px}}",
    "opacity",
    "calc(var(--a) / var(--b))",
    ["valid", "invalid"],
    "correlated",
  ],
  [":root{--a:1}", "width", "calc(var(--a)px)", ["unsafeTokenBoundary"], "join"],
  [":root{--a:1px}", "width", "calc(var(--a) + var(--b, 1px))", ["valid"], "two"],
  [":root{--a:1em}.probe{--a:inherit}", "width", "calc(var(--a) + 5px)", ["valid"], "inherited"],
  [
    '@property --a{syntax:"<length>";inherits:false}.probe{--a:1s}',
    "width",
    "calc(var(--a) + 1px)",
    ["invalid"],
    "registrationMissingInitial",
  ],
  [
    '@property --a{syntax:"<length>";inherits:false;initial-value:calc(1em + 4px)}.probe{--a:1s}',
    "width",
    "calc(var(--a) + 1px)",
    ["invalid"],
    "registrationBadInitial",
  ],
  [
    '@property --a{syntax:"<length>";inherits:false;initial-value:calc(1px + 4px)}.probe{--a:1s}',
    "width",
    "calc(var(--a) + 1px)",
    ["valid"],
    "registrationGoodInitial",
  ],
  [":root{--a:1px}", "width", "calc(1px + var(--a) + sin(1))", ["unknown"], "unsupported"],
  [":root{--a:1px}", "width", "calc(" + "1px + ".repeat(520) + "var(--a))", ["unknown"], "budget"],
  [
    ":root{--a:1px}" +
      Array.from(
        { length: 9 },
        (_, i) => "@media(min-width:" + (i + 1) + "px){:root{--a:1px}}",
      ).join(""),
    "width",
    "calc(var(--a) + 1px)",
    [],
    "guardCap",
  ],
])
  add(prefix, property, v, expected, kind);
const input = rows
  .map(
    ({ id, source, property, value, needle }) =>
      JSON.stringify({ id, source, property, value, needle, diagnostics: true }) + "\n",
  )
  .join("");
const r = spawnSync("/usr/bin/time", ["-l", exe], {
  input,
  timeout: 180000,
  encoding: "utf8",
  maxBuffer: 64 << 20,
});
if (r.status !== 0) throw Error(r.stderr + String(r.error));
const actual = r.stdout.trim().split("\n").map(JSON.parse);
assert.equal(rows.length, actual.length);
const checks = rows.map((x) => {
  const y = actual[x.id];
  assert.equal(y.id, x.id);
  const g = y.query?.guardedMath,
    got = g?.arms.map((a) => a.status);
  const invalid = (s) => ["invalid", "invalidSubstitution"].includes(s);
  const status =
    x.arms.length && x.arms.every((s) => s === "valid")
      ? "valid"
      : x.arms.length && x.arms.every(invalid)
        ? "invalid"
        : x.arms.includes("valid") && x.arms.some(invalid)
          ? "conditional"
          : "unknown";
  const error =
    g?.budgetExceeded !== (x.kind === "guardCap") ||
    JSON.stringify(got) !== JSON.stringify(x.arms) ||
    g?.status !== status ||
    (x.kind === "allInvalid" && !y.query?.referencedDeclarationInvalidAtComputedValueTime) ||
    y.diagnostics.some((d) => d.code === "invalidPropertyValue") ||
    (x.arms.includes("valid") && !!y.query?.referencedDeclarationInvalidAtComputedValueTime);
  return {
    ...x,
    got,
    expectedStatus: status,
    status: g?.status,
    error,
    queryNs: y.queryNs,
    query: y.query,
    diagnostics: y.diagnostics,
  };
});
const write = (p, s) => writeFileSync(join(out, p), s);
const lines = (xs) => xs.map((x) => JSON.stringify(x) + "\n").join("");
write("results.jsonl", lines(checks));
write("failures.jsonl", lines(checks.filter((x) => x.error)));
write("time", r.stderr);
// Use the effective value on a real subject and compare a second element
// with only the explicit, substituted declaration (no var() fallback).
const probes = checks.filter(
  (x) =>
    [
      "guard",
      "registered",
      "correlated",
      "allInvalid",
      "conditionallyMissing",
      "priority",
      "integer",
      "transform",
      "shorthand",
      "registrationBadInitial",
      "registrationGoodInitial",
      "registrationMissingInitial",
      "chain",
      "cycle",
      "fallback",
      "missing",
      "join",
    ].includes(x.kind) && x.arms.every((s) => s !== "indeterminateBinding"),
);
const chrome = browser((rows) => {
  const el = globalThis.document.createElement("div"),
    ref = globalThis.document.createElement("div"),
    s = globalThis.document.createElement("style");
  el.className = "probe";
  globalThis.document.body.style.width = "403px";
  globalThis.document.body.append(el, ref);
  globalThis.document.head.append(s);
  return rows.flatMap(({ id, source, property, arms, query }) =>
    arms.map((want, k) => {
      s.textContent = source.replace(/@media\s*\([^)]*\)/g, k ? "@media all" : "@media not all");
      const cs = globalThis.getComputedStyle(el);
      const actual = cs.getPropertyValue(property);
      const text = query.guardedMath?.arms[k]?.substituted;
      ref.style.cssText = "";
      if (text) ref.style.setProperty(property, text);
      const accepts = !!text && globalThis.CSS.supports(property, text);
      const control = globalThis.getComputedStyle(ref).getPropertyValue(property);
      return {
        id,
        k,
        want,
        actual,
        control,
        text,
        binding: cs.getPropertyValue("--a"),
        accepts,
        error: actual !== control || accepts !== (want === "valid"),
      };
    }),
  );
}, probes);
write("chrome.jsonl", lines(chrome));
write("chrome-failures.jsonl", lines(chrome.filter((x) => x.error)));
const summary = Object.fromEntries(
  Object.entries(Object.groupBy(checks, (x) => x.kind)).map(([k, v]) => [
    k,
    {
      n: v.length,
      fail: v.filter((x) => x.error).length,
      arms: v.reduce((n, x) => n + x.arms.length, 0),
      median: v.map((x) => x.queryNs).sort((a, b) => a - b)[Math.floor(v.length / 2)],
    },
  ]),
);
summary.discardGuard = checks.filter((x) => x.arms.length > 1 && x.arms[0] !== x.arms[1]).length;
summary.unknownAsNumber = checks.filter(
  (x) => x.kind === "unknown" && expected(x.property, "n", x.op) !== x.arms[0],
).length;
summary.browser = chrome.length;
summary.browserDiff = chrome.filter((x) => x.error).length;
write("summary.json", JSON.stringify(summary, null, 2));
console.log(JSON.stringify(summary));
if (summary.browserDiff || checks.some((x) => x.error)) process.exitCode = 1;
