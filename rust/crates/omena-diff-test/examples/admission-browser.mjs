// Apply raw and emitted CSS to identical isolated subjects. A concrete
// witness refutes a negative. Lack of a witness never proves disjointness.
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { spawnSync } from "node:child_process";
import { browser } from "./browser-observations.mjs";
const [dir, ...bins] = process.argv.slice(2);
const rows = JSON.parse(readFileSync(new URL("./admission-cases.json", import.meta.url), "utf8"));
const outputs = bins.map((bin) => {
  const p = spawnSync(bin, [], {
    input: rows.map((r) => JSON.stringify(r) + "\n").join(""),
    encoding: "utf8",
    maxBuffer: 32 << 20,
    timeout: 180000,
  });
  assert.equal(p.status, 0, String(p.error ?? p.stderr));
  return p.stdout
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line));
});
const values = browser(
  ({ rows, outputs }) => {
    const style = globalThis.document.createElement("style");
    globalThis.document.head.append(style);
    const root = globalThis.document.createElement("section");
    root.className = "app card";
    globalThis.document.body.append(root);
    for (const tag of ["div", "span", "a", "button"])
      for (const key of ["x", "]div[y", "]#fake[y", "n"]) {
        const el = globalThis.document.createElement(tag);
        el.className = "btn primary hero";
        el.dataset.x = key;
        if (key === "]#fake[y" && tag === "span") el.id = "real";
        root.append(el);
      }
    const box = globalThis.document.createElement("article");
    box.className = "btn";
    box.innerHTML = '<em class="hero"></em>';
    globalThis.document.body.append(box);
    const subjects = [root, ...root.children, box, box.firstElementChild];
    const computed = (css) => {
      style.textContent = css;
      return subjects.map((el) => {
        const s = globalThis.getComputedStyle(el);
        const pseudo = globalThis.getComputedStyle(el, "::before");
        return [
          s.color,
          s.borderImageSource,
          s.borderImageSlice,
          s.fontKerning,
          s.animationTimeline,
          s.borderTopColor,
          s.marginLeft,
          s.display,
          pseudo.color,
          pseudo.content,
        ].join("/");
      });
    };
    return rows.map((r, i) => {
      if (r.pair) {
        try {
          return { matches: subjects.filter((el) => r.pair.every((q) => el.matches(q))).length };
        } catch {
          return { matches: null };
        }
      }
      const initial = computed(r.source);
      return outputs.map((v) => {
        const result = computed(v[i].output);
        const diff = result.findIndex((s, j) => s !== initial[j]);
        return diff < 0 ? null : { index: diff, before: initial[diff], after: result[diff] };
      });
    });
  },
  { rows, outputs },
);
for (const [j, res] of outputs.entries()) {
  const bin = basename(bins[j]);
  const details = res.map((r, i) => {
    assert.equal(r.id, rows[i].id);
    if (rows[i].pair)
      return {
        id: r.id,
        pair: rows[i].pair,
        verdict: r.verdict,
        ...values[i],
        wrong: r.verdict === "No" && values[i].matches > 0,
      };
    return {
      id: r.id,
      source: rows[i].source,
      output: r.output,
      edited: r.output !== rows[i].source,
      delta: values[i][j],
      wrong: !!values[i][j] || (["forged", "open"].includes(r.id) && r.output !== rows[i].source),
    };
  });
  writeFileSync(
    join(dir, bin + "-browser.jsonl"),
    details.map((d) => JSON.stringify(d) + "\n").join(""),
  );
  const errors = details.filter((d) => d.wrong).map((d) => d.id);
  const pairs = details.filter((d) => d.pair);
  const edits = details.filter((d) => d.edited);
  console.log({
    bin,
    styles: details.length - pairs.length,
    edits: edits.length,
    pairs: pairs.length,
    positive: pairs.filter((p) => p.matches > 0).length,
    no: pairs.filter((p) => p.verdict === "No").length,
    noBrowserSyntax: pairs.filter((p) => p.matches === null).length,
    errors,
  });
  if (j === bins.length - 1) {
    assert.deepEqual(errors, []);
    assert.ok(pairs.filter((p) => p.verdict === "No").length >= 7);
    for (const row of pairs.filter((p) => p.id.endsWith("-0")))
      assert.equal(row.verdict, pairs.find((d) => d.id === row.id.slice(0, -1) + "1").verdict);
    for (const name of ["scope-root", "tagsl", "nativepositive"])
      assert.ok(
        edits.some((d) => d.id === name),
        name,
      );
  }
}
