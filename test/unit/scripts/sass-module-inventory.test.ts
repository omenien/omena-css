import { readFileSync } from "node:fs";
import * as sass from "sass";
import { it, expect } from "vitest";

// Compare against the installed compiler, independently of the Rust tables.
// Use Sass's own map keys and list enumeration, not its debug map formatting.
it("keeps the Sass module surface pinned to the compiler used by the workspace", () => {
  const expected = JSON.parse(
    readFileSync(
      "rust/crates/omena-query/src/style/diagnostics/sass_builtins.fixture.json",
      "utf8",
    ),
  );
  const { devDependencies } = JSON.parse(readFileSync("package.json", "utf8"));
  expect(sass.info.split("\t")[1]).toBe(devDependencies.sass);
  const actual: Record<string, Record<string, string[]>> = {};
  for (const mod of ["color", "list", "map", "math", "meta", "selector", "string"]) {
    const groups: Record<string, string[]> = {};
    actual[mod] = groups;
    for (const kind of ["functions", "variables", "mixins"]) {
      const names: string[] = [];
      sass.compileString(
        `@use "sass:meta" as oracle; @use "sass:map" as keys; @use "sass:${mod}" as subject;
      @each $name in keys.keys(oracle.module-${kind}("subject")) { @debug $name; }`,
        {
          logger: {
            debug(name) {
              names.push(name);
            },
            warn: sass.Logger.silent.warn,
          },
        },
      );
      groups[kind] = names.sort();
    }
  }
  expect(actual).toEqual(expected);
});
