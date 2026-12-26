import { describe, expect, it } from "vitest";

import {
  assertRequiredJobResults,
  summarizeRequiredJobResults,
} from "../../../scripts/check-ci-required-results.mjs";

describe("required CI result aggregation", () => {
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
