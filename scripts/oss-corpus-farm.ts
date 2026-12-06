import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { resolveUnmigratedScanRootForScanner } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest";
import { runCheckerCli } from "./lib/run-omena-cli-checker";
import { formatGeneratedJson } from "./generated-json";
import { listLocalWorkspaceCorpusFiles } from "./lib/oss-corpus-local-workspace-files";

type Dialect = "css" | "scss" | "less" | "sass";
type ExpectationKind =
  | "static-must-match"
  | "expected-sound-bail"
  | "parser-recovery"
  | "out-of-scope"
  | "finding-census";
type Stage = "stage1-advisory" | "stage2-blocking";
type DiffKind = "pass" | "missing-baseline" | "pin-change" | "regression";

interface ExternalCorpusDifferentialManifestV1 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly mode: string;
  readonly selectionCriteria: OssCorpusFarmSelectionCriteriaV0;
  readonly lintCensus: RealWorkspaceLintCensusManifestV0;
  readonly rankedSetLossCensus: RankedSetLossCensusManifestV0;
  readonly fixtures: readonly ExternalCorpusEnvelopeV1[];
}

interface RealWorkspaceLintCensusManifestV0 {
  readonly policyPath: string;
  readonly coveragePath: string;
  readonly reportPath: string;
  readonly fixedTimeBudgetSeconds: number;
  readonly perSourceFileBudgetSeconds: number;
  readonly perStyleFileBudgetSeconds: number;
  readonly githubActionsTimeBudgetMultiplier: number;
}

interface RankedSetLossCensusManifestV0 {
  readonly reportPath: string;
}

type CascadeRankedSetLossClassV0 =
  | "axisWinnerInexact"
  | "noStrictAxisDominance"
  | "singleInexactCandidate"
  | {
      readonly recoverableAxisDominant: { readonly axis: string };
    };

interface CascadeKeyAxisOrderArtifactV0 {
  readonly schemaVersion: "0";
  readonly product: "omena-cascade.key-axis-order";
  readonly axisOrder: readonly string[];
  readonly rankedSetPrefixAxisVocabulary: readonly string[];
}

interface CascadeRankedSetLossCandidateV0 {
  readonly declarationId: string;
  readonly level:
    | "userAgentNormal"
    | "userNormal"
    | "authorNormal"
    | "inlineNormal"
    | "animation"
    | "authorImportant"
    | "inlineImportant"
    | "userImportant"
    | "userAgentImportant"
    | "transition";
  readonly layerRank: number;
  readonly scopeProximity: number;
  readonly specificityExactness: "exact" | "inexact";
}

interface CascadeRankedSetLossCaptureRowV0 {
  readonly function: "cascadeProperty" | "cascadePropertyOpenWorld";
  readonly invocationSite: string;
  readonly sourcePath: string;
  readonly property: string;
  readonly declarationIds: readonly string[];
  readonly candidateCount: number;
  readonly candidates: readonly CascadeRankedSetLossCandidateV0[];
  readonly classification: CascadeRankedSetLossClassV0;
  readonly finalOutcome: "rankedSet" | "definite";
  readonly definiteWinnerDeclarationId: string | null;
}

interface CascadeRankedSetLossCaptureV0 {
  readonly schemaVersion: "0";
  readonly product: "omena-cascade.ranked-set-loss-capture";
  readonly captureStateRecoveryCount: number;
  readonly measurementInvocationCount: number;
  readonly rankedSetOutcomeCount: number;
  readonly recoveredDefiniteOutcomeCount: number;
  readonly multiCandidateInexactRankedSetCount: number;
  readonly rows: readonly CascadeRankedSetLossCaptureRowV0[];
}

interface RankedSetLossCensusArtifactV0 {
  readonly schemaVersion: "0";
  readonly product: "omena-diff-test.ranked-set-loss-census";
  readonly generatedBy: "scripts/oss-corpus-farm.ts";
  readonly corpusManifestPath: "rust/crates/omena-diff-test/oss-corpus-farm/manifest.json";
  readonly limitations: readonly string[];
  readonly entryCount: number;
  readonly captureStateRecoveryCount: number;
  readonly measurementInvocationCount: number;
  readonly rankedSetOutcomeCount: number;
  readonly recoveredDefiniteOutcomeCount: number;
  readonly multiCandidateInexactRankedSetCount: number;
  readonly layerSyntaxFileCount: number;
  readonly importantSyntaxFileCount: number;
  readonly scopeSyntaxFileCount: number;
  readonly rowCount: number;
  readonly recoverableCount: number;
  readonly undecidableCount: number;
  readonly classCounts: Readonly<Record<string, number>>;
  readonly functionPopulations: Readonly<Record<string, number>>;
  readonly invocationSitePopulations: Readonly<Record<string, number>>;
  readonly decidingAxisCounts: Readonly<Record<string, number>>;
  readonly observedCascadeLevelCounts: Readonly<Record<string, number>>;
  readonly unclassifiedInvocationCount: number;
  readonly entries: readonly {
    readonly id: string;
    readonly captureStateRecoveryCount: number;
    readonly measurementInvocationCount: number;
    readonly rankedSetOutcomeCount: number;
    readonly recoveredDefiniteOutcomeCount: number;
    readonly multiCandidateInexactRankedSetCount: number;
    readonly rowCount: number;
    readonly rows: readonly CascadeRankedSetLossCaptureRowV0[];
  }[];
}

const cascadeLevelVocabulary = [
  "userAgentNormal",
  "userNormal",
  "authorNormal",
  "inlineNormal",
  "animation",
  "authorImportant",
  "inlineImportant",
  "userImportant",
  "userAgentImportant",
  "transition",
] as const;

interface OssCorpusFarmSelectionCriteriaV0 {
  readonly minimumDialectCount: number;
  readonly maxSparsePathCountPerEntry: number;
  readonly maxChunkSourceBytes: number;
  readonly maxSelectedWorktreeFiles: number;
  readonly maxSelectedWorktreeBytes: number;
}

interface ExternalCorpusEnvelopeV1 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly stage: Stage;
  readonly dialect?: Dialect;
  readonly expectationKind?: ExpectationKind;
  readonly lintScaleFloor?: {
    readonly styleFileCount: number;
    readonly sourceFileCount: number;
  };
  readonly source: PinnedRepositoryCorpusSourceV1 | LocalWorkspaceCorpusSourceV1;
  readonly generation: {
    readonly tool: string;
    readonly selectionPath: string;
    readonly oraclePinRefs?: readonly string[];
  };
  readonly provenance?: {
    readonly generationTool: string;
    readonly selectionPath: string;
    readonly oraclePinRefs: readonly string[];
  };
  readonly chunks: readonly {
    readonly chunkId: string;
    readonly path: string;
    readonly sha256: string;
    readonly fixtureCount: number;
  }[];
}

interface PinnedRepositoryCorpusSourceV1 {
  readonly kind: "pinned-repository";
  readonly repository: string;
  readonly pin: string;
  readonly sparsePaths: readonly string[];
  readonly helperClasses: readonly string[];
  readonly layoutDependentHelpersExcluded: readonly string[];
}

interface LocalWorkspaceCorpusSourceV1 {
  readonly kind: "local-workspace";
  readonly workspacePath: string;
}

interface LocalWorkspaceSelectionV0 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly id: string;
  readonly sourceKind: "local-workspace";
  readonly workspacePath: string;
  readonly includedExtensions: readonly string[];
  readonly selectedFileCount: number;
}

interface RealWorkspaceLintCensusPolicyV0 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly generatedBy: string;
  readonly entries: readonly RealWorkspaceLintCensusPolicyEntryV0[];
  readonly knownFalsePositiveClasses: readonly KnownFalsePositiveClassV0[];
  readonly zeroBudgetClasses: readonly ZeroBudgetClassV0[];
}

interface RealWorkspaceLintCensusPolicyEntryV0 {
  readonly id: string;
  readonly truePositivePins: readonly FindingPinV0[];
  readonly knownFalsePositivePins: readonly KnownFalsePositivePinV0[];
}

interface FindingPinV0 {
  readonly ruleId: string;
  readonly filePath: string;
  readonly range: LintRangeV0;
  readonly messageSha256: string;
}

interface KnownFalsePositivePinV0 extends FindingPinV0 {
  readonly causeClass: string;
}

interface KnownFalsePositiveClassV0 {
  readonly ruleId: string;
  readonly causeClass: string;
  readonly baselineCount: number;
  readonly firstSeen: string;
  readonly owner: string;
  readonly adjudicationNote: string;
}

interface ZeroBudgetClassV0 {
  readonly ruleId: string;
  readonly causeClass: string;
  readonly ownerCommits: readonly string[];
  readonly matcher:
    | { readonly kind: "declaration-pairs"; readonly values: readonly string[] }
    | { readonly kind: "specifier-prefixes"; readonly prefixes: readonly string[] };
}

interface LintRangeV0 {
  readonly start: { readonly line: number; readonly character: number };
  readonly end: { readonly line: number; readonly character: number };
}

interface ProductLintFindingV0 {
  readonly filePath: string;
  readonly ruleId: string;
  readonly severity: string;
  readonly range: LintRangeV0;
  readonly message: string;
}

interface ProductLintReportV0 {
  readonly styleFileCount: number;
  readonly sourceFileCount: number;
  readonly findingCount: number;
  readonly tiers: readonly { readonly findings: readonly ProductLintFindingV0[] }[];
}

interface ProductLintEnvelopeV0 {
  readonly product: string;
  readonly payload: ProductLintReportV0;
}

interface NormalizedLintFindingV0 extends FindingPinV0 {
  readonly severity: string;
}

interface RealWorkspaceLintCensusReportV0 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly generatedBy: string;
  readonly coverageDigest: string;
  readonly policyDigest: string;
  readonly entryCount: number;
  readonly totalFindingCount: number;
  readonly truePositiveCount: number;
  readonly knownFalsePositiveCount: number;
  readonly unclassifiedCount: number;
  readonly zeroBudgetViolationCount: number;
  readonly entries: readonly RealWorkspaceLintCensusEntryReportV0[];
}

interface RealWorkspaceLintCensusEntryReportV0 {
  readonly id: string;
  readonly corpusDigest: string;
  readonly styleFileCount: number;
  readonly sourceFileCount: number;
  readonly findingCount: number;
  readonly truePositiveCount: number;
  readonly knownFalsePositiveCount: number;
  readonly unclassifiedCount: number;
  readonly zeroBudgetViolationCount: number;
  readonly findingCountsByRule: Readonly<Record<string, number>>;
  readonly knownFalsePositiveCountsByClass: Readonly<Record<string, number>>;
}

interface BaselineLedgerV0 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly generatedBy: string;
  readonly baselines: readonly BaselineRecordV0[];
}

interface BaselineRecordV0 {
  readonly id: string;
  readonly repository: string;
  readonly pin: string;
  readonly factSetHash: string;
  readonly factCount: number;
}

interface CheckerReportV1 {
  readonly sourceFiles?: readonly string[];
  readonly styleFiles?: readonly string[];
  readonly summary?: {
    readonly warnings?: number;
    readonly hints?: number;
    readonly total?: number;
  };
  readonly findings?: readonly {
    readonly code?: string;
    readonly severity?: string;
    readonly message?: string;
    readonly filePath?: string;
    readonly range?: unknown;
  }[];
}

interface FactSetRecordV0 extends BaselineRecordV0 {
  readonly canonicalJson: string;
}

interface FarmReportV0 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly entryCount: number;
  readonly comparedCount: number;
  readonly passCount: number;
  readonly pinChangeCount: number;
  readonly regressionCount: number;
  readonly missingBaselineCount: number;
  readonly reports: readonly FarmEntryReportV0[];
}

interface FarmEntryReportV0 {
  readonly id: string;
  readonly repository: string;
  readonly pin: string;
  readonly factSetHash: string;
  readonly factCount: number;
  readonly diffKind: DiffKind;
}

interface RegressionManifestV0 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly fixtures: readonly RegressionManifestFixtureV0[];
}

interface RegressionManifestFixtureV0 {
  readonly id: string;
  readonly path: string;
  readonly status: string;
  readonly issue?: {
    readonly repository: string;
    readonly number: number;
  };
  readonly sourceProvenance?: {
    readonly repository: string;
    readonly pin: string;
  };
  readonly minimization?: string;
}

const repoRoot = process.cwd();
const farmRoot = path.join(repoRoot, "rust/crates/omena-diff-test/oss-corpus-farm");
const manifestPath = path.join(farmRoot, "manifest.json");
const baselinePath = path.join(farmRoot, "baselines.json");
const reportPath = path.join(farmRoot, "report.json");
const rankedSetLossCensusPath = path.join(farmRoot, "ranked-set-loss-census.json");
const cascadeKeyAxisOrderPath = path.join(
  repoRoot,
  "rust/crates/omena-cascade/data/cascade-key-axis-order.json",
);
const regressionRoot = path.join(repoRoot, "rust/crates/omena-diff-test/regressions");
const regressionManifestPath = path.join(regressionRoot, "manifest.json");
const rawCaptureRoot = process.env.OMENA_OSS_CORPUS_CAPTURE_DIR
  ? path.resolve(repoRoot, process.env.OMENA_OSS_CORPUS_CAPTURE_DIR)
  : regressionRoot;

const args = new Set(process.argv.slice(2));

void (async () => {
  if (args.has("--classifier-fixture")) {
    process.stdout.write(`${JSON.stringify(classifierFixtureReport())}\n`);
    return;
  }
  if (args.has("--path-policy-fixture")) {
    const candidates = ["src", "src/styles", ".", "", "../outside", "/absolute"];
    process.stdout.write(
      `${JSON.stringify(candidates.map((candidate) => [candidate, isBoundedPath(candidate)]))}\n`,
    );
    return;
  }

  if (args.has("--determinism-fixture")) {
    const fixturePath = valueAfter("--determinism-fixture");
    await checkDeterministicProjection(path.resolve(repoRoot, fixturePath));
    return;
  }

  const manifest = readManifest();
  assertManifest(manifest);

  if (args.has("--ranked-set-loss-census") || args.has("--write-ranked-set-loss-census")) {
    const report = runRankedSetLossCensus(manifest);
    const rendered = await formatGeneratedJson(
      path.relative(repoRoot, rankedSetLossCensusPath),
      report,
    );
    if (args.has("--write-ranked-set-loss-census")) {
      writeFileSync(rankedSetLossCensusPath, rendered);
    } else {
      assert.ok(existsSync(rankedSetLossCensusPath), "ranked-set loss census must be committed");
      assert.deepEqual(
        JSON.parse(readFileSync(rankedSetLossCensusPath, "utf8")),
        report,
        "ranked-set loss census drifted; regenerate it with --write-ranked-set-loss-census",
      );
    }
    process.stdout.write(rendered);
    return;
  }

  if (args.has("--lint-census") || args.has("--write-lint-census")) {
    const { lintReport, rankedSetLossReport } = runRealWorkspaceCensuses(manifest);
    const reportPathForManifest = resolveFarmPath(manifest.lintCensus.reportPath);
    const rendered = await formatGeneratedJson(
      path.relative(repoRoot, reportPathForManifest),
      lintReport,
    );
    const rankedSetLossRendered = await formatGeneratedJson(
      path.relative(repoRoot, rankedSetLossCensusPath),
      rankedSetLossReport,
    );
    if (args.has("--write-lint-census")) {
      writeFileSync(reportPathForManifest, rendered);
      writeFileSync(rankedSetLossCensusPath, rankedSetLossRendered);
    } else {
      assert.ok(existsSync(reportPathForManifest), "lint census report must be committed");
      assert.equal(
        readFileSync(reportPathForManifest, "utf8"),
        rendered,
        "real-workspace lint census report drifted; regenerate it with --write-lint-census",
      );
      assert.ok(existsSync(rankedSetLossCensusPath), "ranked-set loss census must be committed");
      assert.deepEqual(
        JSON.parse(readFileSync(rankedSetLossCensusPath, "utf8")),
        rankedSetLossReport,
        "ranked-set loss census drifted; regenerate it with --write-lint-census",
      );
    }
    process.stdout.write(rendered);
    return;
  }

  if (args.has("--write-baseline")) {
    const fresh = await runFarm(manifest.fixtures);
    writeBaselines(fresh);
    writeReport(buildReport(fresh, fresh));
    return;
  }

  const baselines = readJson<BaselineLedgerV0>(baselinePath);
  assert.equal(baselines.schemaVersion, "0");
  assert.equal(baselines.product, "omena-diff-test.oss-corpus-farm.baselines");
  const fresh = await runFarm(manifest.fixtures);
  const report = buildReport(fresh, baselines.baselines);
  writeFileSync(reportPath, `${JSON.stringify(report, null, 2)}\n`);
  process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);

  const failures = report.reports.filter((entry) => entry.diffKind !== "pass");
  assert.deepEqual(
    failures,
    [],
    `oss corpus farm detected baseline differences:\n${JSON.stringify(failures, null, 2)}`,
  );
})();

async function checkDeterministicProjection(workspaceRoot: string): Promise<void> {
  assert.ok(existsSync(workspaceRoot), `determinism fixture must exist: ${workspaceRoot}`);
  const left = await projectWorkspaceFactSet({
    id: "local-determinism-fixture",
    repository: "local",
    pin: "local@0000000000000000000000000000000000000000",
    checkoutDir: workspaceRoot,
  });
  const right = await projectWorkspaceFactSet({
    id: "local-determinism-fixture",
    repository: "local",
    pin: "local@0000000000000000000000000000000000000000",
    checkoutDir: workspaceRoot,
  });
  assert.equal(left.factSetHash, right.factSetHash);
  assert.ok(left.factCount > 0, "deterministic fixture must produce at least one fact");
  process.stdout.write(
    `${JSON.stringify(
      {
        product: "omena-diff-test.oss-corpus-farm.determinism",
        factSetHash: left.factSetHash,
        factCount: left.factCount,
      },
      null,
      2,
    )}\n`,
  );
}

function runRealWorkspaceLintCensus(
  manifest: ExternalCorpusDifferentialManifestV1,
  onRankedSetLossCapture?: (id: string, capture: CascadeRankedSetLossCaptureV0) => void,
): RealWorkspaceLintCensusReportV0 {
  assertWorkspaceLintScanShape();
  assertWorkspaceStyleDiagnosticsSharedWalkShape();
  const policyPath = resolveFarmPath(manifest.lintCensus.policyPath);
  const coveragePath = resolveFarmPath(manifest.lintCensus.coveragePath);
  const policy = readJson<RealWorkspaceLintCensusPolicyV0>(policyPath);
  assertRealWorkspaceLintCensusPolicy(policy, manifest);
  assertRealWorkspaceLintCensusCoverage(coveragePath, manifest);

  const policyEntries = policy.entries.map((entry) => ({
    ...entry,
    truePositivePins: [...entry.truePositivePins],
    knownFalsePositivePins: [...entry.knownFalsePositivePins],
  }));
  const knownFalsePositiveClasses = policy.knownFalsePositiveClasses.map((entry) => ({ ...entry }));
  if (args.has("--inject-lint-census-tp-pin-removal")) {
    const first = policyEntries.find((entry) => entry.truePositivePins.length > 0);
    assert.ok(first, "fault injection requires a true-positive pin");
    first.truePositivePins = first.truePositivePins.slice(1);
  }
  if (args.has("--inject-lint-census-ratchet-increase")) {
    const first = knownFalsePositiveClasses[0];
    assert.ok(first, "fault injection requires a known false-positive class");
    first.baselineCount += 1;
  }

  const effectivePolicy: RealWorkspaceLintCensusPolicyV0 = {
    ...policy,
    entries: policyEntries,
    knownFalsePositiveClasses,
  };
  assertRealWorkspaceLintCensusPolicy(effectivePolicy, manifest);

  const omenaBinary = resolveOmenaBinary();
  const requestedEntryId = optionalValueAfter("--lint-census-entry");
  const localEntries = manifest.fixtures
    .filter(isLocalLintCensusEntry)
    .filter((entry) => !requestedEntryId || entryId(entry) === requestedEntryId);
  if (requestedEntryId) {
    assert.equal(
      localEntries.length,
      1,
      `requested lint census entry must exist: ${requestedEntryId}`,
    );
  }
  const entryReports = localEntries.map((entry) => {
    const policyEntry = effectivePolicy.entries.find(
      (candidate) => candidate.id === entryId(entry),
    );
    assert.ok(policyEntry, `${entryId(entry)} must have a lint census policy entry`);
    return runRealWorkspaceLintCensusEntry(
      entry,
      policyEntry,
      effectivePolicy.zeroBudgetClasses,
      manifest.lintCensus,
      omenaBinary,
      onRankedSetLossCapture,
    );
  });

  const totalFindingCount = sumBy(entryReports, (entry) => entry.findingCount);
  const truePositiveCount = sumBy(entryReports, (entry) => entry.truePositiveCount);
  const knownFalsePositiveCount = sumBy(entryReports, (entry) => entry.knownFalsePositiveCount);
  const unclassifiedCount = sumBy(entryReports, (entry) => entry.unclassifiedCount);
  const zeroBudgetViolationCount = sumBy(entryReports, (entry) => entry.zeroBudgetViolationCount);
  assert.equal(
    truePositiveCount + knownFalsePositiveCount,
    totalFindingCount,
    "every product finding must have exactly one reviewed classification",
  );
  assert.equal(unclassifiedCount, 0, "real-workspace lint census found unclassified findings");
  assert.equal(
    zeroBudgetViolationCount,
    0,
    "real-workspace lint census found a zero-budget regression",
  );

  const report: RealWorkspaceLintCensusReportV0 = {
    schemaVersion: "0",
    product: "omena-diff-test.real-workspace-lint-census",
    generatedBy: "scripts/oss-corpus-farm.ts",
    coverageDigest: sha256(readFileSync(coveragePath)),
    policyDigest: sha256(stableStringify(effectivePolicy)),
    entryCount: entryReports.length,
    totalFindingCount,
    truePositiveCount,
    knownFalsePositiveCount,
    unclassifiedCount,
    zeroBudgetViolationCount,
    entries: entryReports,
  };
  assertHonestCensusVocabulary(stableStringify(report));
  return report;
}

function runRankedSetLossCensus(
  manifest: ExternalCorpusDifferentialManifestV1,
): RankedSetLossCensusArtifactV0 {
  return runRealWorkspaceCensuses(manifest).rankedSetLossReport;
}

function runRealWorkspaceCensuses(manifest: ExternalCorpusDifferentialManifestV1): {
  readonly lintReport: RealWorkspaceLintCensusReportV0;
  readonly rankedSetLossReport: RankedSetLossCensusArtifactV0;
} {
  const captures = new Map<string, CascadeRankedSetLossCaptureV0>();
  const lintReport = runRealWorkspaceLintCensus(manifest, (id, capture) => {
    assert.ok(!captures.has(id), `duplicate ranked-set loss capture for ${id}`);
    captures.set(id, capture);
  });
  return {
    lintReport,
    rankedSetLossReport: buildRankedSetLossCensus(manifest, captures),
  };
}

function buildRankedSetLossCensus(
  manifest: ExternalCorpusDifferentialManifestV1,
  captures: ReadonlyMap<string, CascadeRankedSetLossCaptureV0>,
): RankedSetLossCensusArtifactV0 {
  const localEntryIds = manifest.fixtures.filter(isLocalLintCensusEntry).map(entryId);
  assert.deepEqual(
    [...captures.keys()].sort((left, right) => left.localeCompare(right, "en")),
    [...localEntryIds].sort((left, right) => left.localeCompare(right, "en")),
    "ranked-set loss census must reuse every local lint-census entry",
  );
  const entries = localEntryIds.map((id) => {
    const capture = captures.get(id);
    assert.ok(capture, `${id} ranked-set loss capture is missing`);
    assert.equal(capture.schemaVersion, "0");
    assert.equal(capture.product, "omena-cascade.ranked-set-loss-capture");
    return {
      id,
      captureStateRecoveryCount: capture.captureStateRecoveryCount,
      measurementInvocationCount: capture.measurementInvocationCount,
      rankedSetOutcomeCount: capture.rankedSetOutcomeCount,
      recoveredDefiniteOutcomeCount: capture.recoveredDefiniteOutcomeCount,
      multiCandidateInexactRankedSetCount: capture.multiCandidateInexactRankedSetCount,
      rowCount: capture.rows.length,
      rows: capture.rows,
    };
  });
  const rows = entries.flatMap((entry) => entry.rows);
  const measurementInvocationCount = sum(entries.map((entry) => entry.measurementInvocationCount));
  const captureStateRecoveryCount = sum(entries.map((entry) => entry.captureStateRecoveryCount));
  const rankedSetOutcomeCount = sum(entries.map((entry) => entry.rankedSetOutcomeCount));
  const recoveredDefiniteOutcomeCount = sum(
    entries.map((entry) => entry.recoveredDefiniteOutcomeCount),
  );
  const multiCandidateInexactRankedSetCount = sum(
    entries.map((entry) => entry.multiCandidateInexactRankedSetCount),
  );
  const localStyleFiles = manifest.fixtures
    .filter(isLocalLintCensusEntry)
    .flatMap((entry) =>
      listWorkspaceCorpusFiles(path.resolve(repoRoot, entry.source.workspacePath)),
    )
    .filter((filePath) => /\.(?:css|scss|sass|less)$/u.test(filePath));
  const layerSyntaxFileCount = localStyleFiles.filter((filePath) =>
    /@layer\b/u.test(readFileSync(filePath, "utf8")),
  ).length;
  const importantSyntaxFileCount = localStyleFiles.filter((filePath) =>
    /!important\b/iu.test(readFileSync(filePath, "utf8")),
  ).length;
  const scopeSyntaxFileCount = localStyleFiles.filter((filePath) =>
    /@scope\b/u.test(readFileSync(filePath, "utf8")),
  ).length;
  const classCounts = initializedCounts([
    "recoverableAxisDominant",
    "axisWinnerInexact",
    "noStrictAxisDominance",
    "singleInexactCandidate",
  ]);
  const functionPopulations = initializedCounts(["cascadeProperty", "cascadePropertyOpenWorld"]);
  const invocationSitePopulations = initializedCounts([
    "queryRuntimeStateScenarioEvaluation",
    "queryCascadeMarginForEvaluation",
    "collectQueryReplicaEnsembleSiteOutcomes",
    "computeCascadeComputedValue",
    "transformWinnerEqualityFromCascadeOutcome",
    "unclassified",
  ]);
  const cascadeKeyAxisOrder = readJson<CascadeKeyAxisOrderArtifactV0>(cascadeKeyAxisOrderPath);
  assert.equal(cascadeKeyAxisOrder.schemaVersion, "0");
  assert.equal(cascadeKeyAxisOrder.product, "omena-cascade.key-axis-order");
  const decidingAxisCounts = initializedCounts(cascadeKeyAxisOrder.rankedSetPrefixAxisVocabulary);
  const observedCascadeLevelCounts = initializedCounts(cascadeLevelVocabulary);
  for (const row of rows) {
    classCounts[classificationName(row.classification)] += 1;
    functionPopulations[row.function] = (functionPopulations[row.function] ?? 0) + 1;
    invocationSitePopulations[row.invocationSite] =
      (invocationSitePopulations[row.invocationSite] ?? 0) + 1;
    if (typeof row.classification === "object") {
      const decidingAxis = row.classification.recoverableAxisDominant.axis;
      assert.ok(
        Object.hasOwn(decidingAxisCounts, decidingAxis),
        `ranked-set loss row uses an axis outside the emitted prefix vocabulary: ${decidingAxis}`,
      );
      decidingAxisCounts[decidingAxis] += 1;
    }
    for (const candidate of row.candidates) {
      observedCascadeLevelCounts[candidate.level] += 1;
    }
  }
  const recoverableCount = classCounts.recoverableAxisDominant;
  const undecidableCount =
    classCounts.axisWinnerInexact +
    classCounts.noStrictAxisDominance +
    classCounts.singleInexactCandidate;
  assert.equal(
    recoverableCount + undecidableCount,
    rows.length,
    "ranked-set loss classes must partition every captured row",
  );
  assert.equal(
    rows.length,
    rankedSetOutcomeCount + recoveredDefiniteOutcomeCount,
    "captured rows must partition into unresolved RankedSet and recovered Definite outcomes",
  );
  assert.equal(
    recoverableCount,
    recoveredDefiniteOutcomeCount,
    "every recovered axis-dominant row must be observed as a product Definite outcome",
  );
  for (const row of rows) {
    const recoverable = typeof row.classification === "object";
    assert.equal(
      row.finalOutcome,
      recoverable ? "definite" : "rankedSet",
      "row classification must agree with the final product outcome",
    );
    assert.equal(
      row.definiteWinnerDeclarationId !== null,
      recoverable,
      "only recovered Definite rows carry a winner identity",
    );
    if (row.definiteWinnerDeclarationId !== null) {
      assert.ok(
        row.declarationIds.includes(row.definiteWinnerDeclarationId),
        "the recovered winner must belong to the measured candidate set",
      );
    }
  }
  const unclassifiedInvocationCount = invocationSitePopulations.unclassified;
  assert.equal(
    captureStateRecoveryCount,
    0,
    "ranked-set capture storage recovery invalidates the bounded census",
  );
  assert.equal(
    unclassifiedInvocationCount,
    0,
    "the bounded corpus reached an unclassified cascade invocation site",
  );

  const limitations = [
    "Counts cover only the bounded local-workspace entries selected by the committed corpus manifest; they are not prevalence estimates.",
    "The capture records inexactness-bail RankedSet outcomes reached during the existing lint workspace walk; callers not reached by that walk have zero observed population.",
    "cascadePropertyOpenWorld has no production caller at this revision, so its observed population is empty by construction.",
    "CascadeAxisPrefixV0::ScopeProximity is retained for 0.x compatibility but is unreachable from the pre-specificity classifier because specificity precedes scope proximity.",
  ];
  if (multiCandidateInexactRankedSetCount === 0) {
    limitations.push(
      "No multi-candidate inexact RankedSet outcome was observed in the bounded corpus.",
      "The strict axis-prefix classifier had zero eligible product executions in the bounded corpus.",
    );
  }
  if (layerSyntaxFileCount === 0) {
    limitations.push("The bounded style corpus contains no @layer declaration or statement.");
  }
  if (
    scopeSyntaxFileCount > 0 &&
    rows.every((row) => row.candidates.every((candidate) => candidate.scopeProximity === 0))
  ) {
    limitations.push(
      "The bounded style corpus contains @scope syntax, but the current query capture projects every candidate at scopeProximity 0; no recovery judgment is made for that compatibility axis.",
    );
  }

  return {
    schemaVersion: "0",
    product: "omena-diff-test.ranked-set-loss-census",
    generatedBy: "scripts/oss-corpus-farm.ts",
    corpusManifestPath: "rust/crates/omena-diff-test/oss-corpus-farm/manifest.json",
    limitations,
    entryCount: entries.length,
    captureStateRecoveryCount,
    measurementInvocationCount,
    rankedSetOutcomeCount,
    recoveredDefiniteOutcomeCount,
    multiCandidateInexactRankedSetCount,
    layerSyntaxFileCount,
    importantSyntaxFileCount,
    scopeSyntaxFileCount,
    rowCount: rows.length,
    recoverableCount,
    undecidableCount,
    classCounts,
    functionPopulations,
    invocationSitePopulations,
    decidingAxisCounts,
    observedCascadeLevelCounts,
    unclassifiedInvocationCount,
    entries,
  };
}

function initializedCounts(keys: readonly string[]): Record<string, number> {
  return Object.fromEntries(keys.map((key) => [key, 0]));
}

function sum(values: readonly number[]): number {
  return values.reduce((total, value) => total + value, 0);
}

function classificationName(classification: CascadeRankedSetLossClassV0): string {
  return typeof classification === "string" ? classification : "recoverableAxisDominant";
}

function runRealWorkspaceLintCensusEntry(
  entry: ExternalCorpusEnvelopeV1 & { readonly source: LocalWorkspaceCorpusSourceV1 },
  policyEntry: RealWorkspaceLintCensusPolicyEntryV0,
  zeroBudgetClasses: readonly ZeroBudgetClassV0[],
  budget: RealWorkspaceLintCensusManifestV0,
  omenaBinary: string,
  onRankedSetLossCapture?: (id: string, capture: CascadeRankedSetLossCaptureV0) => void,
): RealWorkspaceLintCensusEntryReportV0 {
  const id = entryId(entry);
  const workspaceRoot = path.resolve(repoRoot, entry.source.workspacePath);
  assert.ok(existsSync(workspaceRoot), `${id} local workspace must exist`);
  const startedAt = Date.now();
  const captureRoot = onRankedSetLossCapture
    ? mkdtempSync(path.join(tmpdir(), "omena-ranked-set-loss-"))
    : undefined;
  const capturePath = captureRoot ? path.join(captureRoot, "capture.json") : undefined;
  let result: { readonly stdout: string };
  try {
    result = run(
      omenaBinary,
      ["lint", workspaceRoot, "--profile", "recommended", "--json"],
      capturePath ? { OMENA_RANKED_SET_LOSS_CENSUS_PATH: capturePath } : undefined,
    );
    if (capturePath && onRankedSetLossCapture) {
      assert.ok(existsSync(capturePath), `${id} ranked-set loss capture must be written`);
      onRankedSetLossCapture(
        id,
        normalizeRankedSetLossCapture(
          workspaceRoot,
          readJson<CascadeRankedSetLossCaptureV0>(capturePath),
        ),
      );
    }
  } finally {
    if (captureRoot) rmSync(captureRoot, { recursive: true, force: true });
  }
  const elapsedSeconds = (Date.now() - startedAt) / 1000;
  const envelope = JSON.parse(result.stdout) as ProductLintEnvelopeV0;
  assert.equal(envelope.product, "omena-cli.lint", `${id} must use the product lint envelope`);
  const productReport = envelope.payload;
  let productFindings = productReport.tiers.flatMap((tier) => tier.findings);
  if (args.has("--inject-lint-census-finding-drop") && productFindings.length > 0) {
    productFindings = productFindings.slice(1);
  }
  assert.equal(
    productFindings.length,
    productReport.findingCount,
    `${id} flattened findings must equal the product report total`,
  );
  const baseElapsedBudgetSeconds =
    budget.fixedTimeBudgetSeconds +
    budget.perSourceFileBudgetSeconds * productReport.sourceFileCount +
    budget.perStyleFileBudgetSeconds * productReport.styleFileCount;
  const elapsedBudgetSeconds =
    baseElapsedBudgetSeconds *
    (process.env.GITHUB_ACTIONS === "true" ? budget.githubActionsTimeBudgetMultiplier : 1);
  if (entry.lintScaleFloor) {
    assert.ok(
      productReport.styleFileCount >= entry.lintScaleFloor.styleFileCount,
      `${id} style-file count ${productReport.styleFileCount} fell below its ${entry.lintScaleFloor.styleFileCount} scale floor`,
    );
    assert.ok(
      productReport.sourceFileCount >= entry.lintScaleFloor.sourceFileCount,
      `${id} source-file count ${productReport.sourceFileCount} fell below its ${entry.lintScaleFloor.sourceFileCount} scale floor`,
    );
  }
  assert.ok(
    elapsedSeconds <= elapsedBudgetSeconds,
    `${id} lint took ${elapsedSeconds.toFixed(2)}s, exceeding the ${elapsedBudgetSeconds.toFixed(2)}s linear budget`,
  );

  const findings = productFindings.map((finding) => normalizeLintFinding(workspaceRoot, finding));
  const findingKeys = findings.map(findingPinKey);
  assert.equal(new Set(findingKeys).size, findingKeys.length, `${id} findings must be unique`);
  const truePositiveKeys = new Set(policyEntry.truePositivePins.map(findingPinKey));
  const knownFalsePositiveKeys = new Set(policyEntry.knownFalsePositivePins.map(findingPinKey));
  for (const pin of policyEntry.truePositivePins) {
    assert.ok(
      findingKeys.includes(findingPinKey(pin)),
      `${id} true-positive pin disappeared: ${findingPinKey(pin)}`,
    );
  }
  for (const pin of policyEntry.knownFalsePositivePins) {
    assert.ok(
      findingKeys.includes(findingPinKey(pin)),
      `${id} known false-positive pin changed without ledger review: ${findingPinKey(pin)}`,
    );
  }

  let truePositiveCount = 0;
  let knownFalsePositiveCount = 0;
  let unclassifiedCount = 0;
  let zeroBudgetViolationCount = 0;
  const knownFalsePositiveCountsByClass = new Map<string, number>();
  for (const finding of findings) {
    const key = findingPinKey(finding);
    const truePositive = truePositiveKeys.has(key);
    const knownFalsePositive = knownFalsePositiveKeys.has(key);
    assert.ok(
      !(truePositive && knownFalsePositive),
      `${id} finding cannot be both true-positive and known false-positive: ${key}`,
    );
    const zeroBudgetClass = zeroBudgetClasses.find((candidate) =>
      findingMatchesZeroBudgetClass(workspaceRoot, finding, candidate),
    );
    if (zeroBudgetClass) {
      zeroBudgetViolationCount += 1;
      process.stderr.write(
        `${id}: zero-budget ${zeroBudgetClass.ruleId}/${zeroBudgetClass.causeClass}: ${finding.filePath}\n`,
      );
      continue;
    }
    if (truePositive) {
      truePositiveCount += 1;
      continue;
    }
    if (knownFalsePositive) {
      knownFalsePositiveCount += 1;
      const pin = policyEntry.knownFalsePositivePins.find(
        (candidate) => findingPinKey(candidate) === key,
      );
      assert.ok(pin, `${id} known false-positive finding must have a reviewed pin`);
      const classKey = `${pin.ruleId}/${pin.causeClass}`;
      knownFalsePositiveCountsByClass.set(
        classKey,
        (knownFalsePositiveCountsByClass.get(classKey) ?? 0) + 1,
      );
      continue;
    }
    unclassifiedCount += 1;
    process.stderr.write(`${id}: unclassified ${key}\n`);
  }

  const findingCountsByRule = Object.fromEntries(
    [...new Set(findings.map((finding) => finding.ruleId))]
      .sort((left, right) => left.localeCompare(right, "en"))
      .map((ruleId) => [ruleId, findings.filter((finding) => finding.ruleId === ruleId).length]),
  );
  process.stderr.write(
    `${id}: ${productReport.findingCount} findings over ${productReport.sourceFileCount} source files in ${elapsedSeconds.toFixed(2)}s (budget ${elapsedBudgetSeconds.toFixed(2)}s)\n`,
  );
  return {
    id,
    corpusDigest: workspaceContentDigest(workspaceRoot),
    styleFileCount: productReport.styleFileCount,
    sourceFileCount: productReport.sourceFileCount,
    findingCount: productReport.findingCount,
    truePositiveCount,
    knownFalsePositiveCount,
    unclassifiedCount,
    zeroBudgetViolationCount,
    findingCountsByRule,
    knownFalsePositiveCountsByClass: Object.fromEntries(
      [...knownFalsePositiveCountsByClass.entries()].sort(([left], [right]) =>
        left.localeCompare(right, "en"),
      ),
    ),
  };
}

function normalizeRankedSetLossCapture(
  workspaceRoot: string,
  capture: CascadeRankedSetLossCaptureV0,
): CascadeRankedSetLossCaptureV0 {
  const absoluteInlineStylePrefix = `inline-style:${workspaceRoot}${path.sep}`;
  const repositoryWorkspacePath = path.relative(repoRoot, workspaceRoot).split(path.sep).join("/");
  const normalizeDeclarationId = (declarationId: string): string => {
    if (!declarationId.startsWith(absoluteInlineStylePrefix)) return declarationId;
    const workspaceRelativeSuffix = declarationId
      .slice(absoluteInlineStylePrefix.length)
      .split(path.sep)
      .join("/");
    return `inline-style:${repositoryWorkspacePath}/${workspaceRelativeSuffix}`;
  };
  return {
    ...capture,
    rows: capture.rows.map((row) => ({
      ...row,
      declarationIds: row.declarationIds.map(normalizeDeclarationId),
      definiteWinnerDeclarationId:
        row.definiteWinnerDeclarationId === null
          ? null
          : normalizeDeclarationId(row.definiteWinnerDeclarationId),
      candidates: row.candidates.map((candidate) => ({
        ...candidate,
        declarationId: normalizeDeclarationId(candidate.declarationId),
      })),
    })),
  };
}

function assertRealWorkspaceLintCensusPolicy(
  policy: RealWorkspaceLintCensusPolicyV0,
  manifest: ExternalCorpusDifferentialManifestV1,
): void {
  assert.equal(policy.schemaVersion, "0");
  assert.equal(policy.product, "omena-diff-test.real-workspace-lint-census-policy");
  assert.equal(policy.generatedBy, "reviewed finding adjudication");
  assertHonestCensusVocabulary(stableStringify(policy));
  const localEntryIds = manifest.fixtures
    .filter(isLocalLintCensusEntry)
    .map(entryId)
    .sort((left, right) => left.localeCompare(right, "en"));
  const policyEntryIds = policy.entries
    .map((entry) => entry.id)
    .sort((left, right) => left.localeCompare(right, "en"));
  assert.deepEqual(
    policyEntryIds,
    localEntryIds,
    "lint census policy must cover every local entry",
  );
  assert.ok(localEntryIds.length >= 2, "lint census requires at least two local workspaces");

  const allTruePositiveKeys = policy.entries.flatMap((entry) =>
    entry.truePositivePins.map((pin) => `${entry.id}:${findingPinKey(pin)}`),
  );
  const allKnownFalsePositiveKeys = policy.entries.flatMap((entry) =>
    entry.knownFalsePositivePins.map((pin) => `${entry.id}:${findingPinKey(pin)}`),
  );
  assert.equal(
    new Set(allTruePositiveKeys).size,
    allTruePositiveKeys.length,
    "true-positive pins must be unique",
  );
  assert.equal(
    new Set(allKnownFalsePositiveKeys).size,
    allKnownFalsePositiveKeys.length,
    "known false-positive pins must be unique",
  );
  assert.deepEqual(
    allTruePositiveKeys.filter((key) => new Set(allKnownFalsePositiveKeys).has(key)),
    [],
    "classification buckets must be disjoint",
  );
  for (const entry of policy.entries) {
    assert.ok(entry.truePositivePins.length > 0, `${entry.id} must pin a genuine finding`);
  }

  const knownClassKeys = policy.knownFalsePositiveClasses.map(
    (entry) => `${entry.ruleId}/${entry.causeClass}`,
  );
  assert.equal(
    new Set(knownClassKeys).size,
    knownClassKeys.length,
    "known false-positive class rows must be unique",
  );
  for (const knownClass of policy.knownFalsePositiveClasses) {
    assert.ok(knownClass.adjudicationNote.trim().length > 0);
    assert.ok(knownClass.owner.trim().length > 0);
    const pins = policy.entries.flatMap((entry) =>
      entry.knownFalsePositivePins.filter(
        (pin) => pin.ruleId === knownClass.ruleId && pin.causeClass === knownClass.causeClass,
      ),
    );
    assert.equal(
      knownClass.baselineCount,
      pins.length,
      `${knownClass.ruleId}/${knownClass.causeClass} baseline must equal its reviewed pins`,
    );
  }
  for (const pin of policy.entries.flatMap((entry) => entry.knownFalsePositivePins)) {
    assert.ok(
      policy.knownFalsePositiveClasses.some(
        (candidate) => candidate.ruleId === pin.ruleId && candidate.causeClass === pin.causeClass,
      ),
      `known false-positive pin lacks a class ledger row: ${pin.ruleId}/${pin.causeClass}`,
    );
  }
  const zeroClassKeys = policy.zeroBudgetClasses.map(
    (entry) => `${entry.ruleId}/${entry.causeClass}`,
  );
  assert.equal(
    new Set(zeroClassKeys).size,
    zeroClassKeys.length,
    "zero-budget class rows must be unique",
  );
  assert.deepEqual(
    zeroClassKeys.filter((key) => new Set(knownClassKeys).has(key)),
    [],
    "known false-positive and zero-budget class rows must be disjoint",
  );
  for (const zeroClass of policy.zeroBudgetClasses) {
    assert.ok(zeroClass.ownerCommits.length > 0);
    for (const ownerCommit of zeroClass.ownerCommits) {
      assert.match(ownerCommit, /^[0-9a-f]{40}$/u);
    }
  }
}

function assertRealWorkspaceLintCensusCoverage(
  coveragePath: string,
  manifest: ExternalCorpusDifferentialManifestV1,
): void {
  const coverage = readJson<{
    readonly schemaVersion: string;
    readonly product: string;
    readonly entries: readonly { readonly id: string }[];
    readonly covered: readonly unknown[];
    readonly notCovered: readonly unknown[];
  }>(coveragePath);
  assert.equal(coverage.schemaVersion, "0");
  assert.equal(coverage.product, "omena-diff-test.real-workspace-lint-census-coverage");
  const localEntryIds = manifest.fixtures
    .filter(isLocalLintCensusEntry)
    .map(entryId)
    .sort((left, right) => left.localeCompare(right, "en"));
  assert.deepEqual(
    coverage.entries
      .map((entry) => entry.id)
      .sort((left, right) => left.localeCompare(right, "en")),
    localEntryIds,
    "lint census coverage must enumerate every local workspace",
  );
  assert.ok(coverage.covered.length > 0, "lint census coverage must name covered shapes");
  assert.ok(coverage.notCovered.length > 0, "lint census coverage must name deferred shapes");
  assertHonestCensusVocabulary(stableStringify(coverage));
}

function normalizeLintFinding(
  workspaceRoot: string,
  finding: ProductLintFindingV0,
): NormalizedLintFindingV0 {
  const relativePath = path.relative(workspaceRoot, finding.filePath).split(path.sep).join("/");
  assert.ok(isBoundedPath(relativePath), `finding escaped its workspace: ${finding.filePath}`);
  return {
    ruleId: finding.ruleId,
    filePath: relativePath,
    severity: finding.severity,
    range: finding.range,
    messageSha256: sha256(finding.message),
  };
}

function findingPinKey(finding: FindingPinV0): string {
  return stableStringify({
    filePath: finding.filePath,
    messageSha256: finding.messageSha256,
    range: finding.range,
    ruleId: finding.ruleId,
  });
}

function findingMatchesZeroBudgetClass(
  workspaceRoot: string,
  finding: NormalizedLintFindingV0,
  zeroClass: ZeroBudgetClassV0,
): boolean {
  if (finding.ruleId !== zeroClass.ruleId) return false;
  const sourceText = sourceTextForFinding(workspaceRoot, finding);
  if (zeroClass.matcher.kind === "specifier-prefixes") {
    const specifier = sourceText.replace(/["']/gu, "").trim();
    return zeroClass.matcher.prefixes.some((prefix) => specifier.startsWith(prefix));
  }
  const colon = sourceText.indexOf(":");
  if (colon < 0) return false;
  const declaration = {
    property: sourceText.slice(0, colon).trim().toLowerCase(),
    value: sourceText
      .slice(colon + 1)
      .replace(/;\s*$/u, "")
      .trim()
      .toLowerCase(),
  };
  return zeroClass.matcher.values.some(
    (value) => `${declaration.property}:${declaration.value}` === value.toLowerCase(),
  );
}

function sourceTextForFinding(workspaceRoot: string, finding: NormalizedLintFindingV0): string {
  const lines = readFileSync(path.join(workspaceRoot, finding.filePath), "utf8").split(/\r?\n/u);
  const { start, end } = finding.range;
  if (start.line === end.line) {
    return (lines[start.line] ?? "").slice(start.character, end.character);
  }
  return [
    (lines[start.line] ?? "").slice(start.character),
    ...lines.slice(start.line + 1, end.line),
    (lines[end.line] ?? "").slice(0, end.character),
  ].join("\n");
}

function workspaceContentDigest(workspaceRoot: string): string {
  const files = listWorkspaceCorpusFiles(workspaceRoot);
  const payload = files.map((filePath) => ({
    path: path.relative(workspaceRoot, filePath).split(path.sep).join("/"),
    sha256: sha256(readFileSync(filePath)),
  }));
  return sha256(stableStringify(payload));
}

function listWorkspaceCorpusFiles(root: string): string[] {
  return listLocalWorkspaceCorpusFiles(repoRoot, root);
}

function resolveOmenaBinary(): string {
  const explicit = optionalValueAfter("--omena-bin") ?? process.env.OMENA_LINT_CENSUS_BINARY;
  if (explicit) {
    const resolved = path.resolve(repoRoot, explicit);
    assert.ok(existsSync(resolved), `omena lint census binary does not exist: ${resolved}`);
    return resolved;
  }
  run("cargo", [
    "build",
    "--quiet",
    "--manifest-path",
    "rust/Cargo.toml",
    "-p",
    "omena-cli",
    "--bin",
    "omena",
  ]);
  return path.join(
    repoRoot,
    "rust/target/debug",
    process.platform === "win32" ? "omena.exe" : "omena",
  );
}

function assertWorkspaceLintScanShape(): void {
  const lintSource = readFileSync(path.join(repoRoot, "rust/crates/omena-cli/src/lint.rs"), "utf8");
  const diagnosticsSource = readFileSync(
    path.join(repoRoot, "rust/crates/omena-cli/src/diagnostics.rs"),
    "utf8",
  );
  assert.equal(
    (lintSource.match(/workspace_source_diagnostics_summaries\(/gu) ?? []).length,
    1,
    "lint must batch source diagnostics once per workspace",
  );
  assert.equal(
    (lintSource.match(/\bsource_diagnostics_summary\(/gu) ?? []).length,
    0,
    "lint must not call the disk-loading source diagnostic path per file",
  );
  const publicBatchBody = extractDelimitedBody(
    diagnosticsSource,
    "fn workspace_source_diagnostics_summaries(",
  );
  assert.equal(
    (
      publicBatchBody.match(
        /workspace_source_diagnostics_summaries_with_identity_index_mode\(/gu,
      ) ?? []
    ).length,
    1,
    "workspace source diagnostics must delegate once to the identity-index batch helper",
  );
  const batchBody = extractDelimitedBody(
    diagnosticsSource,
    "fn workspace_source_diagnostics_summaries_with_identity_index_mode(",
  );
  const resolutionLoad = batchBody.indexOf("load_omena_query_workspace_style_resolution_inputs(");
  const identityIndexBuild = batchBody.indexOf(
    "build_omena_resolver_style_module_confirmation_identity_index(",
  );
  const sourceLoop = batchBody.indexOf("for source_path in source_paths");
  assert.equal(
    (batchBody.match(/load_omena_query_workspace_style_resolution_inputs\(/gu) ?? []).length,
    1,
    "workspace resolution inputs must load once before the source loop",
  );
  assert.ok(sourceLoop >= 0, "workspace source batch must retain its source loop");
  assert.ok(
    resolutionLoad >= 0 && resolutionLoad < sourceLoop,
    "workspace resolution inputs must be loaded before source iteration",
  );
  assert.equal(
    (batchBody.match(/build_omena_resolver_style_module_confirmation_identity_index\(/gu) ?? [])
      .length,
    1,
    "workspace resolver identity index must build once before the source loop",
  );
  assert.ok(
    resolutionLoad < identityIndexBuild && identityIndexBuild < sourceLoop,
    "workspace resolver identity index must bind loaded resolution inputs before source iteration",
  );
}

function assertWorkspaceStyleDiagnosticsSharedWalkShape(): void {
  const memoSource = readFileSync(
    path.join(repoRoot, "rust/crates/omena-query/src/style/salsa_memo.rs"),
    "utf8",
  );
  const diagnosticsSource = readFileSync(
    path.join(repoRoot, "rust/crates/omena-query/src/style/diagnostics/mod.rs"),
    "utf8",
  );
  const resolverBody = extractDelimitedBody(
    memoSource,
    "fn resolve_committed_workspace_style_diagnostics_from_view_with_external_mode_and_suppression_mode_and_identity_index(",
  );
  const sharedResolverBody = extractDelimitedBody(
    memoSource,
    "fn resolve_committed_workspace_style_diagnostics_from_view_with_external_mode_and_suppression_mode_and_precomputed_unused_selector_and_identity_index(",
  );
  assert.equal(
    (
      resolverBody.match(
        /\bresolve_committed_workspace_style_diagnostics_from_view_with_external_mode_and_suppression_mode_and_precomputed_unused_selector_and_identity_index\(/gu,
      ) ?? []
    ).length,
    1,
    "the default committed path must delegate to the shared-selector resolver once",
  );
  assert.equal(
    (sharedResolverBody.match(/\bmemo_workspace_unused_selector_shared\(/gu) ?? []).length,
    1,
    "committed style diagnostics must consume the workspace-shared selector walk once",
  );
  assert.equal(
    (
      sharedResolverBody.match(
        /\bsummarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_suppression_mode_with_substrate_and_shared\(/gu,
      ) ?? []
    ).length,
    1,
    "committed style diagnostics must dispatch through the shared-pass consumer",
  );
  assert.equal(
    (
      sharedResolverBody.match(
        /\bsummarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_suppression_mode_with_substrate\(/gu,
      ) ?? []
    ).length,
    0,
    "committed style diagnostics must not reopen the target-local source walk",
  );
  assert.equal(
    (sharedResolverBody.match(/\bclassname_transform\.is_none\(\)/gu) ?? []).length,
    1,
    "the shared selector walk must be gated by the classname transform axis",
  );
  assert.equal(
    (sharedResolverBody.match(/\bresolver_identity_index\.is_none\(\)/gu) ?? []).length,
    1,
    "the shared selector walk must be gated by the resolver identity axis",
  );

  const sharedConsumerBody = extractDelimitedBody(
    diagnosticsSource,
    "fn summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs_and_suppression_mode_with_substrate_and_shared",
  );
  assert.equal(
    (
      sharedConsumerBody.match(
        /\bshared_passes\.map\(\|shared\| shared\.unused_selector\(\)\)/gu,
      ) ?? []
    ).length,
    1,
    "the shared-pass consumer must borrow the workspace selector result",
  );
  const memoProviderBody = extractDelimitedBody(
    diagnosticsSource,
    "impl OmenaQueryWorkspaceSharedDiagnosticsV0 for Option<OmenaQueryUnusedSelectorSharedV0>",
  );
  const unusedSelectorMethod = extractDelimitedBody(memoProviderBody, "fn unused_selector");
  assert.match(
    unusedSelectorMethod,
    /^\s*self\s*$/u,
    "the workspace memo provider must return its selector result without cloning",
  );
  assert.equal(
    (
      sharedConsumerBody.match(
        /\bsource_usage::summarize_omena_query_unused_selector_style_diagnostics_with_shared\(/gu,
      ) ?? []
    ).length,
    1,
    "the borrowed workspace result must reach the selector diagnostic renderer",
  );
}

function assertHonestCensusVocabulary(value: string): void {
  for (const forbidden of ["FP-free", "verified clean", "zero false positives"]) {
    assert.ok(!value.includes(forbidden), `census artifacts must not claim ${forbidden}`);
  }
}

function sumBy<T>(values: readonly T[], select: (value: T) => number): number {
  return values.reduce((sum, value) => sum + select(value), 0);
}

async function runFarm(entries: readonly ExternalCorpusEnvelopeV1[]): Promise<FactSetRecordV0[]> {
  const criteria = readManifest().selectionCriteria;
  const tempRoot = realpathSync.native(mkdtempSync(path.join(tmpdir(), "omena-oss-corpus-farm-")));
  try {
    const records: FactSetRecordV0[] = [];
    for (const entry of entries.filter(isPinnedRepositoryEntry)) {
      const id = entryId(entry);
      const checkoutDir = path.join(tempRoot, id);
      checkoutEntry(entry, checkoutDir);
      assertSelectedWorktreeWithinCeiling(entry, checkoutDir, criteria);
      records.push(
        await projectWorkspaceFactSet({
          id,
          repository: entry.source.repository,
          pin: entry.source.pin,
          checkoutDir,
        }),
      );
    }
    return records;
  } finally {
    rmSync(tempRoot, { force: true, recursive: true });
  }
}

function checkoutEntry(
  entry: ExternalCorpusEnvelopeV1 & { readonly source: PinnedRepositoryCorpusSourceV1 },
  checkoutDir: string,
): void {
  const sha = sourceSha(entry.source.pin);
  run("git", ["init", "-q", checkoutDir]);
  run("git", ["-C", checkoutDir, "remote", "add", "origin", entry.source.repository]);
  run("git", ["-C", checkoutDir, "sparse-checkout", "init", "--no-cone"]);
  run("git", ["-C", checkoutDir, "sparse-checkout", "set", ...entry.source.sparsePaths]);
  run("git", ["-C", checkoutDir, "fetch", "--depth", "1", "origin", sha]);
  run("git", ["-C", checkoutDir, "checkout", "-q", "--detach", "FETCH_HEAD"]);
  const actualSha = run("git", ["-C", checkoutDir, "rev-parse", "HEAD"]).stdout.trim();
  assert.equal(actualSha, sha, `${entryId(entry)} checkout did not resolve to the pinned sha`);
}

async function projectWorkspaceFactSet(input: {
  readonly id: string;
  readonly repository: string;
  readonly pin: string;
  readonly checkoutDir: string;
}): Promise<FactSetRecordV0> {
  let stdout = "";
  let stderr = "";
  let exitCode: number;
  try {
    exitCode = await runCheckerCli(
      [input.checkoutDir, "--preset", "ci", "--fail-on", "none", "--format", "json"],
      {
        stdout: (message) => {
          stdout += message;
        },
        stderr: (message) => {
          stderr += message;
        },
        cwd: () => repoRoot,
        listWorkspaceFiles: (workspaceRoot) => listTrackedFiles(workspaceRoot),
      },
    );
  } catch (error) {
    maybeWriteRawReproducer(input, {
      reason: `checker threw: ${(error as Error).message}`,
      exitCode: 1,
      stdoutJson: "not-checked",
    });
    throw error;
  }
  if (exitCode !== 0) {
    maybeWriteRawReproducer(input, {
      reason: `checker exited ${exitCode}\n${stderr}`,
      exitCode,
      stdoutJson: "not-checked",
    });
  }
  assert.equal(exitCode, 0, `${input.id} checker exited ${exitCode}\n${stderr}`);
  let report: CheckerReportV1;
  try {
    report = JSON.parse(stdout) as CheckerReportV1;
  } catch (error) {
    maybeWriteRawReproducer(input, {
      reason: `checker json parse failed: ${(error as Error).message}`,
      exitCode: 0,
      stdoutJson: "unparseable",
    });
    throw error;
  }
  const { facts, contentFactCount } = projectReportFacts(input.checkoutDir, report);
  assert.ok(contentFactCount > 0, `${input.id} produced an empty content-derived fact set`);
  const canonicalJson = stableStringify({
    schemaVersion: "0",
    product: "omena-diff-test.oss-corpus-farm.fact-set",
    id: input.id,
    repository: input.repository,
    pin: input.pin,
    facts,
  });
  return {
    id: input.id,
    repository: input.repository,
    pin: input.pin,
    factSetHash: sha256(canonicalJson),
    factCount: facts.length,
    canonicalJson,
  };
}

function projectReportFacts(
  workspaceRoot: string,
  report: CheckerReportV1,
): { readonly facts: readonly unknown[]; readonly contentFactCount: number } {
  const contentFacts: unknown[] = [];
  for (const filePath of report.sourceFiles ?? []) {
    contentFacts.push({
      kind: "source-file",
      path: relativeWorkspacePath(workspaceRoot, filePath),
    });
  }
  for (const filePath of report.styleFiles ?? []) {
    contentFacts.push({ kind: "style-file", path: relativeWorkspacePath(workspaceRoot, filePath) });
  }
  const facts: unknown[] = [...contentFacts];
  facts.push({
    kind: "summary",
    warnings: report.summary?.warnings ?? 0,
    hints: report.summary?.hints ?? 0,
    total: report.summary?.total ?? 0,
  });
  for (const finding of report.findings ?? []) {
    const findingFact = {
      kind: "finding",
      code: finding.code ?? "",
      severity: finding.severity ?? "",
      message: finding.message ?? "",
      filePath: finding.filePath ? relativeWorkspacePath(workspaceRoot, finding.filePath) : "",
      range: finding.range ?? null,
    };
    contentFacts.push(findingFact);
    facts.push(findingFact);
  }
  return {
    facts: facts.sort((left, right) =>
      stableStringify(left).localeCompare(stableStringify(right), "en"),
    ),
    contentFactCount: contentFacts.length,
  };
}

function buildReport(
  fresh: readonly BaselineRecordV0[],
  baselines: readonly BaselineRecordV0[],
): FarmReportV0 {
  const baselineById = new Map(baselines.map((baseline) => [baseline.id, baseline]));
  const reports = fresh.map((record): FarmEntryReportV0 => {
    const baseline = baselineById.get(record.id);
    const diffKind: DiffKind = !baseline
      ? "missing-baseline"
      : baseline.pin !== record.pin
        ? "pin-change"
        : baseline.factSetHash === record.factSetHash
          ? "pass"
          : "regression";
    return {
      id: record.id,
      repository: record.repository,
      pin: record.pin,
      factSetHash: record.factSetHash,
      factCount: record.factCount,
      diffKind,
    };
  });
  return {
    schemaVersion: "0",
    product: "omena-diff-test.oss-corpus-farm.report",
    entryCount: reports.length,
    comparedCount: reports.filter((entry) => entry.diffKind !== "missing-baseline").length,
    passCount: reports.filter((entry) => entry.diffKind === "pass").length,
    pinChangeCount: reports.filter((entry) => entry.diffKind === "pin-change").length,
    regressionCount: reports.filter((entry) => entry.diffKind === "regression").length,
    missingBaselineCount: reports.filter((entry) => entry.diffKind === "missing-baseline").length,
    reports,
  };
}

function classifierFixtureReport(): FarmReportV0 {
  const record = (id: string, pin: string, factSetHash: string): FactSetRecordV0 => ({
    id,
    repository: "https://github.com/example/project",
    pin,
    factSetHash,
    factCount: 1,
    canonicalJson: "[]",
  });
  const basePin = "example/project@0000000000000000000000000000000000000001";
  const nextPin = "example/project@0000000000000000000000000000000000000002";
  const baselines = [
    record("pass", basePin, "same"),
    record("pin-change", basePin, "same"),
    record("regression", basePin, "before"),
  ];
  const fresh = [
    record("pass", basePin, "same"),
    record("pin-change", nextPin, "same"),
    record("regression", basePin, "after"),
    record("missing-baseline", basePin, "new"),
  ];
  return buildReport(fresh, baselines);
}

function writeBaselines(records: readonly BaselineRecordV0[]): void {
  const ledger: BaselineLedgerV0 = {
    schemaVersion: "0",
    product: "omena-diff-test.oss-corpus-farm.baselines",
    generatedBy: "scripts/oss-corpus-farm.ts",
    baselines: records.map(({ id, repository, pin, factSetHash, factCount }) => ({
      id,
      repository,
      pin,
      factSetHash,
      factCount,
    })),
  };
  writeFileSync(baselinePath, `${JSON.stringify(ledger, null, 2)}\n`);
}

function writeReport(report: FarmReportV0): void {
  writeFileSync(reportPath, `${JSON.stringify(report, null, 2)}\n`);
  process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
}

function readManifest(): ExternalCorpusDifferentialManifestV1 {
  return readJson<ExternalCorpusDifferentialManifestV1>(manifestPath);
}

function assertManifest(manifest: ExternalCorpusDifferentialManifestV1): void {
  assert.equal(manifest.schemaVersion, "0");
  assert.equal(manifest.product, "omena-diff-test.oss-corpus-farm.manifest");
  assert.equal(manifest.mode, "pinned-repo-fact-set");
  assert.ok(manifest.fixtures.length > 0, "oss corpus farm manifest must not be empty");
  assertSelectionCriteria(manifest.selectionCriteria);
  assert.ok(isBoundedPath(manifest.lintCensus.policyPath));
  assert.ok(isBoundedPath(manifest.lintCensus.coveragePath));
  assert.ok(isBoundedPath(manifest.lintCensus.reportPath));
  assert.ok(isBoundedPath(manifest.rankedSetLossCensus.reportPath));
  assert.equal(
    resolveFarmPath(manifest.rankedSetLossCensus.reportPath),
    rankedSetLossCensusPath,
    "ranked-set loss census path must resolve to the committed farm artifact",
  );
  assert.ok(manifest.lintCensus.fixedTimeBudgetSeconds > 0);
  assert.ok(manifest.lintCensus.perSourceFileBudgetSeconds > 0);
  assert.ok(manifest.lintCensus.perStyleFileBudgetSeconds > 0);
  assert.ok(
    manifest.lintCensus.githubActionsTimeBudgetMultiplier >= 1 &&
      manifest.lintCensus.githubActionsTimeBudgetMultiplier <= 2,
    "GitHub Actions lint time multiplier must stay within the bounded runner allowance",
  );
  const dialects = new Set(
    manifest.fixtures.filter(isPinnedRepositoryEntry).map((entry) => entry.dialect),
  );
  assert.ok(
    dialects.size >= manifest.selectionCriteria.minimumDialectCount,
    "oss corpus farm manifest must meet its dialect floor",
  );
  assert.ok(dialects.has("css"), "oss corpus farm manifest must include css");
  assert.ok(dialects.has("scss"), "oss corpus farm manifest must include scss");
  assert.ok(dialects.has("less"), "oss corpus farm manifest must include less");
  for (const entry of manifest.fixtures) {
    if (isPinnedRepositoryEntry(entry)) {
      assert.equal(entry.stage, "stage1-advisory");
      assert.equal(entry.expectationKind, "out-of-scope");
      assert.ok(entry.source.repository.startsWith("https://github.com/"));
      assert.ok(
        isSha(sourceSha(entry.source.pin)),
        `${entryId(entry)} must pin a 40-character sha`,
      );
      assert.ok(entry.source.sparsePaths.length > 0, `${entryId(entry)} must declare sparse paths`);
      assert.ok(
        entry.source.sparsePaths.length <= manifest.selectionCriteria.maxSparsePathCountPerEntry,
        `${entryId(entry)} sparse path count must stay within the manifest ceiling`,
      );
      assert.ok(
        entry.source.sparsePaths.every(isBoundedPath),
        `${entryId(entry)} sparse paths must stay bounded`,
      );
    } else {
      assert.equal(entry.stage, "stage2-blocking");
      assert.equal(entry.expectationKind, "finding-census");
      assert.ok(isBoundedPath(entry.source.workspacePath));
      assert.ok(
        existsSync(path.resolve(repoRoot, entry.source.workspacePath)),
        `${entryId(entry)} local workspace must exist`,
      );
      if (entry.lintScaleFloor) {
        assert.ok(
          entry.lintScaleFloor.styleFileCount >= 50,
          `${entryId(entry)} style-file scale floor must exercise target fan-out`,
        );
        assert.ok(
          entry.lintScaleFloor.sourceFileCount >= 100,
          `${entryId(entry)} source-file scale floor must exercise workspace fan-out`,
        );
      }
    }
    const refs = [
      ...(entry.generation.oraclePinRefs ?? []),
      ...(entry.provenance?.oraclePinRefs ?? []),
    ];
    if (isPinnedRepositoryEntry(entry)) {
      assert.ok(refs.includes("spdx:MIT"), `${entryId(entry)} must record a permissive SPDX id`);
      assert.ok(
        refs.includes(`repo-sha:${sourceSha(entry.source.pin)}`),
        `${entryId(entry)} provenance sha must match source pin`,
      );
    } else {
      assert.ok(
        refs.includes(`repo-path:${entry.source.workspacePath}`),
        `${entryId(entry)} provenance path must match its local workspace`,
      );
    }
    assert.ok(entry.chunks.length > 0, `${entryId(entry)} must declare at least one chunk`);
    for (const chunk of entry.chunks) {
      assert.ok(isBoundedPath(chunk.path), `${chunk.chunkId} chunk path must stay bounded`);
      const chunkPath = path.join(farmRoot, chunk.path);
      assert.ok(existsSync(chunkPath), `${chunk.chunkId} chunk source must exist`);
      assert.ok(
        statSync(chunkPath).size <= manifest.selectionCriteria.maxChunkSourceBytes,
        `${chunk.chunkId} chunk source must stay within the manifest byte ceiling`,
      );
      assert.equal(sha256(readFileSync(chunkPath)), chunk.sha256);
      assert.ok(chunk.fixtureCount > 0, `${chunk.chunkId} fixture count must be non-zero`);
    }
    if (isLocalLintCensusEntry(entry)) {
      assertLocalWorkspaceSelection(entry);
    }
  }
}

function assertLocalWorkspaceSelection(
  entry: ExternalCorpusEnvelopeV1 & { readonly source: LocalWorkspaceCorpusSourceV1 },
): void {
  const selectionPath = path.resolve(repoRoot, entry.generation.selectionPath);
  assert.ok(existsSync(selectionPath), `${entryId(entry)} selection artifact must exist`);
  const committedSelection = readJson<LocalWorkspaceSelectionV0>(selectionPath);
  const selection = args.has("--inject-lint-census-selection-count-increase")
    ? { ...committedSelection, selectedFileCount: committedSelection.selectedFileCount + 1 }
    : committedSelection;
  assert.equal(selection.schemaVersion, "0");
  assert.equal(selection.product, "omena-diff-test.oss-corpus-farm.selection");
  assert.equal(selection.id, entryId(entry));
  assert.equal(selection.sourceKind, "local-workspace");
  assert.equal(selection.workspacePath, entry.source.workspacePath);
  const workspaceRoot = path.resolve(repoRoot, entry.source.workspacePath);
  const selectedFiles = listWorkspaceCorpusFiles(workspaceRoot);
  const selectedExtensions = new Set(selection.includedExtensions);
  assert.ok(selectedExtensions.size > 0, `${entryId(entry)} must name included extensions`);
  for (const filePath of selectedFiles) {
    const extension = path.extname(filePath).slice(1);
    assert.ok(
      selectedExtensions.has(extension),
      `${entryId(entry)} selection omitted the ${extension} extension`,
    );
  }
  assert.equal(
    selection.selectedFileCount,
    selectedFiles.length,
    `${entryId(entry)} selected file count must be source-derived`,
  );
  assert.equal(entry.chunks.length, 1, `${entryId(entry)} local selection must have one chunk`);
  assert.equal(
    entry.chunks[0]?.fixtureCount,
    selectedFiles.length,
    `${entryId(entry)} manifest fixture count must match its selected files`,
  );
  assert.equal(
    path.resolve(farmRoot, entry.chunks[0]?.path ?? ""),
    selectionPath,
    `${entryId(entry)} manifest and generation selection paths must agree`,
  );
}

function assertSelectionCriteria(criteria: OssCorpusFarmSelectionCriteriaV0): void {
  assert.ok(criteria.minimumDialectCount >= 3, "selection criteria must require all seed dialects");
  assert.ok(
    criteria.maxSparsePathCountPerEntry > 0,
    "selection criteria must bound sparse path count",
  );
  assert.ok(criteria.maxChunkSourceBytes > 0, "selection criteria must bound chunk bytes");
  assert.ok(
    criteria.maxSelectedWorktreeFiles > 0,
    "selection criteria must bound selected worktree files",
  );
  assert.ok(
    criteria.maxSelectedWorktreeBytes > 0,
    "selection criteria must bound selected worktree bytes",
  );
}

function assertSelectedWorktreeWithinCeiling(
  entry: ExternalCorpusEnvelopeV1,
  checkoutDir: string,
  criteria: OssCorpusFarmSelectionCriteriaV0,
): void {
  const files = listTrackedFiles(checkoutDir);
  const byteCount = files.reduce((sum, filePath) => sum + statSync(filePath).size, 0);
  assert.ok(
    files.length <= criteria.maxSelectedWorktreeFiles,
    `${entryId(entry)} selected worktree file count ${files.length} exceeds ${criteria.maxSelectedWorktreeFiles}`,
  );
  assert.ok(
    byteCount <= criteria.maxSelectedWorktreeBytes,
    `${entryId(entry)} selected worktree bytes ${byteCount} exceeds ${criteria.maxSelectedWorktreeBytes}`,
  );
}

function maybeWriteRawReproducer(
  input: {
    readonly id: string;
    readonly repository: string;
    readonly pin: string;
    readonly checkoutDir: string;
  },
  event: {
    readonly reason: string;
    readonly exitCode: number;
    readonly stdoutJson: "not-checked" | "unparseable";
  },
): void {
  if (process.env.OMENA_OSS_CORPUS_CAPTURE_RAW !== "1") return;
  const fixtureDir = path.join(rawCaptureRoot, input.id);
  mkdirSync(fixtureDir, { recursive: true });
  const files = listLoadedFiles(input.checkoutDir).slice(0, 64);
  const fixture = [
    `--- expect: raw-reproducer`,
    `repository: ${input.repository}`,
    `pin: ${input.pin}`,
    `minimization: raw`,
    `captureBacklog: PARKED-HRX-DDMIN`,
    `exitCode: ${event.exitCode}`,
    `stdoutJson: ${event.stdoutJson}`,
    `reason: ${event.reason.replace(/\r?\n/gu, " | ")}`,
    ...files.flatMap((filePath) => [
      `--- file: ${relativeWorkspacePath(input.checkoutDir, filePath)} encoding:hex`,
      readFileSync(filePath).toString("hex"),
    ]),
  ].join("\n");
  writeFileSync(path.join(fixtureDir, "fixture.omena"), `${fixture}\n`);
  updateRawCaptureManifest(input);
}

function updateRawCaptureManifest(input: {
  readonly id: string;
  readonly repository: string;
  readonly pin: string;
}): void {
  const manifestPathForCapture =
    rawCaptureRoot === regressionRoot
      ? regressionManifestPath
      : path.join(rawCaptureRoot, "manifest.json");
  const manifest: RegressionManifestV0 = existsSync(manifestPathForCapture)
    ? readJson<RegressionManifestV0>(manifestPathForCapture)
    : {
        schemaVersion: "0",
        product: "omena-diff-test.regression-corpus",
        fixtures: [],
      };
  assert.equal(manifest.schemaVersion, "0");
  assert.equal(manifest.product, "omena-diff-test.regression-corpus");
  const fixture: RegressionManifestFixtureV0 = {
    id: input.id,
    path: `${input.id}/fixture.omena`,
    status: "raw",
    sourceProvenance: {
      repository: input.repository,
      pin: input.pin,
    },
    minimization: "raw",
  };
  const fixtures = manifest.fixtures.filter((entry) => entry.id !== input.id);
  fixtures.push(fixture);
  mkdirSync(path.dirname(manifestPathForCapture), { recursive: true });
  writeFileSync(manifestPathForCapture, `${JSON.stringify({ ...manifest, fixtures }, null, 2)}\n`);
}

function listLoadedFiles(root: string): string[] {
  return listTrackedFiles(root).filter((filePath) =>
    /\.(?:css|scss|sass|less|jsx?|tsx?|json)$/u.test(filePath),
  );
}

function listTrackedFiles(root: string): string[] {
  const surface = resolveUnmigratedScanRootForScanner(
    import.meta.url,
    "external-checkout",
    repoRoot,
    root,
  );
  return surface
    .gitOutput(["ls-files"])
    .split(/\r?\n/u)
    .filter(Boolean)
    .map((filePath) => path.join(root, filePath))
    .filter((filePath) => existsSync(filePath));
}

function entryId(entry: ExternalCorpusEnvelopeV1): string {
  const chunk = entry.chunks[0];
  assert.ok(chunk, "oss corpus farm entry must include a chunk id");
  return chunk.chunkId;
}

function isPinnedRepositoryEntry(
  entry: ExternalCorpusEnvelopeV1,
): entry is ExternalCorpusEnvelopeV1 & { readonly source: PinnedRepositoryCorpusSourceV1 } {
  return entry.source.kind === "pinned-repository";
}

function isLocalLintCensusEntry(
  entry: ExternalCorpusEnvelopeV1,
): entry is ExternalCorpusEnvelopeV1 & { readonly source: LocalWorkspaceCorpusSourceV1 } {
  return entry.source.kind === "local-workspace" && entry.expectationKind === "finding-census";
}

function sourceSha(pin: string): string {
  const sha = pin.split("@").at(-1) ?? "";
  assert.ok(isSha(sha), `invalid source pin sha: ${pin}`);
  return sha;
}

function isSha(value: string): boolean {
  return /^[0-9a-f]{40}$/u.test(value);
}

function isBoundedPath(value: string): boolean {
  return (
    value.length > 0 &&
    value !== "." &&
    !path.isAbsolute(value) &&
    !value.split(/[\\/]/u).includes("..")
  );
}

function relativeWorkspacePath(workspaceRoot: string, filePath: string): string {
  const relativePath = path.relative(workspaceRoot, filePath);
  return relativePath || ".";
}

function stableStringify(value: unknown): string {
  return JSON.stringify(sortForJson(value));
}

function extractDelimitedBody(source: string, marker: string): string {
  const declarationStart = source.indexOf(marker);
  assert.notEqual(declarationStart, -1, `missing ${marker}`);
  const bodyStart = source.indexOf("{", declarationStart);
  assert.notEqual(bodyStart, -1, `missing body for ${marker}`);
  let depth = 1;
  let cursor = bodyStart + 1;
  while (cursor < source.length && depth > 0) {
    if (source[cursor] === "{") depth += 1;
    if (source[cursor] === "}") depth -= 1;
    cursor += 1;
  }
  assert.equal(depth, 0, `unterminated body for ${marker}`);
  return source.slice(bodyStart + 1, cursor - 1);
}

function sortForJson(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sortForJson);
  if (!value || typeof value !== "object") return value;
  return Object.fromEntries(
    Object.entries(value as Record<string, unknown>)
      .sort(([left], [right]) => left.localeCompare(right, "en"))
      .map(([key, child]) => [key, sortForJson(child)]),
  );
}

function sha256(input: string | Buffer): string {
  return createHash("sha256").update(input).digest("hex");
}

function readJson<T>(filePath: string): T {
  return JSON.parse(readFileSync(filePath, "utf8")) as T;
}

function resolveFarmPath(relativePath: string): string {
  assert.ok(isBoundedPath(relativePath), `farm artifact path must stay bounded: ${relativePath}`);
  return path.join(farmRoot, relativePath);
}

function valueAfter(flag: string): string {
  const index = process.argv.indexOf(flag);
  const value = process.argv[index + 1];
  assert.ok(value, `missing value for ${flag}`);
  return value;
}

function optionalValueAfter(flag: string): string | undefined {
  const index = process.argv.indexOf(flag);
  return index >= 0 ? process.argv[index + 1] : undefined;
}

function run(
  command: string,
  args: readonly string[],
  environment?: Readonly<Record<string, string>>,
): { readonly stdout: string } {
  const result = spawnSync(command, args, {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 1024 * 1024 * 64,
    env: environment ? { ...process.env, ...environment } : process.env,
  });
  if (result.error) throw result.error;
  assert.equal(
    result.status,
    0,
    `${command} ${args.join(" ")} exited ${result.status}\nstdout=${result.stdout}\nstderr=${result.stderr}`,
  );
  return { stdout: result.stdout };
}
