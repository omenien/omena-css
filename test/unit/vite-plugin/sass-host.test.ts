import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import type * as Vite from "vite";
import { expect, it } from "vitest";

// Keep the workspace's Sass peer exceptions bounded by a real compiler test.
// Test the upstream CSS pipeline before adding Omena's own module logic.
it.each([".", "examples"])(
  "resolves Sass partials in the development and production host at %s",
  async (project) => {
    const host = path.resolve(project);
    const requireFromHost = createRequire(path.join(host, "package.json"));
    const { build, preprocessCSS, resolveConfig } = requireFromHost("vite") as typeof Vite;
    const root = mkdtempSync(path.join(host, ".omena-sass-host-"));
    try {
      const source = '@use "./tokens" as t; .primary { color: t.$color; }';
      const file = path.join(root, "button.scss");
      const entry = path.join(root, "entry.js");
      writeFileSync(path.join(root, "_tokens.scss"), "$color: red;");
      writeFileSync(file, source);
      writeFileSync(entry, 'import "./button.scss";');
      const config = {
        root,
        configFile: false,
        envFile: false,
        logLevel: "silent",
        build: { write: false, cssMinify: false, rolldownOptions: { input: entry } },
      } as const;
      const dev = await resolveConfig(config, "serve");
      const result = await preprocessCSS(source, file, dev);
      expect(result.code).toMatch(/color:\s*red/u);
      expect([...(result.deps ?? [])].map((dependency) => path.basename(dependency))).toContain(
        "_tokens.scss",
      );
      const output = await build(config);
      const css = [output].flat().flatMap((chunk) => {
        if (!("output" in chunk)) throw new Error("Expected an in-memory build");
        return chunk.output.flatMap((asset) =>
          asset.type === "asset" && asset.fileName.endsWith(".css") ? [String(asset.source)] : [],
        );
      });
      expect(css.join("\n")).toMatch(/color:\s*red/u);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  },
  15000,
);
