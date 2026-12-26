import { execFileSync } from "node:child_process";
import { strict as assert } from "node:assert";
import { statSync } from "node:fs";
import path from "node:path";

export interface OmenaLspServerInvocation {
  readonly command: string;
  readonly args: readonly string[];
}

export function lspExecutableFromCargo(messages: string): string {
  const executables: string[] = [];
  let successful = false;
  for (const row of messages.split("\n")) {
    if (!row.trim()) continue;
    const entry = JSON.parse(row);
    if (entry.reason === "build-finished") successful = entry.success === true;
    if (
      entry.reason === "compiler-artifact" &&
      entry.target?.name === "omena-lsp-server" &&
      entry.target.kind?.includes("bin") &&
      !entry.profile?.test &&
      typeof entry.executable === "string"
    ) {
      executables.push(entry.executable);
    }
  }
  assert.ok(successful, "LSP compilation did not finish successfully");
  assert.equal(executables.length, 1, "expected exactly one LSP binary from Cargo");
  assert.ok(path.isAbsolute(executables[0]!), "LSP artifact path must be absolute");
  return executables[0]!;
}

// Keep compilation and target lock waits outside the wire deadline. Asking
// Cargo on every new invocation checks freshness and honours profile/target
// overrides. A loose binary under target/debug is never a build receipt.
export function resolveOmenaLspServerInvocation(
  env: NodeJS.ProcessEnv = process.env,
): OmenaLspServerInvocation {
  const explicitPath = env.OMENA_LSP_SERVER_PATH?.trim();
  if (explicitPath) return { command: path.resolve(process.cwd(), explicitPath), args: [] };
  const started = performance.now();
  const messages = execFileSync(
    "cargo",
    [
      "build",
      "--locked",
      "--manifest-path",
      "rust/Cargo.toml",
      "-p",
      "omena-lsp-server",
      "--bin",
      "omena-lsp-server",
      "--message-format=json-render-diagnostics",
    ],
    { env, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 64 * 1024 * 1024 },
  );
  const command = lspExecutableFromCargo(messages);
  assert.ok(statSync(command).isFile(), "Cargo LSP artifact must be a file");
  process.stderr.write(
    "LSP build completed in " + Math.round(performance.now() - started) + "ms\n",
  );
  return { command, args: [] };
}
