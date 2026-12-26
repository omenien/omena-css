import { describe, expect, it } from "vitest";
import {
  beginSyntaxBatch,
  syntaxPass,
  rustIteratorClosures,
  finishSyntaxProbe,
} from "../../../scripts/lib/rust-identifier-syntax";
import {
  partitionMutations,
  expectedRejection,
} from "../../../scripts/lib/identifier-mutation-runner.mjs";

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
    for (const root of ["iter", "into_iter"]) {
      const base = "ctx.items." + root + "()";
      for (const chain of [
        "",
        ".cloned().rev()",
        ".skip(n.min(2)) .take(3)",
        ".peek().x(1)".repeat(1000),
      ]) {
        const input = base + chain + ".find_map( |&mut value| v)";
        expect(rustIteratorClosures(input)).toEqual([
          {
            index: 0,
            receiver: "ctx.items",
            into: root === "into_iter",
            simple: "value",
            pattern: "&mut value",
          },
        ]);
      }
      expect(rustIteratorClosures(base + ".x()".repeat(3000) + ".finish()")).toEqual([]);
      expect(rustIteratorClosures(base + ".fold(0,|a,b| c)")).toEqual([]);
    }
    expect(rustIteratorClosures("a.iter().map(|x|x).any(|n|1)").map((x) => x.simple)).toEqual([
      "x",
    ]);
  });
  it("keeps adjacent and nested iterator owners separate", () => {
    const scan = (s: string) =>
      rustIteratorClosures(s).map(({ receiver, pattern, index }) => [
        receiver,
        pattern,
        s.slice(index, index + receiver.length),
      ]);
    expect(scan("f(a.iter().next(), b.iter().any(|c| c.raw))")).toEqual([["b", "c", "b"]]);
    expect(scan("x.iter().skip(y.iter().count()).all(|v| v)")).toEqual([["x", "v", "x"]]);
    expect(scan("x.iter().any(|u| z.items.iter().find(move |(a,b)| u))")).toEqual([
      ["x", "u", "x"],
      ["z.items", "(a,b)", "z.items"],
    ]);
    expect(scan("a.iter().filter(|v|v).find(|t|t)")).toEqual([["a", "v", "a"]]);
    expect(scan("xs.iter().next(); named.map(|x|x)")).toEqual([]);
  });
});
