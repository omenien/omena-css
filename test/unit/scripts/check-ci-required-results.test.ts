import { describe, expect, it } from "vitest";

import {
  assertRequiredJobResults,
  expectedJobs,
  summarizeRequiredJobResults,
} from "../../../scripts/check-ci-required-results.mjs";

describe("required CI result aggregation", () => {
  it("judges exactly the direct needs of each reachable aggregate", () => {
    const jobs = [
      { name: "leaf", needs: [] },
      { name: "other", needs: [] },
      { name: "publish", needs: ["leaf"], requiredAnnotation: true },
      { name: "ci-required", needs: ["publish"] },
    ];
    expect(expectedJobs(jobs, "ci-required")).toEqual(["publish"]);
    expect(expectedJobs(jobs, "publish")).toEqual(["leaf"]);
    expect(() => expectedJobs(jobs, "other")).toThrow(/outside/);
    expect(() => expectedJobs(jobs, "leaf")).toThrow(/aggregate/);
    expect(() => expectedJobs([...jobs, jobs[0]], "publish")).toThrow(/duplicate/);
    for (const [needs, error] of [
      [["leaf", "leaf"], /duplicate/],
      [["absent"], /unknown/],
      [["ci-required"], /cyclic/],
    ] as const) {
      expect(() =>
        expectedJobs(
          jobs.map((job) => (job.name === "publish" ? { ...job, needs } : job)),
          "publish",
        ),
      ).toThrow(error);
    }
    expect(() =>
      assertRequiredJobResults('{"leaf":{"result":"skipped"}}', expectedJobs(jobs, "publish")),
    ).toThrow(/leaf=skipped/);
    expect(() =>
      assertRequiredJobResults('{"publish":{"result":"success"}}', expectedJobs(jobs, "publish")),
    ).toThrow(/coverage/);
  });
  it("accepts only an all-success result map", () => {
    expect(
      assertRequiredJobResults(
        JSON.stringify({
          verify: { result: "success" },
          package: { result: "success" },
        }),
        ["verify", "package"],
      ),
    ).toEqual({
      total: 2,
      failed: [],
    });
  });

  it.each(["failure", "cancelled", "skipped"])("rejects a %s required result", (result) => {
    expect(() =>
      assertRequiredJobResults(
        JSON.stringify({
          verify: { result: "success" },
          package: { result },
        }),
        ["verify", "package"],
      ),
    ).toThrow(`package=${result}`);
  });

  it("rejects shadowed failures at both levels and ignores quoted output data", () => {
    expect(() =>
      assertRequiredJobResults('{"a":{"result":"failure"},"a":{"result":"success"}}', ["a"]),
    ).toThrow(/duplicate/);
    expect(() =>
      assertRequiredJobResults('{"a":{"result":"failure","res\\u0075lt":"success"}}', ["a"]),
    ).toThrow(/duplicate/);
    const outputs = { nested: JSON.stringify({ result: "failure" }), quote: '"job":"value"' };
    expect(
      assertRequiredJobResults(JSON.stringify({ a: { result: "success", outputs } }), ["a"]).total,
    ).toBe(1);
  });

  it("reports every non-success result", () => {
    expect(
      summarizeRequiredJobResults({
        verify: { result: "failure" },
        package: { result: "cancelled" },
      }),
    ).toEqual({
      total: 2,
      failed: [
        { jobId: "verify", result: "failure" },
        { jobId: "package", result: "cancelled" },
      ],
    });
  });
});
