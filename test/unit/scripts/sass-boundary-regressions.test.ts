import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { it, expect } from "vitest";
import {
  assertLanguageInventory,
  replayLanguageBoundary,
} from "../../../scripts/lib/sass-boundary-regressions";

const { fixtures } = JSON.parse(
  readFileSync("rust/crates/omena-diff-test/regressions/manifest.json", "utf8"),
);

it("requires every family and its compiler and independent reference even on closed issues", () => {
  assertLanguageInventory(fixtures);
  for (const row of fixtures) {
    if (!row.language) continue;
    expect(() => assertLanguageInventory(fixtures.filter((x: unknown) => x !== row))).toThrow(
      /missing language families/,
    );
    for (const key of ["compiler", "reference"]) {
      const changed = fixtures.map((x: unknown) =>
        x === row ? { ...row, language: { ...row.language, [key]: undefined } } : x,
      );
      expect(() => assertLanguageInventory(changed)).toThrow();
    }
  }
});

it("requires executable controls and propagates a product failure after a real Sass rejection", () => {
  const workspace = mkdtempSync(path.join(tmpdir(), "omena-sass-oracle-"));
  try {
    const source = ".a { order: 1 }";
    const entry = "app.scss";
    writeFileSync(path.join(workspace, entry), source);
    let calls = 0;
    const input = {
      workspace,
      spec: {
        entry,
        compiler: "dart-sass@2.3.0",
        family: "scope",
        reference: "Sass variable scope",
      },
      files: [{ path: entry, source }],
      expectations: [
        { key: "baseline", value: JSON.stringify({ css: "order: 1", diagnostics: [] }) },
        { key: "edit", value: JSON.stringify({ path: entry, from: "1", to: "$missing" }) },
        {
          key: "edited",
          value: JSON.stringify({
            rejection: { message: "Undefined variable.", text: "$missing" },
            diagnostics: [["missingSassSymbol", "$missing", 0, 12]],
          }),
        },
      ],
      diagnostics: () => {
        if (++calls === 2) throw new Error("CLI failed");
        return [];
      },
    };
    expect(() => replayLanguageBoundary({ ...input, expectations: [] })).toThrow();
    expect(() => replayLanguageBoundary(input)).toThrow("CLI failed");
    expect(calls).toBe(2);
    expect(readFileSync(path.join(workspace, entry), "utf8")).toBe(source);
  } finally {
    rmSync(workspace, { recursive: true, force: true });
  }
});
