import { strict as assert } from "node:assert";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  releaseTriggerDigest,
  releaseWorkflowJobDigest,
  releaseWorkflowJobFacts,
  type ReleaseWorkflowJobFact,
} from "./lib/release-workflow-classification.ts";

interface AllowlistEntry {
  readonly workflow: string;
  readonly job: string;
  readonly semanticDigest: string;
}

interface Allowlist {
  readonly schemaVersion: "0";
  readonly product: "release.non-publishing-workflow-jobs";
  readonly expectedEnvironmentProtection: boolean;
  readonly entryCount: number;
  readonly triggers: Readonly<Record<string, string>>;
  readonly entries: readonly AllowlistEntry[];
}

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const allowlistPath = path.join(repoRoot, "docs/releases/release-workflow-job-allowlist.json");
const allowlist = JSON.parse(readFileSync(allowlistPath, "utf8")) as Allowlist;
const mutation = process.argv.find((arg) => arg.startsWith("--inject-"));
const facts = releaseWorkflowJobFacts(repoRoot).map(cloneFact);
const entries = allowlist.entries.map((entry) => ({ ...entry }));

if (mutation === "--inject-trigger-filter") {
  Reflect.set(requiredFact(facts, "docs-pages.yml:deploy"), "workflowTriggers", {
    push: { branches: ["*"] },
  });
}
if (mutation === "--inject-publication-caller") {
  Reflect.set(
    requiredFact(facts, "ci.yml:preflight").job,
    "uses",
    "./.github/workflows/_publish-npm.yml",
  );
}
if (mutation === "--inject-unprotected-registry") {
  Reflect.deleteProperty(requiredFact(facts, "publish-extension.yml:publish").job, "environment");
}
if (mutation === "--inject-unused-entry") {
  entries.push({ workflow: "missing.yml", job: "missing", semanticDigest: "0".repeat(64) });
}
if (mutation === "--inject-unlisted-push-job") {
  const target = requiredFact(facts, "_publish-crate-train.yml:publish");
  Reflect.set(target, "events", ["push"]);
}
if (mutation === "--inject-action-sha-bump") {
  mutateFirstUses(
    requiredListedFact(facts, entries),
    (uses) => `${uses.split("@")[0]}@${"f".repeat(40)}`,
  );
}
if (mutation === "--inject-publishing-step") {
  const target = requiredListedFact(facts, entries);
  const steps = Array.isArray(target.job.steps) ? [...target.job.steps] : [];
  Reflect.set(target.job, "steps", [...steps, { name: "publish mutation", run: "npm publish" }]);
}
if (mutation === "--inject-guard-deletion") {
  const target = facts.find(
    (fact) => entries.some((entry) => entryKey(entry) === fact.key) && deepHasKey(fact.job, "if"),
  );
  assert(target, "guard-deletion mutation target is absent");
  assert(deleteFirstKey(target.job, "if"), "guard-deletion mutation did not delete a guard");
}
if (mutation === "--inject-with-value-flip") {
  const target = facts.find(
    (fact) => entries.some((entry) => entryKey(entry) === fact.key) && deepHasKey(fact.job, "with"),
  );
  assert(target, "with-value mutation target is absent");
  assert(flipFirstWithValue(target.job), "with-value mutation did not change a value");
}
if (mutation === "--inject-registry-token-env") {
  const target = requiredListedFact(facts, entries);
  Reflect.set(target.job, "env", {
    ...asRecord(target.job.env),
    NPM_TOKEN: "${{ secrets.NPM_TOKEN }}",
  });
}

assert.equal(allowlist.schemaVersion, "0");
assert.equal(allowlist.product, "release.non-publishing-workflow-jobs");
assert.equal(
  allowlist.expectedEnvironmentProtection,
  true,
  "release protection is a required baseline",
);
assert.equal(
  allowlist.entryCount,
  allowlist.entries.length,
  "allowlist entryCount must pin the hand-reviewed entry set",
);
assert.equal(
  new Set(entries.map(entryKey)).size,
  entries.length,
  "allowlist entries must be unique",
);

const factByKey = new Map(facts.map((fact) => [fact.key, fact]));
const listedKeys = new Set(entries.map(entryKey));
const unlisted = facts.filter((fact) => !listedKeys.has(fact.key));
// Follow local reusable calls backwards, including a bridge workflow with no
// publishing steps of its own. A reviewed caller still cannot publish on push.
const dispatchOnly = new Set(unlisted.map((fact) => fact.workflowFile));
for (const workflow of dispatchOnly) {
  for (const fact of facts) {
    if (fact.workflowFile === workflow) {
      assert.ok(
        fact.events.length > 0 &&
          fact.events.every((event) => event === "workflow_dispatch" || event === "workflow_call"),
        `${fact.key} publication-capable job must be reachable only by workflow_dispatch/workflow_call`,
      );
    }
    const target = fact.job.uses;
    if (
      typeof target === "string" &&
      target
        .split("@")[0]
        ?.toLowerCase()
        .endsWith("/.github/workflows/" + workflow.toLowerCase())
    ) {
      dispatchOnly.add(fact.workflowFile);
    }
  }
}
assert.deepEqual(
  Object.keys(allowlist.triggers).toSorted(),
  [...new Set(facts.map((f) => f.workflowFile))].toSorted(),
  "workflow trigger coverage drifted",
);
for (const fact of facts) {
  assert.equal(
    releaseTriggerDigest(fact),
    allowlist.triggers[fact.workflowFile],
    `${fact.key} workflow trigger contract drifted`,
  );
}

for (const entry of entries) {
  const key = entryKey(entry);
  const fact = factByKey.get(key);
  assert(fact, `unused release workflow allowlist entry: ${key}`);
  assert.equal(
    releaseWorkflowJobDigest(fact),
    entry.semanticDigest,
    `${key} semantic job body drifted; review publication capability before updating the digest`,
  );
}

for (const fact of unlisted) {
  assert.ok(
    looksPublicationCapable(fact),
    `${fact.key} is neither a reviewed non-publishing job nor recognizably publication-capable`,
  );
  if (fact.key === "sif-keyless-attestation.yml:generate-and-attest") {
    // Provenance only. Any new operation requires a new classification.
    assert.equal(
      releaseWorkflowJobDigest(fact),
      "11f330ed6ba11c621bc79baccc42ab6fe55cd8eee5924ef4e8a05ca4399bd0bc",
      "SIF attestation role changed",
    );
  } else {
    const environment = fact.job.environment;
    assert.equal(
      typeof environment === "string" ? environment : asRecord(environment).name,
      "release",
      `${fact.key} requires the release environment`,
    );
  }
}

process.stdout.write(
  `${JSON.stringify(
    {
      schemaVersion: "0",
      product: "release.workflow-job-classification",
      workflowJobCount: facts.length,
      governedTriggerCount: Object.keys(allowlist.triggers).length,
      governedSideEffects: {
        siteDeployment: requiredFact(facts, "docs-pages.yml:deploy").key,
        versionPullRequest: requiredFact(facts, "release-plan.yml:release-plan").key,
      },
      nonPublishingAllowlistCount: entries.length,
      dispatchOnlyPublicationJobCount: unlisted.length,
      expectedEnvironmentProtection: allowlist.expectedEnvironmentProtection,
      usesRefDigestNeutrality: true,
    },
    null,
    2,
  )}\n`,
);

function cloneFact(fact: ReleaseWorkflowJobFact): ReleaseWorkflowJobFact {
  return structuredClone(fact);
}

function entryKey(entry: AllowlistEntry): string {
  return `${entry.workflow}:${entry.job}`;
}

function requiredFact(
  factsToSearch: readonly ReleaseWorkflowJobFact[],
  key: string,
): ReleaseWorkflowJobFact {
  const fact = factsToSearch.find((candidate) => candidate.key === key);
  assert(fact, `workflow job fixture is absent: ${key}`);
  return fact;
}

function requiredListedFact(
  factsToSearch: readonly ReleaseWorkflowJobFact[],
  listedEntries: readonly AllowlistEntry[],
): ReleaseWorkflowJobFact {
  const listed = new Set(listedEntries.map(entryKey));
  const fact = factsToSearch.find(
    (candidate) => listed.has(candidate.key) && deepHasKey(candidate.job, "uses"),
  );
  assert(fact, "listed workflow job with an action use is absent");
  return fact;
}

function looksPublicationCapable(fact: ReleaseWorkflowJobFact): boolean {
  const source = JSON.stringify(fact.job).toLowerCase();
  return [
    "cargo publish",
    "npm publish",
    "vsce publish",
    "action-gh-release",
    "gh release",
    "trusted-publish",
    "attest-build-provenance",
    "marketplace",
  ].some((marker) => source.includes(marker));
}

function mutateFirstUses(value: unknown, mutate: (uses: string) => string): boolean {
  if (Array.isArray(value)) {
    return value.some((item) => mutateFirstUses(item, mutate));
  }
  if (value === null || typeof value !== "object") return false;
  for (const [key, child] of Object.entries(value as Record<string, unknown>)) {
    if (key === "uses" && typeof child === "string" && child.includes("@")) {
      Reflect.set(value as object, key, mutate(child));
      return true;
    }
    if (mutateFirstUses(child, mutate)) return true;
  }
  return false;
}

function deepHasKey(value: unknown, target: string): boolean {
  if (Array.isArray(value)) return value.some((item) => deepHasKey(item, target));
  if (value === null || typeof value !== "object") return false;
  return Object.entries(value as Record<string, unknown>).some(
    ([key, child]) => key === target || deepHasKey(child, target),
  );
}

function deleteFirstKey(value: unknown, target: string): boolean {
  if (Array.isArray(value)) return value.some((item) => deleteFirstKey(item, target));
  if (value === null || typeof value !== "object") return false;
  const record = value as Record<string, unknown>;
  if (Object.hasOwn(record, target)) return Reflect.deleteProperty(record, target);
  return Object.values(record).some((child) => deleteFirstKey(child, target));
}

function flipFirstWithValue(value: unknown): boolean {
  if (Array.isArray(value)) return value.some(flipFirstWithValue);
  if (value === null || typeof value !== "object") return false;
  const record = value as Record<string, unknown>;
  const withMap = asRecord(record.with);
  const firstKey = Object.keys(withMap)[0];
  if (firstKey) {
    const before = withMap[firstKey];
    withMap[firstKey] = typeof before === "boolean" ? !before : `${String(before)}-mutated`;
    record.with = withMap;
    return true;
  }
  return Object.values(record).some(flipFirstWithValue);
}

function asRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}
