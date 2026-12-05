#!/usr/bin/env node
import { chmodSync, copyFileSync, existsSync, mkdirSync, statSync } from "node:fs";
import path from "node:path";

const repoRoot = path.resolve(import.meta.dirname, "..");
const platform = process.env.OMENA_LSP_SERVER_PLATFORM || process.platform;
const arch = process.env.OMENA_LSP_SERVER_ARCH || process.arch;
const sourceBinaryName = platform === "win32" ? "omena-lsp-inproc.exe" : "omena-lsp-inproc";
const outputBinaryName = platform === "win32" ? "omena-lsp-server.exe" : "omena-lsp-server";
const sourcePath = process.env.OMENA_LSP_SERVER_SOURCE
  ? path.resolve(repoRoot, process.env.OMENA_LSP_SERVER_SOURCE)
  : path.join(repoRoot, "rust", "inproc-host", "target", "release", sourceBinaryName);
const outputDir = path.join(repoRoot, "dist", "bin", `${platform}-${arch}`);
const outputPath = path.join(outputDir, outputBinaryName);

if (!existsSync(sourcePath)) {
  throw new Error(
    `Missing ${sourcePath}; run (cd rust/inproc-host && cargo build -p omena-lsp-inproc --release) first`,
  );
}

mkdirSync(outputDir, { recursive: true });
copyFileSync(sourcePath, outputPath);

if (platform !== "win32") {
  chmodSync(outputPath, 0o755);
}

const size = statSync(outputPath).size;
console.log(`Prepared ${path.relative(repoRoot, outputPath)} (${size} bytes)`);
