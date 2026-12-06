const fs = require("node:fs");
const path = require("node:path");

const DEFAULT_REPO_ROOT = path.resolve(__dirname, "../..");

/**
 * Resolve an in-process `@omena/napi` binding that satisfies `predicate`.
 * Returns `null` when native residency is disabled or unavailable so callers
 * can fall back to the authoritative `omena-cli` executable.
 */
function resolveOmenaNapiBinding({
  repoRoot = DEFAULT_REPO_ROOT,
  predicate,
  respectCliBinEnv = true,
} = {}) {
  if (process.env.OMENA_DISABLE_NAPI_SESSION === "1") {
    return null;
  }
  if (respectCliBinEnv && process.env.OMENA_CLI_BIN) {
    return null;
  }
  const candidates = [
    process.env.OMENA_NAPI_BINDING,
    path.join(repoRoot, "rust/crates/omena-napi/pkg"),
    "@omena/napi",
  ].filter(Boolean);
  for (const candidate of candidates) {
    try {
      const binding = require(candidate);
      if (!predicate || predicate(binding)) {
        return binding;
      }
    } catch {
      // Native addon is optional; CLI remains the fallback path.
    }
  }
  return null;
}

/**
 * Resolve how to invoke `omena-cli` (explicit binary option, `OMENA_CLI_BIN`,
 * or in-repo `cargo run -p omena-cli`).
 */
function resolveOmenaCliInvocation({
  repoRoot = DEFAULT_REPO_ROOT,
  omenaBin,
  cargoManifestPath,
} = {}) {
  if (omenaBin) {
    return { command: omenaBin, args: [] };
  }
  if (process.env.OMENA_CLI_BIN) {
    return { command: process.env.OMENA_CLI_BIN, args: [] };
  }
  const manifestPath = cargoManifestPath ?? path.join(repoRoot, "rust/Cargo.toml");
  if (fs.existsSync(manifestPath)) {
    return {
      command: "cargo",
      args: ["run", "--manifest-path", manifestPath, "-p", "omena-cli", "--quiet", "--"],
    };
  }
  return null;
}

/**
 * Validate and unwrap an `omena-cli` JSON envelope (`schemaVersion === "0"`).
 */
function unwrapOmenaCliResponse(value, expectedProduct) {
  if (
    !value ||
    typeof value !== "object" ||
    value.schemaVersion !== "0" ||
    value.product !== expectedProduct ||
    !("payload" in value)
  ) {
    throw new Error(`Unexpected omena CLI response envelope for ${expectedProduct}.`);
  }
  return value.payload;
}

module.exports = {
  resolveOmenaNapiBinding,
  resolveOmenaCliInvocation,
  unwrapOmenaCliResponse,
};
