import assert from "node:assert/strict";
import { createRequire } from "node:module";
import path from "node:path";

// Run with the plugin and peers of the actual consumer, including npm packs.
export async function checkPostcssStages(root, pluginPath) {
  const requirePlugin = createRequire(pluginPath);
  const { omenaPostcss } = requirePlugin(pluginPath);
  const { SourceMapConsumer } = requirePlugin("source-map-js");
  const postcss = requirePlugin("postcss");
  const original = path.join(root, "Original.module.css");
  const stage = path.join(root, "Stage.module.css");
  const output = path.join(root, "End.module.css");
  const line = ".📘 { color: red; color: green; }";
  const map = { inline: false, annotation: false };
  const shifted = await postcss([
    {
      postcssPlugin: "move-rule",
      Once(ast) {
        ast.walkComments((c) => {
          c.remove();
        });
        ast.walkRules((r) => {
          r.raws.before = "";
        });
      },
    },
  ]).process("/* removed */\n\n" + line, { from: original, to: stage, map });
  assert.equal(shifted.css, line);
  const plugin = omenaPostcss({
    passes: ["comment-strip", "whitespace-strip"],
    configFile: false,
    cwd: root,
  });
  for (const [selector, withOrigin] of [
    [".current", true],
    [".x", true],
    [".current", false],
    [".current", true],
  ]) {
    const result = await postcss([
      {
        postcssPlugin: "mutate-live-tree",
        Once(ast) {
          ast.walkRules((rule) => {
            rule.selector = selector;
          });
          ast.walkDecls((decl) => {
            if (decl.value === "red") decl.value = "blue";
          });
        },
      },
      plugin,
    ]).process(shifted.css, {
      from: stage,
      to: output,
      map: { ...map, prev: withOrigin ? shifted.map.toJSON() : false },
    });
    const message = result.messages.find((m) => m.type === "omena-css");
    assert.ok(message?.liveAstStageConsumed && message.upstreamMapApplied);
    assert.equal(result.css, selector + "{color:blue;color:green}");
    const sites = (css) => [0, css.indexOf("color"), css.lastIndexOf("color")];
    for (const raw of [message.sourceMap, result.map.toJSON()]) {
      const consumer = new SourceMapConsumer(raw);
      const actual = sites(result.css).map((column) => {
        const pos = consumer.originalPositionFor({ line: 1, column });
        return [path.basename(pos.source), pos.line, pos.column];
      });
      assert.deepEqual(
        actual,
        sites(line).map((column) => [
          path.basename(withOrigin ? original : stage),
          withOrigin ? 3 : 1,
          column,
        ]),
      );
    }
  }
  console.log(
    "PostCSS live AST, both declaration origins and prior-map removal/restoration passed",
  );
}
