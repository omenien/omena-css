import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { scopedOutputWriter } from "../../packages/check-orchestrator/src/evidence/writer-runner";
import path from "node:path";
import { pathToFileURL } from "node:url";
import * as sass from "sass";

const families = new Map([
  ["pragma", 35],
  ["scope", 41],
  ["builtin", 44],
  ["loadpath", 49],
  ["animation", 52],
  ["sif", 48],
  ["structure", 45],
  ["dynamic", 43],
]);

export interface LanguageBoundary {
  readonly family: string;
  readonly compiler: string;
  readonly reference: string;
  readonly entry: string;
}

interface BoundaryFixture {
  readonly id: string;
  readonly status: string;
  readonly issue?: { readonly repository: string; readonly number: number };
  readonly language?: LanguageBoundary;
}

export function assertLanguageInventory(rows: readonly BoundaryFixture[]): void {
  const remaining = new Map(families);
  const [name, version] = sass.info.split("\t");
  assert.equal(name, "dart-sass");
  assert.equal(version, "2.3.0", "replay the corpus before changing the compiler pin");
  for (const row of rows) {
    const spec = row.language;
    if (!spec) continue;
    const issue = remaining.get(spec.family);
    assert.ok(issue, row.id + " has a duplicate or unexpected language family");
    assert.deepEqual(row.issue, { repository: "omenien/rfcs", number: issue }, row.id);
    assert.equal(row.status, "fixed", row.id);
    assert.equal(spec.compiler, name + "@" + version, row.id);
    assert.ok(spec.reference?.trim(), row.id + " has no independent reference");
    assert.equal(spec.entry, "src/App.module.scss", row.id);
    remaining.delete(spec.family);
  }
  assert.equal(remaining.size, 0, "missing language families " + [...remaining.keys()].join(", "));
}

// Every new family must declare its severity, including hard resolution
// failures. A diagnostic name is not a severity policy.
const expectedSeverity = new Map([
  ["missing-module", "error"],
  ["ambiguousSassModule", "error"],
  ["missingExtendTarget", "error"],
  ["missingSassSymbol", "warning"],
  ["missingKeyframes", "warning"],
  ["unverifiedAtRoot", "information"],
  ["unverifiedKeyframes", "information"],
]);

type Finding = readonly [code: string, text: string, line: number, column: number];
type Expected = {
  readonly diagnostics: readonly Finding[];
} & (
  | { readonly css: string }
  | { readonly rejection: { readonly message: string; readonly text: string } }
);

interface Position {
  readonly line: number;
  readonly character: number;
}

export interface RegressionDiagnostic {
  readonly code: string;
  readonly severity: string;
  readonly range: { readonly start: Position; readonly end: Position };
}

interface CaseInput {
  readonly workspace: string;
  readonly spec: LanguageBoundary;
  readonly files: readonly { readonly path: string; readonly source: string }[];
  readonly expectations: readonly { readonly key: string; readonly value: string }[];
  readonly diagnostics: () => readonly RegressionDiagnostic[];
}

function compileReference(input: CaseInput, expected: Expected) {
  const entry = path.join(input.workspace, input.spec.entry);
  const config = input.files.find((f) => f.path === "omena.config.json");
  const roots: readonly string[] = config
    ? (
        JSON.parse(readFileSync(path.join(input.workspace, config.path), "utf8")) as {
          sass: { loadPaths: string[] };
        }
      ).sass.loadPaths
    : [];
  let css: string;
  try {
    css = sass.compile(entry, {
      logger: sass.Logger.silent,
      loadPaths: roots.map((root) => path.join(input.workspace, root)),
    }).css;
  } catch (error) {
    if (!(error instanceof sass.Exception) || !("rejection" in expected)) throw error;
    // A process failure, a wrong URL, or a parser error at another token is not the expected refusal.
    assert.equal(error.span.url?.href, pathToFileURL(entry).href);
    const rejection = { message: error.sassMessage, text: error.span.text };
    assert.deepEqual(rejection, expected.rejection);
    return { rejection };
  }
  assert.ok(
    "css" in expected && expected.css.trim() && css.includes(expected.css),
    input.spec.family + " did not emit the expected CSS. Actual CSS " + css,
  );
  return { css };
}

function checkState(input: CaseInput, expected: Expected) {
  const reference = compileReference(input, expected);
  const lines = readFileSync(path.join(input.workspace, input.spec.entry), "utf8").split(/\r?\n/u);
  const observed = input
    .diagnostics()
    .filter((d) => d.code !== "crossFileStreamingReachability")
    .map((d) => {
      const { start, end } = d.range;
      assert.equal(start.line, end.line, input.spec.family);
      const text = lines[start.line]?.slice(start.character, end.character);
      assert.ok(text, input.spec.family + " empty diagnostic span");
      assert.ok(expectedSeverity.has(d.code), "unknown language finding " + d.code);
      assert.equal(d.severity, expectedSeverity.get(d.code), d.code);
      return [d.code, text, start.line, start.character] as const;
    });
  assert.deepEqual(
    observed,
    expected.diagnostics,
    input.spec.family + " diagnostic identity or span",
  );
  return { reference, diagnostics: observed };
}

export function replayLanguageBoundary(input: CaseInput) {
  const sections = input.expectations;
  assert.deepEqual(
    sections.map((s) => s.key),
    ["baseline", "edit", "edited"],
  );
  const before = JSON.parse(sections[0]!.value) as Expected;
  const edit = JSON.parse(sections[1]!.value) as { path: string; from: string; to: string };
  const after = JSON.parse(sections[2]!.value) as Expected;
  assert.ok("css" in before && !("rejection" in before));
  assert.ok(after.diagnostics.length > 0);
  assert.notDeepEqual(before.diagnostics, after.diagnostics);
  const original = input.files.find((file) => file.path === edit.path);
  assert.ok(original && edit.from && typeof edit.to === "string" && edit.from !== edit.to);
  assert.equal(original.source.split(edit.from).length, 2, "the edit must have exactly one site");
  const baseline = checkState(input, before);
  const stage = scopedOutputWriter(input.workspace);
  const target = path.join(input.workspace, original.path);
  assert.equal(readFileSync(target, "utf8"), original.source);
  stage(
    target,
    original.source.replace(edit.from, () => edit.to),
  );
  let edited: ReturnType<typeof checkState>;
  try {
    edited = checkState(input, after);
  } finally {
    stage(target, original.source);
  }
  const restored = checkState(input, before);
  assert.deepEqual(
    restored,
    baseline,
    input.spec.family + " undo must restore compiler and product output",
  );
  return { ...input.spec, baseline, edited, restored: true };
}
