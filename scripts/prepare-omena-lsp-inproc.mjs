#!/usr/bin/env node
import { chmodSync, copyFileSync, existsSync, mkdirSync, statSync } from "node:fs";
import path from "node:path";

const repoRoot = path.resolve(import.meta.dirname, "..");
const platform = process.env.OMENA_LSP_SERVER_PLATFORM || process.platform;
const arch = process.env.OMENA_LSP_SERVER_ARCH || process.arch;
const sourceBinaryName = platform === "win32" ? "omena-lsp-inproc.exe" : "omena-lsp-inproc";
const targetBinaryName =
  process.env.OMENA_INPROC_STAGE_AS_LSP_SERVER === "1"
    ? platform === "win32"
      ? "omena-lsp-server.exe"
      : "omena-lsp-server"
    : sourceBinaryName;
const sourcePath = process.env.OMENA_LSP_INPROC_SOURCE
  ? path.resolve(repoRoot, process.env.OMENA_LSP_INPROC_SOURCE)
  : path.join(repoRoot, "rust", "inproc-host", "target", "release", sourceBinaryName);
const outputDir = path.join(repoRoot, "dist", "bin", `${platform}-${arch}`);
const outputPath = path.join(outputDir, targetBinaryName);

if (!existsSync(sourcePath)) {
  throw new Error(
    `Missing ${sourcePath}; run cargo +1.100.0 build --release --manifest-path rust/inproc-host/Cargo.toml -p omena-lsp-inproc first`,
  );
}

mkdirSync(outputDir, { recursive: true });
copyFileSync(sourcePath, outputPath);

if (platform !== "win32") {
  chmodSync(outputPath, 0o755);
}

const size = statSync(outputPath).size;
console.log(`Prepared ${path.relative(repoRoot, outputPath)} (${size} bytes)`);
