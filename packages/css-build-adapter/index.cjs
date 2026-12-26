const fs = require("node:fs");
const { isDeepStrictEqual } = require("node:util");
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const { SourceMapConsumer, SourceMapGenerator } = require("source-map-js");

const DEFAULT_INCLUDE = /\.module\.(css|scss|less)$/;
const CSS_MODULE_PATH = /\.module\.(css|scss|less)$/;
const REPO_ROOT = path.resolve(__dirname, "../..");
const ABSENT_JSON_ARGUMENT = "";
const BUILD_CONFIG_SNAPSHOT = Symbol("omena.build-config-snapshot");

const MINIFY_PASS_IDS = Object.freeze(require("./semantic-minify-pass-ids.json"));

const TREE_SHAKE_PASS_IDS = [
  "tree-shake-class",
  "tree-shake-keyframes",
  "tree-shake-value",
  "tree-shake-custom-property",
];

function createOmenaBuildState(options = {}, overrides = {}) {
  return {
    root: options.cwd ?? process.cwd(),
    command: overrides.command ?? "build",
    cache: new Map(),
    generations: new Map(),
    // Kept for the public state shape; configuration snapshots are intentionally reloaded per build.
    configPromise: null,
    enginePromise: null,
    cacheMetrics: {
      hits: 0,
      misses: 0,
      bypasses: 0,
      digestComputations: 0,
      digestComputeNanoseconds: 0n,
      builds: 0,
      buildNanoseconds: 0n,
    },
  };
}

async function rebuildAndCache(filePath, source, options, state, identityContext = {}) {
  const generation = (state.generations.get(filePath) ?? 0) + 1;
  state.generations.set(filePath, generation);
  const prepared = await prepareOmenaBuild(
    filePath,
    source,
    options,
    state,
    identityContext,
    generation,
  );
  let snapshot = await resolveBuildSnapshotIdentity(prepared, options, state, identityContext);
  const cached = state.cache.get(filePath);
  if (
    snapshot.cacheable &&
    cached?.buildSnapshotDigest != null &&
    cached.buildSnapshotDigest === snapshot.identity.digest &&
    cached.engine === options.engine &&
    isDeepStrictEqual(cached.inputs, snapshot.inputs)
  ) {
    state.cacheMetrics.hits += 1;
    if (
      identityContext.stage &&
      state.generations.get(filePath) === generation &&
      identityContext.isCurrent()
    ) {
      identityContext.stage({ ...cached });
    }
    return cached.output;
  }
  if (snapshot.cacheable) {
    state.cacheMetrics.misses += 1;
  } else {
    state.cacheMetrics.bypasses += 1;
  }

  const buildStartedAt = process.hrtime.bigint();
  const output = await executePreparedOmenaBuild(prepared, options, state);
  // A narrower policy can preserve passes (for example unverified usage).
  // Keep the live output, but never cache a different execution under the
  // proposed target plan. An absent plan on an older engine is not evidence.
  if (
    snapshot.cacheable &&
    options.targetQuery &&
    (!Array.isArray(snapshot.identity.orderedPassIds) ||
      !isDeepStrictEqual(
        snapshot.identity.orderedPassIds,
        output.summary.execution?.orderedPassIds,
      ))
  ) {
    snapshot = { cacheable: false, reason: "targetExecutionPlanMismatch" };
    state.cacheMetrics.misses -= 1;
    state.cacheMetrics.bypasses += 1;
  }
  state.cacheMetrics.builds += 1;
  state.cacheMetrics.buildNanoseconds += process.hrtime.bigint() - buildStartedAt;
  if (
    state.generations.get(filePath) === generation &&
    (!identityContext.isCurrent || identityContext.isCurrent())
  ) {
    const entry = {
      inputs: snapshot.cacheable ? snapshot.inputs : undefined,
      // A host can lose closure between loading the facade and extracting
      // its asset. Reuse the exact prepared inputs without invoking any
      // resolver, provider or transform plugin a second time.
      ...(prepared.entryRead && output.summary.execution?.semanticRemovals?.length
        ? {
            entryRead: prepared.entryRead,
            cssRead: prepared.source,
            restore: () =>
              executePreparedOmenaBuild({ ...prepared, entryRead: undefined }, options, state),
          }
        : {}),
      engine: options.engine,
      buildSnapshotDigest: snapshot.cacheable ? snapshot.identity.digest : null,
      buildSnapshotIdentity: snapshot.cacheable ? snapshot.identity : null,
      cacheBypassReason: snapshot.cacheable ? null : snapshot.reason,
      dependencyPaths: preparedDependencyPaths(prepared, options),
      output,
      summary: output.summary,
      updatedAt: Date.now(),
    };
    // A host publishing several related assets can commit the complete set
    // synchronously after validation. No speculative entry escapes on failure.
    if (identityContext.stage) identityContext.stage(entry);
    else state.cache.set(filePath, entry);
  }
  return output;
}

async function runOmenaBuild(filePath, source, options, state) {
  const prepared = await prepareOmenaBuild(filePath, source, options, state);
  return executePreparedOmenaBuild(prepared, options, state);
}

async function resolveOmenaSourceContentDigest(filePath, source, options, state) {
  // A provenance digest is content-only. Resolving the disk version's
  // dependency graph would re-enter an earlier phase with obsolete imports.
  const engine = await resolveOmenaEngine(options, state);
  const prepared = {
    engine,
    filePath,
    source,
    sources: [{ stylePath: filePath, styleSource: source }],
    packageManifests: [],
    passIds: [],
    linked: false,
  };
  const snapshot = await resolveBuildSnapshotIdentity(
    prepared,
    { ...options, targetQuery: undefined },
    state,
  );
  const targetSourceDigest = snapshot.identity?.targetSourceDigest;
  if (!snapshot.cacheable || typeof targetSourceDigest !== "string") {
    return null;
  }
  return targetSourceDigest;
}

async function prepareOmenaBuild(filePath, source, options, state, host = {}, generation = 0) {
  const engine = await resolveOmenaEngine(options, state);
  // A host with explicit resolution supplies the selected input on demand.
  // Candidate files must not run a provider, fail the build or enter its identity.
  const selected =
    host.readDependency &&
    options.moduleInterface !== false &&
    CSS_MODULE_PATH.test(filePath) &&
    engine.planModule &&
    engine.queryModule &&
    (await engine.bundlerHostCapabilities?.())?.capabilities?.includes("moduleInputs");
  const sources = selected
    ? [{ stylePath: path.resolve(filePath), styleSource: source }]
    : await collectStyleSources(filePath, source, options, host.edit?.readDisk);
  const packageManifests = collectPackageManifests(options);
  if (host.capture) {
    for (const input of sources.slice(1)) {
      const { stylePath, styleSource } = input;
      const code = host.edit?.source?.(normalizeFilePath(stylePath), styleSource) ?? styleSource;
      input.styleSource = (await host.capture(stylePath, code, styleSource)).code;
    }
  }
  if (Object.hasOwn(options.context ?? {}, "preprocessedCssPaths")) {
    throw new Error("[omena-css] Input stages must be supplied by the style provider.");
  }
  const plan = await resolvePassIds(options, engine, sources, host, state, generation);
  const preprocessedCssPaths = (host.inputStages ?? [])
    .filter((input) => input.stage === "preprocessed")
    .map((input) => input.id)
    .toSorted();
  if (preprocessedCssPaths.length) {
    await requireInputPlan(engine);
    if (
      options.passes?.some((id) => id === "scss-module-evaluate" || id === "less-module-evaluate")
    ) {
      throw new Error("[omena-css] Cannot request another module evaluation for preprocessed CSS.");
    }
  }
  return {
    engine,
    filePath,
    source,
    sources,
    packageManifests,
    ...plan,
    entryRead: host.entryRead,
    preprocessedCssPaths,
    generation,
  };
}

async function executePreparedOmenaBuild(prepared, options, state) {
  const { engine, filePath, source, sources, packageManifests, passIds } = prepared;
  const projection =
    options.moduleInterface !== false && CSS_MODULE_PATH.test(filePath)
      ? await resolveCssModuleInterface(prepared, options, state)
      : null;
  const moduleInterface = projection?.summary
    ? projection.response
    : decodeLegacyInterface(projection?.response, options.context);
  const context = projection?.summary
    ? null
    : normalizeContext(options, moduleInterface, prepared.preprocessedCssPaths);
  if (prepared.linked && !options.bundle && !moduleInterface?.moduleProjection) {
    throw new Error(
      "[omena-css] Automatic composition requires a module projection from the engine.",
    );
  }
  if (!projection?.summary && prepared.linked && moduleInterface?.moduleProjection) {
    if (
      options.targetQuery ||
      options.legacyEmission ||
      options.context?.classNameRewrites?.length
    ) {
      throw new Error(
        "[omena-css] Linked module identity requires native module-local token selection.",
      );
    }
    context.bundleWorkspaceRoot = path.resolve(state.root);
  }
  const targetOptions = options.targetOptions ?? null;
  const includeSourceMap = options.sourceMap !== false;

  let summary = projection?.summary;
  if (summary) {
    if (summary.stylePath !== path.resolve(filePath))
      throw new Error("[omena-css] Module build returned the wrong stylesheet.");
    if (prepared.linked) validateBundleAdmission(summary);
  } else if (options.targetQuery) {
    if (passIds.length && !engine.supportsTargetPasses) {
      throw new Error(
        "[omena-css] Target queries with extra passes require buildTargetWithPasses support.",
      );
    }
    summary = await engine.buildSourcesForTargetQuery({
      passIds,
      targetPath: filePath,
      sources,
      targetQuery: options.targetQuery,
      targetOptions,
      context,
      packageManifests,
    });
  } else if (prepared.linked) {
    const buildBundleSources = options.legacyEmission
      ? engine.buildBundleSourcesLegacy
      : engine.buildBundleSources;
    if (typeof buildBundleSources !== "function") {
      throw new Error("[omena-css] loaded engine is missing typed bundle support.");
    }
    summary = await buildBundleSources({
      targetPath: filePath,
      sources,
      passIds,
      context,
      packageManifests,
      bundleEntryStylePaths: [filePath],
    });
    validateBundleAdmission(summary);
  } else {
    summary = await engine.buildSources({
      targetPath: filePath,
      sources,
      passIds,
      context,
      packageManifests,
    });
  }

  // The paired engine already checks required passes against each actual
  // input and the final CSS. A non-module dependency in the same plan
  // correctly blocks hashing even when the entry has class exports.
  if (moduleInterface && !projection?.summary) {
    const steps = summary.executionScope?.bundleExecution?.moduleExecutions?.map(
      ({ execution }) => execution,
    ) ?? [summary.execution];
    for (const step of steps) {
      const failed = step?.decisions?.find(
        ({ kind, outcome }) =>
          ["css-modules-class-hashing", "composes-resolution", "value-resolution"].includes(
            outcome?.passId,
          ) &&
          (kind === "rejected" ||
            kind === "rolledBack" ||
            (kind === "blocked" &&
              outcome.passId === "css-modules-class-hashing" &&
              Object.keys(moduleInterface.classExports).length)),
      );
      if (failed)
        throw new Error(
          `[omena-css] Cannot emit a consistent CSS Module for ${filePath}: ${failed.outcome.passId} (${failed.kind}).`,
        );
    }
  }
  const outputCss = summary.outputCss ?? summary.execution?.outputCss;
  if (typeof outputCss !== "string") {
    throw new Error("[omena-css] invalid omena build summary: missing execution.outputCss");
  }

  return {
    code: outputCss,
    map: includeSourceMap
      ? (summary.sourceMapV3 ?? fallbackSourceMap(filePath, source, summary))
      : null,
    summary,
    ...(moduleInterface
      ? {
          ...(projection?.usage ? { usage: projection.usage } : {}),
          classExports: moduleInterface.classExports,
          valueExports: moduleInterface.valueExports,
          namedExports: moduleInterface.namedExports,
          runtimeNamedExports: runtimeNamedExports(moduleInterface),
          typescriptDeclaration: moduleInterface.typescriptDeclaration,
          moduleInterface,
        }
      : {}),
  };
}

async function resolveBuildSnapshotIdentity(prepared, options, state, identityContext = {}) {
  // Destructive builds consume a live native owner. Never let a cache hit
  // stand in for a fresh entry read (even after an identical edit/undo).
  if (prepared.entryRead) return { cacheable: false, reason: "liveEntryRead" };
  const configSnapshot = options[BUILD_CONFIG_SNAPSHOT] ?? directConfigSnapshot(options);
  if (!configSnapshot.cacheable) {
    return { cacheable: false, reason: configSnapshot.reason };
  }
  if (typeof prepared.engine.buildSnapshotIdentity !== "function") {
    return {
      cacheable: false,
      reason: "engineMissingBuildSnapshotIdentity",
    };
  }

  const startedAt = process.hrtime.bigint();
  try {
    const inputs = {
      targetPath: prepared.sources[0].stylePath,
      styleSources: prepared.sources,
      packageManifests: prepared.packageManifests,
      configInputs: configSnapshot.inputs,
      passIds: prepared.passIds,
      targetQuery: options.targetQuery ?? undefined,
      targetOptions: options.targetOptions ?? {},
      adapterEnvironment: {
        ...buildAdapterEnvironment(options, state, identityContext),
        ...(configSnapshot.absent?.length ? { absentConfigCandidates: configSnapshot.absent } : {}),
        bundle: prepared.linked,
        ...(prepared.moduleInputs ? { moduleInputs: prepared.moduleInputs } : {}),
        ...(identityContext.inputStages?.length
          ? { inputStages: identityContext.inputStages }
          : {}),
      },
    };
    const identity = await prepared.engine.buildSnapshotIdentity(inputs);
    state.cacheMetrics.digestComputations += 1;
    state.cacheMetrics.digestComputeNanoseconds += process.hrtime.bigint() - startedAt;
    if (
      identity?.product !== "omena-query.build-snapshot-digest" ||
      typeof identity.digest !== "string" ||
      !identity.digest.startsWith("blake3:")
    ) {
      return { cacheable: false, reason: "invalidBuildSnapshotIdentity" };
    }
    return { cacheable: true, identity, inputs: structuredClone(inputs) };
  } catch (error) {
    state.cacheMetrics.digestComputations += 1;
    state.cacheMetrics.digestComputeNanoseconds += process.hrtime.bigint() - startedAt;
    return {
      cacheable: false,
      reason: `buildSnapshotIdentityError:${error instanceof Error ? error.message : String(error)}`,
    };
  }
}

function directConfigSnapshot(options) {
  if (options.configFile === false) {
    return { cacheable: true, inputs: [], reason: null };
  }
  return {
    cacheable: false,
    inputs: [],
    reason: "untrackedBuildConfiguration",
  };
}

function buildAdapterEnvironment(options, state, identityContext = {}) {
  return {
    schemaVersion: "0",
    product: "omena-css-build-adapter.environment",
    root: path.resolve(options.cwd ?? state.root),
    command: state.command,
    sourceMap: options.sourceMap !== false,
    treeShake: Boolean(options.treeShake),
    bundle: Boolean(options.bundle),
    legacyEmission: Boolean(options.legacyEmission),
    closedStyleWorld: Boolean(options.closedStyleWorld),
    moduleInterface: options.moduleInterface !== false,
    devRuntime: Boolean(options.devRuntime),
    context: options.context ?? null,
    ...(identityContext.sourceProvenance
      ? { sourceProvenance: identityContext.sourceProvenance }
      : {}),
  };
}

function preparedDependencyPaths(prepared, options) {
  const configSnapshot = options[BUILD_CONFIG_SNAPSHOT] ?? directConfigSnapshot(options);
  return [
    ...new Set(
      [
        ...prepared.sources.map(({ stylePath }) => stylePath),
        ...(prepared.entryRead ? [prepared.entryRead.sourcePath] : []),
        ...(prepared.moduleInputs?.decisions.flatMap((d) => [
          ...d.watchPaths,
          ...d.missingCandidates,
        ]) ?? []),
        ...prepared.packageManifests.map(({ packageJsonPath }) => packageJsonPath),
        ...configSnapshot.inputs.map(({ path: inputPath }) => inputPath),
        ...(configSnapshot.absent ?? []),
      ].map(normalizeFilePath),
    ),
  ].toSorted((left, right) => (left < right ? -1 : left > right ? 1 : 0));
}

function validateBundleAdmission(summary) {
  const outcome = summary?.closedWorldOutcome;
  const evidence = summary?.evidence;
  const parity = summary?.closedWorldDecisionParity;
  if (!outcome || !evidence || !parity) {
    throw new Error("[omena-css] bundle response is missing typed closed-world evidence.");
  }
  if (parity.equivalent !== true) {
    throw new Error("[omena-css] bundle response failed closed-world decision parity.");
  }
  if (outcome.status === "open") {
    throw new Error(
      `[omena-css] closed-world bundle admission failed with typed blockers: ${JSON.stringify(outcome.blockers ?? [])}`,
    );
  }
  const admissionGate = evidence.gates?.find((gate) => gate.name === "closedWorldAdmission");
  if (
    outcome.status !== "closed" ||
    evidence.outcomeStatus !== "closed" ||
    !admissionGate?.passed
  ) {
    throw new Error("[omena-css] bundle response did not prove closed-world admission.");
  }
}

// The source is the current importer passed to the transform hook. Never
// infer attributes from resolveId or a later, stripped JavaScript module.
async function readOmenaSourceRequests(state, input, options = {}) {
  const engine = await resolveOmenaEngine(options, state);
  const caps = await engine.bundlerHostCapabilities?.();
  if (
    caps?.protocolVersion !== "0" ||
    !caps.capabilities.includes("sourceRequests") ||
    !engine.sourceRequests
  )
    throw new Error("[omena-css] Source request identity requires a matching Omena engine.");
  const result = await engine.sourceRequests(input);
  if (
    result?.protocolVersion !== "0" ||
    typeof result.complete !== "boolean" ||
    !Array.isArray(result.occurrences)
  )
    throw new Error("[omena-css] Invalid source request projection.");
  return result;
}

// Mapper requests carry text only. Never load project build configuration,
// manifests, filesystem sources, or the transform planner on this path.
async function resolveOmenaModuleDeclaration(state, input, options = {}) {
  const engine = await resolveOmenaEngine(options, state);
  const capabilities = await engine.bundlerHostCapabilities?.();
  if (
    capabilities?.protocolVersion !== "0" ||
    !capabilities.capabilities.includes("localDeclaration")
  ) {
    throw new Error("[omena-css] The active Omena engine does not support local declarations.");
  }
  const revision = (state.generations.get("declaration") ?? 0) + 1;
  state.generations.set("declaration", revision);
  const response = await engine.resolveCssModule({
    view: "declaration",
    snapshotId: { value: revision },
    workspaceRoot: state.root,
    stylePath: input.stylePath,
    styleSources: [input],
    packageManifests: [],
  });
  if (
    response.protocolVersion !== capabilities.protocolVersion ||
    response.snapshotId?.value !== revision ||
    response.moduleId !== input.stylePath ||
    response.moduleProjection?.view !== "declaration" ||
    response.ready ||
    response.moduleProjection.emissions.length ||
    !response.typescriptDeclaration
  ) {
    throw new Error("[omena-css] Expected a local declaration for the current revision.");
  }
  return {
    text: response.typescriptDeclaration,
    bindings: response.moduleProjection.bindings,
    spans: response.moduleProjection.declarationSpans,
  };
}

async function resolveCssModuleInterface(prepared, options, state) {
  const {
    engine,
    filePath,
    sources,
    packageManifests,
    linked,
    preprocessedCssPaths,
    generation,
    passIds,
  } = prepared;
  if (
    typeof engine.bundlerHostCapabilities !== "function" ||
    typeof engine.resolveCssModule !== "function"
  ) {
    throw new Error("[omena-css] loaded engine is missing the bundler host protocol.");
  }
  const capabilities = await engine.bundlerHostCapabilities();
  if (!capabilities.capabilities?.includes("semanticClassExports")) {
    throw new Error("[omena-css] loaded engine does not advertise semantic class exports.");
  }
  if (!capabilities.capabilities?.includes("typedExportNamespaces")) {
    throw new Error("[omena-css] loaded engine does not advertise typed export namespaces.");
  }
  if (
    capabilities.capabilities.includes("moduleProjection") &&
    (!capabilities.capabilities.includes("emitModuleCss") ||
      (linked && !capabilities.capabilities.includes("bundleWorkspaceRoot")))
  ) {
    throw new Error(
      "[omena-css] Incompatible module emitter. Update the native or WASM engine with the adapter.",
    );
  }
  const paired =
    engine.queryModule &&
    capabilities.protocolVersion === "0" &&
    capabilities.capabilities.includes("residentModule") &&
    capabilities.capabilities.includes("moduleBuild");
  if (
    paired &&
    options.legacyEmission &&
    linked &&
    !capabilities.capabilities.includes("moduleBuildLegacy")
  ) {
    throw new Error(
      "[omena-css] Linked legacy emission requires a compatible module build engine.",
    );
  }
  const { response, snapshotId, summary, usage } = await moduleView(engine, capabilities, {
    ...(paired
      ? {
          build: {
            passIds,
            linked,
            ...(options.legacyEmission && linked ? { legacyEmission: true } : {}),
            context: normalizeContext(options, null, []),
            ...(options.targetQuery
              ? { targetQuery: options.targetQuery, targetOptions: options.targetOptions }
              : {}),
          },
        }
      : {}),
    ...(prepared.moduleInputs ? { moduleInputs: prepared.moduleInputs } : {}),
    ...(paired && prepared.entryRead ? { entryRead: prepared.entryRead } : {}),
    ...(capabilities.capabilities.includes("moduleProjection") ? { view: "runtime" } : {}),
    ...(preprocessedCssPaths.length ? { preprocessedCssPaths } : {}),
    snapshotId: { value: generation },
    workspaceRoot: path.resolve(state.root),
    stylePath: path.resolve(filePath),
    styleSources: sources,
    packageManifests,
  });
  if (response.protocolVersion !== capabilities.protocolVersion) {
    throw new Error("[omena-css] bundler host protocol version mismatch.");
  }
  if (!response.ready) {
    const detail = (response.diagnostics ?? [])
      .map((diagnostic) => `${diagnostic.code}: ${diagnostic.message}`)
      .join("; ");
    throw new Error(`[omena-css] CSS Module interface is not ready${detail ? `: ${detail}` : "."}`);
  }
  if (capabilities.capabilities.includes("moduleProjection")) {
    if (
      response.snapshotId?.value !== snapshotId.value ||
      response.moduleId !== path.resolve(filePath) ||
      response.moduleProjection?.view !== "runtime"
    ) {
      throw new Error("[omena-css] Missing or stale CSS Module projection.");
    }
    validateModuleProjection(response);
  }
  if (paired && (!summary || !response.moduleProjection))
    throw new Error("[omena-css] Incomplete module build.");
  return { response, summary, usage };
}

function validateModuleProjection({
  moduleId,
  classExports,
  valueExports,
  namedExports,
  moduleProjection,
}) {
  const { bindings, emissions } = moduleProjection;
  const available = {
    class: new Set(Object.keys(classExports)),
    value: new Set(Object.keys(valueExports)),
  };
  // V0 namedExports is a typed family list, including ambiguous class/value
  // candidates. Only the engine's binding table authorizes a JS export.
  const families = { class: new Set(), value: new Set() };
  for (const { kind, exportedName, value } of namedExports) {
    const values = kind === "class" ? classExports : valueExports;
    if (
      !Object.hasOwn(families, kind) ||
      typeof exportedName !== "string" ||
      typeof value !== "string" ||
      !Object.hasOwn(values, exportedName) ||
      values[exportedName] !== value ||
      families[kind].has(exportedName)
    ) {
      throw new Error("[omena-css] Inconsistent CSS Module export family.");
    }
    families[kind].add(exportedName);
  }
  const named = new Set(["classExports", "valueExports", "default"]);
  for (const binding of bindings) {
    const { name, kind, namedExport, namedRejection } = binding;
    if (
      !Object.hasOwn(available, kind) ||
      !available[kind].delete(name) ||
      (namedExport == null) === (namedRejection == null) ||
      (namedExport != null &&
        (namedExport !== name || !families[kind].has(name) || named.has(namedExport)))
    ) {
      throw new Error("[omena-css] Inconsistent CSS Module binding table.");
    }
    if (namedExport != null) named.add(namedExport);
  }
  const remaining = new Set(Object.keys(classExports));
  const localTokens = new Set();
  for (const { exportedName, local, composed } of emissions) {
    const tokens = [local, ...composed].map(({ token }) => token);
    if (
      !remaining.delete(exportedName) ||
      localTokens.has(local.token) ||
      local.moduleId !== moduleId ||
      local.className !== exportedName ||
      local.global ||
      tokens.some((token) => typeof token !== "string" || !token || /[\t\n\f\r ]/u.test(token)) ||
      tokens.join(" ") !== classExports[exportedName]
    ) {
      throw new Error("[omena-css] Inconsistent CSS Module token sequence.");
    }
    localTokens.add(local.token);
  }
  if (remaining.size || available.class.size || available.value.size) {
    throw new Error("[omena-css] Incomplete CSS Module projection.");
  }
}

async function collectStyleSources(filePath, source, options, readDisk) {
  const targetPath = path.resolve(filePath);
  const sources = [{ stylePath: targetPath, styleSource: source }];
  const seen = new Set([targetPath]);
  for (const sourcePath of options.sources ?? []) {
    const absolutePath = path.resolve(options.cwd ?? process.cwd(), sourcePath);
    if (seen.has(absolutePath)) continue;
    seen.add(absolutePath);
    sources.push({
      stylePath: absolutePath,
      styleSource: readDisk ? await readDisk(absolutePath) : fs.readFileSync(absolutePath, "utf8"),
    });
  }
  return sources;
}

function collectPackageManifests(options) {
  return (options.packageManifests ?? []).map((manifestPath) => {
    const absolutePath = path.resolve(options.cwd ?? process.cwd(), manifestPath);
    return {
      packageJsonPath: absolutePath,
      packageJsonSource: fs.readFileSync(absolutePath, "utf8"),
    };
  });
}

async function requireInputPlan(engine) {
  const caps = await engine.bundlerHostCapabilities?.();
  if (
    caps?.protocolVersion !== "0" ||
    !caps.capabilities?.includes("preprocessedCss") ||
    !caps.capabilities.includes("inputPlan") ||
    typeof engine.resolveCssModule !== "function"
  ) {
    throw new Error(
      "[omena-css] The active engine cannot plan preprocessed CSS with the original module identity.",
    );
  }
}

async function moduleView(engine, capabilities, input) {
  if (
    capabilities?.protocolVersion === "0" &&
    capabilities.capabilities?.includes("residentModule") &&
    engine.queryModule
  ) {
    return engine.queryModule(input);
  }
  const snapshotId = { ...input.snapshotId };
  return { response: await engine.resolveCssModule(input), snapshotId };
}

async function localInputPlan(engine, source, host, state, generation) {
  const staged = host.inputStages?.some(
    (input) => input.id === source.stylePath && input.stage === "preprocessed",
  );
  const caps = engine.queryModule || staged ? await engine.bundlerHostCapabilities?.() : undefined;
  if (
    !staged &&
    !(
      engine.queryModule &&
      caps?.protocolVersion === "0" &&
      caps.capabilities?.includes("residentModule")
    )
  ) {
    const summary = await engine.summarizeBundleSource(source);
    return {
      plannedPassIds: summary.plannedPassIds ?? summary.planned_pass_ids ?? [],
      compositionImports: (summary.bundleEdges ?? [])
        .filter((edge) => edge.kind === "cssModuleComposesExternal")
        .map((edge) => edge.importSource),
    };
  }
  if (staged) await requireInputPlan(engine);
  const direct = caps.capabilities.includes("moduleInputs") && engine.planModule;
  const local = direct
    ? await engine.planModule({
        workspaceRoot: path.resolve(state.root),
        ...source,
        preprocessed: Boolean(staged),
      })
    : null;
  const { response, snapshotId } = direct
    ? {}
    : await moduleView(engine, caps, {
        view: "plan",
        snapshotId: { value: generation },
        workspaceRoot: path.resolve(state.root),
        stylePath: source.stylePath,
        styleSources: [source],
        packageManifests: [],
        ...(staged ? { preprocessedCssPaths: [source.stylePath] } : {}),
      });
  const plan = direct ? local : response.inputPlan;
  const dialect = staged ? "css" : path.extname(source.stylePath).slice(1).toLowerCase() || "css";
  if (
    (direct
      ? !Array.isArray(plan?.requests)
      : response.protocolVersion !== "0" ||
        response.snapshotId?.value !== snapshotId.value ||
        response.moduleId !== source.stylePath ||
        response.ready !== false ||
        response.diagnostics?.length) ||
    plan?.dialect !== dialect ||
    !Array.isArray(plan.plannedPassIds) ||
    !Array.isArray(plan.compositionImports) ||
    ((caps.capabilities.includes("stylesheetImports") || plan.stylesheetImports !== undefined) &&
      (!Array.isArray(plan.stylesheetImports) ||
        plan.stylesheetImports.some((name) => typeof name !== "string" || !name))) ||
    ((caps.capabilities.includes("moduleValueImports") || plan.valueImports !== undefined) &&
      (!Array.isArray(plan.valueImports) ||
        plan.valueImports.some((name) => typeof name !== "string" || !name)))
  ) {
    throw new Error(`[omena-css] Missing or stale CSS plan for ${source.stylePath}.`);
  }
  return plan;
}

async function resolvePassIds(options, engine, sources, host, state, generation) {
  const passIds = [...(options.passes ?? [])];
  let linked = Boolean(options.bundle);
  let moduleInputs;
  if (options.treeShake) appendPassIds(passIds, TREE_SHAKE_PASS_IDS);
  if (
    options.bundle ||
    (options.moduleInterface !== false &&
      sources.some((source) => CSS_MODULE_PATH.test(source.stylePath)))
  ) {
    const plan = await appendBundlePassIds(passIds, engine, sources, host, state, generation);
    if (plan.linked) linked = true;
    if (
      options.moduleInterface !== false &&
      CSS_MODULE_PATH.test(sources[0].stylePath) &&
      plan.decisions
    ) {
      moduleInputs = {
        environment: host.environment ?? "default",
        conditions: host.conditions ?? [],
        decisions: plan.decisions,
      };
    }
  }
  if (options.minify) appendPassIds(passIds, MINIFY_PASS_IDS);
  return { passIds, linked, moduleInputs };
}

async function appendBundlePassIds(passIds, engine, sources, host, state, generation) {
  if (typeof engine.summarizeBundleSource !== "function") {
    throw new Error("[omena-css] loaded engine is missing summarizeTransformBundleFromSource.");
  }
  const planFor = (source) => localInputPlan(engine, source, host, state, generation);
  let linksModules = false;
  let decisions;
  // Only Rust discovers edges. The host may supply resolved, current bytes
  // for their destinations. Keep the ordered occurrences in the native graph.
  const seen = new Set(sources.map(({ stylePath }) => stylePath));
  const reachable = new Set([sources[0].stylePath]);
  const plans = new Map();
  const pending = [sources[0]];
  const byPath = new Map(sources.map((entry) => [entry.stylePath, entry]));
  for (const source of pending) {
    const summary = await planFor(source);
    plans.set(source.stylePath, summary);
    if (!host.readDependency) continue;
    const requests =
      summary.requests ??
      [
        ...new Set([
          ...summary.compositionImports,
          ...(summary.valueImports ?? []),
          ...(summary.stylesheetImports ?? []),
        ]),
      ].map((specifier) => ({ specifier }));
    if (summary.requests) decisions ??= [];
    for (const request of requests) {
      const { specifier } = request;
      linksModules = true;
      const { evidence, ...next } =
        (await host.readDependency(source.stylePath, specifier, byPath)) ?? {};
      if (!next || !next.stylePath || typeof next.styleSource !== "string") {
        throw new Error(
          `[omena-css] Missing composed module ${specifier} from ${source.stylePath}.`,
        );
      }
      if (decisions) {
        decisions.push({
          importer: source.stylePath,
          request,
          target: next.stylePath,
          phase: "evaluation",
          targetStage: host.inputStages?.find(({ id }) => id === next.stylePath)?.stage ?? "source",
          watchPaths: evidence?.watchPaths ?? [],
          missingCandidates: evidence?.missingCandidates ?? [],
          completeReads: evidence?.completeReads ?? false,
        });
      } else if (
        evidence &&
        (!specifier.startsWith(".") ||
          path.resolve(path.dirname(source.stylePath), specifier) !== next.stylePath)
      ) {
        throw new Error(
          "[omena-css] Host-selected dependency requires a matching moduleInputs engine.",
        );
      }
      if (reachable.has(next.stylePath)) continue;
      reachable.add(next.stylePath);
      pending.push(next);
      if (!seen.has(next.stylePath)) {
        seen.add(next.stylePath);
        sources.push(next);
        byPath.set(next.stylePath, next);
      }
    }
  }
  // An explicitly selected graph cannot include a conventional fallback
  // or its transform passes just because it was in the candidate list.
  if (decisions && CSS_MODULE_PATH.test(sources[0].stylePath)) {
    sources.splice(0, sources.length, ...pending);
    if (host.inputStages) {
      const selected = host.inputStages.filter(({ id }) => reachable.has(id));
      host.inputStages.splice(0, host.inputStages.length, ...selected);
    }
  }
  for (const source of sources) {
    const summary = plans.get(source.stylePath) ?? (await planFor(source));
    appendPassIds(passIds, summary.plannedPassIds);
  }
  return { linked: linksModules, decisions };
}

function appendPassIds(passIds, preset) {
  for (const passId of preset) {
    if (!passIds.includes(passId)) passIds.push(passId);
  }
}

function normalizeContext(options, moduleInterface, preprocessedCssPaths) {
  const context = { ...options.context };
  if (preprocessedCssPaths.length) context.preprocessedCssPaths = preprocessedCssPaths;
  if (moduleInterface?.moduleProjection) {
    context.emitModuleCss = true;
    context.classNameRewrites = moduleInterface.moduleProjection.emissions.map(
      ({ exportedName, local }) => ({ originalName: exportedName, rewrittenName: local.token }),
    );
  } else if (moduleInterface) {
    context.classNameRewrites = Object.entries(moduleInterface.classExports).map(
      ([originalName, emittedClasses]) => ({
        originalName,
        rewrittenName: legacyLocalToken(emittedClasses, originalName),
      }),
    );
  }
  // A preset selects passes. It cannot certify use sites or override an
  // explicit veto. Older engines must not infer coverage from nonempty lists.
  if (options.closedStyleWorld === false) context.closedStyleWorld = false;
  else if (options.closedStyleWorld === true) context.closedStyleWorld ??= true;
  for (const field of [
    "reachableClassNames",
    "reachableKeyframeNames",
    "reachableValueNames",
    "reachableCustomPropertyNames",
  ])
    delete context[field];
  return Object.keys(context).length > 0 ? context : null;
}

function legacyLocalToken(token, name) {
  if (typeof token !== "string" || !token || /[\t\n\f\r ]/u.test(token)) {
    throw new Error(
      `[omena-css] Expected a single local token for ${JSON.stringify(name)}. Composed classes require a structured module projection.`,
    );
  }
  return token;
}

// Decode the old wire contract only when the paired operation is absent.
// An engine with a structured projection must apply its own overrides and
// verify the result. Never edit its joined values or composed references here.
function decodeLegacyInterface(moduleInterface, suppliedContext) {
  if (!moduleInterface) return moduleInterface;
  const rewrites = suppliedContext?.classNameRewrites ?? [];
  if (!Array.isArray(rewrites)) throw new Error("[omena-css] Expected a class rewrite list.");
  if (moduleInterface.moduleProjection) {
    if (rewrites.length)
      throw new Error("[omena-css] Token overrides require a paired module build.");
    return moduleInterface;
  }
  const selectedByOriginalName = new Map();
  for (const { originalName, rewrittenName } of rewrites) {
    if (
      !Object.hasOwn(moduleInterface.classExports, originalName) ||
      selectedByOriginalName.has(originalName) ||
      typeof rewrittenName !== "string" ||
      !rewrittenName ||
      /[\\\s]/u.test(rewrittenName)
    )
      throw new Error("[omena-css] Invalid or duplicate legacy class override.");
    selectedByOriginalName.set(originalName, rewrittenName);
  }
  const tokens = new Set();
  // Old engines do not identify a local token inside a joined value. Do
  // not let a rewrite hide the loss of composition or change another key.
  const classExports = Object.fromEntries(
    Object.entries(moduleInterface.classExports).map(([name, value]) => {
      const token = legacyLocalToken(value, name);
      const selected = legacyLocalToken(selectedByOriginalName.get(name) ?? token, name);
      if (tokens.has(selected))
        throw new Error("[omena-css] Distinct exports share the same local token.");
      tokens.add(selected);
      return [name, selected];
    }),
  );
  const namedExports = moduleInterface.namedExports.map((entry) => {
    if (entry.kind !== "class") return entry;
    if (
      !Object.hasOwn(classExports, entry.exportedName) ||
      entry.value !== moduleInterface.classExports[entry.exportedName]
    ) {
      throw new Error("[omena-css] Inconsistent legacy class export.");
    }
    return { ...entry, value: classExports[entry.exportedName] };
  });
  return { ...moduleInterface, classExports, namedExports };
}

function runtimeNamedExports({ moduleProjection, namedExports, classExports, valueExports }) {
  if (moduleProjection) {
    // One projection for ESM, declarations and callers of the adapter.
    return moduleProjection.bindings.flatMap(({ name, kind, namedExport }) =>
      namedExport == null
        ? []
        : [
            {
              exportedName: namedExport,
              kind,
              value: (kind === "class" ? classExports : valueExports)[name],
            },
          ],
    );
  }
  // Only the unversioned family-only decoder needs this compatibility rule.
  const byName = new Map();
  for (const entry of namedExports) {
    if (byName.has(entry.exportedName)) {
      byName.set(entry.exportedName, null);
    } else {
      byName.set(entry.exportedName, entry);
    }
  }
  return [...byName.values()]
    .filter(Boolean)
    .filter(
      ({ exportedName }) =>
        exportedName !== "default" &&
        exportedName !== "classExports" &&
        exportedName !== "valueExports",
    )
    .toSorted((left, right) =>
      left.exportedName < right.exportedName ? -1 : left.exportedName > right.exportedName ? 1 : 0,
    );
}

async function resolveEffectiveOptions(options, state) {
  const loaded = await loadOmenaConfig(options, state);
  const merged = mergeOptions(loaded.options, options, state);
  Object.defineProperty(merged, BUILD_CONFIG_SNAPSHOT, {
    configurable: false,
    // The snapshot symbol must survive options spread in host adapters.
    enumerable: true,
    value: loaded.snapshot,
    writable: false,
  });
  return merged;
}

function mergeOptions(configOptions, explicitOptions, state) {
  const merged = { ...configOptions, ...explicitOptions };
  merged.cwd = explicitOptions.cwd ?? configOptions.cwd ?? state.root;
  return merged;
}

async function loadOmenaConfig(options, state) {
  if (options.configFile === false) {
    return {
      options: {},
      snapshot: { cacheable: true, inputs: [], reason: null },
    };
  }
  const absent = [];
  const configPath =
    typeof options.configFile === "string"
      ? path.resolve(options.cwd ?? state.root, options.configFile)
      : findOmenaConfig(options.cwd ?? state.root, absent);
  if (!configPath) {
    return {
      options: {},
      snapshot: { absent, cacheable: true, inputs: [], reason: null },
    };
  }

  const configSource = await fs.promises.readFile(configPath, "utf8");
  const input = { path: configPath, source: configSource };

  if (configPath.endsWith(".json")) {
    return {
      options: selectBuildConfig(JSON.parse(configSource)),
      snapshot: { absent, cacheable: true, inputs: [input], reason: null },
    };
  }
  if (configPath.endsWith(".toml")) {
    return {
      options: selectBuildConfig(parseFlatToml(configSource)),
      snapshot: { absent, cacheable: true, inputs: [input], reason: null },
    };
  }
  if (configPath.endsWith(".cjs")) {
    delete require.cache[require.resolve(configPath)];
    return {
      options: normalizeConfigExport(require(configPath)),
      snapshot: {
        absent,
        cacheable: false,
        inputs: [input],
        reason: "dynamicBuildConfigurationDependencies",
      },
    };
  }
  if (configPath.endsWith(".js") || configPath.endsWith(".mjs")) {
    const configUrl = new URL(pathToFileURL(configPath).href);
    configUrl.searchParams.set("omenaConfigLoad", String(process.hrtime.bigint()));
    return {
      options: normalizeConfigExport(await import(configUrl.href)),
      snapshot: {
        absent,
        cacheable: false,
        inputs: [input],
        reason: "dynamicBuildConfigurationDependencies",
      },
    };
  }
  if (configPath.endsWith(".ts")) {
    return {
      options: await loadTypeScriptConfigWithVite(configPath, options.cwd ?? state.root),
      snapshot: {
        absent,
        cacheable: false,
        inputs: [input],
        reason: "dynamicBuildConfigurationDependencies",
      },
    };
  }
  return {
    options: {},
    snapshot: {
      cacheable: false,
      inputs: [input],
      reason: "unsupportedBuildConfigurationFormat",
    },
  };
}

function findOmenaConfig(root, absent) {
  for (const fileName of [
    "omena.toml",
    "omena.config.ts",
    "omena.config.mjs",
    "omena.config.js",
    "omena.config.cjs",
    "omena.config.json",
    "omena.config.toml",
  ]) {
    const candidate = path.resolve(root, fileName);
    try {
      fs.statSync(candidate);
      return candidate;
    } catch (error) {
      if (error.code !== "ENOENT") throw error;
      absent.push(candidate);
    }
  }
  return null;
}

async function loadTypeScriptConfigWithVite(configPath, root) {
  let vite;
  try {
    vite = await import("vite");
  } catch {
    throw new Error(
      `[omena-css] ${path.basename(configPath)} requires vite to load TypeScript config; use JS/JSON/TOML config or install vite.`,
    );
  }
  const result = await vite.loadConfigFromFile(
    { command: "build", mode: process.env.NODE_ENV ?? "development" },
    configPath,
    root,
  );
  return normalizeConfigExport(result?.config ?? {});
}

function normalizeConfigExport(value) {
  const config = value?.default ?? value;
  if (typeof config === "function") return selectBuildConfig(config());
  return selectBuildConfig(config);
}

function selectBuildConfig(config) {
  if (!config || typeof config !== "object") return {};
  return config.build && typeof config.build === "object" ? config.build : config;
}

function parseFlatToml(source) {
  const config = {};
  let current = config;
  for (const rawLine of source.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    const sectionMatch = /^\[([A-Za-z0-9_.-]+)\]$/.exec(line);
    if (sectionMatch) {
      current = selectTomlSection(config, sectionMatch[1]);
      continue;
    }
    const match = /^([A-Za-z0-9_-]+)\s*=\s*(.+)$/.exec(line);
    if (!match) continue;
    const key = normalizeTomlKey(match[1]);
    current[key] = parseTomlValue(match[2].trim());
  }
  return config;
}

function selectTomlSection(config, rawSectionName) {
  const parts = rawSectionName.split(".").map(normalizeTomlKey);
  let current = config;
  for (const part of parts) {
    current[part] = current[part] && typeof current[part] === "object" ? current[part] : {};
    current = current[part];
  }
  return current;
}

function normalizeTomlKey(key) {
  return key.replace(/-([a-z])/g, (_, char) => char.toUpperCase());
}

function parseTomlValue(value) {
  if (value === "true") return true;
  if (value === "false") return false;
  if (value.startsWith("[") && value.endsWith("]")) {
    const inner = value.slice(1, -1).trim();
    if (!inner) return [];
    return inner.split(",").map((entry) => parseTomlValue(entry.trim()));
  }
  if (
    (value.startsWith('"') && value.endsWith('"')) ||
    (value.startsWith("'") && value.endsWith("'"))
  ) {
    return value.slice(1, -1);
  }
  return value;
}

async function resolveOmenaEngine(options, state) {
  if (options.engine) {
    if (state.injected?.binding !== options.engine) {
      state.injected?.engine.close?.();
      state.injected = {
        binding: options.engine,
        engine: normalizeEngine(options.engine, "injected"),
      };
    }
    return state.injected.engine;
  }
  if (!state.enginePromise) {
    state.enginePromise = loadOmenaEngine(options);
  }
  return state.enginePromise;
}

async function loadOmenaEngine(options) {
  const workspace =
    path.basename(path.dirname(__dirname)) === "packages" &&
    fs.existsSync(path.join(REPO_ROOT, "pnpm-workspace.yaml"));
  const localNapiBinding = workspace && loadOptionalCjs(localNapiPackagePath());
  if (localNapiBinding) return normalizeEngine(localNapiBinding, "napi");

  if (options.wasmFallback !== false) {
    const localWasmBinding = workspace && (await loadOptionalEsm(localWasmPackagePath()));
    if (localWasmBinding) return normalizeEngine(localWasmBinding, "wasm");
  }

  const installedNapiBinding = loadOptionalCjs("@omena/napi");
  if (installedNapiBinding) return normalizeEngine(installedNapiBinding, "napi");

  if (options.wasmFallback !== false) {
    const installedWasmBinding = await loadOptionalEsm("@omena/wasm");
    if (installedWasmBinding) return normalizeEngine(installedWasmBinding, "wasm");
  }

  throw new Error(
    "[omena-css] Unable to load @omena/napi or @omena/wasm. Install @omena/napi or enable the wasm package; CLI/cargo fallback is intentionally not used on plugin hot paths.",
  );
}

// One private Workspace per adapter lifetime. Never borrow a global cached
// workspace here. Replacing current inputs and reading a view is synchronous
// so a concurrent host request cannot interleave a different set of bytes.
function residentViews(binding, json) {
  if (typeof binding.Workspace !== "function") return {};
  let workspace,
    root,
    closed = false,
    selected = false,
    hasManifests = false;
  const release = () => {
    workspace?.free?.();
    workspace = undefined;
    selected = false;
    hasManifests = false;
  };
  const call = (method, value) => {
    if (json && typeof workspace[method] !== "function")
      return JSON.parse(
        workspace[method + "Json"](...(value === undefined ? [] : [JSON.stringify(value)])),
      );
    return value === undefined ? workspace[method]() : workspace[method](value);
  };
  const open = (workspaceRoot) => {
    if (closed) throw new Error("[omena-css] Closed module workspace.");
    if (!workspace || root !== workspaceRoot) {
      release();
      workspace = new binding.Workspace(workspaceRoot, json ? "[]" : []);
      root = workspaceRoot;
    }
  };
  return {
    planModule({ workspaceRoot, ...input }) {
      open(workspaceRoot);
      return call("planModule", input);
    },
    close() {
      closed = true;
      release();
    },
    queryModule({
      workspaceRoot,
      stylePath,
      styleSources,
      packageManifests,
      view,
      preprocessedCssPaths,
      build,
      moduleInputs,
      entryRead,
    }) {
      if (selected && !moduleInputs) release();
      open(workspaceRoot);
      let snapshot;
      if (moduleInputs) {
        snapshot = call("replaceModuleInputs", {
          ...moduleInputs,
          stylePath,
          styleSources,
          packageManifests,
          preprocessedCssPaths: preprocessedCssPaths ?? [],
        });
        selected = true;
      } else {
        snapshot = call("replaceStyleSources", styleSources);
      }
      if (!moduleInputs && (hasManifests || packageManifests.length)) {
        snapshot = call("replaceStyleResolutionInputs", { packageManifests });
        hasManifests = packageManifests.length > 0;
      }
      const revision = snapshot.snapshotId?.value;
      if (
        snapshot.workspaceRoot !== workspaceRoot ||
        !Number.isSafeInteger(revision) ||
        revision < 1
      ) {
        throw new Error("[omena-css] Invalid module workspace revision.");
      }
      const request = {
        snapshotId: { value: revision },
        queryKind: build ? "cssModuleBuild" : "cssModule",
        input: {
          stylePath,
          view,
          ...(build ? { build } : {}),
          ...(preprocessedCssPaths?.length ? { preprocessedCssPaths } : {}),
        },
      };
      const result =
        build &&
        moduleInputs &&
        entryRead &&
        json &&
        (typeof workspace.queryEntryModule === "function" ||
          typeof workspace.queryEntryModuleJson === "function")
          ? call("queryEntryModule", { entry: entryRead, request })
          : call("query", request);
      const response = build ? result.payload?.moduleInterface : result.payload;
      if (
        result.partition !== "public" ||
        result.snapshotId?.value !== revision ||
        response?.snapshotId?.value !== revision ||
        response.moduleId !== stylePath
      ) {
        throw new Error("[omena-css] Stale module workspace response.");
      }
      return {
        response,
        snapshotId: { value: revision },
        usage: build ? result.payload.usage : undefined,
        summary: build ? result.payload.summary : undefined,
      };
    },
  };
}

function executeTargetPasses(binding, input) {
  return binding.buildTargetWithPasses(
    input.targetPath,
    input.sources,
    input.targetQuery,
    input.targetOptions,
    input.passIds,
    input.context,
    input.packageManifests,
  );
}

function normalizeEngine(binding, kind) {
  if (typeof binding.buildStyleSourcesWithContextJson === "function") {
    return {
      kind,
      ...residentViews(binding, true),
      ...(typeof binding.readBundlerSourceRequests === "function" ||
      typeof binding.readBundlerSourceRequestsJson === "function"
        ? {
            async sourceRequests(input) {
              if (typeof binding.readBundlerSourceRequests === "function")
                return binding.readBundlerSourceRequests(input);
              return JSON.parse(await binding.readBundlerSourceRequestsJson(JSON.stringify(input)));
            },
          }
        : {}),
      ...(typeof binding.buildSnapshotIdentity === "function"
        ? {
            async buildSnapshotIdentity(input) {
              return binding.buildSnapshotIdentity(input);
            },
          }
        : {}),
      async buildSources(input) {
        return JSON.parse(
          await binding.buildStyleSourcesWithContextJson(
            input.targetPath,
            JSON.stringify(input.sources),
            input.passIds,
            stringifyOptionalJson(input.context),
            stringifyOptionalJson(input.packageManifests),
          ),
        );
      },
      ...(typeof binding.bundleStyleSourcesWithContextJson === "function"
        ? {
            async buildBundleSources(input) {
              return JSON.parse(
                await binding.bundleStyleSourcesWithContextJson(
                  input.targetPath,
                  JSON.stringify(input.sources),
                  input.passIds,
                  stringifyOptionalJson(input.context),
                  stringifyOptionalJson(input.packageManifests),
                  input.bundleEntryStylePaths ?? [],
                ),
              );
            },
          }
        : {}),
      ...(typeof binding.bundleStyleSourcesLegacyWithContextJson === "function"
        ? {
            async buildBundleSourcesLegacy(input) {
              return JSON.parse(
                await binding.bundleStyleSourcesLegacyWithContextJson(
                  input.targetPath,
                  JSON.stringify(input.sources),
                  input.passIds,
                  stringifyOptionalJson(input.context),
                  stringifyOptionalJson(input.packageManifests),
                  input.bundleEntryStylePaths ?? [],
                ),
              );
            },
          }
        : {}),
      supportsTargetPasses:
        typeof binding.buildTargetWithPasses === "function" ||
        typeof binding.buildTargetWithPassesJson === "function",
      async buildSourcesForTargetQuery(input) {
        if (typeof binding.buildTargetWithPasses === "function")
          return executeTargetPasses(binding, input);
        if (typeof binding.buildTargetWithPassesJson === "function") {
          return JSON.parse(
            await binding.buildTargetWithPassesJson(
              input.targetPath,
              JSON.stringify(input.sources),
              input.targetQuery,
              stringifyOptionalJson(input.targetOptions),
              input.passIds,
              stringifyOptionalJson(input.context),
              stringifyOptionalJson(input.packageManifests),
            ),
          );
        }
        return JSON.parse(
          await binding.buildStyleSourcesForTargetQueryWithContextJson(
            input.targetPath,
            JSON.stringify(input.sources),
            input.targetQuery,
            stringifyOptionalJson(input.targetOptions),
            stringifyOptionalJson(input.context),
            stringifyOptionalJson(input.packageManifests),
          ),
        );
      },
      ...(typeof binding.summarizeTransformBundleFromSourceJson === "function"
        ? {
            async summarizeBundleSource(input) {
              return JSON.parse(
                await binding.summarizeTransformBundleFromSourceJson(
                  input.styleSource,
                  input.stylePath,
                ),
              );
            },
          }
        : {}),
      ...(typeof binding.bundlerHostCapabilitiesJson === "function" &&
      typeof binding.resolveCssModuleForBundlerHostJson === "function"
        ? {
            async bundlerHostCapabilities() {
              return JSON.parse(await binding.bundlerHostCapabilitiesJson());
            },
            async resolveCssModule(input) {
              return JSON.parse(
                await binding.resolveCssModuleForBundlerHostJson(JSON.stringify(input)),
              );
            },
          }
        : {}),
    };
  }

  if (typeof binding.buildStyleSourcesWithContext === "function") {
    return {
      kind,
      ...residentViews(binding, false),
      ...(typeof binding.readBundlerSourceRequests === "function"
        ? {
            async sourceRequests(input) {
              return binding.readBundlerSourceRequests(input);
            },
          }
        : {}),
      ...(typeof binding.buildSnapshotIdentity === "function"
        ? {
            async buildSnapshotIdentity(input) {
              return binding.buildSnapshotIdentity(input);
            },
          }
        : {}),
      async buildSources(input) {
        return binding.buildStyleSourcesWithContext(
          input.targetPath,
          input.sources,
          input.passIds,
          input.context,
          input.packageManifests,
        );
      },
      ...(typeof binding.bundleStyleSourcesWithContext === "function"
        ? {
            async buildBundleSources(input) {
              return binding.bundleStyleSourcesWithContext(
                input.targetPath,
                input.sources,
                input.passIds,
                input.context,
                input.packageManifests,
                input.bundleEntryStylePaths ?? [],
              );
            },
          }
        : {}),
      ...(typeof binding.bundleStyleSourcesLegacyWithContext === "function"
        ? {
            async buildBundleSourcesLegacy(input) {
              return binding.bundleStyleSourcesLegacyWithContext(
                input.targetPath,
                input.sources,
                input.passIds,
                input.context,
                input.packageManifests,
                input.bundleEntryStylePaths ?? [],
              );
            },
          }
        : {}),
      supportsTargetPasses: typeof binding.buildTargetWithPasses === "function",
      async buildSourcesForTargetQuery(input) {
        if (typeof binding.buildTargetWithPasses === "function")
          return executeTargetPasses(binding, input);
        return binding.buildStyleSourcesForTargetQueryWithContext(
          input.targetPath,
          input.sources,
          input.targetQuery,
          input.targetOptions,
          input.context,
          input.packageManifests,
        );
      },
      ...(typeof binding.summarizeTransformBundleFromSource === "function"
        ? {
            async summarizeBundleSource(input) {
              return binding.summarizeTransformBundleFromSource(input.styleSource, input.stylePath);
            },
          }
        : {}),
      ...(typeof binding.bundlerHostCapabilities === "function" &&
      typeof binding.resolveCssModuleForBundlerHost === "function"
        ? {
            async bundlerHostCapabilities() {
              return binding.bundlerHostCapabilities();
            },
            async resolveCssModule(input) {
              return binding.resolveCssModuleForBundlerHost(input);
            },
          }
        : {}),
    };
  }

  throw new Error("[omena-css] loaded engine is missing buildStyleSourcesWithContext.");
}

function stringifyOptionalJson(value) {
  if (value == null) return ABSENT_JSON_ARGUMENT;
  return JSON.stringify(value);
}

function loadOptionalCjs(specifier) {
  try {
    return require(specifier);
  } catch {
    return null;
  }
}

async function loadOptionalEsm(specifier) {
  try {
    return await import(specifier);
  } catch {
    return null;
  }
}

function localNapiPackagePath() {
  return path.join(REPO_ROOT, "rust/crates/omena-napi/pkg");
}

function localWasmPackagePath() {
  return pathToFileURL(path.join(REPO_ROOT, "rust/crates/omena-wasm/pkg/omena_wasm.js")).href;
}

function normalizeFilePath(filePath) {
  try {
    return fs.realpathSync.native(filePath);
  } catch {
    return path.resolve(filePath);
  }
}

// A source map can contain unrelated modules. Compose all changed inputs
// in one pass: applying links sequentially also rewrites origins introduced
// by earlier links when a partial is itself another input in the bundle.
function composeOmenaSourceMaps(map, inputs) {
  if (!map?.mappings || map.x_omenaFallbackReason || !inputs.length) return null;
  const opened = [];
  const open = (value) => {
    const consumer = new SourceMapConsumer(value);
    opened.push(consumer);
    return consumer;
  };
  try {
    const output = open(map);
    const links = new Map();
    for (const { id, code, map: upstream } of inputs) {
      const target = normalizeFilePath(id);
      const sources = output.sources.filter((name) => normalizeFilePath(name) === target);
      if (!sources.length) continue;
      const [source] = sources;
      if (
        sources.length !== 1 ||
        links.has(source) ||
        output.sourceContentFor(source, true) !== code
      )
        return null;
      const input = upstream ? open(upstream) : null;
      links.set(source, { input, lines: code.split(/\r\n?|\n/u) });
    }
    if (!links.size) return null;
    const generator = new SourceMapGenerator({ file: map.file });
    const documents = new Map();
    let mapped = 0,
      lost = 0,
      applied = 0,
      conflicting = false;
    function valid(lines, n, c) {
      const line = lines[n - 1];
      return (
        Number.isSafeInteger(c) &&
        c >= 0 &&
        line != null &&
        c <= line.length &&
        !(
          c > 0 &&
          line.charCodeAt(c - 1) >= 0xd800 &&
          line.charCodeAt(c - 1) <= 0xdbff &&
          line.charCodeAt(c) >= 0xdc00 &&
          line.charCodeAt(c) <= 0xdfff
        )
      );
    }
    output.eachMapping((m) => {
      const generated = { line: m.generatedLine, column: m.generatedColumn };
      const drop = () => {
        lost++;
        // Stop a preceding mapping from bleeding into an unmapped interval.
        generator.addMapping({ generated });
      };
      if (m.source == null || m.originalLine == null || m.originalColumn == null) return drop();
      let source = m.source,
        line = m.originalLine,
        column = m.originalColumn,
        name = m.name;
      const link = links.get(source);
      let origin = output;
      if (link) {
        if (!link.input || !valid(link.lines, line, column)) return drop();
        origin = link.input;
        const pos = origin.originalPositionFor({ line, column });
        if (pos.source == null || pos.line == null || pos.column == null) return drop();
        source = pos.source;
        line = pos.line;
        column = pos.column;
        name = pos.name ?? name;
      }
      const text = origin.sourceContentFor(source, true);
      const prior = documents.get(source);
      if (prior && prior.text !== text) {
        conflicting = true;
        return drop();
      }
      const doc = prior ?? { text, lines: text?.split(/\r\n?|\n/u) };
      if (doc.lines && !valid(doc.lines, line, column)) return drop();
      if (!prior) {
        documents.set(source, doc);
        if (text != null) generator.setSourceContent(source, text);
      }
      if (link) applied++;
      generator.addMapping({
        generated,
        original: { line, column },
        source,
        name: name ?? undefined,
      });
      mapped++;
    });
    if (conflicting || !mapped) return null;
    return {
      ...generator.toJSON(),
      x_omenaMappedSegments: mapped,
      x_omenaUnmappedSegments: lost,
      x_omenaComposedSegments: applied,
      ...(map.x_omenaPassIds ? { x_omenaPassIds: map.x_omenaPassIds } : {}),
    };
  } catch {
    return null;
  } finally {
    for (const consumer of opened) consumer.destroy?.();
  }
}

function fallbackSourceMap(filePath, source, summary) {
  const generator = new SourceMapGenerator({
    file: path.basename(filePath),
  });
  generator.setSourceContent(filePath, source);
  const lines = source.split(/\r?\n/);
  for (let index = 0; index < lines.length; index += 1) {
    generator.addMapping({
      generated: { line: index + 1, column: 0 },
      original: { line: index + 1, column: 0 },
      source: filePath,
    });
  }
  const generated = generator.toJSON();
  return {
    version: 3,
    sources: generated.sources ?? [filePath],
    sourcesContent: generated.sourcesContent ?? [source],
    names: generated.names ?? [],
    mappings: generated.mappings ?? "",
    x_omenaFallbackReason: "native build summary omitted sourceMapV3",
    x_omenaPassIds: summary.execution?.executedPassIds ?? [],
  };
}

function summarizeCache(cache) {
  return [...cache.entries()].map(([filePath, entry]) => ({
    filePath,
    updatedAt: entry.updatedAt,
    outputBytes: Buffer.byteLength(entry.output.code),
    sourceMapSources: entry.output.map?.sources ?? [],
    readySurfaces: entry.summary?.readySurfaces ?? [],
  }));
}

function matchesInclude(id, include) {
  if (include instanceof RegExp)
    return (include.global || include.sticky ? new RegExp(include) : include).test(id);
  if (typeof include === "function") return Boolean(include(id));
  if (Array.isArray(include)) return include.some((entry) => matchesInclude(id, entry));
  if (typeof include === "string") return id.endsWith(include);
  return false;
}

module.exports = {
  DEFAULT_INCLUDE,
  MINIFY_PASS_IDS,
  TREE_SHAKE_PASS_IDS,
  createOmenaBuildState,
  composeOmenaSourceMaps,
  matchesInclude,
  normalizeFilePath,
  rebuildAndCache,
  resolveOmenaSourceContentDigest,
  resolveOmenaModuleDeclaration,
  readOmenaSourceRequests,
  resolveEffectiveOptions,
  runOmenaBuild,
  summarizeCache,
};
