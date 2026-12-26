import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import {
  CodeActionRequest,
  CodeLensRequest,
  CodeLensRefreshRequest,
  CompletionRequest,
  createProtocolConnection,
  DefinitionRequest,
  DidChangeConfigurationNotification,
  DidChangeTextDocumentNotification,
  DidChangeWatchedFilesNotification,
  DidChangeWorkspaceFoldersNotification,
  DidCloseTextDocumentNotification,
  DidOpenTextDocumentNotification,
  ExitNotification,
  HoverRequest,
  InitializedNotification,
  InitializeRequest,
  PrepareRenameRequest,
  PublishDiagnosticsNotification,
  ReferencesRequest,
  RenameRequest,
  ShutdownRequest,
  type CodeAction,
  type CodeActionParams,
  type CodeLens,
  type CodeLensParams,
  type Command,
  type CompletionItem,
  type CompletionList,
  type CompletionParams,
  type DefinitionParams,
  type Diagnostic,
  type DidChangeTextDocumentParams,
  type DidChangeWatchedFilesParams,
  type DidChangeWorkspaceFoldersParams,
  type DidCloseTextDocumentParams,
  type DidOpenTextDocumentParams,
  type Hover,
  type HoverParams,
  type InitializeParams,
  type InitializeResult,
  type Location,
  type LocationLink,
  type PrepareRenameParams,
  type ProtocolConnection,
  type PublishDiagnosticsParams,
  type Range as LspRange,
  type ReferenceParams,
  type RenameParams,
  type WorkspaceEdit,
} from "vscode-languageserver-protocol/node";
import { StreamMessageReader, StreamMessageWriter } from "vscode-jsonrpc/node";

const LEGACY_FAKE_ROOT_URI = "file:///fake";
const LEGACY_WORKSPACE_URI = "file:///fake/workspace";
const LEGACY_FAKE_ROOT_PATH = "/fake";
const STYLE_EXTENSIONS = ["", ".scss", ".sass", ".css", ".less"] as const;

export interface ProtocolFileTask {
  readonly uri: string;
  readonly filePath: string;
  readonly text?: string;
}

function mapWorkspaceUriString(value: string, from: string, to: string): string {
  return value === from || value.startsWith(`${from}/`)
    ? `${to}${value.slice(from.length)}`
    : value;
}

function remapWorkspaceUris<T>(value: T, from: string, to: string): T {
  if (typeof value === "string") {
    return mapWorkspaceUriString(value, from, to) as T;
  }
  if (Array.isArray(value)) {
    return value.map((entry) => remapWorkspaceUris(entry, from, to)) as T;
  }
  if (value && typeof value === "object") {
    const remapped = Object.entries(value).map(([key, entry]) => [
      mapWorkspaceUriString(key, from, to),
      remapWorkspaceUris(entry, from, to),
    ]);
    return Object.fromEntries(remapped) as T;
  }
  return value;
}

function resolveProtocolServerBinary(): string {
  const repoRoot = process.cwd();
  const executable = process.platform === "win32" ? "omena-lsp-server.exe" : "omena-lsp-server";
  const inprocExecutable =
    process.platform === "win32" ? "omena-lsp-inproc.exe" : "omena-lsp-inproc";
  const packaged = path.join(
    repoRoot,
    "dist/bin",
    `${process.platform}-${process.arch}`,
    executable,
  );
  // A CI artifact consumer must never silently run a local Cargo build.
  const required =
    process.env.OMENA_PROTOCOL_REQUIRE_PACKAGED === "1"
      ? packaged
      : process.env.OMENA_LSP_SERVER_PATH?.trim();
  const candidates = required
    ? [required]
    : [
        packaged,
        path.join(repoRoot, "rust/inproc-host/target/release", inprocExecutable),
        path.join(repoRoot, "rust/inproc-host/target/debug", inprocExecutable),
        path.join(repoRoot, "rust/target/release", executable),
        path.join(repoRoot, "rust/target/debug", executable),
      ].filter((candidate): candidate is string => Boolean(candidate));

  for (const candidate of candidates) {
    const resolved = path.resolve(repoRoot, candidate);
    if (existsSync(resolved)) {
      return resolved;
    }
  }
  throw new Error(
    `Missing Rust omena-lsp-server binary for protocol tests. Checked:\n${candidates.join("\n")}\nRun \`pnpm run build:omena-lsp-server\` first.`,
  );
}

/**
 * An exhausted AsyncIterable — retained for legacy test signature compatibility.
 */
export function emptySupplier(): AsyncIterable<ProtocolFileTask> {
  return {
    [Symbol.asyncIterator](): AsyncIterator<ProtocolFileTask> {
      return {
        next: () => Promise.resolve({ done: true, value: undefined as never }),
      };
    },
  };
}

export interface InProcessServerOptions {
  readonly workspacePath?: string;
  readonly rejectDynamicWatcherRegistration?: boolean;
  readonly readStyleFile?: (filePath: string) => string | null;
  readonly readStyleFileAsync?: (filePath: string) => Promise<string | null>;
  readonly fileExists?: (filePath: string) => boolean;
  readonly fileSupplier?: () => AsyncIterable<ProtocolFileTask>;
  readonly sourceFileSupplier?: () => AsyncIterable<ProtocolFileTask>;
  readonly typeResolver?: unknown;
  readonly debounceMs?: number;
  readonly env?: Record<string, string>;
}

export interface LspTestClient {
  initialize(overrides?: Partial<InitializeParams>): Promise<InitializeResult>;
  initialized(): void;
  didOpen(params: DidOpenTextDocumentParams): void;
  didClose(params: DidCloseTextDocumentParams): void;
  didChange(params: DidChangeTextDocumentParams): void;
  definition(params: DefinitionParams): Promise<LocationLink[] | Location[] | null>;
  hover(params: HoverParams): Promise<Hover | null>;
  completion(params: CompletionParams): Promise<CompletionItem[] | CompletionList | null>;
  codeAction(params: CodeActionParams): Promise<(Command | CodeAction)[] | null>;
  codeLens(params: CodeLensParams): Promise<CodeLens[] | null>;
  waitForDiagnostics(uri: string, timeoutMs?: number): Promise<Diagnostic[]>;
  waitForCodeLensRefresh(timeoutMs?: number): Promise<void>;
  waitForDynamicWatcherRegistration(timeoutMs?: number): Promise<void>;
  prepareRename(
    params: PrepareRenameParams,
  ): Promise<{ range: LspRange; placeholder: string } | null>;
  references(params: ReferenceParams): Promise<Location[] | null>;
  rename(params: RenameParams): Promise<WorkspaceEdit | null>;
  didChangeWatchedFiles(params: DidChangeWatchedFilesParams): void;
  didChangeWorkspaceFolders(params: DidChangeWorkspaceFoldersParams): void;
  setConfiguration(section: string, value: unknown): void;
  setScopedConfiguration(section: string, scopeUri: string, value: unknown): void;
  didChangeConfiguration(): void;
  shutdown(): Promise<void>;
  exit(): void;
  dispose(): void;
}

function extractRelativeStyleSpecifiers(sourceText: string): string[] {
  const specifiers = new Set<string>();
  const patterns = [
    /\bfrom\s+["']([^"']+)["']/gu,
    /@(?:use|forward|import)\s+["']([^"']+)["']/gu,
    /\brequire\s*\(\s*["']([^"']+)["']\s*\)/gu,
  ];
  for (const pattern of patterns) {
    for (const match of sourceText.matchAll(pattern)) {
      const specifier = match[1]?.trim();
      if (specifier && (specifier.startsWith("./") || specifier.startsWith("../"))) {
        specifiers.add(specifier);
      }
    }
  }
  return [...specifiers];
}

function candidatePathsForSpecifier(fromFilePath: string, specifier: string): string[] {
  const baseDir = path.dirname(fromFilePath);
  const rawTarget = path.resolve(baseDir, specifier);
  const parsed = path.parse(rawTarget);
  const candidates = new Set<string>();
  for (const ext of STYLE_EXTENSIONS) {
    const withExt = ext ? `${rawTarget}${ext}` : rawTarget;
    candidates.add(withExt);
    if (!parsed.base.startsWith("_")) {
      candidates.add(path.join(parsed.dir, `_${parsed.base}${ext}`));
    }
  }
  candidates.add(path.join(rawTarget, "index.scss"));
  candidates.add(path.join(rawTarget, "_index.scss"));
  candidates.add(path.join(rawTarget, "index.css"));
  return [...candidates];
}

/**
 * Spawn the real Rust `omena-lsp-server` (`omena-lsp-inproc`) binary over stdio
 * and expose typed LSP request/notification helpers for protocol tests.
 */
export function createInProcessServer(options: InProcessServerOptions = {}): LspTestClient {
  const {
    workspacePath: customWorkspacePath,
    rejectDynamicWatcherRegistration = false,
    readStyleFile,
    fileExists,
    env: extraEnv,
  } = options;
  const ownsTempWorkspace = !customWorkspacePath;
  const workspacePath = customWorkspacePath
    ? existsSync(customWorkspacePath)
      ? realpathSync.native(customWorkspacePath)
      : customWorkspacePath
    : realpathSync.native(mkdtempSync(path.join(os.tmpdir(), "omena-protocol-")));
  const workspaceUri = pathToFileURL(workspacePath).toString();
  const fromUriRoot = ownsTempWorkspace ? LEGACY_FAKE_ROOT_URI : LEGACY_WORKSPACE_URI;
  const toUriRoot = workspaceUri;
  let remapResponsesToLegacy = ownsTempWorkspace;
  const remapIncoming = <T>(value: T): T => {
    const remapped = remapWorkspaceUris(value, fromUriRoot, toUriRoot);
    if (!remapResponsesToLegacy && JSON.stringify(remapped) !== JSON.stringify(value)) {
      remapResponsesToLegacy = true;
    }
    return remapped;
  };
  const remapOutgoing = <T>(value: T): T =>
    remapResponsesToLegacy ? remapWorkspaceUris(value, toUriRoot, fromUriRoot) : value;
  const defaultRootPath = ownsTempWorkspace ? path.join(workspacePath, "workspace") : workspacePath;
  const defaultRootUri = pathToFileURL(defaultRootPath).toString();
  const createdByDidOpen = new Set<string>();

  if (ownsTempWorkspace) {
    mkdirSync(defaultRootPath, { recursive: true });
    const tsconfigContent = JSON.stringify(
      {
        compilerOptions: {
          target: "ES2022",
          module: "ESNext",
          moduleResolution: "Bundler",
          jsx: "react-jsx",
          strict: true,
          noEmit: true,
        },
        include: ["**/*.ts", "**/*.tsx", "**/*.js", "**/*.jsx"],
      },
      null,
      2,
    );
    for (const dir of [workspacePath, defaultRootPath]) {
      const tsconfigPath = path.join(dir, "tsconfig.json");
      if (!existsSync(tsconfigPath)) {
        writeFileSync(tsconfigPath, tsconfigContent, "utf8");
      }
    }
  }

  const readVirtualStyle = (realPath: string): string | null => {
    if (!readStyleFile) return null;
    if (fileExists && !fileExists(realPath)) return null;
    const direct = readStyleFile(realPath);
    if (direct !== null) return direct;
    if (realPath.startsWith(`${workspacePath}${path.sep}`)) {
      const relative = realPath.slice(workspacePath.length).replaceAll("\\", "/");
      const legacyPath = ownsTempWorkspace
        ? `${LEGACY_FAKE_ROOT_PATH}${relative}`
        : `${LEGACY_FAKE_ROOT_PATH}/workspace${relative}`;
      if (fileExists && !fileExists(legacyPath)) return null;
      return readStyleFile(legacyPath);
    }
    return null;
  };

  const materializeReferencedStyles = (
    realDocPath: string,
    text: string,
    visited = new Set<string>(),
  ): void => {
    if (!readStyleFile) return;
    if (visited.has(realDocPath)) return;
    visited.add(realDocPath);
    for (const specifier of extractRelativeStyleSpecifiers(text)) {
      for (const candidatePath of candidatePathsForSpecifier(realDocPath, specifier)) {
        if (!candidatePath.startsWith(workspacePath)) continue;
        const content = readVirtualStyle(candidatePath);
        if (content === null) continue;
        mkdirSync(path.dirname(candidatePath), { recursive: true });
        writeFileSync(candidatePath, content, "utf8");
        materializeReferencedStyles(candidatePath, content, visited);
        break;
      }
    }
  };

  const binaryPath = resolveProtocolServerBinary();
  const child: ChildProcessWithoutNullStreams = spawn(binaryPath, [], {
    cwd: process.cwd(),
    stdio: ["pipe", "pipe", "pipe"],
    env: {
      ...process.env,
      OMENA_TYPE_FACT_BACKEND: process.env.OMENA_TYPE_FACT_BACKEND ?? "tsrs",
      ...extraEnv,
    },
  });
  child.stdin.on("error", () => {});
  child.stdout.on("error", () => {});
  child.stderr.on("error", () => {});

  const messageReader = new StreamMessageReader(child.stdout);
  const messageWriter = new StreamMessageWriter(child.stdin);
  messageReader.onError(() => {});
  messageWriter.onError(() => {});
  const client: ProtocolConnection = createProtocolConnection(messageReader, messageWriter);
  const pendingDiagnostics = new Map<string, PublishDiagnosticsParams[]>();
  const diagnosticsWaiters = new Map<
    string,
    Array<{ resolve: (d: Diagnostic[]) => void; reject: (e: unknown) => void }>
  >();
  let pendingCodeLensRefreshes = 0;
  const codeLensRefreshWaiters: Array<{ resolve: () => void; reject: (e: unknown) => void }> = [];
  let dynamicWatcherRegistrationCount = 0;
  const dynamicWatcherRegistrationWaiters: Array<() => void> = [];
  const configBySection: Record<string, unknown> = {};
  const scopedConfigBySection = new Map<string, unknown>();

  client.onRequest(
    "workspace/configuration",
    (params: { items: Array<{ section?: string; scopeUri?: string }> }) => {
      return params.items.map((item) => {
        if (item.section && item.scopeUri) {
          const directKey = `${item.section}\u0000${item.scopeUri}`;
          if (scopedConfigBySection.has(directKey)) {
            return scopedConfigBySection.get(directKey);
          }
          const legacyScopeUri = mapWorkspaceUriString(item.scopeUri, toUriRoot, fromUriRoot);
          const legacyKey = `${item.section}\u0000${legacyScopeUri}`;
          if (scopedConfigBySection.has(legacyKey)) {
            return scopedConfigBySection.get(legacyKey);
          }
        }
        return item.section && item.section in configBySection ? configBySection[item.section] : {};
      });
    },
  );

  let latestWorkspaceStatus:
    | { pendingFiles: number; settled: boolean; externalTokenSources: number }
    | undefined;
  const workspaceStatusSettledWaiters: Array<() => void> = [];
  const isWorkspaceBusy = (): boolean =>
    latestWorkspaceStatus !== undefined &&
    (!latestWorkspaceStatus.settled || latestWorkspaceStatus.pendingFiles > 0);

  client.onNotification(
    "omena/status",
    (params: { pendingFiles?: number; settled?: boolean; externalTokenSources?: number }) => {
      latestWorkspaceStatus = {
        pendingFiles: params.pendingFiles ?? 0,
        settled: params.settled ?? true,
        externalTokenSources: params.externalTokenSources ?? 0,
      };
      if (!isWorkspaceBusy()) {
        while (workspaceStatusSettledWaiters.length > 0) {
          workspaceStatusSettledWaiters.shift()!();
        }
      }
    },
  );

  client.onNotification(PublishDiagnosticsNotification.type, (params) => {
    const mapped = remapOutgoing(params);
    const waiters = diagnosticsWaiters.get(mapped.uri);
    if (waiters && waiters.length > 0) {
      const waiter = waiters.shift()!;
      waiter.resolve([...mapped.diagnostics]);
      return;
    }
    const queue = pendingDiagnostics.get(mapped.uri) ?? [];
    queue.push(mapped);
    pendingDiagnostics.set(mapped.uri, queue);
  });

  client.onRequest(CodeLensRefreshRequest.type, async () => {
    if (codeLensRefreshWaiters.length > 0) {
      const waiter = codeLensRefreshWaiters.shift()!;
      waiter.resolve();
    } else {
      pendingCodeLensRefreshes += 1;
    }
    return undefined;
  });

  client.onRequest(
    "client/registerCapability",
    (params: { registrations?: Array<{ method: string }> }) => {
      if (
        !params.registrations?.some(
          (registration) => registration.method === "workspace/didChangeWatchedFiles",
        )
      ) {
        return undefined;
      }
      dynamicWatcherRegistrationCount += 1;
      const resolve = dynamicWatcherRegistrationWaiters.shift();
      if (resolve) setTimeout(resolve, 0);
      if (rejectDynamicWatcherRegistration) {
        throw new Error("client rejected dynamic watcher registration");
      }
      return undefined;
    },
  );
  client.listen();

  let disposed = false;

  return {
    async initialize(overrides) {
      const base: InitializeParams = {
        processId: process.pid,
        rootUri: defaultRootUri,
        capabilities: {
          workspace: {
            codeLens: { refreshSupport: true },
            workspaceFolders: true,
          },
        },
        workspaceFolders: [{ uri: defaultRootUri, name: "fake" }],
      };
      return client.sendRequest(InitializeRequest.type, {
        ...base,
        ...remapIncoming(overrides ?? {}),
      });
    },
    initialized() {
      void client.sendNotification(InitializedNotification.type, {}).catch(() => {});
    },
    didOpen(params) {
      const remapped = remapIncoming(params);
      if (remapped.textDocument.uri.startsWith("file://")) {
        const fsPath = fileURLToPath(remapped.textDocument.uri);
        if (ownsTempWorkspace && fsPath.startsWith(workspacePath) && !existsSync(fsPath)) {
          mkdirSync(path.dirname(fsPath), { recursive: true });
          writeFileSync(fsPath, remapped.textDocument.text, "utf8");
          createdByDidOpen.add(fsPath);
        }
        materializeReferencedStyles(fsPath, remapped.textDocument.text);
      }
      void client.sendNotification(DidOpenTextDocumentNotification.type, remapped).catch(() => {});
    },
    didClose(params) {
      const remapped = remapIncoming(params);
      if (remapped.textDocument.uri.startsWith("file://")) {
        const fsPath = fileURLToPath(remapped.textDocument.uri);
        if (createdByDidOpen.delete(fsPath)) {
          rmSync(fsPath, { force: true });
        }
      }
      void client.sendNotification(DidCloseTextDocumentNotification.type, remapped).catch(() => {});
    },
    didChange(params) {
      const remapped = remapIncoming(params);
      if (remapped.textDocument.uri.startsWith("file://")) {
        const fsPath = fileURLToPath(remapped.textDocument.uri);
        for (const change of remapped.contentChanges) {
          if (typeof change.text === "string") {
            materializeReferencedStyles(fsPath, change.text);
          }
        }
      }
      void client
        .sendNotification(DidChangeTextDocumentNotification.type, remapped)
        .catch(() => {});
    },
    async definition(params) {
      const result = await client.sendRequest(DefinitionRequest.type, remapIncoming(params));
      return remapOutgoing(result);
    },
    async hover(params) {
      const result = await client.sendRequest(HoverRequest.type, remapIncoming(params));
      return remapOutgoing(result);
    },
    async completion(params) {
      const result = await client.sendRequest(CompletionRequest.type, remapIncoming(params));
      return remapOutgoing(result);
    },
    async codeAction(params) {
      const result = await client.sendRequest(CodeActionRequest.type, remapIncoming(params));
      return remapOutgoing(result);
    },
    async codeLens(params) {
      const result = await client.sendRequest(CodeLensRequest.type, remapIncoming(params));
      return remapOutgoing(result);
    },
    async waitForCodeLensRefresh(timeoutMs = 5000) {
      if (pendingCodeLensRefreshes > 0) {
        pendingCodeLensRefreshes -= 1;
        return;
      }
      return new Promise<void>((resolve, reject) => {
        const timer = setTimeout(() => {
          const index = codeLensRefreshWaiters.findIndex((waiter) => waiter.resolve === resolve);
          if (index >= 0) codeLensRefreshWaiters.splice(index, 1);
          reject(new Error(`waitForCodeLensRefresh timed out after ${timeoutMs}ms`));
        }, timeoutMs);
        codeLensRefreshWaiters.push({
          resolve: () => {
            clearTimeout(timer);
            resolve();
          },
          reject: (e) => {
            clearTimeout(timer);
            reject(e);
          },
        });
      });
    },
    async waitForDynamicWatcherRegistration(timeoutMs = 5000) {
      if (dynamicWatcherRegistrationCount > 0) {
        await new Promise<void>((resolve) => setTimeout(resolve, 0));
        return;
      }
      return new Promise<void>((resolve, reject) => {
        const wrappedResolve = () => {
          clearTimeout(timer);
          resolve();
        };
        const timer = setTimeout(() => {
          const index = dynamicWatcherRegistrationWaiters.indexOf(wrappedResolve);
          if (index >= 0) dynamicWatcherRegistrationWaiters.splice(index, 1);
          reject(new Error(`dynamic watcher registration timed out after ${timeoutMs}ms`));
        }, timeoutMs);
        dynamicWatcherRegistrationWaiters.push(wrappedResolve);
      });
    },
    async prepareRename(params) {
      const result = await client.sendRequest(PrepareRenameRequest.type, remapIncoming(params));
      return remapOutgoing(result);
    },
    async references(params) {
      const result = await client.sendRequest(ReferencesRequest.type, remapIncoming(params));
      return remapOutgoing(result);
    },
    async rename(params) {
      const result = await client.sendRequest(RenameRequest.type, remapIncoming(params));
      return remapOutgoing(result);
    },
    didChangeWatchedFiles(params) {
      const remapped = remapIncoming(params);
      for (const change of remapped.changes) {
        if (!change.uri.startsWith("file://")) continue;
        const fsPath = fileURLToPath(change.uri);
        if (!fsPath.startsWith(workspacePath)) continue;
        if (change.type === 3) {
          rmSync(fsPath, { force: true });
        } else if (readStyleFile) {
          const content = readVirtualStyle(fsPath);
          if (content !== null) {
            mkdirSync(path.dirname(fsPath), { recursive: true });
            writeFileSync(fsPath, content, "utf8");
          }
        }
      }
      void client
        .sendNotification(DidChangeWatchedFilesNotification.type, remapped)
        .catch(() => {});
    },
    didChangeWorkspaceFolders(params) {
      void client
        .sendNotification(DidChangeWorkspaceFoldersNotification.type, remapIncoming(params))
        .catch(() => {});
    },
    setConfiguration(section, value) {
      configBySection[section] = value;
    },
    setScopedConfiguration(section, scopeUri, value) {
      scopedConfigBySection.set(`${section}\u0000${scopeUri}`, value);
      const remappedScopeUri = mapWorkspaceUriString(scopeUri, fromUriRoot, toUriRoot);
      scopedConfigBySection.set(`${section}\u0000${remappedScopeUri}`, value);
    },
    didChangeConfiguration() {
      void client
        .sendNotification(DidChangeConfigurationNotification.type, {
          settings: configBySection,
        })
        .catch(() => {});
    },
    async waitForDiagnostics(uri, timeoutMs = 5000) {
      const drainBuffered = (): Diagnostic[] | undefined => {
        const queue = pendingDiagnostics.get(uri);
        if (!queue || queue.length === 0) return undefined;
        let latest: Diagnostic[] | undefined;
        while (queue.length > 0) {
          latest = [...queue.shift()!.diagnostics];
        }
        return latest;
      };

      const waitForNextPublishOrSettle = (
        waitMs: number,
        watchSettle: boolean,
      ): Promise<
        { kind: "publish"; diagnostics: Diagnostic[] } | { kind: "settled" } | { kind: "timeout" }
      > => {
        const buffered = drainBuffered();
        if (buffered !== undefined) {
          return Promise.resolve({ kind: "publish", diagnostics: buffered });
        }
        return new Promise((resolve) => {
          const list = diagnosticsWaiters.get(uri) ?? [];
          let settled = false;
          let diagWaiter!: { resolve: (d: Diagnostic[]) => void; reject: (e: unknown) => void };
          const statusWaiter = () => {
            if (settled) return;
            settled = true;
            cleanup();
            resolve({ kind: "settled" });
          };
          const timer = setTimeout(() => {
            if (settled) return;
            settled = true;
            cleanup();
            resolve({ kind: "timeout" });
          }, waitMs);
          const cleanup = () => {
            clearTimeout(timer);
            const current = diagnosticsWaiters.get(uri);
            if (current) {
              diagnosticsWaiters.set(
                uri,
                current.filter((w) => w !== diagWaiter),
              );
            }
            if (watchSettle) {
              const idx = workspaceStatusSettledWaiters.indexOf(statusWaiter);
              if (idx >= 0) {
                workspaceStatusSettledWaiters.splice(idx, 1);
              }
            }
          };
          diagWaiter = {
            resolve: (d) => {
              if (settled) return;
              settled = true;
              cleanup();
              const extra = drainBuffered();
              resolve({ kind: "publish", diagnostics: extra ?? d });
            },
            reject: () => {
              if (settled) return;
              settled = true;
              cleanup();
              resolve({ kind: "timeout" });
            },
          };
          list.push(diagWaiter);
          diagnosticsWaiters.set(uri, list);
          if (watchSettle) {
            workspaceStatusSettledWaiters.push(statusWaiter);
          }
        });
      };

      const deadline = Date.now() + timeoutMs;
      const first = await waitForNextPublishOrSettle(timeoutMs, false);
      if (first.kind !== "publish") {
        throw new Error(`waitForDiagnostics(${uri}) timed out after ${timeoutMs}ms`);
      }
      let latest = first.diagnostics;

      // The unified 7-thread runtime publishes a fast baseline tier first,
      // followed by the deferred optimizing tier (~200ms) and optional
      // Tide/external-SIF/peer republishes. While `omena/status` reports active
      // background indexing or external-SIF refresh, keep waiting up to the
      // deadline; once settled, wait a brief quiet window for any final flush.
      const quietWindowMs = 450;
      while (true) {
        const remaining = deadline - Date.now();
        if (remaining <= 0) {
          return latest;
        }
        const busy = isWorkspaceBusy();
        const waitSlice = busy ? remaining : Math.min(quietWindowMs, remaining);
        const event = await waitForNextPublishOrSettle(waitSlice, busy);
        if (event.kind === "publish") {
          latest = event.diagnostics;
          continue;
        }
        if (event.kind === "settled") {
          continue;
        }
        if (!isWorkspaceBusy()) {
          return latest;
        }
      }
    },
    async shutdown() {
      await client.sendRequest(ShutdownRequest.type, undefined);
    },
    exit() {
      void client.sendNotification(ExitNotification.type).catch(() => {});
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      try {
        client.dispose();
      } catch {
        // Ignore stream teardown errors during test cleanup.
      }
      if (!child.killed && child.exitCode === null) {
        child.kill();
      }
      if (ownsTempWorkspace) {
        try {
          rmSync(workspacePath, { recursive: true, force: true, maxRetries: 5, retryDelay: 50 });
        } catch (error) {
          const code = (error as NodeJS.ErrnoException | undefined)?.code;
          if (process.platform !== "win32" || (code !== "EPERM" && code !== "EBUSY")) {
            throw error;
          }
        }
      }
    },
  };
}
