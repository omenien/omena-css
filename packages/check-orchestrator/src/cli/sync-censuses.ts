import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

export type SyncCensusesProfile = "fast" | "rust" | "public-surface" | "all";

export interface SyncCensusesOptions {
  readonly rootDir: string;
  readonly profile: SyncCensusesProfile;
  readonly dryRun: boolean;
  readonly acceptInventoryChange: boolean;
}

interface SyncStep {
  readonly stage: string;
  readonly label: string;
  readonly kind: "command" | "repin-rename-map";
  readonly command?: readonly string[];
}

const RENAME_MAP_PARTS = ["rust", "omena-domain-claim-rename-map.json"] as const;
const RENAME_MAP_TARGET_SEGMENTS: readonly (readonly string[])[] = [
  ["rust", "crates", "omena-query", "tests", "snapshots", "public-api-all-features.txt"],
  ["rust", "omena-identifier-authority-census.json"],
  ["rust", "omena-response-surface-split-census.json"],
  ["rust", "omena-keyword-case-authority-census.json"],
];

function tsxScript(scriptPath: string, ...args: string[]): readonly string[] {
  return ["node", "--import", "tsx", scriptPath, ...args];
}

export function resolveSyncCensusesProfile(raw: string | null): SyncCensusesProfile {
  if (!raw || raw === "fast") return "fast";
  if (raw === "rust" || raw === "public-surface" || raw === "all") return raw;
  throw new Error(
    `Unknown sync-censuses profile "${raw}". Expected one of: fast, rust, public-surface, all.`,
  );
}

export function buildSyncCensusesPlan(
  profile: SyncCensusesProfile,
  acceptInventoryChange: boolean,
): readonly SyncStep[] {
  const steps: SyncStep[] = [];
  const includeFast = profile === "fast" || profile === "rust" || profile === "all";
  const includePublicSurface = profile === "public-surface" || profile === "all";
  const includeIdentifierAuthority = profile === "rust" || profile === "all";
  const includeFull = profile === "all";

  // Stage 1: Independent leaf censuses (fast, no cascading downstream invalidation)
  if (includeFast) {
    steps.push(
      {
        stage: "stage-1",
        label: "resolver-identity-index-callers",
        kind: "command",
        command: tsxScript(
          "scripts/check-rust-omena-resolver-identity-index-callers.ts",
          "--write",
        ),
      },
      {
        stage: "stage-1",
        label: "syntax-authority-raw-scan",
        kind: "command",
        command: tsxScript(
          "scripts/check-rust-omena-syntax-authority-raw-scan-census.ts",
          "--write",
        ),
      },
      {
        stage: "stage-1",
        label: "keyword-case-authority",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-keyword-case-authority-census.ts", "--write"),
      },
      {
        stage: "stage-1",
        label: "style-resolution-authority",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-style-resolution-authority.ts", "--write"),
      },
      {
        stage: "stage-1",
        label: "response-surface-split",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-response-surface-split-census.ts", "--write"),
      },
      {
        stage: "stage-1",
        label: "sdk-error-mapping",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-sdk-error-mapping-census.ts", "--write"),
      },
      {
        stage: "stage-1",
        label: "two-tier-identity",
        kind: "command",
        command: tsxScript("scripts/check-rust-two-tier-identity-contract.ts", "--write"),
      },
      {
        stage: "stage-1",
        label: "source-type-fact-shape",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-source-type-fact-shape-census.ts", "--write"),
      },
    );
  }

  // Stage 2: Public API snapshots & heavy identifier authority census
  if (includePublicSurface) {
    steps.push(
      {
        stage: "stage-2",
        label: "omena-query-public-surface",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-query-public-surface.ts", "--write"),
      },
      {
        stage: "stage-2",
        label: "omena-query-public-surface-all-features",
        kind: "command",
        command: tsxScript(
          "scripts/check-rust-omena-query-public-surface.ts",
          "--all-features",
          "--write",
        ),
      },
      {
        stage: "stage-2",
        label: "omena-bundler-public-surface",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-bundler-public-surface.ts", "--write"),
      },
      {
        stage: "stage-2",
        label: "omena-reactive-public-surface",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-reactive-public-surface.ts", "--write"),
      },
    );
  }

  if (includeIdentifierAuthority) {
    steps.push({
      stage: "stage-2",
      label: "identifier-authority",
      kind: "command",
      command: tsxScript(
        "scripts/check-rust-omena-identifier-authority-census.ts",
        "--write",
        ...(acceptInventoryChange ? ["--accept-inventory-change"] : []),
      ),
    });
  }

  if (includeFull) {
    steps.push(
      {
        stage: "stage-2",
        label: "sdk-workflow-parity",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-sdk-workflow-parity.ts", "--write"),
      },
      {
        stage: "stage-2",
        label: "cross-surface-parity",
        kind: "command",
        command: tsxScript("scripts/check-rust-omena-cross-surface-parity.ts", "--write"),
      },
      {
        stage: "stage-2",
        label: "docs-reference-surface",
        kind: "command",
        command: tsxScript("scripts/check-docs-reference-surface.ts", "--write"),
      },
    );
  }

  // Stage 2.5: Re-pin shifted line numbers in the rename map by lineSha256
  steps.push({
    stage: "stage-2.5",
    label: "repin-domain-claim-rename-map",
    kind: "repin-rename-map",
  });

  // Stage 3: Repo-wide domain claim census (depends on Stage 1, Stage 2, and Stage 2.5)
  steps.push({
    stage: "stage-3",
    label: "domain-claim-census",
    kind: "command",
    command: tsxScript("scripts/check-rust-domain-claim-census.ts", "--write"),
  });

  // Stage 4: Evidence writer registry + non-literal census (depends on Stage 3 + script line shifts)
  steps.push({
    stage: "stage-4",
    label: "evidence-writers",
    kind: "command",
    command: ["pnpm", "omena-check", "evidence-writers", "--write"],
  });

  return steps;
}

interface DomainClaimRow {
  sourcePath?: string;
  line?: number;
  lineSha256?: string;
}

function repinDomainClaimRenameMap(rootDir: string): number {
  const mapPath = path.join(rootDir, ...RENAME_MAP_PARTS);
  if (!existsSync(mapPath)) return 0;

  const data = JSON.parse(readFileSync(mapPath, "utf8")) as Record<string, unknown>;
  const lineIndexByFile = new Map<string, Map<string, number[]>>();

  for (const segments of RENAME_MAP_TARGET_SEGMENTS) {
    const relativePath = segments.join("/");
    const fullPath = path.join(rootDir, ...segments);
    if (!existsSync(fullPath)) continue;
    const lines = readFileSync(fullPath, "utf8").split("\n");
    const byHash = new Map<string, number[]>();
    for (let index = 0; index < lines.length; index += 1) {
      const hash = createHash("sha256")
        .update(lines[index] ?? "")
        .digest("hex");
      const list = byHash.get(hash) ?? [];
      list.push(index + 1);
      byHash.set(hash, list);
    }
    lineIndexByFile.set(relativePath, byHash);
  }

  let updated = 0;
  for (const value of Object.values(data)) {
    if (!Array.isArray(value)) continue;
    for (const entry of value as DomainClaimRow[]) {
      if (
        !entry ||
        typeof entry.sourcePath !== "string" ||
        typeof entry.line !== "number" ||
        typeof entry.lineSha256 !== "string"
      ) {
        continue;
      }
      const byHash = lineIndexByFile.get(entry.sourcePath);
      if (!byHash) continue;
      const candidates = byHash.get(entry.lineSha256);
      if (!candidates || candidates.length === 0) continue;
      let best = candidates[0]!;
      let bestDistance = Math.abs(best - entry.line);
      for (const candidate of candidates) {
        const distance = Math.abs(candidate - entry.line);
        if (distance < bestDistance) {
          best = candidate;
          bestDistance = distance;
        }
      }
      if (best !== entry.line) {
        entry.line = best;
        updated += 1;
      }
    }
  }

  if (updated > 0) {
    writeFileSync("rust/omena-domain-claim-rename-map.json", `${JSON.stringify(data, null, 2)}\n`);
  }
  return updated;
}

export function runSyncCensuses(options: SyncCensusesOptions): void {
  const plan = buildSyncCensusesPlan(options.profile, options.acceptInventoryChange);
  if (options.dryRun) {
    console.log(`sync-censuses plan (profile=${options.profile}, steps=${plan.length}):`);
    for (const step of plan) {
      const cmd =
        step.kind === "repin-rename-map"
          ? "<repin rename map by lineSha256>"
          : (step.command ?? []).join(" ");
      console.log(`  [${step.stage}] ${step.label}: ${cmd}`);
    }
    return;
  }

  for (const step of plan) {
    const startedAt = performance.now();
    console.log(`[sync-censuses:${step.stage}] ${step.label}...`);
    if (step.kind === "repin-rename-map") {
      const updatedRows = repinDomainClaimRenameMap(options.rootDir);
      console.log(`  -> repinned ${updatedRows} row(s) in rename map`);
      continue;
    }

    const command = step.command ?? [];
    const result = spawnSync(command[0]!, command.slice(1), {
      cwd: options.rootDir,
      stdio: "inherit",
      env: process.env,
    });
    const elapsedSec = ((performance.now() - startedAt) / 1000).toFixed(1);
    if (result.status !== 0) {
      throw new Error(
        `sync-censuses step "${step.label}" failed with exit code ${result.status ?? 1} after ${elapsedSec}s`,
      );
    }
    console.log(`  -> ok (${elapsedSec}s)`);
  }

  console.log(`[sync-censuses:format] oxfmt --write on modified census JSON files...`);
  const statusResult = spawnSync("git", ["diff", "--name-only", "--", "*.json", "*.md"], {
    cwd: options.rootDir,
    encoding: "utf8",
  });
  const modified = (statusResult.stdout ?? "")
    .split(/\r?\n/u)
    .map((line) => line.trim())
    .filter((file) => file.length > 0 && existsSync(path.join(options.rootDir, file)));
  if (modified.length > 0) {
    const fmt = spawnSync("pnpm", ["exec", "oxfmt", "--write", ...modified], {
      cwd: options.rootDir,
      stdio: "inherit",
      env: process.env,
    });
    if (fmt.status !== 0) {
      throw new Error(`sync-censuses oxfmt failed with exit code ${fmt.status ?? 1}`);
    }
  }
  console.log(`sync-censuses (${options.profile}): complete.`);
}
