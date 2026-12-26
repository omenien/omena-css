import { readFileSync } from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";
import { pathToFileURL } from "node:url";
import { resolveOmenaLspServerInvocation } from "./omena-lsp-server-invocation";
import {
  createProtocolConnection,
  DefinitionRequest,
  DidOpenTextDocumentNotification,
  HoverRequest,
  InitializedNotification,
  InitializeRequest,
  ShutdownRequest,
  type DefinitionParams,
  type HoverParams,
  type InitializeParams,
  type InitializeResult,
  type ProtocolConnection,
} from "vscode-languageserver-protocol/node";
import { StreamMessageReader, StreamMessageWriter } from "vscode-jsonrpc/node";

const REPO_ROOT = process.cwd();
const WORKSPACE_ROOT = path.join(REPO_ROOT, "test/_fixtures/lsp-stdio-smoke");
const SOURCE_PATH = path.join(WORKSPACE_ROOT, "src/App.tsx");
const SOURCE_TEXT = readFileSync(SOURCE_PATH, "utf8");
const SOURCE_URI = pathToFileURL(SOURCE_PATH).toString();

function resolveSmokeServerCommand(): {
  readonly command: string;
  readonly args: readonly string[];
} {
  // An explicit command always names the requested candidate. An ignored
  // file in dist is not evidence of a current build.
  if (
    !process.env.OMENA_LSP_SERVER_PATH?.trim() &&
    process.env.OMENA_PROTOCOL_REQUIRE_PACKAGED === "1"
  ) {
    const executable = process.platform === "win32" ? "omena-lsp-server.exe" : "omena-lsp-server";
    return {
      command: path.join(REPO_ROOT, "dist/bin", `${process.platform}-${process.arch}`, executable),
      args: [],
    };
  }
  const invocation = resolveOmenaLspServerInvocation();
  return { command: invocation.command, args: invocation.args };
}

async function main(): Promise<void> {
  const { command, args } = resolveSmokeServerCommand();
  const child = spawn(command, [...args], {
    cwd: REPO_ROOT,
    stdio: ["pipe", "pipe", "pipe"],
  });

  const exited = waitForExit(child);
  const stderr: string[] = [];
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", (chunk) => stderr.push(chunk));

  const connection: ProtocolConnection = createProtocolConnection(
    new StreamMessageReader(child.stdout),
    new StreamMessageWriter(child.stdin),
  );

  connection.onRequest(
    "workspace/configuration",
    (params: { items: Array<{ section?: string; scopeUri?: string }> }) =>
      params.items.map(() => ({})),
  );

  connection.listen();

  let exitCode: number | null = null;
  try {
    const initResult = await requestWithTimeout(
      connection.sendRequest<InitializeResult>(InitializeRequest.type, initializeParams()),
      "initialize",
    );
    if (initResult.serverInfo?.name !== "omena-css-rust") {
      throw new Error(`Unexpected server name: ${initResult.serverInfo?.name ?? "<missing>"}`);
    }

    connection.sendNotification(InitializedNotification.type, {});
    connection.sendNotification(DidOpenTextDocumentNotification.type, {
      textDocument: {
        uri: SOURCE_URI,
        languageId: "typescriptreact",
        version: 1,
        text: SOURCE_TEXT,
      },
    });

    const hover = await requestWithTimeout(
      connection.sendRequest(HoverRequest.type, hoverParams("chip")),
      "hover",
    );
    const hoverValue =
      hover && typeof hover.contents === "object" && "value" in hover.contents
        ? hover.contents.value
        : "";
    if (!hoverValue.includes("`.chip`") || !hoverValue.includes("color: red;")) {
      throw new Error(`Unexpected hover payload:\n${hoverValue}`);
    }

    const definition = await requestWithTimeout(
      connection.sendRequest(DefinitionRequest.type, definitionParams("chip")),
      "definition",
    );
    if (!Array.isArray(definition) || definition.length !== 1) {
      throw new Error(`Unexpected definition payload: ${JSON.stringify(definition)}`);
    }
    const link = definition[0] as { targetUri?: string; uri?: string };
    const targetUri = link.targetUri ?? link.uri ?? "";
    if (!targetUri.endsWith("App.module.scss")) {
      throw new Error(`Definition target mismatch: ${targetUri}`);
    }

    await requestWithTimeout(connection.sendRequest(ShutdownRequest.type), "shutdown");
    await connection.sendNotification("exit");
    child.stdin.end();
    exitCode = await requestWithTimeout(exited, "server exit");
  } finally {
    connection.dispose();
    if (child.exitCode === null && child.signalCode === null) child.kill();
  }

  if (exitCode !== 0) {
    throw new Error(`lsp-server exited with code ${exitCode}\n${stderr.join("")}`);
  }
}

function initializeParams(): InitializeParams {
  const workspaceUri = pathToFileURL(WORKSPACE_ROOT).toString();
  return {
    processId: process.pid,
    rootUri: workspaceUri,
    workspaceFolders: [{ uri: workspaceUri, name: "lsp-stdio-smoke" }],
    capabilities: {
      workspace: {
        configuration: true,
        workspaceFolders: true,
      },
    },
  };
}

function hoverParams(token: string): HoverParams {
  return {
    textDocument: { uri: SOURCE_URI },
    position: positionOfToken(SOURCE_TEXT, token),
  };
}

function definitionParams(token: string): DefinitionParams {
  return {
    textDocument: { uri: SOURCE_URI },
    position: positionOfToken(SOURCE_TEXT, token),
  };
}

function positionOfToken(text: string, token: string): { line: number; character: number } {
  const index = text.indexOf(`"${token}"`);
  if (index < 0) {
    throw new Error(`Token '${token}' not found.`);
  }
  const before = text.slice(0, index + 1);
  const lines = before.split("\n");
  return {
    line: lines.length - 1,
    character: lines.at(-1)!.length,
  };
}

async function requestWithTimeout<T>(promise: Promise<T>, label: string): Promise<T> {
  let timer: NodeJS.Timeout | null = null;
  try {
    return await Promise.race([
      promise,
      new Promise<T>((_, reject) => {
        timer = setTimeout(() => reject(new Error(`${label} timed out`)), 5000);
      }),
    ]);
  } finally {
    if (timer) clearTimeout(timer);
  }
}

function waitForExit(child: ReturnType<typeof spawn>): Promise<number | null> {
  return new Promise((resolve) => {
    child.once("exit", (code) => resolve(code));
    child.once("close", (code) => resolve(code));
  });
}

void main().catch((error) => {
  console.error(error);
  process.exit(1);
});
