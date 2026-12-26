import type { composeOmenaSourceMaps } from "../../../packages/css-build-adapter";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { afterEach, describe, expect, it } from "vitest";

type OmenaBuildState = {
  readonly cache: Map<string, unknown>;
  readonly generations: Map<string, number>;
  readonly cacheMetrics: {
    readonly hits: number;
    readonly misses: number;
    readonly bypasses: number;
    readonly builds: number;
  };
};

type CacheEntry = {
  readonly buildSnapshotDigest?: string | null;
  readonly cacheBypassReason?: string | null;
  readonly output: {
    readonly code: string;
  };
};

type BuildSource = {
  readonly stylePath: string;
  readonly styleSource: string;
};

type AdapterExports = {
  readonly composeOmenaSourceMaps: typeof composeOmenaSourceMaps;
  readonly MINIFY_PASS_IDS: readonly string[];
  readonly createOmenaBuildState: (options?: Record<string, unknown>) => OmenaBuildState;
  readonly resolveEffectiveOptions: (
    options: Record<string, unknown>,
    state: OmenaBuildState,
  ) => Promise<Record<string, unknown>>;
  readonly resolveOmenaSourceContentDigest: (
    filePath: string,
    source: string,
    options: Record<string, unknown>,
    state: OmenaBuildState,
  ) => Promise<string | null>;
  readonly rebuildAndCache: (
    filePath: string,
    source: string,
    options: Record<string, unknown>,
    state: OmenaBuildState,
  ) => Promise<{
    readonly code: string;
    readonly map: unknown;
    readonly classExports?: Readonly<Record<string, string>>;
    readonly valueExports?: Readonly<Record<string, string>>;
    readonly runtimeNamedExports?: readonly unknown[];
    readonly namedExports?: readonly {
      readonly exportedName: string;
      readonly kind: "class" | "value";
      readonly value: string;
    }[];
    readonly moduleInterface?: { readonly diagnostics: readonly { readonly code: string }[] };
    readonly summary?: {
      readonly perPassProvenance?: readonly unknown[];
      readonly executionScope?: unknown;
      readonly sourceMapV3?: unknown;
    };
  }>;
};

const require = createRequire(import.meta.url);
const {
  composeOmenaSourceMaps: join,
  MINIFY_PASS_IDS,
  createOmenaBuildState,
  rebuildAndCache,
  resolveEffectiveOptions,
  resolveOmenaSourceContentDigest,
} = require("../../../packages/css-build-adapter/index.cjs") as AdapterExports;

const tempRoots: string[] = [];
const SEMANTIC_MINIFY_PASS_IDS = JSON.parse(
  fs.readFileSync(
    path.join(process.cwd(), "packages/css-build-adapter/semantic-minify-pass-ids.json"),
    "utf8",
  ),
) as readonly string[];

function bundlerHostMock(
  classExports: Readonly<Record<string, string>>,
  valueExports: Readonly<Record<string, string>> = {},
) {
  return {
    buildSnapshotIdentity: buildSnapshotIdentityMock,
    bundlerHostCapabilitiesJson: () =>
      JSON.stringify({
        protocolVersion: "0",
        capabilities: [
          "semanticClassExports",
          "typedExportNamespaces",
          "namedExports",
          "composesEdges",
        ],
      }),
    resolveCssModuleForBundlerHostJson: (requestJson: string) => {
      const request = JSON.parse(requestJson) as { snapshotId: unknown; stylePath: string };
      return JSON.stringify({
        snapshotId: request.snapshotId,
        protocolVersion: "0",
        moduleId: request.stylePath,
        classExports,
        valueExports,
        namedExports: [
          ...Object.entries(classExports).map(([exportedName, value]) => ({
            exportedName,
            kind: "class",
            value,
          })),
          ...Object.entries(valueExports).map(([exportedName, value]) => ({
            exportedName,
            kind: "value",
            value,
          })),
        ],
        typescriptDeclaration:
          "declare const styles: Readonly<Record<string, string>>;\nexport default styles;\n",
        composesEdges: [],
        diagnostics: Object.keys(classExports)
          .filter((name) => Object.hasOwn(valueExports, name))
          .map((name) => ({
            code: "exportNamespaceCollision",
            message: `${name} is exported by both namespaces`,
            sourceAnchors: [],
          })),
        ready: true,
      });
    },
  };
}

function buildSnapshotIdentityMock(input: unknown) {
  return {
    schemaVersion: "0",
    product: "omena-query.build-snapshot-digest",
    contentHashAlgorithm: "blake3",
    digest: `blake3:test-${JSON.stringify(input)}`,
  };
}

function closedWorldEvidence(stylePath: string) {
  return {
    closedWorldOutcome: { status: "closed", bundle: {} },
    closedWorldDecisionParity: {
      legacyOpenDecision: false,
      typedOutcomeOpen: false,
      equivalent: true,
    },
    evidence: {
      schemaVersion: "0",
      product: "omena-query.bundle-evidence",
      stylePath,
      outcomeStatus: "closed",
      reachability: null,
      gates: [{ name: "closedWorldAdmission", passed: true }],
      blockers: [],
      interfaceHashes: [],
      sourcePrecision: null,
    },
  };
}

afterEach(() => {
  for (const root of tempRoots.splice(0)) {
    fs.rmSync(root, { force: true, recursive: true });
  }
});

describe("@omena/css-build-adapter", () => {
  it("joins each input only once and does not translate a stale or split UTF-16 position", () => {
    const a = path.resolve("card.module.scss");
    const b = path.resolve("icons.module.scss");
    const plain = (name: string, code: string, mappings: string) => ({
      version: 3 as const,
      sources: [name],
      sourcesContent: [code],
      mappings,
      names: [],
    });
    const A = { id: a, code: "compiled card", map: plain(b, "🍎icon", "AAAE") };
    const B = { id: b, code: "compiled icon", map: plain(a, "card", "AAAA") };
    const out = {
      version: 3 as const,
      sources: [a, b],
      sourcesContent: [A.code, B.code],
      mappings: "AAAA;ACAA",
      names: [],
    };
    // a -> original b must survive a second stage which also generated b.
    expect(join(out, [A, B])).toMatchObject({
      sources: [b, a],
      sourcesContent: ["🍎icon", "card"],
      x_omenaComposedSegments: 2,
    });
    expect(join(out, [B, A])).toEqual(join(out, [A, B]));
    expect(join(out, [{ ...A, code: "other revision" }, B])).toBeNull();
    expect(join(out, [A, A])).toBeNull();
    expect(join(out, [{ ...A, map: plain(b, "🍎icon", "AAAC") }, B])).toMatchObject({
      sources: [a],
      sourcesContent: ["card"],
      x_omenaUnmappedSegments: 1,
      x_omenaComposedSegments: 1,
    });
    expect(join(out, [{ ...A, map: plain(b, "🍎icon", ";AAAA") }, B])).toMatchObject({
      sources: [a],
      x_omenaComposedSegments: 1,
      x_omenaUnmappedSegments: 1,
    });
    expect(join(out, [A, { ...B, map: plain(b, "different origin", "AAAA") }])).toBeNull();
    expect(join(plain(b, B.code, "AAAA"), [A])).toBeNull();
    expect(join(plain(a, A.code, "AAAA"), [{ ...A, map: plain(b, "🍎icon", "!") }])).toBeNull();
  });

  it("keeps one digest-gated adapter cache identity", () => {
    const adapterSource = fs.readFileSync(
      path.join(process.cwd(), "packages/css-build-adapter/index.cjs"),
      "utf8",
    );
    const rebuildBody = adapterSource.match(
      /async function rebuildAndCache[\s\S]*?(?=\nasync function runOmenaBuild)/u,
    )?.[0];

    expect(adapterSource.match(/\bcache:\s*new Map\(/gu)).toHaveLength(1);
    expect(adapterSource.match(/state\.cache\.set\(/gu)).toHaveLength(1);
    expect(adapterSource).not.toContain("buildCacheKey");
    expect(adapterSource).not.toContain("cacheKey");
    expect(rebuildBody).toContain("cached?.buildSnapshotDigest");
    expect(rebuildBody!.indexOf("resolveBuildSnapshotIdentity")).toBeLessThan(
      rebuildBody!.indexOf("state.cache.get"),
    );

    const nativeSource = fs.readFileSync(
      path.join(process.cwd(), "rust/crates/omena-query/src/build_snapshot.rs"),
      "utf8",
    );
    expect(nativeSource).toContain("compute_omena_sif_leaf_hash_v1");
    expect(nativeSource).toContain("write_omena_canonical_json_bytes_v1");
    expect(nativeSource).toContain("omena_resolver_style_identity_generation()");
    expect(nativeSource).toContain("target_data_snapshot_id: target_plan.target_data_snapshot_id");
    expect(nativeSource).toContain('env!("CARGO_PKG_VERSION")');
    expect(nativeSource).toContain("pass_plan_digest");
  });

  it("keeps public minify presets pinned to the semantic profile authority", () => {
    expect(MINIFY_PASS_IDS).toEqual(SEMANTIC_MINIFY_PASS_IDS);

    const benchmarkScript = fs.readFileSync(
      path.join(process.cwd(), "scripts/benchmark-omena-vite-productization.mjs"),
      "utf8",
    );
    expect(benchmarkScript).toContain("packages/css-build-adapter/index.cjs");
    expect(benchmarkScript).not.toContain("const MINIFY_PASS_IDS = [");

    const napiSource = fs.readFileSync(
      path.join(process.cwd(), "rust/crates/omena-napi/src/lib.rs"),
      "utf8",
    );
    const minifyPresetFunction = napiSource.match(
      /fn minify_pass_ids\(\) -> Vec<String> \{([\s\S]*?)\n\}/,
    );
    expect(minifyPresetFunction?.[1]).toContain("semantic_omena_query_minify_build_profile()");
    expect(minifyPresetFunction?.[1]).not.toContain('"print-css"');
  });

  it("derives bundle pass ids from the engine planner", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-bundle-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.scss");
    const source = '@use "./tokens";\n.button { color: tokens.$brand; }';
    const buildCalls: unknown[][] = [];
    const bundleCalls: unknown[][] = [];
    const plannerCalls: unknown[][] = [];
    const engine = {
      ...bundlerHostMock({ button: "_button_0" }),
      summarizeTransformBundleFromSourceJson: (...args: unknown[]) => {
        plannerCalls.push(args);
        return JSON.stringify({
          plannedPassIds: ["planner-import-inline", "planner-scss-evaluate"],
        });
      },
      buildStyleSourcesWithContextJson: (...args: unknown[]) => {
        buildCalls.push(args);
        return JSON.stringify({
          execution: {
            outputCss: ".button{color:blue}",
            executedPassIds: args[2],
          },
          sourceMapV3: { version: 3, sources: [stylePath], names: [], mappings: "AAAA" },
        });
      },
      bundleStyleSourcesWithContextJson: (...args: unknown[]) => {
        bundleCalls.push(args);
        return JSON.stringify({
          schemaVersion: "0",
          product: "omena-query.bundle-artifact",
          stylePath,
          outputCss: ".button{color:blue}",
          bundle: {
            product: "omena-transform-bundle.source",
            plannedPassIds: ["planner-import-inline", "planner-scss-evaluate"],
          },
          sourceMapV3: { version: 3, sources: [stylePath], names: [], mappings: "AAAA" },
          codeSplitOutputs: [],
          assetRewrites: [],
          perPassProvenance: [{ passId: "planner-import-inline", status: "applied" }],
          executionScope: null,
          execution: {
            outputCss: ".button{color:blue}",
            executedPassIds: args[2],
            outcomes: [{ passId: "planner-import-inline", status: "applied" }],
          },
          readySurfaces: ["bundleOperationFacade"],
          ...closedWorldEvidence(stylePath),
        });
      },
    };
    const state = createOmenaBuildState({ cwd: root });

    await expect(
      rebuildAndCache(
        stylePath,
        source,
        {
          cwd: root,
          configFile: false,
          engine,
          bundle: true,
          passes: ["comment-strip"],
        },
        state,
      ),
    ).resolves.toMatchObject({
      code: ".button{color:blue}",
      summary: {
        product: "omena-query.bundle-artifact",
        perPassProvenance: [{ passId: "planner-import-inline", status: "applied" }],
        executionScope: null,
      },
    });

    expect(plannerCalls).toEqual([[source, stylePath]]);
    expect(buildCalls).toEqual([]);
    expect(bundleCalls[0]?.[2]).toEqual([
      "comment-strip",
      "planner-import-inline",
      "planner-scss-evaluate",
    ]);
    expect(JSON.parse(bundleCalls[0]?.[3] as string)).toMatchObject({
      classNameRewrites: [{ originalName: "button", rewrittenName: "_button_0" }],
    });
    expect(bundleCalls[0]?.[5]).toEqual([stylePath]);
  });

  it("binds bundle defaults to linked emission and exposes legacy only by name", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-emission-default-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const source = ".button { color: red; }";
    const calls: Array<{ readonly surface: string; readonly argumentCount?: number }> = [];
    const artifact = (emissionPath: "linkedOrder" | "importInlineLegacy") =>
      JSON.stringify({
        schemaVersion: "0",
        product: "omena-query.bundle-artifact",
        stylePath,
        emissionPath,
        outputCss: ".button{color:red}",
        bundle: { product: "omena-transform-bundle.source", plannedPassIds: [] },
        sourceMapV3: { version: 3, sources: [stylePath], names: [], mappings: "AAAA" },
        codeSplitOutputs: [],
        assetRewrites: [],
        perPassProvenance: [],
        execution: { outputCss: ".button{color:red}", executedPassIds: [], outcomes: [] },
        readySurfaces: ["bundleOperationFacade"],
        ...closedWorldEvidence(stylePath),
      });
    const engine = {
      ...bundlerHostMock({ button: "_button_0" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: () =>
        JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } }),
      bundleStyleSourcesWithContextJson: (...args: unknown[]) => {
        calls.push({ surface: "default", argumentCount: args.length });
        return artifact("linkedOrder");
      },
      bundleStyleSourcesLegacyWithContextJson: () => {
        calls.push({ surface: "legacy" });
        return artifact("importInlineLegacy");
      },
    };

    const defaultOutput = await rebuildAndCache(
      stylePath,
      source,
      { cwd: root, configFile: false, engine, bundle: true },
      createOmenaBuildState({ cwd: root }),
    );
    const legacyOutput = await rebuildAndCache(
      stylePath,
      source,
      { cwd: root, configFile: false, engine, bundle: true, legacyEmission: true },
      createOmenaBuildState({ cwd: root }),
    );

    expect(defaultOutput.summary).toMatchObject({ emissionPath: "linkedOrder" });
    expect(legacyOutput.summary).toMatchObject({ emissionPath: "importInlineLegacy" });
    expect(calls).toEqual([{ surface: "default", argumentCount: 6 }, { surface: "legacy" }]);
  });

  it("invalidates cached bundle bytes when the emission mode flips", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-emission-cache-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const source = ".button { color: red; }";
    const linkedCss = ".linked{order:2}";
    const legacyCss = ".legacy{order:1}";
    const calls: string[] = [];
    const artifact = (emissionPath: "linkedOrder" | "importInlineLegacy", outputCss: string) =>
      JSON.stringify({
        schemaVersion: "0",
        product: "omena-query.bundle-artifact",
        stylePath,
        emissionPath,
        outputCss,
        bundle: { product: "omena-transform-bundle.source", plannedPassIds: [] },
        sourceMapV3: null,
        codeSplitOutputs: [],
        assetRewrites: [],
        perPassProvenance: [],
        execution: { outputCss, executedPassIds: [], outcomes: [] },
        readySurfaces: ["bundleOperationFacade"],
        ...closedWorldEvidence(stylePath),
      });
    const engine = {
      buildSnapshotIdentity: buildSnapshotIdentityMock,
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: () =>
        JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } }),
      bundleStyleSourcesWithContextJson: () => {
        calls.push("default");
        return artifact("linkedOrder", linkedCss);
      },
      bundleStyleSourcesLegacyWithContextJson: () => {
        calls.push("legacy");
        return artifact("importInlineLegacy", legacyCss);
      },
    };
    const baseOptions = {
      cwd: root,
      configFile: false,
      engine,
      bundle: true,
      moduleInterface: false,
      sourceMap: false,
    };
    const state = createOmenaBuildState({ cwd: root });

    const firstLegacy = await rebuildAndCache(
      stylePath,
      source,
      { ...baseOptions, legacyEmission: true },
      state,
    );
    const linkedDefault = await rebuildAndCache(stylePath, source, baseOptions, state);
    const secondLegacy = await rebuildAndCache(
      stylePath,
      source,
      { ...baseOptions, legacyEmission: true },
      state,
    );

    expect(firstLegacy.code).toBe(legacyCss);
    expect(linkedDefault.code).toBe(linkedCss);
    expect(secondLegacy.code).toBe(legacyCss);
    expect(calls).toEqual(["legacy", "default", "legacy"]);
    expect(state.cacheMetrics).toMatchObject({ hits: 0, misses: 3, bypasses: 0, builds: 3 });
  });

  it("refuses to guess a local token from a joined legacy value, even with an override", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-joined-class-"));
    tempRoots.push(root);
    const engine = {
      ...bundlerHostMock({ button: "base local" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: () => {
        throw new Error("must not run");
      },
    };
    for (const context of [
      undefined,
      { classNameRewrites: [{ originalName: "button", rewrittenName: "custom" }] },
    ]) {
      await expect(
        rebuildAndCache(
          path.join(root, "Button.module.css"),
          ".button{}",
          { cwd: root, configFile: false, engine, context },
          createOmenaBuildState({ cwd: root }),
        ),
      ).rejects.toThrow("structured module projection");
    }
  });

  it("preserves a V0 projection and refuses an override it cannot verify", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-interface-token-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const source = ".button { color: red; }";
    const observedContexts: unknown[] = [];
    const engine = {
      ...bundlerHostMock({ button: "_Ab1cdE_button _Zy9xW8_base" }),
      bundlerHostCapabilitiesJson: () =>
        JSON.stringify({
          protocolVersion: "0",
          capabilities: [
            "semanticClassExports",
            "typedExportNamespaces",
            "namedExports",
            "composesEdges",
            "moduleProjection",
            "emitModuleCss",
          ],
        }),
      resolveCssModuleForBundlerHostJson: (requestJson: string) => {
        const base = JSON.parse(
          bundlerHostMock({
            button: "_Ab1cdE_button _Zy9xW8_base",
          }).resolveCssModuleForBundlerHostJson(requestJson),
        );
        return JSON.stringify({
          ...base,
          moduleProjection: {
            view: "runtime",
            bindings: [
              {
                name: "button",
                canonicalName: "button",
                kind: "class",
                namedExport: "button",
                origins: [],
              },
            ],
            declarationSpans: [],
            emissions: [
              {
                exportedName: "button",
                local: { moduleId: stylePath, className: "button", token: "_Ab1cdE_button" },
                composed: [
                  {
                    moduleId: path.join(root, "Base.module.css"),
                    className: "base",
                    token: "_Zy9xW8_base",
                  },
                ],
              },
            ],
          },
        });
      },
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: (
        _targetPath: string,
        _sourcesJson: string,
        _passIds: string[],
        contextJson: string,
      ) => {
        const context = JSON.parse(contextJson) as {
          classNameRewrites: readonly { rewrittenName: string }[];
        };
        observedContexts.push(context);
        return JSON.stringify({
          execution: {
            outputCss: `.${context.classNameRewrites[0]?.rewrittenName}{color:red}`,
            executedPassIds: [],
          },
        });
      },
    };

    await expect(
      rebuildAndCache(
        stylePath,
        source,
        {
          cwd: root,
          configFile: false,
          engine,
          context: {
            classNameRewrites: [{ originalName: "button", rewrittenName: "_Cd2efG_button" }],
          },
        },
        createOmenaBuildState({ cwd: root }),
      ),
    ).rejects.toThrow("paired module build");
    expect(observedContexts).toEqual([]);
    await expect(
      rebuildAndCache(
        stylePath,
        source,
        { cwd: root, configFile: false, engine },
        createOmenaBuildState({ cwd: root }),
      ),
    ).resolves.toMatchObject({
      code: "._Ab1cdE_button{color:red}",
      classExports: { button: "_Ab1cdE_button _Zy9xW8_base" },
    });
    expect(observedContexts).toEqual([
      {
        emitModuleCss: true,
        classNameRewrites: [{ originalName: "button", rewrittenName: "_Ab1cdE_button" }],
      },
    ]);
  });

  it("keeps same-named class and value exports separate from class rewrites", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-export-families-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const source = ":export { button: #0af; } .button { color: red; }";
    const observedContexts: unknown[] = [];
    const engine = {
      ...bundlerHostMock({ button: "_Ab1cdE_button" }, { button: "#0af" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: (
        _targetPath: string,
        _sourcesJson: string,
        _passIds: string[],
        contextJson: string,
      ) => {
        observedContexts.push(JSON.parse(contextJson));
        return JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } });
      },
    };

    const output = await rebuildAndCache(
      stylePath,
      source,
      { cwd: root, configFile: false, engine },
      createOmenaBuildState({ cwd: root }),
    );

    expect(output.classExports).toEqual({ button: "_Ab1cdE_button" });
    expect(output.valueExports).toEqual({ button: "#0af" });
    expect(output.runtimeNamedExports).toEqual([]);
    expect(output.namedExports).toEqual([
      { exportedName: "button", kind: "class", value: "_Ab1cdE_button" },
      { exportedName: "button", kind: "value", value: "#0af" },
    ]);
    expect(output.moduleInterface?.diagnostics).toEqual([
      expect.objectContaining({ code: "exportNamespaceCollision" }),
    ]);
    expect(observedContexts).toEqual([
      { classNameRewrites: [{ originalName: "button", rewrittenName: "_Ab1cdE_button" }] },
    ]);
  });

  it("rejects open bundle outcomes without returning partial CSS", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-open-bundle-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const source = ".button { color: red; }";
    const engine = {
      ...bundlerHostMock({ button: "_button_0" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: () =>
        JSON.stringify({ execution: { outputCss: "", executedPassIds: [] } }),
      bundleStyleSourcesWithContextJson: () =>
        JSON.stringify({
          schemaVersion: "0",
          product: "omena-query.bundle-artifact",
          stylePath,
          outputCss: "._button_0{color:red}",
          execution: { outputCss: "._button_0{color:red}", executedPassIds: [] },
          closedWorldOutcome: {
            status: "open",
            blockers: [
              {
                kind: "missingDependency",
                sourcePath: stylePath,
                importSource: "./Missing.module.css",
              },
            ],
          },
          closedWorldDecisionParity: {
            legacyOpenDecision: true,
            typedOutcomeOpen: true,
            equivalent: true,
          },
          evidence: {
            schemaVersion: "0",
            product: "omena-query.bundle-evidence",
            stylePath,
            outcomeStatus: "open",
            gates: [{ name: "closedWorldAdmission", passed: false }],
            blockers: [
              {
                kind: "missingDependency",
                sourcePath: stylePath,
                importSource: "./Missing.module.css",
              },
            ],
          },
        }),
    };

    await expect(
      rebuildAndCache(
        stylePath,
        source,
        { cwd: root, configFile: false, engine, bundle: true },
        createOmenaBuildState({ cwd: root }),
      ),
    ).rejects.toThrow(/closed-world bundle admission failed with typed blockers/u);
  });

  it("loads TOML build sections into effective adapter options", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-config-"));
    tempRoots.push(root);
    fs.writeFileSync(
      path.join(root, "omena.config.toml"),
      `
[build]
minify = true
source-map = false

[build.target-options]
enable-media-static-eval = true
`,
    );
    const state = createOmenaBuildState({ cwd: root });

    await expect(resolveEffectiveOptions({ cwd: root }, state)).resolves.toMatchObject({
      minify: true,
      sourceMap: false,
      targetOptions: {
        enableMediaStaticEval: true,
      },
    });
  });

  it("prefers canonical unified config while preserving legacy build-table semantics", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-unified-config-"));
    tempRoots.push(root);
    fs.writeFileSync(
      path.join(root, "omena.toml"),
      `
[workspace]
roots = ["packages/*"]

[lint]
profile = "recommended"

[build]
minify = true
source-map = true
`,
    );
    fs.writeFileSync(
      path.join(root, "omena.config.json"),
      JSON.stringify({ build: { minify: false, sourceMap: false } }),
    );

    const state = createOmenaBuildState({ cwd: root });
    await expect(resolveEffectiveOptions({ cwd: root }, state)).resolves.toMatchObject({
      minify: true,
      sourceMap: true,
    });
  });

  it("loads unified JSON build tables and keeps explicit options authoritative", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-unified-json-"));
    tempRoots.push(root);
    fs.writeFileSync(
      path.join(root, "omena.config.json"),
      JSON.stringify({
        lint: { profile: "recommended" },
        build: { minify: true, sourceMap: true },
      }),
    );

    const state = createOmenaBuildState({ cwd: root });
    await expect(
      resolveEffectiveOptions({ cwd: root, minify: false }, state),
    ).resolves.toMatchObject({ minify: false, sourceMap: true });
  });

  it("exposes typed bundle artifacts in the adapter declarations", () => {
    const declaration = fs.readFileSync(
      path.join(process.cwd(), "packages/css-build-adapter/index.d.ts"),
      "utf8",
    );

    expect(declaration).toContain("export interface OmenaBundleArtifactV0");
    expect(declaration).toContain("readonly perPassProvenance");
    expect(declaration).toContain(
      "readonly executionScope: OmenaBundleExecutionScopeEvidenceV0 | null",
    );
    expect(declaration).toContain("readonly sourceMapV3: OmenaSourceMapV3V0");
    expect(declaration).toContain("readonly summary: OmenaBundleWithEvidenceV0");
    expect(declaration).not.toContain("readonly summary: Record<string, unknown>");
    expect(declaration).not.toContain("readonly map: Record<string, unknown>");
  });

  it("keeps the latest Vite watcher generation in cache when earlier builds resolve last", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.scss");
    const state = createOmenaBuildState({ cwd: root });
    const releaseRedBuild = deferred<void>();
    const completedBuilds: string[] = [];
    const engine = {
      ...bundlerHostMock({ button: "_button_0" }),
      summarizeTransformBundleFromSourceJson: () =>
        JSON.stringify({ plannedPassIds: ["class-name-rewrite"] }),
      buildStyleSourcesWithContextJson: async (_targetPath: string, sourcesJson: string) => {
        const [source] = JSON.parse(sourcesJson) as BuildSource[];
        const color = source.styleSource.includes("red") ? "red" : "blue";
        if (color === "red") await releaseRedBuild.promise;
        completedBuilds.push(color);
        return JSON.stringify({
          execution: {
            outputCss: `.button{color:${color}}`,
            executedPassIds: ["comment-strip"],
          },
          sourceMapV3: { version: 3, sources: [source.stylePath], names: [], mappings: "AAAA" },
        });
      },
    };
    const options = {
      cwd: root,
      configFile: false,
      engine,
      passes: ["comment-strip"],
    };

    const redBuild = rebuildAndCache(stylePath, ".button { color: red; }", options, state);
    const blueBuild = rebuildAndCache(stylePath, ".button { color: blue; }", options, state);
    await expect(blueBuild).resolves.toMatchObject({ code: ".button{color:blue}" });

    releaseRedBuild.resolve();
    await expect(redBuild).resolves.toMatchObject({ code: ".button{color:red}" });

    const cacheEntry = state.cache.get(stylePath) as CacheEntry | undefined;
    expect(completedBuilds).toEqual(["blue", "red"]);
    expect(state.generations.get(stylePath)).toBe(2);
    expect(cacheEntry?.output.code).toBe(".button{color:blue}");
  });

  it("invalidates a cached build when an additional style source changes at the same path and mtime", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-source-identity-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "App.module.css");
    const dependencyPath = path.join(root, "tokens.module.css");
    const source = '@import "./tokens.module.css";\n.button { color: var(--brand); }';
    const fixedTimestamp = new Date("2026-01-02T03:04:05.000Z");
    const buildInputs: BuildSource[][] = [];
    const engine = {
      buildSnapshotIdentity: buildSnapshotIdentityMock,
      buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
        const sources = JSON.parse(sourcesJson) as BuildSource[];
        buildInputs.push(sources);
        return JSON.stringify({
          execution: {
            outputCss: sources.map(({ styleSource }) => styleSource).join("\n"),
            executedPassIds: [],
          },
        });
      },
    };
    const options = {
      cwd: root,
      configFile: false,
      engine,
      moduleInterface: false,
      sourceMap: false,
      sources: [dependencyPath],
    };
    const state = createOmenaBuildState({ cwd: root });

    fs.writeFileSync(stylePath, source);
    fs.writeFileSync(dependencyPath, ":root { --brand: red; }");
    fs.utimesSync(dependencyPath, fixedTimestamp, fixedTimestamp);
    const first = await rebuildAndCache(stylePath, source, options, state);

    fs.writeFileSync(dependencyPath, ":root { --brand: blue; }");
    fs.utimesSync(dependencyPath, fixedTimestamp, fixedTimestamp);
    const second = await rebuildAndCache(stylePath, source, options, state);
    const unchanged = await rebuildAndCache(stylePath, source, options, state);

    expect(fs.statSync(dependencyPath).mtimeMs).toBe(fixedTimestamp.getTime());
    expect(first.code).toContain("--brand: red");
    expect(second.code).toContain("--brand: blue");
    expect(unchanged.code).toBe(second.code);
    expect(buildInputs).toHaveLength(2);
    expect(state.cacheMetrics).toMatchObject({ hits: 1, misses: 2, bypasses: 0, builds: 2 });
  });

  it("invalidates a cached build when a package manifest changes at the same path and mtime", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-manifest-identity-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "App.module.css");
    const manifestPath = path.join(root, "node_modules/@design/tokens/package.json");
    const source = '@import "@design/tokens/theme";';
    const fixedTimestamp = new Date("2026-01-02T03:04:05.000Z");
    const buildManifests: string[][] = [];
    const engine = {
      buildSnapshotIdentity: buildSnapshotIdentityMock,
      buildStyleSourcesWithContextJson: (
        _targetPath: string,
        _sourcesJson: string,
        _passIds: string[],
        _contextJson: string,
        packageManifestsJson: string,
      ) => {
        const manifests = JSON.parse(packageManifestsJson) as Array<{
          readonly packageJsonSource: string;
        }>;
        buildManifests.push(manifests.map(({ packageJsonSource }) => packageJsonSource));
        const exportTarget = JSON.parse(manifests[0]!.packageJsonSource).exports["./theme"].style;
        return JSON.stringify({
          execution: { outputCss: exportTarget, executedPassIds: [] },
        });
      },
    };
    const options = {
      cwd: root,
      configFile: false,
      engine,
      moduleInterface: false,
      packageManifests: [manifestPath],
      sourceMap: false,
    };
    const state = createOmenaBuildState({ cwd: root });

    fs.mkdirSync(path.dirname(manifestPath), { recursive: true });
    fs.writeFileSync(stylePath, source);
    fs.writeFileSync(
      manifestPath,
      JSON.stringify({ exports: { "./theme": { style: "./dist/red.css" } } }),
    );
    fs.utimesSync(manifestPath, fixedTimestamp, fixedTimestamp);
    const first = await rebuildAndCache(stylePath, source, options, state);

    fs.writeFileSync(
      manifestPath,
      JSON.stringify({ exports: { "./theme": { style: "./dist/blue.css" } } }),
    );
    fs.utimesSync(manifestPath, fixedTimestamp, fixedTimestamp);
    const second = await rebuildAndCache(stylePath, source, options, state);
    const unchanged = await rebuildAndCache(stylePath, source, options, state);

    expect(fs.statSync(manifestPath).mtimeMs).toBe(fixedTimestamp.getTime());
    expect(first.code).toBe("./dist/red.css");
    expect(second.code).toBe("./dist/blue.css");
    expect(unchanged.code).toBe(second.code);
    expect(buildManifests).toHaveLength(2);
    expect(state.cacheMetrics).toMatchObject({ hits: 1, misses: 2, bypasses: 0, builds: 2 });
  });

  it("binds static config bytes and reloads same-path same-mtime edits", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-config-identity-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "App.module.css");
    const configPath = path.join(root, "omena.config.json");
    const source = ".button { color: red; }";
    const fixedTimestamp = new Date("2026-01-02T03:04:05.000Z");
    let buildCount = 0;
    const engine = {
      buildSnapshotIdentity: buildSnapshotIdentityMock,
      buildStyleSourcesWithContextJson: () => {
        buildCount += 1;
        return JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } });
      },
    };
    const explicitOptions = {
      cwd: root,
      engine,
      moduleInterface: false,
      sourceMap: false,
    };
    const state = createOmenaBuildState({ cwd: root });

    fs.writeFileSync(stylePath, source);
    fs.writeFileSync(configPath, '{"build":{"sourceMap":false}}\n');
    fs.utimesSync(configPath, fixedTimestamp, fixedTimestamp);
    const firstOptions = await resolveEffectiveOptions(explicitOptions, state);
    await rebuildAndCache(stylePath, source, firstOptions, state);

    fs.writeFileSync(configPath, '{ "build": { "sourceMap": false } }\n');
    fs.utimesSync(configPath, fixedTimestamp, fixedTimestamp);
    const secondOptions = await resolveEffectiveOptions(explicitOptions, state);
    await rebuildAndCache(stylePath, source, secondOptions, state);
    const unchangedOptions = await resolveEffectiveOptions(explicitOptions, state);
    await rebuildAndCache(stylePath, source, unchangedOptions, state);

    expect(fs.statSync(configPath).mtimeMs).toBe(fixedTimestamp.getTime());
    expect(buildCount).toBe(2);
    expect(state.cacheMetrics).toMatchObject({ hits: 1, misses: 2, bypasses: 0, builds: 2 });
  });

  it("binds resolved pass ids before serving a cached build", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-pass-identity-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "App.css");
    const source = ".button { color: red; }";
    const buildPasses: string[][] = [];
    const engine = {
      buildSnapshotIdentity: buildSnapshotIdentityMock,
      buildStyleSourcesWithContextJson: (
        _targetPath: string,
        _sourcesJson: string,
        passIds: string[],
      ) => {
        buildPasses.push(passIds);
        return JSON.stringify({
          execution: {
            outputCss: passIds.includes("whitespace-strip")
              ? ".button{color:red}"
              : ".button { color: red; }",
            executedPassIds: passIds,
          },
        });
      },
    };
    const baseOptions = {
      cwd: root,
      configFile: false,
      engine,
      moduleInterface: false,
      sourceMap: false,
    };
    const state = createOmenaBuildState({ cwd: root });

    const unminified = await rebuildAndCache(
      stylePath,
      source,
      { ...baseOptions, passes: ["comment-strip"] },
      state,
    );
    const minified = await rebuildAndCache(
      stylePath,
      source,
      { ...baseOptions, passes: ["comment-strip", "whitespace-strip"] },
      state,
    );
    const unchanged = await rebuildAndCache(
      stylePath,
      source,
      { ...baseOptions, passes: ["comment-strip", "whitespace-strip"] },
      state,
    );

    expect(unminified.code).toBe(".button { color: red; }");
    expect(minified.code).toBe(".button{color:red}");
    expect(unchanged.code).toBe(minified.code);
    expect(buildPasses).toEqual([["comment-strip"], ["comment-strip", "whitespace-strip"]]);
    expect(state.cacheMetrics).toMatchObject({ hits: 1, misses: 2, bypasses: 0, builds: 2 });
  });

  it("binds adapter environment changes before serving a cached build", async () => {
    const root = fs.mkdtempSync(
      path.join(os.tmpdir(), "omena-build-adapter-environment-identity-"),
    );
    tempRoots.push(root);
    const stylePath = path.join(root, "App.css");
    const source = ".button { color: red; }";
    let buildCount = 0;
    const engine = {
      buildSnapshotIdentity: buildSnapshotIdentityMock,
      buildStyleSourcesWithContextJson: () => {
        buildCount += 1;
        return JSON.stringify({
          execution: { outputCss: source, executedPassIds: [] },
          sourceMapV3: {
            version: 3,
            sources: [stylePath],
            names: [],
            mappings: "AAAA",
          },
        });
      },
    };
    const baseOptions = {
      cwd: root,
      configFile: false,
      engine,
      moduleInterface: false,
    };
    const state = createOmenaBuildState({ cwd: root });

    const withMap = await rebuildAndCache(
      stylePath,
      source,
      { ...baseOptions, sourceMap: true },
      state,
    );
    const withoutMap = await rebuildAndCache(
      stylePath,
      source,
      { ...baseOptions, sourceMap: false },
      state,
    );
    const unchanged = await rebuildAndCache(
      stylePath,
      source,
      { ...baseOptions, sourceMap: false },
      state,
    );

    expect(withMap.map).toMatchObject({ version: 3, mappings: "AAAA" });
    expect(withoutMap.map).toBeNull();
    expect(unchanged.map).toBeNull();
    expect(buildCount).toBe(2);
    expect(state.cacheMetrics).toMatchObject({ hits: 1, misses: 2, bypasses: 0, builds: 2 });
  });

  it.each(["napi", "wasm"])(
    "delivers explicit target passes and retains only matching execution plans (%s)",
    async (kind) => {
      const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-target-passes-"));
      tempRoots.push(root);
      const file = path.join(root, "entry.css");
      const source = "/*gone*/.a{color:red}";
      const ids = ["comment-strip"];
      const seen: string[][] = [];
      const execute = (...args: unknown[]) => {
        seen.push(args[4] as string[]);
        return { execution: { outputCss: source.slice(8), orderedPassIds: ids } };
      };
      const engine =
        kind === "napi"
          ? {
              buildSnapshotIdentity: (input: unknown) => ({
                ...buildSnapshotIdentityMock(input),
                orderedPassIds: ids,
              }),
              buildStyleSourcesWithContextJson: () => {
                throw new Error("target was lost");
              },
              buildTargetWithPassesJson: (...args: unknown[]) => JSON.stringify(execute(...args)),
            }
          : {
              buildStyleSourcesWithContext: () => {
                throw new Error("target was lost");
              },
              buildTargetWithPasses: execute,
            };
      const state = createOmenaBuildState({ cwd: root });
      const options = {
        engine,
        configFile: false,
        cwd: root,
        moduleInterface: false,
        sourceMap: false,
        targetQuery: "chrome 100",
        passes: ids,
      };
      for (let i = 0; i < 2; i++)
        expect((await rebuildAndCache(file, source, options, state)).code).toBe(".a{color:red}");
      expect(seen).toEqual(kind === "napi" ? [ids] : [ids, ids]);
      if (kind === "napi") {
        const mismatch = {
          ...engine,
          buildSnapshotIdentity: (input: unknown) => ({
            ...buildSnapshotIdentityMock(input),
            orderedPassIds: ["other"],
          }),
        };
        for (let i = 0; i < 2; i++)
          await rebuildAndCache(file, source, { ...options, engine: mismatch }, state);
        expect(seen).toEqual([ids, ids, ids]);
        expect(state.cache.get(file)).toMatchObject({
          buildSnapshotDigest: null,
          cacheBypassReason: "targetExecutionPlanMismatch",
        });
      }
    },
  );
  it("refuses to silently discard explicit passes on legacy target engines", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-target-legacy-"));
    tempRoots.push(root);
    const state = createOmenaBuildState({ cwd: root });
    const engine = {
      buildStyleSourcesWithContextJson: () => "",
      buildStyleSourcesForTargetQueryWithContextJson: () => {
        throw new Error("must not execute");
      },
    };
    await expect(
      rebuildAndCache(
        path.join(root, "entry.css"),
        ".a{color:red}",
        { engine, configFile: false, passes: ["comment-strip"], targetQuery: "modern" },
        state,
      ),
    ).rejects.toThrow("buildTargetWithPasses");
  });

  it("binds targetQuery before serving a cached target build", async () => {
    await expectTargetIdentityChange("targetQuery", "chrome 60", "modern");
  });

  it("binds targetOptions before serving a cached target build", async () => {
    await expectTargetIdentityChange("targetOptions", "preserve", "lower");
  });

  it("keeps dynamic configuration dependencies on the fail-closed path", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-dynamic-config-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "App.css");
    const source = ".button { color: red; }";
    fs.writeFileSync(
      path.join(root, "build-settings.cjs"),
      "module.exports = { sourceMap: false };\n",
    );
    fs.writeFileSync(
      path.join(root, "omena.config.cjs"),
      'module.exports = { build: require("./build-settings.cjs") };\n',
    );
    let buildCount = 0;
    const engine = {
      buildSnapshotIdentity: buildSnapshotIdentityMock,
      buildStyleSourcesWithContextJson: () => {
        buildCount += 1;
        return JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } });
      },
    };
    const explicitOptions = { cwd: root, engine, moduleInterface: false };
    const state = createOmenaBuildState({ cwd: root });

    for (let iteration = 0; iteration < 2; iteration += 1) {
      const options = await resolveEffectiveOptions(explicitOptions, state);
      await rebuildAndCache(stylePath, source, options, state);
    }

    expect(buildCount).toBe(2);
    expect(state.cacheMetrics).toMatchObject({ hits: 0, misses: 0, bypasses: 2, builds: 2 });
    expect(state.cache.get(stylePath) as CacheEntry | undefined).toMatchObject({
      buildSnapshotDigest: null,
      cacheBypassReason: "dynamicBuildConfigurationDependencies",
    });
  });

  it.each(["js", "mjs"])(
    "keeps .%s configuration on the dynamic fail-closed path",
    async (extension) => {
      const root = fs.mkdtempSync(
        path.join(os.tmpdir(), `omena-build-adapter-dynamic-${extension}-`),
      );
      tempRoots.push(root);
      const stylePath = path.join(root, "App.css");
      const configPath = path.join(root, `omena.config.${extension}`);
      const source = ".button { color: red; }";
      fs.writeFileSync(path.join(root, "package.json"), '{"type":"module"}\n');
      fs.writeFileSync(configPath, "export default { build: { sourceMap: false } };\n");
      let buildCount = 0;
      const engine = {
        buildSnapshotIdentity: buildSnapshotIdentityMock,
        buildStyleSourcesWithContextJson: () => {
          buildCount += 1;
          return JSON.stringify({ execution: { outputCss: source } });
        },
      };
      const explicitOptions = {
        cwd: root,
        configFile: configPath,
        engine,
        moduleInterface: false,
      };
      const state = createOmenaBuildState({ cwd: root });

      for (let iteration = 0; iteration < 2; iteration += 1) {
        const options = await resolveEffectiveOptions(explicitOptions, state);
        await rebuildAndCache(stylePath, source, options, state);
      }

      expect(buildCount).toBe(2);
      expect(state.cacheMetrics).toMatchObject({ hits: 0, misses: 0, bypasses: 2, builds: 2 });
      expect(state.cache.get(stylePath) as CacheEntry | undefined).toMatchObject({
        buildSnapshotDigest: null,
        cacheBypassReason: "dynamicBuildConfigurationDependencies",
      });
    },
  );

  it("pins JavaScript and TypeScript dynamic config branches to fail closed", () => {
    const adapterSource = fs.readFileSync(
      path.join(process.cwd(), "packages/css-build-adapter/index.cjs"),
      "utf8",
    );
    const javascriptBranch = adapterSource.match(
      /if \(configPath\.endsWith\("\.js"\) \|\| configPath\.endsWith\("\.mjs"\)\) \{([\s\S]*?)\n  \}/u,
    )?.[1];
    const typeScriptBranch = adapterSource.match(
      /if \(configPath\.endsWith\("\.ts"\)\) \{([\s\S]*?)\n  \}/u,
    )?.[1];

    for (const branch of [javascriptBranch, typeScriptBranch]) {
      expect(branch).toContain("cacheable: false");
      expect(branch).toContain('reason: "dynamicBuildConfigurationDependencies"');
    }
  });

  it("rebuilds instead of serving a hopeful hit when the engine cannot seal an identity", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-fail-closed-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "App.module.css");
    const source = ".button { color: red; }";
    let buildCount = 0;
    const engine = {
      buildStyleSourcesWithContextJson: () => {
        buildCount += 1;
        return JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } });
      },
    };
    const options = {
      cwd: root,
      configFile: false,
      engine,
      moduleInterface: false,
      sourceMap: false,
    };
    const state = createOmenaBuildState({ cwd: root });

    await rebuildAndCache(stylePath, source, options, state);
    await rebuildAndCache(stylePath, source, options, state);

    expect(buildCount).toBe(2);
    expect(state.cacheMetrics).toMatchObject({ hits: 0, misses: 0, bypasses: 2, builds: 2 });
    expect(state.cache.get(stylePath)).toMatchObject({
      buildSnapshotDigest: null,
      cacheBypassReason: "engineMissingBuildSnapshotIdentity",
    });
  });

  it("returns null when the engine cannot seal a source-content identity", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-build-adapter-null-digest-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "App.module.css");
    const source = ".button { color: red; }";
    const options = {
      cwd: root,
      configFile: false,
      engine: {
        buildStyleSourcesWithContextJson: () =>
          JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } }),
      },
      moduleInterface: false,
    };
    const state = createOmenaBuildState(options);

    await expect(
      resolveOmenaSourceContentDigest(stylePath, source, options, state),
    ).resolves.toBeNull();
  });
});

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

async function expectTargetIdentityChange(
  field: "targetQuery" | "targetOptions",
  firstValue: string,
  secondValue: string,
) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), `omena-build-adapter-${field}-`));
  tempRoots.push(root);
  const stylePath = path.join(root, "App.css");
  const source = ".button { color: red; }";
  const builtValues: string[] = [];
  const engine = {
    buildSnapshotIdentity: (input: unknown) => ({
      ...buildSnapshotIdentityMock(input),
      orderedPassIds: ["print-css"],
    }),
    buildStyleSourcesWithContextJson: () => JSON.stringify({ execution: { outputCss: source } }),
    buildStyleSourcesForTargetQueryWithContextJson: (
      _targetPath: string,
      _sourcesJson: string,
      targetQuery: string,
      targetOptionsJson: string,
    ) => {
      const value =
        field === "targetQuery"
          ? targetQuery
          : (JSON.parse(targetOptionsJson) as { mode: string }).mode;
      builtValues.push(value);
      return JSON.stringify({
        execution: { outputCss: `/* ${value} */${source}`, orderedPassIds: ["print-css"] },
      });
    },
  };
  const state = createOmenaBuildState({ cwd: root });
  const options = (value: string) => ({
    cwd: root,
    configFile: false,
    engine,
    moduleInterface: false,
    sourceMap: false,
    targetQuery: field === "targetQuery" ? value : "modern",
    ...(field === "targetOptions" ? { targetOptions: { mode: value } } : {}),
  });

  const first = await rebuildAndCache(stylePath, source, options(firstValue), state);
  const second = await rebuildAndCache(stylePath, source, options(secondValue), state);
  const unchanged = await rebuildAndCache(stylePath, source, options(secondValue), state);

  expect(first.code).toContain(firstValue);
  expect(second.code).toContain(secondValue);
  expect(unchanged.code).toBe(second.code);
  expect(builtValues).toEqual([firstValue, secondValue]);
  expect(state.cacheMetrics).toMatchObject({ hits: 1, misses: 2, bypasses: 0, builds: 2 });
}
