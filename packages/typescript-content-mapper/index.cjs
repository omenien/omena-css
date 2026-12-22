"use strict";

const path = require("node:path");
const {
  createMessageConnection,
  StreamMessageReader,
  StreamMessageWriter,
} = require("vscode-jsonrpc/node");
const {
  createOmenaBuildState,
  resolveOmenaModuleDeclaration,
} = require("@omena/css-build-adapter");

const READ_FEATURES = 1 | 8 | 64 | 128;
const MAX_FILES = 512;
const MAX_BYTES = 8 * 1024 * 1024;

function offsetTable(text, bytes, encoding) {
  // Convert only boundaries in this exact revision. Native spans are UTF-8.
  if (encoding === "utf-8") return (value) => value;
  const offsets = new Map([[0, 0]]);
  let byte = 0,
    unit = 0;
  for (const scalar of text) {
    byte += Buffer.byteLength(scalar);
    unit += scalar.length;
    offsets.set(byte, unit);
  }
  if (byte !== bytes.length) throw new Error("Inconsistent UTF-8 size.");
  return (value) => {
    if (!offsets.has(value)) throw new Error("Offset splits a Unicode scalar.");
    return offsets.get(value);
  };
}

function projectDeclaration({ text, bindings, spans }, content, fileName, encoding) {
  const current = Buffer.from(content);
  const generated = Buffer.from(text);
  const originalOffset = offsetTable(content, current, encoding);
  const virtualOffset = offsetTable(text, generated, encoding);
  const mappings = [];
  let previousEnd = 0;
  for (const { bindingIndex, startByte, endByte, source: origin } of spans) {
    const binding = bindings[bindingIndex];
    if (
      !binding ||
      !Number.isSafeInteger(startByte) ||
      !Number.isSafeInteger(endByte) ||
      startByte < previousEnd ||
      endByte <= startByte ||
      endByte > generated.length
    ) {
      throw new Error("Invalid Omena declaration range.");
    }
    previousEnd = endByte;
    // Only Rust may attest an original range. Still check the bytes and
    // coordinates at the wire boundary before projecting a TypeScript edit.
    if (!origin) continue;
    if (
      path.normalize(origin.stylePath) !== path.normalize(fileName) ||
      origin.kind !== binding.kind ||
      !Number.isSafeInteger(origin.startByte) ||
      !Number.isSafeInteger(origin.endByte) ||
      origin.startByte < 0 ||
      origin.endByte <= origin.startByte ||
      origin.endByte > current.length
    ) {
      throw new Error("Invalid Omena source range.");
    }
    const value = Buffer.from(binding.name);
    if (
      !generated.subarray(startByte, endByte).equals(value) ||
      !current.subarray(origin.startByte, origin.endByte).equals(value)
    ) {
      throw new Error("Stale Omena source mapping.");
    }
    const start = virtualOffset(startByte),
      source = originalOffset(origin.startByte);
    mappings.push([
      start,
      virtualOffset(endByte) - start,
      source,
      originalOffset(origin.endByte) - source,
      0,
      READ_FEATURES,
    ]);
  }
  return { extension: ".ts", text, mappings };
}

function listen() {
  const projects = new Map();
  const connection = createMessageConnection(
    new StreamMessageReader(process.stdin),
    new StreamMessageWriter(process.stdout),
  );
  let encoding;
  connection.onRequest("initialize", ({ positionEncodings }) => {
    if (encoding) throw new Error("Already initialized.");
    encoding = ["utf-8", "utf-16"].find((candidate) => positionEncodings.includes(candidate));
    if (!encoding) throw new Error("Unsupported TypeScript position encoding.");
    return { positionEncoding: encoding, diagnosticSource: "omena" };
  });
  connection.onRequest(
    "openProject",
    ({ projectHandle, configFileName, options, compilerOptions }) => {
      if (!encoding || projects.has(projectHandle)) throw new Error("Invalid project lifetime.");
      const root = configFileName ? path.dirname(configFileName) : process.cwd();
      const optionDiagnostics = Object.keys(options ?? {}).map((key) => ({
        path: [key],
        code: 1,
        messageText: `Unknown Omena content mapper option '${key}'.`,
      }));
      projects.set(projectHandle, {
        state: createOmenaBuildState({ cwd: root }),
        compilerOptions,
        files: new Map(),
        bytes: 0,
        valid: !optionDiagnostics.length,
      });
      return { optionDiagnostics };
    },
  );
  connection.onRequest("closeProject", ({ projectHandle }) => {
    projects.delete(projectHandle);
    return null;
  });
  connection.onRequest("transform", async ({ fileName, content, projectHandle }, token) => {
    const project = projects.get(projectHandle);
    if (
      !project?.valid ||
      !path.isAbsolute(fileName) ||
      !fileName.endsWith(".module.css") ||
      typeof content !== "string" ||
      !content.isWellFormed()
    ) {
      throw new Error("Expected current .module.css text in an open Omena project.");
    }
    const { files } = project;
    const previous = files.get(fileName);
    if (previous?.content === content) {
      files.delete(fileName);
      files.set(fileName, previous);
      return previous.result;
    }
    const view = await resolveOmenaModuleDeclaration(project.state, {
      stylePath: fileName,
      styleSource: content,
    });
    if (projects.get(projectHandle) !== project || token.isCancellationRequested) {
      throw new Error("Closed or cancelled Omena document request.");
    }
    const result = projectDeclaration(view, content, fileName, encoding);
    const size =
      Buffer.byteLength(content) + Buffer.byteLength(result.text) + result.mappings.length * 64;
    if (files.has(fileName)) {
      project.bytes -= files.get(fileName).size;
      files.delete(fileName);
    }
    if (size <= MAX_BYTES) {
      files.set(fileName, { content, size, result });
      project.bytes += size;
    }
    while (files.size > MAX_FILES || project.bytes > MAX_BYTES) {
      const oldest = files.keys().next().value;
      project.bytes -= files.get(oldest).size;
      files.delete(oldest);
    }
    return result;
  });
  connection.onClose(() => projects.clear());
  connection.listen();
}

if (require.main === module) listen();
