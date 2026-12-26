const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");
const { isDeepStrictEqual } = require("node:util");
const { createEntryUsage } = require("./entry-usage.cjs");
const { createResourceViews } = require("./resource-views.cjs");
const { SourceMapConsumer } = require("source-map-js");
const {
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
  resolveEffectiveOptions,
  summarizeCache,
} = require("@omena/css-build-adapter");

const VIRTUAL_MODULE_ID = "virtual:omena-css/build-summary";
const RESOLVED_VIRTUAL_MODULE_ID = `\0${VIRTUAL_MODULE_ID}`;
const DEV_RUNTIME_ID_PREFIX = "\0omena-vite-style:";
const SOURCE_ADMISSION_INSPECTION = Symbol.for("omena-css.vite.source-admission-inspection");
// Only the adapter's explicit input reader populates this set. A watch,
// opaque resolution or candidate in options.sources is not a style read.
const EXPLICIT_STYLE_READS = Symbol("explicitStyleReads");

function omenaCss(options = {}) {
  return createPlugin(options);
}

function createPlugin(options, owner) {
  const pluginName = options.name ?? "omena-css";
  const state = createOmenaBuildState(options);
  if (owner) {
    state.root = owner.root;
    state.command = owner.command;
    state.hostPolicy = owner.hostPolicy;
    state.otherInputs = owner.otherInputs;
    state.conditions = owner.conditions;
    state.preprocess = owner.preprocess;
  }
  // A Vite update has already built and committed its pair before asking the
  // graph to reload the facade. Hand it to load exactly once. A newer revision
  // supersedes the handoff even if the old HTTP request arrives late.
  const reloading = new Map();
  const pendingEdits = new Map();
  // An edit can finish without publishing. A later repair of *any* member
  // must recheck the entire failed cohort, even after all tickets have expired.
  const unpublished = new Map();
  let publication = 0;
  const configured = new Set();
  const entryUsage = createEntryUsage();
  let otherPlugin = false;
  const requests = new Map();
  const assets = new Map();
  const assetsById = new Map();
  const hostRequests = new Map();
  // Vite's getJSON has no generation, environment, or importer. Never use
  // this observation to authorize a runtime build, edit or removal.
  const hostInputs = new Map();
  const hostDecision = () => ({
    owner: "vite",
    stage: "host",
    surface: "hostOnly",
    reason: "unobservedPluginInput",
  });
  const resources = createResourceViews(options, state, {
    watchInput: (context, file) => watchInput(context, file),
    canRead: (file) => {
      if (
        state.otherInputs?.some(
          (other) => hookMayRead(other.load, file) || hookMayRead(other.transform, file),
        )
      )
        return false;
      const config = (owner ?? state).server?.config;
      return !config || require("vite").isFileLoadingAllowed(config, file);
    },
  });
  // A resolver can hide probes (aliases, package conditions, redirects).
  // Such readers depend on every delivered event until a successful build
  // certifies a narrower set. Do not retire a failed attempt's scope early.
  const opaqueConsumers = new Set();
  const commitScope = (file, entry) => {
    if (entry.decision?.readScope === "allEvents") opaqueConsumers.add(file);
    else opaqueConsumers.delete(file);
  };
  const consumers = new Map();
  const reads = new Map();
  const assetsByFile = new Map();
  // A ticket lives only until publication, supersession or cancellation.
  // Remember intervening edits even when a provider tells us what it read
  // only *after* awaiting it. No project-wide history survives idle time.
  const inFlight = new Map();
  const reserve = (context, file, group) => {
    reloading.delete(file);
    const paths = new Set([file]);
    const changed = new Map();
    const job = {
      file,
      changed,
      paths,
      opaque: false,
      valid: () => inFlight.get(file) === job,
      add(id) {
        if (!job.valid() || paths.has(id)) return;
        paths.add(id);
        // Subscribe before resolve/load/provider awaits. A newer edit can
        // now take over the whole cohort, including its unsaved overlays.
        if (group) subscribe(context, file, id);
      },
      retryInto(events) {
        let stale = false;
        for (const [id, event] of changed) {
          if (!job.opaque && !paths.has(id)) continue;
          events.set(id, event);
          stale = true;
        }
        changed.clear();
        return stale;
      },
      finish() {
        if (job.valid()) inFlight.delete(file);
      },
    };
    inFlight.set(file, job);
    return job;
  };
  // Vite import analysis also tries to resolve files reported to addWatchFile
  // by load(). A negative config probe must not become a browser import.
  // The dev server owns the watcher. Build watch uses the Rollup API.
  const watchInput = (context, file) => {
    const watcher = (owner ?? state).server?.watcher;
    if (state.command === "serve" && watcher?.add) watcher.add(file);
    else context.addWatchFile?.(file);
  };
  const subscribe = (context, target, id) => {
    if (!reads.has(target)) reads.set(target, new Set());
    if (reads.get(target).has(id)) return;
    reads.get(target).add(id);
    if (!consumers.has(id)) consumers.set(id, new Set());
    consumers.get(id).add(target);
    watchInput(context, id);
  };
  const watch = (context, target, paths) => {
    for (const old of reads.get(target) ?? []) {
      const targets = consumers.get(old);
      targets?.delete(target);
      if (targets?.size === 0) consumers.delete(old);
    }
    reads.delete(target);
    for (const file of [target, ...paths]) subscribe(context, target, file);
  };
  const failed = (context, job, error) => {
    const entry = state.cache.get(job.file);
    if (entry)
      entry.decision = {
        ...entry.decision,
        current: false,
        reason: "rebuildFailed",
        diagnostic: String(error.message ?? error),
      };
    // Only a complete publication can retire a read. A second failure
    // might stop before even reaching a dependency found on the first.
    if (job.opaque) opaqueConsumers.add(job.file);
    for (const id of job.paths) subscribe(context, job.file, id);
  };
  const prepareAsset = (context, file, entry) => {
    const { output } = entry;
    reportBundlerHostDiagnostics(context, output, pluginName);
    const digest = crypto.createHash("sha256").update(file).digest("hex");
    const specifier = `virtual:omena-css/asset/${digest}`;
    const id = path.join(path.dirname(file), `.omena-${digest}.css`);
    if (fs.existsSync(id) || (assetsById.has(id) && assetsById.get(id).fileId !== file)) {
      throw new Error(`[omena-css] CSS asset path collision at ${id}.`);
    }
    const code = renderCssModule(file, output, specifier);
    return { owner: toDevRuntimeId(file), id, fileId: file, output, specifier, code, entry };
  };
  const publish = (asset) => {
    state.cache.set(asset.fileId, asset.entry);
    assets.set(asset.specifier, asset);
    assetsById.set(asset.id, asset);
    assetsByFile.set(asset.fileId, asset);
  };
  const observeHost = (file, table) => {
    if (file.includes("?") || file.includes("#")) return;
    const fileId = normalizeFilePath(file);
    const request = hostRequests.get(fileId);
    if (!request) return;
    const input = hostInputs.get(fileId);
    hostInputs.delete(fileId);
    delete request.observation;
    request.stage = "host";
    request.keys = Object.keys(table).toSorted();
    request.reason = "unverifiedHostTable";
    if (!input?.bindings || input.request !== request || input.overlap) return;
    const expected = input.bindings.map((binding) => binding.name).toSorted();
    const observed = new Set(request.keys);
    const known = new Set(expected);
    const missing = expected.filter((key) => !observed.has(key));
    const extra = request.keys.filter((key) => !known.has(key));
    const namespaceLoss =
      known.size !== expected.length || input.bindings.some((binding) => binding.kind !== "class");
    request.stage = "transform";
    request.observation = { scope: "keys", missing, extra, namespaceLoss };
    request.reason =
      missing.length || extra.length
        ? "differentHostKeys"
        : namespaceLoss
          ? "flatHostNamespace"
          : "observedHostKeys";
  };

  const plugin = {
    name: pluginName,
    enforce: options.enforce ?? "pre",
    [SOURCE_ADMISSION_INSPECTION]: {
      async inspect({ code, id, diskSource, upstreamMap }) {
        const fileId = cleanViteId(id);
        const effectiveOptions = await resolveEffectiveOptions(options, state);
        const include = effectiveOptions.include ?? DEFAULT_INCLUDE;
        if (!matchesInclude(fileId, include)) {
          return { included: false, provenanceClass: "not-included" };
        }
        if (diskSource === code) {
          return { included: true, provenanceClass: "disk-backed" };
        }
        const usableMap = usableUpstreamSourceMap(
          { getCombinedSourcemap: () => upstreamMap },
          fileId,
          diskSource,
        );
        return {
          included: true,
          provenanceClass: usableMap == null ? "virtual-only" : "virtual-with-map",
        };
      },
    },
    async config(config) {
      configured.clear();
      otherPlugin = false;
      const remember = async (list) => {
        for (const item of list) {
          const candidate = await item;
          if (Array.isArray(candidate)) await remember(candidate);
          else if (candidate && candidate !== plugin) {
            otherPlugin = true;
            if (candidate.load || candidate.transform) configured.add(candidate);
          }
        }
      };
      await remember(config.plugins ?? []);
      // Observe the actual host table only when no user callback or custom
      // scoping policy is installed. Hooks on a user configuration are left intact.
      if (
        config.css?.modules == null &&
        config.css?.transformer !== "lightningcss" &&
        options.devRuntime !== false &&
        options.enforce !== "post"
      ) {
        return { css: { modules: { getJSON: observeHost } } };
      }
    },
    // Environment hooks are shared by default. Per-environment stores keep
    // the SSR resolver, watches and handle lifetime out of client HMR.
    applyToEnvironment(environment) {
      if (environment.name === "client") return true;
      const { resolveId, load, transform, hotUpdate, closeBundle } = createPlugin(options, state);
      return {
        name: pluginName,
        enforce: options.enforce ?? "pre",
        resolveId,
        load,
        transform,
        hotUpdate,
        closeBundle,
      };
    },
    configResolved(config) {
      // Use the same identity for the workspace boundary and resolved files,
      // including roots reached via a symlink (e.g. /var on macOS).
      state.root = normalizeFilePath(options.cwd ?? config.root ?? state.root);
      state.command = config.command ?? state.command;
      state.conditions = config.resolve?.conditions ?? [];
      const modules = config.css?.modules;
      state.hostPolicy =
        modules === false ||
        config.css?.transformer === "lightningcss" ||
        (modules && (modules.getJSON !== observeHost || Object.keys(modules).length !== 1)) ||
        options.enforce === "post" ||
        config.resolve?.preserveSymlinks;
      state.otherInputs = (config.plugins ?? []).filter(
        (other) =>
          other !== plugin &&
          (configured.has(other) ||
            (other.enforce === "pre" && (other.transform || other.load)) ||
            other.transform?.order === "pre"),
      );
      entryUsage.configure(config, otherPlugin || state.hostPolicy);
      state.preprocess = config.dev?.sourcemap ? vitePreprocessor(config) : undefined;
    },
    buildStart: {
      order: "post",
      handler(input) {
        entryUsage.start(this, input);
      },
    },
    buildEnd(error) {
      if (!error) entryUsage.finish(this);
    },
    configureServer(server) {
      state.server = server;
    },
    async resolveId(id, importer, resolveOptions = {}) {
      if (id === VIRTUAL_MODULE_ID) return RESOLVED_VIRTUAL_MODULE_ID;
      const resource = resources.resolve(id, importer);
      if (resource) return resource;
      if (importer && assetsById.has(id) && assetsById.get(id).owner !== importer) {
        throw new Error("[omena-css] Unrelated CSS asset importer.");
      }
      const asset = assets.get(id);
      if (asset) {
        if (asset.owner !== importer) throw new Error("[omena-css] Unrelated CSS asset importer.");
        return { id: asset.id, moduleSideEffects: "no-treeshake" };
      }
      if (
        state.hostPolicy ||
        !isPlainModuleRequest(id, resolveOptions) ||
        (importer && /\.(?:s[ac]ss|less|css)(?:\?|$)/iu.test(importer))
      )
        return null;
      const effectiveOptions = await resolveEffectiveOptions(options, state);
      if (effectiveOptions.devRuntime === false || effectiveOptions.moduleInterface === false)
        return null;
      const resolved =
        typeof this.resolve === "function"
          ? await this.resolve(id, importer, { ...resolveOptions, skipSelf: true })
          : { id: resolveStyleImport(id, importer, effectiveOptions, state) };
      if (!resolved?.id || resolved.external || !isPlainModuleRequest(resolved.id, resolved))
        return null;
      const fileId = normalizeFilePath(resolved.id);
      if (
        !path.isAbsolute(fileId) ||
        !matchesInclude(fileId, effectiveOptions.include ?? DEFAULT_INCLUDE) ||
        !fs.existsSync(fileId)
      )
        return null;
      if (
        !effectiveOptions.styleInput &&
        state.otherInputs?.some(
          (other) => hookMayRead(other.load, fileId) || hookMayRead(other.transform, fileId),
        )
      ) {
        if (!hostRequests.has(fileId)) hostRequests.set(fileId, hostDecision());
        return null;
      }
      const runtimeId = toDevRuntimeId(fileId);
      entryUsage.resolve(id, importer, resolveOptions, fileId, runtimeId);
      requests.set(runtimeId, fileId);
      return runtimeId;
    },
    async load(id) {
      if (resources.has(id)) return resources.load(this, id);
      if (id === RESOLVED_VIRTUAL_MODULE_ID) {
        const summaries = summarizeViteCache(state.cache).concat(
          Array.from(hostRequests, ([filePath, decision]) => ({ filePath, decision })),
        );
        return `export default ${JSON.stringify(summaries)};\n`;
      }
      let asset = assetsById.get(id);
      if (asset) {
        if (fs.existsSync(id)) throw new Error(`[omena-css] CSS asset path collision at ${id}.`);
        if (!entryUsage.check(this, asset)) {
          const output = await asset.entry.restore();
          const full = prepareAsset(this, asset.fileId, {
            ...asset.entry,
            output,
            summary: output.summary,
            entryRead: undefined,
            cssRead: undefined,
            restore: undefined,
          });
          if (
            full.code !== asset.code ||
            output.summary.execution?.semanticRemovals?.length ||
            assetsById.get(id) !== asset
          ) {
            throw new Error("[omena-css] Cannot safely restore the matching CSS Module pair.");
          }
          publish(full);
          asset = full;
        }
        watchInput(this, asset.fileId);
        return { code: asset.output.code, map: asset.output.map };
      }
      const fileId = requests.get(id);
      if (!fileId) return null;
      const pending = reloading.get(fileId);
      // An HTTP reload during a hot edit sees the last complete pair. It
      // must not take a new ticket for just one member of the pending set.
      const visible =
        pendingEdits.has(fileId) || unpublished.has(fileId) ? assetsByFile.get(fileId) : pending;
      if (visible && visible === assetsByFile.get(fileId)) {
        reloading.delete(fileId);
        if (fs.existsSync(visible.id))
          throw new Error(`[omena-css] CSS asset path collision at ${visible.id}.`);
        for (const dep of reads.get(fileId) ?? []) watchInput(this, dep);
        return { code: visible.code, map: null };
      }
      const job = reserve(this, fileId);
      const initial = { events: new Map(), overlays: new Map() };
      try {
        for (;;) {
          const edit = readEdit(initial);
          const effectiveOptions = await resolveEffectiveOptions(options, state);
          const disk = await edit.readDisk(fileId);
          const inputContext = {
            entryRead: entryUsage.observe(this, fileId, effectiveOptions),
            environment: this.environment,
            resolve: this.resolve?.bind(this),
            addWatchFile: (file) => watchInput(this, file),
            warn: this.warn?.bind(this),
          };
          let entry;
          try {
            entry = await buildRuntimeInput(
              fileId,
              edit.source(fileId, disk),
              disk,
              effectiveOptions,
              state,
              inputContext,
              job.valid,
              edit,
              job,
            );
          } catch (error) {
            if (job.valid() && job.retryInto(initial.events)) continue;
            throw error;
          }
          if (!job.valid()) throw new Error(`[omena-css] Superseded request for ${fileId}.`);
          if (job.retryInto(initial.events)) continue;
          const next = prepareAsset(this, fileId, entry);
          const previous = assetsByFile.get(fileId)?.entry;
          entry.decision.publishedRevision =
            previous?.output === entry.output ? previous.decision.publishedRevision : ++publication;
          watch(this, fileId, entry.dependencyPaths);
          if (!job.valid()) throw new Error(`[omena-css] Superseded request for ${fileId}.`);
          commitScope(fileId, entry);
          publish(next);
          return { code: next.code, map: null };
        }
      } catch (error) {
        if (job.valid()) failed(this, job, error);
        throw error;
      } finally {
        job.finish();
      }
    },
    closeBundle() {
      entryUsage.reset();
      resources.close();
      for (const table of [
        pendingEdits,
        unpublished,
        reloading,
        requests,
        assets,
        assetsById,
        assetsByFile,
        hostRequests,
        hostInputs,
        reads,
        consumers,
        opaqueConsumers,
        inFlight,
        state.cache,
        state.generations,
      ])
        table.clear();
      state.server = undefined;
      const retiring = state.enginePromise;
      state.enginePromise = null;
      state.injected?.engine.close?.();
      state.injected = undefined;
      return retiring?.then(
        (engine) => engine.close?.(),
        () => {},
      );
    },
    async transform(code, id) {
      if (requests.has(id) || assetsById.has(id) || resources.has(id)) return null;
      if (resources.isImporter(id)) return resources.transform(this, code, id);
      if (
        id.endsWith(".module.css") &&
        !id.includes("?") &&
        !id.includes("#") &&
        !id.startsWith("\0") &&
        hostRequests.has(normalizeFilePath(id))
      ) {
        const fileId = normalizeFilePath(id);
        const request = hostDecision();
        const input = { request, overlap: hostInputs.has(fileId) };
        hostRequests.set(fileId, request);
        hostInputs.set(fileId, input);
        try {
          const declaration = await resolveOmenaModuleDeclaration(
            state,
            { stylePath: fileId, styleSource: code },
            options,
          );
          if (hostInputs.get(fileId) === input) input.bindings = declaration.bindings;
        } catch {
          // Observation is optional. Do not change host output when an
          // installed engine cannot interpret this exact stage.
          if (hostInputs.get(fileId) === input) input.bindings = undefined;
        }
        return null;
      }
      // Requests with attributes or query strings, unclaimed modules and
      // preprocessor dependencies belong to the host from input to output.
      if (id.includes("?") || id.includes("#") || (this.environment && DEFAULT_INCLUDE.test(id)))
        return null;

      const clean = cleanViteId(id);
      // A direct legacy transform owns the caller's ID. Once Vite has
      // resolved the workspace, graph keys and the root use real paths.
      const fileId = state.conditions && path.isAbsolute(clean) ? normalizeFilePath(clean) : clean;
      const effectiveOptions = await resolveEffectiveOptions(options, state);
      const include = effectiveOptions.include ?? DEFAULT_INCLUDE;
      if (!matchesInclude(fileId, include)) return null;
      const diskSource = fs.existsSync(fileId) ? fs.readFileSync(fileId, "utf8") : null;
      if (effectiveOptions.requireDiskSource === true && diskSource !== code) {
        const reason =
          diskSource == null ? "has no corresponding disk source" : "differs from disk source";
        this.warn?.(
          `[${pluginName}] skipped ${fileId} in strict disk-source mode: transform input ${reason}.`,
        );
        return null;
      }

      const upstreamMap =
        diskSource !== code ? usableUpstreamSourceMap(this, fileId, diskSource) : null;
      // Stage even the direct legacy hook until the declaration decision
      // is available. A superseded async comparison cannot replace a newer edit.
      let candidate;
      let generation;
      const output = await rebuildViteSource(
        fileId,
        code,
        diskSource,
        upstreamMap,
        effectiveOptions,
        state,
        {
          isCurrent: () => true,
          stage(value) {
            candidate = value;
            generation = state.generations.get(fileId);
          },
          staged: () => candidate,
        },
      );
      if (!candidate) throw new Error(`[omena-css] Superseded input ${fileId}.`);
      if (fileId.endsWith(".module.css") || effectiveOptions.requireMapperParity) {
        const surface = await compareMapperSurface(
          fileId,
          diskSource,
          code,
          candidate,
          effectiveOptions,
          state,
        );
        enforceMapperSurface(fileId, surface, effectiveOptions);
        candidate.decision = {
          owner: "omena",
          current: true,
          stage: "transform",
          mapperSurface: surface,
          mapperInput: surface.status === "sameSource" ? "sameSource" : "unverified",
        };
      }
      if (state.generations.get(fileId) !== generation)
        throw new Error(`[omena-css] Superseded input ${fileId}.`);
      state.cache.set(fileId, candidate);
      watch(this, fileId, state.cache.get(fileId)?.dependencyPaths ?? []);
      reportBundlerHostDiagnostics(this, output, pluginName);
      if (output.code === code) return null;
      return {
        code: output.code,
        map: output.map,
      };
    },
    // Vite calls the environment hook for create/delete too. The old
    // entry point remains for hosts invoking the hook directly.
    hotUpdate(ctx) {
      return plugin.handleHotUpdate.call(this, ctx);
    },
    async handleHotUpdate(ctx) {
      const changedPath = normalizeFilePath(ctx.file);
      const event = editEvent(ctx, changedPath);
      for (const job of inFlight.values()) job.changed.set(changedPath, event);
      if (hostRequests.has(changedPath)) {
        hostRequests.set(changedPath, hostDecision());
        hostInputs.delete(changedPath);
      }
      const graph = this.environment?.moduleGraph ?? ctx.server?.moduleGraph;
      const hot = this.environment?.hot ?? ctx.server?.ws;
      const lookup = this.environment?.pluginContainer;
      const context = {
        environment: this.environment,
        resolve: this.resolve?.bind(this) ?? lookup?.resolveId?.bind(lookup),
        addWatchFile:
          this.addWatchFile?.bind(this) ?? ctx.server?.watcher?.add?.bind(ctx.server.watcher),
        warn: this.warn?.bind(this),
      };
      const resourceModules = resources.modules(changedPath, graph);
      const targets = [
        ...new Set([...(consumers.get(changedPath) ?? []), ...opaqueConsumers]),
      ].toSorted();
      // Vite must receive unowned CSS, query and non-module HMR events.
      if (!targets.length && state.command === "serve") {
        if (resourceModules.length)
          return [...new Set([...(ctx.modules ?? []), ...resourceModules])];
        return;
      }
      if (!targets.length && matchesInclude(changedPath, options.include ?? DEFAULT_INCLUDE))
        targets.push(changedPath);
      if (!targets.length) return;
      // A newer event that touches one pending consumer inherits *all*
      // consumers and all other edited documents in that transaction.
      const group = { files: new Set(targets), events: new Map(), overlays: new Map() };
      const inherited = new Set();
      // Set iteration visits new members too. Follow both kinds of overlap
      // transitively without multiplying work by the size of a cohort.
      for (const target of group.files) {
        for (const prior of [unpublished.get(target), pendingEdits.get(target)]) {
          if (!prior || inherited.has(prior)) continue;
          inherited.add(prior);
          for (const file of prior.files) group.files.add(file);
          for (const [id, overlay] of prior.overlays) group.overlays.set(id, overlay);
          for (const [id, priorEvent] of prior.events ?? []) group.events.set(id, priorEvent);
        }
      }
      group.events.set(changedPath, event);
      const work = Array.from(group.files, (file) => {
        pendingEdits.set(file, group);
        return reserve(context, file, group);
      });
      const current = () =>
        work.every((job) => job.valid() && pendingEdits.get(job.file) === group);
      let active;
      try {
        for (;;) {
          const edit = readEdit(group);
          const effectiveOptions = await resolveEffectiveOptions(options, state);
          if (!current()) return [];
          // Capture edits of unconditional inputs before starting providers.
          // A successor inherits the event promise while it is pending, and
          // a failed cohort retains the overlay even if no provider gets as
          // far as the explicit input reader. Resolved edges stay lazy.
          const eager = new Set(group.files);
          for (const source of effectiveOptions.sources ?? []) {
            const id = normalizeFilePath(
              path.resolve(effectiveOptions.cwd ?? process.cwd(), source),
            );
            if (
              group.events.has(id) &&
              work.some(({ file }) => state.cache.get(file)?.[EXPLICIT_STYLE_READS]?.has(id))
            )
              eager.add(id);
          }
          const observations = await Promise.allSettled(
            [...group.events.keys()].filter((id) => eager.has(id)).map(edit.readDisk),
          );
          if (!current()) return [];
          const rejected = observations.find((item) => item.status === "rejected");
          if (rejected) throw rejected.reason;
          const complete = await Promise.allSettled(
            work.map(async (attempted) => {
              const { file } = attempted;
              const disk = await edit.readDisk(file);
              if (!current()) return null;
              const source = edit.source(file, disk);
              const previousOutput =
                assetsByFile.get(file)?.output ?? state.cache.get(file)?.output;
              const entry = await buildRuntimeInput(
                file,
                source,
                disk,
                effectiveOptions,
                state,
                context,
                current,
                edit,
                attempted,
              );
              if (!current()) return null;
              const asset =
                shouldUseDevRuntime(effectiveOptions, state) && assetsByFile.has(file)
                  ? prepareAsset(context, file, entry)
                  : null;
              return { file, previousOutput, output: entry.output, entry, asset };
            }),
          );
          if (!current()) return [];
          // Compare the full read set, including config, provider dependencies
          // and negative resolution probes discovered after an asynchronous read.
          let stale = false;
          for (const job of work) if (job.retryInto(group.events)) stale = true;
          if (stale) continue;
          const failedJob = complete.find((job) => job.status === "rejected");
          if (failedJob) throw failedJob.reason;
          active = complete.map((job) => job.value);
          break;
        }
        for (const job of active) watch(context, job.file, job.entry.dependencyPaths);
        if (!current()) return [];
      } catch (error) {
        if (!current()) return [];
        const retry = { files: group.files, overlays: group.overlays };
        for (const job of work) unpublished.set(job.file, retry);
        for (const job of work) failed(context, job, error);
        const summary = graph?.getModuleById?.(RESOLVED_VIRTUAL_MODULE_ID);
        if (summary) graph.invalidateModule?.(summary);
        throw error;
      } finally {
        for (const job of work) {
          job.finish();
          if (pendingEdits.get(job.file) === group) pendingEdits.delete(job.file);
        }
      }
      const invalidatedModules = (ctx.modules ?? []).filter(
        (mod) =>
          mod.id?.includes("?") ||
          hostRequests.has(changedPath) ||
          (mod.id && !mod.id.startsWith(DEV_RUNTIME_ID_PREFIX) && !assetsById.has(mod.id)),
      );
      const publishedRevision = ++publication;
      for (const job of active) {
        unpublished.delete(job.file);
        commitScope(job.file, job.entry);
        job.entry.decision.publishedRevision = publishedRevision;
        if (job.asset) publish(job.asset);
        else state.cache.set(job.file, job.entry);
      }
      const summary = graph?.getModuleById?.(RESOLVED_VIRTUAL_MODULE_ID);
      if (summary && summary.id === RESOLVED_VIRTUAL_MODULE_ID) graph.invalidateModule?.(summary);
      for (const { file, previousOutput, output, asset } of active) {
        if (!asset) {
          invalidatedModules.push(...(ctx.modules ?? []));
          continue;
        }
        const runtimeModule = graph?.getModuleById?.(asset.owner);
        const cssModule = graph?.getModuleById?.(asset.id);
        const decision = combineCssModuleExportDelta(
          classifyCssModuleExportDelta(previousOutput?.classExports, output.classExports),
          classifyCssModuleExportDelta(previousOutput?.valueExports, output.valueExports),
        );
        if (runtimeModule && decision !== "styleOnly") reloading.set(file, asset);
        if (decision === "shapeChanged") {
          invalidatedModules.push(...collectAffectedRuntimeModules(runtimeModule));
        } else if (decision === "valueChanged") {
          // Re-fetching the façade after this update must see the new map too.
          // The map notification alone cannot refresh copied class strings.
          // Ask Vite to update the actual importing boundary as well.
          if (runtimeModule) invalidatedModules.push(runtimeModule);
          hot?.send?.({
            type: "custom",
            event: devRuntimeEventName(file),
            data: devRuntimeUpdatePayload(file, output, decision),
          });
        }
        if (
          cssModule &&
          (previousOutput?.code !== output.code ||
            !isDeepStrictEqual(previousOutput?.map ?? null, output.map ?? null) ||
            decision === "shapeChanged")
        ) {
          invalidatedModules.push(cssModule);
        }
      }
      const uniqueModules = [...new Set([...invalidatedModules, ...resourceModules])];
      for (const mod of uniqueModules) {
        graph?.invalidateModule?.(mod);
      }
      return uniqueModules;
    },
  };
  return plugin;
}

// Vite owns source-language resolution and prepend/importer semantics.
// Use a request-local config. The final ordinary asset, not this intermediate
// language step, runs the user's PostCSS plugins, URL handling and extraction.
function vitePreprocessor(config) {
  const settings = new Map();
  return async (id, code, maps) => {
    const { preprocessCSS } = require("vite");
    if (typeof preprocessCSS !== "function")
      throw new Error(`[omena-css] The host cannot preprocess ${id}.`);
    if (!settings.has(maps)) {
      const { preprocessorOptions = {} } = config.css;
      const client = config.environments.client;
      const dev = { ...client.dev, sourcemap: { ...client.dev.sourcemap, css: maps } };
      settings.set(maps, {
        ...config,
        css: {
          ...config.css,
          modules: false,
          postcss: { plugins: [] },
          preprocessorOptions: {
            ...preprocessorOptions,
            scss: { ...preprocessorOptions.scss, sourceMapIncludeSources: maps },
          },
        },
        dev,
        environments: { ...config.environments, client: { ...client, dev } },
      });
    }
    const compiled = await preprocessCSS(code, id, settings.get(maps));
    if (compiled.modules || typeof compiled.code !== "string") {
      throw new Error(`[omena-css] Expected plain preprocessed CSS from ${id}.`);
    }
    const map = maps
      ? usableUpstreamSourceMap({ getCombinedSourcemap: () => compiled.map }, id, code)
      : null;
    return { code: compiled.code, map, dependencies: [...(compiled.deps ?? [])] };
  };
}

// Capture the disk baseline together with Vite's event bytes. A successor
// inherits this promise, never re-reads an expired event.
function editEvent(ctx, id) {
  let observation;
  return () =>
    (observation ??= (async () => {
      if (typeof ctx.read !== "function" || ctx.type === "delete" || !fs.existsSync(id)) return;
      const [disk, code] = await Promise.all([
        fs.promises.readFile(id, "utf8"),
        Promise.resolve().then(() => ctx.read()),
      ]);
      if (code != null && code !== disk) return { disk, code };
    })());
}

// A broad invalidation is not permission to read the changed file. Only
// consume event bytes if the newly selected input actually requests them.
// Each cohort still observes at most one disk/event pair per path.
function readEdit({ events, overlays }) {
  const diskReads = new Map();
  return {
    inputs: new Map(),
    readDisk(id) {
      if (!diskReads.has(id))
        diskReads.set(
          id,
          (async () => {
            const read = events.get(id);
            if (read) {
              overlays.delete(id);
              const overlay = await read();
              if (overlay) overlays.set(id, overlay);
            }
            return fs.promises.readFile(id, "utf8");
          })(),
        );
      return diskReads.get(id);
    },
    source(id, disk) {
      const overlay = overlays.get(id);
      if (overlay?.disk === disk) return overlay.code;
      overlays.delete(id);
      return disk;
    },
  };
}

async function buildRuntimeInput(
  fileId,
  source,
  disk,
  options,
  state,
  context,
  isCurrent,
  edit,
  attempted,
) {
  attempted.opaque = false;
  const inputStages = [];
  const extraReads = new Set();
  const explicitStyleReads = new Set();
  const observed = new Map();
  async function capture(id, code, original) {
    if (!isCurrent()) throw new Error(`[omena-css] Superseded input ${id}.`);
    attempted.add(id);
    if (observed.has(id)) return observed.get(id);
    let shared = edit.inputs?.get(id);
    if (shared && (shared.code !== code || shared.original !== original)) {
      throw new Error(`[omena-css] Conflicting revisions of ${id} in the same edit.`);
    }
    if (!shared) {
      shared = { code, original, reported: new Set(), subscribers: new Set([attempted]) };
      edit.inputs?.set(id, shared);
      let accepting = true;
      const addWatchFile = (file) => {
        if (!accepting) throw new Error("[omena-css] Expired styleInput registration.");
        if (typeof file !== "string" || !path.isAbsolute(file))
          throw new Error("[omena-css] Expected an absolute styleInput dependency.");
        const dep = normalizeFilePath(file);
        if (shared.reported.has(dep)) return;
        shared.reported.add(dep);
        for (const job of shared.subscribers) job.add(dep);
        if (isCurrent()) context.addWatchFile?.(dep);
      };
      shared.prepared = prepare(id, code, original, addWatchFile, shared.reported).finally(() => {
        accepting = false;
      });
    } else {
      shared.subscribers.add(attempted);
      for (const dep of shared.reported) attempted.add(dep);
    }
    let result;
    try {
      result = await shared.prepared;
    } catch (error) {
      // It may have read further inputs before throwing. A failed reply
      // cannot close the read set, even when some paths were registered.
      attempted.opaque = true;
      throw error;
    }
    if (!isCurrent()) throw new Error(`[omena-css] Superseded input ${id}.`);
    const { dependencies, map, stage, mapped } = result;
    for (const dep of dependencies) {
      extraReads.add(dep);
      attempted.add(dep);
    }
    if (options.styleInput || stage === "preprocessed")
      inputStages.push({ id, dependencies, map, original, stage, mapped });
    observed.set(id, { ...result, before: code, original, shared });
    return observed.get(id);
  }
  async function prepare(id, code, original, addWatchFile, reported) {
    if (
      !options.styleInput &&
      state.otherInputs?.some(
        (other) => hookMayRead(other.load, id) || hookMayRead(other.transform, id),
      )
    ) {
      throw new Error(
        `[omena-css] Cannot observe the transformed dependency ${id}. Provide styleInput for this module graph.`,
      );
    }
    let input = options.styleInput
      ? await options.styleInput({ id, code, command: state.command, addWatchFile })
      : { code, dependencies: [], stage: "source" };
    if (
      !input ||
      typeof input.code !== "string" ||
      !Array.isArray(input.dependencies) ||
      input.dependencies.some((file) => typeof file !== "string" || !path.isAbsolute(file))
    ) {
      throw new Error(`[omena-css] Invalid styleInput for ${id}.`);
    }
    if (input.stage != null && !["source", "css"].includes(input.stage)) {
      throw new Error(`[omena-css] Unknown input stage for ${id}.`);
    }
    const compile = state.preprocess && /\.(?:scss|less)$/u.test(id) && input.stage !== "css";
    let stage = input.stage === "css" ? "preprocessed" : options.styleInput ? "provided" : "source";
    if (options.requireDiskSource && original !== input.code) {
      throw new Error(`[omena-css] Transformed input violates strict disk-source mode for ${id}.`);
    }
    // A provider may change only positions. A stale supplied map and no
    // supplied map have different consequences even for identical CSS bytes.
    const supplied = input.map != null;
    let map = usableUpstreamSourceMap(
      { getCombinedSourcemap: () => input.map },
      id,
      original,
      input.code === original,
    );
    if (compile) {
      const compiled = await state.preprocess(id, input.code, options.sourceMap !== false);
      if (!isCurrent()) throw new Error(`[omena-css] Superseded input ${id}.`);
      const upstream = compiled.map;
      map =
        input.code === original && !supplied
          ? upstream
          : upstream && map
            ? composeInputMaps(upstream, [{ id, original, map }], new Map([[id, input]]))
            : null;
      stage = "preprocessed";
      input = {
        code: compiled.code,
        dependencies: [...input.dependencies, ...compiled.dependencies],
      };
    }
    const dependencies = [
      ...new Set([...reported, ...input.dependencies.map(normalizeFilePath)]),
    ].toSorted();
    return { code: input.code, map, stage, dependencies, mapped: supplied || Boolean(map) };
  }
  const target = await capture(fileId, source, disk);
  const readDependency = async (from, specifier, known) => {
    const candidate = specifier.startsWith(".")
      ? normalizeFilePath(path.resolve(path.dirname(from), specifier))
      : null;
    if (candidate) attempted.add(candidate);
    const hostResolution = typeof context.resolve === "function";
    let resolved;
    if (hostResolution) {
      try {
        resolved = await context.resolve(specifier, from, { skipSelf: true });
      } catch (error) {
        attempted.opaque = true;
        throw error;
      }
    } else if (candidate) {
      resolved = { id: candidate };
    }
    const reads = resolved?.meta?.omena?.resolutionReads;
    // Only the exact local fallback has a closed probe set by construction.
    const completeReads = hostResolution ? reads?.complete === true : Boolean(candidate);
    if (!completeReads || !resolved?.id) attempted.opaque = true;
    if (
      !resolved?.id ||
      resolved.external ||
      !path.isAbsolute(resolved.id) ||
      resolved.id.includes("?") ||
      resolved.id.includes("#")
    ) {
      if (specifier.startsWith("."))
        context.addWatchFile?.(path.resolve(path.dirname(from), specifier));
      throw new Error(`[omena-css] Cannot resolve composed module ${specifier} from ${from}.`);
    }
    const id = normalizeFilePath(resolved.id);
    const relative = path.relative(normalizeFilePath(state.root), id);
    if (
      path.isAbsolute(relative) ||
      relative === ".." ||
      relative.startsWith(".." + path.sep) ||
      !/\.(?:css|scss|less)$/u.test(id)
    ) {
      throw new Error(`[omena-css] Unsupported composed input ${id}.`);
    }
    attempted.add(id);
    // Vite does not expose every probe made by a resolver. Carry the
    // observed candidates separately, without deriving absence from a redirect.
    const paths = (files) => {
      if (
        !Array.isArray(files) ||
        files.some((file) => typeof file !== "string" || !path.isAbsolute(file))
      )
        throw new Error(`[omena-css] Invalid resolution reads for ${specifier} from ${from}.`);
      return files.map(normalizeFilePath);
    };
    const watchPaths = [
      ...new Set([...(candidate ? [candidate] : []), ...paths(reads?.dependencies ?? [])]),
    ];
    const missingCandidates = paths(reads?.missingCandidates ?? []);
    const evidence = { watchPaths, missingCandidates, completeReads };
    for (const file of [...watchPaths, ...missingCandidates]) {
      attempted.add(file);
      extraReads.add(file);
    }
    if (known.has(id)) return { ...known.get(id), evidence };
    const original = await (edit.readDisk?.(id) ?? fs.promises.readFile(id, "utf8"));
    const code = edit.source?.(id, original) ?? original;
    const next = await capture(id, code, original);
    return { stylePath: id, styleSource: next.code, evidence };
  };
  let entry;
  const stage = (candidate) => {
    entry = candidate;
  };
  await rebuildViteSource(fileId, target.code, disk, target.map, options, state, {
    readDependency,
    entryRead: context.entryRead,
    environment: context.environment?.name ?? "client",
    conditions: context.environment?.config?.resolve?.conditions ?? state.conditions ?? [],
    inputStages,
    isCurrent,
    edit: {
      ...edit,
      readDisk(id) {
        explicitStyleReads.add(normalizeFilePath(id));
        attempted.add(normalizeFilePath(id));
        return edit.readDisk(id);
      },
    },
    capture,
    stage,
    staged: () => entry,
  });
  if (!isCurrent() || !entry) throw new Error(`[omena-css] Superseded input ${fileId}.`);
  entry[EXPLICIT_STYLE_READS] = explicitStyleReads;
  entry.dependencyPaths = [...new Set([...entry.dependencyPaths, ...extraReads])].toSorted();
  for (const path of entry.dependencyPaths) attempted.add(path);
  // Compare the declaration of the exact text available to the external
  // mapper with the runtime projection *before* this publication is visible.
  const mapperSurface = await compareMapperSurface(
    fileId,
    source,
    target.code,
    entry,
    options,
    state,
    source !== disk,
  );
  const dependencies = [];
  for (const [id, input] of observed) {
    if (id === fileId || !id.endsWith(".module.css") || input.before === input.code) continue;
    // An unchanged entry may compose a key that exists only in the provider
    // output. Check each changed dependency once per edit, without replaying it.
    input.shared.surface ??= compareMapperSurface(
      id,
      input.before,
      input.code,
      null,
      options,
      state,
      input.original !== input.before,
    );
    dependencies.push({ filePath: id, ...(await input.shared.surface) });
  }
  if (dependencies.length) mapperSurface.dependencies = dependencies;
  if (!isCurrent()) throw new Error(`[omena-css] Superseded input ${fileId}.`);
  enforceMapperSurface(fileId, mapperSurface, options);
  entry.decision = {
    owner: "omena",
    current: true,
    readScope: attempted.opaque ? "allEvents" : "dependencies",
    stage: target.stage,
    surface: "typedNamespaces",
    mapperInput:
      mapperSurface.status === "sameSource" && source === disk ? "sameSource" : "unverified",
    mapperSurface,
  };
  if (inputStages.length && entry.output.map && !entry.output.composedInputMap) {
    const map = composeInputMaps(entry.output.map, inputStages, observed);
    entry.output = { ...entry.output, map, composedInputMap: true };
  }
  return entry;
}

function enforceMapperSurface(id, surface, options) {
  const failed = surface.dependencies?.find((item) => !item.compatible);
  surface.graphCompatible = surface.compatible && !failed;
  if (options.requireMapperParity && !surface.graphCompatible) {
    throw new Error(
      `[omena-css] Cannot establish TypeScript mapper parity for ${failed?.filePath ?? id} (${failed?.status ?? surface.status}).`,
    );
  }
}

async function compareMapperSurface(
  fileId,
  source,
  target,
  entry,
  options,
  state,
  overlay = false,
) {
  const provenance = entry?.sourceProvenance;
  const revision = {
    source: overlay ? "overlay" : "disk",
    sourceDigest: overlay ? null : (provenance?.diskDigest ?? null),
    runtimeDigest: provenance?.inputDigest ?? null,
  };
  const runtime = entry?.output.moduleInterface;
  const unavailable = (reason) => ({
    ...revision,
    status: "unsupported",
    compatible: false,
    coordinates: "unverified",
    reason,
  });
  if (!fileId.endsWith(".module.css")) return unavailable("unsupportedLanguage");
  if (entry && (!runtime?.moduleProjection?.bindings || !runtime.typescriptDeclaration))
    return unavailable("missingProjection");
  if (typeof source !== "string") return unavailable("missingOriginal");
  const same = target === source;
  if (same && !options.requireMapperParity) {
    return { ...revision, status: "sameSource", compatible: true, coordinates: "source" };
  }
  const local = (styleSource) =>
    resolveOmenaModuleDeclaration(state, { stylePath: fileId, styleSource }, options);
  let original, projected;
  try {
    original = await local(source);
    projected = runtime
      ? { text: runtime.typescriptDeclaration, bindings: runtime.moduleProjection.bindings }
      : await local(target);
  } catch {
    return unavailable("missingLocalDeclaration");
  }
  const bindings = projected.bindings;
  const shape = (table) =>
    table.map(({ kind, name, canonicalName, namedExport, namedRejection }) => [
      kind,
      name,
      canonicalName,
      namedExport,
      namedRejection,
    ]);
  const compatible =
    original.text === projected.text &&
    isDeepStrictEqual(shape(original.bindings), shape(bindings));
  const difference = (left, right) => {
    const seen = new Set(right.map(({ kind, name }) => JSON.stringify([kind, name])));
    return left
      .filter(({ kind, name }) => !seen.has(JSON.stringify([kind, name])))
      .map(({ kind, name }) => ({ kind, name }));
  };
  return {
    ...revision,
    status: compatible ? (same ? "sameSource" : "sameBindings") : "differentBindings",
    compatible,
    coordinates: compatible && same ? "source" : "unverified",
    ...(!compatible && {
      missingAtRuntime: difference(original.bindings, bindings),
      addedAtRuntime: difference(bindings, original.bindings),
    }),
  };
}

function composeInputMaps(map, stages, observed) {
  const changed = stages.filter(
    ({ id, original, mapped, map }) => mapped || map || observed.get(id).code !== original,
  );
  if (!changed.length) return map;
  return composeOmenaSourceMaps(
    map,
    changed.map(({ id, map }) => ({ id, map, code: observed.get(id).code })),
  );
}

async function rebuildViteSource(
  fileId,
  source,
  diskSource,
  upstreamMap,
  effectiveOptions,
  state,
  host = {},
) {
  const isDiskBacked = diskSource === source;
  const diskDigest = isDiskBacked
    ? null
    : diskSource == null
      ? null
      : await resolveOmenaSourceContentDigest(fileId, diskSource, effectiveOptions, state);
  const classification = isDiskBacked
    ? "disk-backed"
    : upstreamMap == null
      ? "virtual-only"
      : "virtual-with-map";
  const identityContext = isDiskBacked
    ? undefined
    : {
        sourceProvenance: {
          schemaVersion: "0",
          product: "omena-vite.virtual-source-provenance",
          classification,
          diskDigest,
          upstreamMapPresent: upstreamMap != null,
          upstreamMap,
        },
      };
  if (host.isCurrent && !host.isCurrent())
    throw new Error(`[omena-css] Superseded input ${fileId}.`);
  const output = await rebuildAndCache(fileId, source, effectiveOptions, state, {
    ...identityContext,
    ...host,
  });
  const entry = host.staged ? host.staged() : state.cache.get(fileId);
  if (entry?.output === output) {
    const inputDigest = entry.buildSnapshotIdentity?.targetSourceDigest;
    const hasInputDigest = typeof inputDigest === "string" && inputDigest.startsWith("blake3:");
    const reason = hasInputDigest ? null : (entry.cacheBypassReason ?? "missingTargetSourceDigest");
    if (inputDigest != null && !hasInputDigest) {
      throw new Error(
        `[omena-css] ${fileId} returned an invalid build-snapshot target-source digest.`,
      );
    }
    entry.sourceProvenance = {
      schemaVersion: "0",
      product: "omena-vite.virtual-source-provenance",
      classification,
      diskDigest: isDiskBacked ? (hasInputDigest ? inputDigest : null) : diskDigest,
      inputDigest: hasInputDigest ? inputDigest : null,
      reason,
      upstreamMapPresent: upstreamMap != null,
      upstreamMapSources: upstreamMap?.sources ?? [],
    };
  }
  return output;
}

function usableUpstreamSourceMap(pluginContext, fileId, diskSource, allowIdentity = false) {
  if (diskSource == null || typeof pluginContext.getCombinedSourcemap !== "function") return null;
  let candidate;
  try {
    candidate = pluginContext.getCombinedSourcemap();
  } catch {
    return null;
  }
  const map = normalizeSourceMap(candidate);
  if (!map) return null;

  const normalizedFileId = normalizeFilePath(fileId);
  const matchingSourceIndexes = map.sources.flatMap((source, index) =>
    normalizeFilePath(source) === normalizedFileId ? [index] : [],
  );
  if (
    matchingSourceIndexes.length !== 1 ||
    map.sourcesContent?.[matchingSourceIndexes[0]] !== diskSource
  ) {
    return null;
  }

  let hasMappedSegment = false;
  let hasNonIdentitySegment = false;
  let consumer;
  try {
    consumer = new SourceMapConsumer(map);
    consumer.eachMapping((mapping) => {
      if (mapping.originalLine == null || mapping.originalColumn == null) return;
      if (mapping.source == null || normalizeFilePath(mapping.source) !== normalizedFileId) return;
      hasMappedSegment = true;
      if (
        mapping.generatedLine !== mapping.originalLine ||
        mapping.generatedColumn !== mapping.originalColumn
      ) {
        hasNonIdentitySegment = true;
      }
    });
  } catch {
    return null;
  } finally {
    consumer?.destroy?.();
  }
  if (!hasMappedSegment || (!allowIdentity && !hasNonIdentitySegment)) return null;
  return {
    ...map,
    file: map.file ?? fileId,
  };
}

function normalizeSourceMap(candidate) {
  if (
    candidate?.version !== 3 ||
    !Array.isArray(candidate.sources) ||
    !Array.isArray(candidate.names) ||
    typeof candidate.mappings !== "string" ||
    candidate.mappings.length === 0
  ) {
    return null;
  }
  return {
    version: 3,
    ...(typeof candidate.file === "string" ? { file: candidate.file } : {}),
    sources: candidate.sources.map(String),
    ...(Array.isArray(candidate.sourcesContent)
      ? {
          sourcesContent: candidate.sourcesContent.map((source) =>
            source == null ? null : String(source),
          ),
        }
      : {}),
    names: candidate.names.map(String),
    mappings: candidate.mappings,
  };
}

function summarizeViteCache(cache) {
  return summarizeCache(cache).map((entry) => ({
    ...entry,
    sourceProvenance: cache.get(entry.filePath)?.sourceProvenance ?? null,
    decision: cache.get(entry.filePath)?.decision,
  }));
}

function shouldUseDevRuntime(options, state) {
  return options.devRuntime !== false && state.command === "serve";
}

function resolveStyleImport(id, importer, options, state) {
  const cleanId = cleanViteId(id);
  if (!cleanId || cleanId.startsWith("\0")) return null;
  if (path.isAbsolute(cleanId)) return normalizeFilePath(cleanId);
  if (cleanId.startsWith("/")) {
    return normalizeFilePath(path.resolve(options.cwd ?? state.root, cleanId.slice(1)));
  }
  if (!importer || importer.startsWith("\0")) return null;
  return normalizeFilePath(path.resolve(path.dirname(cleanViteId(importer)), cleanId));
}

function toDevRuntimeId(filePath) {
  return `${DEV_RUNTIME_ID_PREFIX}${Buffer.from(normalizeFilePath(filePath), "utf8").toString("base64url")}`;
}

// Only a declared hook filter can prove a user hook won't run on a
// module. Unknown filter expressions and globs stay with the host.
function hookMayRead(hook, file) {
  if (!hook) return false;
  const filter = hook.filter?.id;
  if (filter == null) return true;
  const name = file.replaceAll("\\", "/");
  const matches = (pattern) => pattern instanceof RegExp && new RegExp(pattern).test(name);
  if ([filter.exclude].flat().some(matches)) return false;
  const includes = [filter.include ?? filter].flat();
  return (
    !includes.length || includes.some((pattern) => !(pattern instanceof RegExp) || matches(pattern))
  );
}

function isPlainModuleRequest(id, { attributes, phase }) {
  return (
    !id.startsWith("\0") &&
    !id.includes("?") &&
    !id.includes("#") &&
    !Object.keys(attributes ?? {}).length &&
    (phase == null || phase === "evaluation") &&
    DEFAULT_INCLUDE.test(id)
  );
}

function renderCssModule(filePath, output, cssImport) {
  const { classExports, valueExports, runtimeNamedExports: selected } = output;
  if (!classExports || !valueExports) {
    throw new Error("[omena-css] runtime requires typed CSS Module export namespaces.");
  }
  if (!Array.isArray(selected))
    throw new Error("[omena-css] Adapter omitted the runtime binding table.");
  const bindings = selected.map(({ exportedName, kind }, index) => {
    if (
      !/^[$_\p{ID_Start}][$\u200C\u200D\p{ID_Continue}]*$/u.test(exportedName) ||
      exportedName === "default"
    ) {
      throw new Error("[omena-css] Invalid named binding in module interface.");
    }
    const family = kind === "class" ? "classExports" : "valueExports";
    return {
      local: `$omena${index}`,
      exportedName,
      expression: `${family}[${JSON.stringify(exportedName)}]`,
    };
  });
  const renderRecord = (value) =>
    `Object.assign(Object.create(null), JSON.parse(${JSON.stringify(JSON.stringify(value))}))`;
  return [
    `import ${JSON.stringify(cssImport)};`,
    `const classExports = ${renderRecord(classExports)};`,
    `const valueExports = ${renderRecord(valueExports)};`,
    ...bindings.map(({ local, expression }) => `const ${local} = ${expression};`),
    `export default classExports;`,
    `export { ${["classExports", "valueExports", ...bindings.map(({ local, exportedName }) => `${local} as ${exportedName}`)].join(", ")} };`,
    ``,
  ].join("\n");
}

function classifyCssModuleExportDelta(previousExports, nextExports) {
  if (!previousExports || !nextExports) return "shapeChanged";
  const previousKeys = Object.keys(previousExports).toSorted();
  const nextKeys = Object.keys(nextExports).toSorted();
  if (
    previousKeys.length !== nextKeys.length ||
    previousKeys.some((key, index) => key !== nextKeys[index])
  ) {
    return "shapeChanged";
  }
  return previousKeys.every((key) => previousExports[key] === nextExports[key])
    ? "styleOnly"
    : "valueChanged";
}

function combineCssModuleExportDelta(left, right) {
  if (left === "shapeChanged" || right === "shapeChanged") return "shapeChanged";
  if (left === "valueChanged" || right === "valueChanged") return "valueChanged";
  return "styleOnly";
}

function reportBundlerHostDiagnostics(context, output, pluginName) {
  for (const diagnostic of output.moduleInterface?.diagnostics ?? []) {
    context.warn?.(`[${pluginName}] ${diagnostic.code}: ${diagnostic.message}`);
  }
}

function collectAffectedRuntimeModules(runtimeModule) {
  if (!runtimeModule) return [];
  const affected = [];
  const pending = [runtimeModule];
  const seen = new Set();
  while (pending.length > 0) {
    const current = pending.shift();
    if (!current || seen.has(current)) continue;
    seen.add(current);
    affected.push(current);
    for (const importer of current.importers ?? []) {
      if (!seen.has(importer) && !importer.acceptedHmrDeps?.has(current)) pending.push(importer);
    }
  }
  return affected;
}

function devRuntimeUpdatePayload(filePath, output, decision) {
  return {
    filePath,
    decision,
    classExports: output.classExports,
    valueExports: output.valueExports,
    sourceMapSources: output.map?.sources ?? [],
  };
}

function devRuntimeEventName(filePath) {
  const hash = crypto.createHash("sha256").update(normalizeFilePath(filePath)).digest("hex");
  return `omena-css:update:${hash.slice(0, 16)}`;
}

function cleanViteId(id) {
  return id.split("?", 1)[0];
}

module.exports = {
  MINIFY_PASS_IDS,
  TREE_SHAKE_PASS_IDS,
  VIRTUAL_MODULE_ID,
  classifyCssModuleExportDelta,
  omenaCss,
  default: omenaCss,
};
