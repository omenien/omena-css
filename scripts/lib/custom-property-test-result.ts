import { strict as assert } from "node:assert";
import type { SpawnSyncReturns } from "node:child_process";

type CommandResult = Pick<
  SpawnSyncReturns<string | Buffer>,
  "status" | "signal" | "error" | "stdout" | "stderr"
>;

export function testOutput(result: CommandResult): string {
  assert.ifError(result.error);
  assert.equal(result.signal, null, "a terminated command is not a test result");
  return [result.stdout, result.stderr].join("\n").replaceAll("\r\n", "\n");
}

// A cargo filter is a substring search and returns success for zero tests.
// Require exactly the named libtest case, even for --ignored release runs.
export function assertNamedTest(
  result: CommandResult,
  test: string,
  expected: "ok" | "FAILED",
): string {
  const output = testOutput(result);
  const hint = test + ": expected " + expected + "\n" + output.slice(-2800);
  const cases = [...output.matchAll(/^test ([^\s]+) \.\.\. (ok|FAILED|ignored)\b/gmu)];
  assert.equal(result.status, expected === "ok" ? 0 : 101, hint);
  assert.equal(cases.length, 1, hint);
  assert.equal(cases[0]?.[1]?.split("::").at(-1), test, hint);
  assert.equal(cases[0]?.[2], expected, hint);
  if (expected === "FAILED") {
    assert.match(output, /test result: FAILED\. 0 passed; 1 failed;/u, hint);
    assert.match(output, /panicked at /u, hint);
    assert.doesNotMatch(output, /error\[E\d+\]|error: could not compile/u, hint);
  } else {
    assert.match(output, /test result: ok\. 1 passed; 0 failed;/u, hint);
  }
  return output;
}

export function assertScriptMutation(result: CommandResult, label: string, needle: string): void {
  const output = testOutput(result);
  const hint = label + ": expected assertion " + needle + "\n" + output.slice(-2500);
  assert.equal(result.status, 1, hint);
  const assertion = output.split("AssertionError [ERR_ASSERTION]: ")[1];
  assert.ok(assertion?.split("\n    at ")[0]?.includes(needle), hint);
}
