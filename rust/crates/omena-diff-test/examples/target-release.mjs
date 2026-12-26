// Independent release interval reader (not the product generator). Feed the
// selected releases into the public package, including the actual output/map.
import { createRequire } from "node:module";
import assert from "node:assert/strict";
import fs from "node:fs";
import crypto from "node:crypto";
import { browser } from "./browser-observations.mjs";
const require = createRequire(import.meta.url);
const out = process.argv[2];
if (!out) throw new Error("Provide an empty output directory");
fs.mkdirSync(out, { recursive: true });
function write(name, rows) {
  const file = out + "/" + name + ".jsonl";
  fs.writeFileSync(file, rows.map((r) => JSON.stringify(r)).join("\n") + "\n", { flag: "wx" });
  console.log(
    name,
    rows.length,
    crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex"),
  );
}
const boundary = [];
const api = require(process.cwd() + "/rust/crates/omena-napi/pkg"),
  p = "/work/probe.css";
const dataDir = process.cwd() + "/rust/crates/omena-transform-target/data/";
const origin = JSON.parse(
  fs.readFileSync("node_modules/@mdn/browser-compat-data/data.json", "utf8"),
);
// Anchor the observed syntax independently of the feature-to-key mapping.
const paths = {
  light_dark: "types.color.light-dark",
  color_mix: "types.color.color-mix",
  color_function: "types.color.color",
  relative_color: "types.color.rgb.relative_syntax",
  css_nesting: "selectors.nesting",
  cascade_layers: "at-rules.layer",
  css_scope: "at-rules.scope",
  flexbox: "properties.display.flex",
  sticky_positioning: "properties.position.sticky",
  oklch_oklab: "types.color.oklch",
  logical_properties: "properties.margin-inline-start",
};
const features = require(dataDir + "compat-feature-selections.json").features;
assert.deepEqual(features.map((x) => x.table).sort(), Object.keys(paths).sort());
const releases = require(dataDir + "resolver-versions.json").versions;
const bcdNames = {
  and_chr: "chrome_android",
  and_ff: "firefox_android",
  ios_saf: "safari_ios",
  op_mob: "opera_android",
  android: "webview_android",
  samsung: "samsunginternet_android",
};
const cases = {
  light_dark: ["color:light-dark(red,blue)", "color:light-dark(green,4px)"],
  color_mix: ["color:color-mix(in srgb, red, blue)", "color:color-mix(in srgb, red, bad)"],
  color_function: ["color:color(srgb 1 0 0)", "width:color(srgb 1 0 0)"],
  relative_color: ["color:rgb(from red r g b)", "color:rgb(from bogus r g b)"],
  css_nesting: [".probe{&.inner{color:blue}}", ".probe{&:has(:has(.x)){color:blue}}"],
  cascade_layers: [
    "@layer base{.probe{color:blue}}",
    "@layer base{.probe{color:blue!important}}.probe{color:red}",
  ],
  css_scope: ["@scope (:root){.probe{color:blue}}", "@scope (.a) to (.b){.probe{color:blue}}"],
  flexbox: ["display:flex", "display:flext"],
  sticky_positioning: ["position:sticky", "position:stickyx"],
  oklch_oklab: ["color:oklch(62% .10 220)", "color:oklch(black 0.1 120)"],
  logical_properties: ["margin-inline-start:1px", "margin-inline-start:bork"],
};
const asCode = (v) => {
  if (!/^\d+(\.\d+)?$/.test(v)) return NaN;
  const [a, b] = String(v).split(".").map(Number);
  return a * 1000 + (b ?? 0);
};
const supported = (f, b, v) => {
  const node = paths[f.table].split(".").reduce((x, k) => x[k], origin.css),
    rows = [node.__compat.support[bcdNames[b] || b]].flat();
  return rows.some(
    (t) =>
      t &&
      !t.prefix &&
      !t.partial_implementation &&
      !t.alternative_name &&
      !t.flags &&
      asCode(t.version_added) <= v &&
      (!t.version_removed || v < asCode(t.version_removed)),
  );
};
const hash = (x) => crypto.createHash("sha256").update(JSON.stringify(x)).digest("hex");
const show = (b, r) => b + " " + r.join(".").replace(/\.0$/, "");
const targets = features.flatMap((f) =>
  Object.entries(releases).flatMap(([b, rs]) => {
    const i = rs.findIndex(([a, m]) => supported(f, b, a * 1000 + m));
    // Both endpoints around every transition (including loss and return).
    const picks = new Set(i < 0 ? [rs.length - 1] : [i - 1, i, i + 1]);
    for (let j = 1; j < rs.length; j++) {
      const at = (j) => supported(f, b, rs[j][0] * 1000 + rs[j][1]);
      if (at(j) !== at(j - 1)) for (const x of [j - 1, j, j + 1]) picks.add(x);
    }
    return [...picks]
      .filter((k) => k >= 0 && k < rs.length)
      .map((k) => ({
        f,
        b,
        q: show(b, rs[k]),
        position: i < 0 ? "absent" : ["before", "first", "after"][k - i + 1] || "transition",
      }));
  }),
);
for (const f of features)
  for (const q of [
    "",
    "modern",
    "legacy-webview",
    "chrome 80, chrome 154",
    "ie 11",
    "firefox 153, safari 16",
    "safari tp",
    "broken target",
    "chrome > 999",
  ]) {
    targets.push({ f, q, position: "control" });
  }
for (const { f, b, q, position } of targets)
  for (const [kind, decl] of cases[f.table].entries()) {
    const structural = decl.includes("{");
    const css = structural
      ? decl
      : ".probe{" +
        (f.table === "logical_properties" ? "direction:ltr;writing-mode:horizontal-tb;" : "") +
        decl +
        "}@supports (" +
        decl +
        "){.match{color:blue}}";
    for (const enable of [false, true]) {
      const opts = JSON.stringify({
        enableSupportsStaticEval: enable,
        allowLayerFlatten: enable,
        allowScopeFlatten: enable,
        allowLogicalToPhysical: enable,
      });
      try {
        const result = JSON.parse(
          api.buildTargetWithPassesJson(
            p,
            JSON.stringify([{ stylePath: p, styleSource: css }]),
            q,
            opts,
            [],
            "",
            "",
          ),
        );
        const t = result.targetQuery,
          ev = t.targetDataEvidence.find((e) => e.supportTable === f.table),
          rr = ev?.resolvedTargets || [];
        const expected = t.resolvedTargets.length
          ? t.resolvedTargets.every((key) => {
              const [b, v] = key.split(" ");
              return v.split("-").every((point) => supported(f, b, asCode(point)));
            })
          : undefined;
        assert.equal(rr.length, t.resolvedTargets.length);
        if (b) assert.ok(t.resolvedTargets.length, "unresolved release " + q);
        const reasons = rr.map((t) => t.reason);
        const wrong = expected !== ev?.allResolvedTargetsSupported;
        const stale = rr.some((r) => r.supported && !r.matchedThreshold);
        boundary.push({
          reasons,
          stale,
          table: f.table,
          q,
          position,
          kind,
          enable,
          css,
          targets: t.resolvedTargets,
          source: t.targetDataSource,
          profile: t.profileId,
          err: t.resolutionError,
          expected,
          supported: ev?.allResolvedTargetsSupported,
          wrong,
          ids: result.effectivePassIds,
          decisions: result.execution.decisions.map((d) => [
            d.outcome?.passId,
            d.kind,
            d.reason?.kind,
            d.outcome?.mutationCount,
          ]),
          out: result.execution.outputCss,
          map: hash(result.sourceMapV3),
          linked: result.sourceMapV3?.sourcesContent?.includes(css),
          exports: hash(result.execution.cssModuleComposesExports ?? []),
          snapshot: t.targetDataSnapshotId,
          syntax: t.syntaxEvidence,
          refusals: t.capabilityRefusals,
        });
      } catch (error) {
        boundary.push({ table: f.table, q, position, kind, enable, css, error: String(error) });
      }
    }
  }
write("release-intervals", boundary);
assert.ok(boundary.length > 1500);
assert.equal(new Set(boundary.map((r) => r.snapshot)).size, 1);
for (const r of boundary) {
  assert.ok(!r.error && !r.wrong && !r.stale && r.linked && r.out.length, JSON.stringify(r));
  if (r.kind === 1 || r.err || r.q === "safari tp" || r.q === "chrome > 999")
    assert.equal(r.out, r.css, r.q);
  if (r.css.includes("@supports") && !r.out.includes("@supports")) {
    assert.ok(r.enable && r.expected !== false && r.out.includes(".match"), JSON.stringify(r));
  }
  if (r.table === "flexbox" && r.kind === 0 && r.q === "opera 15")
    assert.ok(r.out.includes("display: -webkit-flex"));
}
for (const f of features) {
  const enabled = boundary.filter((r) => r.table === f.table && r.kind === 0 && r.enable);
  assert.ok(
    enabled.some((r) => r.expected && r.out.includes(r.css.split("@supports")[0])),
    f.table,
  );
  assert.ok(
    enabled.some((r) => r.expected === false && r.out !== r.css),
    f.table,
  );
}
const pairs = [];
const spec = fs.readFileSync(
  "rust/crates/omena-transform-passes/data/vendor-prefix-matrix.toml",
  "utf8",
);
const props = [
  ...spec.matchAll(/\[\[property\]\]\s+name = "([^"]+)"\s+prefixes = (\[.*?\])/gu),
].flatMap(([, k, j]) => JSON.parse(j).map((pref) => [k, pref]));
const bcd = origin.css.properties;
const code = (v) => {
  if (!/^\d+(\.\d+)?$/.test(v)) return NaN;
  const [a, b] = String(v).split(".").map(Number);
  return a * 1000 + (b ?? 0);
};
const labels = (property, b, v, prefix) => {
  const rows = [bcd[property].__compat.support[b]]
    .flat()
    .filter(
      (t) =>
        t &&
        !t.alternative_name &&
        !t.flags &&
        !t.partial_implementation &&
        code(t.version_added) <= v &&
        (!t.version_removed || v < code(t.version_removed)),
    );
  return {
    plain: rows.some((t) => !t.prefix),
    prefix: rows.some((t) => t.prefix && t.prefix + property === prefix),
  };
};
for (const q of [
  "chrome 140",
  "safari 16",
  "safari 27",
  "chrome 52",
  "safari 15.2",
  "firefox 60",
  "ie 11",
  "chrome 140, safari 16",
  "chrome 140, ie 11",
  "broken target",
  "chrome > 999",
  "safari tp",
  "modern",
  "legacy",
])
  for (const [name, pf] of props) {
    const value = name === "transform" ? "translateX(2px)" : name === "column-count" ? "2" : "none",
      key = name + ":" + value,
      fk = pf + ":" + value;
    for (const [kind, body] of Object.entries({
      pair: fk + ";" + key,
      add: key,
      diff: fk + ";" + name + ":inherit",
      override: key + ";" + name + ":inherit;" + fk,
      priority: fk + "!important;" + key,
      unsupported: pf + ":var(--v);" + name + ":var(--v)",
    })) {
      const css = ".probe{" + body + "}";
      const result = JSON.parse(
          api.buildTargetWithPassesJson(
            p,
            JSON.stringify([{ stylePath: p, styleSource: css }]),
            q,
            "{}",
            [],
            "",
            "",
          ),
        ),
        t = result.targetQuery;
      const reasons = t.resolvedTargets.flatMap((r) => {
        const [b, v] = r.split(" ");
        return v.split("-").map((point) => labels(name, b, code(point), pf));
      });
      const known = reasons.length > 0 && !q.includes("tp");
      const out = result.execution.outputCss,
        drop = css.includes(pf + ":") && !out.includes(pf + ":"),
        added = !css.includes(pf + ":") && out.includes(pf + ":");
      const need = reasons.some((r) => r.prefix && !r.plain),
        full = known && reasons.every((r) => r.plain);
      const wrong =
        drop &&
        ((reasons.length > 0 && !full) || kind !== "pair" || (!known && !t.recognizedProfile));
      pairs.push({
        q,
        name,
        pf,
        kind,
        css,
        out,
        drop,
        added,
        need,
        full,
        wrong,
        ids: result.effectivePassIds,
        proofs: result.execution.cascadeProofObligations.obligationCount,
        map: result.sourceMapV3?.sourcesContent?.includes(css),
      });
    }
  }
write("prefixes", pairs);
for (const r of pairs) {
  assert.ok(!r.wrong && r.map && !(r.need && r.kind === "add" && !r.added), JSON.stringify(r));
  if (r.drop) assert.ok(r.full && r.kind === "pair" && r.proofs > 0, JSON.stringify(r));
}
assert.ok(pairs.some((r) => r.drop) && pairs.some((r) => r.added && r.need));
const path = "/work/probe.css";
const qs = [
  "chrome 140",
  "chrome 100",
  "chrome 100, chrome 140",
  "safari 16",
  "safari 18",
  "firefox 128",
  "ie 11",
  "chrome 154, ie 11",
  "modern",
  "legacy",
  "broken target",
  "chrome > 999",
];
const declarations = [
  "color:color-mix(no such thing)",
  "color:color-mix(in srgb, red, blue)",
  "color:color-mix(red,blue)",
  "color:color-mix(in srgb, red, blue, lime)",
  "color:color-mix(in srgb,red,not-a-color)",
  "color:light-dark(1px,10px)",
  "color:light-dark(red,blue)",
  "color:light-dark(color-mix(in srgb, red, blue),green)",
  "color:light-dark(rgb(from red b g r),orange)",
  "width:color(display-p3 1 0 0)",
  "margin-inline-start:1px",
  "margin-inline-start:bork",
  "totally-inline-new-key:10px",
  "background:oklab(0.4 .11 .05)",
  "color:color(srgb 1 0 0)",
  "color:color(unknown 1 0 0)",
  "color:oklab(none nope 45)",
  "color:rgb(from red r g b)",
  "color:rgb(from fictitious r g b)",
  "color:oklch(from blue b l t)",
  "color:rgb(from red calc(r + 25) g b)",
  "-ms-ime-align:auto",
  "text-decoration:var(--test)",
  "user-select:none",
];
const rows = declarations.map((d) => [
  "@supports",
  d,
  ".probe{color:red}@supports (" + d + "){.probe{color:blue}}",
]);
for (const d of [
  "color:light-dark(red,blue)",
  "color-scheme:dark;color:light-dark(red,blue)",
  "color-scheme:light;color:light-dark(red,blue)",
  "color-scheme:dark;color:light-dark(red,blue);color:green",
  "color:green;color:light-dark(bad,red)",
  "color:green;color:color-mix(no such thing)",
  "color:green;color:color-mix(in srgb, red,blue)",
  "color:green;color:color(srgb 1 0 0)",
  "color:green;color:rgb(from red r g b)",
  "color:green;color:oklch(62% .10 220)",
  "-webkit-user-select:none;user-select:none",
  "-webkit-appearance:none;appearance:none",
  "-webkit-clip-path:inset(2px);clip-path:inset(2px)",
  "user-select:none",
  "-webkit-transform:translateX(2px);transform:translateX(3px);transform:translateX(2px)",
])
  rows.push(["plain", d, ".probe{" + d + "}"]);
const outputs = [];
for (const q of qs)
  for (const [kind, d, css] of rows) {
    const res = JSON.parse(
      api.buildTargetWithPassesJson(
        path,
        JSON.stringify([{ stylePath: path, styleSource: css }]),
        q,
        '{"enableSupportsStaticEval":true}',
        [],
        "",
        "",
      ),
    );
    outputs.push({
      q,
      kind,
      d,
      css,
      out: res.execution.outputCss,
      ids: res.effectivePassIds,
      p: res.targetQuery.profileId,
      snapshot: res.targetQuery.targetDataSnapshotId,
      decisions: res.execution.decisions.map((x) => [
        x.kind,
        x.outcome?.passId,
        x.outcome?.mutationCount,
      ]),
    });
  }
const observed = browser((rows) => {
  const e = globalThis.document.createElement("div"),
    s = globalThis.document.createElement("style");
  e.className = "probe";
  globalThis.document.body.append(e);
  globalThis.document.head.append(s);
  const ctx = globalThis.document
    .createElement("canvas")
    .getContext("2d", { willReadFrequently: true });
  function read(x, scheme) {
    globalThis.document.documentElement.style.colorScheme = scheme;
    s.textContent = x;
    const c = globalThis.getComputedStyle(e);
    ctx.clearRect(0, 0, 1, 1);
    ctx.fillStyle = c.color;
    ctx.fillRect(0, 0, 1, 1);
    return [
      Array.from(ctx.getImageData(0, 0, 1, 1).data).join(","),
      c.transform,
      c.clipPath,
      c.userSelect,
      c.appearance,
    ].join("|");
  }
  return rows.map(({ d, css, out }) => [
    globalThis.CSS.supports("(" + d + ")"),
    ...["normal", "light", "dark"].map((scheme) => [read(css, scheme), read(out, scheme)]),
  ]);
}, outputs);
const checks = outputs.map((r, i) => ({
  ...r,
  observed: observed[i],
  diff: observed[i].slice(1).map(([a, b]) => a !== b),
}));
write("observations", checks);
for (const r of checks) {
  // A legacy-only fallback cannot implement inherited dark schemes. It is
  // intentionally light on a platform with no color-scheme support.
  const legacy =
    r.kind === "plain" &&
    (r.q === "ie 11" || r.q === "legacy") &&
    r.d === "color:light-dark(red,blue)";
  assert.deepEqual(r.diff, [false, false, legacy], JSON.stringify(r));
}
