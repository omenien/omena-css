import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { deepStrictEqual } from "node:assert";

type JsonRpcMessage = {
  readonly id?: number;
  readonly method?: string;
  readonly params?: { readonly settled?: boolean; readonly indexedDocuments?: number };
  readonly result?: unknown;
  readonly error?: unknown;
};

const repoRoot = process.cwd();
const syntheticDocumentCount = 140;
const platformDir = `${process.platform}-${process.arch}`;
const serverBinaryName = process.platform === "win32" ? "omena-lsp-server.exe" : "omena-lsp-server";
const serverPath = resolvePathOverride(
  process.env.OMENA_LSP_SERVER_PATH,
  path.join(repoRoot, "dist", "bin", platformDir, serverBinaryName),
);
const serverCwd = resolvePathOverride(process.env.OMENA_LSP_SERVER_CWD, repoRoot);

if (!existsSync(serverPath)) {
  throw new Error(
    `Missing built omena-lsp-server binary at ${serverPath}. Run pnpm omena-check run core/build/omena-lsp-server first.`,
  );
}

const workspaceRoot = mkdtempSync(path.join(tmpdir(), "cme-rust-lsp-typefacts-"));
const srcDir = path.join(workspaceRoot, "src");
mkdirSync(srcDir, { recursive: true });

const sourceText = `import bind from "classnames/bind";
import styles from "./App.module.scss";
const cx = bind.bind(styles);
export const direct = /*🎨*/ styles.staticKey;
// 기준 size와 font-size가 다르게 선언된 경우에도 tsgo positions must stay aligned.
interface Props { size: "medium" | "small"; fontSize?: 10 | 12; weight?: "bold" | "medium"; }
declare function pickTone(): "call-primary" | "call-secondary";
const themeByKey = { alpha: "computed-alpha", beta: "computed-beta" } as const;
declare const themeKey: "alpha" | "beta";
declare const nestedVariant:
  | "small-soft"
  | "small-strong"
  | "large-soft"
  | "large-strong";
declare const enabled: boolean;
declare function logicalTone(): "logical-only";
export function Badge({ size, fontSize }: Props) {
  return <span className={cx(
    size,
    \`font-size-\${fontSize}\`,
    pickTone(),
    themeByKey[themeKey],
    \`\${\`nested-\${nestedVariant}\` as const}\`,
    "arithmetic-" + size,
    \`\${enabled && logicalTone()}\`
  )} />;
}
`;
const styleText = `.medium { color: red; }
.small { color: blue; }
.font-size-10 { font-size: 10px; }
.font-size-12 { font-size: 12px; }
.call-primary { color: green; }
.call-secondary { color: teal; }
.computed-alpha { color: orange; }
.computed-beta { color: purple; }
.nested-small-soft { opacity: 0.25; }
.nested-small-strong { opacity: 0.5; }
.nested-large-soft { opacity: 0.75; }
.nested-large-strong { opacity: 1; }
.logical-only { display: block; }
.staticKey { text-align: left; }
`;
const lateSourceText = `import bind from "classnames/bind";
import styles from "./Late.module.scss";
const cx = bind.bind(styles);
interface Props { tone: "info" | "warn"; }
export function LateBadge({ tone }: Props) {
  return <span className={cx(tone)} />;
}
`;
const lateStyleText = `.info { color: blue; }
.warn { color: orange; }
`;

async function main(): Promise<void> {
  try {
    writeFixtureProject();
    await runTypeFactProtocolSmoke();
  } finally {
    rmSync(workspaceRoot, { recursive: true, force: true });
  }
}

function writeFixtureProject(): void {
  writeFileSync(
    path.join(workspaceRoot, "tsconfig.json"),
    JSON.stringify(
      {
        compilerOptions: {
          strict: true,
          jsx: "preserve",
          module: "esnext",
          moduleResolution: "bundler",
          target: "es2025",
          allowArbitraryExtensions: true,
        },
        include: ["src"],
      },
      null,
      2,
    ),
  );
  writeFileSync(
    path.join(srcDir, "global.d.ts"),
    [
      'declare module "*.module.scss" {',
      "  const classes: Record<string, string>;",
      "  export default classes;",
      "}",
      "declare namespace JSX { interface IntrinsicElements { span: any } }",
      "",
    ].join("\n"),
  );
  writeFileSync(path.join(srcDir, "App.tsx"), sourceText);
  writeFileSync(path.join(srcDir, "App.module.scss"), styleText);
  writeFileSync(path.join(srcDir, "Late.tsx"), lateSourceText);
  for (let index = 0; index < syntheticDocumentCount; index += 1) {
    writeFileSync(
      path.join(srcDir, `Synthetic${index}.tsx`),
      `export const synthetic${index} = ${index};\n`,
    );
  }
}

async function runTypeFactProtocolSmoke(): Promise<void> {
  const sourceUri = fileUri(path.join(srcDir, "App.tsx"));
  const styleUri = fileUri(path.join(srcDir, "App.module.scss"));
  const sizePosition = positionForOffset(
    sourceText,
    sourceText.indexOf("\n    size,") + "\n    ".length,
  );
  const fontSizePosition = positionForOffset(sourceText, sourceText.lastIndexOf("fontSize"));
  const exactSpanCases = [
    {
      label: "call",
      position: positionForOffset(sourceText, sourceText.lastIndexOf("pickTone()")),
      selectors: ["call-primary", "call-secondary"],
    },
    {
      label: "computed-access",
      position: positionForOffset(sourceText, sourceText.indexOf("themeByKey[themeKey]")),
      selectors: ["computed-alpha", "computed-beta"],
    },
    {
      label: "nested-template",
      position: positionForOffset(sourceText, sourceText.indexOf("`nested-${nestedVariant}`") + 1),
      selectors: [
        "nested-large-soft",
        "nested-large-strong",
        "nested-small-soft",
        "nested-small-strong",
      ],
    },
  ] as const;
  const client = new JsonRpcClient(serverPath, serverCwd);

  try {
    await client.request("initialize", {
      processId: process.pid,
      rootUri: fileUri(workspaceRoot),
      workspaceFolders: [{ uri: fileUri(workspaceRoot), name: "typefacts" }],
      capabilities: { workspace: { workspaceEdit: { documentChanges: true } } },
    });
    client.notify("initialized", {});
    client.notify("textDocument/didOpen", {
      textDocument: {
        uri: sourceUri,
        languageId: "typescriptreact",
        version: 1,
        text: sourceText,
      },
    });

    const hover = await client.request("textDocument/hover", {
      textDocument: { uri: sourceUri },
      position: sizePosition,
    });
    const fontSizeHover = await client.request("textDocument/hover", {
      textDocument: { uri: sourceUri },
      position: fontSizePosition,
    });
    const definition = await client.request("textDocument/definition", {
      textDocument: { uri: sourceUri },
      position: sizePosition,
    });
    const references = await client.request("textDocument/references", {
      textDocument: { uri: sourceUri },
      position: sizePosition,
      context: { includeDeclaration: true },
    });
    // Navigation works while the remaining files are indexed. A rename
    // must be checked on a complete snapshot, even for a negative case.
    await client.settled();
    const prepareRename = await client.request("textDocument/prepareRename", {
      textDocument: { uri: sourceUri },
      position: sizePosition,
    });
    const rename = await client.request("textDocument/rename", {
      textDocument: { uri: sourceUri },
      position: sizePosition,
      newName: "large",
    });

    const hoverText = readString(hover, ["contents", "value"]);
    const fontSizeHoverText = readString(fontSizeHover, ["contents", "value"]);
    const definitionUris = readArray(definition).map((location) => readString(location, ["uri"]));
    const referenceUris = readArray(references).map((location) => readString(location, ["uri"]));
    assert(
      prepareRename === null && rename === null,
      "a union at a variable use is not a single writable spelling",
    );
    const cssRename = await client.request("textDocument/rename", {
      textDocument: { uri: styleUri },
      position: positionForOffset(styleText, styleText.indexOf("medium") + 1),
      newName: "large",
    });
    assert(cssRename === null, "editing only the CSS would strand a projected key");
    const at = positionForOffset(
      sourceText,
      sourceText.indexOf("styles.staticKey") + "styles.".length,
    );
    const anchored = { textDocument: { uri: sourceUri, version: 1 }, position: at };
    const prepareStatic = await client.request("textDocument/prepareRename", anchored);
    const expectedRange = (start: typeof at) => ({
      start,
      end: { ...start, character: start.character + "staticKey".length },
    });
    deepStrictEqual(prepareStatic, { range: expectedRange(at), placeholder: "staticKey" });
    const edit = await client.request("textDocument/rename", { ...anchored, newName: "large" });
    const documents = readArray(readRecord(edit, [])["documentChanges"]);
    assert(
      documents.length === 2 && !("changes" in readRecord(edit, [])),
      "expected one versioned edit per file",
    );
    for (const [uri, start, version] of [
      [sourceUri, at, 1],
      [styleUri, positionForOffset(styleText, styleText.indexOf("staticKey")), null],
    ] as const) {
      const item = documents.find((d) =>
        fileUriEquivalent(readString(d, ["textDocument", "uri"]), uri),
      );
      const record = readRecord(item, []);
      assert(readRecord(record, ["textDocument"])["version"] === version, "wrong editor revision");
      deepStrictEqual(record["edits"], [{ range: expectedRange(start), newText: "large" }]);
    }
    const stale = await client.request("textDocument/rename", {
      ...anchored,
      textDocument: { uri: sourceUri, version: 0 },
      newName: "large",
    });
    assert(stale === null, "stale rename precondition must reject the entire request");
    for (const exactSpanCase of exactSpanCases) {
      const exactHover = await client.request("textDocument/hover", {
        textDocument: { uri: sourceUri },
        position: exactSpanCase.position,
      });
      const exactDefinitions = await client.request("textDocument/definition", {
        textDocument: { uri: sourceUri },
        position: exactSpanCase.position,
      });
      const exactTrace = await client.request("omena/explainHoverTrace", {
        textDocument: { uri: sourceUri },
        position: exactSpanCase.position,
      });
      assert(
        readString(exactTrace, ["typeFactTier", "outcome"]) === "resolved",
        `${exactSpanCase.label} exact-span tier was not resolved: ${JSON.stringify(exactTrace)}`,
      );
      assertSelectorSet(
        readString(exactHover, ["contents", "value"]),
        exactSpanCase.selectors,
        exactSpanCase.label,
      );
      assert(
        readArray(exactDefinitions).filter((location) =>
          fileUriEquivalent(readString(location, ["uri"]), styleUri),
        ).length === exactSpanCase.selectors.length,
        `${exactSpanCase.label} did not resolve its complete exact-span selector set: ${JSON.stringify(
          exactDefinitions,
        )}`,
      );
    }
    const refusedCases = [
      {
        expression: '"arithmetic-" + size',
        reason: "nonExactDomain",
      },
      {
        expression: "enabled && logicalTone()",
        reason: "nonExactUnionMember",
      },
    ] as const;
    for (const refusedCase of refusedCases) {
      const position = positionForOffset(sourceText, sourceText.indexOf(refusedCase.expression));
      const refusedHover = await client.request("textDocument/hover", {
        textDocument: { uri: sourceUri },
        position,
      });
      const refusedTrace = await client.request("omena/explainHoverTrace", {
        textDocument: { uri: sourceUri },
        position,
      });
      const refusedText =
        refusedHover === null ? "" : readString(refusedHover, ["contents", "value"]);
      assert(
        !refusedText.includes("`.logical-only`") &&
          !refusedText.includes("`.arithmetic-medium`") &&
          !refusedText.includes("`.arithmetic-small`"),
        `non-exact ${refusedCase.expression} unexpectedly projected selector facts: ${refusedText}`,
      );
      assert(
        readString(refusedTrace, ["typeFactTier", "outcome"]) === "refused" &&
          readString(refusedTrace, ["typeFactTier", "reason"]) === refusedCase.reason,
        `${refusedCase.expression} did not preserve its exact-span refusal: ${JSON.stringify(
          refusedTrace,
        )}`,
      );
    }

    assert(
      hoverText.includes("`.medium`") && hoverText.includes("`.small`"),
      `hover did not include projected selector facts: ${hoverText}`,
    );
    assert(
      fontSizeHoverText.includes("`.font-size-10`") &&
        fontSizeHoverText.includes("`.font-size-12`"),
      `fontSize hover did not include optional union selector facts: ${fontSizeHoverText}`,
    );
    assert(
      definitionUris.filter((uri) => fileUriEquivalent(uri, styleUri)).length === 2,
      `definition did not resolve both projected style selectors: ${JSON.stringify(definition)}`,
    );
    assert(
      referenceUris.some((uri) => fileUriEquivalent(uri, styleUri)) &&
        referenceUris.some((uri) => fileUriEquivalent(uri, sourceUri)),
      `references did not include style and source locations: ${JSON.stringify(references)}`,
    );
    process.stdout.write(
      [
        "validated rust omena-lsp-server type-fact protocol:",
        `definitions=${definitionUris.length}`,
        `references=${referenceUris.length}`,
        "projectedRename=refused",
        "versionedRename=staticKey+source+style",
        "diskFallback=unopened-style",
        "unicodePosition=utf16",
        "union=nullish-soft-skip",
        "exactSpanShapes=call,computed-access,nested-template",
        "strictRefusals=arithmetic,logical",
        "projection=omena-query",
      ].join(" "),
    );
    process.stdout.write("\n");
    await runStyleOpenRetriggerSmoke(client);
  } finally {
    await client.shutdown();
  }
}

async function runStyleOpenRetriggerSmoke(client: JsonRpcClient): Promise<void> {
  const lateSourceUri = fileUri(path.join(srcDir, "Late.tsx"));
  const lateStylePath = path.join(srcDir, "Late.module.scss");
  const lateStyleUri = fileUri(lateStylePath);
  const tonePosition = positionForOffset(
    lateSourceText,
    lateSourceText.indexOf("cx(tone") + "cx(".length,
  );

  client.notify("textDocument/didOpen", {
    textDocument: {
      uri: lateSourceUri,
      languageId: "typescriptreact",
      version: 1,
      text: lateSourceText,
    },
  });
  writeFileSync(lateStylePath, lateStyleText);
  client.notify("textDocument/didOpen", {
    textDocument: {
      uri: lateStyleUri,
      languageId: "scss",
      version: 1,
      text: lateStyleText,
    },
  });

  const hover = await client.request("textDocument/hover", {
    textDocument: { uri: lateSourceUri },
    position: tonePosition,
  });
  const hoverText = readString(hover, ["contents", "value"]);
  assert(
    hoverText.includes("`.info`") && hoverText.includes("`.warn`"),
    `late style didOpen did not retrigger source projection: ${hoverText}`,
  );
}

class JsonRpcClient {
  readonly #child;
  readonly #pending = new Map<number, (message: JsonRpcMessage) => void>();
  #buffer = Buffer.alloc(0);
  #stderr = "";
  #nextId = 1;
  #settled = false;
  #onSettled?: () => void;

  async settled(): Promise<void> {
    if (this.#settled) return;
    await new Promise<void>((resolve, reject) => {
      const timer = setTimeout(
        () => reject(new Error("workspace did not settle before rename")),
        20000,
      );
      this.#onSettled = () => {
        clearTimeout(timer);
        resolve();
      };
    });
  }

  constructor(command: string, cwd: string) {
    this.#child = spawn(command, [], {
      cwd,
      env: { ...process.env },
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.#child.stdout.on("data", (chunk: Buffer) => {
      this.#buffer = Buffer.concat([this.#buffer, chunk]);
      this.#pump();
    });
    this.#child.stderr.on("data", (chunk: Buffer) => {
      this.#stderr += chunk.toString("utf8");
    });
  }

  request(method: string, params: unknown): Promise<unknown> {
    const id = this.#nextId++;
    this.#send({ jsonrpc: "2.0", id, method, params });
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(
          new Error(
            `Timed out waiting for ${method}${
              this.#stderr.trim() ? `\nstderr:\n${this.#stderr.trim()}` : ""
            }`,
          ),
        );
      }, 8_000);
      this.#pending.set(id, (message) => {
        clearTimeout(timer);
        if (message.error) {
          reject(new Error(`${method} returned error: ${JSON.stringify(message.error)}`));
          return;
        }
        resolve(message.result);
      });
    });
  }

  notify(method: string, params: unknown): void {
    this.#send({ jsonrpc: "2.0", method, params });
  }

  async shutdown(): Promise<void> {
    await this.request("shutdown", null).catch(() => undefined);
    this.notify("exit", {});
    this.#child.kill();
  }

  #send(message: unknown): void {
    const body = Buffer.from(JSON.stringify(message));
    this.#child.stdin.write(`Content-Length: ${body.length}\r\n\r\n`);
    this.#child.stdin.write(body);
  }

  #pump(): void {
    while (true) {
      const headerEnd = this.#buffer.indexOf("\r\n\r\n");
      if (headerEnd < 0) return;
      const header = this.#buffer.subarray(0, headerEnd).toString("utf8");
      const match = /Content-Length: (\d+)/iu.exec(header);
      if (!match) {
        throw new Error(`Invalid JSON-RPC header: ${header}`);
      }
      const contentLength = Number(match[1]);
      const bodyStart = headerEnd + 4;
      const bodyEnd = bodyStart + contentLength;
      if (this.#buffer.length < bodyEnd) return;
      const body = this.#buffer.subarray(bodyStart, bodyEnd).toString("utf8");
      this.#buffer = this.#buffer.subarray(bodyEnd);
      const message = JSON.parse(body) as JsonRpcMessage;
      if (message.method === "omena/status") {
        this.#settled =
          message.params?.settled === true &&
          (message.params?.indexedDocuments ?? 0) >= syntheticDocumentCount;
        if (this.#settled) this.#onSettled?.();
      }
      if (message.id !== undefined) {
        this.#pending.get(message.id)?.(message);
        this.#pending.delete(message.id);
      }
    }
  }
}

function fileUri(filePath: string): string {
  return pathToFileURL(filePath).href;
}
function fileUriEquivalent(left: string, right: string): boolean {
  return realpathSync(fileURLToPath(left)) === realpathSync(fileURLToPath(right));
}

function positionForOffset(source: string, offset: number): { line: number; character: number } {
  const prefix = source.slice(0, offset);
  const lines = prefix.split("\n");
  return { line: lines.length - 1, character: lines[lines.length - 1]?.length ?? 0 };
}

function readArray(value: unknown): readonly unknown[] {
  if (!Array.isArray(value)) {
    throw new Error(`Expected array result, got ${JSON.stringify(value)}`);
  }
  return value;
}

function readString(value: unknown, pathParts: readonly string[]): string {
  let current = value;
  for (const pathPart of pathParts) {
    current =
      current && typeof current === "object"
        ? (current as Record<string, unknown>)[pathPart]
        : undefined;
  }
  if (typeof current !== "string") {
    throw new Error(`Expected string at ${pathParts.join(".")}, got ${JSON.stringify(value)}`);
  }
  return current;
}

function assertSelectorSet(markdown: string, expected: readonly string[], label: string): void {
  const expectedSet = new Set(expected);
  const observed = [...markdown.matchAll(/`\.([^`]+)`/gu)]
    .map((match) => match[1])
    .filter((selector): selector is string => selector !== undefined && expectedSet.has(selector))
    .toSorted();
  const expectedSorted = [...expected].toSorted();
  assert(
    JSON.stringify(observed) === JSON.stringify(expectedSorted),
    `${label} hover selector set mismatch: expected=${JSON.stringify(
      expectedSorted,
    )} observed=${JSON.stringify(observed)} hover=${markdown}`,
  );
}

function readRecord(value: unknown, pathParts: readonly string[]): Record<string, unknown> {
  let current = value;
  for (const pathPart of pathParts) {
    current =
      current && typeof current === "object"
        ? (current as Record<string, unknown>)[pathPart]
        : undefined;
  }
  if (!current || typeof current !== "object" || Array.isArray(current)) {
    throw new Error(`Expected object at ${pathParts.join(".")}, got ${JSON.stringify(value)}`);
  }
  return current as Record<string, unknown>;
}

function assert(condition: unknown, message: string): asserts condition {
  if (!condition) {
    throw new Error(message);
  }
}

function resolvePathOverride(value: string | undefined, fallback: string): string {
  const trimmed = value?.trim();
  if (!trimmed) return fallback;
  return path.isAbsolute(trimmed) ? trimmed : path.resolve(repoRoot, trimmed);
}

void main();
