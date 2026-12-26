import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

export function summarizeRequiredJobResults(rawResults) {
  assert.equal(typeof rawResults, "object", "required CI results must be a JSON object");
  assert.notEqual(rawResults, null, "required CI results must not be null");
  assert.equal(Array.isArray(rawResults), false, "required CI results must be keyed by job id");

  const entries = Object.entries(rawResults);
  assert.ok(entries.length > 0, "required CI results must include at least one job");

  const failed = [];
  for (const [jobId, value] of entries) {
    assert.equal(typeof value, "object", `required CI result "${jobId}" must be an object`);
    assert.notEqual(value, null, `required CI result "${jobId}" must not be null`);

    const result = value.result;
    assert.equal(
      typeof result,
      "string",
      `required CI result "${jobId}" must expose a string result`,
    );
    if (result !== "success") {
      failed.push({ jobId, result });
    }
  }

  return {
    total: entries.length,
    failed,
  };
}

// Only `needs` on this workflow run is authoritative. No downloaded
// summary, prior run or mutable branch is used to certify a required job.
function requiredJobs() {
  const { jobs } = JSON.parse(
    readFileSync(
      new URL("../packages/check-orchestrator/ci-workflow.json", import.meta.url),
      "utf8",
    ),
  );
  const required = jobs
    .filter((job) => job.requiredAnnotation === true)
    .map((job) => job.name)
    .sort();
  const judges = jobs.filter((job) => job.name === "ci-required");
  assert.equal(judges.length, 1, "expected a single required aggregator");
  assert.deepEqual(
    [...judges[0].needs].sort(),
    required,
    "required job manifest disagrees with the aggregator",
  );
  return required;
}

export function assertRequiredJobResults(rawJson, expected = requiredJobs()) {
  const results = JSON.parse(rawJson);
  const summary = summarizeRequiredJobResults(results);
  // Count key tokens before/after parsing. JSON.parse alone discards an
  // earlier duplicate, including an escaped spelling of "result". Match
  // entire strings so an output containing JSON cannot introduce keys.
  const keyCount = (text) => {
    let count = 0;
    for (const token of text.matchAll(/"(?:[^"\\]|\\.)*"(\s*:)?/gu)) {
      if (token[1]) count++;
    }
    return count;
  };
  assert.equal(
    keyCount(rawJson),
    keyCount(JSON.stringify(results)),
    "duplicate key in required job results",
  );
  assert.deepEqual(
    Object.keys(results).sort(),
    [...expected].sort(),
    "required job coverage mismatch",
  );
  assert.deepEqual(
    summary.failed,
    [],
    `required CI jobs did not succeed: ${summary.failed
      .map(({ jobId, result }) => `${jobId}=${result}`)
      .join(", ")}`,
  );
  return summary;
}

const isEntrypoint =
  process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href;

if (isEntrypoint) {
  const rawJson = process.env.OMENA_CI_REQUIRED_RESULTS;
  assert.ok(rawJson, "OMENA_CI_REQUIRED_RESULTS is required");
  const summary = assertRequiredJobResults(rawJson);
  console.log(`Required CI jobs passed: ${summary.total}/${summary.total}`);
}
