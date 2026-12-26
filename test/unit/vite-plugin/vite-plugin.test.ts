import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";
import { execFileSync } from "node:child_process";
import type * as ChildProcess from "node:child_process";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

type ViteTransformResult = null | {
  readonly code: string;
  readonly map: unknown;
};

type SourceMapV3 = {
  readonly version: 3;
  readonly file?: string;
  readonly sources: readonly string[];
  readonly sourcesContent?: readonly (string | null)[];
  readonly names: readonly string[];
  readonly mappings: string;
};

type BuildSource = {
  readonly stylePath: string;
  readonly styleSource: string;
};

type OmenaVitePlugin = {
  readonly closeBundle: () => void;
  readonly configResolved: (config: { readonly root: string; readonly command: string }) => void;
  readonly transform: (
    this: {
      readonly warn?: (message: string) => void;
      readonly addWatchFile?: (file: string) => void;
      readonly getCombinedSourcemap?: () => SourceMapV3;
    },
    code: string,
    id: string,
  ) => Promise<ViteTransformResult>;
  readonly handleHotUpdate: (ctx: {
    readonly file: string;
    readonly read?: () => Promise<string>;
    readonly modules: readonly unknown[];
    readonly server?: {
      readonly ws?: { readonly send?: (payload: unknown) => void };
      readonly moduleGraph?: {
        readonly getModuleById?: (id: string) => unknown;
        readonly invalidateModule?: (mod: unknown) => void;
      };
    };
  }) => Promise<readonly unknown[] | undefined>;
  readonly load: (
    this: {
      readonly warn?: (message: string) => void;
      readonly addWatchFile?: (file: string) => void;
    },
    id: string,
  ) => Promise<string | ViteTransformResult | null>;
  readonly resolveId: (
    id: string,
    importer?: string,
    options?: Record<string, unknown>,
  ) => Promise<string | null>;
};

type OmenaPluginExports = {
  readonly MINIFY_PASS_IDS: readonly string[];
  readonly VIRTUAL_MODULE_ID: string;
  readonly classifyCssModuleExportDelta: (
    previousClassMap: Readonly<Record<string, string>> | undefined,
    nextClassMap: Readonly<Record<string, string>> | undefined,
  ) => "styleOnly" | "valueChanged" | "shapeChanged";
  readonly omenaCss: (options?: Record<string, unknown>) => OmenaVitePlugin;
};

const require = createRequire(import.meta.url);
const vitePackageRequire = createRequire(
  path.join(process.cwd(), "packages/vite-plugin/index.cjs"),
);
const { MINIFY_PASS_IDS, VIRTUAL_MODULE_ID, classifyCssModuleExportDelta, omenaCss } =
  require("../../../packages/vite-plugin/index.cjs") as OmenaPluginExports;

const tempRoots: string[] = [];
const tempFiles: string[] = [];
const SOURCE_ADMISSION_INSPECTION = Symbol.for("omena-css.vite.source-admission-inspection");

type ResolvedTransformPlugin = {
  readonly name: string;
  readonly transform?:
    | ((this: unknown, code: string, id: string) => unknown)
    | { readonly handler: (this: unknown, code: string, id: string) => unknown };
};

type SourceAdmissionInspection = {
  readonly included: boolean;
  readonly provenanceClass: "disk-backed" | "virtual-with-map" | "virtual-only" | "not-included";
};

type SourceAdmissionInspectionApi = {
  readonly inspect: (input: {
    readonly code: string;
    readonly id: string;
    readonly diskSource: string;
    readonly upstreamMap: SourceMapV3 | null;
  }) => Promise<SourceAdmissionInspection>;
};

type PreChainResult = {
  readonly code: string;
  readonly upstreamMap: SourceMapV3 | null;
  readonly upstreamTransforms: readonly string[];
};

async function measureVirtualSourceAdmissionCensus(
  configFile = path.join(process.cwd(), "examples/vite.config.ts"),
) {
  const { resolveConfig } = await import(pathToFileURL(vitePackageRequire.resolve("vite")).href);
  const examplesRoot = path.join(process.cwd(), "examples");
  const config = await resolveConfig(
    { configFile, logLevel: "silent", root: examplesRoot },
    "build",
    "production",
  );
  const plugins = config.plugins as unknown as ResolvedTransformPlugin[];
  const omenaIndex = plugins.findIndex((plugin) =>
    Reflect.has(plugin as object, SOURCE_ADMISSION_INSPECTION),
  );
  if (omenaIndex < 0) throw new Error("Resolved examples config has no Omena admission inspector");
  const omenaPlugin = plugins[omenaIndex]!;
  const inspectionApi = Reflect.get(
    omenaPlugin as object,
    SOURCE_ADMISSION_INSPECTION,
  ) as SourceAdmissionInspectionApi;
  const upstreamPlugins = plugins.slice(0, omenaIndex);
  const rows = [];

  for (const relativePath of listTrackedStyleModuleInputs()) {
    const fileId = path.join(process.cwd(), relativePath);
    const diskSource = fs.readFileSync(fileId, "utf8");
    const transformed = await runResolvedPreChain(upstreamPlugins, diskSource, fileId);
    const inspection = await inspectionApi.inspect({
      code: transformed.code,
      id: fileId,
      diskSource,
      upstreamMap: transformed.upstreamMap,
    });
    rows.push({
      input: relativePath,
      population: relativePath.startsWith("examples/") ? "examples" : "real-project-corpus",
      included: inspection.included,
      provenanceClass: inspection.provenanceClass,
      admission: inspection.included
        ? inspection.provenanceClass === "disk-backed"
          ? "existing"
          : "newly-admitted"
        : "not-included",
      upstreamTransforms: transformed.upstreamTransforms,
    });
  }

  const count = (predicate: (row: (typeof rows)[number]) => boolean) =>
    rows.filter(predicate).length;
  return {
    schemaVersion: "1",
    product: "omena-vite.virtual-source-admission-census",
    package: "@omena/vite-plugin",
    countUnit: "inputs",
    semverIntent: "next-pre-1.0-minor",
    laneScope: {
      build: "resolved Vite pre-transform chain",
      serveDevRuntime: "explicit styleInput provider or source",
    },
    rows,
    totals: {
      trackedInputs: rows.length,
      included: count((row) => row.included),
      notIncluded: count((row) => !row.included),
      existing: count((row) => row.admission === "existing"),
      newlyAdmitted: count((row) => row.admission === "newly-admitted"),
      byProvenance: {
        diskBacked: count((row) => row.provenanceClass === "disk-backed"),
        virtualWithMap: count((row) => row.provenanceClass === "virtual-with-map"),
        virtualOnly: count((row) => row.provenanceClass === "virtual-only"),
      },
    },
  };
}

async function runResolvedPreChain(
  plugins: readonly ResolvedTransformPlugin[],
  diskSource: string,
  fileId: string,
): Promise<PreChainResult> {
  let code = diskSource;
  let upstreamMap: SourceMapV3 | null = null;
  const upstreamTransforms: string[] = [];
  for (const plugin of plugins) {
    const hook =
      typeof plugin.transform === "function" ? plugin.transform : plugin.transform?.handler;
    if (!hook) continue;
    const result = (await hook.call({}, code, fileId)) as
      | string
      | { readonly code?: string; readonly map?: SourceMapV3 | null }
      | null
      | undefined;
    if (result == null) continue;
    const nextCode = typeof result === "string" ? result : (result.code ?? code);
    const nextMap = typeof result === "string" ? null : (result.map ?? null);
    if (nextCode !== code || nextMap != null) upstreamTransforms.push(plugin.name);
    code = nextCode;
    if (nextMap != null) upstreamMap = nextMap;
  }
  return { code, upstreamMap, upstreamTransforms };
}

function listTrackedStyleModuleInputs(): string[] {
  return gitOutput(["ls-files", "-z", "--", "examples", "test/_fixtures/real-project-corpus"])
    .split("\0")
    .filter((file) => /\.module\.(?:css|less|scss)$/u.test(file))
    .toSorted();
}

function writeExamplesConfigVariant(source: string): string {
  const configPath = path.join(
    process.cwd(),
    "examples",
    `.vite-admission-${process.pid}-${Math.random().toString(16).slice(2)}.config.ts`,
  );
  fs.writeFileSync(configPath, source);
  tempFiles.push(configPath);
  return configPath;
}

function readPublishedVirtualSourceAdmissionCensus(): unknown {
  const readme = fs.readFileSync(
    path.join(process.cwd(), "packages/vite-plugin/README.md"),
    "utf8",
  );
  const match = readme.match(
    /<!-- omena-vite-virtual-source-admission-census:start -->\n\n```json\n([\s\S]*?)\n```\n\n<!-- omena-vite-virtual-source-admission-census:end -->/u,
  );
  if (!match?.[1]) throw new Error("Published Vite virtual-source admission census is missing");
  return JSON.parse(match[1]);
}

function gitOutput(args: readonly string[]): string {
  return execFileSync("git", args, {
    cwd: process.cwd(),
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
}

function resolveCommit(ref: string): string {
  return gitOutput(["rev-parse", "--verify", `${ref}^{commit}`]).trim();
}

function listStyleModulesAt(ref: string): string[] {
  return gitOutput([
    "ls-tree",
    "-r",
    "--name-only",
    ref,
    "--",
    "examples",
    "test/_fixtures/real-project-corpus",
  ])
    .split("\n")
    .filter((file) => /\.module\.(?:css|less|scss)$/u.test(file))
    .toSorted();
}

function readFileAt(ref: string, relativePath: string): string {
  return gitOutput(["show", `${ref}:${relativePath}`]);
}

function evaluateCommonJs(
  source: string,
  filename: string,
  localRequire: (specifier: string) => unknown,
): unknown {
  const commonJsModule: { exports: unknown } = { exports: {} };
  const evaluate = new Function(
    "exports",
    "require",
    "module",
    "__filename",
    "__dirname",
    source,
  ) as (...args: unknown[]) => void;
  evaluate(commonJsModule.exports, localRequire, commonJsModule, filename, path.dirname(filename));
  return commonJsModule.exports;
}

function loadPluginAt(ref: string): (options?: Record<string, unknown>) => OmenaVitePlugin {
  const adapterFilename = path.join(process.cwd(), "packages/css-build-adapter/index.cjs");
  const pluginFilename = path.join(process.cwd(), "packages/vite-plugin/index.cjs");
  const adapterRequire = createRequire(adapterFilename);
  const pluginRequire = createRequire(pluginFilename);
  const semanticPassIds = JSON.parse(
    readFileAt(ref, "packages/css-build-adapter/semantic-minify-pass-ids.json"),
  );
  const adapter = evaluateCommonJs(
    readFileAt(ref, "packages/css-build-adapter/index.cjs"),
    adapterFilename,
    (specifier) => {
      if (specifier === "./semantic-minify-pass-ids.json") return semanticPassIds;
      return adapterRequire(specifier);
    },
  );
  const plugin = evaluateCommonJs(
    readFileAt(ref, "packages/vite-plugin/index.cjs"),
    pluginFilename,
    (specifier) => {
      if (specifier === "@omena/css-build-adapter") return adapter;
      return pluginRequire(specifier);
    },
  ) as { readonly omenaCss: (options?: Record<string, unknown>) => OmenaVitePlugin };
  return plugin.omenaCss;
}

function diskByteProbeBuildSnapshotIdentity() {
  return {
    schemaVersion: "0",
    product: "omena-query.build-snapshot-digest",
    contentHashAlgorithm: "blake3",
    digest: "blake3:test-probe-snapshot",
    targetSourceDigest: "blake3:test-probe-target-source",
  };
}

function diskByteProbeEngine(withBuildSnapshotIdentity = true) {
  const engine = {
    summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
    buildStyleSourcesWithContextJson(targetPath: string, sourcesJson: string) {
      const [source] = JSON.parse(sourcesJson) as BuildSource[];
      return JSON.stringify({
        execution: {
          outputCss: `${source!.styleSource}\n/* deterministic disk-backed probe */\n`,
          executedPassIds: [],
        },
        sourceMapV3: {
          version: 3,
          sources: [targetPath],
          names: [],
          mappings: "AAAA",
        },
      });
    },
  };
  return withBuildSnapshotIdentity
    ? { ...engine, buildSnapshotIdentity: diskByteProbeBuildSnapshotIdentity }
    : engine;
}

function byteOutputEngine(withBuildSnapshotIdentity: boolean) {
  const engine = {
    summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
    buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
      const [source] = JSON.parse(sourcesJson) as BuildSource[];
      return JSON.stringify({
        execution: {
          outputCss: source!.styleSource.replace(/\s+/gu, "").replace("}", "}\n"),
          executedPassIds: [],
        },
      });
    },
  };
  if (!withBuildSnapshotIdentity) return engine;
  return {
    ...engine,
    buildSnapshotIdentity: diskByteProbeBuildSnapshotIdentity,
  };
}

function upstreamRewriteMap(filePath: string, diskSource: string): SourceMapV3 {
  return {
    version: 3,
    file: filePath,
    sources: [filePath],
    sourcesContent: [diskSource],
    names: [],
    mappings: ";AAAA",
  };
}

async function transformDiskBytes(
  createPlugin: (options?: Record<string, unknown>) => OmenaVitePlugin,
  filePath: string,
  source: string,
  withBuildSnapshotIdentity: boolean,
): Promise<Buffer> {
  const warnings: string[] = [];
  const plugin = createPlugin({
    configFile: false,
    cwd: process.cwd(),
    engine: diskByteProbeEngine(withBuildSnapshotIdentity),
    moduleInterface: false,
    passes: [],
  });
  const result = await plugin.transform.call(
    { warn: (message) => warnings.push(String(message)) },
    source,
    filePath,
  );
  expect(warnings).toEqual([]);
  expect(result).not.toBeNull();
  return Buffer.from(`${JSON.stringify({ code: result!.code, map: result!.map })}\n`, "utf8");
}

async function transformVirtualBytes(
  createPlugin: (options?: Record<string, unknown>) => OmenaVitePlugin,
  filePath: string,
  diskSource: string,
): Promise<Buffer> {
  const virtualSource = `:root { --dual-pin-virtual-input: active; }\n${diskSource}`;
  const warnings: string[] = [];
  const plugin = createPlugin({
    configFile: false,
    cwd: process.cwd(),
    engine: diskByteProbeEngine(false),
    moduleInterface: false,
    passes: [],
    requireDiskSource: false,
  });
  const result = await plugin.transform.call(
    {
      warn: (message) => warnings.push(String(message)),
      getCombinedSourcemap: () => upstreamRewriteMap(filePath, diskSource),
    },
    virtualSource,
    filePath,
  );
  expect(warnings).toEqual([]);
  expect(result).not.toBeNull();
  return Buffer.from(`${JSON.stringify({ code: result!.code, map: result!.map })}\n`, "utf8");
}

function bundlerHostMock(
  classExports:
    | Readonly<Record<string, string>>
    | ((request: {
        readonly styleSources: readonly { readonly styleSource: string }[];
      }) => Readonly<Record<string, string>>),
  valueExports: Readonly<Record<string, string>> = {},
) {
  return {
    buildSnapshotIdentity: (input: unknown) => {
      const request = input as {
        readonly targetPath?: string;
        readonly styleSources?: readonly {
          readonly stylePath: string;
          readonly styleSource: string;
        }[];
      };
      const targetSource = request.styleSources?.find(
        ({ stylePath }) => stylePath === request.targetPath,
      )?.styleSource;
      return {
        schemaVersion: "0",
        product: "omena-query.build-snapshot-digest",
        contentHashAlgorithm: "blake3",
        digest: `blake3:test-${JSON.stringify(input)}`,
        targetSourceDigest: `blake3:test-source-${JSON.stringify(targetSource)}`,
      };
    },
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
      const request = JSON.parse(requestJson) as {
        snapshotId: unknown;
        stylePath: string;
        styleSources: readonly { readonly styleSource: string }[];
      };
      const resolvedClassExports =
        typeof classExports === "function" ? classExports(request) : classExports;
      return JSON.stringify({
        snapshotId: request.snapshotId,
        protocolVersion: "0",
        moduleId: request.stylePath,
        classExports: resolvedClassExports,
        valueExports,
        namedExports: [
          ...Object.entries(resolvedClassExports).map(([exportedName, value]) => ({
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
          "export declare const classExports: Readonly<Record<string, string>>;\nexport declare const valueExports: Readonly<Record<string, string>>;\ndeclare const styles: typeof classExports;\nexport default styles;\n",
        composesEdges: [],
        diagnostics: Object.keys(resolvedClassExports)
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

async function readBuildSummary(plugin: OmenaVitePlugin) {
  const resolvedId = await plugin.resolveId(VIRTUAL_MODULE_ID);
  const loaded = await plugin.load(resolvedId!);
  if (typeof loaded !== "string" || !loaded.startsWith("export default ")) {
    throw new Error(`Expected build summary module, got ${JSON.stringify(loaded)}`);
  }
  return JSON.parse(loaded.slice("export default ".length, -2)) as Array<{
    readonly filePath: string;
    readonly sourceProvenance?: {
      readonly classification: "disk-backed" | "virtual-with-map" | "virtual-only";
      readonly diskDigest: string | null;
      readonly inputDigest: string | null;
      readonly reason: string | null;
      readonly upstreamMapPresent: boolean;
      readonly upstreamMapSources: readonly string[];
    };
  }>;
}

afterEach(() => {
  vi.restoreAllMocks();
  for (const file of tempFiles.splice(0)) {
    fs.rmSync(file, { force: true });
  }
  for (const root of tempRoots.splice(0)) {
    fs.rmSync(root, { force: true, recursive: true });
  }
});

describe("@omena/vite-plugin", () => {
  describe("resolved Vite admission", () => {
    let baseline: Awaited<ReturnType<typeof measureVirtualSourceAdmissionCensus>>;

    // Resolve the real build once. Each mutation still loads its own config and runs the pre-chain.
    beforeAll(async () => {
      baseline = await measureVirtualSourceAdmissionCensus();
    });

    it("pins the reviewed virtual-source admission census", () => {
      const measured = baseline;
      if (process.env.OMENA_VITE_PRINT_ADMISSION_CENSUS === "1") {
        process.stdout.write(`OMENA_VITE_ADMISSION_CENSUS=${JSON.stringify(measured, null, 2)}\n`);
      }
      expect(readPublishedVirtualSourceAdmissionCensus()).toEqual(measured);
    });

    it("detects a differently named upstream source rewriter by resolved behavior", async () => {
      const original = fs.readFileSync(path.join(process.cwd(), "examples/vite.config.ts"), "utf8");
      const rewriter = [
        "function alternateSourceRewriter() {",
        "  return {",
        '    name: "examples-alternate-source-rewriter",',
        '    enforce: "pre" as const,',
        "    transform(code: string, id: string) {",
        "      if (!/\\.module\\.scss(?:\\?|$)/u.test(id)) return null;",
        "      return { code: `${code}\\n:root { --alternate-source-rewriter: active; }\\n`, map: null };",
        "    },",
        "  };",
        "}",
        "",
      ].join("\n");
      const mutated = original
        .replace(
          "function assertVirtualSourceComposition() {",
          `${rewriter}function assertVirtualSourceComposition() {`,
        )
        .replace("    omenaCss({", "    alternateSourceRewriter(),\n    omenaCss({");
      expect(mutated).not.toBe(original);

      const measured = await measureVirtualSourceAdmissionCensus(
        writeExamplesConfigVariant(mutated),
      );

      expect(measured).not.toEqual(readPublishedVirtualSourceAdmissionCensus());
      expect(
        measured.rows.some(({ upstreamTransforms }) =>
          upstreamTransforms.includes("examples-alternate-source-rewriter"),
        ),
      ).toBe(true);
    });

    it("keeps the admission sweep stable across pure config re-indentation", async () => {
      const original = fs.readFileSync(path.join(process.cwd(), "examples/vite.config.ts"), "utf8");
      const reindented = original.replace(
        "    upstreamVirtualSource(),",
        "          upstreamVirtualSource(),",
      );
      expect(reindented).not.toBe(original);

      const measured = await measureVirtualSourceAdmissionCensus(
        writeExamplesConfigVariant(reindented),
      );

      expect(measured).toEqual(baseline);
      expect(measured).toEqual(readPublishedVirtualSourceAdmissionCensus());
    });
  });

  it("preserves disk-backed output bytes across git pins", async () => {
    const baseline = resolveCommit("14047e6cbc043cdce78b8850ac2c4eea81ad61da");
    const current = resolveCommit("HEAD");
    const baselineFiles = listStyleModulesAt(baseline);
    const currentFiles = listStyleModulesAt(current);
    const baselineSet = new Set(baselineFiles);
    const currentSet = new Set(currentFiles);
    const removed = baselineFiles.filter((file) => !currentSet.has(file));
    const added = currentFiles.filter((file) => !baselineSet.has(file));

    expect(removed).toEqual([]);
    const baselinePlugin = loadPluginAt(baseline);
    const currentPlugin = loadPluginAt(current);
    for (const withBuildSnapshotIdentity of [true, false]) {
      await Promise.all(
        baselineFiles.map(async (relativePath) => {
          const filePath = path.join(process.cwd(), relativePath);
          const source = fs.readFileSync(filePath, "utf8");
          expect(source).toBe(readFileAt(current, relativePath));
          const baselineBytes = await transformDiskBytes(
            baselinePlugin,
            filePath,
            source,
            withBuildSnapshotIdentity,
          );
          const currentBytes = await transformDiskBytes(
            currentPlugin,
            filePath,
            source,
            withBuildSnapshotIdentity,
          );
          expect(
            currentBytes.equals(baselineBytes),
            `${relativePath} engine=${withBuildSnapshotIdentity ? "build-snapshot" : "fallback"}`,
          ).toBe(true);
        }),
      );
    }
    const virtualRelativePath = baselineFiles.find((file) => file.endsWith(".module.scss"));
    expect(virtualRelativePath).toBeDefined();
    const virtualFilePath = path.join(process.cwd(), virtualRelativePath!);
    const virtualDiskSource = fs.readFileSync(virtualFilePath, "utf8");
    const baselineVirtualBytes = await transformVirtualBytes(
      baselinePlugin,
      virtualFilePath,
      virtualDiskSource,
    );
    const currentVirtualBytes = await transformVirtualBytes(
      currentPlugin,
      virtualFilePath,
      virtualDiskSource,
    );
    expect(currentVirtualBytes.equals(baselineVirtualBytes)).toBe(true);
    process.stdout.write(
      `Vite disk-backed byte identity: compared=${baselineFiles.length} identical=${baselineFiles.length} engineClasses=2 fallbackVirtualCompared=1 fallbackVirtualIdentical=1 added=${added.length} removed=${removed.length} baseline=${baseline} current=${current}\n`,
    );
  }, 10_000);

  it("classifies semantic export deltas into three hot-update decisions", () => {
    expect(classifyCssModuleExportDelta({ root: "_root_0" }, { root: "_root_0" })).toBe(
      "styleOnly",
    );
    expect(classifyCssModuleExportDelta({ root: "_root_a" }, { root: "_root_b" })).toBe(
      "valueChanged",
    );
    expect(
      classifyCssModuleExportDelta({ root: "_root_0" }, { root: "_root_0", icon: "_icon_1" }),
    ).toBe("shapeChanged");
  });

  it("builds through the in-process napi-compatible engine without spawning", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const sourcePath = path.join(root, "tokens.module.css");
    const manifestPath = path.join(root, "package.json");
    const source = ".used { color: blue; }";
    fs.writeFileSync(stylePath, source);
    fs.writeFileSync(sourcePath, ".token { color: red; }");
    fs.writeFileSync(manifestPath, "{}");
    const childProcess = require("node:child_process") as typeof ChildProcess;
    const execFileSyncSpy = vi.spyOn(childProcess, "execFileSync");
    const calls: unknown[][] = [];
    const engine = {
      ...bundlerHostMock({ used: "_used_0" }),
      summarizeTransformBundleFromSourceJson: () =>
        JSON.stringify({
          plannedPassIds: ["import-inline", "scss-module-evaluate", "composes-resolution"],
        }),
      buildStyleSourcesWithContextJson: (...args: unknown[]) => {
        calls.push(args);
        return JSON.stringify({
          execution: { outputCss: ".used{color:blue}", executedPassIds: ["comment-strip"] },
          sourceMapV3: {
            version: 3,
            sources: [stylePath, sourcePath],
            names: [],
            mappings: "AAAA",
          },
          readySurfaces: ["sourceMapV3Serializer"],
        });
      },
      bundleStyleSourcesWithContextJson: (...args: unknown[]) => {
        calls.push(args);
        return JSON.stringify({
          schemaVersion: "0",
          product: "omena-query.bundle-artifact",
          stylePath,
          outputCss: ".used{color:blue}",
          sourceMapV3: {
            version: 3,
            sources: [stylePath, sourcePath],
            names: [],
            mappings: "AAAA",
          },
          execution: { outputCss: ".used{color:blue}", executedPassIds: ["comment-strip"] },
          ...closedWorldEvidence(stylePath),
        });
      },
    };

    const plugin = omenaCss({
      engine,
      passes: ["comment-strip"],
      treeShake: true,
      bundle: true,
      closedStyleWorld: true,
      sources: [sourcePath],
      packageManifests: [manifestPath],
      cwd: root,
      configFile: false,
    });

    const result = await plugin.transform.call({}, source, stylePath);

    expect(result).toEqual({
      code: ".used{color:blue}",
      map: { version: 3, sources: [stylePath, sourcePath], names: [], mappings: "AAAA" },
    });
    expect(execFileSyncSpy).not.toHaveBeenCalled();
    expect(calls).toHaveLength(1);
    const [
      targetPath,
      sourcesJson,
      passIds,
      contextJson,
      packageManifestsJson,
      bundleEntryStylePaths,
    ] = calls[0]!;
    expect(targetPath).toBe(stylePath);
    expect(JSON.parse(sourcesJson as string)).toEqual([
      { stylePath, styleSource: source },
      { stylePath: sourcePath, styleSource: ".token { color: red; }" },
    ]);
    expect(passIds).toEqual(
      expect.arrayContaining([
        "comment-strip",
        "tree-shake-class",
        "import-inline",
        "scss-module-evaluate",
        "composes-resolution",
      ]),
    );
    expect(JSON.parse(contextJson as string)).toMatchObject({ closedStyleWorld: true });
    expect(JSON.parse(packageManifestsJson as string)).toEqual([
      { packageJsonPath: manifestPath, packageJsonSource: "{}" },
    ]);
    expect(bundleEntryStylePaths).toEqual([stylePath]);
    expect(calls[0]).toHaveLength(6);
  });

  it("loads omena.config.json defaults while explicit options override them", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-config-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    fs.writeFileSync(stylePath, ".used { color: #ffffff; }");
    fs.writeFileSync(
      path.join(root, "omena.config.json"),
      JSON.stringify({ passes: ["import-inline"], minify: true }),
    );
    const calls: unknown[][] = [];
    const engine = {
      ...bundlerHostMock({ used: "_used_0" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: (...args: unknown[]) => {
        calls.push(args);
        return JSON.stringify({
          execution: { outputCss: ".used{color:#fff}", executedPassIds: [] },
          sourceMapV3: { version: 3, sources: [stylePath], names: [], mappings: "AAAA" },
        });
      },
    };

    const plugin = omenaCss({
      cwd: root,
      engine,
      passes: ["color-compression"],
    });
    await plugin.transform.call({}, fs.readFileSync(stylePath, "utf8"), stylePath);

    const passIds = calls[0]![2] as string[];
    expect(passIds).toContain("color-compression");
    expect(passIds).not.toContain("import-inline");
    for (const minifyPass of MINIFY_PASS_IDS) {
      expect(passIds).toContain(minifyPass);
    }
  });

  it("builds disk-backed bytes when the engine cannot seal a build-snapshot identity", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-no-snapshot-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const diskSource = ".root { color: red; }\n";
    fs.writeFileSync(stylePath, diskSource);
    const plugin = omenaCss({
      cwd: root,
      configFile: false,
      engine: byteOutputEngine(false),
      moduleInterface: false,
      sourceMap: false,
    });

    const result = await plugin.transform.call({}, diskSource, stylePath);

    expect(Buffer.from(result!.code)).toEqual(Buffer.from(".root{color:red;}\n"));
    expect(result?.map).toBeNull();
    const [summary] = await readBuildSummary(plugin);
    expect(summary?.sourceProvenance).toMatchObject({
      classification: "disk-backed",
      diskDigest: null,
      inputDigest: null,
      reason: "engineMissingBuildSnapshotIdentity",
    });
  });

  it.each([
    ["default transform-input mode", {}],
    ["explicit requireDiskSource false", { requireDiskSource: false }],
  ])(
    "builds virtual-with-map bytes through a WASM-shaped engine in %s",
    async (_mode, strictOptions) => {
      const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-wasm-virtual-"));
      tempRoots.push(root);
      const stylePath = path.join(root, "Button.module.css");
      const diskSource = ".root { color: red; }\n";
      const virtualSource = `:root { --upstream-virtual-marker: active; }\n${diskSource}`;
      fs.writeFileSync(stylePath, diskSource);
      const engine = byteOutputEngine(false);
      expect("summarizeTransformBundleFromSourceJson" in engine).toBe(true);
      expect("buildSnapshotIdentity" in engine).toBe(false);
      const plugin = omenaCss({
        cwd: root,
        configFile: false,
        engine,
        moduleInterface: false,
        sourceMap: false,
        ...strictOptions,
      });
      const warnings: string[] = [];

      const result = await plugin.transform.call(
        {
          warn: (message) => warnings.push(String(message)),
          getCombinedSourcemap: () => upstreamRewriteMap(stylePath, diskSource),
        },
        virtualSource,
        stylePath,
      );

      expect(warnings).toEqual([]);
      expect(Buffer.from(result!.code)).toEqual(
        Buffer.from(virtualSource.replace(/\s+/gu, "").replace("}", "}\n")),
      );
      expect(result?.map).toBeNull();
      const [summary] = await readBuildSummary(plugin);
      expect(summary?.sourceProvenance).toMatchObject({
        classification: "virtual-with-map",
        diskDigest: null,
        inputDigest: null,
        reason: "engineMissingBuildSnapshotIdentity",
        upstreamMapPresent: true,
        upstreamMapSources: [stylePath],
      });
    },
  );

  it.each([
    ["disk-backed", false],
    ["virtual-with-map", true],
  ])(
    "rejects a malformed target-source digest returned by an engine for %s input",
    async (_classification, useVirtualInput) => {
      const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-invalid-digest-"));
      tempRoots.push(root);
      const stylePath = path.join(root, "Button.module.css");
      const diskSource = ".root { color: red; }\n";
      const virtualSource = `:root { --upstream-virtual-marker: active; }\n${diskSource}`;
      fs.writeFileSync(stylePath, diskSource);
      const engine = {
        ...byteOutputEngine(true),
        buildSnapshotIdentity: () => ({
          ...diskByteProbeBuildSnapshotIdentity(),
          targetSourceDigest: "sha256:not-the-shared-digest-vocabulary",
        }),
      };
      const plugin = omenaCss({
        cwd: root,
        configFile: false,
        engine,
        moduleInterface: false,
        requireDiskSource: false,
        sourceMap: false,
      });

      await expect(
        plugin.transform.call(
          useVirtualInput
            ? { getCombinedSourcemap: () => upstreamRewriteMap(stylePath, diskSource) }
            : {},
          useVirtualInput ? virtualSource : diskSource,
          stylePath,
        ),
      ).rejects.toThrow("returned an invalid build-snapshot target-source digest");
    },
  );

  it("builds disk-backed bytes with a dynamic omena.config.cjs", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-dynamic-config-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const diskSource = ".root { color: red; }\n";
    fs.writeFileSync(stylePath, diskSource);
    fs.writeFileSync(path.join(root, "omena.config.cjs"), "module.exports = { passes: [] };\n");
    const plugin = omenaCss({
      cwd: root,
      engine: byteOutputEngine(true),
      moduleInterface: false,
      sourceMap: false,
    });

    const result = await plugin.transform.call({}, diskSource, stylePath);

    expect(Buffer.from(result!.code)).toEqual(Buffer.from(".root{color:red;}\n"));
    expect(result?.map).toBeNull();
    const [summary] = await readBuildSummary(plugin);
    expect(summary?.sourceProvenance).toMatchObject({
      classification: "disk-backed",
      diskDigest: null,
      inputDigest: null,
      reason: "dynamicBuildConfigurationDependencies",
    });
  });

  it("analyzes an upstream virtual source by default and records mapped provenance", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-virtual-map-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const diskSource = ".root { color: red; }\n";
    const marker = ":root { --upstream-virtual-marker: active; }\n";
    const virtualSource = `${marker}${diskSource}`;
    const buildInputs: string[] = [];
    fs.writeFileSync(stylePath, diskSource);
    const host = bundlerHostMock({ root: "root-token" });
    const buildSnapshotIdentity = vi.fn(host.buildSnapshotIdentity);
    const engine = {
      ...host,
      buildSnapshotIdentity,
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
        const [source] = JSON.parse(sourcesJson) as BuildSource[];
        buildInputs.push(source!.styleSource);
        return JSON.stringify({
          execution: {
            outputCss: `${source!.styleSource}:root { --omena-output: analyzed; }\n`,
            executedPassIds: [],
          },
        });
      },
    };
    const plugin = omenaCss({ cwd: root, engine, configFile: false });
    const result = await plugin.transform.call(
      {
        getCombinedSourcemap: () => ({
          version: 3,
          file: stylePath,
          sources: [stylePath],
          sourcesContent: [diskSource],
          names: [],
          mappings: ";AAAA",
        }),
      },
      virtualSource,
      stylePath,
    );

    expect(result?.code).toContain("--upstream-virtual-marker: active");
    expect(buildInputs).toEqual([virtualSource]);
    expect(buildSnapshotIdentity).toHaveBeenCalledTimes(2);
    expect(buildSnapshotIdentity.mock.calls[1]?.[0]).toMatchObject({
      adapterEnvironment: {
        sourceProvenance: {
          classification: "virtual-with-map",
          upstreamMapPresent: true,
          upstreamMap: { mappings: ";AAAA", sourcesContent: [diskSource] },
        },
      },
    });
    const [summary] = await readBuildSummary(plugin);
    expect(summary?.sourceProvenance).toMatchObject({
      classification: "virtual-with-map",
      upstreamMapPresent: true,
      upstreamMapSources: [stylePath],
    });
    expect(summary?.sourceProvenance?.diskDigest).toMatch(/^blake3:/u);
    expect(summary?.sourceProvenance?.inputDigest).toMatch(/^blake3:/u);
    expect(summary?.sourceProvenance?.inputDigest).not.toBe(summary?.sourceProvenance?.diskDigest);
  });

  it("analyzes a virtual-only source when no disk mapping is available", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-virtual-only-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const diskSource = ".root { color: red; }\n";
    const virtualSource = `:root { --virtual-only-marker: active; }\n${diskSource}`;
    fs.writeFileSync(stylePath, diskSource);
    const engine = {
      ...bundlerHostMock({ root: "root-token" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
        const [source] = JSON.parse(sourcesJson) as BuildSource[];
        return JSON.stringify({
          execution: {
            outputCss: `${source!.styleSource}:root { --omena-output: analyzed; }\n`,
            executedPassIds: [],
          },
        });
      },
    };
    const plugin = omenaCss({ cwd: root, engine, configFile: false });

    const result = await plugin.transform.call({}, virtualSource, stylePath);

    expect(result?.code).toContain("--virtual-only-marker: active");
    const [summary] = await readBuildSummary(plugin);
    expect(summary?.sourceProvenance).toMatchObject({
      classification: "virtual-only",
      upstreamMapPresent: false,
      upstreamMapSources: [],
    });
    expect(summary?.sourceProvenance?.diskDigest).toMatch(/^blake3:/u);
  });

  it("rejects a foreign mapped source even when its sourcesContent matches disk", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-foreign-map-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const foreignPath = path.join(root, "Foreign.module.css");
    const diskSource = ".root { color: red; }\n";
    const virtualSource = `:root { --foreign-map-marker: active; }\n${diskSource}`;
    fs.writeFileSync(stylePath, diskSource);
    const plugin = omenaCss({
      cwd: root,
      engine: {
        ...bundlerHostMock({ root: "root-token" }),
        summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
        buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
          const [source] = JSON.parse(sourcesJson) as BuildSource[];
          return JSON.stringify({
            execution: { outputCss: `${source!.styleSource}/* analyzed */\n`, executedPassIds: [] },
          });
        },
      },
      configFile: false,
    });

    await plugin.transform.call(
      {
        getCombinedSourcemap: () => ({
          version: 3,
          file: stylePath,
          sources: [stylePath, foreignPath],
          sourcesContent: [diskSource, diskSource],
          names: [],
          mappings: ";ACAA",
        }),
      },
      virtualSource,
      stylePath,
    );

    const [summary] = await readBuildSummary(plugin);
    expect(summary?.sourceProvenance).toMatchObject({
      classification: "virtual-only",
      upstreamMapPresent: false,
      upstreamMapSources: [],
    });
  });

  it("rejects an identity source map as upstream rewrite provenance", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-identity-map-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const diskSource = ".root { color: red; }\n";
    const virtualSource = `${diskSource}/* virtual tail */\n`;
    fs.writeFileSync(stylePath, diskSource);
    const plugin = omenaCss({
      cwd: root,
      engine: {
        ...bundlerHostMock({ root: "root-token" }),
        summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
        buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
          const [source] = JSON.parse(sourcesJson) as BuildSource[];
          return JSON.stringify({
            execution: { outputCss: `${source!.styleSource}/* analyzed */\n`, executedPassIds: [] },
          });
        },
      },
      configFile: false,
    });

    await plugin.transform.call(
      {
        getCombinedSourcemap: () => ({
          version: 3,
          file: stylePath,
          sources: [stylePath],
          sourcesContent: [diskSource],
          names: [],
          mappings: "AAAA",
        }),
      },
      virtualSource,
      stylePath,
    );

    const [summary] = await readBuildSummary(plugin);
    expect(summary?.sourceProvenance).toMatchObject({
      classification: "virtual-only",
      upstreamMapPresent: false,
      upstreamMapSources: [],
    });
  });

  it("retains disk-source matching as an explicit strict opt-in", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-strict-disk-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const diskSource = ".root { color: red; }\n";
    const virtualSource = `:root { --strict-marker: active; }\n${diskSource}`;
    const warn = vi.fn();
    const build = vi.fn(() =>
      JSON.stringify({ execution: { outputCss: virtualSource, executedPassIds: [] } }),
    );
    fs.writeFileSync(stylePath, diskSource);
    const plugin = omenaCss({
      cwd: root,
      configFile: false,
      requireDiskSource: true,
      engine: {
        ...bundlerHostMock({ root: "root-token" }),
        summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
        buildStyleSourcesWithContextJson: build,
      },
    });

    await expect(plugin.transform.call({ warn }, virtualSource, stylePath)).resolves.toBeNull();
    expect(warn).toHaveBeenCalledWith(expect.stringContaining("strict disk-source mode"));
    expect(build).not.toHaveBeenCalled();
  });

  it("distinguishes a direct disk load from a transformed input with a map", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-lane-scope-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const diskSource = ".root { color: red; }\n";
    const virtualSource = `:root { --build-lane-marker: active; }\n${diskSource}`;
    const buildInputs: string[] = [];
    fs.writeFileSync(stylePath, diskSource);
    const engine = {
      ...bundlerHostMock({ root: "root-token" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
        const [source] = JSON.parse(sourcesJson) as BuildSource[];
        buildInputs.push(source!.styleSource);
        return JSON.stringify({
          execution: {
            outputCss: `${source!.styleSource}/* analyzed */\n`,
            executedPassIds: [],
          },
        });
      },
    };
    const servePlugin = omenaCss({ cwd: root, configFile: false, engine });
    servePlugin.configResolved({ root, command: "serve" });
    const runtimeId = await servePlugin.resolveId(stylePath);
    const runtimeModule = await servePlugin.load(runtimeId!);

    expect((runtimeModule as ViteTransformResult)?.code).not.toContain("--build-lane-marker");

    const buildPlugin = omenaCss({ cwd: root, configFile: false, engine });
    buildPlugin.configResolved({ root, command: "build" });
    const buildResult = await buildPlugin.transform.call(
      {
        getCombinedSourcemap: () => ({
          version: 3,
          file: stylePath,
          sources: [stylePath],
          sourcesContent: [diskSource],
          names: [],
          mappings: ";AAAA",
        }),
      },
      virtualSource,
      stylePath,
    );

    expect(buildInputs).toEqual([diskSource, virtualSource]);
    expect(buildResult?.code).toContain("--build-lane-marker");
  });

  it("keeps original positions through a provided input and rejects missing or stale map links", async () => {
    const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-map-")));
    tempRoots.push(root);
    const style = path.join(root, "Button.module.css");
    const disk = ".used{color:red}\n\n\n\n.used{color:red}";
    fs.writeFileSync(style, disk);
    const engine = {
      ...diskByteProbeEngine(),
      ...bundlerHostMock({ used: "_used" }),
      buildStyleSourcesWithContextJson: (_targetPath: string, sources: string) => {
        const [{ styleSource }] = JSON.parse(sources);
        return JSON.stringify({
          execution: { outputCss: styleSource },
          sourceMapV3: {
            version: 3,
            file: style,
            sources: [style],
            sourcesContent: [styleSource],
            names: [],
            mappings: ";AACA",
          },
        });
      },
    };
    let map: SourceMapV3 | undefined = upstreamRewriteMap(style, disk);
    let code = "/* marker */\n.used{color:red}";
    const provider = vi.fn(() => ({
      code,
      map,
      dependencies: [],
    }));
    const plugin = omenaCss({ cwd: root, engine, styleInput: provider, configFile: false });
    plugin.configResolved({ root, command: "serve" });
    const owner = (await plugin.resolveId(style))!;
    const js = await plugin.load(owner);
    const { id } = await resolveRenderedAsset(plugin, owner, js);
    await expect(plugin.load(id)).resolves.toMatchObject({
      map: { mappings: ";AAAA", sources: [style], sourcesContent: [disk] },
    });
    const cssModule = { id };
    const invalidateModule = vi.fn();
    const event = {
      file: style,
      modules: [],
      server: {
        ws: { send: vi.fn() },
        moduleGraph: {
          getModuleById: (key: string) => (key === id ? cssModule : undefined),
          invalidateModule,
        },
      },
    };
    map = { ...upstreamRewriteMap(style, disk), mappings: ";AAIA" };
    await expect(plugin.handleHotUpdate(event)).resolves.toEqual([cssModule]);
    await expect(plugin.load(id)).resolves.toMatchObject({ map: { mappings: ";AAIA" } });
    await expect(plugin.handleHotUpdate(event)).resolves.toEqual([]);
    expect(invalidateModule).toHaveBeenCalledExactlyOnceWith(cssModule);
    map = upstreamRewriteMap(style, "stale");
    await plugin.load(owner);
    await expect(plugin.load(id)).resolves.toMatchObject({ map: null });
    map = undefined;
    await plugin.load(owner);
    await expect(plugin.load(id)).resolves.toMatchObject({ map: null });
    expect(provider).toHaveBeenCalledTimes(5);
    // A prior source map is itself an input. A zero-byte edit can still
    // change the only mapping originating in the emitted file.
    code = disk;
    map = upstreamRewriteMap(style, disk);
    await plugin.load(owner);
    await expect(plugin.load(id)).resolves.toMatchObject({ map: { mappings: ";AAAA" } });
    map = { ...map, mappings: ";AAIA" };
    await expect(plugin.handleHotUpdate(event)).resolves.toEqual([cssModule]);
    await expect(plugin.load(id)).resolves.toMatchObject({ map: { mappings: ";AAIA" } });
    await expect(plugin.handleHotUpdate(event)).resolves.toEqual([]);
    map = upstreamRewriteMap(style, "stale");
    await expect(plugin.handleHotUpdate(event)).resolves.toEqual([cssModule]);
    await expect(plugin.load(id)).resolves.toMatchObject({ map: null });
    const { specifier } = renderedParts(js);
    await expect(plugin.resolveId(specifier, "unrelated")).rejects.toThrow(/unrelated/i);
    await expect(plugin.resolveId(id, "unrelated")).rejects.toThrow(/unrelated/i);
    fs.writeFileSync(id, ".collision{}");
    await expect(plugin.load(id)).rejects.toThrow(/collision/);
    await expect(plugin.load(owner)).rejects.toThrow(/collision/);
    plugin.closeBundle();
    await expect(plugin.load(id)).resolves.toBeNull();
    await expect(plugin.load(owner)).resolves.toBeNull();
  });

  it("discards late editor reads, cancels in-flight work on close, and never replaces part of a failed group", async () => {
    const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-revision-")));
    tempRoots.push(root);
    const files = ["a.module.css", "b.module.css"].map((name) => path.join(root, name));
    const [first, second] = files as [string, string];
    const dependency = path.join(root, "tokens.json");
    fs.writeFileSync(dependency, "{}");
    for (const file of files) fs.writeFileSync(file, ".used{color:red}");
    const engine = { ...diskByteProbeEngine(), ...bundlerHostMock({ used: "_used" }) };
    let fail = false;
    const plugin = omenaCss({
      cwd: root,
      engine,
      configFile: false,
      styleInput: ({ id, code }: { id: string; code: string }) => {
        if (fail && id === second) throw new Error("failed second input");
        return { code, dependencies: [dependency] };
      },
    });
    plugin.configResolved({ root, command: "serve" });
    const ids: string[] = [];
    for (const file of files) {
      const owner = (await plugin.resolveId(file))!;
      ids.push((await resolveRenderedAsset(plugin, owner, await plugin.load(owner))).id);
    }
    const started = Promise.withResolvers<void>();
    const old = Promise.withResolvers<string>();
    const late = plugin.handleHotUpdate({
      file: first,
      read: () => {
        started.resolve();
        return old.promise;
      },
      modules: [],
    });
    await started.promise;
    await plugin.handleHotUpdate({
      file: first,
      read: async () => ".used{color:blue}",
      modules: [],
    });
    old.resolve(".used{color:orange}");
    await late;
    await expect(plugin.load(ids[0]!)).resolves.toMatchObject({
      code: expect.stringContaining("blue"),
    });
    fail = true;
    for (const file of files) fs.writeFileSync(file, ".used{color:green}");
    await expect(plugin.handleHotUpdate({ file: dependency, modules: [] })).rejects.toThrow(
      "failed second input",
    );
    const summary = (await plugin.resolveId(VIRTUAL_MODULE_ID))!;
    expect(await plugin.load(summary)).toContain('"current":false');
    await expect(plugin.load(ids[0]!)).resolves.toMatchObject({
      code: expect.stringContaining("blue"),
    });
    await expect(plugin.load(ids[1]!)).resolves.toMatchObject({
      code: expect.stringContaining("red"),
    });
    fail = false;
    // A reload may observe the published pair, never a partial rebuild.
    await plugin.load((await plugin.resolveId(first))!);
    await expect(plugin.load(ids[0]!)).resolves.toMatchObject({
      code: expect.stringContaining("blue"),
    });
    await plugin.handleHotUpdate({ file: second, modules: [] });
    for (const id of ids)
      await expect(plugin.load(id)).resolves.toMatchObject({
        code: expect.stringContaining("green"),
      });
    expect(await plugin.load(summary)).not.toContain('"current":false');
    const stop = Promise.withResolvers<string>();
    const closing = plugin.handleHotUpdate({ file: first, read: () => stop.promise, modules: [] });
    plugin.closeBundle();
    stop.resolve(".used{color:orange}");
    await closing;
    expect(await plugin.load(summary)).toBe("export default [];\n");
    await expect(plugin.load(ids[0]!)).resolves.toBeNull();
  });

  it("watches earlier missing config candidates and restores the original input after removal", async () => {
    const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-config-")));
    tempRoots.push(root);
    const style = path.join(root, "card.module.css");
    const selected = path.join(root, "omena.config.json");
    const priority = path.join(root, "omena.toml");
    fs.writeFileSync(style, ".used{color:red}");
    fs.writeFileSync(selected, JSON.stringify({ passes: ["comment-strip"] }));
    const engine = {
      ...diskByteProbeEngine(),
      ...bundlerHostMock({ used: "_used" }),
      buildStyleSourcesWithContextJson(_: string, _sources: string, passes: string[]) {
        return JSON.stringify({
          execution: { outputCss: passes.includes("comment-strip") ? "red" : "blue" },
        });
      },
    };
    const plugin = omenaCss({ cwd: root, engine });
    plugin.configResolved({ root, command: "serve" });
    const owner = (await plugin.resolveId(style))!;
    const addWatchFile = vi.fn();
    const { id } = await resolveRenderedAsset(
      plugin,
      owner,
      await plugin.load.call({ addWatchFile }, owner),
    );
    expect(addWatchFile).toHaveBeenCalledWith(priority);
    expect(addWatchFile).toHaveBeenCalledWith(selected);
    expect(addWatchFile).not.toHaveBeenCalledWith(path.join(root, "omena.config.toml"));
    await expect(plugin.load(id)).resolves.toMatchObject({ code: "red" });
    fs.writeFileSync(priority, "passes = []");
    await plugin.handleHotUpdate({ file: priority, modules: [] });
    await expect(plugin.load(id)).resolves.toMatchObject({ code: "blue" });
    fs.unlinkSync(priority);
    await plugin.handleHotUpdate({ file: priority, modules: [] });
    await expect(plugin.load(id)).resolves.toMatchObject({ code: "red" });
    plugin.closeBundle();
  });

  it("carries a shared edit through overlapping updates, with one provider read per input", async () => {
    const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-readers-")));
    tempRoots.push(root);
    const [a, b, dep] = ["a.module.css", "b.module.css", "dep.module.css"].map((name) =>
      path.join(root, name),
    ) as [string, string, string];
    for (const f of [a, b, dep]) fs.writeFileSync(f, ".used{color:red}");
    const provider = vi.fn(({ code }: { code: string }) => ({ code, dependencies: [] }));
    let fail = false;
    const engine = {
      ...diskByteProbeEngine(),
      ...bundlerHostMock({ used: "_used" }),
      buildStyleSourcesWithContextJson(target: string, sources: string) {
        const [style, shared] = JSON.parse(sources);
        if (fail && target === a) throw new Error("shared edit failed");
        return JSON.stringify({
          execution: { outputCss: style.styleSource + " " + shared.styleSource },
        });
      },
    };
    const plugin = omenaCss({
      cwd: root,
      configFile: false,
      engine,
      sources: [dep],
      styleInput: provider,
    });
    plugin.configResolved({ root, command: "serve" });
    const owners = await Promise.all([a, b].map(async (f) => (await plugin.resolveId(f))!));
    const ids = await Promise.all(
      owners.map(
        async (owner) => (await resolveRenderedAsset(plugin, owner, await plugin.load(owner))).id,
      ),
    );
    provider.mockClear();
    for (const failure of [true, false]) {
      fail = failure;
      const waiting = Promise.withResolvers<void>();
      const read = Promise.withResolvers<string>();
      const old = plugin.handleHotUpdate({
        file: dep,
        modules: [],
        read: () => {
          waiting.resolve();
          return read.promise;
        },
      });
      await waiting.promise;
      expect(provider).not.toHaveBeenCalled();
      const next = plugin.handleHotUpdate({
        file: a,
        modules: [],
        read: async () => ".used{color:green}",
      });
      read.resolve(".used{color:blue}");
      const both = Promise.all([old, next]);
      if (failure) {
        await expect(both).rejects.toThrow("shared edit failed");
        expect(provider).toHaveBeenCalledTimes(3);
        for (const id of ids)
          await expect(plugin.load(id)).resolves.toMatchObject({
            code: ".used{color:red} .used{color:red}",
          });
        fail = false;
        // Neither A's overlay nor the shared edit was on disk. Repair
        // only B and recover both pending inputs in the next publication.
        await plugin.handleHotUpdate({ file: b, modules: [] });
        await expect(plugin.load(ids[0]!)).resolves.toMatchObject({
          code: ".used{color:green} .used{color:blue}",
        });
        await expect(plugin.load(ids[1]!)).resolves.toMatchObject({
          code: ".used{color:red} .used{color:blue}",
        });
      } else {
        await both;
        await expect(plugin.load(ids[0]!)).resolves.toMatchObject({
          code: ".used{color:green} .used{color:blue}",
        });
        await expect(plugin.load(ids[1]!)).resolves.toMatchObject({
          code: ".used{color:red} .used{color:blue}",
        });
        expect(provider).toHaveBeenCalledTimes(3);
      }
      provider.mockClear();
    }
    // Both providers fail before reaching the edited dependency. Its
    // unsaved event bytes must survive until the first successful read.
    for (const overwrite of [false, true]) {
      provider.mockImplementation(() => {
        throw new Error("before dependency");
      });
      await expect(
        plugin.handleHotUpdate({ file: dep, modules: [], read: async () => ".used{color:gold}" }),
      ).rejects.toThrow("before dependency");
      if (overwrite) fs.writeFileSync(dep, ".used{color:cyan}");
      provider.mockImplementation(({ code }) => ({ code, dependencies: [] }));
      await plugin.handleHotUpdate({ file: b, modules: [] });
      for (const id of ids)
        await expect(plugin.load(id)).resolves.toMatchObject({
          code: ".used{color:red} .used{color:" + (overwrite ? "cyan" : "gold") + "}",
        });
    }
    plugin.closeBundle();
  });

  it("pushes value changes and invalidates only the runtime dependency set on shape changes", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-export-delta-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    fs.writeFileSync(stylePath, ".used { color: red; }");
    const runtimeImporter = { id: path.join(root, "App.tsx") };
    const runtimeModule = { id: "runtime", importers: new Set([runtimeImporter]) };
    const cssModule = { id: "asset" };
    const invalidateModule = vi.fn();
    const send = vi.fn();
    const engine = {
      ...bundlerHostMock((request) => {
        const source = request.styleSources[0]?.styleSource ?? "";
        if (source.includes("shape")) return { used: "_used_blue", icon: "_icon_1" };
        return { used: source.includes("blue") ? "_used_blue" : "_used_red" };
      }),
      summarizeTransformBundleFromSourceJson: () =>
        JSON.stringify({ plannedPassIds: ["class-name-rewrite"] }),
      buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
        const [source] = JSON.parse(sourcesJson) as Array<{ styleSource: string }>;
        return JSON.stringify({
          execution: { outputCss: source!.styleSource, executedPassIds: ["class-name-rewrite"] },
          sourceMapV3: { version: 3, sources: [stylePath], names: [], mappings: "AAAA" },
        });
      },
    };
    const plugin = omenaCss({ cwd: root, engine, configFile: false });
    plugin.configResolved({ root, command: "serve" });
    const runtimeId = await plugin.resolveId(stylePath);
    expect(runtimeId).toBeTruthy();
    const initialModule = await plugin.load(runtimeId!);
    expect((await evaluateRuntime(initialModule)).used).toBe("_used_red");

    const ctx = {
      file: stylePath,
      modules: [],
      server: {
        ws: { send },
        moduleGraph: {
          getModuleById: (id) => (id.endsWith(".css") ? cssModule : runtimeModule),
          invalidateModule,
        },
      },
    };
    fs.writeFileSync(stylePath, ".used { color: blue; }");
    await expect(plugin.handleHotUpdate(ctx)).resolves.toEqual([runtimeModule, cssModule]);
    expect(send).toHaveBeenLastCalledWith(
      expect.objectContaining({
        data: expect.objectContaining({
          decision: "valueChanged",
          classExports: { used: "_used_blue" },
          valueExports: {},
        }),
      }),
    );
    expect(invalidateModule).toHaveBeenCalledWith(runtimeModule);
    expect(invalidateModule).not.toHaveBeenCalledWith(runtimeImporter);

    fs.writeFileSync(stylePath, ".used { color: shape; } .icon { display: block; }");
    await expect(plugin.handleHotUpdate(ctx)).resolves.toEqual([
      runtimeModule,
      runtimeImporter,
      cssModule,
    ]);
    expect(invalidateModule).toHaveBeenCalledWith(runtimeModule);
    expect(invalidateModule).toHaveBeenCalledWith(runtimeImporter);
  });

  it("invalidates the transitive runtime importer closure on shape changes", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-export-closure-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    fs.writeFileSync(stylePath, ".used { color: red; }");
    const thirdHop = { id: path.join(root, "entry.ts") };
    const secondHop = { id: path.join(root, "middle.ts"), importers: new Set([thirdHop]) };
    const firstHop = { id: path.join(root, "leaf.ts"), importers: new Set([secondHop]) };
    const runtimeModule = { id: "runtime", importers: new Set([firstHop]) };
    const invalidateModule = vi.fn();
    const engine = {
      ...bundlerHostMock((request) => {
        const source = request.styleSources[0]?.styleSource ?? "";
        return source.includes("shape")
          ? { used: "used-token", added: "added-token" }
          : { used: "used-token" };
      }),
      summarizeTransformBundleFromSourceJson: () =>
        JSON.stringify({ plannedPassIds: ["class-name-rewrite"] }),
      buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
        const [source] = JSON.parse(sourcesJson) as BuildSource[];
        return JSON.stringify({
          execution: { outputCss: source!.styleSource, executedPassIds: ["class-name-rewrite"] },
          sourceMapV3: { version: 3, sources: [stylePath], names: [], mappings: "AAAA" },
        });
      },
    };
    const plugin = omenaCss({ cwd: root, engine, configFile: false });
    plugin.configResolved({ root, command: "serve" });
    const runtimeId = await plugin.resolveId(stylePath);
    await plugin.load(runtimeId!);
    fs.writeFileSync(stylePath, ".used { color: shape; } .added { display: block; }");

    const invalidated = await plugin.handleHotUpdate({
      file: stylePath,
      modules: [],
      server: {
        moduleGraph: {
          getModuleById: () => runtimeModule,
          invalidateModule,
        },
      },
    });

    expect(invalidated).toEqual([runtimeModule, firstHop, secondHop, thirdHop]);
    expect(invalidateModule.mock.calls.map(([module]) => module)).toEqual([
      runtimeModule,
      firstHop,
      secondHop,
      thirdHop,
    ]);
  });

  it("exposes colliding class and value exports through distinct runtime families", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-export-families-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.css");
    const source = ":export { button: #0af; } .button { color: red; }";
    fs.writeFileSync(stylePath, source);
    const warn = vi.fn();
    const engine = {
      ...bundlerHostMock({ button: "_Ab1cdE_button" }, { button: "#0af" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: () =>
        JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } }),
    };
    const plugin = omenaCss({ cwd: root, engine, configFile: false });
    plugin.configResolved({ root, command: "serve" });

    const runtimeId = await plugin.resolveId(stylePath);
    expect(runtimeId).toBeTruthy();
    const loaded = await plugin.load.call({ warn }, runtimeId!);
    const runtime = await evaluateRuntime(loaded);
    expect(runtime.default).toBe(runtime.classExports);
    expect(runtime.classExports).toEqual({ button: "_Ab1cdE_button" });
    expect(runtime.valueExports).toEqual({ button: "#0af" });
    expect(Object.hasOwn(runtime, "button")).toBe(false);
    expect(warn).toHaveBeenCalledWith(expect.stringContaining("exportNamespaceCollision"));
  });

  it("binds noncolliding named exports to their runtime family", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-value-family-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Theme.module.css");
    const source = ":export { themeColor: #0af; spacing: 8px; } .button { color: red; }";
    fs.writeFileSync(stylePath, source);
    const engine = {
      ...bundlerHostMock({ button: "_Ab1cdE_button" }, { spacing: "8px", themeColor: "#0af" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: () =>
        JSON.stringify({ execution: { outputCss: source, executedPassIds: [] } }),
    };
    const plugin = omenaCss({ cwd: root, engine, configFile: false });
    plugin.configResolved({ root, command: "serve" });

    const runtimeId = await plugin.resolveId(stylePath);
    expect(runtimeId).toBeTruthy();
    const loaded = await plugin.load(runtimeId!);
    const runtime = await evaluateRuntime(loaded);
    expect(runtime.default).toBe(runtime.classExports);
    expect(runtime.button).toBe("_Ab1cdE_button");
    expect(runtime.spacing).toBe("8px");
    expect(runtime.themeColor).toBe("#0af");
    expect(runtime.default).toEqual({ button: "_Ab1cdE_button" });
    expect(runtime.valueExports).toEqual({ spacing: "8px", themeColor: "#0af" });
  });

  it("watches additional sources and rebuilds their cached target on dependency edits", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-dependency-hmr-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "App.module.scss");
    const dependencyPath = path.join(root, "tokens.module.scss");
    const source = '@use "./tokens.module.scss";\n.button { color: tokens.$brand; }';
    const fixedTimestamp = new Date("2026-01-02T03:04:05.000Z");
    const addWatchFile = vi.fn();
    const send = vi.fn();
    const buildSources: BuildSource[][] = [];
    const engine = {
      ...bundlerHostMock({ button: "_button_0" }),
      summarizeTransformBundleFromSourceJson: () =>
        JSON.stringify({ plannedPassIds: ["scss-module-evaluate"] }),
      buildStyleSourcesWithContextJson: (_targetPath: string, sourcesJson: string) => {
        const sources = JSON.parse(sourcesJson) as BuildSource[];
        buildSources.push(sources);
        const dependency = sources.find(({ stylePath }) => stylePath === dependencyPath);
        return JSON.stringify({
          execution: {
            outputCss: `.button{color:${dependency?.styleSource.includes("blue") ? "blue" : "red"}}`,
            executedPassIds: ["scss-module-evaluate"],
          },
        });
      },
    };
    fs.writeFileSync(stylePath, source);
    fs.writeFileSync(dependencyPath, "$brand: red;");
    fs.utimesSync(dependencyPath, fixedTimestamp, fixedTimestamp);

    const plugin = omenaCss({
      cwd: root,
      configFile: false,
      engine,
      sources: [dependencyPath],
    });
    plugin.configResolved({ root, command: "serve" });
    const runtimeId = await plugin.resolveId(stylePath);
    const loaded = await plugin.load.call({ addWatchFile }, runtimeId!);
    const asset = await resolveRenderedAsset(plugin, runtimeId!, loaded);
    expect(addWatchFile).toHaveBeenCalledWith(fs.realpathSync.native(dependencyPath));

    fs.writeFileSync(dependencyPath, "$brand: blue;");
    fs.utimesSync(dependencyPath, fixedTimestamp, fixedTimestamp);
    await expect(
      plugin.handleHotUpdate({
        file: dependencyPath,
        modules: [],
        server: { ws: { send }, moduleGraph: { getModuleById: (id) => ({ id }) } },
      }),
    ).resolves.toEqual([{ id: asset.id }]);

    expect(buildSources).toHaveLength(2);
    expect(buildSources[1]).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ stylePath: dependencyPath, styleSource: "$brand: blue;" }),
      ]),
    );
    expect(send).not.toHaveBeenCalled();
    await expect(plugin.load(asset.id)).resolves.toMatchObject({ code: ".button{color:blue}" });
  });

  it("invalidates changed style modules and keeps the latest rapid-edit result", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "omena-vite-plugin-hmr-"));
    tempRoots.push(root);
    const stylePath = path.join(root, "Button.module.scss");
    fs.writeFileSync(stylePath, ".used { color: red; }");
    const module = { id: stylePath };
    const invalidateModule = vi.fn();
    const engine = {
      ...bundlerHostMock({ used: "_used_0" }),
      summarizeTransformBundleFromSourceJson: () => JSON.stringify({ plannedPassIds: [] }),
      buildStyleSourcesWithContextJson: async (_targetPath: string, sourcesJson: string) => {
        const [source] = JSON.parse(sourcesJson) as Array<{ styleSource: string }>;
        if (source.styleSource.includes("red")) {
          await new Promise((resolve) => setTimeout(resolve, 20));
        }
        return JSON.stringify({
          execution: {
            outputCss: source.styleSource
              .replace(/\s+/g, "")
              .replace("red", "built-red")
              .replace("blue", "built-blue"),
            executedPassIds: [],
          },
          sourceMapV3: { version: 3, sources: [stylePath], names: [], mappings: "AAAA" },
        });
      },
    };
    const plugin = omenaCss({ cwd: root, engine, configFile: false, requireDiskSource: false });
    const ctx = {
      file: stylePath,
      modules: [module],
      server: { moduleGraph: { invalidateModule } },
    };

    const firstUpdate = plugin.handleHotUpdate(ctx);
    fs.writeFileSync(stylePath, ".used { color: blue; }");
    const secondUpdate = plugin.handleHotUpdate(ctx);

    await Promise.all([firstUpdate, secondUpdate]);
    const transformed = await plugin.transform.call(
      {},
      fs.readFileSync(stylePath, "utf8"),
      stylePath,
    );

    expect(invalidateModule).toHaveBeenCalledWith(module);
    expect(transformed?.code).toContain("built-blue");
    expect(transformed?.code).not.toContain("built-red");
    const resolvedId = await plugin.resolveId(VIRTUAL_MODULE_ID);
    expect(resolvedId).toBe(`\0${VIRTUAL_MODULE_ID}`);
    const virtualModule = await plugin.load(resolvedId!);
    expect(virtualModule).toContain(stylePath);
  });
});

// Node exercises the JS namespace here. The Vite browser gate loads the
// same side-effect import through the actual CSS and asset pipeline.
function renderedParts(loaded: unknown) {
  const code = (loaded as ViteTransformResult)?.code;
  if (!code) throw new Error("Missing CSS Module runtime");
  const [sideEffect, ...body] = code.split("\n");
  const match = /^import "(virtual:omena-css\/asset\/[a-f0-9]{64})";$/u.exec(sideEffect!);
  if (!match) throw new Error("Missing ordinary CSS import");
  return { specifier: match[1]!, bindings: body.join("\n") };
}

async function resolveRenderedAsset(plugin: OmenaVitePlugin, owner: string, loaded: unknown) {
  const { specifier } = renderedParts(loaded);
  const result: unknown = await plugin.resolveId(specifier, owner);
  expect(result).toMatchObject({ moduleSideEffects: "no-treeshake" });
  const asset = result as { id: string };
  expect(asset.id).toMatch(/\.omena-[a-f0-9]{64}\.css$/u);
  expect(asset.id).not.toContain(".module.css");
  return asset;
}

async function evaluateRuntime(loaded: unknown): Promise<Record<string, unknown>> {
  const { bindings } = renderedParts(loaded);
  return import(`data:text/javascript;base64,${Buffer.from(bindings).toString("base64")}`);
}
