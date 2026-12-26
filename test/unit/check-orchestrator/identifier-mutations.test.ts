import { describe, expect, it } from "vitest";
import {
  beginSyntaxBatch,
  syntaxPass,
  finishSyntaxProbe,
} from "../../../scripts/lib/rust-identifier-syntax";
import {
  partitionMutations,
  expectedRejection,
} from "../../../scripts/lib/identifier-mutation-runner.mjs";
import { readFileSync } from "node:fs";
import path from "node:path";

describe("identifier authority mutation execution", () => {
  it("requires a specific assertion on exit one, never a diagnostic followed by an infrastructure failure", () => {
    const sig = "expected issue at file.rs:#:binding";
    const result = {
      status: 1,
      signal: null,
      stderr:
        "AssertionError [ERR_ASSERTION]: expected issue at file.rs:42:binding\n    at checker",
    };
    expect(expectedRejection(result, sig)).toBe(true);
    for (const change of [
      { signal: "SIGKILL" },
      { status: 0 },
      { status: 137 },
      { status: null },
      { error: new Error("launch") },
      { stderr: "error " + sig },
      { stderr: result.stderr + "\n" + result.stderr },
      { stderr: result.stderr.replace("binding", "different") },
    ]) {
      expect(expectedRejection({ ...result, ...change }, sig)).toBe(false);
    }
  });
  it("covers every distinct read and write exactly once in every supported partition scheme", () => {
    const cases = [80, 92, 50, 30, 17, 4, 1].map((weight, i) => ({ weight, id: "case-" + i }));
    for (const count of [1, 2, 3]) {
      const schedule = partitionMutations(cases, count);
      expect(partitionMutations([...cases].reverse(), count)).toEqual(schedule);
      expect(
        new Set(schedule.map((x: { assignedPartition: number }) => x.assignedPartition)).size,
      ).toBe(count);
      expect(schedule.map((x: { id: string }) => x.id).sort()).toEqual(
        cases.map((x) => x.id).sort(),
      );
    }
    expect(() => partitionMutations([...cases, cases[0]], 3)).toThrow();
    expect(() => partitionMutations(cases, 0)).toThrow();
  });
  it("reuses only identical syntax and discards overlays and transfer state", () => {
    beginSyntaxBatch();
    const initial = syntaxPass();
    const text = "fn name(){ f() }";
    const box = initial.table<readonly { offset: number }[]>("calls");
    const frozen = box.set(text, [{ offset: 11 }]);
    expect(Object.isFrozen(frozen[0])).toBe(true);
    expect(Object.isFrozen(frozen)).toBe(true);
    initial.stats.transfers++;
    expect(() => syntaxPass()).toThrow(/overlapping/);
    finishSyntaxProbe();
    const second = syntaxPass();
    const calls = second.table<readonly { offset: number }[]>("calls");
    expect(calls.get(text)).toBe(frozen);
    expect(second.table("functions").get(text)).toBeUndefined();
    const edit = text.replace("f()", "g()");
    expect(calls.get(edit)).toBeUndefined();
    expect(calls.get("/*" + text)).toBeUndefined();
    calls.set(edit, [{ offset: 11 }]);
    expect(finishSyntaxProbe()).toMatchObject({ reused: 1, parsed: 1, transfers: 0 });
    const third = syntaxPass().table("calls");
    expect(third.get(text)).toBe(frozen);
    expect(third.get(edit)).toBeUndefined();
    finishSyntaxProbe();
    expect(() => finishSyntaxProbe()).toThrow();
  });
  it("preserves captures across iterator chains and bounds a long failing prefix", () => {
    const checker = readFileSync(
      path.resolve(__dirname, "../../../scripts/check-rust-omena-identifier-authority-census.ts"),
      "utf8",
    );
    const literals = checker
      .split("\n")
      .filter((line) => line.includes("rposition)") && line.includes("filter_map|find|find_map"))
      .map((line) => line.trim());
    expect(literals.length).toBeGreaterThan(0);
    for (const literal of literals) {
      const now = new RegExp(literal.slice(1, literal.lastIndexOf("/")), "gu");
      const old = new RegExp(
        now.source.replace(String.raw`\))?\s*\.(?:any`, String.raw`\))*\s*\.(?:any`),
        "gu",
      );
      expect(now.source).not.toEqual(old.source);
      const captures = (s: string, r: RegExp) => Array.from(s.matchAll(r), (m) => [m.index, ...m]);
      for (let i = 0; i < 7; i++)
        for (const suffix of [
          ".all(|mut value| v)",
          ".find_map( |&x| a)",
          ".fold(0,|a,b| c)",
          ".any(|a| b)",
          ".map(|x|x).any(|n|1)",
          ".none(",
        ]) {
          const chain = "a.iter()" + ".peek().x(1)".repeat(i) + suffix;
          expect(captures(chain, now)).toEqual(captures(chain, old));
        }
      expect(captures("a.iter()" + ".x()".repeat(3000) + ".finish()", now)).toEqual([]);
    }
  });
});
