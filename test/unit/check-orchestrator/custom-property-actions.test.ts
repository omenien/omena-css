import { describe, expect, it } from "vitest";
import {
  assertNamedTest,
  assertScriptMutation,
} from "../../../scripts/lib/custom-property-test-result";

const success = {
  status: 0,
  signal: null,
  stdout: "test unit::probe ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;",
  stderr: "",
};
const failure = {
  status: 101,
  signal: null,
  stdout: "test unit::probe ... FAILED\ntest result: FAILED. 0 passed; 1 failed; 0 ignored;",
  stderr: "thread 'unit::probe' panicked at src/lib.rs:50:9: InvalidAtComputedValueTime",
};
describe("custom property execution evidence", () => {
  it("requires one named test, including ignored tests when specifically selected", () => {
    assertNamedTest(success, "probe", "ok");
    assertNamedTest(failure, "probe", "FAILED");
    for (const stdout of [
      "running 0 tests",
      success.stdout.replace("probe", "other_probe"),
      success.stdout.replace("... ok", "... ignored"),
      success.stdout + "\n" + success.stdout,
    ]) {
      expect(() => assertNamedTest({ ...success, stdout }, "probe", "ok")).toThrow();
    }
  });
  it("rejects incomplete and unrelated failures", () => {
    for (const variant of [
      { status: null },
      { signal: "SIGKILL" as const },
      { error: new Error("ENOBUFS") },
      { stderr: "error[E0101]: 12px" },
      { stderr: failure.stderr + "\nerror: could not compile" },
      { stdout: "test unit::probe ... FAILED" },
    ]) {
      expect(() => assertNamedTest({ ...failure, ...variant }, "probe", "FAILED")).toThrow();
    }
    const script = {
      ...success,
      status: 1,
      stderr: "AssertionError [ERR_ASSERTION]: expected the frozen case\n    at unrelated",
    };
    assertScriptMutation(script, "fixture", "expected the frozen case");
    expect(() => assertScriptMutation(script, "fixture", "unrelated")).toThrow();
    expect(() =>
      assertScriptMutation({ ...script, status: 2 }, "fixture", "expected the frozen case"),
    ).toThrow();
  });
});
