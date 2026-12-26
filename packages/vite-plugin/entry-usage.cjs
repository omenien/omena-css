const fs = require("node:fs");
const path = require("node:path");

// The CSS load hook runs before reverse importers are available. Prove the
// complete forward program instead. An explicit entry is necessary but never
// sufficient: Rust checks all imports and reads against the actual files.
function createEntryUsage() {
  let config;
  let entry;
  let edge;
  let committed;
  let otherPlugin = false;

  function graph(ctx, asset, final) {
    if (!edge || !entry || !ctx.getModuleIds || !ctx.getModuleInfo) return;
    const ids = [...ctx.getModuleIds()];
    const expected = [entry, edge.facade];
    if (asset) expected.push(asset.id);
    if (ids.length !== expected.length || !expected.every((id) => ids.includes(id))) return;
    const [main, facade, css] = expected.map((id) => ctx.getModuleInfo(id));
    if (
      !main?.isEntry ||
      typeof main.code !== "string" ||
      !facade ||
      facade.isEntry ||
      !only(main.importedIds, edge.facade) ||
      main.importers.length ||
      [main, facade, css].some(
        (m) =>
          m &&
          (m.isExternal ||
            m.dynamicallyImportedIds?.length ||
            m.dynamicImporters?.length ||
            m.implicitlyLoadedAfterOneOf?.length ||
            m.implicitlyLoadedBefore?.length),
      )
    )
      return;
    if (
      asset &&
      (!css ||
        css.isEntry ||
        css.importedIds.length ||
        !only(facade.importedIds, asset.id) ||
        facade.code !== asset.code)
    )
      return;
    if (final && (!only(facade.importers, entry) || !only(css.importers, edge.facade))) return;
    return { sourcePath: entry, source: main.code };
  }

  return {
    configure(resolved, hasOtherPlugin) {
      config = resolved;
      otherPlugin = hasOtherPlugin;
    },
    start(ctx, opts) {
      entry = edge = committed = undefined;
      if (
        !config ||
        config.command !== "build" ||
        ctx.environment?.name !== "client" ||
        otherPlugin ||
        config.build?.lib ||
        config.build?.ssr ||
        config.build?.watch ||
        Object.keys(config.environments ?? {}).some((k) => k !== "client") ||
        config.consumer === "server" ||
        ctx.environment.config?.consumer !== "client"
      )
        return;
      const build = config.build;
      const environment = ctx.environment.config;
      const variants = [build, environment.build].filter(Boolean);
      const bundlers = variants
        .flatMap((b) => [b.rolldownOptions, b.rollupOptions])
        .filter(Boolean);
      const input = bundlers.find((b) => b.input != null)?.input;
      if (
        variants.some(
          (b) => b.lib || b.ssr || b.watch || b.ssrManifest || b.modulePreload?.resolveDependencies,
        ) ||
        bundlers.some(
          (b) =>
            (b.input != null && b.input !== input) ||
            b.plugins ||
            b.transform ||
            b.inject ||
            b.external ||
            b.output ||
            b.define ||
            b.jsx ||
            b.shimMissingExports,
        ) ||
        [config, environment].some(
          (c) =>
            c.css?.postcss ||
            c.oxc?.inject ||
            c.oxc?.define ||
            c.esbuild?.inject ||
            c.esbuild?.define ||
            Object.keys(c.define ?? {}).length,
        )
      )
        return;
      if (
        typeof input !== "string" ||
        !path.isAbsolute(input) ||
        !/\.m?js$/u.test(input) ||
        !only(opts.input, input) ||
        config.resolve?.preserveSymlinks ||
        environment.resolve?.preserveSymlinks
      )
        return;
      entry = input;
    },
    resolve(id, importer, options, file, facade) {
      if (!entry) return;
      if (
        entry !== importer ||
        options.kind !== "import-statement" ||
        options.ssr ||
        id !== "./" + path.basename(file) ||
        path.resolve(path.dirname(entry), id) !== file ||
        (edge && edge.facade !== facade)
      ) {
        entry = undefined;
        return;
      }
      edge = { file, facade };
    },
    observe(ctx, file, options) {
      if (
        edge?.file !== file ||
        !file.endsWith(".module.css") ||
        options.closedStyleWorld !== true ||
        options.context?.closedStyleWorld === false ||
        !(options.treeShake || options.passes?.includes("tree-shake-class")) ||
        options.styleInput ||
        options.sources?.length ||
        options.packageManifests?.length ||
        options.bundle ||
        options.targetQuery ||
        options.legacyEmission ||
        hasPostcssConfig(config.root)
      )
        return;
      return graph(ctx);
    },
    check(ctx, asset, final = false) {
      if (!asset?.entry.entryRead) return true;
      const now = graph(ctx, asset, final);
      const read = asset.entry.entryRead;
      if (!now || !read || now.source !== read.source || now.sourcePath !== read.sourcePath)
        return false;
      try {
        if (
          fs.readFileSync(read.sourcePath, "utf8") !== read.source ||
          fs.readFileSync(asset.fileId, "utf8") !== asset.entry.cssRead
        )
          return false;
      } catch {
        return false;
      }
      if (!final) committed = asset;
      return true;
    },
    finish(ctx) {
      const asset = committed;
      committed = undefined;
      if (asset && !this.check(ctx, asset, true)) {
        throw new Error(
          "[omena-css] Entry graph changed after CSS extraction. Discarding an unverified output.",
        );
      }
    },
    reset() {
      entry = edge = committed = config = undefined;
    },
  };
}

function only(ids, id) {
  return Array.isArray(ids) && ids.length === 1 && ids[0] === id;
}

// Discovery must never execute project configuration. If the host could
// supply a processor, keep all rules and let Vite run it exactly once.
function hasPostcssConfig(root) {
  try {
    for (let dir = root; ; dir = path.dirname(dir)) {
      const names = fs.readdirSync(dir);
      if (names.some((name) => name.startsWith(".postcssrc") || name.startsWith("postcss.config.")))
        return true;
      if (
        names.includes(".config") &&
        fs
          .readdirSync(path.join(dir, ".config"))
          .some((name) => name.startsWith("postcss") || name.startsWith(".postcssrc"))
      )
        return true;
      if (
        names.includes("package.json") &&
        Object.hasOwn(
          JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8")),
          "postcss",
        )
      )
        return true;
      if (path.dirname(dir) === dir) return false;
    }
  } catch {
    return true;
  }
}

module.exports = { createEntryUsage };
