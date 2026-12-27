import { readFileSync } from "node:fs";
import path from "node:path";

// The extension and Rust packages have independent release versions.
export function nativePackageVersion(repoRoot) {
  const workspaceCargoToml = readFileSync(path.join(repoRoot, "rust", "Cargo.toml"), "utf8");
  const versionMatch = workspaceCargoToml.match(
    /\[workspace\.package\][\s\S]*?\bversion\s*=\s*"([^"]+)"/,
  );
  if (!versionMatch) {
    throw new Error("Could not read [workspace.package].version from rust/Cargo.toml");
  }
  return versionMatch[1];
}
