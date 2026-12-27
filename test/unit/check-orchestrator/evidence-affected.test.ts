import { execFileSync, spawnSync } from "node:child_process";
import {
  existsSync,
  mkdtempSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  AFFECTED_PATH_RULE_MODULE_PATH,
  AFFECTED_PATH_RULES,
} from "../../../packages/check-orchestrator/src/affected";
import {
  buildEvidenceAffectedPlan,
  orderAffectedArtifacts,
} from "../../../packages/check-orchestrator/src/evidence/affected-evidence";
import {
  assertHistoricalSurfaceNarrowing,
  assertSurfaceNarrowingReason,
  buildEvidenceScanSurfaceManifest,
  evidenceScanSurfaceFreshnessDiagnostics,
  resolveEvidenceHistoricalAuthorityRef,
} from "../../../packages/check-orchestrator/src/evidence/scan-surface-registry";
import {
  analyzeScannerSource,
  findUnroutedScannerCallSites,
  SCANNER_DETECTION_PATTERN,
} from "../../../packages/check-orchestrator/src/evidence/scanner-analysis";
import {
  assertUnmigratedScanRoot,
  defineScanSurface,
  resolveScanSurface,
  scanSurfaceMatchesPath,
} from "../../../packages/check-orchestrator/src/evidence/scan-surface";
import {
  resolveEvidenceWriterCommand,
  runDigestPinnedWriter,
} from "../../../packages/check-orchestrator/src/evidence/writer-runner";
import {
  buildEvidencePreviewBudgetPlan,
  EVIDENCE_PREVIEW_BUDGET_MS,
  EVIDENCE_PREVIEW_EMPTY_BUDGET_MS,
  executeEvidencePreviewBudget,
  isEvidencePreviewCheckGate,
  runEvidenceAffectedPreview,
} from "../../../packages/check-orchestrator/src/evidence/preview-budget";
import type { EvidenceScanSurfaceManifestV0 } from "../../../packages/check-orchestrator/src/evidence/scan-surface-manifest";
import {
  loadCommittedEvidenceScanSurfaceManifest,
  renderEvidenceScanSurfaceManifest,
  resolveUnmigratedScanRootForScanner,
  sha256Text,
} from "../../../packages/check-orchestrator/src/evidence/scan-surface-manifest";
import {
  assertEvidenceWriterDeclarationWriteWitnessCoverage,
  assertEvidenceWriterNonLiteralWriteCensusDecreaseOnly,
  assertEvidenceWriterAuthorityCoverage,
  assertEvidenceWriterOutputAuthorityCoverage,
  assertUpdateCommandWriterCoverage,
  buildEvidenceWriterRegistry,
  detectFormatterInvokingModules,
  detectNotPreviewableInputSeedsForSource,
  discoverEvidenceArtifactPaths,
  discoverEvidenceWriterOutputAuthority,
  EVIDENCE_FRESH_REPRODUCTION_EXEMPTIONS,
  EVIDENCE_WRITER_REGISTRY_PATH,
  findUnclassifiedGovernedNonLiteralWriteSites,
  gateCommandNamesModuleAsEntry,
  loadEvidenceWriterRegistry,
  renderEvidenceWriterRegistry,
  type EvidenceArtifactRowV0,
  type EvidenceWriterNonLiteralWriteCensusV0,
  type EvidenceWriterRegistryV0,
} from "../../../packages/check-orchestrator/src/evidence/writer-registry";
import {
  EVIDENCE_RUNTIME_VARIABLE_OUTPUT_PATHS,
  EVIDENCE_STATIC_WRITE_OUTPUT_AUTHORITY,
  EVIDENCE_UNRESOLVED_WRITE_WITNESS_LEDGER,
  EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH,
  EVIDENCE_WRITER_COMMAND_DECLARATIONS,
  EVIDENCE_WRITER_NON_LITERAL_WRITE_REFUSALS,
  EVIDENCE_WRITER_OUTPUT_JUSTIFICATIONS,
  resolveEvidenceWriterCommandOutputPaths,
} from "../../../packages/check-orchestrator/src/evidence/writer-command-authority";
import type {
  CheckGate,
  CheckManifest,
} from "../../../packages/check-orchestrator/src/manifest/types";
import type { CostLedger } from "../../../packages/check-orchestrator/src/manifest/cost-ledger";
import { loadCheckManifest } from "../../../packages/check-orchestrator/src/manifest/index";

const predicateModules = {
  "git-metadata": { modulePath: "p/git.ts", sha256: "a".repeat(64) },
  "node-modules": { modulePath: "p/node.ts", sha256: "b".repeat(64) },
  "personal-docs": { modulePath: "p/personal.ts", sha256: "c".repeat(64) },
  "rust-build-output": { modulePath: "p/rust.ts", sha256: "d".repeat(64) },
  "test-only-rust": { modulePath: "p/test.ts", sha256: "e".repeat(64) },
} as const;

const knownGateIds = [
  "docs/check",
  "external/check",
  "rust/check",
  "rust/consume",
  "rust/write",
] as const;

function expectedScannerPaths(manifest = scannerManifest()): readonly string[] {
  return manifest.scanners
    .filter((row) => row.disposition !== "RETIRED")
    .map((row) => row.scannerPath);
}

function createDetachedFixtureWorktree(prefix: string): {
  readonly repoRoot: string;
  readonly temporaryRoot: string;
  readonly worktree: string;
} {
  const repoRoot = path.resolve(import.meta.dirname, "../../..");
  const temporaryRoot = mkdtempSync(path.join(os.tmpdir(), prefix));
  const worktree = path.join(temporaryRoot, "repo");
  execFileSync("git", ["worktree", "add", "--detach", worktree, "HEAD"], {
    cwd: repoRoot,
    stdio: "ignore",
  });
  return { repoRoot, temporaryRoot, worktree };
}

function attachFixtureNodeModules(repoRoot: string, worktree: string): void {
  symlinkSync(
    path.join(repoRoot, "node_modules"),
    path.join(path.dirname(worktree), "node_modules"),
    process.platform === "win32" ? "junction" : "dir",
  );
}

function commitFixturePaths(worktree: string, message: string, paths: readonly string[]): void {
  execFileSync("git", ["add", "--", ...paths], { cwd: worktree, stdio: "ignore" });
  execFileSync(
    "git",
    [
      "-c",
      "user.name=Omena Fixture",
      "-c",
      "user.email=fixture@omena.invalid",
      "commit",
      "-m",
      message,
    ],
    { cwd: worktree, stdio: "ignore" },
  );
}

function runEvidenceWriterFixtureCommand(
  worktree: string,
  mode: "--check" | "--write",
): ReturnType<typeof spawnSync> {
  return spawnSync(
    process.execPath,
    ["--import", "tsx", "./packages/check-orchestrator/src/cli/main.ts", "evidence-writers", mode],
    {
      cwd: worktree,
      encoding: "utf8",
      env: process.env,
      timeout: 120_000,
    },
  );
}

const evidenceWriterFixturePaths = [
  "packages/check-orchestrator/src/cli/main.ts",
  "packages/check-orchestrator/src/evidence/writer-command-authority.ts",
  "packages/check-orchestrator/src/evidence/writer-registry.ts",
  "rust/evidence-writer-nonliteral-write-census.json",
  "rust/evidence-writer-registry.json",
  "rust/omena-crate-registry-readiness-snapshot.json",
  "scripts/check-dual-pin-product-bytes.ts",
  "scripts/check-release-rehearsal-crate-dry-run.ts",
  "scripts/check-rust-census-instrument-s0.ts",
  "scripts/check-rust-published-crate-surface-register.ts",
  "scripts/crate-registry-state.ts",
  "test/unit/check-orchestrator/evidence-affected.test.ts",
] as const;

const evidenceWriterRuntimeModulePaths = evidenceWriterFixturePaths.slice(0, 3);

function syncEvidenceWriterFixtureSources(repoRoot: string, worktree: string): void {
  for (const relativePath of evidenceWriterFixturePaths) {
    const destination = path.join(worktree, relativePath);
    mkdirSync(path.dirname(destination), { recursive: true });
    writeFileSync(destination, readFileSync(path.join(repoRoot, relativePath)));
  }
}

function syncEvidenceWriterRuntimeModules(repoRoot: string, worktree: string): void {
  for (const relativePath of evidenceWriterRuntimeModulePaths) {
    writeFileSync(
      path.join(worktree, relativePath),
      readFileSync(path.join(repoRoot, relativePath)),
    );
  }
}

function rewriteEvidenceWriterCommandDeclaration(
  source: string,
  commandId: string,
  rewrite: (declaration: string) => string,
): string {
  const declarationsStart = source.indexOf("export const EVIDENCE_WRITER_COMMAND_DECLARATIONS = [");
  if (declarationsStart < 0) throw new Error("missing evidence writer declarations");
  const startMarker = `  {\n    commandId: "${commandId}",`;
  const start = source.indexOf(startMarker, declarationsStart);
  if (start < 0) throw new Error(`missing evidence writer declaration: ${commandId}`);
  const end = source.indexOf("\n  {\n    commandId:", start + startMarker.length);
  if (end < 0) throw new Error(`missing next evidence writer declaration: ${commandId}`);
  const declaration = source.slice(start, end);
  const rewritten = rewrite(declaration);
  if (rewritten === declaration) {
    throw new Error(`evidence writer declaration rewrite was inert: ${commandId}`);
  }
  return `${source.slice(0, start)}${rewritten}${source.slice(end)}`;
}

function narrowFixtureScanManifest(worktree: string): void {
  const manifestPath = path.join(worktree, "rust/evidence-scan-surfaces.json");
  const scanManifest = JSON.parse(readFileSync(manifestPath, "utf8")) as {
    scanners: Array<Record<string, unknown>>;
  };
  scanManifest.scanners = scanManifest.scanners.map((row) => ({ ...row, gateIds: [] }));
  writeFileSync(manifestPath, `${JSON.stringify(scanManifest, null, 2)}\n`);
}

function removeFixtureWorktree(fixture: {
  readonly repoRoot: string;
  readonly temporaryRoot: string;
  readonly worktree: string;
}): void {
  execFileSync("git", ["worktree", "remove", "--force", fixture.worktree], {
    cwd: fixture.repoRoot,
    stdio: "ignore",
  });
  rmSync(fixture.temporaryRoot, { recursive: true, force: true });
}

function scannerManifest(): EvidenceScanSurfaceManifestV0 {
  return {
    schemaVersion: "0",
    generatedBy: "pnpm omena-check evidence-surfaces --write",
    detector: { fileCount: 3, patternSha256: "f".repeat(64) },
    resolverSha256: "0".repeat(64),
    predicateAuthority: {
      modulePath: "packages/check-orchestrator/src/evidence/predicates/index.ts",
      sha256: "9".repeat(64),
    },
    predicateModules,
    pathPlaneAuthority: {
      modulePath: AFFECTED_PATH_RULE_MODULE_PATH,
      sha256: "8".repeat(64),
      rules: AFFECTED_PATH_RULES,
    },
    scanners: [
      {
        scannerPath: "scripts/check-docs.ts",
        disposition: "MIGRATED",
        surfaceModulePath: "scripts/surfaces/check-docs.surface.ts",
        surfaceModuleSha256: "2".repeat(64),
        spec: defineScanSurface({
          scannerPath: "scripts/check-docs.ts",
          mode: "workingTree",
          pathspecs: ["docs/**"],
          includeUntracked: false,
          excludes: [],
        }),
        gateIds: ["docs/check"],
      },
      {
        scannerPath: "scripts/check-external.ts",
        disposition: "UNMIGRATED",
        effectiveSurface: "**",
        reason: "external-checkout",
        surfaceModulePath: "scripts/surfaces/check-external.surface.ts",
        surfaceModuleSha256: "3".repeat(64),
        gateIds: ["external/check"],
      },
      {
        scannerPath: "scripts/check-rust.ts",
        disposition: "MIGRATED",
        surfaceModulePath: "scripts/surfaces/check-rust.surface.ts",
        surfaceModuleSha256: "1".repeat(64),
        spec: defineScanSurface({
          scannerPath: "scripts/check-rust.ts",
          mode: "workingTree",
          pathspecs: ["rust/**"],
          includeUntracked: false,
          excludes: [],
        }),
        gateIds: ["rust/check"],
      },
    ],
  };
}

function artifact(
  artifactPath: string,
  overrides: Partial<EvidenceArtifactRowV0> = {},
): EvidenceArtifactRowV0 {
  return {
    artifactPath,
    classification: "W2",
    writerNodeKind: "normal",
    writerScripts: [],
    writeCommand: ["node", `${artifactPath}.writer.mjs`],
    inputPaths: [],
    inputScannerPaths: [],
    inputArtifactPaths: [],
    writerGateIds: [],
    consumerPaths: [],
    consumerGateIds: [],
    ...overrides,
  };
}

function writerRegistry(): EvidenceWriterRegistryV0 {
  return {
    schemaVersion: "0",
    generatedBy: "pnpm omena-check evidence-writers --write",
    commandAuthority: {
      modulePath: EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH,
      sha256: "a".repeat(64),
      declaredCommandCount: 1,
      declaredOutputCount: 1,
      declaredStaticWriteOutputCount: 1,
    },
    artifacts: [
      artifact("rust/a.json", {
        inputScannerPaths: ["scripts/check-rust.ts"],
        writerGateIds: ["rust/write"],
      }),
      artifact("rust/b.json", {
        inputArtifactPaths: ["rust/a.json"],
        consumerGateIds: ["rust/consume"],
      }),
      artifact("rust/docs.json", { inputScannerPaths: ["scripts/check-docs.ts"] }),
      artifact("rust/product-surface-boundary-reviews.json", {
        classification: "W3",
        procedure: [
          "commit the source change",
          "run --measure and hand-edit the measured review row",
          "commit the refreshed evidence",
        ],
      }),
    ],
    notPreviewableInputs: [
      {
        ownerId: "scripts/clock.ts",
        kind: "calendar-time",
        detail: "wall clock",
        gateIds: ["rust/check"],
      },
      {
        ownerId: "scripts/env.ts",
        kind: "environment",
        detail: "environment",
        gateIds: ["rust/write"],
      },
      {
        ownerId: "scripts/history.ts",
        kind: "git-history",
        detail: "history",
        gateIds: ["rust/check"],
      },
      {
        ownerId: "scripts/writer.ts",
        kind: "concurrent-worktree",
        detail: "skew",
        gateIds: ["rust/write"],
      },
      {
        ownerId: "scripts/external.ts",
        kind: "network-or-external-checkout",
        detail: "external",
        gateIds: ["external/check"],
      },
      {
        ownerId: "scripts/binary.ts",
        kind: "built-binary",
        detail: "binary",
        gateIds: ["external/check"],
      },
      {
        ownerId: "scripts/tool.ts",
        kind: "toolchain-bytes",
        detail: "tool",
        gateIds: ["rust/consume"],
      },
    ],
  };
}

describe("evidence affected closure", () => {
  it("closes artifacts in dependency order and names a non-empty excluded set", () => {
    const plan = buildEvidenceAffectedPlan({
      changedPaths: ["rust/crates/omena-query/src/lib.rs"],
      scanManifest: scannerManifest(),
      writerRegistry: writerRegistry(),
      expectedScannerPaths: expectedScannerPaths(),
      knownGateIds,
    });
    expect(plan.affectedScannerPaths).toEqual([
      "scripts/check-external.ts",
      "scripts/check-rust.ts",
    ]);
    expect(plan.excludedScannerPaths).toEqual(["scripts/check-docs.ts"]);
    expect(plan.writerOrder).toEqual(["rust/a.json", "rust/b.json"]);
    expect(plan.gateIds).toEqual(["external/check", "rust/check", "rust/consume", "rust/write"]);
    expect(plan.notPreviewableInputs.map((entry) => entry.kind)).toHaveLength(7);
    expect(plan.commitThenRefresh).toEqual([
      {
        artifactPath: "rust/product-surface-boundary-reviews.json",
        steps: [
          "commit the source change",
          "run --measure and hand-edit the measured review row",
          "commit the refreshed evidence",
        ],
      },
    ]);
  });

  it("lists only NOT-PREVIEWABLE owners whose derived gates are in the affected closure", () => {
    const registry = writerRegistry();
    const plan = buildEvidenceAffectedPlan({
      changedPaths: ["rust/crates/omena-query/src/lib.rs"],
      scanManifest: scannerManifest(),
      writerRegistry: {
        ...registry,
        notPreviewableInputs: registry.notPreviewableInputs.map((entry) =>
          entry.kind === "toolchain-bytes" ? { ...entry, gateIds: ["docs/check"] } : entry,
        ),
      },
      expectedScannerPaths: expectedScannerPaths(),
      knownGateIds,
    });
    expect(plan.gateIds).not.toContain("docs/check");
    expect(plan.notPreviewableInputs.map((entry) => entry.kind)).not.toContain("toolchain-bytes");
    expect(
      plan.notPreviewableInputs.every((entry) =>
        entry.gateIds.some((gateId) => plan.gateIds.includes(gateId)),
      ),
    ).toBe(true);
  });

  it("fails closed when a detected scanner lacks a surface row", () => {
    const plan = buildEvidenceAffectedPlan({
      changedPaths: ["docs/guide.md"],
      scanManifest: scannerManifest(),
      writerRegistry: writerRegistry(),
      expectedScannerPaths: ["scripts/check-rust.ts", "scripts/new-scanner.ts"],
      knownGateIds,
    });
    expect(plan.fallbackToFullEvidence).toBe(true);
    expect(plan.affectedArtifactPaths).toEqual([
      "rust/a.json",
      "rust/b.json",
      "rust/docs.json",
      "rust/product-surface-boundary-reviews.json",
    ]);
    expect(plan.evidenceRefreshSufficientAlone).toBe(false);
  });

  it("fails closed when an evidence row names a gate outside the live gate universe", () => {
    const registry = writerRegistry();
    const plan = buildEvidenceAffectedPlan({
      changedPaths: ["rust/crates/omena-query/src/lib.rs"],
      scanManifest: scannerManifest(),
      writerRegistry: {
        ...registry,
        artifacts: registry.artifacts.map((row) =>
          row.artifactPath === "rust/a.json"
            ? { ...row, writerGateIds: ["brand-new/unknown-gate"] }
            : row,
        ),
      },
      expectedScannerPaths: expectedScannerPaths(),
      knownGateIds,
    });
    expect(plan.fallbackToFullEvidence).toBe(true);
    expect(plan.fallbackReasons).toContain(
      "evidence manifest references unknown gate: brand-new/unknown-gate",
    );
    expect(plan.evidenceRefreshSufficientAlone).toBe(false);
  });

  it("enforces FULL path-plane implication while retaining a legitimate narrow control", () => {
    const full = buildEvidenceAffectedPlan({
      changedPaths: ["package.json"],
      scanManifest: scannerManifest(),
      writerRegistry: writerRegistry(),
      expectedScannerPaths: expectedScannerPaths(),
      knownGateIds,
    });
    expect(full.pathPlane.requiresFullCi).toBe(true);
    expect(full.evidenceRefreshSufficientAlone).toBe(false);
    expect(() =>
      buildEvidenceAffectedPlan({
        changedPaths: ["package.json"],
        scanManifest: scannerManifest(),
        writerRegistry: writerRegistry(),
        expectedScannerPaths: expectedScannerPaths(),
        knownGateIds,
        forceNarrowSufficiencyForTest: true,
      }),
    ).toThrow(/requires FULL CI/u);

    const narrow = buildEvidenceAffectedPlan({
      changedPaths: ["rust/crates/omena-query/src/lib.rs"],
      scanManifest: scannerManifest(),
      writerRegistry: writerRegistry(),
      expectedScannerPaths: expectedScannerPaths(),
      knownGateIds,
    });
    expect(narrow.pathPlane.requiresFullCi).toBe(false);
    expect(narrow.evidenceRefreshSufficientAlone).toBe(true);
  });

  it("allows a declared self-ratchet loop once and rejects ordinary cycles", () => {
    const self = artifact("rust/self.json", {
      writerNodeKind: "self-ratchet",
      inputArtifactPaths: ["rust/self.json"],
    });
    expect(orderAffectedArtifacts([self], new Set([self.artifactPath]))).toEqual([
      "rust/self.json",
    ]);
    const left = artifact("rust/left.json", { inputArtifactPaths: ["rust/right.json"] });
    const right = artifact("rust/right.json", { inputArtifactPaths: ["rust/left.json"] });
    expect(() =>
      orderAffectedArtifacts([left, right], new Set([left.artifactPath, right.artifactPath])),
    ).toThrow(/DAG cycle/u);
  });

  it("closes every output owned by one writer command", () => {
    const registry = writerRegistry();
    const sharedCommand = ["node", "shared-writer.mjs", "--write"];
    const plan = buildEvidenceAffectedPlan({
      changedPaths: ["rust/first.json"],
      scanManifest: scannerManifest(),
      writerRegistry: {
        ...registry,
        artifacts: [
          ...registry.artifacts,
          artifact("rust/first.json", { writeCommand: sharedCommand }),
          artifact("rust/second.json", { writeCommand: sharedCommand }),
        ].toSorted((left, right) =>
          left.artifactPath < right.artifactPath
            ? -1
            : left.artifactPath > right.artifactPath
              ? 1
              : 0,
        ),
      },
      expectedScannerPaths: expectedScannerPaths(),
      knownGateIds,
    });
    expect(plan.affectedArtifactPaths).toEqual([
      "rust/a.json",
      "rust/b.json",
      "rust/first.json",
      "rust/second.json",
    ]);
    expect(plan.writerOrder).toEqual([
      "rust/a.json",
      "rust/b.json",
      "rust/first.json",
      "rust/second.json",
    ]);

    const aggregateCommand = ["node", "aggregate.mjs", "--write"];
    const focusedCommand = ["node", "focused.mjs", "--write"];
    const alternateRegistry = {
      ...registry,
      artifacts: [
        ...registry.artifacts,
        artifact("rust/aggregate.json", { writeCommand: aggregateCommand }),
        artifact("rust/focused.json", {
          writeCommand: focusedCommand,
          alternateWriteCommands: [aggregateCommand],
        }),
      ].toSorted((left, right) =>
        left.artifactPath < right.artifactPath
          ? -1
          : left.artifactPath > right.artifactPath
            ? 1
            : 0,
      ),
    } satisfies EvidenceWriterRegistryV0;
    const aggregatePlan = buildEvidenceAffectedPlan({
      changedPaths: ["rust/aggregate.json"],
      scanManifest: scannerManifest(),
      writerRegistry: alternateRegistry,
      expectedScannerPaths: expectedScannerPaths(),
      knownGateIds,
    });
    expect(aggregatePlan.affectedArtifactPaths).toContain("rust/focused.json");
    const focusedPlan = buildEvidenceAffectedPlan({
      changedPaths: ["rust/focused.json"],
      scanManifest: scannerManifest(),
      writerRegistry: alternateRegistry,
      expectedScannerPaths: expectedScannerPaths(),
      knownGateIds,
    });
    expect(focusedPlan.affectedArtifactPaths).not.toContain("rust/aggregate.json");
  });
});

describe("scan surface falsifiers", () => {
  it("rejects in-repo roots and spot-checks temp and checkout evidence", () => {
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const tempRoot = mkdtempSync(path.join(os.tmpdir(), "omena-root-guard-temp-"));
    const checkoutRoot = mkdtempSync(path.join(os.tmpdir(), "omena-root-guard-checkout-"));
    try {
      execFileSync("git", ["init", "-q"], { cwd: checkoutRoot });
      execFileSync("git", ["config", "user.name", "Evidence Test"], { cwd: checkoutRoot });
      execFileSync("git", ["config", "user.email", "evidence@example.invalid"], {
        cwd: checkoutRoot,
      });
      writeFileSync(path.join(checkoutRoot, "tracked.css"), ".tracked {}\n");
      execFileSync("git", ["add", "."], { cwd: checkoutRoot });
      execFileSync("git", ["commit", "-q", "-m", "external fixture"], {
        cwd: checkoutRoot,
      });
      expect(assertUnmigratedScanRoot("non-repo-temp-tree", repoRoot, tempRoot)).toBe(
        realpathSync.native(tempRoot),
      );
      expect(assertUnmigratedScanRoot("external-checkout", repoRoot, checkoutRoot)).toBe(
        realpathSync.native(checkoutRoot),
      );
      const surface = resolveUnmigratedScanRootForScanner(
        path.join(repoRoot, "scripts/oss-corpus-farm.ts"),
        "external-checkout",
        repoRoot,
        checkoutRoot,
      );
      expect(surface.gitOutput(["ls-files"])).toBe("tracked.css\n");
      expect(() => assertUnmigratedScanRoot("non-repo-temp-tree", repoRoot, repoRoot)).toThrow(
        /must be outside repoRoot/u,
      );
      expect(() => assertUnmigratedScanRoot("external-checkout", repoRoot, tempRoot)).toThrow(
        /lacks \.git/u,
      );
    } finally {
      rmSync(tempRoot, { recursive: true, force: true });
      rmSync(checkoutRoot, { recursive: true, force: true });
    }
  });

  it("uses one index authority for all exposed sparse-checkout Git readers", () => {
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const checkoutRoot = mkdtempSync(path.join(os.tmpdir(), "omena-sparse-checkout-"));
    try {
      execFileSync("git", ["init", "-q"], { cwd: checkoutRoot });
      execFileSync("git", ["config", "user.name", "Evidence Test"], { cwd: checkoutRoot });
      execFileSync("git", ["config", "user.email", "evidence@example.invalid"], {
        cwd: checkoutRoot,
      });
      mkdirSync(path.join(checkoutRoot, ".changeset"));
      mkdirSync(path.join(checkoutRoot, "corpus"));
      writeFileSync(path.join(checkoutRoot, ".changeset/README.md"), "index only\n");
      writeFileSync(path.join(checkoutRoot, "corpus/input.css"), ".visible {}\n");
      execFileSync("git", ["add", "."], { cwd: checkoutRoot });
      execFileSync("git", ["commit", "-q", "-m", "sparse fixture"], { cwd: checkoutRoot });
      execFileSync("git", ["sparse-checkout", "init", "--no-cone"], { cwd: checkoutRoot });
      execFileSync("git", ["sparse-checkout", "set", "/corpus/input.css"], {
        cwd: checkoutRoot,
      });

      expect(existsSync(path.join(checkoutRoot, ".changeset/README.md"))).toBe(false);
      expect(existsSync(path.join(checkoutRoot, "corpus/input.css"))).toBe(true);

      for (const scannerPath of [
        "scripts/oss-corpus-farm.ts",
        "scripts/generate-rust-omena-value-grammar-corpus.ts",
        "scripts/measure-css-module-token-shapes.ts",
      ]) {
        const surface = resolveUnmigratedScanRootForScanner(
          path.join(repoRoot, scannerPath),
          "external-checkout",
          repoRoot,
          checkoutRoot,
        );
        expect(surface.spec.mode, scannerPath).toBe("index");
        expect(surface.gitOutput(["ls-files"]), scannerPath).toBe(
          ".changeset/README.md\ncorpus/input.css\n",
        );
        expect(
          surface.execFileSync("git", ["ls-files", "-z"], {
            cwd: checkoutRoot,
            encoding: "utf8",
          }),
          scannerPath,
        ).toBe(".changeset/README.md\0corpus/input.css\0");
        const spawned = surface.spawnSync("git", ["ls-files"], {
          cwd: checkoutRoot,
          encoding: "utf8",
        });
        expect(spawned.status, scannerPath).toBe(0);
        expect(spawned.stdout, scannerPath).toBe(".changeset/README.md\ncorpus/input.css\n");
        writeFileSync(path.join(checkoutRoot, "undeclared.css"), ".undeclared {}\n");
        expect(
          () => surface.gitOutput(["ls-files", "--others", "--exclude-standard"]),
          scannerPath,
        ).toThrow(/read undeclared path.*undeclared\.css/u);
        rmSync(path.join(checkoutRoot, "undeclared.css"));
      }
    } finally {
      rmSync(checkoutRoot, { recursive: true, force: true });
    }
  });

  it("recognizes only the governed external-root resolver as routed", () => {
    const source =
      'import { resolveUnmigratedScanRootForScanner } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const surface = resolveUnmigratedScanRootForScanner(import.meta.url, "external-checkout", repoRoot, checkoutRoot); surface.readdirSync(checkoutRoot);';
    expect(findUnroutedScannerCallSites("scripts/external.ts", source)).toEqual([]);
    expect(
      findUnroutedScannerCallSites(
        "scripts/external.ts",
        'import { readdirSync } from "node:fs"; readdirSync(checkoutRoot);',
      ),
    ).toHaveLength(1);
  });

  it("keeps layer-1 load-bearing for value aliases and callback references", () => {
    for (const [fixturePath, source] of [
      [
        "scripts/callback-enumerator.ts",
        'import fs from "node:fs"; const entries = roots.flatMap(fs.readdirSync);',
      ],
      [
        "scripts/value-alias-enumerator.ts",
        'import fs from "node:fs"; const listDirectory = fs.readdirSync;',
      ],
    ] as const) {
      const detection = analyzeScannerSource(fixturePath, source);
      expect(
        detection.callSites.some((site) => site.layer === "layer-1"),
        fixturePath,
      ).toBe(true);
      expect(findUnroutedScannerCallSites(fixturePath, source), fixturePath).not.toEqual([]);
    }

    const routedCallback =
      'import { resolveScanSurfaceForScanner } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const surface = resolveScanSurfaceForScanner(import.meta.url); const entries = roots.flatMap(surface.readdirSync);';
    expect(findUnroutedScannerCallSites("scripts/routed-callback.ts", routedCallback)).toEqual([]);
  });

  it("keeps a real enumerator from disappearing through the production FALSE-POSITIVE path", async () => {
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const temporaryRoot = mkdtempSync(path.join(os.tmpdir(), "omena-false-positive-surface-"));
    const worktree = path.join(temporaryRoot, "repo");
    execFileSync("git", ["worktree", "add", "--detach", worktree, "HEAD"], {
      cwd: repoRoot,
      stdio: "ignore",
    });
    try {
      symlinkSync(
        path.join(repoRoot, "node_modules"),
        path.join(temporaryRoot, "node_modules"),
        process.platform === "win32" ? "junction" : "dir",
      );
      writeFileSync(
        path.join(worktree, "scripts/false-positive-enumerator-probe.ts"),
        'import fs from "node:fs";\nexport const entries = ["rust", "docs", "server", "packages"].flatMap(fs.readdirSync);\n',
      );
      writeFileSync(
        path.join(worktree, "scripts/surfaces/scripts-false-positive-enumerator-probe.surface.ts"),
        'import { falsePositiveScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";\nexport default falsePositiveScanSurface({ scannerPath: "scripts/false-positive-enumerator-probe.ts", rationale: "probe" });\n',
      );
      await expect(buildEvidenceScanSurfaceManifest(worktree)).rejects.toThrow(
        /FALSE-POSITIVE scanner scripts\/false-positive-enumerator-probe\.ts has [1-9][0-9]* call sites/u,
      );
    } finally {
      execFileSync("git", ["worktree", "remove", "--force", worktree], {
        cwd: repoRoot,
        stdio: "ignore",
      });
      rmSync(temporaryRoot, { recursive: true, force: true });
    }
  }, 60_000);

  it("rejects a direct enumeration beside the resolver and accepts the routed control", () => {
    expect(findUnroutedScannerCallSites("scripts/check.ts", "readdirSync(root);")).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/check.ts",
        'import { resolveScanSurfaceForScanner } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const evidenceScanSurface = resolveScanSurfaceForScanner(import.meta.url); evidenceScanSurface.readdirSync(root);',
      ),
    ).toEqual([]);
  });

  it("binds canonical lexical symbols while rejecting aliases, shadows, and look-alikes", () => {
    expect(
      findUnroutedScannerCallSites(
        "scripts/aliased.ts",
        'import { readdirSync as enumerate } from "node:fs"; enumerate(root);',
      ),
    ).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/computed.ts",
        'import * as fs from "node:fs"; fs["readdirSync"](root);',
      ),
    ).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/look-alike.ts",
        "const scanSurface = { readdirSync() { return []; } }; scanSurface.readdirSync(root);",
      ),
    ).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/ordinary.ts",
        "const collection = { read() { return []; } }; collection.read(root);",
      ),
    ).toEqual([]);
    expect(
      findUnroutedScannerCallSites(
        "scripts/forged-type.ts",
        "function scan(scanSurface: ReturnType<typeof resolveScanSurfaceForScanner>) { scanSurface.readdirSync(root); }",
      ),
    ).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/typed-control.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; function scan(surface: ReturnType<typeof resolveSurface>) { surface["readdirSync"](root); }',
      ),
    ).toEqual([]);
    expect(
      findUnroutedScannerCallSites(
        "scripts/fake-relative.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "./fake/scan-surface-manifest"; const surface = resolveSurface(import.meta.url); surface.readdirSync(root);',
      ),
    ).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/shadowed.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const surface = resolveSurface(import.meta.url); function scan(surface: any) { surface.readdirSync(root); } scan(surface);',
      ),
    ).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/structural-forgery.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; type Decoy = { resolver: typeof resolveSurface; readdirSync(root: string): string[] }; function scan(surface: Decoy) { surface.readdirSync(root); }',
      ),
    ).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/fake-package.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "@fake/scan-surface-manifest"; const surface = resolveSurface(import.meta.url); surface.readdirSync(root);',
      ),
    ).toHaveLength(1);
    expect(
      findUnroutedScannerCallSites(
        "scripts/factory-control.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; function makeSurface() { return resolveSurface(import.meta.url); } const surface = makeSurface(); surface.readdirSync(root);',
      ),
    ).toEqual([]);
    for (const [fixturePath, source] of [
      [
        "scripts/loop-resolver-shadow.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const surface = resolveSurface(import.meta.url); for (const resolveSurface of fakeFactories) { const local = resolveSurface(); local.readdirSync(root); }',
      ],
      [
        "scripts/loop-surface-shadow.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const surface = resolveSurface(import.meta.url); for (const surface of fakeSurfaces) { surface.readdirSync(root); }',
      ],
      [
        "scripts/catch-surface-shadow.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const surface = resolveSurface(import.meta.url); try { throw fakeSurface; } catch (surface) { surface.readdirSync(root); }',
      ],
      [
        "scripts/destructured-surface-shadow.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const surface = resolveSurface(import.meta.url); function scan({ surface }: { surface: any }) { surface.readdirSync(root); }',
      ],
      [
        "scripts/nested-array-shadow.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; const surface = resolveSurface(import.meta.url); const [{ surface: nestedSurface = surface }] = fakeSurfaces; nestedSurface.readdirSync(root);',
      ],
    ] as const) {
      expect(findUnroutedScannerCallSites(fixturePath, source), fixturePath).toHaveLength(1);
    }
    expect(
      findUnroutedScannerCallSites(
        "scripts/destructured-control.ts",
        'import { resolveScanSurfaceForScanner as resolveSurface } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest"; function scan({ input }: { input: string }) { const surface = resolveSurface(import.meta.url); surface.readdirSync(input); }',
      ),
    ).toEqual([]);
  });

  it("digest-binds the predicate behavior map and owner-bearing affected rules", () => {
    const baseline = scannerManifest();
    const rendered = renderEvidenceScanSurfaceManifest(baseline);
    expect(rendered).toContain('"predicateAuthority"');
    expect(rendered).toContain('"pathPlaneAuthority"');
    expect(
      renderEvidenceScanSurfaceManifest({
        ...baseline,
        predicateAuthority: { ...baseline.predicateAuthority!, sha256: "7".repeat(64) },
      }),
    ).not.toBe(rendered);
    expect(() =>
      renderEvidenceScanSurfaceManifest({
        ...baseline,
        pathPlaneAuthority: { ...baseline.pathPlaneAuthority!, rules: [] },
      }),
    ).toThrow(/rules must be non-empty/u);
    expect(() =>
      renderEvidenceScanSurfaceManifest({
        ...baseline,
        pathPlaneAuthority: {
          ...baseline.pathPlaneAuthority!,
          rules: [
            {
              ...baseline.pathPlaneAuthority!.rules[0]!,
              ownerModulePath: "not-a-module-label",
            },
          ],
        },
      }),
    ).toThrow(/non-module owner/u);
  }, 10_000);

  it("pins live authority bytes and rejects a stale predicate-dispatch digest", () => {
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const live = JSON.parse(
      readFileSync(path.join(repoRoot, "rust/evidence-scan-surfaces.json"), "utf8"),
    ) as EvidenceScanSurfaceManifestV0;
    const predicateSource = readFileSync(
      path.join(repoRoot, "packages/check-orchestrator/src/evidence/predicates/index.ts"),
      "utf8",
    );
    expect(live.predicateAuthority?.sha256).toBe(sha256Text(predicateSource));
    expect(live.pathPlaneAuthority?.rules).toEqual(AFFECTED_PATH_RULES);
    expect(evidenceScanSurfaceFreshnessDiagnostics(repoRoot, live)).toEqual([]);
    expect(
      evidenceScanSurfaceFreshnessDiagnostics(repoRoot, {
        ...live,
        predicateAuthority: { ...live.predicateAuthority!, sha256: "0".repeat(64) },
      }),
    ).toContain(
      "predicate dispatch digest is stale: packages/check-orchestrator/src/evidence/predicates/index.ts",
    );
  });

  it("keeps a coherent committed narrowing RED against the verified parent authority", () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-evidence-history-"));
    const manifestPath = path.join(root, "rust/evidence-scan-surfaces.json");
    const resolverPath = path.join(
      root,
      "packages/check-orchestrator/src/evidence/scan-surface.ts",
    );
    const surfaceModulePath = path.join(root, "scripts/surfaces/history.surface.ts");
    mkdirSync(path.dirname(manifestPath), { recursive: true });
    mkdirSync(path.dirname(resolverPath), { recursive: true });
    mkdirSync(path.dirname(surfaceModulePath), { recursive: true });
    mkdirSync(path.join(root, ".changeset"), { recursive: true });
    mkdirSync(path.join(root, "rust"), { recursive: true });
    writeFileSync(surfaceModulePath, "export default {};\n");
    writeFileSync(path.join(root, ".changeset/README.md"), "history control\n");
    writeFileSync(path.join(root, "rust/input.rs"), "// input\n");
    execFileSync("git", ["init", "-q"], { cwd: root });
    execFileSync("git", ["config", "user.name", "Evidence Test"], { cwd: root });
    execFileSync("git", ["config", "user.email", "evidence@example.invalid"], { cwd: root });
    const commitAuthority = (
      resolverSource: string,
      spec: ReturnType<typeof defineScanSurface>,
      message: string,
    ): string => {
      writeFileSync(resolverPath, resolverSource);
      writeFileSync(
        manifestPath,
        `${JSON.stringify({
          schemaVersion: "0",
          generatedBy: "pnpm omena-check evidence-surfaces --write",
          detector: { fileCount: 0, patternSha256: "0".repeat(64) },
          resolverSha256: sha256Text(resolverSource),
          predicateModules: {},
          scanners: [
            {
              scannerPath: "scripts/history.ts",
              disposition: "MIGRATED",
              surfaceModulePath: "scripts/surfaces/history.surface.ts",
              surfaceModuleSha256: sha256Text("export default {};\n"),
              spec,
              gateIds: [],
            },
          ],
        })}\n`,
      );
      execFileSync("git", ["add", "."], { cwd: root });
      execFileSync("git", ["commit", "-q", "-m", message], { cwd: root });
      return execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, encoding: "utf8" }).trim();
    };
    const oldSpec = defineScanSurface({
      scannerPath: "scripts/history.ts",
      mode: "workingTree",
      pathspecs: ["**"],
      includeUntracked: false,
      excludes: [],
    });
    const newSpec = defineScanSurface({
      scannerPath: "scripts/history.ts",
      mode: "workingTree",
      pathspecs: ["rust/**"],
      includeUntracked: false,
      excludes: [],
    });
    const oldAuthority = commitAuthority(
      "export const authority = 'old';\n",
      oldSpec,
      "old authority",
    );
    const candidate = commitAuthority(
      "export const authority = 'candidate';\n",
      newSpec,
      "candidate",
    );
    expect(candidate).not.toBe(oldAuthority);
    const resolvedAuthority = resolveEvidenceHistoricalAuthorityRef(root);
    expect(resolvedAuthority).toBe(oldAuthority);
    const oldManifest = loadCommittedEvidenceScanSurfaceManifest(root, resolvedAuthority);
    const newManifest = JSON.parse(
      readFileSync(manifestPath, "utf8"),
    ) as EvidenceScanSurfaceManifestV0;
    const oldRow = oldManifest?.scanners[0];
    const newRow = newManifest.scanners[0];
    expect(oldRow?.disposition).toBe("MIGRATED");
    expect(newRow?.disposition).toBe("MIGRATED");
    if (oldRow?.disposition !== "MIGRATED" || newRow?.disposition !== "MIGRATED") {
      throw new Error("history fixture lost its migrated rows");
    }
    expect(() => assertSurfaceNarrowingReason(root, oldRow.spec, newRow.spec)).toThrow(
      /first removed path \.changeset\/README\.md/u,
    );
  }, 10_000);

  it("keeps coherent predicate narrowing wired through the production manifest builder", async () => {
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const temporaryRoot = mkdtempSync(path.join(os.tmpdir(), "omena-production-narrowing-"));
    const worktree = path.join(temporaryRoot, "repo");
    execFileSync("git", ["worktree", "add", "--detach", worktree, "HEAD"], {
      cwd: repoRoot,
      stdio: "ignore",
    });
    try {
      symlinkSync(
        path.join(repoRoot, "node_modules"),
        path.join(temporaryRoot, "node_modules"),
        process.platform === "win32" ? "junction" : "dir",
      );
      await expect(buildEvidenceScanSurfaceManifest(worktree)).resolves.toBeDefined();
      const manifestPath = "rust/evidence-scan-surfaces.json";
      const manifestSource = readFileSync(path.join(worktree, manifestPath), "utf8");
      writeFileSync(path.join(worktree, manifestPath), `${manifestSource}\n`);
      execFileSync("git", ["add", manifestPath], { cwd: worktree });
      execFileSync(
        "git",
        [
          "-c",
          "user.name=Evidence Test",
          "-c",
          "user.email=evidence@example.invalid",
          "commit",
          "-q",
          "-m",
          "anchor evidence authority",
        ],
        { cwd: worktree },
      );
      const predicatePath = "packages/check-orchestrator/src/evidence/predicates/personal-docs.ts";
      const predicateSource = readFileSync(path.join(worktree, predicatePath), "utf8");
      expect(predicateSource).toContain('candidate === ".personal_docs"');
      writeFileSync(
        path.join(worktree, predicatePath),
        predicateSource.replace(
          'candidate === ".personal_docs"',
          'candidate === ".personal_docs" || candidate === "docs" || candidate.startsWith("docs/")',
        ),
      );
      execFileSync("git", ["add", predicatePath], { cwd: worktree });
      execFileSync(
        "git",
        [
          "-c",
          "user.name=Evidence Test",
          "-c",
          "user.email=evidence@example.invalid",
          "commit",
          "-q",
          "-m",
          "narrow evidence predicate",
        ],
        { cwd: worktree },
      );
      await expect(buildEvidenceScanSurfaceManifest(worktree)).rejects.toThrow(
        /narrowed without a new reason.*docs\//u,
      );
    } finally {
      execFileSync("git", ["worktree", "remove", "--force", worktree], {
        cwd: repoRoot,
        stdio: "ignore",
      });
      rmSync(temporaryRoot, { recursive: true, force: true });
    }
  }, 60_000);

  it("keeps a coherent committed predicate behavior narrowing RED until a new reason is present", async () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-predicate-history-"));
    const manifestPath = path.join(root, "rust/evidence-scan-surfaces.json");
    const resolverPath = path.join(
      root,
      "packages/check-orchestrator/src/evidence/scan-surface.ts",
    );
    const predicateAuthorityPath = path.join(
      root,
      "packages/check-orchestrator/src/evidence/predicates/index.ts",
    );
    const predicatePath = path.join(
      root,
      "packages/check-orchestrator/src/evidence/predicates/personal-docs.ts",
    );
    const surfaceModulePath = path.join(root, "scripts/surfaces/history.surface.ts");
    for (const target of [
      manifestPath,
      resolverPath,
      predicateAuthorityPath,
      predicatePath,
      surfaceModulePath,
    ]) {
      mkdirSync(path.dirname(target), { recursive: true });
    }
    mkdirSync(path.join(root, "docs"), { recursive: true });
    mkdirSync(path.join(root, "rust"), { recursive: true });
    writeFileSync(path.join(root, "docs/input.md"), "predicate control\n");
    writeFileSync(path.join(root, "rust/input.rs"), "// retained\n");
    const resolverSource = "export const authority = 'resolver';\n";
    const predicateAuthoritySource = "export const authority = 'predicates';\n";
    const surfaceSource = "export default {};\n";
    const oldPredicateSource =
      "const excludesPersonalDocs = () => false; export default excludesPersonalDocs;\n";
    const newPredicateSource =
      'const excludesPersonalDocs = (candidate) => candidate.startsWith("docs/"); export default excludesPersonalDocs;\n';
    writeFileSync(resolverPath, resolverSource);
    writeFileSync(predicateAuthorityPath, predicateAuthoritySource);
    writeFileSync(surfaceModulePath, surfaceSource);
    const spec = defineScanSurface({
      scannerPath: "scripts/history.ts",
      mode: "index",
      pathspecs: ["**"],
      includeUntracked: false,
      excludes: ["personal-docs"],
    });
    const manifestFor = (
      predicateSource: string,
      narrowingReason?: string,
    ): EvidenceScanSurfaceManifestV0 =>
      ({
        schemaVersion: "0",
        generatedBy: "pnpm omena-check evidence-surfaces --write",
        detector: { fileCount: 0, patternSha256: "0".repeat(64) },
        resolverSha256: sha256Text(resolverSource),
        predicateAuthority: {
          modulePath: "packages/check-orchestrator/src/evidence/predicates/index.ts",
          sha256: sha256Text(predicateAuthoritySource),
        },
        predicateModules: {
          "personal-docs": {
            modulePath: "packages/check-orchestrator/src/evidence/predicates/personal-docs.ts",
            sha256: sha256Text(predicateSource),
          },
        },
        scanners: [
          {
            scannerPath: "scripts/history.ts",
            disposition: "MIGRATED",
            surfaceModulePath: "scripts/surfaces/history.surface.ts",
            surfaceModuleSha256: sha256Text(surfaceSource),
            spec,
            gateIds: [],
            ...(narrowingReason ? { narrowingReason } : {}),
          },
        ],
      }) as EvidenceScanSurfaceManifestV0;

    execFileSync("git", ["init", "-q"], { cwd: root });
    execFileSync("git", ["config", "user.name", "Evidence Test"], { cwd: root });
    execFileSync("git", ["config", "user.email", "evidence@example.invalid"], { cwd: root });
    writeFileSync(predicatePath, oldPredicateSource);
    writeFileSync(manifestPath, `${JSON.stringify(manifestFor(oldPredicateSource))}\n`);
    execFileSync("git", ["add", "."], { cwd: root });
    execFileSync("git", ["commit", "-q", "-m", "old predicate authority"], { cwd: root });
    writeFileSync(predicatePath, newPredicateSource);
    const narrowedManifest = manifestFor(newPredicateSource);
    writeFileSync(manifestPath, `${JSON.stringify(narrowedManifest)}\n`);
    execFileSync("git", ["add", "."], { cwd: root });
    execFileSync("git", ["commit", "-q", "-m", "candidate predicate authority"], {
      cwd: root,
    });

    const historicalAuthority = resolveEvidenceHistoricalAuthorityRef(root);
    const oldManifest = loadCommittedEvidenceScanSurfaceManifest(root, historicalAuthority);
    expect(oldManifest).not.toBeNull();
    const imported = (await import(
      `data:text/javascript;base64,${Buffer.from(newPredicateSource).toString("base64")}`
    )) as { readonly default: (candidate: string) => boolean };
    const newPredicates = { "personal-docs": imported.default };
    await expect(
      assertHistoricalSurfaceNarrowing(
        root,
        historicalAuthority,
        oldManifest,
        narrowedManifest,
        newPredicates,
      ),
    ).rejects.toThrow(/first removed path docs\/input\.md/u);
    await expect(
      assertHistoricalSurfaceNarrowing(
        root,
        historicalAuthority,
        oldManifest,
        manifestFor(newPredicateSource, "exclude reviewed documentation inputs"),
        newPredicates,
      ),
    ).resolves.toBeUndefined();
    rmSync(root, { recursive: true, force: true });
  }, 10_000);

  it("pins every detector token and does not manufacture a scanner from ordinary source", () => {
    for (const token of [
      "ls-files",
      "readdirSync",
      "readdir(",
      "opendirSync",
      "globSync",
      "fast-glob",
      "globby",
      "trackedProductionSources",
    ]) {
      expect(SCANNER_DETECTION_PATTERN.test(token), token).toBe(true);
    }
    expect(analyzeScannerSource("scripts/plain.ts", "export const value = 1;").rawMatchCount).toBe(
      0,
    );
  });

  it("classifies comment-only matches as false-positive candidates and escalates only exec-family template residue", () => {
    const falsePositive = analyzeScannerSource(
      "scripts/comment-only.ts",
      "// a prose mention of globby must not invent an enumeration call\nexport const value = 1;",
    );
    expect(falsePositive.rawMatchCount).toBe(1);
    expect(falsePositive.callSites).toEqual([]);
    expect(falsePositive.tertiaryExecFamilySites).toEqual([]);

    const control = analyzeScannerSource(
      "scripts/control.ts",
      "console.log(`git ls-files is documented here`);",
    );
    expect(control.tertiaryExecFamilySites).toEqual([]);
    const residue = analyzeScannerSource("scripts/residue.ts", "execSync(`git ls-files ${root}`);");
    expect(residue.tertiaryExecFamilySites).toHaveLength(1);
  });

  it("indexes direct children within one snapshot and preserves recursive enumeration", () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-surface-tree-"));
    try {
      for (const file of [
        "z/mod.rs",
        "a.rs",
        "z/again/mod.rs",
        "z/other.rs",
        "zz/only.rs",
        "z/again/debug.txt",
      ]) {
        mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
        writeFileSync(path.join(root, file), "");
      }
      const surface = resolveScanSurface(
        defineScanSurface({
          scannerPath: "scripts/check.ts",
          mode: "workingTree",
          pathspecs: ["**/*.rs"],
          includeUntracked: false,
          excludes: [],
        }),
        { repoRoot: root },
      );
      const dir = path.join(root, "z");
      const direct = surface.readdirSync(dir, { withFileTypes: true });
      expect(direct.map((e) => [e.name, e.isDirectory(), e.isFile()])).toEqual([
        ["again", true, false],
        ["mod.rs", false, true],
        ["other.rs", false, true],
      ]);
      expect(surface.readdirSync(dir, { recursive: true })).toEqual([
        "again",
        "again/mod.rs",
        "mod.rs",
        "other.rs",
      ]);
      writeFileSync(path.join(dir, "late.rs"), "");
      expect(surface.readdirSync(root)).toEqual(["a.rs", "z", "zz"]);
      expect(surface.readdirSync(dir)).toEqual(["again", "mod.rs", "other.rs"]);
      expect(surface.readdirSync(path.join(root, "zz"))).toEqual(["only.rs"]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("keeps index and working-tree dialects distinct and refuses outside-root enumeration", () => {
    expect(() =>
      defineScanSurface({
        scannerPath: "scripts/check.ts",
        mode: "workingTree",
        pathspecs: [":(glob)rust/**/*.rs"],
        includeUntracked: false,
        excludes: [],
      }),
    ).toThrow(/cannot use git magic/u);
    expect(() =>
      defineScanSurface({
        scannerPath: "scripts/check.ts",
        mode: "workingTree",
        pathspecs: ["rust/**"],
        includeUntracked: true,
        excludes: [],
      }),
    ).toThrow(/cannot set includeUntracked/u);

    const root = mkdtempSync(path.join(os.tmpdir(), "omena-surface-root-"));
    mkdirSync(path.join(root, "rust"), { recursive: true });
    writeFileSync(path.join(root, "rust/input.rs"), "");
    const surface = resolveScanSurface(
      defineScanSurface({
        scannerPath: "scripts/check.ts",
        mode: "workingTree",
        pathspecs: ["rust/**"],
        includeUntracked: false,
        excludes: [],
      }),
      { repoRoot: root },
    );
    expect(surface.paths).toEqual(["rust/input.rs"]);
    expect(() => surface.readdirSync(os.tmpdir())).toThrow(/outside repoRoot/u);
    const magic = defineScanSurface({
      scannerPath: "scripts/check.ts",
      mode: "index",
      pathspecs: [":(glob)rust/crates/**/*.rs"],
      includeUntracked: false,
      excludes: [],
    });
    expect(scanSurfaceMatchesPath(magic, "rust/crates/top.rs")).toBe(true);
    expect(scanSurfaceMatchesPath(magic, "rust/crates/pkg/src/lib.rs")).toBe(true);
  });

  it("requires a reason for a real narrowing and accepts the same narrowing with a reason", () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-surface-narrowing-"));
    mkdirSync(path.join(root, "rust"), { recursive: true });
    mkdirSync(path.join(root, "docs"), { recursive: true });
    writeFileSync(path.join(root, "rust/input.rs"), "");
    writeFileSync(path.join(root, "docs/input.md"), "");
    const oldSpec = defineScanSurface({
      scannerPath: "scripts/check.ts",
      mode: "workingTree",
      pathspecs: ["**"],
      includeUntracked: false,
      excludes: [],
    });
    const newSpec = defineScanSurface({
      scannerPath: "scripts/check.ts",
      mode: "workingTree",
      pathspecs: ["rust/**"],
      includeUntracked: false,
      excludes: [],
    });
    expect(() => assertSurfaceNarrowingReason(root, oldSpec, newSpec)).toThrow(
      /narrowed without a reason/u,
    );
    expect(() =>
      assertSurfaceNarrowingReason(root, oldSpec, newSpec, "scanner reads Rust only"),
    ).not.toThrow();
  });
});

describe("writer registry portability", () => {
  it.each([
    'spawnSync("git", ["fetch", "origin"]);',
    'execFileSync("git", ["clone", repository, checkout]);',
    'childProcess.spawn("git", ["fetch", "--no-tags", "origin"]);',
    'run("git", ["-C", checkout, "fetch", "--depth", "1", "origin", pin]);',
    'runChecked("checkout corpus", "git", ["clone", repository, checkout]);',
    'runGit(["clone", "--filter=blob:none", repository, checkout], root);',
    'git(["-c", "protocol.version=2", "fetch", "origin"]);',
    'import { spawnSync as launch } from "node:child_process"; launch("git", ["fetch", "origin"]);',
  ])("recognizes a git checkout command: %s", (source) => {
    expect(detectNotPreviewableInputSeedsForSource("scripts/checkout.ts", source)).toContainEqual(
      expect.objectContaining({ kind: "network-or-external-checkout" }),
    );
  });

  it.each([
    'const methods = new Set(["as_path", "clone", "join"]);',
    'initialize(() => new Set(["clone", "fetch"]));',
    'register({ method: "clone", operation: "fetch" });',
    'console.log("git", ["clone", "fetch"]);',
    'spawnSync("node", ["clone", "fetch"]);',
    'run("git", ["log", "--grep", "clone"]);',
    'runGit(["-C", "clone", "status"], root);',
    'run("git", ["status"], { label: "fetch" });',
    'run("git", chooseArguments({ label: "clone" }));',
  ])("keeps ordinary checkout words previewable: %s", (source) => {
    expect(
      detectNotPreviewableInputSeedsForSource("scripts/local.ts", source).map((row) => row.kind),
    ).not.toContain("network-or-external-checkout");
  });

  it("keeps the filesystem method vocabulary previewable", () => {
    const sourcePath = "scripts/check-rust-omena-write-safety.ts";
    const source = readFileSync(path.resolve(import.meta.dirname, "../../..", sourcePath), "utf8");
    expect(detectNotPreviewableInputSeedsForSource(sourcePath, source)).not.toContainEqual(
      expect.objectContaining({ kind: "network-or-external-checkout" }),
    );
  });

  it("retains environment coverage when a dynamic input is replaced by a named gate switch", () => {
    for (const access of [
      "process.env.OMENA_CUSTOM_PROPERTY_SKIP_MUTATIONS",
      'process.env["OMENA_CUSTOM_PROPERTY_INCLUDE_MUTATIONS"]',
      "process.env[key]",
      "const env=process.env; check(env.OMENA_BACKEND)",
      "const { OMENA_EXECUTION_PARTITION: shard } = process.env",
      "process.env.OMENA_BINARY_PATH",
      "process['env'].OMENA_BACKEND",
      "const {env: config} = process; read(config.OMENA_WASM_PATH)",
      "const { OMIT, ...rest }=process.env; change(rest)",
      "const {OMENA_COVERAGE}=process.env",
    ]) {
      expect(detectNotPreviewableInputSeedsForSource("scripts/check.ts", access)).toContainEqual(
        expect.objectContaining({ kind: "environment" }),
      );
    }
    expect(
      detectNotPreviewableInputSeedsForSource("scripts/check.ts", "process.env.NO_COLOR"),
    ).toEqual([]);
  });

  it("derives every detectable non-previewable class from source markers", () => {
    const detected = detectNotPreviewableInputSeedsForSource(
      "scripts/check-rust-omena-diff-test-derived-inputs.ts",
      [
        'const reviewAfter = "2099-01-01";',
        'const environmentKey = "OMENA_TEST_INPUT"; const injected = process.env[environmentKey];',
        'run("git", ["rev-list", "--count", "HEAD"]);',
        "const beforeInputDigests = digestInputs();",
        "const afterInputDigests = digestInputs();",
        'run("git", ["fetch", "origin"]);',
        'const binary = readArg("--omena-bin") ?? process.env.OMENA_LINT_CENSUS_BINARY;',
      ].join("\n"),
    );
    expect(detected.map((entry) => entry.kind).toSorted()).toEqual([
      "built-binary",
      "calendar-time",
      "concurrent-worktree",
      "environment",
      "git-history",
      "network-or-external-checkout",
    ]);
    expect(detectNotPreviewableInputSeedsForSource("scripts/plain.ts", "const value = 1;")).toEqual(
      [],
    );
    expect(
      detectNotPreviewableInputSeedsForSource(
        "scripts/external.ts",
        'const root = readArgument("--wpt-root");',
      ),
    ).toEqual([
      expect.objectContaining({
        kind: "network-or-external-checkout",
        ownerId: "scripts/external.ts",
      }),
    ]);
  });

  it("adds a toolchain marker when a writer gains a formatter call", () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-formatter-input-"));
    const scriptsDir = path.join(root, "scripts");
    mkdirSync(scriptsDir, { recursive: true });
    const writerPath = "scripts/writer.ts";
    const helperPath = "scripts/formatter-helper.ts";
    writeFileSync(path.join(root, writerPath), 'writeFileSync("rust/output.json", "{}\\n");\n');
    writeFileSync(
      path.join(root, helperPath),
      'import { format } from "oxfmt"; export async function formatOutput(value: string) { return format(value, "output.json"); }\n',
    );
    const repositoryPaths = new Set([writerPath, helperPath]);
    expect(detectFormatterInvokingModules(root, [writerPath], repositoryPaths)).toEqual([]);
    writeFileSync(
      path.join(root, writerPath),
      'import { formatOutput } from "./formatter-helper"; await formatOutput("{}\\n");\n',
    );
    expect(detectFormatterInvokingModules(root, [writerPath], repositoryPaths)).toEqual([
      helperPath,
    ]);
    rmSync(root, { recursive: true, force: true });
  });

  it("discovers a tracked nested-only JSON writer without a root artifact seed", () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-nested-writer-"));
    const scriptPath = path.join(root, "scripts/write-nested.ts");
    const importedPathModule = path.join(root, "scripts/nested-output.ts");
    const importedWriterPath = path.join(root, "scripts/write-imported.ts");
    const artifactPath = path.join(root, "rust/crates/example/nested-census.json");
    const textArtifactPath = path.join(root, "rust/crates/example/nested-evidence.txt");
    const farmManifestPath = path.join(
      root,
      "rust/crates/omena-diff-test/oss-corpus-farm/manifest.json",
    );
    const wptSelectionsPath = path.join(
      root,
      "rust/crates/omena-diff-test/wpt-corpus/selections.json",
    );
    mkdirSync(path.dirname(scriptPath), { recursive: true });
    mkdirSync(path.dirname(artifactPath), { recursive: true });
    mkdirSync(path.dirname(farmManifestPath), { recursive: true });
    mkdirSync(path.dirname(wptSelectionsPath), { recursive: true });
    writeFileSync(
      path.join(root, "rust/omena-published-crate-surface-register.json"),
      '{"rows":[]}\n',
    );
    writeFileSync(farmManifestPath, '{"lintCensus":{"reportPath":"lint-census-report.json"}}\n');
    writeFileSync(wptSelectionsPath, '{"chunkPath":"seed.json","advisoryChunks":[]}\n');
    writeFileSync(artifactPath, '{"schemaVersion":"0"}\n');
    writeFileSync(textArtifactPath, "evidence\n");
    writeFileSync(
      scriptPath,
      'import { writeFileSync } from "node:fs"; import path from "node:path"; const output = path.join(process.cwd(), "rust", "crates", "example", "nested-census.json"); writeFileSync(output, "{}\\n");\n',
    );
    writeFileSync(
      importedPathModule,
      'export const NESTED_OUTPUT = "rust/crates/example/nested-evidence.txt";\n',
    );
    writeFileSync(
      importedWriterPath,
      'import { writeFileSync } from "node:fs"; import path from "node:path"; import { NESTED_OUTPUT } from "./nested-output"; const output = path.join(process.cwd(), NESTED_OUTPUT); writeFileSync(output, "evidence\\n");\n',
    );
    execFileSync("git", ["init", "-q"], { cwd: root });
    execFileSync("git", ["add", "."], { cwd: root });
    expect(discoverEvidenceArtifactPaths(root)).toContain("rust/crates/example/nested-census.json");
    expect(discoverEvidenceArtifactPaths(root)).toContain(
      "rust/crates/example/nested-evidence.txt",
    );
    writeFileSync(
      scriptPath,
      'import path from "node:path"; const output = path.join(process.cwd(), "rust", "crates", "example", "nested-census.json"); process.stdout.write(output);\n',
    );
    expect(discoverEvidenceArtifactPaths(root)).not.toContain(
      "rust/crates/example/nested-census.json",
    );
    writeFileSync(
      importedWriterPath,
      'import { NESTED_OUTPUT } from "./nested-output"; process.stdout.write(NESTED_OUTPUT);\n',
    );
    expect(discoverEvidenceArtifactPaths(root)).not.toContain(
      "rust/crates/example/nested-evidence.txt",
    );
    rmSync(root, { recursive: true, force: true });
  });

  it("derives a manifest-owned writer output from committed data", () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-manifest-writer-"));
    const manifestPath = "rust/farm/manifest.json";
    const registerPath = "rust/register.json";
    mkdirSync(path.join(root, "rust/farm"), { recursive: true });
    const declaration = {
      commandId: "manifest-writer",
      writeCommand: ["node", "writer.mjs", "--write"],
      writerScripts: ["writer.mjs"],
      outputPaths: [],
      manifestOutputPaths: [
        {
          manifestPath,
          propertyPath: ["census", "reportPath"],
          baseDirectory: "rust/farm",
          writeExpression: "reportPath",
        },
      ],
    } as const;
    try {
      writeFileSync(path.join(root, manifestPath), '{"census":{"reportPath":"first.json"}}\n');
      expect(resolveEvidenceWriterCommandOutputPaths(root, declaration)).toEqual([
        "rust/farm/first.json",
      ]);
      writeFileSync(path.join(root, manifestPath), '{"census":{"reportPath":"second.json"}}\n');
      expect(resolveEvidenceWriterCommandOutputPaths(root, declaration)).toEqual([
        "rust/farm/second.json",
      ]);
      writeFileSync(path.join(root, manifestPath), '{"census":{}}\n');
      expect(() => resolveEvidenceWriterCommandOutputPaths(root, declaration)).toThrow(
        /manifest output property is absent/u,
      );
      const registerDeclaration = {
        commandId: "register-writer",
        writeCommand: ["node", "writer.mjs", "--write-snapshots"],
        writerScripts: ["writer.mjs"],
        outputPaths: [],
        manifestOutputPaths: [
          {
            manifestPath: registerPath,
            recordCollectionPath: ["rows"],
            recordOutputProperty: "snapshot",
            recordFilter: { property: "disposition", equals: "snapshotGated" },
            baseDirectory: ".",
            writeExpression: "snapshotPath",
          },
        ],
      } as const;
      writeFileSync(
        path.join(root, registerPath),
        `${JSON.stringify({
          rows: [
            { disposition: "snapshotGated", snapshot: "rust/first.txt" },
            { disposition: "trainSemverOnly" },
          ],
        })}\n`,
      );
      expect(resolveEvidenceWriterCommandOutputPaths(root, registerDeclaration)).toEqual([
        "rust/first.txt",
      ]);
      writeFileSync(
        path.join(root, registerPath),
        `${JSON.stringify({
          rows: [
            { disposition: "snapshotGated", snapshot: "rust/first.txt" },
            { disposition: "snapshotGated", snapshot: "rust/data-only-probe.txt" },
          ],
        })}\n`,
      );
      expect(resolveEvidenceWriterCommandOutputPaths(root, registerDeclaration)).toEqual([
        "rust/data-only-probe.txt",
        "rust/first.txt",
      ]);
      writeFileSync(
        path.join(root, registerPath),
        `${JSON.stringify({ rows: [{ disposition: "snapshotGated" }] })}\n`,
      );
      expect(() => resolveEvidenceWriterCommandOutputPaths(root, registerDeclaration)).toThrow(
        /record output is absent/u,
      );
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("moves both WPT chunk rows when committed selection data changes", () => {
    const fixture = createDetachedFixtureWorktree("omena-wpt-writer-row-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const baseline = runEvidenceWriterFixtureCommand(fixture.worktree, "--check");
      expect(baseline.status, `${baseline.stdout}\n${baseline.stderr}`).toBe(0);
      const selectionsPath = path.join(
        fixture.worktree,
        "rust/crates/omena-diff-test/wpt-corpus/selections.json",
      );
      const selections = JSON.parse(readFileSync(selectionsPath, "utf8")) as {
        chunkPath: string;
        advisoryChunks: readonly { chunkPath: string }[];
      };
      const oldOutputPath = path.posix.join(
        "rust/crates/omena-diff-test/wpt-corpus",
        selections.chunkPath,
      );
      selections.chunkPath = "css-values-authority-probe.json";
      const newOutputPath = path.posix.join(
        "rust/crates/omena-diff-test/wpt-corpus",
        selections.chunkPath,
      );
      const advisoryOutputPath = path.posix.join(
        "rust/crates/omena-diff-test/wpt-corpus",
        selections.advisoryChunks[0]!.chunkPath,
      );
      writeFileSync(selectionsPath, `${JSON.stringify(selections, null, 2)}\n`);

      const red = runEvidenceWriterFixtureCommand(fixture.worktree, "--check");
      expect(red.status).not.toBe(0);
      expect(red.stderr).toContain("evidence writer registry is out of date");
      const write = runEvidenceWriterFixtureCommand(fixture.worktree, "--write");
      expect(write.status, `${write.stdout}\n${write.stderr}`).toBe(0);
      const registry = JSON.parse(
        readFileSync(path.join(fixture.worktree, EVIDENCE_WRITER_REGISTRY_PATH), "utf8"),
      ) as EvidenceWriterRegistryV0;
      expect(registry.artifacts.map((row) => row.artifactPath)).toContain(newOutputPath);
      expect(registry.artifacts.map((row) => row.artifactPath)).toContain(advisoryOutputPath);
      expect(registry.artifacts.map((row) => row.artifactPath)).not.toContain(oldOutputPath);
      expect(registry.artifacts.find((row) => row.artifactPath === newOutputPath)).toMatchObject({
        classification: "W1",
        writerScripts: ["scripts/generate-rust-omena-diff-test-wpt-corpus.ts"],
      });
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 120_000);

  it("refuses an unresolved write site without mutating an existing root row", () => {
    const fixture = createDetachedFixtureWorktree("omena-writer-attribution-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const registryPath = path.join(fixture.worktree, EVIDENCE_WRITER_REGISTRY_PATH);
      const registerPath = "rust/omena-published-crate-surface-register.json";
      const registryBefore = JSON.parse(
        readFileSync(registryPath, "utf8"),
      ) as EvidenceWriterRegistryV0;
      const registerRowBefore = registryBefore.artifacts.find(
        (row) => row.artifactPath === registerPath,
      );
      const register = JSON.parse(
        readFileSync(path.join(fixture.worktree, registerPath), "utf8"),
      ) as {
        rows: readonly { disposition: string; crate: string }[];
      };
      const probeCrate = register.rows.find((row) => row.disposition === "snapshotGated")!.crate;
      const probeOutput = `rust/crates/${probeCrate}/tests/snapshots/r4lc-probe.txt`;
      const writerPath = "scripts/check-rust-omena-literal-evidence-census.ts";
      const absoluteWriterPath = path.join(fixture.worktree, writerPath);
      const source = readFileSync(absoluteWriterPath, "utf8");
      const serializedLine = "const serialized = `${JSON.stringify(census, null, 2)}\\n`;";
      const insertion = [
        'const registerProbe = JSON.parse(fs.readFileSync(path.join(repoRoot, "rust/omena-published-crate-surface-register.json"), "utf8")) as { rows: { disposition: string; crate: string }[] };',
        'const probeCrate = registerProbe.rows.find((row) => row.disposition === "snapshotGated")!.crate;',
        "fs.writeFileSync(path.join(repoRoot, `rust/crates/${probeCrate}/tests/snapshots/r4lc-probe.txt`), serialized);",
      ].join("\n");
      writeFileSync(
        absoluteWriterPath,
        source.replace(serializedLine, `${serializedLine}\n${insertion}`),
      );

      const firstRed = runEvidenceWriterFixtureCommand(fixture.worktree, "--check");
      expect(firstRed.status).not.toBe(0);
      execFileSync(process.execPath, ["--import", "tsx", `./${writerPath}`, "--write"], {
        cwd: fixture.worktree,
        stdio: "ignore",
      });
      expect(existsSync(path.join(fixture.worktree, probeOutput))).toBe(true);
      execFileSync("git", ["add", "--", probeOutput], {
        cwd: fixture.worktree,
        stdio: "ignore",
      });
      const writeRed = runEvidenceWriterFixtureCommand(fixture.worktree, "--write");
      expect(writeRed.status).not.toBe(0);
      expect(writeRed.stderr).toContain(
        "decrease-only evidence writer census refuses a new non-literal write site",
      );
      const registryAfter = JSON.parse(
        readFileSync(registryPath, "utf8"),
      ) as EvidenceWriterRegistryV0;
      expect(registryAfter.artifacts.find((row) => row.artifactPath === registerPath)).toEqual(
        registerRowBefore,
      );
      expect(registryAfter.artifacts.some((row) => row.artifactPath === probeOutput)).toBe(false);
      const terminalRed = runEvidenceWriterFixtureCommand(fixture.worktree, "--check");
      expect(terminalRed.status).not.toBe(0);
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 120_000);

  it("rejects both cross-command and read-only false output declarations", () => {
    const fixture = createDetachedFixtureWorktree("omena-writer-declaration-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const authorityPath = path.join(fixture.worktree, EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH);
      const source = readFileSync(authorityPath, "utf8");
      const marker =
        'outputPaths: ["rust/crates/omena-diff-test/oss-corpus-farm/ranked-set-loss-census.json"],';
      for (const [mode, plantedOutput] of [
        ["--check", "rust/crates/omena-diff-test/oss-corpus-farm/report.json"],
        ["--write", "rust/crates/omena-diff-test/oss-corpus-farm/lint-census-policy.json"],
      ] as const) {
        writeFileSync(
          authorityPath,
          source.replace(
            marker,
            `outputPaths: [\n      "rust/crates/omena-diff-test/oss-corpus-farm/ranked-set-loss-census.json",\n      "${plantedOutput}",\n    ],`,
          ),
        );
        const red = runEvidenceWriterFixtureCommand(fixture.worktree, mode);
        expect(red.status).not.toBe(0);
        expect(red.stderr).toContain(`external-corpus-lint-census:${plantedOutput}`);
      }
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 120_000);

  it("binds every explicit write witness to its own declared output path", () => {
    const fixture = createDetachedFixtureWorktree("omena-writer-witness-binding-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const authorityPath = path.join(fixture.worktree, EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH);
      const source = readFileSync(authorityPath, "utf8");
      const lintOutputMarker =
        'outputPaths: ["rust/crates/omena-diff-test/oss-corpus-farm/ranked-set-loss-census.json"],';
      const lintWitnessMarker = `${lintOutputMarker}\n    outputWriteWitnesses: [`;
      const plantedOutput = "rust/crates/omena-diff-test/oss-corpus-farm/lint-census-policy.json";
      const plantBPrime = source.replace(
        lintWitnessMarker,
        `outputPaths: [\n      "rust/crates/omena-diff-test/oss-corpus-farm/ranked-set-loss-census.json",\n      "${plantedOutput}",\n    ],\n    outputWriteWitnesses: [\n      {\n        outputPaths: ["${plantedOutput}"],\n        writerScript: "scripts/oss-corpus-farm.ts",\n        writeExpression: "baselinePath",\n      },`,
      );
      expect(plantBPrime).not.toBe(source);

      const baselineStart = source.indexOf('  {\n    commandId: "external-corpus-baseline"');
      const baselineEnd = source.indexOf(
        '\n  {\n    commandId: "external-corpus-lint-census"',
        baselineStart,
      );
      expect(baselineStart).toBeGreaterThanOrEqual(0);
      expect(baselineEnd).toBeGreaterThan(baselineStart);
      const baselineDeclaration = source.slice(baselineStart, baselineEnd);
      const swappedDeclaration = baselineDeclaration
        .replace('writeExpression: "baselinePath"', 'writeExpression: "__swap__"')
        .replace('writeExpression: "reportPath"', 'writeExpression: "baselinePath"')
        .replace('writeExpression: "__swap__"', 'writeExpression: "reportPath"');
      expect(swappedDeclaration).not.toBe(baselineDeclaration);
      const witnessSwap = `${source.slice(0, baselineStart)}${swappedDeclaration}${source.slice(baselineEnd)}`;

      for (const [label, plantedSource] of [
        ["plant-b-prime", plantBPrime],
        ["witness-swap", witnessSwap],
      ] as const) {
        for (const mode of ["--check", "--write"] as const) {
          writeFileSync(authorityPath, plantedSource);
          const red = runEvidenceWriterFixtureCommand(fixture.worktree, mode);
          expect(red.status, `${label} ${mode}\n${red.stdout}\n${red.stderr}`).not.toBe(0);
          expect(red.stderr).toContain(
            "evidence writer output witness does not resolve to its declared output",
          );
        }
      }
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 180_000);

  it("rejects an unresolved documentation witness plant by command and output identity", () => {
    const fixture = createDetachedFixtureWorktree("omena-unresolved-witness-docs-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const authorityPath = path.join(fixture.worktree, EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH);
      const source = readFileSync(authorityPath, "utf8");
      const plantedOutput = "rust/crates/omena-diff-test/oss-corpus-farm/lint-census-policy.json";
      const plantedSource = rewriteEvidenceWriterCommandDeclaration(
        source,
        "documentation-reference-surface",
        (declaration) => {
          const withDeclaredOutput = declaration.replace(
            '    outputPaths: [\n      "docs/reference/README.md",',
            `    outputPaths: [\n      "${plantedOutput}",\n      "docs/reference/README.md",`,
          );
          return withDeclaredOutput.replace(
            '        outputPaths: [\n          "docs/reference/README.md",',
            `        outputPaths: [\n          "${plantedOutput}",\n          "docs/reference/README.md",`,
          );
        },
      );
      writeFileSync(authorityPath, plantedSource);

      const red = runEvidenceWriterFixtureCommand(fixture.worktree, "--write");
      expect(red.status, `${red.stdout}\n${red.stderr}`).not.toBe(0);
      expect(red.stderr).toContain(
        `unresolved evidence writer output witness is not in the committed ledger: documentation-reference-surface:${plantedOutput}`,
      );
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 120_000);

  it("refuses official adoption of a new unresolved witness ledger identity", () => {
    const fixture = createDetachedFixtureWorktree("omena-unresolved-witness-ledger-growth-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const authorityPath = path.join(fixture.worktree, EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH);
      const source = readFileSync(authorityPath, "utf8");
      const plantedOutput = "rust/crates/omena-diff-test/oss-corpus-farm/lint-census-policy.json";
      const withPlantedWitness = rewriteEvidenceWriterCommandDeclaration(
        source,
        "documentation-reference-surface",
        (declaration) => {
          const withDeclaredOutput = declaration.replace(
            '    outputPaths: [\n      "docs/reference/README.md",',
            `    outputPaths: [\n      "${plantedOutput}",\n      "docs/reference/README.md",`,
          );
          return withDeclaredOutput.replace(
            '        outputPaths: [\n          "docs/reference/README.md",',
            `        outputPaths: [\n          "${plantedOutput}",\n          "docs/reference/README.md",`,
          );
        },
      );
      const nextLedgerMarker = '  {\n    commandId: "evidence-scan-surfaces",';
      const plantedSource = withPlantedWitness.replace(
        nextLedgerMarker,
        `  {\n    commandId: "documentation-reference-surface",\n    outputPath: "${plantedOutput}",\n    reason: "official ledger growth mutation probe",\n  },\n${nextLedgerMarker}`,
      );
      expect(plantedSource).not.toBe(withPlantedWitness);
      writeFileSync(authorityPath, plantedSource);

      const red = runEvidenceWriterFixtureCommand(fixture.worktree, "--write");
      expect(red.status, `${red.stdout}\n${red.stderr}`).not.toBe(0);
      expect(red.stderr).toContain(
        `decrease-only unresolved evidence writer witness ledger refuses a new entry: documentation-reference-surface:${plantedOutput}`,
      );
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 120_000);

  it("rejects the same unresolved witness plant under a second command", () => {
    const fixture = createDetachedFixtureWorktree("omena-unresolved-witness-second-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const authorityPath = path.join(fixture.worktree, EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH);
      const source = readFileSync(authorityPath, "utf8");
      const plantedOutput = "rust/crates/omena-diff-test/oss-corpus-farm/lint-census-policy.json";
      const plantedSource = rewriteEvidenceWriterCommandDeclaration(
        source,
        "transform-target-compatibility",
        (declaration) => {
          const withDeclaredOutput = declaration.replace(
            '    outputPaths: [\n      "rust/crates/omena-transform-target/data/browser-thresholds.toml",',
            `    outputPaths: [\n      "${plantedOutput}",\n      "rust/crates/omena-transform-target/data/browser-thresholds.toml",`,
          );
          return withDeclaredOutput.replace(
            '        outputPaths: [\n          "rust/crates/omena-transform-target/data/browser-thresholds.toml",',
            `        outputPaths: [\n          "${plantedOutput}",\n          "rust/crates/omena-transform-target/data/browser-thresholds.toml",`,
          );
        },
      );
      writeFileSync(authorityPath, plantedSource);

      const red = runEvidenceWriterFixtureCommand(fixture.worktree, "--write");
      expect(red.status, `${red.stdout}\n${red.stderr}`).not.toBe(0);
      expect(red.stderr).toContain(
        `unresolved evidence writer output witness is not in the committed ledger: transform-target-compatibility:${plantedOutput}`,
      );
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 120_000);

  it("rejects a count-preserving unresolved witness identity swap", () => {
    const fixture = createDetachedFixtureWorktree("omena-unresolved-witness-swap-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const authorityPath = path.join(fixture.worktree, EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH);
      const source = readFileSync(authorityPath, "utf8");
      const removedOutput = "docs/sdk.md";
      const plantedOutput = "rust/crates/omena-diff-test/oss-corpus-farm/lint-census-policy.json";
      const plantedSource = rewriteEvidenceWriterCommandDeclaration(
        source,
        "documentation-reference-surface",
        (declaration) => declaration.replaceAll(`"${removedOutput}"`, `"${plantedOutput}"`),
      );
      writeFileSync(authorityPath, plantedSource);

      const red = runEvidenceWriterFixtureCommand(fixture.worktree, "--write");
      expect(red.status, `${red.stdout}\n${red.stderr}`).not.toBe(0);
      expect(red.stderr).toContain(
        `unresolved evidence writer output witness is not in the committed ledger: documentation-reference-surface:${plantedOutput}`,
      );
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 120_000);

  it("path-binds the current witness corpus including the two-literal query ternary", () => {
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const coverage = assertEvidenceWriterDeclarationWriteWitnessCoverage(repoRoot);
    expect(coverage.witnessedOutputs).toHaveLength(27);
    expect(coverage.staticallyBoundWitnessOutputs).toHaveLength(8);
    expect(coverage.unresolvedWitnessOutputs).toHaveLength(19);
    expect(
      coverage.staticallyBoundWitnessOutputs.length + coverage.unresolvedWitnessOutputs.length,
    ).toBe(coverage.witnessedOutputs.length);
    expect(coverage.staticallyBoundWitnessOutputs).toEqual(
      expect.arrayContaining([
        "query-public-surface:rust/crates/omena-query/tests/snapshots/public-api.txt",
        "query-public-surface-all-features:rust/crates/omena-query/tests/snapshots/public-api-all-features.txt",
        "query-public-surface-all-features:rust/crates/omena-query/tests/snapshots/wildcard-reexport-baseline.json",
      ]),
    );
    expect(coverage.unresolvedWitnessOutputs).toEqual([
      "documentation-reference-surface:docs/reference/README.md",
      "documentation-reference-surface:docs/reference/cli.md",
      "documentation-reference-surface:docs/reference/configuration.md",
      "documentation-reference-surface:docs/reference/editor-settings.md",
      "documentation-reference-surface:docs/reference/lsp-capabilities.md",
      "documentation-reference-surface:docs/reference/personas.md",
      "documentation-reference-surface:docs/sdk.md",
      "documentation-reference-surface:docs/vscode-extension.md",
      "documentation-reference-surface:rust/crates/omena-cli/README.md",
      "evidence-scan-surfaces:rust/evidence-scan-surfaces.json",
      "evidence-writer-registry:rust/evidence-writer-nonliteral-write-census.json",
      "evidence-writer-registry:rust/evidence-writer-registry.json",
      "orchestrator-ci-workflow-registry:packages/check-orchestrator/ci-workflow.json",
      "orchestrator-ci-workflow:.github/workflows/ci.yml",
      "orchestrator-cost-ledger:packages/check-orchestrator/ci-cost-ledger.json",
      "orchestrator-inventory:packages/check-orchestrator/CHECKS.md",
      "transform-target-compatibility:rust/crates/omena-transform-target/data/browser-thresholds.toml",
      "transform-target-compatibility:rust/crates/omena-transform-target/data/native-stage2-coverage.json",
      "transform-target-compatibility:rust/crates/omena-transform-target/data/pass-feature-bindings.toml",
    ]);
    expect(
      EVIDENCE_UNRESOLVED_WRITE_WITNESS_LEDGER.every((entry) => entry.reason.trim().length > 0),
    ).toBe(true);
  }, 30_000);

  it("ratchets unresolved witness identities rather than their total count", () => {
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const census = JSON.parse(
      readFileSync(
        path.join(repoRoot, "rust/evidence-writer-nonliteral-write-census.json"),
        "utf8",
      ),
    ) as EvidenceWriterNonLiteralWriteCensusV0;
    const next = structuredClone(census) as unknown as {
      unresolvedWitnessOutputs: Array<{
        commandId: string;
        outputPath: string;
        reason: string;
      }>;
    };
    next.unresolvedWitnessOutputs = [
      ...next.unresolvedWitnessOutputs.filter(
        (entry) =>
          !(
            entry.commandId === "documentation-reference-surface" &&
            entry.outputPath === "docs/sdk.md"
          ),
      ),
      {
        commandId: "documentation-reference-surface",
        outputPath: "rust/crates/omena-diff-test/oss-corpus-farm/lint-census-policy.json",
        reason: "identity-preserving-count mutation probe",
      },
    ].toSorted((left, right) => {
      const leftKey = `${left.commandId}\0${left.outputPath}`;
      const rightKey = `${right.commandId}\0${right.outputPath}`;
      return leftKey < rightKey ? -1 : leftKey > rightKey ? 1 : 0;
    });

    expect(() =>
      assertEvidenceWriterNonLiteralWriteCensusDecreaseOnly(
        census,
        next as unknown as EvidenceWriterNonLiteralWriteCensusV0,
      ),
    ).toThrow(/decrease-only unresolved evidence writer witness ledger refuses a new entry/u);
  });

  it("names every unstable field in the measured W2 output justification", () => {
    const justification = EVIDENCE_WRITER_OUTPUT_JUSTIFICATIONS.find(
      (entry) => entry.kind === "runtime-variable-output",
    );
    expect(justification).toMatchObject({
      outputPath: "rust/crates/omena-benchmarks/baselines/wpt-case-count-baseline-v0.json",
      writerScript: "scripts/check-rust-omena-diff-test-wpt-perf.ts",
      writeExpression: "baselinePath",
    });
    expect(new Set(justification?.variableFields?.map((field) => field.source))).toEqual(
      new Set(["timestamp", "wallTime", "sha", "worktreeClean", "host"]),
    );
    expect(EVIDENCE_RUNTIME_VARIABLE_OUTPUT_PATHS).toEqual([justification?.outputPath]);
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const census = JSON.parse(
      readFileSync(
        path.join(repoRoot, "rust/evidence-writer-nonliteral-write-census.json"),
        "utf8",
      ),
    ) as EvidenceWriterNonLiteralWriteCensusV0;
    expect(() => assertEvidenceWriterNonLiteralWriteCensusDecreaseOnly(null, census)).toThrow(
      /committed evidence writer non-literal census is required/u,
    );
  });

  it("requires and validates the measured W2 typed justification", () => {
    const fixture = createDetachedFixtureWorktree("omena-runtime-justification-");
    try {
      syncEvidenceWriterFixtureSources(fixture.repoRoot, fixture.worktree);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      const authorityPath = path.join(fixture.worktree, EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH);
      const source = readFileSync(authorityPath, "utf8");
      const runtimeStart = source.indexOf(
        '  {\n    outputPath: "rust/crates/omena-benchmarks/baselines/wpt-case-count-baseline-v0.json"',
      );
      const runtimeEnd = source.indexOf("\n  },\n];", runtimeStart);
      expect(runtimeStart).toBeGreaterThanOrEqual(0);
      expect(runtimeEnd).toBeGreaterThan(runtimeStart);
      const withoutRuntimeJustification = `${source.slice(0, runtimeStart)}${source.slice(
        runtimeEnd + "\n  },".length,
      )}`;
      const mutations = [
        {
          label: "host-drop",
          source: source.replace('      { fieldPath: "samples[].machine", source: "host" },\n', ""),
          error: "runtime-variable output justification omits host",
        },
        {
          label: "field-path",
          source: source.replace("samples[].recordedAtUtc", "samples[].notACommittedField"),
          error: "runtime-variable output justification field path is absent",
        },
        {
          label: "justification-drop",
          source: withoutRuntimeJustification,
          error: "runtime-variable evidence output requires a typed justification",
        },
      ] as const;
      for (const mutation of mutations) {
        expect(mutation.source, mutation.label).not.toBe(source);
        writeFileSync(authorityPath, mutation.source);
        const checkRed = runEvidenceWriterFixtureCommand(fixture.worktree, "--check");
        expect(
          checkRed.status,
          `${mutation.label} --check\n${checkRed.stdout}\n${checkRed.stderr}`,
        ).not.toBe(0);
        expect(checkRed.stderr).toContain(mutation.error);
        if (mutation.label === "justification-drop") {
          const writeRed = runEvidenceWriterFixtureCommand(fixture.worktree, "--write");
          expect(
            writeRed.status,
            `${mutation.label} --write\n${writeRed.stdout}\n${writeRed.stderr}`,
          ).not.toBe(0);
          expect(writeRed.stderr).toContain(mutation.error);
        }
      }
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 180_000);

  it("rejects a newly shaped governed non-literal write without a declaration or refusal", () => {
    const fixture = createDetachedFixtureWorktree("omena-governed-write-");
    try {
      const writerPath = "packages/check-orchestrator/src/cli/main.ts";
      const absoluteWriterPath = path.join(fixture.worktree, writerPath);
      writeFileSync(
        absoluteWriterPath,
        `${readFileSync(absoluteWriterPath, "utf8")}\nconst ungovernedOutput = process.env.OMENA_UNGOVERNED_OUTPUT;\nif (ungovernedOutput) writeFileSync(ungovernedOutput, "escape\\n");\n`,
      );
      expect(findUnclassifiedGovernedNonLiteralWriteSites(fixture.worktree)).toContainEqual(
        expect.objectContaining({
          writerScript: writerPath,
          writeExpression: "ungovernedOutput",
        }),
      );
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 30_000);

  it("builds from the governed index when ripgrep is unavailable", () => {
    const originalPath = process.env.PATH;
    const executableName = process.platform === "win32" ? "git.exe" : "git";
    const gitExecutable = (originalPath ?? "")
      .split(path.delimiter)
      .map((directory) => path.join(directory, executableName))
      .find((candidate) => existsSync(candidate));
    expect(gitExecutable).toBeTruthy();
    const isolatedBin = mkdtempSync(path.join(os.tmpdir(), "omena-writer-path-"));
    symlinkSync(gitExecutable!, path.join(isolatedBin, executableName));
    process.env.PATH = isolatedBin;
    try {
      const repoRoot = path.resolve(import.meta.dirname, "../../..");
      const registry = buildEvidenceWriterRegistry(repoRoot);
      expect(registry.artifacts.map((row) => row.artifactPath)).toEqual(
        discoverEvidenceArtifactPaths(repoRoot),
      );
      expect(registry.commandAuthority).toMatchObject({
        modulePath: EVIDENCE_WRITER_COMMAND_AUTHORITY_PATH,
        declaredCommandCount: EVIDENCE_WRITER_COMMAND_DECLARATIONS.length,
        declaredOutputCount: new Set(
          EVIDENCE_WRITER_COMMAND_DECLARATIONS.flatMap((row) =>
            resolveEvidenceWriterCommandOutputPaths(repoRoot, row),
          ),
        ).size,
        declaredStaticWriteOutputCount: EVIDENCE_STATIC_WRITE_OUTPUT_AUTHORITY.length,
      });
      expect(() => assertEvidenceWriterAuthorityCoverage(registry)).not.toThrow();
      const farmManifestPath = "rust/crates/omena-diff-test/oss-corpus-farm/manifest.json";
      const farmManifest = JSON.parse(
        readFileSync(path.join(repoRoot, farmManifestPath), "utf8"),
      ) as {
        readonly lintCensus: { readonly reportPath: string };
      };
      const lintCensusReportPath = path.posix.join(
        path.posix.dirname(farmManifestPath),
        farmManifest.lintCensus.reportPath,
      );
      const lintDeclaration = EVIDENCE_WRITER_COMMAND_DECLARATIONS.find(
        (row) => row.commandId === "external-corpus-lint-census",
      )!;
      expect(lintDeclaration.outputPaths).not.toContain(
        "rust/crates/omena-diff-test/oss-corpus-farm/report.json",
      );
      expect(
        (
          lintDeclaration as typeof lintDeclaration & {
            readonly manifestOutputPaths?: readonly {
              readonly manifestPath: string;
              readonly propertyPath: readonly string[];
              readonly baseDirectory: string;
              readonly writeExpression: string;
            }[];
          }
        ).manifestOutputPaths,
      ).toContainEqual({
        manifestPath: farmManifestPath,
        propertyPath: ["lintCensus", "reportPath"],
        baseDirectory: path.posix.dirname(farmManifestPath),
        writeExpression: "reportPathForManifest",
      });
      expect(
        registry.artifacts.find((row) => row.artifactPath === lintCensusReportPath),
      ).toMatchObject({
        classification: "W1",
        writeCommand: lintDeclaration.writeCommand,
      });
      const publishedSnapshotDeclaration = EVIDENCE_WRITER_COMMAND_DECLARATIONS.find(
        (row) => row.commandId === "published-crate-public-surface-snapshots",
      )!;
      const publishedRegister = JSON.parse(
        readFileSync(
          path.join(repoRoot, "rust/omena-published-crate-surface-register.json"),
          "utf8",
        ),
      ) as {
        readonly rows: readonly {
          readonly disposition: string;
          readonly snapshot?: string;
        }[];
      };
      expect(publishedSnapshotDeclaration.outputPaths).toEqual([]);
      expect(
        resolveEvidenceWriterCommandOutputPaths(repoRoot, publishedSnapshotDeclaration),
      ).toEqual(
        publishedRegister.rows
          .filter((row) => row.disposition === "snapshotGated")
          .map((row) => row.snapshot!)
          .toSorted(),
      );
      expect(findUnclassifiedGovernedNonLiteralWriteSites(repoRoot)).toEqual([]);
      expect(EVIDENCE_WRITER_NON_LITERAL_WRITE_REFUSALS.length).toBeGreaterThan(0);
      const w1Rows = registry.artifacts.filter((row) => row.classification === "W1");
      expect(w1Rows.length).toBeGreaterThan(1);
      expect(EVIDENCE_FRESH_REPRODUCTION_EXEMPTIONS).toEqual(
        expect.arrayContaining([
          expect.objectContaining({
            artifactPath: "packages/check-orchestrator/ci-cost-ledger.json",
            kind: "reads-own-output",
          }),
          expect.objectContaining({
            artifactPath: "packages/css-build-adapter/interface-member-snapshot.json",
            kind: "reads-own-output",
          }),
          expect.objectContaining({
            artifactPath:
              "rust/crates/omena-abstract-value/tests/fixtures/value-grammar-real-declarations.json",
            kind: "reads-own-output",
          }),
          expect.objectContaining({
            artifactPath:
              "rust/crates/omena-abstract-value/data/closed-world-builtin-token-profiles.json",
            kind: "reads-own-output",
          }),
          expect.objectContaining({
            artifactPath:
              "rust/crates/omena-abstract-value/data/closed-world-keyword-closure-certificate.json",
            kind: "reads-own-output",
          }),
          expect.objectContaining({
            artifactPath: "rust/crates/omena-cli/README.md",
            kind: "reads-own-output",
          }),
          expect.objectContaining({
            artifactPath: "docs/vscode-extension.md",
            kind: "reads-own-output",
          }),
          expect.objectContaining({
            artifactPath: "rust/omena-identifier-authority-census.json",
            kind: "reads-own-output",
          }),
          expect.objectContaining({
            artifactPath: "rust/evidence-writer-registry.json",
            kind: "reads-own-output",
          }),
        ]),
      );
      expect(
        registry.artifacts.find(
          (row) => row.artifactPath === "packages/check-orchestrator/ci-cost-ledger.json",
        ),
      ).toMatchObject({
        freshReproductionExemption: { kind: "reads-own-output" },
        writeCommand: [
          "pnpm",
          "omena-check",
          "cost-ledger",
          "--write",
          "--",
          "--reuse-source-runs",
        ],
      });
      expect(
        registry.artifacts.find(
          (row) => row.artifactPath === "packages/css-build-adapter/interface-member-snapshot.json",
        ),
      ).toMatchObject({
        classification: "W2",
        freshReproductionExemption: { kind: "reads-own-output" },
        writeCommand: [
          "node",
          "--import",
          "tsx",
          "./scripts/check-rust-contract-shape-census.ts",
          "--reproduce-adapter",
        ],
      });
      expect(
        registry.artifacts.find(
          (row) => row.artifactPath === "rust/omena-rust-serde-field-contracts.json",
        )?.writeCommand,
      ).toEqual([
        "node",
        "--import",
        "tsx",
        "./scripts/check-rust-contract-shape-census.ts",
        "--write-serde",
      ]);
      for (const row of w1Rows) {
        const freshDispositionCount = [
          row.freshReproductionRequired === true,
          row.freshReproductionExemption?.kind === "reads-own-output",
        ].filter(Boolean).length;
        expect(freshDispositionCount, row.artifactPath).toBe(1);
      }
      const checkManifest = loadCheckManifest(repoRoot);
      for (const blindInput of registry.notPreviewableInputs.filter(
        (entry) => entry.kind === "toolchain-bytes",
      )) {
        const artifactRow = registry.artifacts.find(
          (row) => row.artifactPath === blindInput.ownerId,
        );
        expect(artifactRow, blindInput.ownerId).toBeDefined();
        expect(blindInput.gateIds, blindInput.ownerId).toEqual(
          artifactRow!.writerGateIds.length > 0
            ? artifactRow!.writerGateIds
            : ["tooling/evidence-affected-map"],
        );
      }
      const sharedEntryOwner = "packages/check-orchestrator/src/cli/main.ts";
      expect(
        gateCommandNamesModuleAsEntry(
          `node --import tsx ./${sharedEntryOwner} ci-workflow`,
          sharedEntryOwner,
        ),
      ).toBe(true);
      expect(
        gateCommandNamesModuleAsEntry(
          `node --import tsx ./scripts/other.ts --input ./${sharedEntryOwner}`,
          sharedEntryOwner,
        ),
      ).toBe(false);
      const sharedEntryBlindInput = registry.notPreviewableInputs.find(
        (entry) => entry.ownerId === sharedEntryOwner && entry.kind === "environment",
      );
      const directEntryGateIds = checkManifest.gates
        .filter((gate) => gateCommandNamesModuleAsEntry(gate.command, sharedEntryOwner))
        .map((gate) => gate.id)
        .toSorted();
      expect(directEntryGateIds.length).toBeGreaterThan(1);
      expect(sharedEntryBlindInput?.gateIds).toEqual(["tooling/update/check-inventory"]);
      expect(sharedEntryBlindInput?.gateIds).not.toContain("tooling/ci-workflow");
      expect(sharedEntryBlindInput?.gateIds).not.toContain("tooling/ci-cost-ledger");
      const blindGateIds = new Set(registry.notPreviewableInputs.flatMap((entry) => entry.gateIds));
      for (const observableConsumerGateId of [
        "plugin/bundler-product-gate",
        "rust/product-test-coverage-classguard",
        "rust/closure-fast-aggregation-complete",
        "tooling/ci-workflow",
        "tooling/ci-cost-ledger",
        "rust/benchmark/ci-reachability",
        "tooling/orchestrator-inventory",
        "rust/omena-reactive/public-surface-clean",
        "rust/domain-claim-census",
        "rust/omena-value-grammar-differential",
        "rust/omena-js-bundler-host-no-regex-classmap",
      ]) {
        expect(blindGateIds.has(observableConsumerGateId), observableConsumerGateId).toBe(false);
      }
      expect(blindGateIds.has("rust/oss-corpus-farm-determinism")).toBe(true);
      const packageScripts = (
        JSON.parse(readFileSync(path.join(repoRoot, "package.json"), "utf8")) as {
          readonly scripts: Readonly<Record<string, string>>;
        }
      ).scripts;
      expect(() =>
        assertUpdateCommandWriterCoverage(packageScripts, registry.artifacts),
      ).not.toThrow();
      expect(() =>
        assertUpdateCommandWriterCoverage(
          {
            ...packageScripts,
            "update:unregistered-output": "node ./scripts/unregistered-writer.mjs --write",
          },
          registry.artifacts,
        ),
      ).toThrow(/no total writer-output authority/u);
      const outputAuthority = discoverEvidenceWriterOutputAuthority(repoRoot);
      expect(outputAuthority.rootArtifactPaths.length).toBeGreaterThan(40);
      expect(outputAuthority.writeCallOutputPaths.length).toBeGreaterThan(20);
      expect(outputAuthority.declaredCommandOutputPaths).toHaveLength(
        new Set(
          EVIDENCE_WRITER_COMMAND_DECLARATIONS.flatMap((row) =>
            resolveEvidenceWriterCommandOutputPaths(repoRoot, row),
          ),
        ).size,
      );
      const rootArtifactPaths = new Set(outputAuthority.rootArtifactPaths);
      expect(
        outputAuthority.writeCallOutputPaths
          .filter((outputPath) => !rootArtifactPaths.has(outputPath))
          .toSorted(),
      ).toEqual([...EVIDENCE_STATIC_WRITE_OUTPUT_AUTHORITY].toSorted());
      expect(() =>
        assertEvidenceWriterOutputAuthorityCoverage(registry, outputAuthority),
      ).not.toThrow();
      expect(() =>
        assertEvidenceWriterOutputAuthorityCoverage(registry, {
          ...outputAuthority,
          staticWriteOutputPaths: outputAuthority.staticWriteOutputPaths.filter(
            (outputPath) => outputPath !== "docs/reference/crates.md",
          ),
        }),
      ).toThrow(/static write output has no independent authority/u);
      expect(() =>
        assertEvidenceWriterOutputAuthorityCoverage(registry, {
          ...outputAuthority,
          writeCallOutputPaths: outputAuthority.writeCallOutputPaths.filter(
            (outputPath) =>
              outputPath !==
              "rust/crates/omena-engine-input-producers/src/engine_contract_v2_idl_generated.rs",
          ),
        }),
      ).toThrow(/independent static write output was not discovered/u);
      const idlDeclaration = EVIDENCE_WRITER_COMMAND_DECLARATIONS.find(
        (row) => row.commandId === "engine-v2-contract-idl-generated",
      )!;
      expect(idlDeclaration.outputPaths).toHaveLength(7);
      expect(
        idlDeclaration.outputPaths.every((outputPath) =>
          outputAuthority.writeCallOutputPaths.includes(outputPath),
        ),
      ).toBe(true);
      const grammarDeclaration = EVIDENCE_WRITER_COMMAND_DECLARATIONS.find(
        (row) => row.commandId === "spec-audit-webref-grammar",
      )!;
      expect(grammarDeclaration.outputPaths).toEqual([
        "rust/crates/omena-spec-audit/data/webref-grammar.json",
        "rust/crates/omena-spec-audit/data/webref-registry-delta.json",
      ]);
      const lineIndexDeclaration = EVIDENCE_WRITER_COMMAND_DECLARATIONS.find(
        (row) => row.commandId === "syntax-line-index-authority",
      )!;
      expect(lineIndexDeclaration.outputPaths).toContain(
        "rust/crates/omena-syntax/tests/snapshots/public-api.txt",
      );
      for (const declaration of EVIDENCE_WRITER_COMMAND_DECLARATIONS) {
        for (const outputPath of resolveEvidenceWriterCommandOutputPaths(repoRoot, declaration)) {
          const row = registry.artifacts.find((candidate) => candidate.artifactPath === outputPath);
          expect(
            [row?.writeCommand, ...(row?.alternateWriteCommands ?? [])].some(
              (command) => JSON.stringify(command) === JSON.stringify(declaration.writeCommand),
            ),
            `${declaration.commandId}:${outputPath}`,
          ).toBe(true);
        }
      }
      expect(() =>
        assertEvidenceWriterAuthorityCoverage({
          ...registry,
          artifacts: registry.artifacts.filter(
            (row) => row.artifactPath !== "rust/crates/omena-spec-audit/data/webref-grammar.json",
          ),
        }),
      ).toThrow(/authority output is absent/u);
      expect(() =>
        assertEvidenceWriterOutputAuthorityCoverage(
          {
            ...registry,
            artifacts: registry.artifacts.filter(
              (row) => row.artifactPath !== outputAuthority.rootArtifactPaths[0],
            ),
          },
          outputAuthority,
        ),
      ).toThrow(/output is absent from registry/u);
      expect(() =>
        assertEvidenceWriterAuthorityCoverage({
          ...registry,
          artifacts: registry.artifacts.map((row) =>
            row.artifactPath === "rust/crates/omena-syntax/tests/snapshots/public-api.txt"
              ? { ...row, writeCommand: ["node", "wrong-writer.mjs"] }
              : row,
          ),
        }),
      ).toThrow(/authority command drifted/u);
      expect(
        registry.artifacts.filter((row) => !["W1", "W2", "W3", "W4"].includes(row.classification)),
      ).toEqual([]);
      expect(
        registry.artifacts.some((row) => row.artifactPath === "rust/evidence-writer-registry.json"),
      ).toBe(true);
      const linkedBaseline = registry.artifacts.find(
        (row) => row.artifactPath === "rust/omena-linked-emission-byte-differential-baseline.json",
      );
      const linkedCensus = registry.artifacts.find(
        (row) =>
          row.artifactPath ===
          "rust/crates/omena-diff-test/oss-corpus-farm/linked-emission-coverage-census.json",
      );
      expect(linkedCensus?.writeCommand).toEqual(linkedBaseline?.writeCommand);
      const nestedCliCensus = registry.artifacts.find(
        (row) => row.artifactPath === "rust/crates/omena-cli/json-output-census.json",
      );
      expect(nestedCliCensus?.classification).toBe("W2");
      expect(nestedCliCensus?.writerScripts).toEqual([
        "scripts/check-rust-omena-cli-json-output-census.ts",
      ]);
      expect(nestedCliCensus?.writeCommand).toEqual([
        "node",
        "--import",
        "tsx",
        "./scripts/check-rust-omena-cli-json-output-census.ts",
        "--write",
      ]);
      const parserEditSlope = registry.artifacts.find(
        (row) =>
          row.artifactPath ===
          "rust/crates/omena-benchmarks/baselines/parser-edit-slope-baseline-v0.json",
      );
      expect(parserEditSlope?.writerScripts).toEqual([
        "scripts/check-rust-z5-perf-gate-baseline.ts",
        "scripts/lib/parser-edit-slope-gate.ts",
      ]);
      expect(parserEditSlope?.writeCommand).toEqual([
        "node",
        "--import",
        "tsx",
        "./scripts/check-rust-z5-perf-gate-baseline.ts",
        "--write",
      ]);
      const published = registry.artifacts.find(
        (row) => row.artifactPath === "rust/omena-published-crate-surface-register.json",
      );
      expect(published?.writeCommand).toContain("--initialize-from");
      expect(published?.writeCommand).toContain("${OMENA_PUBLISHED_CRATE_REGISTRY_STATE}");
      expect(published?.requiredEnvironmentKeys).toContain("OMENA_PUBLISHED_CRATE_REGISTRY_STATE");
      const wptExtraction = registry.artifacts.find(
        (row) =>
          row.artifactPath ===
          "rust/crates/omena-diff-test/wpt-corpus/extracted/tier-zero-tuples.json",
      );
      expect(wptExtraction?.writeCommand).toEqual([
        "node",
        "--import",
        "tsx",
        "./scripts/extract-rust-omena-diff-test-wpt-tier-zero.ts",
        "--write",
      ]);
      expect(wptExtraction?.requiredEnvironmentKeys).toEqual(["OMENA_WPT_ROOT"]);
      const ffi = registry.artifacts.find(
        (row) => row.artifactPath === "rust/omena-ffi-boundary-typing-census.json",
      );
      expect(ffi?.inputPaths).toEqual([
        "rust/crates/omena-napi/src/lib.rs",
        "rust/crates/omena-napi/src/module_binding.rs",
        "rust/crates/omena-napi/src/sdk_workspace.rs",
        "rust/crates/omena-wasm/src/lib.rs",
        "rust/crates/omena-wasm/src/module_binding.rs",
        "rust/crates/omena-wasm/src/sdk_workspace.rs",
      ]);
      const parityPath = "rust/omena-cross-surface-parity-golden.json";
      const sdkErrorPath = "rust/omena-sdk-error-mapping-census.json";
      expect(
        registry.artifacts.find((row) => row.artifactPath === parityPath)?.inputArtifactPaths,
      ).toContain(sdkErrorPath);
      expect(
        orderAffectedArtifacts(registry.artifacts, new Set([parityPath, sdkErrorPath])),
      ).toEqual([sdkErrorPath, parityPath]);
      const liveScanManifest = JSON.parse(
        readFileSync(path.join(repoRoot, "rust/evidence-scan-surfaces.json"), "utf8"),
      ) as EvidenceScanSurfaceManifestV0;
      const liveKnownGateIds = [
        ...new Set([
          ...registry.artifacts.flatMap((row) => [...row.writerGateIds, ...row.consumerGateIds]),
          ...liveScanManifest.scanners.flatMap((row) => ("gateIds" in row ? row.gateIds : [])),
        ]),
      ];
      for (const input of ffi!.inputPaths) {
        const ffiPlan = buildEvidenceAffectedPlan({
          changedPaths: [input],
          scanManifest: liveScanManifest,
          writerRegistry: registry,
          expectedScannerPaths: liveScanManifest.scanners
            .filter((row) => row.disposition !== "RETIRED")
            .map((row) => row.scannerPath),
          knownGateIds: liveKnownGateIds,
        });
        expect(ffiPlan.affectedArtifactPaths).toContain(
          "rust/omena-ffi-boundary-typing-census.json",
        );
        expect(ffiPlan.gateIds).toContain("rust/omena-ffi-boundary-typing-census");
      }
      expect(() =>
        renderEvidenceWriterRegistry({
          ...registry,
          artifacts: registry.artifacts.map((row) =>
            row.artifactPath === "rust/omena-published-crate-surface-register.json"
              ? {
                  ...row,
                  writeCommand: [
                    "node",
                    "./scripts/check-rust-published-crate-surface-register.ts",
                  ],
                }
              : row,
          ),
        }),
      ).toThrow(/must bind a measured registry-state input/u);
      expect(() =>
        renderEvidenceWriterRegistry({
          ...registry,
          notPreviewableInputs: registry.notPreviewableInputs.map((entry, index) =>
            index === 0 ? { ...entry, ownerId: "calendar-gate" } : entry,
          ),
        }),
      ).toThrow(/repository module path/u);
      expect(() =>
        renderEvidenceWriterRegistry({
          ...registry,
          artifacts: registry.artifacts.map((row) =>
            row.artifactPath === "rust/omena-ffi-boundary-typing-census.json"
              ? {
                  ...row,
                  inputPaths: [],
                  inputScannerPaths: [],
                  inputArtifactPaths: [],
                }
              : row,
          ),
        }),
      ).toThrow(/unexplained empty input set/u);
      const firstW1Artifact = registry.artifacts.find((row) => row.classification === "W1")!;
      expect(() =>
        renderEvidenceWriterRegistry({
          ...registry,
          artifacts: registry.artifacts.map((row) =>
            row.artifactPath === firstW1Artifact.artifactPath
              ? { ...row, freshReproductionRequired: undefined }
              : row,
          ),
        }),
      ).toThrow(/must require fresh reproduction or carry one exemption/u);
    } finally {
      if (originalPath === undefined) delete process.env.PATH;
      else process.env.PATH = originalPath;
      rmSync(isolatedBin, { recursive: true, force: true });
    }
  }, 30_000);

  it("executes the declared published-register recipe from a fresh output and rejects redirection", async () => {
    const repoRoot = path.resolve(import.meta.dirname, "../../..");
    const temporaryRoot = mkdtempSync(path.join(os.tmpdir(), "omena-writer-reproduction-"));
    const worktree = path.join(temporaryRoot, "repo");
    execFileSync("git", ["worktree", "add", "--detach", worktree, "HEAD"], {
      cwd: repoRoot,
      stdio: "ignore",
    });
    try {
      symlinkSync(
        path.join(repoRoot, "node_modules"),
        path.join(worktree, "node_modules"),
        process.platform === "win32" ? "junction" : "dir",
      );
      const outputPath = "rust/omena-published-crate-surface-register.json";
      // The detached worktree starts at HEAD while this test also runs during a
      // pre-commit evidence refresh. Copy the candidate bytes whose recipe is
      // under test rather than silently exercising the previous commit.
      writeFileSync(path.join(worktree, outputPath), readFileSync(path.join(repoRoot, outputPath)));
      writeFileSync(
        path.join(worktree, EVIDENCE_WRITER_REGISTRY_PATH),
        readFileSync(path.join(repoRoot, EVIDENCE_WRITER_REGISTRY_PATH)),
      );
      const registry = loadEvidenceWriterRegistry(worktree);
      expect(registry).not.toBeNull();
      const publishedRow = registry!.artifacts.find((row) => row.artifactPath === outputPath);
      expect(publishedRow?.writeCommand).toBeDefined();
      expect(publishedRow?.freshReproductionRequired).toBe(true);
      const productionSweepSource = readFileSync(
        path.join(repoRoot, "packages/check-orchestrator/src/cli/main.ts"),
        "utf8",
      );
      expect(productionSweepSource).toContain("requireFreshReproduction: commandRows.some(");
      expect(productionSweepSource).toContain("candidate.freshReproductionRequired === true");
      const scriptPath = publishedRow!.writerScripts[0]!;
      const baselineBytes = readFileSync(path.join(worktree, outputPath));
      const baseline = JSON.parse(baselineBytes.toString("utf8")) as {
        readonly rows: readonly {
          readonly crate: string;
          readonly registryBaselineAtRegistration: "present" | "firstPublish";
        }[];
      };
      const statePath = "published-registry-state.json";
      writeFileSync(
        path.join(worktree, statePath),
        `${JSON.stringify({
          registered: baseline.rows
            .filter((row) => row.registryBaselineAtRegistration === "present")
            .map((row) => row.crate),
          unregistered: baseline.rows
            .filter((row) => row.registryBaselineAtRegistration === "firstPublish")
            .map((row) => row.crate),
        })}\n`,
      );
      const command = resolveEvidenceWriterCommand(
        publishedRow!.writeCommand!,
        publishedRow!.requiredEnvironmentKeys ?? [],
        { OMENA_PUBLISHED_CRATE_REGISTRY_STATE: statePath },
      );
      await expect(
        runDigestPinnedWriter({
          repoRoot: worktree,
          command,
          inputPaths: [EVIDENCE_WRITER_REGISTRY_PATH, scriptPath, statePath],
          outputPaths: [outputPath],
          requireFreshReproduction: true,
        }),
      ).resolves.toMatchObject({ exitCode: 0 });
      const freshlyGenerated = readFileSync(path.join(worktree, outputPath));
      expect(freshlyGenerated.length).toBeGreaterThan(0);
      await expect(
        runDigestPinnedWriter({
          repoRoot: worktree,
          command,
          inputPaths: [EVIDENCE_WRITER_REGISTRY_PATH, scriptPath, statePath],
          outputPaths: [outputPath],
          requireFreshReproduction: true,
        }),
      ).resolves.toMatchObject({ exitCode: 0 });
      expect(readFileSync(path.join(worktree, outputPath))).toEqual(freshlyGenerated);

      const wrongRegistry = {
        ...registry!,
        artifacts: registry!.artifacts.map((row) =>
          row.artifactPath === outputPath
            ? {
                ...row,
                writeCommand: [
                  "node",
                  "--import",
                  "tsx",
                  "./scripts/check-rust-publish-train-closure.ts",
                  "--initialize-from",
                  "${OMENA_PUBLISHED_CRATE_REGISTRY_STATE}",
                ],
              }
            : row,
        ),
      } satisfies EvidenceWriterRegistryV0;
      writeFileSync(
        path.join(worktree, EVIDENCE_WRITER_REGISTRY_PATH),
        renderEvidenceWriterRegistry(wrongRegistry),
      );
      const redirected = loadEvidenceWriterRegistry(worktree)!.artifacts.find(
        (row) => row.artifactPath === outputPath,
      )!;
      const redirectedCommand = resolveEvidenceWriterCommand(
        redirected.writeCommand!,
        redirected.requiredEnvironmentKeys ?? [],
        { OMENA_PUBLISHED_CRATE_REGISTRY_STATE: statePath },
      );
      await expect(
        runDigestPinnedWriter({
          repoRoot: worktree,
          command: redirectedCommand,
          inputPaths: [EVIDENCE_WRITER_REGISTRY_PATH, ...redirected.writerScripts, statePath],
          outputPaths: [outputPath],
          requireFreshReproduction: true,
        }),
      ).rejects.toThrow(/successful no-op/u);
    } finally {
      execFileSync("git", ["worktree", "remove", "--force", worktree], {
        cwd: repoRoot,
        stdio: "ignore",
      });
      rmSync(temporaryRoot, { recursive: true, force: true });
    }
  }, 30_000);
});

describe("digest-pinned writer wrapper", () => {
  it("refuses missing external inputs and expands only declared environment keys", () => {
    const command = ["writer", "${CORPUS_ROOT}"];
    expect(() => resolveEvidenceWriterCommand(command, ["CORPUS_ROOT"], {})).toThrow(
      /NOT-PREVIEWABLE external inputs are absent/u,
    );
    expect(
      resolveEvidenceWriterCommand(command, ["CORPUS_ROOT"], { CORPUS_ROOT: "/data" }),
    ).toEqual(["writer", "/data"]);
    expect(() => resolveEvidenceWriterCommand(command, [], { CORPUS_ROOT: "/data" })).toThrow(
      /undeclared environment key/u,
    );
    expect(() => resolveEvidenceWriterCommand(["${UNDECLARED}"], [], {})).toThrow(
      /undeclared environment key/u,
    );
  });

  it("accepts a clean writer and rejects persistent mid-run skew while restoring output", async () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-writer-pin-"));
    writeFileSync(path.join(root, "input.txt"), "before");
    writeFileSync(path.join(root, "output.txt"), "old");
    writeFileSync(path.join(root, "sibling.txt"), "old-sibling");
    const command = [
      process.execPath,
      "-e",
      "setTimeout(() => { const fs = require('fs'); fs.writeFileSync('output.txt', 'new'); fs.writeFileSync('sibling.txt', 'new-sibling'); }, 80)",
    ];
    execFileSync(command[0]!, command.slice(1), { cwd: root });
    const manuallyWritten = readFileSync(path.join(root, "output.txt"));
    const manuallyWrittenSibling = readFileSync(path.join(root, "sibling.txt"));
    writeFileSync(path.join(root, "output.txt"), "old");
    writeFileSync(path.join(root, "sibling.txt"), "old-sibling");
    await expect(
      runDigestPinnedWriter({
        repoRoot: root,
        command,
        inputPaths: ["input.txt"],
        outputPaths: ["output.txt", "sibling.txt"],
      }),
    ).resolves.toMatchObject({ exitCode: 0 });
    expect(readFileSync(path.join(root, "output.txt"))).toEqual(manuallyWritten);
    expect(readFileSync(path.join(root, "sibling.txt"))).toEqual(manuallyWrittenSibling);

    writeFileSync(path.join(root, "output.txt"), "old");
    writeFileSync(path.join(root, "sibling.txt"), "old-sibling");
    await expect(
      runDigestPinnedWriter({
        repoRoot: root,
        command,
        inputPaths: ["input.txt"],
        outputPaths: ["output.txt", "sibling.txt"],
        onStartedForTest: async () => {
          await new Promise((resolve) => setTimeout(resolve, 20));
          writeFileSync(path.join(root, "input.txt"), "changed");
        },
      }),
    ).rejects.toThrow(/concurrent-skew/u);
    expect(readFileSync(path.join(root, "output.txt"), "utf8")).toBe("old");
    expect(readFileSync(path.join(root, "sibling.txt"), "utf8")).toBe("old-sibling");
  });

  it("preserves declared reads-own-output bytes while freshly reproducing sibling outputs", async () => {
    const root = mkdtempSync(path.join(os.tmpdir(), "omena-writer-self-input-"));
    try {
      writeFileSync(path.join(root, "self.txt"), "seed\n");
      writeFileSync(path.join(root, "sibling.txt"), "sibling\n");
      const command = [
        process.execPath,
        "-e",
        [
          'const fs = require("fs");',
          'const self = fs.readFileSync("self.txt", "utf8");',
          'fs.writeFileSync("self.txt", self);',
          'fs.writeFileSync("sibling.txt", "sibling\\n");',
        ].join(" "),
      ];
      await expect(
        runDigestPinnedWriter({
          repoRoot: root,
          command,
          inputPaths: [],
          outputPaths: ["self.txt", "sibling.txt"],
          requireFreshReproduction: true,
          freshReproductionExemptOutputPaths: ["self.txt"],
        }),
      ).resolves.toMatchObject({ exitCode: 0 });
      expect(readFileSync(path.join(root, "self.txt"), "utf8")).toBe("seed\n");
      expect(readFileSync(path.join(root, "sibling.txt"), "utf8")).toBe("sibling\n");
      await expect(
        runDigestPinnedWriter({
          repoRoot: root,
          command: [process.execPath, "-e", "process.exit(9)"],
          inputPaths: [],
          outputPaths: ["self.txt", "sibling.txt"],
          requireFreshReproduction: true,
          freshReproductionExemptOutputPaths: ["self.txt"],
        }),
      ).rejects.toThrow(/exited 9/u);
      expect(readFileSync(path.join(root, "self.txt"), "utf8")).toBe("seed\n");
      expect(readFileSync(path.join(root, "sibling.txt"), "utf8")).toBe("sibling\n");
      await expect(
        runDigestPinnedWriter({
          repoRoot: root,
          command,
          inputPaths: [],
          outputPaths: ["self.txt"],
          requireFreshReproduction: true,
          freshReproductionExemptOutputPaths: ["undeclared.txt"],
        }),
      ).rejects.toThrow(/not a declared output/u);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("runs the composed affected --write lane and makes a missing W2 output RED", () => {
    const fixture = createDetachedFixtureWorktree("omena-affected-write-");
    try {
      syncEvidenceWriterRuntimeModules(fixture.repoRoot, fixture.worktree);
      const candidateModules = [
        "scripts/check-docs-reference-surface.ts",
        "packages/check-orchestrator/src/cli/main.ts",
        "packages/check-orchestrator/src/evidence/writer-runner.ts",
      ];
      for (const modulePath of candidateModules) {
        writeFileSync(
          path.join(fixture.worktree, modulePath),
          readFileSync(path.join(fixture.repoRoot, modulePath)),
        );
      }
      narrowFixtureScanManifest(fixture.worktree);
      const fixtureDirectory = path.join(fixture.worktree, "fixture");
      mkdirSync(fixtureDirectory, { recursive: true });
      writeFileSync(path.join(fixtureDirectory, "docs-change.txt"), "baseline\n");
      writeFileSync(path.join(fixtureDirectory, "w2-change.txt"), "baseline\n");
      writeFileSync(path.join(fixtureDirectory, "w2-output.json"), '{"stable":true}\n');
      writeFileSync(
        path.join(fixtureDirectory, "w2-writer.mjs"),
        [
          'import { writeFileSync } from "node:fs";',
          'writeFileSync("fixture/w2-executed.log", "executed\\n");',
          'if (process.env.OMENA_FIXTURE_SKIP_W2 !== "1") {',
          '  writeFileSync("fixture/w2-output.json", \'{"stable":true}\\n\');',
          "}",
        ].join("\n"),
      );
      const registryPath = path.join(fixture.worktree, EVIDENCE_WRITER_REGISTRY_PATH);
      const registry = JSON.parse(readFileSync(registryPath, "utf8")) as EvidenceWriterRegistryV0;
      expect(
        registry.artifacts.find(
          (row) => row.artifactPath === "rust/omena-identifier-authority-census.json",
        ),
      ).toMatchObject({
        writerNodeKind: "self-ratchet",
        freshReproductionExemption: { kind: "reads-own-output" },
      });
      const selfInputExemption = {
        kind: "reads-own-output" as const,
        reason: "fixture mirrors the committed reads-own-output policy",
      };
      const fixtureRows = registry.artifacts
        .filter((row) => row.writeCommand?.includes("./scripts/check-docs-reference-surface.ts"))
        .map((row): EvidenceArtifactRowV0 => {
          const withoutScanners = {
            ...row,
            inputScannerPaths: [],
            inputArtifactPaths: [],
          };
          const { freshReproductionRequired: _removed, ...rest } = withoutScanners;
          return {
            ...rest,
            freshReproductionExemption: selfInputExemption,
            inputPaths:
              row.artifactPath === "rust/crates/omena-cli/README.md"
                ? [...rest.inputPaths, "fixture/docs-change.txt"].toSorted()
                : rest.inputPaths,
          };
        });
      const w2Row: EvidenceArtifactRowV0 = {
        artifactPath: "fixture/w2-output.json",
        classification: "W2",
        writerNodeKind: "normal",
        writerScripts: ["fixture/w2-writer.mjs"],
        writeCommand: [process.execPath, "./fixture/w2-writer.mjs"],
        inputPaths: ["fixture/w2-change.txt"],
        inputScannerPaths: [],
        inputArtifactPaths: [],
        writerGateIds: [],
        consumerPaths: [],
        consumerGateIds: [],
      };
      const fixtureRegistry: EvidenceWriterRegistryV0 = {
        ...registry,
        artifacts: [...fixtureRows, w2Row].toSorted((left, right) =>
          left.artifactPath < right.artifactPath
            ? -1
            : left.artifactPath > right.artifactPath
              ? 1
              : 0,
        ),
      };
      writeFileSync(registryPath, `${JSON.stringify(fixtureRegistry, null, 2)}\n`);
      commitFixturePaths(fixture.worktree, "test: prepare composed writer fixture", [
        ...candidateModules,
        ...evidenceWriterRuntimeModulePaths,
        EVIDENCE_WRITER_REGISTRY_PATH,
        "rust/evidence-scan-surfaces.json",
        "fixture/docs-change.txt",
        "fixture/w2-change.txt",
        "fixture/w2-output.json",
        "fixture/w2-writer.mjs",
      ]);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      writeFileSync(path.join(fixtureDirectory, "docs-change.txt"), "changed\n");
      writeFileSync(path.join(fixtureDirectory, "w2-change.txt"), "changed\n");
      commitFixturePaths(fixture.worktree, "test: drive composed writer fixture", [
        "fixture/docs-change.txt",
        "fixture/w2-change.txt",
      ]);
      const cliArgs = [
        "--import",
        "tsx",
        "./packages/check-orchestrator/src/cli/main.ts",
        "affected",
        "--evidence",
        "--write",
        "--json",
        "--base=HEAD^",
      ];
      const cliReadmePath = path.join(fixture.worktree, "rust/crates/omena-cli/README.md");
      const cliReadmeBefore = readFileSync(cliReadmePath);
      expect(
        execFileSync("git", ["status", "--porcelain"], {
          cwd: fixture.worktree,
          encoding: "utf8",
        }),
      ).toBe("");
      const green = spawnSync(process.execPath, cliArgs, {
        cwd: fixture.worktree,
        encoding: "utf8",
        env: process.env,
        timeout: 240_000,
      });
      expect(green.status, `${green.stdout}\n${green.stderr}`).toBe(0);
      expect(readFileSync(cliReadmePath)).toEqual(cliReadmeBefore);
      expect(existsSync(path.join(fixtureDirectory, "w2-executed.log"))).toBe(true);
      expect(green.stdout).toContain('"product": "docs.reference-surface"');

      rmSync(path.join(fixtureDirectory, "w2-executed.log"), { force: true });
      writeFileSync(path.join(fixtureDirectory, "w2-change.txt"), "changed-again\n");
      commitFixturePaths(fixture.worktree, "test: drive missing W2 fixture", [
        "fixture/w2-change.txt",
      ]);
      const w2OutputBefore = readFileSync(path.join(fixtureDirectory, "w2-output.json"));
      expect(
        execFileSync("git", ["status", "--porcelain"], {
          cwd: fixture.worktree,
          encoding: "utf8",
        }),
      ).toBe("");
      const red = spawnSync(process.execPath, cliArgs, {
        cwd: fixture.worktree,
        encoding: "utf8",
        env: { ...process.env, OMENA_FIXTURE_SKIP_W2: "1" },
        timeout: 240_000,
      });
      expect(red.status).not.toBe(0);
      expect(red.stderr).toContain("declared output was not reproduced: fixture/w2-output.json");
      expect(readFileSync(path.join(fixtureDirectory, "w2-output.json"))).toEqual(w2OutputBefore);
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 300_000);
});

describe("pre-push evidence budget", () => {
  const gate = (id: string, command = `node ${id}.mjs`): CheckGate => ({
    id,
    scriptName: `check:${id}`,
    command,
    scope: "tooling",
    kind: "gate",
    origin: "declared",
    executor: "direct",
    referencedScripts: [],
  });
  const gates = [
    gate("b"),
    gate("a"),
    gate("large"),
    { ...gate("manual"), ciTier: "manual" as const, ciReason: "manual diagnostic" },
    { ...gate("none"), ciTier: "none" as const, ciReason: "not automated" },
    gate("unmeasured"),
    gate("writer", "node writer.mjs --write"),
  ];
  const manifest = {
    rootDir: "/repo",
    gates,
    bundles: [],
    diagnostics: [],
    lifecycleByGateId: new Map(),
  } satisfies CheckManifest;
  const ledger = {
    schemaVersion: "1",
    product: "test",
    generatedAt: "2026-08-31",
    sourceRunIds: ["1"],
    gates: [
      { gateId: "a", p50Ms: 10, p95Ms: 20_000, sampleCount: 2 },
      { gateId: "b", p50Ms: 10, p95Ms: 20_000, sampleCount: 2 },
      { gateId: "large", p50Ms: 10, p95Ms: 30_000, sampleCount: 2 },
      { gateId: "writer", p50Ms: 10, p95Ms: 1, sampleCount: 2 },
    ],
    jobs: [],
    recordsDigest: "0".repeat(64),
  } satisfies CostLedger;

  it("runs the cheapest deterministic prefix, lists the remainder, and never selects writers", () => {
    const plan = buildEvidencePreviewBudgetPlan(
      gates.map((entry) => entry.id),
      manifest,
      ledger,
    );
    expect(plan.ranPrefix.map((entry) => entry.gateId)).toEqual(["a", "b"]);
    expect(plan.estimatedRunMs).toBe(40_000);
    expect(plan.pricedSkippedMs).toBe(30_000);
    expect(plan.unboundedSkippedCount).toBe(1);
    expect(plan.skipped).toEqual([
      { gateId: "large", p95Ms: 30_000 },
      { gateId: "unmeasured", p95Ms: null },
    ]);
    expect(plan.omittedWriteModeGateIds).toEqual(["writer"]);
    expect(plan.omittedNonAutomaticGateIds).toEqual(["manual", "none"]);
    expect(plan.notPreviewableSkippedGateIds).toEqual([]);
    expect(isEvidencePreviewCheckGate(gates.at(-1)!)).toBe(false);
    for (const command of [
      "node writer.mjs --write-snapshots",
      "node writer.mjs --write-any-future-form",
      "node writer.mjs --update-census",
      "node writer.mjs --update-snapshots",
      "node writer.mjs --write=true",
      "node writer.mjs --write:path",
      "node writer.mjs --update=snapshot",
    ]) {
      expect(isEvidencePreviewCheckGate(gate("mutation", command)), command).toBe(false);
    }
    expect(plan.budgetMs).toBe(EVIDENCE_PREVIEW_BUDGET_MS);
    expect(EVIDENCE_PREVIEW_EMPTY_BUDGET_MS).toBe(5_000);
    expect(() => buildEvidencePreviewBudgetPlan(["unknown"], manifest, ledger)).toThrow(
      /unknown gate/u,
    );
  });

  it("skips a NOT-PREVIEWABLE gate while retaining an ordinary affected sibling", async () => {
    const plan = buildEvidencePreviewBudgetPlan(["a", "b"], manifest, ledger, ["a"]);
    expect(plan.notPreviewableSkippedGateIds).toEqual(["a"]);
    expect(plan.ranPrefix.map((entry) => entry.gateId)).toEqual(["b"]);
    const executed: string[] = [];
    await expect(
      executeEvidencePreviewBudget(plan, async (gateId) => {
        executed.push(gateId);
        return 0;
      }),
    ).resolves.toHaveLength(1);
    expect(executed).toEqual(["b"]);
  });

  it("arms the production affected-preview wiring against a dropped blind-input edge", async () => {
    const executed: string[] = [];
    const preview = await runEvidenceAffectedPreview({
      plan: {
        gateIds: ["a", "b"],
        notPreviewableInputs: [{ gateIds: ["a"] }],
      },
      manifest,
      ledger,
      executeGate: async (gateId) => {
        executed.push(gateId);
        return 0;
      },
    });
    expect(preview.budget.notPreviewableSkippedGateIds).toEqual(["a"]);
    expect(preview.receipts.map((receipt) => receipt.gateId)).toEqual(["b"]);
    expect(executed).toEqual(["b"]);
    const productionSource = readFileSync(
      path.resolve(import.meta.dirname, "../../../packages/check-orchestrator/src/cli/main.ts"),
      "utf8",
    );
    expect(productionSource).toContain("runEvidenceAffectedPreview({");
    expect(productionSource).toContain("      plan,");
  });

  it("spawns the real CLI with one blind-bound and one ordinary gate and kills M2 rebinding", () => {
    const fixture = createDetachedFixtureWorktree("omena-preview-cli-");
    try {
      syncEvidenceWriterRuntimeModules(fixture.repoRoot, fixture.worktree);
      const mainPath = "packages/check-orchestrator/src/cli/main.ts";
      writeFileSync(
        path.join(fixture.worktree, mainPath),
        readFileSync(path.join(fixture.repoRoot, mainPath)),
      );
      narrowFixtureScanManifest(fixture.worktree);
      const fixtureDirectory = path.join(fixture.worktree, "fixture");
      mkdirSync(fixtureDirectory, { recursive: true });
      writeFileSync(path.join(fixtureDirectory, "change.txt"), "baseline\n");
      writeFileSync(
        path.join(fixtureDirectory, "blind.mjs"),
        [
          'import { writeFileSync } from "node:fs";',
          'writeFileSync("fixture/blind-executed.log", "blind\\n");',
          "process.exit(86);",
        ].join("\n"),
      );
      writeFileSync(
        path.join(fixtureDirectory, "ordinary.mjs"),
        'import { writeFileSync } from "node:fs"; writeFileSync("fixture/ordinary-executed.log", "ordinary\\n");\n',
      );
      const packagePath = path.join(fixture.worktree, "package.json");
      const packageJson = JSON.parse(readFileSync(packagePath, "utf8")) as {
        scripts: Record<string, string>;
      };
      packageJson.scripts["check:rust-oss-corpus-farm-determinism"] = "node ./fixture/blind.mjs";
      packageJson.scripts["check:rust-domain-claim-census"] = "node ./fixture/ordinary.mjs";
      writeFileSync(packagePath, `${JSON.stringify(packageJson, null, 2)}\n`);
      const registryPath = path.join(fixture.worktree, EVIDENCE_WRITER_REGISTRY_PATH);
      const registry = JSON.parse(readFileSync(registryPath, "utf8")) as EvidenceWriterRegistryV0;
      const previewArtifact: EvidenceArtifactRowV0 = {
        artifactPath: "fixture/preview-artifact.json",
        classification: "W3",
        writerNodeKind: "normal",
        writerScripts: [],
        procedure: ["fixture-only preview projection"],
        inputPaths: ["fixture/change.txt"],
        inputScannerPaths: [],
        inputArtifactPaths: [],
        writerGateIds: [],
        consumerPaths: ["fixture/ordinary.mjs"],
        consumerGateIds: ["rust/domain-claim-census", "rust/oss-corpus-farm-determinism"],
      };
      const fixtureRegistry: EvidenceWriterRegistryV0 = {
        ...registry,
        artifacts: [
          ...registry.artifacts.map((row) => ({ ...row, inputScannerPaths: [] })),
          previewArtifact,
        ].toSorted((left, right) =>
          left.artifactPath < right.artifactPath
            ? -1
            : left.artifactPath > right.artifactPath
              ? 1
              : 0,
        ),
        notPreviewableInputs: [
          ...registry.notPreviewableInputs,
          {
            ownerId: "fixture/blind.mjs",
            kind: "built-binary",
            detail: "fixture blind gate must never execute during preview",
            gateIds: ["rust/oss-corpus-farm-determinism"],
          },
        ],
      };
      writeFileSync(registryPath, `${JSON.stringify(fixtureRegistry, null, 2)}\n`);
      commitFixturePaths(fixture.worktree, "test: prepare preview fixture", [
        mainPath,
        ...evidenceWriterRuntimeModulePaths,
        "package.json",
        EVIDENCE_WRITER_REGISTRY_PATH,
        "rust/evidence-scan-surfaces.json",
        "fixture/blind.mjs",
        "fixture/change.txt",
        "fixture/ordinary.mjs",
      ]);
      attachFixtureNodeModules(fixture.repoRoot, fixture.worktree);
      writeFileSync(path.join(fixtureDirectory, "change.txt"), "changed\n");
      const cliArgs = [
        "--import",
        "tsx",
        `./${mainPath}`,
        "affected",
        "--evidence",
        "--preview",
        "--json",
        "--base=HEAD",
      ];
      const green = spawnSync(process.execPath, cliArgs, {
        cwd: fixture.worktree,
        encoding: "utf8",
        env: process.env,
      });
      expect(green.status, green.stderr).toBe(0);
      const output = JSON.parse(green.stdout) as {
        readonly preview: {
          readonly budget: { readonly notPreviewableSkippedGateIds: readonly string[] };
          readonly receipts: readonly { readonly gateId: string }[];
        };
      };
      expect(output.preview.budget.notPreviewableSkippedGateIds).toEqual([
        "rust/oss-corpus-farm-determinism",
      ]);
      expect(output.preview.receipts.map((receipt) => receipt.gateId)).toEqual([
        "rust/domain-claim-census",
      ]);
      expect(existsSync(path.join(fixtureDirectory, "ordinary-executed.log"))).toBe(true);
      expect(existsSync(path.join(fixtureDirectory, "blind-executed.log"))).toBe(false);

      writeFileSync(path.join(fixtureDirectory, "change.txt"), "baseline\n");
      const productionSource = readFileSync(path.join(fixture.worktree, mainPath), "utf8");
      const productionEdge =
        "    preview = await runEvidenceAffectedPreview({\n      plan,\n      manifest,";
      expect(productionSource).toContain(productionEdge);
      writeFileSync(
        path.join(fixture.worktree, mainPath),
        productionSource.replace(
          productionEdge,
          "    preview = await runEvidenceAffectedPreview({\n      plan: { ...plan, notPreviewableInputs: [] },\n      manifest,",
        ),
      );
      commitFixturePaths(fixture.worktree, "test: inject M2 rebinding", [mainPath]);
      writeFileSync(path.join(fixtureDirectory, "change.txt"), "changed-again\n");
      const red = spawnSync(process.execPath, cliArgs, {
        cwd: fixture.worktree,
        encoding: "utf8",
        env: process.env,
      });
      expect(red.status).not.toBe(0);
      expect(existsSync(path.join(fixtureDirectory, "blind-executed.log"))).toBe(true);
    } finally {
      removeFixtureWorktree(fixture);
    }
  }, 60_000);

  it("rejects mixed write and preview CLI mode before any writer executes", () => {
    const result = spawnSync(
      process.execPath,
      [
        "--import",
        "tsx",
        "./packages/check-orchestrator/src/cli/main.ts",
        "affected",
        "--evidence",
        "--write",
        "--preview",
        "--base=HEAD",
      ],
      {
        cwd: path.resolve(import.meta.dirname, "../../.."),
        encoding: "utf8",
        env: process.env,
      },
    );
    expect(result.status).toBe(1);
    expect(result.stderr).toContain("--write and --preview are separate modes");
  }, 10_000);

  it("blocks on the first failing selected gate", async () => {
    const plan = buildEvidencePreviewBudgetPlan(["a", "b"], manifest, ledger);
    const observed: string[] = [];
    await expect(
      executeEvidencePreviewBudget(plan, async (gateId) => {
        observed.push(gateId);
        return gateId === "a" ? 1 : 0;
      }),
    ).rejects.toThrow(/preview gate failed/u);
    expect(observed).toEqual(["a"]);
  });
});
