// Passes must preserve effective values, including the losing declaration
// when the authored winner is rejected at parse time or after var() expansion.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { browser } from "./browser-observations.mjs";
const api = createRequire(import.meta.url)("../../omena-napi/pkg");
const path = "/work/app.css";
const inputs = [
  ["padding-left", "calc(2 * 1px)"],
  ["padding-left", "calc(-5px)"],
  ["padding-left", "calc(1px - 4px)"],
  ["padding-left", "calc(1px+2px)"],
  ["padding-left", "calc(1px+ 1px)"],
  ["padding-left", "calc(1px/**/+/**/2px)"],
  ["padding-left", "calc(0 + 4px)"],
  ["padding-left", "calc(1px / 1px)"],
  ["padding-left", "calc(1px + (2px - 2px))"],
  ["padding-left", "calc(1em + 1px)"],
  ["padding-left", "calc(+1px + -2px)"],
  ["padding-left", "calc(2% - 5%)"],
  ["padding-left", "calc(1 + 2)"],
  ["padding-left", "calc(10vw - 12vw)"],
  ["padding-left", "calc(1px / 3)"],
  ["padding-left", "calc(1px / 1px * 2px)"],
  ["padding-left", "calc(2 * var(--a))"],
  ["padding-left", "calc(1px * 0)"],
  ["padding-left", "calc(0px)"],
  ["padding-left", "calc(2px / 0)"],
  ["opacity", "calc(20% + .2)"],
  ["opacity", "calc(1 / 3)"],
  ["opacity", "calc(1px / 2px)"],
  ["opacity", "calc(2 - (25% / (3rem - 25%)))"],
  ["opacity", "calc(1fr / 1fr)"],
  ["opacity", "calc(1e200 * 1e200)"],
  ["opacity", "calc(0/0)"],
  ["z-index", "calc(1.7)"],
  ["z-index", "calc(.1 + .4)"],
  ["z-index", "calc(1 - 3.5)"],
  ["z-index", "calc(2147483647 * 3)"],
  ["animation-duration", "calc(-2s)"],
  ["animation-duration", "min(-3s,5s)"],
  ["animation-duration", "calc(.1s + .2s)"],
  ["rotate", "calc(1turn + .01turn)"],
  ["border-left-width", "calc(-1px)"],
  ["width", "calc(-1px)"],
  ["padding-left", "max(-2px,-1px)"],
  ["padding-left", "clamp(1px,2px,3px)"],
  ["content", '"calc(1px + 1px)"'],
  ["color", "rgb(calc(100 + 23), 2, 3)"],
  ["transform", "translateX(calc(1px+ 2px))"],
  ["padding-left", "calc(1px * abs(-2))"],
  ["padding-left", "calc(1px * sign(-0))"],
  ["margin-left", "calc(-1px)"],
  ["margin-left", "calc(1px - 4px)"],
  ["animation-duration", "sqrt(.25)s"],
  ["padding-left", "pow(2,3)rem"],
  ["width", "clamp(none,1px,none)"],
  ["margin-left", "calc(1e-10px * 3)"],
  ["width", "calc(1e3px * .1)"],
  ["width", "calc(1px * (3rem / 2rem))"],
  ["width", "calc(1e-12px / 1e-9)"],
  ["width", "calc(100% / 3)"],
  ["margin-left", "calc(1px*var(--a) / var(--a))"],
  ["opacity", "calc(25% / (3rem - 25%))"],
  ["opacity", "calc(1%/1%)"],
  ["line-height", "calc(1px * 2)"],
  ["padding-left", "calc(1px * 2) !important"],
  ...[
    "sign(-0)",
    "sign(0px)",
    "abs(0)",
    "sqrt(0)",
    "pow(0, 1)",
    "log(1)",
    "mod(5,5)",
    "round(0.1, 1)",
    "rem(1px, 2px)",
    "sign(0em)",
    "hypot(0,0)",
    "calc(1 - 1)",
    "calc(1px / 1px * 2px)",
    "calc(2 * var(--a))",
    "calc(1px* 1)",
    "calc(0px - 1px)",
    "clamp(1px, -1px, 8px)",
    "calc(2e-999px * 1e5)",
    "calc(1px - -0px)",
    "calc(1e20px - 1e20px)",
    "calc(1e-16px + 1px - 1px)",
    "calc(1px / (1e-9 * 1e9))",
    "calc(2.5px / 1)",
    "sign(abs(-1em))",
    "round(up, 0px,1px)",
    "calc(-1 * sign(-0))",
    "min(1px,2px)",
    "max(1px,2px)",
    "calc(1px + 100%)",
    "min(2%, 1%)",
  ].flatMap((x) => [
    ["padding-left", x],
    ["opacity", x],
    ["transform", "translateX(" + x + ")"],
    ["filter", "brightness(" + x + ")"],
    ["box-shadow", "0 0 " + x + " blue"],
  ]),
];
const rows = [];
for (const [i, [p, v]] of inputs.entries())
  for (const pass of ["calc-reduction", "custom-property-static-resolve", "combined"]) {
    const initial =
      {
        opacity: ".31",
        "z-index": "7",
        rotate: "2deg",
        "animation-duration": "10s",
        content: '"previous"',
        color: "red",
        transform: "translateX(10px)",
        filter: "brightness(2)",
        "box-shadow": "0px 0px 5px black",
      }[p] ?? "19px";
    const source =
      ":root{--a:1px;--b:" +
      v +
      "}.probe{position:relative;display:block;border-style:solid;" +
      p +
      ":" +
      initial +
      ";" +
      p +
      ":" +
      (pass === "calc-reduction" ? v : "var(--b)") +
      "}";
    const passes =
      pass === "combined" ? ["custom-property-static-resolve", "calc-reduction"] : [pass];
    const result = JSON.parse(
      api.buildStyleSourcesWithContextJson(
        path,
        JSON.stringify([{ stylePath: path, styleSource: source }]),
        passes,
        "",
        "",
      ),
    );
    const ex = result.execution;
    assert.deepEqual(result.unknownPassIds, []);
    assert.equal(ex.provenancePreserved, true);
    assert.deepEqual(result.sourceMapV3.sourcesContent, [source]);
    assert.equal(result.sourceMapV3.version, 3);
    const out = ex.outputCss;
    rows.push({
      i,
      pass,
      p,
      v,
      source,
      out,
      edit: source !== out,
      decision: ex.decisions.map((d) => d.kind),
      segments: result.sourceMapV3.x_omenaSegmentCount,
    });
  }
const measurements = browser((rows) => {
  const s = globalThis.document.createElement("style");
  globalThis.document.head.append(s);
  globalThis.document.body.innerHTML = "<div class=probe>test</div>";
  const e = globalThis.document.querySelector(".probe");
  return rows.map((r) =>
    [r.source, r.out].map((src) => {
      s.textContent = src;
      return globalThis.getComputedStyle(e).getPropertyValue(r.p);
    }),
  );
}, rows);
for (const [k, r] of rows.entries())
  console.log(
    JSON.stringify({
      ...r,
      measured: measurements[k],
      diff: measurements[k][0] !== measurements[k][1],
    }),
  );

assert.ok(
  rows.some(
    (r) =>
      r.pass === "combined" && r.v === "calc(2 * var(--a))" && /padding-left:\s*2px/.test(r.out),
  ),
);
assert.ok(rows.some((r) => !r.edit && r.pass === "calc-reduction"));
assert.deepEqual(
  rows.filter((_, i) => measurements[i][0] !== measurements[i][1]),
  [],
);
