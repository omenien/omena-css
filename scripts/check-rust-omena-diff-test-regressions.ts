import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import {
  assertLanguageInventory,
  replayLanguageBoundary,
  type LanguageBoundary,
  type RegressionDiagnostic,
} from "./lib/sass-boundary-regressions";
import { parseOmenaCliResponse } from "./lib/omena-cli-response";

type RegressionStatus = "fixed" | "implemented" | "todo" | "raw";
type IssueState = "OPEN" | "CLOSED";
// UNKNOWN = the gh probe itself failed (no gh binary, no network, or a token that
// cannot read the issue's repository — the default CI token cannot view a private
// sibling repo). State-consistency checks are skipped for that fixture with a
// notice; the diagnostics expectations remain fully enforced.
type ProbedIssueState = IssueState | "UNKNOWN";

interface RegressionManifestV0 {
  readonly schemaVersion: string;
  readonly product: string;
  readonly fixtures: readonly RegressionManifestFixtureV0[];
}

interface RegressionManifestFixtureV0 {
  readonly id: string;
  readonly path: string;
  readonly status: RegressionStatus;
  readonly issue?: {
    readonly repository: string;
    readonly number: number;
  };
  readonly sourceProvenance?: {
    readonly repository: string;
    readonly pin: string;
  };
  readonly minimization?: string;
  readonly language?: LanguageBoundary;
}

interface ParsedFixtureV0 {
  readonly files: readonly ParsedFixtureFileV0[];
  readonly expectations: readonly ParsedFixtureExpectationV0[];
}

interface ParsedFixtureFileV0 {
  readonly path: string;
  readonly source: string;
}

interface ParsedFixtureExpectationV0 {
  readonly key: string;
  readonly value: string;
}

interface StyleDiagnosticsSummary {
  readonly diagnostics: readonly RegressionDiagnostic[];
}

interface StyleDiagnostic {
  readonly code: string;
}

interface FixtureReport {
  readonly id: string;
  readonly status: RegressionStatus;
  readonly issue: string;
  readonly issueState: ProbedIssueState;
  readonly evaluatedExpectationCount: number;
  readonly satisfiedExpectationCount: number;
  readonly outcome: "pass" | "expectedFailure";
  readonly language?: ReturnType<typeof replayLanguageBoundary>;
}

const repoRoot = process.cwd();
const regressionRoot = path.join(repoRoot, "rust/crates/omena-diff-test/regressions");
const manifest = readJson<RegressionManifestV0>(path.join(regressionRoot, "manifest.json"));

assert.equal(manifest.schemaVersion, "0");
assert.equal(manifest.product, "omena-diff-test.regression-corpus");
assert.ok(manifest.fixtures.length > 0, "regression corpus must not be empty");

assertLanguageInventory(manifest.fixtures);
// Resolve the exact Cargo artifacts once, even with a custom target directory.
const bins = new Map<string, string>();
const output = run(
  "cargo",
  [
    "build",
    "--locked",
    "--manifest-path",
    "rust/Cargo.toml",
    "--message-format=json-render-diagnostics",
    "-p",
    "omena-testkit",
    "--bin",
    "omena-testkit-parse-fixture",
    "-p",
    "omena-cli",
    "--bin",
    "omena",
  ],
  { maxBuffer: 32 * 1024 * 1024 },
);
for (const line of output.stdout.trim().split(/\r?\n/u)) {
  const artifact = JSON.parse(line) as {
    reason: string;
    target?: { name: string };
    executable?: string | null;
  };
  if (artifact.reason === "compiler-artifact" && artifact.executable && artifact.target)
    bins.set(artifact.target.name, artifact.executable);
}
function binary(name: string): string {
  const file = bins.get(name);
  assert.ok(file && existsSync(file), "missing Cargo binary " + name);
  return file;
}

const issueStateCache = new Map<string, ProbedIssueState>();
const reports = manifest.fixtures
  .filter((fixture) => fixture.status !== "raw")
  .map((fixture) => evaluateRegressionFixture(fixture));
const rawDelegatedCount = manifest.fixtures.filter((fixture) => fixture.status === "raw").length;

process.stdout.write(
  `${JSON.stringify(
    {
      product: "omena-diff-test.regression-corpus",
      fixtureCount: reports.length,
      fixedCount: reports.filter((fixtureReport) => fixtureReport.status === "fixed").length,
      implementedCount: reports.filter((fixtureReport) => fixtureReport.status === "implemented")
        .length,
      todoCount: reports.filter((fixtureReport) => fixtureReport.status === "todo").length,
      rawDelegatedCount,
      reports,
    },
    null,
    2,
  )}\n`,
);

function evaluateRegressionFixture(fixture: RegressionManifestFixtureV0): FixtureReport {
  assertManifestFixturePath(fixture.path, `${fixture.id} path`);
  assert.ok(fixture.issue, `${fixture.id} non-raw fixture must cite an issue`);
  const issueKey = `${fixture.issue.repository}#${fixture.issue.number}`;
  const issueState = issueStateFor(fixture.issue.repository, fixture.issue.number);
  const parsed = parseFixture(readFileSync(path.join(regressionRoot, fixture.path), "utf8"));
  const workspace = materializeFixture(parsed);
  try {
    const spec = fixture.language;
    if (spec) {
      if (issueState !== "UNKNOWN") assert.equal(issueState, "CLOSED", fixture.id);
      const language = replayLanguageBoundary({
        workspace,
        spec,
        files: parsed.files,
        expectations: parsed.expectations,
        diagnostics: () => readWorkspaceDiagnostics(workspace, parsed.files, spec.entry),
      });
      return { ...report(fixture, issueState, 3, 3, "pass"), language };
    }
    const diagnostics = readWorkspaceDiagnostics(workspace, parsed.files);
    const outcomes = parsed.expectations
      .map((expectation) => evaluateExpectation(expectation, diagnostics))
      .filter((outcome): outcome is boolean => outcome !== undefined);
    assert.ok(outcomes.length > 0, `${fixture.id} must declare at least one evaluated expectation`);
    const satisfiedCount = outcomes.filter(Boolean).length;
    const allSatisfied = satisfiedCount === outcomes.length;

    if (fixture.status === "fixed") {
      if (issueState !== "UNKNOWN") {
        assert.equal(
          issueState,
          "CLOSED",
          `${fixture.id} is fixed but ${issueKey} is still ${issueState}`,
        );
      }
      assert.ok(allSatisfied, `${fixture.id} fixed regression expectations failed`);
      return report(fixture, issueState, outcomes.length, satisfiedCount, "pass");
    }

    if (fixture.status === "implemented") {
      if (issueState !== "UNKNOWN") {
        assert.equal(
          issueState,
          "OPEN",
          `${fixture.id} is implemented but ${issueKey} is ${issueState}; promote the fixture to fixed`,
        );
      }
      assert.ok(allSatisfied, `${fixture.id} implemented regression expectations failed`);
      return report(fixture, issueState, outcomes.length, satisfiedCount, "pass");
    }

    if (issueState !== "UNKNOWN") {
      assert.equal(
        issueState,
        "OPEN",
        `${fixture.id} is still marked todo but ${issueKey} is ${issueState}`,
      );
      assert.ok(
        !allSatisfied,
        `${fixture.id} todo regression now passes while ${issueKey} is still open`,
      );
    } else {
      assert.ok(
        !allSatisfied,
        `${fixture.id} todo regression now passes; update its status (issue state unavailable)`,
      );
    }
    return report(fixture, issueState, outcomes.length, satisfiedCount, "expectedFailure");
  } finally {
    rmSync(workspace, { force: true, recursive: true });
  }
}

function report(
  fixture: RegressionManifestFixtureV0,
  issueState: ProbedIssueState,
  evaluatedExpectationCount: number,
  satisfiedExpectationCount: number,
  outcome: FixtureReport["outcome"],
): FixtureReport {
  assert.ok(fixture.issue, "reported regressions must cite an issue");
  return {
    id: fixture.id,
    status: fixture.status,
    issue: `${fixture.issue.repository}#${fixture.issue.number}`,
    issueState,
    evaluatedExpectationCount,
    satisfiedExpectationCount,
    outcome,
  };
}

function parseFixture(raw: string): ParsedFixtureV0 {
  const result = run(binary("omena-testkit-parse-fixture"), [], {
    input: raw,
    maxBuffer: 1024 * 1024 * 8,
  });
  return JSON.parse(result.stdout) as ParsedFixtureV0;
}

function materializeFixture(parsed: ParsedFixtureV0): string {
  const workspace = mkdtempSync(path.join(tmpdir(), "omena-regression-fixture-"));
  for (const file of parsed.files) {
    assertSafeRelativePath(file.path, `fixture file ${file.path}`);
    const filePath = path.join(workspace, file.path);
    mkdirSync(path.dirname(filePath), { recursive: true });
    writeFileSync(filePath, file.source);
  }
  return workspace;
}

function readWorkspaceDiagnostics(
  workspace: string,
  files: readonly ParsedFixtureFileV0[],
  entry?: string,
): readonly RegressionDiagnostic[] {
  const styleFiles = files
    .map((file) => file.path)
    .filter((filePath) => /\.(?:css|scss|sass|less)$/u.test(filePath));
  assert.ok(styleFiles.length > 0, "regression fixture must include at least one style file");
  const sourceFiles = styleFiles.map((filePath) => path.join(workspace, filePath));
  if (entry) assert.ok(styleFiles.includes(entry), "missing entry " + entry);
  const targets = entry ? [path.join(workspace, entry)] : sourceFiles;
  return targets.flatMap((targetPath) => {
    const sourceArgs = entry
      ? ["--workspace-root", workspace]
      : sourceFiles
          .filter((sourcePath) => sourcePath !== targetPath)
          .flatMap((sourcePath) => ["--source", sourcePath]);
    const summary = parseOmenaCliResponse<StyleDiagnosticsSummary>(
      run(binary("omena"), ["style-diagnostics", targetPath, ...sourceArgs, "--json"], {
        maxBuffer: 1024 * 1024 * 64,
      }).stdout,
      "omena-cli.style-diagnostics",
    );
    return summary.diagnostics;
  });
}

function evaluateExpectation(
  expectation: ParsedFixtureExpectationV0,
  diagnostics: readonly StyleDiagnostic[],
): boolean | undefined {
  const kind = expectation.key.split(/\s+/u)[0] ?? "";
  if (kind === "no-diagnostic") {
    const code = expectation.key.split(/\s+/u)[1] ?? codeFromBody(expectation.value);
    assert.ok(code, `no-diagnostic expectation is missing a code: ${expectation.key}`);
    return diagnostics.every((diagnostic) => diagnostic.code !== code);
  }
  if (kind === "diagnostic") {
    const code = expectation.key.split(/\s+/u)[1] ?? codeFromBody(expectation.value);
    assert.ok(code, `diagnostic expectation is missing a code: ${expectation.key}`);
    return diagnostics.some((diagnostic) => diagnostic.code === code);
  }
  if (kind === "count") {
    const [code, rawExpected] = (expectation.key.split(/\s+/u)[1] ?? "").split(":");
    assert.ok(code && rawExpected, `count expectation must be count <code>:<n>`);
    const expected = Number.parseInt(rawExpected, 10);
    assert.ok(
      Number.isSafeInteger(expected),
      `count expectation has invalid count: ${rawExpected}`,
    );
    return diagnostics.filter((diagnostic) => diagnostic.code === code).length === expected;
  }
  return undefined;
}

function codeFromBody(value: string): string | undefined {
  return value
    .split(/\r?\n/u)
    .find((line) => line.trim().startsWith("code:"))
    ?.trim()
    .replace(/^code:\s*/u, "");
}

function issueStateFor(repository: string, number: number): ProbedIssueState {
  const key = `${repository}#${number}`;
  const cached = issueStateCache.get(key);
  if (cached) {
    return cached;
  }
  const probe = spawnSync(
    "gh",
    ["issue", "view", String(number), "-R", repository, "--json", "state"],
    { cwd: repoRoot, encoding: "utf8", maxBuffer: 1024 * 1024 },
  );
  if (probe.error || probe.status !== 0) {
    process.stdout.write(
      `notice: issue-state probe unavailable for ${key} (gh ${
        probe.error ? `error: ${probe.error.message}` : `exited ${probe.status}`
      }); skipping state-consistency checks for this fixture\n`,
    );
    issueStateCache.set(key, "UNKNOWN");
    return "UNKNOWN";
  }
  const state = JSON.parse(probe.stdout) as { readonly state: IssueState };
  assert.match(state.state, /^(OPEN|CLOSED)$/u, `${key} issue state must be OPEN or CLOSED`);
  issueStateCache.set(key, state.state);
  return state.state;
}

function assertManifestFixturePath(relativePath: string, label: string): void {
  assertSafeRelativePath(relativePath, label);
  assert.ok(existsSync(path.join(regressionRoot, relativePath)), `${label} does not exist`);
}

function assertSafeRelativePath(relativePath: string, label: string): void {
  assert.ok(!path.isAbsolute(relativePath), `${label} must be relative`);
  assert.ok(!relativePath.includes(".."), `${label} must stay inside the regression root`);
}

function readJson<T>(filePath: string): T {
  return JSON.parse(readFileSync(filePath, "utf8")) as T;
}

function run(
  command: string,
  args: readonly string[],
  options: {
    readonly input?: string;
    readonly maxBuffer?: number;
  } = {},
): { readonly stdout: string } {
  const result = spawnSync(command, args, {
    cwd: repoRoot,
    encoding: "utf8",
    input: options.input,
    maxBuffer: options.maxBuffer ?? 1024 * 1024,
  });
  if (result.error) {
    throw result.error;
  }
  assert.equal(
    result.status,
    0,
    `${command} ${args.join(" ")} exited ${result.status}\nstdout=${result.stdout}\nstderr=${result.stderr}`,
  );
  return { stdout: result.stdout };
}
