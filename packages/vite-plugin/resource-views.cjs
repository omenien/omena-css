// Capture attributes before Vite can erase them. Only the Rust/OXC request
// projection supplies edit spans. The host owns resolution, assets and HMR.
const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");
const { MagicString } = require("magic-string");
const {
  DEFAULT_INCLUDE,
  matchesInclude,
  normalizeFilePath,
  readOmenaSourceRequests,
} = require("@omena/css-build-adapter");

const prefix = "virtual:omena-css/resource/";
const kinds = new Map([
  ["stylesheet", "css"],
  ["text", "text"],
  ["bytes", "bytes"],
]);
function unsupported(name, reason) {
  throw new Error(`[omena-css] Unsupported resource request for ${name} (${reason}).`);
}

function prepare(file, kind) {
  const digest = crypto
    .createHash("sha256")
    .update(JSON.stringify([file, kind]))
    .digest("hex");
  const name = prefix + digest;
  const id = "\0" + name;
  // Ordinary CSS, requested as a string. Vite owns URL handling and asset
  // emission with the original directory as the resolution base.
  const asset =
    kind === "stylesheet"
      ? {
          name: name + "/sheet",
          id: path.join(path.dirname(file), ".omena-sheet-" + digest + ".css") + "?inline",
          file,
          kind: "sheetInput",
          importers: new Set([id]),
        }
      : null;
  return { file, kind, asset, id, name, importers: new Set() };
}

function createResourceViews(options, state, { watchInput, canRead }) {
  const enabled = new Set(options.importAttributes ?? []);
  const byId = new Map();
  const byFile = new Map();
  const bySpecifier = new Map();
  const imports = new Map();
  const pending = new Map();

  function commit(importer, items) {
    const names = new Set();
    for (const prepared of items) {
      const item = bySpecifier.get(prepared.name) ?? prepared;
      if (item.file !== prepared.file || item.kind !== prepared.kind)
        unsupported(prepared.file, "resource id collision");
      names.add(item.name);
      item.importers.add(importer);
      bySpecifier.set(item.name, item);
      byId.set(item.id, item);
      if (item.asset) {
        byId.set(item.asset.id, item.asset);
        bySpecifier.set(item.asset.name, item.asset);
      }
      if (!byFile.has(item.file)) byFile.set(item.file, new Set());
      byFile.get(item.file).add(item);
    }
    for (const name of imports.get(importer) ?? []) {
      if (names.has(name)) continue;
      const item = bySpecifier.get(name);
      item.importers.delete(importer);
      if (item.importers.size) continue;
      bySpecifier.delete(name);
      byId.delete(item.id);
      if (item.asset) {
        byId.delete(item.asset.id);
        bySpecifier.delete(item.asset.name);
      }
      const files = byFile.get(item.file);
      files.delete(item);
      if (!files.size) byFile.delete(item.file);
    }
    if (names.size) imports.set(importer, names);
    else imports.delete(importer);
  }

  async function lower(context, code, id, current) {
    const input = await readOmenaSourceRequests(
      state,
      { sourcePath: id.split(/[?#]/u, 1)[0], source: code },
      options,
    );
    if (!current()) unsupported(id, "stale importer");
    if (!input.occurrences.length) {
      commit(id, []);
      return null;
    }
    if (!input.complete) unsupported(id, "incomplete importer");
    const edits = new MagicString(code);
    const bytes = Buffer.from(code);
    const items = [];
    const files = new Map();
    let cursor = 0,
      offset = 0;
    function position(at) {
      if (
        !Number.isSafeInteger(at) ||
        at < cursor ||
        at > bytes.length ||
        (at < bytes.length && (bytes[at] & 192) === 128)
      )
        unsupported(id, "invalid request range");
      offset += bytes.toString("utf8", cursor, at).length;
      cursor = at;
      return offset;
    }
    for (const occurrence of input.occurrences) {
      const { specifier, kind, startByte, endByte, sourceEndByte, attributesEndByte } = occurrence;
      if (kind === "nonLiteral" && !specifier) unsupported(id, kind);
      if (typeof specifier !== "string") unsupported(id, "invalid request");
      if (!DEFAULT_INCLUDE.test(specifier.split(/[?#]/u, 1)[0])) continue;
      if (
        kind === "unknownQualifier" ||
        kind === "dynamicOptions" ||
        kind === "unsupportedPhase" ||
        kind === "unknownAttributes"
      )
        unsupported(specifier, kind);
      if (!files.has(specifier))
        files.set(specifier, await context.resolve(specifier, id, { skipSelf: true }));
      if (!current()) unsupported(id, "stale importer");
      const resolved = files.get(specifier);
      if (!resolved?.id || resolved.external) unsupported(specifier, "unresolved resource");
      if (!path.isAbsolute(resolved.id) || resolved.id.includes("?") || resolved.id.includes("#"))
        unsupported(specifier, "unverified resolution");
      const file = normalizeFilePath(resolved.id);
      if (!matchesInclude(file, options.include ?? DEFAULT_INCLUDE)) continue;
      if (!canRead(file)) {
        if (enabled.size) unsupported(specifier, "unverified input provider");
        continue;
      }
      const attribute = kinds.get(kind);
      if (!attribute || !enabled.has(attribute))
        unsupported(specifier, attribute ? `enable importAttributes for ${attribute}` : kind);
      if (
        kind === "stylesheet" &&
        (!file.endsWith(".css") || context.environment?.config?.consumer === "server")
      )
        unsupported(specifier, "CSSStyleSheet requires browser CSS");
      const item = prepare(file, kind);
      const start = position(startByte);
      const end = position(endByte);
      const sourceEnd = position(sourceEndByte);
      const tail = position(attributesEndByte);
      if (
        start < 1 ||
        end <= start ||
        sourceEnd < end + 1 ||
        tail <= sourceEnd ||
        (!occurrence.dynamic && sourceEnd !== end + 1) ||
        !["'", '"', "\x60"].includes(code[start - 1]) ||
        code[start - 1] !== code[end]
      )
        unsupported(specifier, "unverified request span");
      // Preserve authored quotes, surrounding statements and dynamic imports.
      edits.overwrite(start, end, item.name);
      edits.remove(sourceEnd, tail);
      items.push(item);
    }
    if (!current()) unsupported(id, "stale importer");
    commit(id, items);
    if (!items.length) return null;
    return {
      code: edits.toString(),
      map: edits.generateMap({ source: id, includeContent: true, hires: true }),
    };
  }

  return {
    isImporter(id) {
      return (
        !state.hostPolicy &&
        options.devRuntime !== false &&
        options.moduleInterface !== false &&
        !id.startsWith("\0") &&
        /\.[cm]?[jt]sx?(?:\?.*)?$/iu.test(id) &&
        !/[?&](?:raw|url|inline|worker|sharedworker)(?:[&=]|$)/u.test(id)
      );
    },
    async transform(context, code, id) {
      if (
        !(code.includes("import") || code.includes("export")) ||
        !(
          code.includes("with") ||
          code.includes("assert") ||
          code.includes("source") ||
          code.includes("defer") ||
          code.includes(",")
        ) ||
        !(code.includes(".module.") || code.includes("\\"))
      ) {
        pending.delete(id);
        commit(id, []);
        return null;
      }
      const ticket = Symbol(id);
      pending.set(id, ticket);
      const current = () => pending.get(id) === ticket;
      try {
        return await lower(context, code, id, current);
      } finally {
        if (current()) pending.delete(id);
      }
    },
    resolve(name, importer) {
      if (!name.startsWith(prefix)) return null;
      const item = bySpecifier.get(name);
      if (!item?.importers.has(importer)) unsupported(name, "unrelated importer");
      return item.id;
    },
    has(id) {
      return byId.has(id);
    },
    async load(context, id) {
      const item = byId.get(id);
      if (!item || !canRead(item.file) || normalizeFilePath(item.file) !== item.file)
        unsupported(id, "expired resource");
      watchInput(context, item.file);
      if (item.asset) {
        return `import css from ${JSON.stringify(item.asset.name)};const sheet=new CSSStyleSheet();sheet.replaceSync(css);export default sheet;`;
      }
      if (item.kind === "sheetInput" && fs.existsSync(id.split("?", 1)[0]))
        unsupported(item.file, "stylesheet path collision");
      const buffer = await fs.promises.readFile(item.file);
      if (byId.get(id) !== item) unsupported(id, "expired resource");
      if (item.kind === "sheetInput") return buffer.toString("utf8");
      if (item.kind === "text") return `export default ${JSON.stringify(buffer.toString("utf8"))};`;
      return `export default Uint8Array.from(atob(${JSON.stringify(buffer.toString("base64"))}), c => c.charCodeAt(0));`;
    },
    modules(file, graph) {
      return Array.from(byFile.get(file) ?? [], (item) =>
        graph?.getModuleById?.(item.asset?.id ?? item.id),
      ).filter(Boolean);
    },
    close() {
      for (const store of [pending, imports, byId, byFile, bySpecifier]) store.clear();
    },
  };
}

module.exports = { createResourceViews };
