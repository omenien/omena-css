import { scopedOutputWriter } from "../packages/check-orchestrator/src/evidence/writer-runner.ts";
import { spawn, spawnSync } from "node:child_process";
import assert from "node:assert/strict";
import fs from "node:fs";
import { pathToFileURL } from "node:url";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const require = createRequire(import.meta.url);
const examplesRequire = createRequire(path.join(process.cwd(), "examples/package.json"));
const { createServer } = await import(examplesRequire.resolve("vite"));
const { omenaCss, VIRTUAL_MODULE_ID } = require("../packages/vite-plugin/index.cjs");
const ROOT_TOKEN_SHAPE = /^_[A-Za-z0-9_-]{6}_root$/u;
const BUTTON_TOKEN_SHAPE = /(?:^|\s)_[A-Za-z0-9_-]{6}_button(?:\s|$)/u;

async function main() {
  await runHookConvergenceGate();
  await runBrowserDevHmrGate();
  await runComposedHmrGate();
  await runAtomicRepairGate();
  await runOpaqueResolutionGate();
  await runResourceHmrGate();
  await runExamplesTransitiveClosureGate();
}

// Real native workspace, controlled resolver. The browser rows below also
// exercise the same redirect through Vite itself in serve and preview.
async function checkHostResolution(root, engine, createPlugin) {
  const stage = scopedOutputWriter(root);
  const file = (name) => path.join(root, name + ".module.css");
  const [entry, base, app] = ["one", "two", "three"].map(file);
  stage(entry, '.button{composes:base from "./two.module.css"}');
  stage(base, ".base{color:blue}");
  stage(app, ".base{color:red}");
  let builds = 0;
  let workspace;
  class Probe extends engine.Workspace {
    constructor(...args) {
      super(...args);
      workspace = this;
    }
    queryJson(json) {
      if (JSON.parse(json).queryKind === "cssModuleBuild") builds++;
      return super.queryJson(json);
    }
  }
  const run = async (choices, sources, opaque = false, styleInput) => {
    const plugin = createPlugin({
      cwd: root,
      configFile: false,
      engine: { ...engine, Workspace: Probe },
      sources,
      styleInput,
    });
    plugin.configResolved({
      root,
      command: "serve",
      plugins: opaque
        ? [
            {
              enforce: "pre",
              transform: {
                filter: { id: /three\.module\.css$/u },
                handler() {
                  throw new Error("unexpected replay");
                },
              },
            },
          ]
        : [],
    });
    const owner = await plugin.resolveId(entry);
    const rows = [];
    try {
      for (const choice of choices) {
        const resolve = async () => ({ id: choice });
        const js = await plugin.load.call({ resolve }, owner);
        const asset = (js.code ?? js).match(/virtual:omena-css\/asset\/[\w-]+/u)?.[0];
        const css = (await plugin.load.call({}, (await plugin.resolveId(asset, owner)).id)).code;
        rows.push([
          css.match(/color:\s*(\w+)/u)?.[1],
          builds,
          JSON.parse(workspace.snapshotJson()).snapshotId.value,
        ]);
      }
    } finally {
      await plugin.closeBundle();
    }
    return rows;
  };
  const rows = await run([base, base, app, app, base], [base, app]);
  const initial = rows[0][2];
  assert.deepEqual(rows, [
    ["blue", 1, initial],
    ["blue", 1, initial],
    ["red", 2, initial + 1],
    ["red", 2, initial + 1],
    ["blue", 3, initial + 2],
  ]);
  for (const sources of [[base, app], []]) assert.equal((await run([app], sources))[0][0], "red");
  await assert.rejects(run([app], [], true), /Cannot observe the transformed dependency/u);
  const inputs = [];
  const lazy = await run([app], [base, app, file("missing")], false, ({ id, code }) => {
    assert.notEqual(id, base, "running an unselected candidate can change the product");
    inputs.push(id);
    return { code, dependencies: [] };
  });
  assert.equal(lazy[0][0], "red");
  assert.deepEqual(inputs, [entry, app]);
}

// Native module evaluation and the Vite hooks, with controlled promise
// boundaries. A fresh workspace is the oracle for every repaired pair.
async function checkMapperRevisions(root, engine, createPlugin) {
  const stage = scopedOutputWriter(root);
  const a = path.join(root, "typed.module.css");
  const b = path.join(root, "palette-types.module.css");
  const entry = '.button{composes:action from "./palette-types.module.css"}';
  const initial = ".old{color:red}";
  stage(a, entry);
  stage(b, initial);
  let calls = 0;
  const plugin = (strict) => {
    const p = createPlugin({
      cwd: root,
      engine,
      configFile: false,
      requireMapperParity: strict,
      styleInput({ id, code }) {
        calls++;
        return { code: id === b ? code.replace(".old", ".action") : code, dependencies: [] };
      },
    });
    p.configResolved({ root, command: "serve" });
    return p;
  };
  const summary = async (p) =>
    JSON.parse(
      (await p.load(await p.resolveId(VIRTUAL_MODULE_ID))).slice("export default ".length, -2),
    );
  const loose = plugin(false);
  await loose.load(await loose.resolveId(a));
  const first = (await summary(loose))[0].decision.mapperSurface;
  assert.equal(first.status, "sameSource");
  assert.equal(first.graphCompatible, false);
  assert.equal(first.dependencies[0].status, "differentBindings");
  assert.equal(calls, 2);
  loose.closeBundle();
  const p = plugin(true);
  try {
    await assert.rejects(
      async () => p.load(await p.resolveId(a)),
      /mapper parity.*palette-types.*differentBindings/su,
    );
    assert.equal(calls, 4);
    assert.deepEqual(await summary(p), []);
    await assert.rejects(() => p.transform(".other{}", b), /mapper parity.*differentBindings/su);
    assert.deepEqual(await summary(p), []);
    stage(b, ".action{color:red}");
    await p.load(await p.resolveId(a));
    assert.equal((await summary(p))[0].decision.mapperSurface.graphCompatible, true);
    const live = ".ready{color:blue}";
    const graph = { getModuleById: () => null, invalidateModule() {} };
    await p.handleHotUpdate({
      file: a,
      read: async () => live,
      modules: [],
      server: { moduleGraph: graph },
    });
    const current = (await summary(p))[0].decision.mapperSurface;
    assert.equal(current.source, "overlay");
    assert.equal(current.status, "sameSource");
    assert.equal(current.sourceDigest, null);
    assert.equal(current.graphCompatible, true);
  } finally {
    p.closeBundle();
  }
}

async function checkOpaqueReads(root, engine, createPlugin) {
  const stage = scopedOutputWriter(root);
  const [a, b, d, e] = ["opaque-a", "opaque-b", "opaque-d", "opaque-e"].map((key) =>
    path.join(root, key + ".module.css"),
  );
  const rows = [];
  for (const kind of [
    "alias",
    "race",
    "relative",
    "no-meta",
    "failure",
    "declared",
    "precise",
    "initial",
  ]) {
    const token = "@value tone: ",
      red = token + "red;",
      blue = token + "blue;",
      entry = ".a{color:green}";
    const provider = ["failure", "declared"].includes(kind);
    const gated = ["initial", "race"].includes(kind);
    const body = provider
      ? ".a{color:var(--provided)}"
      : '@value tone from "' +
        (kind === "relative" ? "./opaque-b.module.css" : "select") +
        '"; .a{color:tone}';
    stage(a, kind === "race" || provider ? entry : body);
    stage(b, red);
    stage(d, provider ? "bad" : red);
    stage(e, "");
    let selected = b,
      count = 0,
      hold = gated;
    const captured = Promise.withResolvers(),
      resume = Promise.withResolvers();
    const context = {
      resolve: async () => {
        count++;
        const id = selected;
        if (hold) {
          hold = false;
          captured.resolve();
          await resume.promise;
        }
        const complete = kind === "precise";
        return {
          id,
          ...(kind === "no-meta"
            ? {}
            : {
                meta: {
                  omena: {
                    resolutionReads: {
                      dependencies: complete ? [d] : [],
                      missingCandidates: [],
                      complete,
                    },
                  },
                },
              }),
        };
      },
    };
    const deps = [];
    const options = {
      cwd: root,
      engine,
      configFile: false,
      ...(provider
        ? {
            styleInput({ code, addWatchFile }) {
              if (!code.includes("var(--provided)")) return { code, dependencies: [] };
              if (kind === "declared") addWatchFile(d);
              const color = fs.readFileSync(d, "utf8");
              if (color === "bad") throw Error("provider rejected its new input");
              return {
                code: code.replace("var(--provided)", color),
                dependencies: kind === "declared" ? [] : [d],
              };
            },
          }
        : {}),
    };
    const graph = new Map(),
      invalid = [];
    const server = {
      moduleGraph: {
        getModuleById: (id) => graph.get(id),
        invalidateModule: (m) => invalid.push(m.id),
      },
    };
    async function start() {
      const p = createPlugin(options);
      p.configResolved({ root, command: "serve" });
      const owner = await p.resolveId(a);
      const load = async () => {
        const js = await p.load.call(
          { ...context, addWatchFile: (file) => deps.push(file) },
          owner,
        );
        const spec = js.code.match(/virtual:omena-css\/asset\/[\w-]+/u)[0];
        const asset = (await p.resolveId(spec, owner)).id;
        graph.set(asset, { id: asset });
        const sid = await p.resolveId(VIRTUAL_MODULE_ID);
        return async () => {
          const row = JSON.parse((await p.load(sid)).slice("export default ".length, -2)).find(
            (r) => r.filePath === a,
          );
          const { current, publishedRevision, readScope } = row.decision;
          const { code } = await p.load(asset);
          return { css: code, current, publishedRevision, readScope };
        };
      };
      const hot = (file, read) =>
        p.handleHotUpdate.call(
          { ...context, addWatchFile: (file) => deps.push(file) },
          { file, server, modules: [], read },
        );
      return { p, load, hot };
    }
    const { p, load, hot } = await start();
    try {
      let read, before, pending, error, unrelated;
      if (kind === "initial") {
        pending = load();
      } else {
        read = await load();
        before = await read();
        if (kind === "race" || provider) {
          stage(a, body);
          if (provider) {
            try {
              await hot(a);
            } catch (e) {
              error = e.message;
            }
            before = await read();
          } else pending = hot(a);
        }
      }
      if (gated)
        await Promise.race([
          captured.promise,
          pending.then(() => {
            throw Error("no suspended resolve");
          }),
        ]);
      if (kind === "precise") {
        const n = count;
        await hot(e, () => {
          throw Error("unrelated event read");
        });
        unrelated = count - n;
      }
      stage(d, provider ? "blue" : blue);
      selected = d;
      await hot(d);
      resume.resolve();
      if (kind === "initial") read = await pending;
      else await pending;
      const after = await read();
      const cold = await start();
      let fresh;
      try {
        fresh = await (await cold.load())();
      } finally {
        await cold.p.closeBundle();
      }
      const ok =
        after.css === fresh.css &&
        /blue|#00f/u.test(after.css) &&
        after.current &&
        (!provider || (before.current === false && error === "provider rejected its new input")) &&
        (kind !== "declared" || deps.includes(d)) &&
        (kind !== "precise" || unrelated === 0);
      rows.push({ kind, before, error, after, fresh, unrelated, invalidated: invalid.length, ok });
    } finally {
      resume.resolve();
      await p.closeBundle();
    }
  }
  assert.deepEqual(
    rows.filter((row) => !row.ok),
    [],
  );
}

async function checkPendingReads(root, engine, createPlugin) {
  const stage = scopedOutputWriter(root);
  for (const kind of ["new", "overlay", "retry", "late-provider"]) {
    const [a, b, d] = ["read-a", "read-b", "read-d"].map((n) => path.join(root, n + ".module.css"));
    const program = (n, key = "tone") =>
      "@value " + key + ' from "./read-d.module.css"; .' + n + "{color:" + key + "}";
    const initial = ".a{color:green}";
    stage(a, initial);
    stage(b, program("b"));
    stage(d, "@value tone: red;");
    let hold = false,
      fail = false;
    const waiting = Promise.withResolvers(),
      resume = Promise.withResolvers();
    const options = {
      cwd: root,
      engine,
      configFile: false,
      async styleInput({ id, code }) {
        if (fail && id === a) throw new Error("second failure");
        if (hold && id === (kind === "late-provider" ? a : d)) {
          hold = false;
          const old = fs.readFileSync(d, "utf8");
          waiting.resolve();
          await resume.promise;
          // The provider only reveals the file it read on return.
          if (kind === "late-provider")
            return {
              code: program("a").replace('@value tone from "./read-d.module.css";', old),
              dependencies: [d],
            };
        }
        return { code, dependencies: [] };
      },
    };
    const graph = new Map(),
      invalidated = [];
    const server = {
      moduleGraph: {
        getModuleById: (id) => graph.get(id),
        invalidateModule: (mod) => invalidated.push(mod.id),
      },
    };
    async function load() {
      const p = createPlugin(options);
      p.configResolved({ root, command: "serve" });
      const assets = [];
      for (const file of [a, b]) {
        const id = await p.resolveId(file);
        const js = await p.load(id);
        const spec = (js.code ?? js).match(/virtual:omena-css\/asset\/[\w-]+/u)[0];
        const asset = (await p.resolveId(spec, id)).id;
        assets.push(asset);
        for (const m of [asset, id]) graph.set(m, { id: m });
      }
      const summary = await p.resolveId(VIRTUAL_MODULE_ID);
      const read = async () => {
        const table = JSON.parse((await p.load(summary)).slice("export default ".length, -2));
        return Promise.all(
          assets.map(async (id, i) => {
            const css = await p.load(id);
            const { current, publishedRevision } = table.find(
              (row) => row.filePath === [a, b][i],
            ).decision;
            return { css: css.code, current, publishedRevision };
          }),
        );
      };
      return { p, read, assets };
    }
    const { p, read, assets } = await load();
    const hot = async (file, code) =>
      p.handleHotUpdate({
        file,
        modules: [],
        server,
        read: code == null ? undefined : async () => code,
      });
    try {
      const before = await read(),
        errors = [];
      const changed = program("a", kind === "retry" ? "newKey" : "tone");
      if (kind !== "overlay") stage(a, changed);
      let pending;
      if (kind === "retry") {
        for (fail of [false, true]) {
          try {
            await hot(a);
          } catch (e) {
            errors.push(e.message.slice(0, 97));
          }
        }
        fail = false;
      } else {
        hold = true;
        pending = hot(a, kind === "overlay" ? changed : undefined);
        await Promise.race([
          waiting.promise,
          pending.then(() => {
            throw new Error("no held read");
          }),
        ]);
      }
      const staged = await read();
      assert.deepEqual(
        staged.map((row) => row.css),
        before.map((row) => row.css),
      );
      if (kind === "retry") {
        assert.equal(errors.length, 2);
        assert.equal(staged[0].current, false);
      }
      const latest = "@value tone: blue;" + (kind === "retry" ? "@value newKey: blue;" : "");
      stage(d, latest);
      const edits = await hot(d);
      resume.resolve();
      const late = await pending;
      const repaired = await read();
      const touched = assets.map(
        (id) => edits?.some((m) => m.id === id) && invalidated.includes(id),
      );
      stage(a, changed);
      const fresh = await load();
      try {
        const cold = await fresh.read();
        assert.deepEqual(
          repaired.map((row) => row.css),
          cold.map((row) => row.css),
          kind,
        );
        assert.ok(repaired.every((row) => row.current));
        if (kind !== "late-provider")
          assert.equal(repaired[0].publishedRevision, repaired[1].publishedRevision);
        else assert.ok(repaired[0].publishedRevision > repaired[1].publishedRevision);
        if (kind !== "late-provider") assert.deepEqual(touched, [true, true]);
        if (kind === "new" || kind === "overlay") assert.deepEqual(late, []);
        stage(a, initial);
        await hot(a);
        const independent = await read();
        stage(d, "@value tone: purple;");
        await hot(d);
        const cleaned = (await read())[0].publishedRevision === independent[0].publishedRevision;
        assert.ok(cleaned, kind);
      } finally {
        await fresh.p.closeBundle();
      }
    } finally {
      resume.resolve();
      await p.closeBundle();
    }
  }
}

function checkEngineUsage(engine) {
  const A = "/workspace/A/Button.module.css",
    B = "/workspace/B/Button.module.css";
  const cssA = ".button{color:red}.hero{color:blue}.unused{color:black}",
    cssB = ".icon{color:green}.extra{color:gray}";
  const range = { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } };
  const style = (filePath, source, keys) => ({
    filePath,
    source,
    document: {
      selectors: keys.map((name) => ({
        name,
        viewKind: "canonical",
        canonicalName: name,
        nestedSafety: "safe",
        range,
      })),
    },
  });
  function sample() {
    const input = {
      version: "2",
      workspace: { root: "/workspace", classnameTransform: "asIs", settingsKey: "current" },
      styles: [style(A, cssA, ["button", "hero", "unused"]), style(B, cssB, ["icon", "extra"])],
      sources: [],
      typeFacts: [],
    };
    for (const [i, [id, scssModulePath, className]] of [
      ["expr-1", A, "hero"],
      ["expr-2", A, "button"],
      ["expr-1", B, "icon"],
    ].entries()) {
      const filePath = "/workspace/r" + i + ".tsx";
      input.sources.push({
        filePath,
        document: {
          classExpressions: [
            { id, kind: "styleAccess", scssModulePath, className, accessPath: [className], range },
          ],
        },
      });
      input.typeFacts.push({
        filePath,
        expressionId: id,
        facts: { kind: "exact", values: [className] },
      });
    }
    return input;
  }
  function unique(x) {
    x.typeFacts[2].expressionId = x.sources[2].document.classExpressions[0].id = "expr-3";
  }
  for (const [key, edit, admitted] of [
    ["scoped", () => {}, true],
    ["reverse", (x) => x.sources.reverse(), true],
    ["rename", unique, true],
    ["missing", (x) => x.styles[0].document.selectors.splice(1, 1)],
    [
      "orphan",
      (x) => {
        x.typeFacts[0].expressionId = "orphan";
        x.typeFacts[0].facts.values = ["button"];
      },
    ],
    [
      "contradiction",
      (x) => {
        x.typeFacts[0].facts.values = ["button"];
      },
    ],
    ["foreign", () => {}],
  ]) {
    const input = sample();
    edit(input);
    const target = key === "foreign" ? "/other" + A : A;
    const { execution } = JSON.parse(
      engine.buildStyleSourceWithEngineInputContextJson(
        cssA,
        target,
        ["tree-shake-class"],
        JSON.stringify(input),
        true,
      ),
    );
    assert.equal(execution.outputCss, admitted ? ".button{color:red}.hero{color:blue}" : cssA, key);
  }
}

async function checkCompositionUsage(root, engine, createPlugin) {
  const stage = scopedOutputWriter(root);
  const pathOf = (name) => path.join(root, name + ".module.css");
  const A = pathOf("Button"),
    B = pathOf("Panel"),
    C = pathOf("Bridge");
  const range = { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } };
  const style = (filePath, source, keys) => ({
    filePath,
    source,
    document: {
      selectors: keys.map((name) => ({
        name,
        viewKind: "canonical",
        canonicalName: name,
        nestedSafety: "safe",
        range,
      })),
    },
  });
  const button = ".button{color:red}",
    hero = ".hero{color:blue}",
    unused = ".unused{color:black}";
  for (const [selector, transitive] of [
    [".icon", false],
    [".icon", true],
    [":is(.icon)", false],
    [":where(.extra,.icon)", true],
  ]) {
    const from = transitive
      ? 'bridge from "./Bridge.module.css"'
      : 'hero from "./Button.module.css"';
    const styles = [
      style(A, button + hero + unused, ["button", "hero", "unused"]),
      style(B, selector + "{composes:" + from + ";color:green}.extra{color:purple}", [
        "icon",
        "extra",
      ]),
    ];
    if (transitive)
      styles.push(
        style(C, '.bridge{composes:hero from "./Button.module.css";color:pink}', ["bridge"]),
      );
    const input = {
      version: "2",
      workspace: { root, classnameTransform: "asIs", settingsKey: "current" },
      styles,
      sources: [],
      typeFacts: [],
    };
    const consumers = [];
    for (const [scssModulePath, className] of [
      [A, "button"],
      [B, "icon"],
    ]) {
      const filePath = path.join(root, className + ".tsx"),
        id = "expr-1";
      input.sources.push({
        filePath,
        document: {
          classExpressions: [
            { id, kind: "styleAccess", scssModulePath, className, accessPath: [className], range },
          ],
        },
      });
      input.typeFacts.push({
        filePath,
        expressionId: id,
        facts: { kind: "exact", values: [className] },
      });
      consumers.push({
        sourcePath: filePath,
        sourceSource: `import s from "./${path.basename(scssModulePath)}"; element.className=s.${className};`,
      });
    }
    const { execution } = JSON.parse(
      engine.buildStyleSourceWithEngineInputContextJson(
        styles[0].source,
        A,
        ["tree-shake-class"],
        JSON.stringify(input),
        true,
      ),
    );
    assert.equal(execution.outputCss, button + hero, selector);
    assert.deepEqual(
      execution.semanticRemovals.map((r) => [r.name, r.certainty]),
      [["unused", "high"]],
    );
    const rows = styles.map(({ filePath: stylePath, source: styleSource }) => ({
      stylePath,
      styleSource,
    }));
    const { diagnostics } = JSON.parse(
      engine.readWorkspaceStyleDiagnosticsJson(
        A,
        JSON.stringify(rows),
        JSON.stringify(consumers),
        "[]",
      ),
    );
    const warnings = diagnostics.filter((d) => d.code === "unusedSelector");
    assert.equal(warnings.length, 1);
    assert.match(warnings[0].message, /\.unused/u);
    for (const { stylePath, styleSource } of rows) stage(stylePath, styleSource);
    const plugin = createPlugin({ cwd: root, configFile: false, engine });
    plugin.configResolved({ root, command: "serve" });
    // Execute the actual JS facade. Resolve its one CSS side effect through
    // the plugin separately because node's data URL loader cannot load CSS.
    const read = async (file) => {
      const owner = await plugin.resolveId(file);
      const { code } = await plugin.load.call({}, owner);
      const [sideEffect, ...js] = code.split("\n");
      const spec = JSON.parse(sideEffect.slice("import ".length, -1));
      const { id } = await plugin.resolveId(spec, owner);
      const css = (await plugin.load.call({}, id)).code;
      const bindings = await import(
        "data:text/javascript;base64," + Buffer.from(js.join("\n")).toString("base64")
      );
      assert.equal(bindings.default, bindings.classExports);
      return { css, bindings };
    };
    try {
      const provider = await read(A),
        consumer = await read(B);
      const tokens = consumer.bindings.icon.split(" ");
      assert.equal(tokens.at(-1), provider.bindings.hero);
      assert.equal(tokens.length, transitive ? 3 : 2);
      assert.ok(provider.css.includes("." + provider.bindings.hero));
      assert.ok(consumer.css.includes("." + tokens[0]));
    } finally {
      await plugin.closeBundle();
    }
  }
}

async function checkDeletionAuthority(root, installed) {
  checkEngineUsage(installed("@omena/napi"));
  const { createOmenaBuildState, runOmenaBuild } = installed("@omena/css-build-adapter");
  const pathName = path.join(root, "bound.module.css");
  const source = ".button{color:red}.other{color:blue}";
  const hint = { reachableClassNames: ["button"] };
  const engine = installed("@omena/napi");
  for (const patch of [
    { context: { ...hint, closedStyleWorld: false } },
    { context: hint },
    { closedStyleWorld: true, context: hint },
    { treeShake: true, context: hint },
    { treeShake: true, passes: undefined },
    { bundle: true, context: hint },
    { legacyEmission: true, context: hint },
  ]) {
    const options = {
      engine,
      cwd: root,
      configFile: false,
      passes: ["tree-shake-class"],
      ...patch,
    };
    const state = createOmenaBuildState(options);
    const result = await runOmenaBuild(pathName, source, options, state);
    assert.match(result.code, /color:\s*blue/u);
    assert.deepEqual(Object.keys(result.classExports), ["button", "other"]);
    assert.equal(result.summary.execution?.semanticRemovals?.length ?? 0, 0);
    {
      assert.deepEqual(result.usage.removedClasses, []);
      assert.equal(
        result.usage.reason,
        patch.context?.closedStyleWorld === false ? "openStyleWorld" : "missingUsageBinding",
      );
    }
    state.dispose?.();
  }
}

// Exercise Vite's actual graph and CSS extraction. No hooks are patched.
// Probe observes only the native boundary and can simulate concurrent edits.
export async function checkEntryUsage(root, build, createPlugin, engine, page) {
  const dir = fs.mkdtempSync(path.join(root, "single-entry-"));
  const stage = scopedOutputWriter(dir);
  const input = path.join(dir, "entry.js");
  const file = path.join(dir, "button.module.css");
  const css = ".button{color:red}.other{color:blue}";
  const program = 'import s from "./button.module.css";element.className=s.button;';
  const cases = [
    { name: "single", removed: "other" },
    { name: "edit", source: program.replace("s.button", "s.other"), removed: "button" },
    { name: "undo", removed: "other", options: { passes: ["tree-shake-class"], treeShake: false } },
    {
      name: "aliased",
      source: 'import {button as b,other} from "./button.module.css";element.className=b;',
      removed: "other",
    },
    {
      name: "namespace",
      source: 'import * as m from "./button.module.css";element.className=m.default.button;',
      removed: "other",
    },
    {
      name: "hintOnly",
      options: { closedStyleWorld: false, context: { reachableClassNames: ["button"] } },
    },
    { name: "open", options: { context: { closedStyleWorld: false } } },
    { name: "html", html: true },
    { name: "multiple", multiple: true },
    { name: "dynamic", source: program + 'import("./extra.js")' },
    { name: "computed", source: program + "element.className=s[unknownKey];" },
    // A finite source query is not a complete consumption proof. Every
    // candidate uses the same surface as the verified single-entry case.
    ...[
      ["capture", "const change=()=>{key='other'};change();"],
      ["iteration", "for(key='other';false;){break;}"],
      ["finally", "try{key='button'}finally{key='other'}"],
      ["branch", "if(element)key='other';"],
    ].map(([name, body]) => ({
      name: "flow-" + name,
      source: program + "let key='button';" + body + "element.className=s[key];",
      openFlow: true,
    })),
    { name: "escape", source: program + "export const table=s;" },
    { name: "aliasEscape", source: program + "const table=s;export const alias=table;" },
    { name: "host", host: true },
    { name: "define", define: { feature: "true" } },
    { name: "staleComparison", stale: true },
    { name: "preExtraction", mutate: true },
    {
      name: "compound",
      css: ".button{color:red}.other:not(.child){color:blue}",
      removed: ["child", "other"],
      keys: ["button", "child", "other"],
    },
    {
      name: "shared",
      css: ".button{color:red}.other .child,.button .child{color:blue}",
      removed: ["other"],
      keys: ["button", "child", "other"],
      mixed: true,
    },
    {
      name: "mixed",
      css: ".button{color:red}.other,.button{color:blue}",
      removed: ["other"],
      mixed: true,
    },
    {
      name: "overlap",
      css: ".button{color:red}.other,.button{color:blue}.other .button{padding:3px}",
      removed: [],
      mixed: true,
    },
    {
      name: "values",
      css: css + ":export{brand:indigo}:root{--extra:gold}@keyframes idle{to{opacity:0}}",
      removed: "other",
      values: true,
    },
    { name: "import", css: '@import "/shared.css";' + css },
    { name: "hiddenConfig", config: ".config/postcss.config.cjs" },
    { name: "unknownConfig", config: "postcss.config.cjs" },
  ];
  try {
    stage(path.join(dir, "index.html"), '<script type="module" src="./entry.js"></script>');
    fs.mkdirSync(path.join(dir, ".config"));
    stage(path.join(dir, "shared.css"), "p{margin:0}");
    stage(path.join(dir, "extra.js"), program.replace("s.button", "s.other"));
    for (const row of cases) {
      let proof;
      let full = 0;
      class Probe extends engine.Workspace {
        queryEntryModule(request) {
          const msg = structuredClone(request);
          if (row.stale) msg.entry.source += " ";
          const raw = super.queryEntryModule(msg);
          proof = raw.payload;
          if (row.mutate) stage(input, program.replace("s.button", "s.other"));
          return raw;
        }
        queryJson(text) {
          if (JSON.parse(text).queryKind === "cssModuleBuild") full++;
          return super.queryJson(text);
        }
      }
      stage(input, row.source ?? program);
      stage(file, row.css ?? css);
      if (row.config) stage(path.join(dir, row.config), "module.exports={plugins:[]}");
      const plugin = createPlugin({
        cwd: dir,
        configFile: false,
        treeShake: true,
        closedStyleWorld: true,
        engine: { ...engine, Workspace: Probe },
        ...row.options,
      });
      const result = await build({
        root: dir,
        envDir: false,
        configFile: false,
        logLevel: "silent",
        plugins: [
          plugin,
          ...(row.host
            ? [
                {
                  name: "other",
                  renderChunk() {
                    return null;
                  },
                },
              ]
            : []),
        ],
        define: row.define,
        build: {
          write: false,
          minify: false,
          rolldownOptions: row.html
            ? {}
            : {
                input: row.multiple ? [input, path.join(dir, "extra.js")] : input,
              },
        },
      });
      const out = result.output
        .filter((o) => o.fileName.endsWith(".css"))
        .map((o) => o.source)
        .join("");
      assert.equal(out.includes("red"), row.removed !== "button", row.name + " " + out);
      assert.equal(
        out.includes("blue"),
        !row.removed || !!row.mixed || row.removed === "button",
        row.name + " " + out,
      );
      if (row.config) {
        assert.equal(proof, undefined);
        fs.unlinkSync(path.join(dir, row.config));
      }
      if (row.name === "import") assert.equal(proof.usage.reason, "unverifiedStyleClosure");
      if (row.values) {
        assert.equal(proof.moduleInterface.valueExports.brand, "indigo");
        assert.match(out, /--extra/);
        assert.match(out, /@keyframes/);
      }
      if (row.mixed) {
        const live = proof.moduleInterface.classExports.button;
        assert.equal(
          out.split(live).length - 1,
          row.name === "overlap" ? 3 : 2,
          row.name + " " + out,
        );
        assert.equal(proof.summary.execution.semanticRemovals.length, 1);
      }
      if (row.openFlow) {
        assert.equal(proof.usage.reason, "unverifiedConsumer", row.name);
        assert.deepEqual(proof.usage.removedClasses, [], row.name);
        assert.equal(proof.summary.execution?.semanticRemovals?.length ?? 0, 0, row.name);
      }
      if (row.stale) assert.equal(proof.usage.binding, undefined);
      if (row.mutate) {
        assert.deepEqual(proof.usage.removedClasses, ["other"]);
        assert.equal(full, 1);
      }
      if (!row.removed) continue;
      assert.equal(proof.usage.reason, "verifiedBindingReads", row.name);
      assert.equal(proof.usage.sourceCount, 1);
      assert.equal(proof.usage.entryPath, input);
      assert.deepEqual(proof.usage.removedClasses, [row.removed].flat());
      assert.deepEqual(
        Object.keys(proof.moduleInterface.classExports),
        row.keys ?? ["button", "other"],
      );
      if (row.name !== "undo") {
        assert.deepEqual(proof.usage.preservedPassIds.toSorted(), [
          "tree-shake-custom-property",
          "tree-shake-keyframes",
          "tree-shake-value",
        ]);
      }
      if (page && ["single", "edit", "undo"].includes(row.name)) {
        const script = result.output.find((o) => o.isEntry).code;
        const html =
          '<div id="element"></div><style>' +
          out +
          '</style><script type="module">' +
          script +
          "</script>";
        const observed = await evaluate(
          page,
          `new Promise(resolve=>{
          const box=document.createElement("iframe");
          box.onload=()=>{const win=box.contentWindow,e=win.document.getElementById("element");
            resolve([e.className,win.getComputedStyle(e).color]);box.remove()};
          box.srcdoc=${JSON.stringify(html)}; document.body.appendChild(box);
        })`,
        );
        const red = row.removed === "other";
        assert.deepEqual(observed, [
          proof.moduleInterface.classExports[red ? "button" : "other"],
          red ? "rgb(255, 0, 0)" : "rgb(0, 0, 255)",
        ]);
      }
    }
    console.log(
      "[omena] Vite entry usage: " +
        cases.length +
        " cases" +
        (page ? ", Chrome red/blue/undo" : ""),
    );
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

async function checkPairedEmission(root, installed) {
  const stage = scopedOutputWriter(root);
  const { createOmenaBuildState, runOmenaBuild } = installed("@omena/css-build-adapter");
  const engine = installed("@omena/napi");
  const style = path.join(root, "overrides.module.css");
  const source = ".a{color:red}.b{color:blue}";
  const rewrite = (first, second) => ({
    classNameRewrites: [
      { originalName: "a", rewrittenName: first },
      { originalName: "b", rewrittenName: second },
    ],
  });
  const run = (legacyEmission, code, extra) => {
    const options = { cwd: root, configFile: false, engine, legacyEmission, ...extra };
    return runOmenaBuild(style, code, options, createOmenaBuildState(options));
  };
  for (const legacy of [false, true]) {
    await assert.rejects(
      run(legacy, source, { context: rewrite("same", "same") }),
      /Distinct exports share/u,
    );
    await assert.rejects(
      run(legacy, source, { context: rewrite("ok", "two tokens") }),
      /Invalid or duplicate/u,
    );
    const clean = await run(legacy, source, { context: rewrite("one", "two") });
    assert.equal(clean.code, ".one{color:red}.two{color:blue}");
    assert.deepEqual(clean.classExports, { a: "one", b: "two" });
    const base = ".a{color:red}",
      escaped = base + String.raw`.\61 {color:blue}`;
    const tokens = (await run(legacy, escaped)).classExports;
    assert.notEqual(tokens.a, tokens["\\61 "]);
    const local = (await run(legacy, base)).classExports.a;
    const collision = {
      context: {
        classNameRewrites: ["a", "\\61 "].map((originalName) => ({
          originalName,
          rewrittenName: "same",
        })),
      },
    };
    for (const bundle of [false, true]) {
      await assert.rejects(
        run(legacy, escaped, { bundle, ...collision }),
        /query\.invalid-module-build/u,
      );
      await assert.rejects(
        run(legacy, base + `:global(.${local}){color:blue}`, { bundle }),
        /query\.invalid-module-build/u,
      );
      await assert.rejects(
        run(legacy, base + `:global(.same){color:blue}`, {
          bundle,
          context: { classNameRewrites: collision.context.classNameRewrites.slice(0, 1) },
        }),
        /query\.invalid-module-build/u,
      );
    }
    const sibling = path.join(root, "plain.css");
    stage(sibling, `.${local}{color:blue}`);
    const options = { bundle: true, sources: [sibling] };
    assert.equal((await run(legacy, base, options)).classExports.a, local);
    await assert.rejects(
      run(legacy, '@import "./plain.css";' + base, options),
      /query\.invalid-module-build/u,
    );
    const clash = await run(
      legacy,
      ".a{color:red}.classExports{color:blue}:export{a:red;brand:blue}",
    );
    assert.deepEqual(clash.runtimeNamedExports, [
      { exportedName: "brand", kind: "value", value: "blue" },
    ]);
    assert.equal(clash.namedExports.filter((b) => b.exportedName === "a").length, 2);
    assert.ok(clash.classExports.classExports);
    const linked = await run(legacy, ".a{composes:b}.b{color:blue}", { bundle: true });
    assert.equal(linked.summary.emissionPath, legacy ? "importInlineLegacy" : "linkedOrder");
    assert.equal(linked.classExports.a.split(" ")[1], linked.classExports.b);
    assert.ok(linked.code.includes("." + linked.classExports.b));
  }
}

export async function runModuleConsumerGate(root) {
  const installed = createRequire(path.join(root, "package.json"));
  const { build, createServer, preview } = await import(
    pathToFileURL(installed.resolve("vite")).href
  );
  const { omenaCss } = installed("@omena/vite-plugin");
  const tsc = path.join(path.dirname(installed.resolve("typescript/package.json")), "bin/tsc");
  const entry = path.join(root, "button.module.css");
  const source = ".primary { color: red; }";
  const write = scopedOutputWriter(root);
  const endpoint = { host: "127.0.0.1", port: 0 };
  let chrome;
  try {
    write(
      "index.html",
      '<!doctype html><button id="target">Test</button><script type="module" src="/main.ts"></script>',
    );
    chrome = await launchChrome(findChromeBinary(), root);
    const mixed = [
      source,
      ".카드 { right: 0; } .café { left: 0; }",
      ".foo-bar { display: flex; }",
      ".css { width: 16px; }",
      ".styles { height: 12px; }",
      ".eventName { left: 0; }",
      ".styleId { top: 0; }",
      ".__proto__ { right: 0; }",
      ".classExports { bottom: 0; }",
      ".shared { opacity: 0.5; }",
      ":export { brand: blue; shared: white; }",
    ].join("\n");
    const primaryConsumer =
      'import styles from "./button.module.css";\nexport const token: string = styles.primary;';
    const mixedConsumer = [
      'import styles, { classExports, valueExports, primary, brand, css, eventName, styleId, 카드, café, styles as namedStyles } from "./button.module.css";',
      'import * as mod from "./button.module.css";',
      "export const token: string = styles.primary;",
      'export const checked: string[] = [primary, brand, css, eventName, styleId, namedStyles, classExports.shared, valueExports.shared, styles["foo-bar"], styles.__proto__, 카드, café];',
    ].join("\n");
    const mapper = "@omena/typescript-content-mapper";
    write(
      "tsconfig.json",
      JSON.stringify({
        compilerOptions: {
          module: "ESNext",
          moduleResolution: "bundler",
          strict: true,
          noEmit: true,
          types: [],
        },
        files: ["main.ts"],
        contentMappers: [{ package: mapper }],
      }),
    );
    const checkTypes = (css, code, errors = [], enabled = true) => {
      write("button.module.css", css);
      write("main.ts", code);
      const run = spawnSync(
        process.execPath,
        [tsc, "--pretty", "false", ...(enabled ? ["--runExternalCode"] : [])],
        { cwd: root, encoding: "utf8", timeout: 20000 },
      );
      if (run.error) throw run.error;
      assert.equal(run.status === 0, !errors.length, run.stdout + run.stderr);
      const codes = Array.from(run.stdout.matchAll(/error TS(\d+):/gu), (m) => Number(m[1]));
      assert.deepEqual(codes, errors, run.stdout + run.stderr);
    };
    const valueModule =
      ':import("./palette.module.css"){ink:primary} @value gap from "./spacing.module.css"; :export{tone:ink} .primary{color:ink;padding-left:gap}';
    const valueConsumer =
      primaryConsumer +
      '\nimport {tone,gap,valueExports} from "./button.module.css"; export const values:string[]=[tone,valueExports.tone,gap,valueExports.gap];';
    checkTypes(valueModule, valueConsumer);
    checkTypes(valueModule, valueConsumer + "\nvalueExports.ink;", [2339]);
    checkTypes(source, primaryConsumer, [18068], false);
    checkTypes(source, primaryConsumer);
    checkTypes(source, primaryConsumer.replace("styles.primary", "styles.primry"), [2551]);
    checkTypes(source.replace("primary", "action"), primaryConsumer, [2339]);
    checkTypes(
      source.replace("primary", "action"),
      primaryConsumer.replace("styles.primary", "styles.action"),
    );
    checkTypes(mixed, mixedConsumer);
    checkTypes(mixed, mixedConsumer + "\nstyles.brand; mod.shared;", [2339, 2339]);
    const configFile = path.join(root, "tsconfig.json");
    const originalConfig = fs.readFileSync(configFile, "utf8");
    const host = JSON.parse(originalConfig);
    const withRequests = [
      primaryConsumer,
      'import sheet from "./button.module.css" with { type: "css" };',
      'import text from "./button.module.css" with { type: "text" };',
      'import bytes from "./button.module.css" with { type: "bytes" };',
      "export const result: [CSSStyleSheet, string, Uint8Array] = [sheet,text,bytes];",
    ].join("\n");
    host.compilerOptions.types = ["css", "text", "bytes"].map((type) => mapper + "/host-" + type);
    write("tsconfig.json", JSON.stringify(host));
    checkTypes(source, withRequests);
    checkTypes(
      source,
      withRequests + "\nsheet.primary; text.primary; bytes.primary; styles.cssRules;",
      [2339, 2339, 2339, 2339],
    );
    // Wildcards can admit nonexistent resources. The workspace diagnostic and
    // build gate must still reject this file, not claim a successful mapping.
    checkTypes(
      source,
      withRequests +
        '\nimport ghost from "./ghost.module.css" with { type: "css" }; export const missing: CSSStyleSheet = ghost;',
    );
    write("tsconfig.json", originalConfig);
    checkTypes(
      source,
      primaryConsumer + '\nimport ghost from "./ghost.module.css" with { type: "css" };void ghost;',
      [2307],
    );
    await checkMapperEditor(root, installed, mapper, tsc, write);
    fs.mkdirSync(path.join(root, "sub"));
    write(
      "sub/icon.svg",
      '<svg xmlns="http://www.w3.org/2000/svg" width="7" height="9"><rect width="7" height="9" fill="blue"/></svg>',
    );
    write(
      "sub/base.module.css",
      '.base {composes: support from "./support.module.css"; background-image:url("./icon.svg")}',
    );
    write("sub/support.module.css", ".support { padding-left: 27px; }");
    write(
      "sub/chosen.module.css",
      '.base {composes: support from "./support.module.css"; background-image:url("./icon.svg"); padding-left:49px}',
    );
    await checkMapperRevisions(root, installed("@omena/napi"), omenaCss);
    await checkHostResolution(root, installed("@omena/napi"), omenaCss);
    await checkPendingReads(root, installed("@omena/napi"), omenaCss);
    await checkOpaqueReads(root, installed("@omena/napi"), omenaCss);
    await checkCompositionUsage(root, installed("@omena/napi"), omenaCss);
    await checkDeletionAuthority(root, installed);
    await withConsumerPage(chrome.debugPort, "entry-usage", async (page) => {
      await checkEntryUsage(root, build, omenaCss, installed("@omena/napi"), page);
    });
    await checkPairedEmission(root, installed);
    write("sub/paint.css", '#target{padding-left:27px;background-image:url("./icon.svg")}');
    write("sub/control.css", "#target{padding-left:6px}");
    // Beta outranks control, which outranks alpha. Both imports of the
    // same input and the layer prelude must survive for the screen result.
    const imported =
      '@layer alpha,control,beta;@import url("./sub/paint.css") layer(alpha) print;@import "./sub/control.css" layer(control);@import "./sub/paint.css" layer(beta) supports(display:grid) print, screen;.primary{color:red}';
    // The empty import fixes alpha's position before beta even when no rule
    // inside the layer matches. A single anonymous wrapper must preserve the
    // specificity contest between the two original sheets.
    write("sub/empty.css", "");
    write("sub/priority.css", "#target{padding-right:21px}");
    write("sub/anonymous.css", '@import "./priority.css";button{padding-right:2px}');
    write("sub/common.module.css", ".base{padding:3px}#target{padding-bottom:29px}");
    write(
      "sub/feature.module.css",
      '.feature{composes:base from "./common.module.css";height:9px}',
    );
    const grouped = [
      '@import "./sub/empty.css" layer(alpha);',
      '@import "./sub/anonymous.css" layer;',
      '@import "./sub/feature.module.css" print;',
      '@import "./sub/feature.module.css" screen;',
      "@layer beta,alpha;",
      "@layer alpha{#target{padding-left:8px}}",
      "@layer beta{#target{padding-left:17px}}",
      source,
    ].join("");
    const composed = '.primary { composes: base from "./sub/base.module.css"; color:red; }';
    // A rejected query must match the installed host in *both* modes.
    write("button.module.css", source);
    write("main.ts", 'import url from "./button.module.css?url"; console.log(url);');
    const urlResults = [];
    for (const enabled of [false, true]) {
      const config = () => ({
        root,
        configFile: false,
        envDir: false,
        logLevel: "silent",
        server: { middlewareMode: true, hmr: false },
        plugins: enabled ? [omenaCss()] : [],
        build: { write: false },
        optimizeDeps: { noDiscovery: true, include: [] },
      });
      const server = await createServer(config());
      try {
        const outcomes = [];
        for (const run of [
          () => server.transformRequest("/button.module.css?url"),
          () => build(config()),
        ]) {
          try {
            const value = await run();
            assert.ok(value, "?url returned no result");
            outcomes.push("accepted");
          } catch (e) {
            if (!e.message.includes("?url is not supported with CSS modules")) throw e;
            outcomes.push("unsupported");
          }
        }
        urlResults.push(outcomes);
      } finally {
        await server.close();
      }
    }
    assert.deepEqual(urlResults[0], urlResults[1], "?url changed the host contract");
    process.stdout.write("Vite ?url parity " + JSON.stringify(urlResults) + "\n");
    const importAttributes = ["css", "text", "bytes"];
    for (const [expected, enabled, code] of [
      [
        "unresolved resource",
        true,
        'import sheet from "./ghost.module.css" with {type:"css"}; console.log(sheet)',
      ],
      [
        "enable importAttributes",
        false,
        'import sheet from "./button.module.css" with {type:"css"};console.log(sheet)',
      ],
      [
        "dynamicOptions",
        true,
        'export const token=import("./button.module.css",{with:{...options}})',
      ],
      [
        "unknownAttributes",
        true,
        'import x from "./button.module.css" with { type:"image" };console.log(x)',
      ],
      [
        "nonLiteral",
        true,
        'export const token=import(`./${name}.module.css`,{with:{type:"text"}})',
      ],
      [
        "unknownAttributes",
        true,
        'export const token=import("./button.module.css",{with:{type:"css",type:"bytes"}})',
      ],
      [
        "unknownQualifier",
        true,
        'import sheet from "./button.module.css?raw" with {type:"css"}; console.log(sheet)',
      ],
      ["unsupportedPhase", true, 'import source x from "./button.module.css";console.log(x)'],
    ]) {
      write("main.ts", code);
      const config = () => ({
        root,
        configFile: false,
        envDir: false,
        logLevel: "silent",
        server: { middlewareMode: true, hmr: false },
        plugins: [omenaCss(enabled ? { importAttributes } : {})],
        build: { write: false },
        optimizeDeps: { noDiscovery: true, include: [] },
      });
      const server = await createServer(config());
      try {
        const check = (e) => e.message.includes("[omena-css]") && e.message.includes(expected);
        await assert.rejects(server.transformRequest("/main.ts"), check);
        await assert.rejects(build(config()), check);
      } finally {
        await server.close();
      }
    }
    write("palette.module.css", ":export {primary:red}");
    write("spacing.module.css", "@value gap: 37px;");
    write("_palette.scss", "$color: red;");
    write(
      "button.module.scss",
      '@use "./palette" as p; .primary {color:p.$color; &-alt {width:3px}}',
    );
    write("button.module.less", "@tone: red; .primary {color:@tone; &-alt {width:3px}}");
    const calls = [];
    const provided = ({ id, code }) => {
      assert.equal(id, entry);
      calls.push(["provided", code]);
      return {
        code: "/* preserved */\n.action {color:blue;} :export { brand: lemon; }",
        dependencies: [path.join(root, "sub/icon.svg")],
        map: {
          version: 3,
          file: id,
          sources: [id],
          sourcesContent: [code],
          names: [],
          mappings: ";AAAA",
        },
      };
    };
    write("button.module.css", source);
    write("main.ts", 'import c from "./button.module.css";console.log(c.primary)');
    await assert.rejects(
      () =>
        build({
          root,
          configFile: false,
          envDir: false,
          logLevel: "silent",
          build: { write: false },
          plugins: [omenaCss({ styleInput: provided, requireMapperParity: true })],
        }),
      /Cannot establish TypeScript mapper parity.*differentBindings/su,
    );
    for (const [name, options, key = "primary", color = "rgb(255, 0, 0)"] of [
      ["vite", null],
      ["default", {}],
      ["guide", { minify: true, passes: ["comment-strip", "whitespace-strip"] }],
      ["sass", {}],
      ["less", {}],
      [
        "providedCss",
        {
          styleInput: ({ code }) => {
            calls.push(["css", code]);
            return { stage: "css", dependencies: [], code: ".primary{color:red}" };
          },
        },
      ],
      ["normal", {}, "primary", "rgb(0, 0, 255)"],
      ["extended", {}],
      ["queries", {}],
      ["attributes", { importAttributes }],
      ["before", {}, "action", "rgb(0, 0, 255)"],
      ["after", {}, "tail", "rgb(0, 128, 0)"],
      ["host", { devRuntime: false }],
      ["provided", { styleInput: provided }, "action", "rgb(0, 0, 255)"],
      [
        "preserved",
        {
          requireMapperParity: true,
          styleInput: ({ code }) => ({
            code: "/* offset */\n" + code.replace("red", "blue"),
            dependencies: [],
          }),
        },
        "primary",
        "rgb(0, 0, 255)",
      ],
      ["values", {}],
      ["scopes", {}],
      ["dynamic", {}],
      ["singleSheet", {}],
      ["imports", {}],
      ["layers", {}],
      ["compose", {}],
      ["redirect", { cwd: root, sources: ["sub/base.module.css", "sub/chosen.module.css"] }],
      [
        "dependencyInput",
        {
          styleInput: ({ id, code }) => ({
            code: id.endsWith("/support.module.css") ? code.replace("27px", "57px") : code,
            dependencies: [],
          }),
        },
      ],
      ["linked", { bundle: true }],
      ["asset", {}],
    ]) {
      const lang =
        name === "sass" || name === "providedCss" ? "scss" : name === "less" ? "less" : "css";
      const extension = name === "extended";
      const transforms = name === "before" || name === "after";
      const includesBase = ["compose", "linked", "redirect", "dependencyInput"].includes(name);
      const withAsset =
        includesBase || name === "attributes" || name === "asset" || name === "imports";
      write(
        "button.module.css",
        name === "layers"
          ? grouped
          : name === "imports"
            ? imported
            : name === "values"
              ? valueModule
              : name === "scopes"
                ? ".primary {color:red} :global(.primary){color:blue} :global .primary, :local .primary {padding-left:17px} .primary:is(:global(.primary)){color:green}"
                : extension
                  ? mixed
                  : includesBase
                    ? composed
                    : withAsset
                      ? '.primary {color:red; background-image:url("./sub/icon.svg")}'
                      : source,
      );
      const dynamic = name === "dynamic" || name === "singleSheet";
      if (dynamic) {
        write("second.ts", 'import styles from "./button.module.css";export default styles;');
        write(
          "lazy.ts",
          'import styles, {primary} from "./button.module.css";export {primary};export default styles;',
        );
        write(
          "ssr.ts",
          'import styles,{primary} from "./button.module.css";export {primary};export default styles;',
        );
      }
      write(
        "main.ts",
        [
          name === "values"
            ? valueConsumer
            : extension
              ? mixedConsumer
              : primaryConsumer
                  .replace("styles.primary", "styles." + key)
                  .replace("button.module.css", "button.module." + lang),
          ...(lang !== "css"
            ? [
                `import {classExports,primary} from "./button.module.${lang}";`,
                "window.hostStage = {same: classExports === styles && primary === styles.primary};",
              ]
            : []),
          ...(dynamic
            ? [
                'import second from "./second";',
                'const lazy=await import("./lazy");',
                "window.duplicate=[styles===second,styles===lazy.default,token===lazy.primary];",
              ]
            : []),
          ...(extension
            ? [
                'window.families = { same: styles === classExports, values: [brand, valueExports.brand,valueExports.shared], classNames: Object.keys(classExports).sort(), hasShared: Object.hasOwn(mod,"shared"), checked, classValues: [styles.primary, styles.css, styles.styleId, styles.eventName, styles.styles,styles.카드,styles.café], named: [primary,css,styleId,eventName,namedStyles,카드,café] };',
              ]
            : []),
          ...(name === "provided"
            ? [
                'import {action, brand} from "./button.module.css";',
                "window.provided = { action, brand };",
              ]
            : []),
          ...(name === "values"
            ? ['window.values = [values,Object.hasOwn(valueExports,"ink")];']
            : []),
          ...(name === "attributes"
            ? [
                '/* 😀 */ import sheet from "./button.module.css" with {type:"css"};',
                'import text from "./button.module.css" with {type:"text"};',
                'import bytes from "./button.module.css" with {type:"bytes"};',
                'const dynamic=(await import((`./button.module.css` as const),({with:{"type":"css"}} as const))).default;',
                'const host=document.createElement("div");document.body.append(host);',
                'const shadow=host.attachShadow({mode:"open"});const el=document.createElement("p");el.className="primary";shadow.append(el);',
                "const before=getComputedStyle(el).color;shadow.adoptedStyleSheets=[sheet];",
                "const icon=new Image();icon.src=getComputedStyle(el).backgroundImage.slice(5,-2);await icon.decode();",
                "window.resourceViews={sheet:sheet instanceof CSSStyleSheet, same:sheet===dynamic, distinct:sheet!==styles, text, bytes:Array.from(bytes),typed:bytes instanceof Uint8Array,rawSelector:sheet.cssRules[0].selectorText,before,after:getComputedStyle(el).color,decoded:[icon.naturalWidth,icon.naturalHeight]};",
              ]
            : []),
          ...(name === "queries"
            ? [
                'import raw from "./button.module.css?raw";',
                'import inline from "./button.module.css?inline";',
                "window.queries = {raw, inline, count:document.styleSheets.length};",
              ]
            : []),
          'const node = document.querySelector("#target")!;',
          "node.className = token;",
          "window.result = () => ({ keys: Object.keys(styles).sort(), token, className: node.className, color: getComputedStyle(node).color });",
        ].join("\n"),
      );
      const transform = (phase) => ({
        name: "test-" + phase,
        ...(phase === "normal" ? {} : { enforce: "pre" }),
        transform(code, id) {
          if (id !== entry) return;
          calls.push([phase, code.trim()]);
          if (phase === "normal") return { code: code.replace("red", "blue"), map: null };
          if (phase === name)
            return {
              code: phase !== "after" ? ".action { color: blue; }" : ".tail { color: green; }",
              map: null,
            };
        },
      });
      const config = () => ({
        root,
        configFile: false,
        envDir: false,
        logLevel: "silent",
        plugins: options && [
          name === "redirect" && {
            name: "test:redirect",
            enforce: "pre",
            resolveId(id, importer) {
              if (id === "./sub/base.module.css" && importer === entry)
                return path.join(root, "sub/chosen.module.css");
            },
          },
          name === "dependencyInput" && {
            name: "test:private-transform",
            enforce: "pre",
            transform: {
              filter: { id: /support\.module\.css$/u },
              handler() {
                throw new Error("must not replay private transforms");
              },
            },
          },
          transforms && transform("before"),
          omenaCss(options),
          transforms && transform("after"),
          name === "normal" && transform("normal"),
        ],
        ...(lang === "css"
          ? {}
          : {
              css: {
                preprocessorOptions: {
                  scss: {
                    additionalData(code) {
                      calls.push(["sass", code]);
                      return code;
                    },
                  },
                },
                postcss: {
                  plugins: [
                    {
                      postcssPlugin: "observe-output",
                      Once(css) {
                        calls.push(["postcss", css.toString()]);
                      },
                    },
                  ],
                },
              },
            }),
        build: {
          assetsInlineLimit: 0,
          cssCodeSplit: name !== "singleSheet",
          ...(dynamic
            ? {
                rolldownOptions: {
                  input: {
                    main: path.join(root, "index.html"),
                    second: path.join(root, "second.ts"),
                  },
                },
              }
            : {}),
        },
        optimizeDeps: { noDiscovery: true, include: [] },
        server: { ...endpoint, hmr: false },
        preview: endpoint,
      });
      for (const stage of ["serve", "build"]) {
        const label = name + "/" + stage;
        calls.length = 0;
        let server;
        try {
          if (stage === "serve") {
            server = await createServer(config());
            await server.listen();
          } else {
            const output = await build(config());
            if (extension || name === "provided" || name === "values" || name === "scopes") {
              const css = [output]
                .flat()
                .flatMap(({ output }) => output)
                .filter(({ fileName }) => fileName.endsWith(".css"));
              assert.ok(css.length, label);
              for (const asset of css)
                assert.doesNotMatch(
                  String(asset.source),
                  /:export\s*\{|:import\(|@value\s|:(?:local|global)\b/u,
                  label,
                );
            }
            server = await preview(config());
          }
          await withConsumerPage(chrome.debugPort, label, async (page, diagnostics) => {
            await navigateCdpPage(page, server.resolvedUrls.local[0]);
            const result = await waitForValue(
              () => evaluate(page, "window.result?.()"),
              Boolean,
              5000,
            ).catch((error) => {
              throw new Error(label + " entry failed: " + diagnostics.join(", "), { cause: error });
            });
            assert.ok(result, label + " failed to load " + diagnostics.join(", "));
            if (dynamic) {
              assert.deepEqual(await evaluate(page, "window.duplicate"), [true, true, true], label);
              const count = await evaluate(
                page,
                `Array.from(document.styleSheets).flatMap(s=>Array.from(s.cssRules)).filter(r=>r.selectorText==="."+CSS.escape(window.result().token)).length`,
              );
              assert.equal(count, 1, label);
              if (name === "dynamic") {
                let ssr;
                if (stage === "serve") ssr = await server.ssrLoadModule("/ssr.ts");
                else {
                  const options = config();
                  const dir = path.join(root, "ssr");
                  options.build = {
                    ssr: path.join(root, "ssr.ts"),
                    outDir: dir,
                    rolldownOptions: { output: { entryFileNames: "server.mjs" } },
                  };
                  await build(options);
                  ssr = await import(pathToFileURL(path.join(dir, "server.mjs")).href);
                }
                assert.equal(ssr.primary, ssr.default.primary, label);
                assert.equal(ssr.primary, result.token, label);
              }
            }
            if (extension) {
              const f = await evaluate(page, "window.families");
              assert.deepEqual(
                f.classNames,
                [
                  "primary",
                  "css",
                  "foo-bar",
                  "styles",
                  "styleId",
                  "eventName",
                  "classExports",
                  "shared",
                  "__proto__",
                  "카드",
                  "café",
                ].sort(),
                label,
              );
              assert.equal(f.same, true, label);
              assert.equal(f.hasShared, false, label);
              assert.deepEqual(f.values, ["blue", "blue", "white"], label);
              assert.deepEqual(f.classValues, f.named, label);
              assert.ok(
                f.checked.every((v) => typeof v === "string" && v.length),
                label,
              );
              assert.ok(!result.keys.includes("brand"), label);
            } else {
              assert.deepEqual(
                result.keys,
                lang !== "css" && name !== "providedCss" ? [key, key + "-alt"] : [key],
                label,
              );
            }
            if (name === "layers") {
              const padding = await evaluate(
                page,
                `(()=>{const s=getComputedStyle(document.querySelector("#target"));return [s.paddingLeft,s.paddingRight,s.paddingBottom]})()`,
              );
              assert.deepEqual(padding, ["17px", "21px", "29px"], label);
            }
            if (name === "attributes") {
              const observed = await evaluate(page, "window.resourceViews");
              assert.deepEqual(
                observed,
                {
                  sheet: true,
                  same: true,
                  distinct: true,
                  text: fs.readFileSync(entry, "utf8"),
                  bytes: Array.from(fs.readFileSync(entry)),
                  typed: true,
                  rawSelector: ".primary",
                  before: "rgb(0, 0, 0)",
                  after: "rgb(255, 0, 0)",
                  decoded: [7, 9],
                },
                label,
              );
            }
            if (name === "values") {
              assert.deepEqual(
                await evaluate(page, "window.values"),
                [["red", "red", "37px", "37px"], false],
                label,
              );
              assert.equal(
                await evaluate(
                  page,
                  'getComputedStyle(document.querySelector("#target")).paddingLeft',
                ),
                "37px",
                label,
              );
            }
            if (name === "scopes") {
              assert.equal(
                await evaluate(
                  page,
                  'getComputedStyle(document.querySelector("#target")).paddingLeft',
                ),
                "17px",
                label,
              );
              assert.equal(
                await evaluate(
                  page,
                  '(()=>{const el=document.createElement("p");el.className="primary";document.body.append(el);return getComputedStyle(el).color})()',
                ),
                "rgb(0, 0, 255)",
                label,
              );
            }
            if (stage === "serve" && ["provided", "default", "preserved"].includes(name)) {
              const host = server.config.plugins.find((plugin) => plugin.name === "omena-css");
              const id = await host.resolveId("virtual:omena-css/build-summary");
              const summary = JSON.parse((await host.load(id)).slice("export default ".length, -2));
              const observed = summary.find((row) => row.filePath === entry).decision.mapperSurface;
              assert.equal(
                observed.status,
                { provided: "differentBindings", default: "sameSource", preserved: "sameBindings" }[
                  name
                ],
                label,
              );
              assert.equal(
                observed.coordinates,
                name === "default" ? "source" : "unverified",
                label,
              );
              assert.equal(observed.compatible, name !== "provided", label);
              if (name === "provided") {
                assert.deepEqual(
                  observed.missingAtRuntime,
                  [{ kind: "class", name: "primary" }],
                  label,
                );
                assert.deepEqual(
                  observed.addedAtRuntime,
                  [
                    { kind: "class", name: "action" },
                    { kind: "value", name: "brand" },
                  ],
                  label,
                );
              }
            }
            if (name === "provided") {
              assert.deepEqual(
                await evaluate(page, "window.provided"),
                { action: result.token, brand: "lemon" },
                label,
              );
              assert.deepEqual(calls, [["provided", source]], label);
            }
            if (withAsset) {
              const visual = await evaluate(
                page,
                `(async () => {
              const node = document.querySelector("#target");
              const style = getComputedStyle(node);
              const url = style.backgroundImage.slice(5,-2);
              const image = new Image();
              image.src = url;
              await image.decode();
              return {size:[image.naturalWidth,image.naturalHeight],url,padding:style.paddingLeft,
                names:[...node.classList], matched:[...node.classList].map(name=>Array.from(document.styleSheets).some(sheet=>
                   Array.from(sheet.cssRules).some(rule=>rule.selectorText==="."+CSS.escape(name))))};
            })()`,
              );
              assert.deepEqual(visual.size, [7, 9], label);
              assert.ok(!visual.url.includes(root) && !visual.url.startsWith("data:"), visual.url);
              assert.equal(visual.names.length, includesBase ? 3 : 1, label);
              assert.ok(visual.matched.every(Boolean), JSON.stringify(visual));
              if (includesBase || name === "imports")
                assert.equal(
                  visual.padding,
                  name === "redirect" ? "49px" : name === "dependencyInput" ? "57px" : "27px",
                  label,
                );
              if (name === "imports" && stage === "serve") {
                const counts = await evaluate(
                  page,
                  `(()=>{
                const rules=[];function scan(sheet){for(const rule of sheet.cssRules){rules.push(rule);if(rule.cssRules)scan(rule);}}
                for(const sheet of document.styleSheets)scan(sheet);
                return [rules.filter(r=>r.selectorText==="#target").length,rules.filter(r=>r instanceof CSSLayerBlockRule).map(r=>r.name),rules.filter(r=>r instanceof CSSImportRule).length];
              })()`,
                );
                assert.deepEqual(counts, [3, ["alpha", "control", "beta"], 0], label);
              }
            }
            if (name === "queries") {
              const query = await evaluate(page, "window.queries");
              assert.equal(query.raw, source, label);
              assert.equal(typeof query.inline, "string", label);
              assert.ok(query.inline.includes("color"), label);
              assert.equal(query.count, 1, label);
            }
            if (name === "normal") {
              assert.equal(calls.length, 1, label);
              assert.deepEqual(
                calls[0],
                ["normal", source.replace(".primary", "." + result.token)],
                label,
              );
            }
            if (lang !== "css") {
              assert.equal((await evaluate(page, "window.hostStage")).same, true, label);
              assert.deepEqual(
                calls.map(([kind]) => kind),
                name === "sass"
                  ? ["sass", "postcss"]
                  : name === "providedCss"
                    ? ["css", "postcss"]
                    : ["postcss"],
                label + JSON.stringify(calls),
              );
              assert.ok(calls.at(-1)[1].includes("." + result.token), label);
            }
            if (transforms) {
              assert.deepEqual(
                calls,
                [
                  ["before", source],
                  ["after", name === "before" ? ".action { color: blue; }" : source],
                ],
                label,
              );
              if (stage === "serve") {
                const host = server.config.plugins.find((plugin) => plugin.name === "omena-css");
                const id = await host.resolveId("virtual:omena-css/build-summary");
                const summary = JSON.parse(
                  (await host.load(id)).slice("export default ".length, -2),
                );
                const decision = summary.find((row) => row.filePath === entry)?.decision;
                assert.equal(decision.owner, "vite", label);
                assert.equal(decision.surface, "hostOnly", label);
                assert.deepEqual(decision.keys, [key], label);
                assert.equal(
                  decision.reason,
                  name === "before" ? "observedHostKeys" : "differentHostKeys",
                  label,
                );
                assert.deepEqual(
                  decision.observation.missing,
                  name === "before" ? [] : ["primary"],
                  label,
                );
                assert.deepEqual(
                  decision.observation.extra,
                  name === "before" ? [] : ["tail"],
                  label,
                );
              }
            }

            assert.equal(typeof result.token, "string", label);
            assert.ok(
              result.token && result.token !== "undefined" && result.token === result.className,
              label,
            );
            assert.equal(result.color, color, label);
            const removed = await evaluate(
              page,
              `(() => {
            const selector = "." + CSS.escape(document.querySelector("#target").classList[0]);
            for (const sheet of document.styleSheets) {
              const i = Array.from(sheet.cssRules).findIndex(rule => rule.selectorText === selector);
              if (i < 0) continue;
              sheet.deleteRule(i);
              return window.result().color;
            }
            return null;
          })()`,
            );
            assert.ok(
              removed && removed !== result.color,
              label + " missing or ineffective CSS rule",
            );
          });
          process.stdout.write(`Vite consumer ${label} ok\n`);
        } finally {
          await server?.close();
        }
      }
    }
  } finally {
    if (chrome) await stopChrome(chrome);
  }
}

async function checkMapperEditor(root, installed, mapper, tsc, write) {
  const { createMessageConnection, StreamMessageReader, StreamMessageWriter } = createRequire(
    installed.resolve(mapper),
  )("vscode-jsonrpc/node");
  const uri = (n) => pathToFileURL(path.join(root, n)).href;
  const src =
    "/* 가나다 🍏 */ .primary { color: red; }\n.foo-bar {display:flex}\n:export { brand: blue; }\n";
  const ts =
    "import s from './button.module.css'\nexport const a: string = s.primary\nexport const b: string = s.brand\n";
  const cf = "button.module.css",
    tf = "main.ts";
  write(cf, src);
  write(tf, ts);
  const p = spawn(process.execPath, [tsc, "--lsp", "--stdio"], {
    cwd: root,
    stdio: ["pipe", "pipe", "inherit"],
  });
  const killed = new Promise((resolve) => p.once("close", resolve));

  const c = createMessageConnection(
    new StreamMessageReader(p.stdout),
    new StreamMessageWriter(p.stdin),
  );
  const ws = [{ uri: pathToFileURL(root).href, name: "fixture" }];
  c.onRequest("workspace/configuration", (p) => p.items.map(() => ({})));
  c.onRequest("client/registerCapability", () => null);
  c.onRequest("client/unregisterCapability", () => null);
  c.onRequest("workspace/workspaceFolders", () => ws);
  c.onRequest("workspace/diagnostic/refresh", () => null);
  const timeout = setTimeout(() => {
    c.dispose();
    p.kill("SIGKILL");
  }, 30000);
  c.listen();
  const doc = async (method, rest = {}) =>
    c.sendRequest("textDocument/" + method, { textDocument: { uri: uri(tf) }, ...rest });
  const open = (n, languageId, text) =>
    c.sendNotification("textDocument/didOpen", {
      textDocument: { uri: uri(n), languageId, version: 1, text },
    });
  const change = (n, version, text) =>
    c.sendNotification("textDocument/didChange", {
      textDocument: { uri: uri(n), version },
      contentChanges: [{ text }],
    });
  const diag = async () =>
    (await doc("diagnostic")).items
      .filter((x) => x.severity === 1)
      .map((x) => [x.code, x.range.start.line + 1]);
  try {
    await c.sendRequest("initialize", {
      processId: process.pid,
      rootUri: ws[0].uri,
      workspaceFolders: ws,
      capabilities: {
        textDocument: {
          diagnostic: {},
          definition: { linkSupport: true },
          completion: { completionItem: { snippetSupport: true } },
        },
        workspace: { configuration: true, workspaceFolders: true },
      },
      initializationOptions: {
        disablePushDiagnostics: true,
        enableTelemetry: false,
        runExternalCode: true,
        nodeExecutablePath: process.execPath,
      },
    });
    await c.sendNotification("initialized", {});
    await open(tf, "typescript", ts);
    await open(cf, "css", src);
    const before = await diag();
    const position = { line: 1, character: ts.split("\n")[1].indexOf("primary") + 1 };
    const def = await doc("definition", { position });
    const selection = def?.[0]?.targetSelectionRange;
    const edits = await doc("rename", { position, newName: "changed" });
    const files = Object.keys(edits?.changes ?? {})
      .map((s) => s.split("/").at(-1))
      .sort();
    await change(cf, 2, src.replace("primary", "another"));
    const changed = await diag();
    await change(cf, 3, src);
    const restored = await diag();
    await change(tf, 2, ts.replace("s.primary", "s."));
    const completion = await doc("completion", {
      position: { ...position, character: position.character - 1 },
      context: { triggerKind: 1 },
    });
    const keys = (completion?.items ?? []).map((i) => i.label).sort();
    assert.equal(def?.[0]?.targetUri, uri(cf));
    assert.deepEqual(selection, {
      start: { line: 0, character: src.indexOf("primary") },
      end: { line: 0, character: src.indexOf("primary") + 7 },
    });
    assert.deepEqual(files, [cf, tf]);
    assert.deepEqual(edits.changes[uri(cf)], [{ range: selection, newText: "changed" }]);
    assert.deepEqual(before, [[2339, 3]]);
    assert.deepEqual(changed, [
      [2339, 2],
      [2339, 3],
    ]);
    assert.deepEqual(restored, before);
    assert.deepEqual(keys, ["foo-bar", "primary"]);
    process.stdout.write(
      "Installed TypeScript mapper diagnostics, completion, definition, edit and undo ok\n",
    );
    await c.sendRequest("shutdown");
    await c.sendNotification("exit");
    await Promise.race([killed, new Promise((r) => setTimeout(r, 500).unref())]);
  } finally {
    c.dispose();
    clearTimeout(timeout);
    if (p.exitCode === null) p.kill("SIGTERM");
    await killed;
  }
}

async function runHookConvergenceGate() {
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-hmr-hook-"));
  const srcRoot = path.join(tempRoot, "src");
  const stage = scopedOutputWriter(tempRoot);
  const stylePath = path.join(srcRoot, "App.module.scss");
  const warnings = [];
  const invalidatedModules = [];
  let server;

  try {
    fs.mkdirSync(srcRoot, { recursive: true });
    stage(
      path.join(tempRoot, "index.html"),
      `<script>sessionStorage.setItem("omena-vite-document-load-count", String(Number(sessionStorage.getItem("omena-vite-document-load-count") || "0") + 1)); window.__omenaViteDocumentLoadCount = Number(sessionStorage.getItem("omena-vite-document-load-count"));</script><div id="app"></div><script type="module" src="/src/main.js"></script>`,
    );
    stage(
      path.join(srcRoot, "main.js"),
      `import styles from "./App.module.scss";\ndocument.querySelector("#app").className = styles.root;\n`,
    );
    stage(stylePath, "/* omena */\n.root { color: red; }\n");

    const plugin = omenaCss({
      include: /\.module\.scss$/,
      passes: ["comment-strip"],
      sourceMap: true,
      configFile: false,
      cwd: tempRoot,
    });
    server = await createServer({
      root: tempRoot,
      logLevel: "silent",
      plugins: [plugin],
      server: {
        port: 0,
        hmr: false,
      },
    });
    await server.listen();
    plugin.configureServer?.(server);

    const first = await plugin.transform.call(
      { warn: (message) => warnings.push(message) },
      fs.readFileSync(stylePath, "utf8"),
      stylePath,
    );
    assertTransformIncludes(first, "red", "initial transform");
    assertSourceMap(first, "initial transform");

    const module = { id: stylePath };
    const updateResults = [];
    server.moduleGraph.invalidateModule = (mod) => {
      invalidatedModules.push(mod);
    };
    for (const color of ["green", "orange", "blue"]) {
      stage(stylePath, `/* omena */\n.root { color: ${color}; }\n`);
      updateResults.push(
        await plugin.handleHotUpdate({
          file: stylePath,
          modules: [module],
          server,
        }),
      );
    }

    const second = await plugin.transform.call(
      { warn: (message) => warnings.push(message) },
      fs.readFileSync(stylePath, "utf8"),
      stylePath,
    );
    assertTransformIncludes(second, "blue", "rapid-edit transform");
    assertSourceMap(second, "rapid-edit transform");
    if (second?.code?.includes("green") || second?.code?.includes("orange")) {
      throw new Error("Vite HMR transform cache retained a stale intermediate edit.");
    }
    const usedCustomRuntimeUpdates = updateResults.every(
      (result) => Array.isArray(result) && result.length === 0,
    );
    if (!usedCustomRuntimeUpdates && !invalidatedModules.includes(module)) {
      throw new Error("Vite module graph was not invalidated for the changed style module.");
    }
    if (warnings.length > 0) {
      throw new Error(`Unexpected Vite plugin warnings: ${warnings.join(" | ")}`);
    }
  } finally {
    await server?.close();
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
}

// These two files are immutable for the lifetime of each generated app.
// Delayed setup events can queue a full reload of index.html before Chrome
// connects. Keep the real watcher for styles, imports, config and new files.
function staticShellWatch(root, entry) {
  const base = fs.realpathSync(root);
  return { ignored: [path.join(base, "index.html"), path.join(base, entry)] };
}

async function runBrowserDevHmrGate() {
  const chromePath = findChromeBinary();
  if (!chromePath) {
    throw new Error(
      "Chrome/Chromium executable not found. Set CHROME_BIN to run the Vite HMR gate.",
    );
  }

  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-hmr-browser-"));
  const srcRoot = path.join(tempRoot, "src");
  const stage = scopedOutputWriter(tempRoot);
  const stylePath = path.join(srcRoot, "App.module.scss");
  const dependencyPath = path.join(srcRoot, "tokens.module.scss");
  const fixedDependencyTimestamp = new Date("2026-01-02T03:04:05.000Z");
  let server;
  let chrome;
  let page;

  try {
    fs.mkdirSync(srcRoot, { recursive: true });
    stage(
      path.join(tempRoot, "index.html"),
      `<script>sessionStorage.setItem("omena-vite-document-load-count", String(Number(sessionStorage.getItem("omena-vite-document-load-count") || "0") + 1));</script><div id="app"></div><script type="module" src="/src/main.js"></script>`,
    );
    stage(
      path.join(srcRoot, "main.js"),
      [
        `import styles, { root } from "./App.module.scss";`,
        `window.__omenaViteModuleEvalCount = (window.__omenaViteModuleEvalCount ?? 0) + 1;`,
        `window.__omenaViteConnected = false;`,
        `if (import.meta.hot) { import.meta.hot.on("test:ready", () => { window.__omenaViteConnected = true; }); import.meta.hot.send("test:hello"); }`,
        `const app = document.querySelector("#app");`,
        `app.className = styles.root;`,
        `app.dataset.className = styles.root;`,
        `app.dataset.namedClassName = root;`,
        `window.__readOmenaViteState = () => ({`,
        `  color: getComputedStyle(app).color,`,
        `  className: app.className,`,
        `  dataClassName: app.dataset.className,`,
        `  namedClassName: app.dataset.namedClassName,`,
        `  documentLoadCount: Number(sessionStorage.getItem("omena-vite-document-load-count") || "0"),`,
        `  moduleEvalCount: window.__omenaViteModuleEvalCount,`,
        `  timeOrigin: performance.timeOrigin,`,
        `});`,
        `window.__readOmenaBuildSummary = async () => (await import("virtual:omena-css/build-summary")).default;`,
      ].join("\n"),
    );
    stage(
      stylePath,
      '/* omena */\n@import "./tokens.module.scss";\n.root { color: var(--brand); }\n',
    );
    stage(dependencyPath, ":root { --brand: red; }\n");
    fs.utimesSync(dependencyPath, fixedDependencyTimestamp, fixedDependencyTimestamp);

    server = await createServer({
      root: tempRoot,
      logLevel: "silent",
      plugins: [
        omenaCss({
          include: /\.module\.scss$/,
          passes: ["comment-strip", "import-inline"],
          sourceMap: true,
          configFile: false,
          cwd: tempRoot,
          sources: [dependencyPath],
        }),
      ],
      server: {
        watch: staticShellWatch(tempRoot, "src/main.js"),
        host: "127.0.0.1",
        port: 0,
      },
    });
    // Vite can connect before the dependency graph has evaluated main.js.
    // Require a round trip on this page's HMR channel before issuing edits.
    server.ws.on("test:hello", (_, client) => client.send("test:ready", {}));
    await server.listen();
    const address = server.httpServer.address();
    const url = `http://127.0.0.1:${address.port}/`;

    chrome = await launchChrome(chromePath, tempRoot);
    page = await openCdpPage(chrome.debugPort);
    const browserDiagnostics = collectBrowserDiagnostics(page);
    await navigateCdpPage(page, url);

    let initial;
    try {
      initial = await waitForPageState(page, (state) => state?.color === "rgb(255, 0, 0)");
    } catch (error) {
      throw new Error(
        `${error.message} Browser diagnostics: ${browserDiagnostics.join(" | ") || "none"}`,
        { cause: error },
      );
    }
    if (
      !ROOT_TOKEN_SHAPE.test(initial.className) ||
      initial.className !== initial.dataClassName ||
      initial.className !== initial.namedClassName
    ) {
      throw new Error(
        `Vite dev runtime did not expose the semantic default and named class exports: ${JSON.stringify(initial)}`,
      );
    }
    if (typeof initial.timeOrigin !== "number" || initial.timeOrigin <= 0) {
      throw new Error(`Expected initial browser timeOrigin, got ${JSON.stringify(initial)}.`);
    }
    await waitForValue(
      () => evaluate(page, `window.__omenaViteConnected === true`),
      (connected) => connected === true,
      5_000,
    );
    const editBaseline = await waitForPageState(page, (state) => state?.color === "rgb(255, 0, 0)");

    await ["green", "orange", "blue"].reduce(async (previousWrite, color) => {
      await previousWrite;
      stage(dependencyPath, `:root { --brand: ${color}; }\n`);
      fs.utimesSync(dependencyPath, fixedDependencyTimestamp, fixedDependencyTimestamp);
      await delay(35);
    }, Promise.resolve());

    if (fs.statSync(dependencyPath).mtimeMs !== fixedDependencyTimestamp.getTime()) {
      throw new Error("Vite dependency identity fixture failed to preserve the dependency mtime.");
    }

    const finalState = await waitForPageState(
      page,
      (state) => state?.color === "rgb(0, 0, 255)",
      12_000,
    );
    if (finalState.timeOrigin !== editBaseline.timeOrigin) {
      throw new Error(
        `Vite CSS HMR triggered a full reload during style edits: initial=${editBaseline.timeOrigin} final=${finalState.timeOrigin}.`,
      );
    }
    if (
      !ROOT_TOKEN_SHAPE.test(finalState.className) ||
      finalState.className !== finalState.dataClassName ||
      finalState.className !== finalState.namedClassName
    ) {
      throw new Error(`CSS Module class binding drifted after HMR: ${JSON.stringify(finalState)}`);
    }

    const summary = await evaluate(page, `(async () => await window.__readOmenaBuildSummary())()`);
    const sourceMapSources = summary.flatMap((entry) => entry.sourceMapSources ?? []);
    if (!sourceMapSources.some((source) => source.endsWith("App.module.scss"))) {
      throw new Error(
        `Expected browser-visible Omena build summary to retain App.module.scss source map provenance, got ${JSON.stringify(summary)}`,
      );
    }
    if (browserDiagnostics.length > 0) {
      throw new Error(
        `Browser emitted diagnostics during Vite HMR: ${browserDiagnostics.join(" | ")}`,
      );
    }
  } finally {
    page?.close();
    if (chrome) await stopChrome(chrome);
    await server?.close();
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
}

async function runResourceHmrGate() {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "omena-attributes-")));
  const write = scopedOutputWriter(root);
  const paint = (color) => ".primary { color:" + color + "; } /* 같은 입력 😀 */\n";
  let server, chrome, page;
  try {
    write(
      "index.html",
      '<button id="module"></button><div id="host"></div><script type="module" src="/main.ts"></script>',
    );
    write("button.module.css", paint("red"));
    write(
      "main.ts",
      [
        'import styles from "./button.module.css";',
        'import sheet from "./button.module.css" with {type:"css"};',
        'import text from "./button.module.css" with {type:"text"};',
        'import bytes from "./button.module.css" with {type:"bytes"};',
        'const target=document.getElementById("module");target.className=styles.primary;',
        'const host=document.getElementById("host"); const shadow=host.shadowRoot??host.attachShadow({mode:"open"});',
        'shadow.innerHTML=`<button class="primary"></button>`;shadow.adoptedStyleSheets=[sheet];',
        "window.__readOmenaViteState=()=>({origin:performance.timeOrigin,module:getComputedStyle(target).color,raw:getComputedStyle(shadow.firstChild).color,text,bytes:new TextDecoder().decode(bytes),ready:!!window.connected});",
        'if(import.meta.hot){import.meta.hot.accept();import.meta.hot.on("test:ready",()=>window.connected=true);import.meta.hot.send("test:hello");}',
      ].join("\n"),
    );
    server = await createServer({
      root,
      configFile: false,
      envDir: false,
      plugins: [omenaCss({ importAttributes: ["css", "text", "bytes"] })],
      server: {
        watch: staticShellWatch(root, "main.ts"),
        host: "127.0.0.1",
        port: 0,
        hmr: { overlay: false },
      },
      logLevel: "silent",
    });
    server.ws.on("test:hello", (_, client) => client.send("test:ready", {}));
    await server.listen();
    chrome = await launchChrome(findChromeBinary(), root);
    page = await openCdpPage(chrome.debugPort);
    const diagnostics = collectBrowserDiagnostics(page);
    await navigateCdpPage(page, server.resolvedUrls.local[0]);
    let origin;
    for (const [color, rgb] of [
      ["red", "rgb(255, 0, 0)"],
      ["blue", "rgb(0, 0, 255)"],
      ["red", "rgb(255, 0, 0)"],
    ]) {
      if (origin) write("button.module.css", paint(color));
      const view = await waitForPageState(
        page,
        (v) =>
          v?.ready &&
          v.module === rgb &&
          v.raw === rgb &&
          v.text === paint(color) &&
          v.bytes === paint(color),
      );
      origin ??= view.origin;
      assert.equal(view.origin, origin, JSON.stringify(diagnostics));
    }
    process.stdout.write(
      "CSS, CSSStyleSheet, text and byte imports edit and undo on the same page ok\n",
    );
  } finally {
    page?.close();
    if (chrome) await stopChrome(chrome);
    await server?.close();
    fs.rmSync(root, { recursive: true, force: true });
  }
}

async function runOpaqueResolutionGate() {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "omena-opaque-")));
  let server, page, chrome;
  const write = scopedOutputWriter(root);
  const source = "entry.module.css",
    later = "late.module.css";
  try {
    write("index.html", '<i id="item"></i><script type="module" src="/main.js"></script>');
    write(
      "main.js",
      [
        'import s from "./entry.module.css"; const node=document.querySelector("#item");node.className=s.item;',
        "window.__readOmenaViteState=()=>({origin:performance.timeOrigin,color:getComputedStyle(node).color,connected:!!window.connected});",
        'if(import.meta.hot){import.meta.hot.on("test:ready",()=>window.connected=true);import.meta.hot.accept("./entry.module.css",m=>node.className=m.default.item);import.meta.hot.send("test:hello");}',
      ].join("\n"),
    );
    write(source, '@value tone from "select";.item{color:tone}');
    write("first.module.css", "@value tone:red;");
    write(later, "@value tone:green;");
    const plugin = omenaCss({ cwd: root, configFile: false });
    // Vite receives neither a watch path nor a negative candidate for
    // 'late'. The resolver deliberately withholds its precedence probe.
    const target = path.join(root, later);
    const resolver = {
      name: "fixture:opaque",
      enforce: "pre",
      resolveId(id) {
        if (id !== "select") return null;
        const pick = fs.existsSync(target) && fs.readFileSync(target, "utf8").includes("blue");
        return {
          id: pick ? target : path.join(root, "first.module.css"),
          meta: { omena: { resolutionReads: { complete: false } } },
        };
      },
    };
    server = await createServer({
      root,
      configFile: false,
      envDir: false,
      plugins: [resolver, plugin],
      server: { watch: staticShellWatch(root, "main.js"), host: "127.0.0.1", port: 0 },
      logLevel: "silent",
    });
    server.ws.on("test:hello", (_, client) => client.send("test:ready", {}));
    await server.listen();
    chrome = await launchChrome(findChromeBinary(), root);
    page = await openCdpPage(chrome.debugPort);
    await navigateCdpPage(page, server.resolvedUrls.local[0]);
    const observe = (color) => waitForPageState(page, (s) => s?.connected && s.color === color);
    const red = await observe("rgb(255, 0, 0)");
    write(later, "@value tone:blue;");
    assert.equal((await observe("rgb(0, 0, 255)")).origin, red.origin);
    write(later, "@value tone:green;");
    assert.deepEqual(await observe("rgb(255, 0, 0)"), red);
    process.stdout.write(
      "Opaque Vite resolution passed, first to late and back, computed colors changed without reload\n",
    );
  } finally {
    page?.close();
    if (chrome) await stopChrome(chrome);
    await server?.close();
    fs.rmSync(root, { recursive: true, force: true });
  }
}

async function runAtomicRepairGate() {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "omena-retry-")));
  const write = scopedOutputWriter(root);
  const style = (name, key) => `@value ${key} from "./d.module.css"; .${name}{color:${key}}`;
  let fail = false,
    server,
    chrome,
    page;
  try {
    write("a.module.css", style("a", "tone"));
    write("b.module.css", style("b", "secondary"));
    write("d.module.css", "@value tone:red; @value secondary:red;");
    write(
      "index.html",
      '<i id="a"></i><i id="b"></i><script type="module" src="/main.js"></script>',
    );
    write(
      "main.js",
      [
        'import a from "./a.module.css";import b from "./b.module.css";',
        'const first=document.getElementById("a"),second=document.getElementById("b");',
        "first.className=a.a;second.className=b.b;",
        "window.__readOmenaViteState=()=>({origin:performance.timeOrigin,a:getComputedStyle(first).color,b:getComputedStyle(second).color,connected:!!window.connected});",
        'if(import.meta.hot){import.meta.hot.on("test:ready",()=>window.connected=true);import.meta.hot.accept("./a.module.css",m=>first.className=m.default.a);import.meta.hot.accept("./b.module.css",m=>second.className=m.default.b);import.meta.hot.send("test:hello");}',
      ].join("\n"),
    );
    const plugin = omenaCss({
      cwd: root,
      configFile: false,
      styleInput({ id, code }) {
        if (fail && path.basename(id) === "b.module.css") throw new Error("provider unavailable");
        return { code, dependencies: [] };
      },
    });
    server = await createServer({
      root,
      configFile: false,
      envDir: false,
      plugins: [plugin],
      server: {
        watch: staticShellWatch(root, "main.js"),
        host: "127.0.0.1",
        port: 0,
        hmr: { overlay: false },
      },
      logLevel: "silent",
    });
    server.ws.on("test:hello", (_, client) => client.send("test:ready", {}));
    await server.listen();
    const id = await plugin.resolveId(VIRTUAL_MODULE_ID);
    const summary = async () =>
      JSON.parse((await plugin.load(id)).slice("export default ".length, -2));
    chrome = await launchChrome(findChromeBinary(), root);
    page = await openCdpPage(chrome.debugPort);
    await navigateCdpPage(page, server.resolvedUrls.local[0]);
    const observe = (color) =>
      waitForPageState(page, (s) => s?.connected && s.a === color && s.b === color);
    const red = "rgb(255, 0, 0)",
      blue = "rgb(0, 0, 255)";
    const initial = await observe(red);
    const publication = async (current) => {
      await waitForValue(
        summary,
        (rows) => rows.length === 2 && rows.every((r) => r.decision.current === current),
        5000,
      );
      return (await summary())
        .toSorted((a, b) => a.filePath.localeCompare(b.filePath))
        .map((r) => r.decision.publishedRevision);
    };
    // The first two HTTP requests can be separate publications. After a
    // failure each retains its own last good revision. A repair commits both.
    const prior = await publication(true);
    assert.ok(prior.every((r) => Number.isInteger(r) && r > 0));
    // A gets blue but B's @value no longer exists. Changing B alone
    // must update BOTH browser assets without a second edit of D.
    write("d.module.css", "@value tone:blue;");
    assert.deepEqual(await publication(false), prior);
    assert.deepEqual(await observe(red), initial);
    write("b.module.css", style("b", "tone"));
    const revision = await publication(true);
    assert.equal(revision[0], revision[1]);
    assert.ok(revision[0] > Math.max(...prior));
    assert.equal((await observe(blue)).origin, initial.origin);
    fail = true;
    write("d.module.css", "@value tone:red;");
    assert.deepEqual(await publication(false), revision);
    assert.equal((await observe(blue)).origin, initial.origin);
    fail = false;
    write("b.module.css", style("b", "tone") + "\n");
    const final = await publication(true);
    assert.equal(final[0], final[1]);
    assert.ok(final[0] > revision[0]);
    assert.deepEqual(await observe(red), initial);
    process.stdout.write(
      "Shared HMR recovery passed for missing @value and failed provider, B-only repairs, no reload\n",
    );
  } finally {
    page?.close();
    if (chrome) await stopChrome(chrome);
    await server?.close();
    fs.rmSync(root, { recursive: true, force: true });
  }
}

async function runComposedHmrGate() {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "omena-composed-")));
  const file = (n) => path.join(root, n);
  const write = scopedOutputWriter(root);
  const base = "base.module.css";
  const entry = "button.module.css";
  const compose = (name = "base", key = "primary") =>
    `.${key}{composes:${name} from "./base.module.css";color:red} :export {brand: blue}`;
  let server, chrome, page;
  try {
    write(
      "index.html",
      '<button id="target">Button</button><script type="module" src="/main.js"></script>',
    );
    write(entry, compose());
    write(base, ".base {padding-left:20px}");
    write(
      "main.js",
      [
        'import * as mod from "./button.module.css";',
        'const node=document.getElementById("target");',
        "let current=mod;",
        "function render(next){current=next;node.className=next.default.primary ?? next.default.renamed;}",
        "render(mod);",
        'window.__readOmenaViteState=()=>({origin:performance.timeOrigin,key:Object.keys(current.default).join(","),brand:current.brand,padding:getComputedStyle(node).paddingLeft,color:getComputedStyle(node).color,token:node.className,binding:current.primary ?? current.renamed,connected:!!window.connected});',
        'if(import.meta.hot){import.meta.hot.on("test:ready",()=>window.connected=true);import.meta.hot.accept("./button.module.css",render);import.meta.hot.send("test:hello");}',
      ].join("\n"),
    );
    const captures = [];
    write("omena.config.json", JSON.stringify({ passes: [] }));
    const plugin = omenaCss({
      cwd: root,
      styleInput({ id, code }) {
        captures.push(path.basename(id));
        return { code, dependencies: [] };
      },
    });
    server = await createServer({
      root,
      configFile: false,
      envDir: false,
      plugins: [plugin],
      server: {
        watch: staticShellWatch(root, "main.js"),
        host: "127.0.0.1",
        port: 0,
        hmr: { overlay: false },
      },
      logLevel: "silent",
    });
    server.ws.on("test:hello", (_, client) => client.send("test:ready", {}));
    await server.listen();
    const summaryId = await plugin.resolveId(VIRTUAL_MODULE_ID);
    const summary = async () =>
      JSON.parse((await plugin.load(summaryId)).slice("export default ".length, -2));
    chrome = await launchChrome(findChromeBinary(), root);
    page = await openCdpPage(chrome.debugPort);
    const diagnostics = collectBrowserDiagnostics(page);
    await navigateCdpPage(page, server.resolvedUrls.local[0]);
    const expectState = async (padding, key = "primary", brand = "blue") => {
      const result = await waitForPageState(
        page,
        (s) =>
          s?.connected &&
          s.key === key &&
          s.binding === s.token &&
          s.padding === padding &&
          s.brand === brand &&
          s.color === "rgb(255, 0, 0)",
      );
      assert.equal(result.token.split(" ").length, 2);
      return result;
    };
    const initial = await expectState("20px");
    write(base, ".base {padding-left:35px}");
    const styled = await expectState("35px");
    assert.equal(initial.origin, styled.origin);
    assert.equal(initial.token, styled.token);
    assert.deepEqual(diagnostics, []);
    // Lose a dependency, create a different binding and observe that the
    // previously published pair remains visible throughout the failure.
    fs.unlinkSync(file(base));
    await waitForValue(summary, (rows) => rows[0]?.decision?.current === false, 5000);
    assert.deepEqual(await expectState("35px"), styled);
    write(base, ".base {padding-left:52px} .alt {padding-left:65px}");
    const recovered = await expectState("52px");
    assert.equal(initial.origin, recovered.origin);
    assert.equal((await summary())[0].decision.current, true);
    captures.length = 0;
    write(entry, compose("alt"));
    const changed = await expectState("65px");
    assert.notEqual(initial.token, changed.token);
    assert.equal(initial.origin, changed.origin);
    assert.deepEqual(captures, [entry, base], "HMR re-ran a provider when loading the new facade");
    write(entry, compose("alt").replace("blue", "green"));
    const value = await expectState("65px", "primary", "green");
    assert.equal(initial.origin, value.origin);
    write(entry, compose("base", "renamed"));
    assert.equal((await expectState("52px", "renamed")).origin, initial.origin);
    write(entry, compose());
    assert.equal((await expectState("52px")).origin, initial.origin);
    // A prior value shall stay visible while the source of that value
    // is broken. A successful repair must update JS and CSS together.
    const palette = "palette.module.css";
    write(palette, ":export {tone:25px}");
    write(
      entry,
      ':import("./palette.module.css"){x:tone} .primary {composes:base from "./base.module.css";color:red;padding-left:x} :export {brand:x}',
    );
    const linked = await expectState("25px", "primary", "25px");
    assert.equal(linked.origin, initial.origin);
    write(palette, ":export {missing:50px}");
    await waitForValue(summary, (rows) => rows[0]?.decision?.current === false, 5000);
    assert.deepEqual(await expectState("25px", "primary", "25px"), linked);
    write(palette, ":export {tone:45px}");
    const fixed = await expectState("45px", "primary", "45px");
    assert.equal(fixed.origin, initial.origin);
    const shared = "shared.css";
    write(shared, "#target{padding-left:64px}");
    write(
      entry,
      '@layer first,last;@import "./shared.css" layer(first) print;@import "./shared.css" layer(last) screen;' +
        compose(),
    );
    const painted = await expectState("52px");
    assert.equal(painted.origin, initial.origin);
    // The unlayered composed class beats normal declarations in a layer.
    // A change to the imported file alone must update the same document.
    write(shared, "#target{padding-left:64px !important}");
    assert.equal((await expectState("64px")).origin, initial.origin);
    write(shared, "#target{padding-left:73px !important}");
    assert.equal((await expectState("73px")).origin, initial.origin);
    // The engine must rediscover a newly created earlier config and
    // start reading the fallback again after the earlier file is removed.
    write(entry, "/* original comment stays unless stripped */" + compose());
    assert.equal((await expectState("52px")).origin, initial.origin);
    const bytes = (await summary())[0].outputBytes;
    write("omena.toml", 'passes = ["comment-strip"]');
    await waitForValue(
      summary,
      (rows) => rows[0]?.decision?.current && rows[0].outputBytes < bytes,
      5000,
    );
    fs.unlinkSync(file("omena.toml"));
    await waitForValue(
      summary,
      (rows) => rows[0]?.decision?.current && rows[0].outputBytes === bytes,
      5000,
    );
    assert.equal((await expectState("52px")).origin, initial.origin);
    process.stdout.write(
      "Linked CSS HMR delete, recovery, token, ICSS, config priority and shape changes ok\n",
    );
  } finally {
    page?.close();
    if (chrome) await stopChrome(chrome);
    await server?.close();
    fs.rmSync(root, { recursive: true, force: true });
  }
}

async function runExamplesTransitiveClosureGate() {
  const examplesRoot = path.join(process.cwd(), "examples");
  const stylePath = path.join(examplesRoot, "src/scenarios/01-basic/Button.module.scss");
  const initialSource = fs.readFileSync(stylePath, "utf8");
  const warnings = [];
  let originalReadFile;
  let server;
  let chrome;
  let page;

  try {
    const chromePath = findChromeBinary();
    if (!chromePath) {
      throw new Error(
        "Chrome/Chromium executable not found. Set CHROME_BIN to run the Vite HMR gate.",
      );
    }
    server = await createServer({
      root: examplesRoot,
      configFile: path.join(examplesRoot, "vite.config.ts"),
      logLevel: "silent",
      server: {
        host: "127.0.0.1",
        port: 0,
      },
    });
    await server.listen();
    const address = server.httpServer.address();
    const url = `http://127.0.0.1:${address.port}/`;

    chrome = await launchChrome(chromePath, examplesRoot);
    page = await openCdpPage(chrome.debugPort);
    const browserDiagnostics = collectBrowserDiagnostics(page);
    await navigateCdpPage(page, url);
    await waitForValue(
      () => evaluate(page, `document.querySelector(".stage section button")?.className ?? null`),
      (value) => typeof value === "string" && BUTTON_TOKEN_SHAPE.test(value),
      10_000,
    );

    const omenaPlugin = server.config.plugins.find(({ name }) => name === "omena-css");
    const hotUpdateHook = omenaPlugin?.handleHotUpdate;
    const handleHotUpdate =
      typeof hotUpdateHook === "function" ? hotUpdateHook : hotUpdateHook?.handler;
    if (typeof handleHotUpdate !== "function") {
      throw new Error("Examples Vite config did not expose the Omena hot-update hook.");
    }
    await server.watcher.unwatch(stylePath);
    originalReadFile = fs.promises.readFile;
    fs.promises.readFile = async (filePath, ...args) =>
      filePath === stylePath
        ? `${initialSource}\n.added {\n  display: block;\n}\n`
        : originalReadFile(filePath, ...args);
    const invalidated = await handleHotUpdate.call(
      {
        addWatchFile() {},
        warn(message) {
          warnings.push(message);
        },
      },
      {
        file: stylePath,
        modules: [...(server.moduleGraph.getModulesByFile(stylePath) ?? [])],
        server,
      },
    );
    const invalidatedIds = (invalidated ?? []).map(({ id }) => id ?? "");
    const requiredImporterSuffixes = [
      "/src/scenarios/01-basic/BasicScenario.tsx",
      "/src/App.tsx",
      "/src/main.tsx",
    ];
    const missingImporters = requiredImporterSuffixes.filter(
      (suffix) => !invalidatedIds.some((id) => id.split("?", 1)[0].endsWith(suffix)),
    );
    if (missingImporters.length > 0) {
      throw new Error(
        `Examples HMR shape change missed transitive importers ${missingImporters.join(", ")}; invalidated=${JSON.stringify(invalidatedIds)}`,
      );
    }
    if (warnings.length > 0 || browserDiagnostics.length > 0) {
      throw new Error(
        `Examples HMR closure emitted diagnostics: ${[...warnings, ...browserDiagnostics].join(" | ")}`,
      );
    }
  } finally {
    if (originalReadFile) fs.promises.readFile = originalReadFile;
    page?.close();
    if (chrome) await stopChrome(chrome);
    await server?.close();
  }
}

function assertTransformIncludes(result, expected, label) {
  if (!result || typeof result.code !== "string") {
    throw new Error(`${label}: expected Vite transform result.`);
  }
  if (!result.code.includes(expected)) {
    throw new Error(
      `${label}: expected transformed module to include ${expected}, got ${result.code}`,
    );
  }
}

function assertSourceMap(result, label) {
  if (!result?.map || result.map.version !== 3) {
    throw new Error(`${label}: expected Source Map V3 payload, got ${JSON.stringify(result?.map)}`);
  }
  const sources = result.map.sources ?? [];
  if (!sources.some((source) => source.endsWith("App.module.scss"))) {
    throw new Error(
      `${label}: expected source map to retain App.module.scss, got ${JSON.stringify(result.map)}`,
    );
  }
}

function findChromeBinary() {
  const candidates = [
    process.env.CHROME_BIN,
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
  ].filter(Boolean);
  return (
    candidates.find((candidate) => fs.existsSync(candidate) && isExecutable(candidate)) ?? null
  );
}

function isExecutable(filePath) {
  try {
    fs.accessSync(filePath, fs.constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

async function launchChrome(chromePath, workspaceRoot) {
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-hmr-chrome-"));
  const chrome = spawn(
    chromePath,
    [
      "--headless=new",
      "--remote-debugging-address=127.0.0.1",
      "--remote-debugging-port=0",
      `--user-data-dir=${userDataDir}`,
      "--disable-background-networking",
      "--disable-dev-shm-usage",
      "--disable-gpu",
      "--disable-setuid-sandbox",
      "--no-sandbox",
      "--no-default-browser-check",
      "--no-first-run",
      "--disable-extensions",
      "about:blank",
    ],
    {
      cwd: workspaceRoot,
      stdio: ["ignore", "ignore", "pipe"],
    },
  );

  try {
    const debugUrl = await waitForChromeDebugUrl(chrome, userDataDir);
    const debugPort = Number(new URL(debugUrl).port);
    return { debugPort, process: chrome, userDataDir };
  } catch (error) {
    await stopChrome({ process: chrome, userDataDir });
    throw error;
  }
}

function waitForChromeDebugUrl(chrome, userDataDir) {
  const activePortPath = path.join(userDataDir, "DevToolsActivePort");

  return new Promise((resolve, reject) => {
    let stderr = "";
    let settled = false;

    const settle = (callback, value) => {
      if (settled) return;
      settled = true;
      clearTimeout(timeout);
      clearInterval(pollActivePort);
      chrome.off("exit", onExit);
      chrome.off("error", onError);
      chrome.stderr.off("data", onStderr);
      callback(value);
    };
    const onError = (error) => settle(reject, error);
    const onExit = (code, signal) => {
      settle(
        reject,
        new Error(
          `Chrome exited before DevTools was ready: code=${code} signal=${signal} stderr=${stderr}`,
        ),
      );
    };
    const onStderr = (chunk) => {
      stderr += chunk;
      const match = /DevTools listening on (ws:\/\/[^\s]+)/.exec(stderr);
      if (match) {
        settle(resolve, match[1]);
      }
    };
    const pollActivePort = setInterval(() => {
      const debugUrl = readChromeActivePortUrl(activePortPath);
      if (debugUrl) {
        settle(resolve, debugUrl);
      }
    }, 100);
    const timeout = setTimeout(() => {
      settle(
        reject,
        new Error(
          `Timed out waiting for Chrome DevTools endpoint. activePortPath=${activePortPath} stderr=${stderr}`,
        ),
      );
    }, 30_000);

    chrome.once("exit", onExit);
    chrome.once("error", onError);
    chrome.stderr.setEncoding("utf8");
    chrome.stderr.on("data", onStderr);
  });
}

function readChromeActivePortUrl(activePortPath) {
  try {
    const [portLine, pathLine] = fs.readFileSync(activePortPath, "utf8").trim().split(/\r?\n/);
    const port = Number(portLine);
    if (!Number.isInteger(port) || port <= 0 || !pathLine) return null;
    if (pathLine.startsWith("ws://")) return pathLine;
    const browserPath = pathLine.startsWith("/") ? pathLine : `/${pathLine}`;
    return `ws://127.0.0.1:${port}${browserPath}`;
  } catch {
    return null;
  }
}

// Keep CDP's resource and exception streams scoped to one server. Closing
// only the WebSocket leaves the previous Vite client and its retries alive.
async function withConsumerPage(debugPort, label, exercise) {
  const page = await openCdpPage(debugPort);
  const diagnostics = collectBrowserDiagnostics(page);
  try {
    await exercise(page, diagnostics);
    // Flush pending protocol events before the origin is torn down.
    await evaluate(page, "document.readyState");
    assert.deepEqual(diagnostics, [], label);
  } finally {
    try {
      const response = await fetch(`http://127.0.0.1:${debugPort}/json/close/${page.targetId}`);
      assert.ok(response.ok, `Failed to close Chrome target for ${label}: ${response.status}`);
    } finally {
      page.close();
    }
  }
}

async function openCdpPage(debugPort) {
  const response = await fetch(
    `http://127.0.0.1:${debugPort}/json/new?${encodeURIComponent("about:blank")}`,
    {
      method: "PUT",
    },
  );
  if (!response.ok) {
    throw new Error(`Failed to create Chrome target: ${response.status} ${await response.text()}`);
  }
  const target = await response.json();
  const page = await CdpConnection.open(target.webSocketDebuggerUrl);
  page.targetId = target.id;
  await page.send("Runtime.enable");
  await page.send("Page.enable");
  return page;
}

async function navigateCdpPage(page, url) {
  const loaded = waitForCdpEvent(page, "Page.loadEventFired", 10_000);
  await page.send("Page.navigate", { url });
  await loaded;
}

function collectBrowserDiagnostics(page) {
  const diagnostics = [];
  page.on("Runtime.exceptionThrown", (event) => {
    const details = event.exceptionDetails;
    diagnostics.push(
      details?.exception?.description ??
        [details?.text, details?.url, details?.lineNumber]
          .filter((value) => value != null)
          .join(" ") ??
        JSON.stringify(details),
    );
  });
  page.on("Runtime.consoleAPICalled", (event) => {
    const type = event.type ?? "log";
    if (!["error", "warning"].includes(type)) return;
    const text = (event.args ?? []).map((arg) => arg.value ?? arg.description ?? "").join(" ");
    if (text.includes("favicon.ico")) return;
    diagnostics.push(`${type}: ${text}`);
  });
  page.on("Log.entryAdded", (event) => {
    if (event.entry?.level === "error") {
      if (event.entry.text.includes("favicon.ico")) return;
      if (
        event.entry.text ===
        "Failed to load resource: the server responded with a status of 404 (Not Found)"
      ) {
        return;
      }
      diagnostics.push(event.entry.text);
    }
  });
  page.on("Network.responseReceived", (event) => {
    const status = event.response?.status ?? 0;
    const url = event.response?.url ?? "";
    if (status >= 400 && !url.endsWith("/favicon.ico")) {
      diagnostics.push(`${status} ${url}`);
    }
  });
  page.send("Log.enable").catch((error) => {
    diagnostics.push(`Log.enable failed: ${error.message}`);
  });
  page.send("Network.enable").catch((error) => {
    diagnostics.push(`Network.enable failed: ${error.message}`);
  });
  return diagnostics;
}

async function waitForPageState(page, predicate, timeoutMs = 8_000) {
  return waitForValue(
    async () =>
      evaluate(
        page,
        `(() => {
          if (!window.__readOmenaViteState) return null;
          return window.__readOmenaViteState();
        })()`,
      ),
    predicate,
    timeoutMs,
  );
}

async function waitForValue(read, predicate, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  let lastValue;
  while (Date.now() < deadline) {
    lastValue = await read();
    if (predicate(lastValue)) return lastValue;
    await delay(100);
  }
  throw new Error(`Timed out waiting for browser state. Last value: ${JSON.stringify(lastValue)}`);
}

async function evaluate(page, expression) {
  const response = await page.send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
    userGesture: true,
  });
  if (response.exceptionDetails) {
    throw new Error(`Browser evaluation failed: ${JSON.stringify(response.exceptionDetails)}`);
  }
  return response.result?.value;
}

function waitForCdpEvent(connection, eventName, timeoutMs) {
  return new Promise((resolve, reject) => {
    const timeout = setTimeout(() => {
      cleanup();
      reject(new Error(`Timed out waiting for CDP event ${eventName}.`));
    }, timeoutMs);
    const cleanup = connection.on(eventName, (event) => {
      clearTimeout(timeout);
      cleanup();
      resolve(event);
    });
  });
}

async function stopChrome({ process: chrome, userDataDir }) {
  if (chrome.pid && chrome.exitCode === null && chrome.signalCode === null) {
    // Install the observer before signalling. A kill request is not an exit.
    await new Promise((resolve) => {
      const timer = setTimeout(() => chrome.kill("SIGKILL"), 2_000);
      chrome.once("exit", () => {
        clearTimeout(timer);
        resolve();
      });
      chrome.kill("SIGTERM");
    });
  }
  // Cache helpers may finish renaming a file just after the parent exits.
  // Retry only disposal of this launch's private profile, never the gate.
  await fs.promises.rm(userDataDir, {
    recursive: true,
    force: true,
    maxRetries: 5,
    retryDelay: 80,
  });
}

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

class CdpConnection {
  static async open(url) {
    const socket = new WebSocket(url);
    const connection = new CdpConnection(socket);
    await new Promise((resolve, reject) => {
      const timeout = setTimeout(
        () => reject(new Error(`Timed out connecting to ${url}.`)),
        10_000,
      );
      socket.addEventListener("open", () => {
        clearTimeout(timeout);
        resolve();
      });
      socket.addEventListener("error", (event) => {
        clearTimeout(timeout);
        reject(new Error(`CDP websocket error: ${event.message ?? "unknown"}`));
      });
    });
    return connection;
  }

  constructor(socket) {
    this.socket = socket;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    this.socket.addEventListener("message", (event) => this.handleMessage(event.data));
    this.socket.addEventListener("close", () => {
      for (const { reject } of this.pending.values()) {
        reject(new Error("CDP websocket closed."));
      }
      this.pending.clear();
    });
  }

  send(method, params = {}) {
    const id = this.nextId++;
    const payload = JSON.stringify({ id, method, params });
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.socket.send(payload);
    });
  }

  on(eventName, listener) {
    const listeners = this.listeners.get(eventName) ?? new Set();
    listeners.add(listener);
    this.listeners.set(eventName, listeners);
    return () => listeners.delete(listener);
  }

  close() {
    this.socket.close();
  }

  handleMessage(data) {
    const message = JSON.parse(data);
    if (message.id) {
      const pending = this.pending.get(message.id);
      if (!pending) return;
      this.pending.delete(message.id);
      if (message.error) {
        pending.reject(
          new Error(`${message.error.message}: ${JSON.stringify(message.error.data)}`),
        );
      } else {
        pending.resolve(message.result ?? {});
      }
      return;
    }

    const listeners = this.listeners.get(message.method);
    if (!listeners) return;
    for (const listener of listeners) {
      listener(message.params ?? {});
    }
  }
}

if (import.meta.main) await main();
