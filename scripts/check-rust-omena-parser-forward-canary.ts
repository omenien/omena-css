import { strict as assert } from "node:assert";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const packageJson = read("package.json");
const releaseBundleDryRun = execFileSync(
  "pnpm",
  ["--silent", "omena-check", "bundle", "rust/release/bundle", "--dry"],
  {
    encoding: "utf8",
  },
);

assert.ok(
  packageJson.includes('"check:rust-omena-parser-boundary"') &&
    packageJson.includes("rust/omena-parser/forward-canary"),
  "rust/omena-parser/boundary must include the forward-only parser canary gate",
);
assert.ok(
  packageJson.includes("rust/omena-parser/style-facts-parity") &&
    packageJson.includes("rust/omena-parser/differential-corpus") &&
    packageJson.includes("rust/omena-parser/forward-canary"),
  "parser boundary must keep parity, differential, and forward-canary gates together",
);
assert.ok(
  !packageJson.includes("rust/omena-parser/cutover-readiness"),
  "direct-publish parser boundary must not reintroduce the retired split-repo cutover gate",
);
assert.ok(
  packageJson.includes('"check:rust-omena-lsp-server-lane"') &&
    packageJson.includes("rust/omena-lsp-server/boundary") &&
    packageJson.includes("rust/omena-lsp-server/provider-parity") &&
    packageJson.includes("rust/omena-lsp-server/runtime-loop"),
  "forward canary must keep the Rust LSP lane wired through boundary, parity, and runtime-loop checks",
);
assert.ok(
  packageJson.includes('"check:rust-omena-lsp-server-runtime-loop"'),
  "forward canary must retain the Rust LSP server runtime-loop gate",
);
assert.ok(
  packageJson.includes('"check:rust-release-bundle"') &&
    releaseBundleDryRun.includes("check:rust-omena-parser-boundary") &&
    releaseBundleDryRun.includes(
      "node --import tsx ./scripts/check-rust-parser-canonical-producer.ts",
    ) &&
    releaseBundleDryRun.includes(
      "node --import tsx ./scripts/check-rust-parser-canonical-candidate.ts",
    ) &&
    releaseBundleDryRun.includes("cargo test --manifest-path rust/Cargo.toml -p omena-parser") &&
    releaseBundleDryRun.includes("pnpm run check:rust-omena-consumer-surfaces") &&
    JSON.parse(packageJson).scripts["check:rust-omena-consumer-surfaces"].includes(
      "rust/omena-query/consumer-facade",
    ) &&
    releaseBundleDryRun.includes("check:rust-omena-bridge-boundary") &&
    releaseBundleDryRun.includes(
      "cargo test --manifest-path rust/Cargo.toml --locked -p omena-cascade",
    ) &&
    releaseBundleDryRun.includes(
      "node --import tsx ./scripts/check-rust-omena-custom-property-fixed-point-formalization.ts",
    ) &&
    releaseBundleDryRun.includes(
      "cargo test --manifest-path rust/Cargo.toml --locked -p omena-semantic design_token",
    ) &&
    releaseBundleDryRun.includes(
      "node --import tsx ./scripts/check-rust-omena-cascade-parser-consumer.ts",
    ) &&
    releaseBundleDryRun.includes(
      "node --import tsx ./scripts/check-rust-gate-evidence.ts --variant tsgo --repeat 1 --json",
    ),
  "release bundle must keep parser, public product, bridge, cascade, and evidence gates together",
);
assert.ok(
  !packageJson.includes("RUST_PARSER=engine-style-parser") &&
    !packageJson.includes("RUST_PARSER=omena-parser"),
  "parser canary must be forward-only and not rely on parser-selection env toggles",
);

const lspBoundary = read("rust/crates/omena-lsp-server/src/boundary.rs");
assert.ok(
  lspBoundary.includes('migration_status: "rustStable"'),
  "Rust LSP boundary must advertise rustStable migration status for the forward canary",
);
assert.ok(
  lspBoundary.includes("node_fallback_allowed: false"),
  "Rust LSP thin-client endpoint must not allow Node fallback in the forward canary",
);
assert.ok(
  lspBoundary.includes("ownProviderExecution") &&
    lspBoundary.includes("ownWorkspaceState") &&
    lspBoundary.includes("ownTsgoClientLifecycle"),
  "Rust LSP endpoint must own provider execution, workspace state, and tsgo lifecycle",
);

const thinClientGate = read("scripts/check-rust-omena-lsp-server-thin-client-boundary.ts");
assert.ok(
  thinClientGate.includes("assert.equal(rustEndpoint.nodeFallbackAllowed, false)") &&
    thinClientGate.includes("assert.equal(clientEndpoint.nodeFallbackAllowed, false)"),
  "thin-client gate must assert fallback=false on both Rust and client endpoint contracts",
);

process.stdout.write(
  "validated omena-parser forward canary: rustStable=true fallback=false lspLane=true releaseEvidence=true\n",
);

function read(filePath: string): string {
  return readFileSync(filePath, "utf8");
}
