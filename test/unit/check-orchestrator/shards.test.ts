import { describe, expect, it } from "vitest";
import { loadCheckManifest, resolveGateTarget } from "../../../packages/check-orchestrator/src";
import {
  bundleShardNames,
  resolveShardMembers,
} from "../../../packages/check-orchestrator/src/manifest/shards";

describe("check orchestrator bundle shards", () => {
  it("isolates the long-running query API and query core paths", () => {
    const closureFast = resolveGateTarget(loadCheckManifest(), "rust/closure-fast");
    const deps = closureFast?.referencedTargets ?? [];

    expect(resolveShardMembers("rust/closure-fast", "query-api-authority", deps)).toEqual(
      new Set(["rust/runtime-query-api-hardening", "rust/omena-syntax-authority-raw-scan-census"]),
    );
    expect(resolveShardMembers("rust/closure-fast", "query-core", deps)).toEqual(
      new Set([
        "rust/omena-query/core-contract",
        "rust/omena-query/runtime-contract",
        "rust/omena-query/dead-reexports",
        "rust/omena-query/visibility-experiment",
        "rust/omena-query/public-surface-all-features",
      ]),
    );
    expect(resolveShardMembers("rust/closure-fast", "rest", deps)).not.toContain(
      "rust/runtime-query-api-hardening",
    );
    expect(bundleShardNames("rust/closure-fast")).toContain("query-api-authority");
    expect(bundleShardNames("rust/closure-fast").at(-1)).toBe("rest");
  }, 5_000);

  it("runs line-index API verification in the tool-equipped API-surface shard", () => {
    const productContracts = resolveGateTarget(loadCheckManifest(), "rust/product-test-contracts");
    const deps = productContracts?.referencedTargets ?? [];

    expect(resolveShardMembers("rust/product-test-contracts", "api-surface", deps)).toContain(
      "rust/line-index-authority",
    );
    expect(resolveShardMembers("rust/product-test-contracts", "rest", deps)).not.toContain(
      "rust/line-index-authority",
    );
  });
});

it("rejects duplicate bundle members, empty complements and inherited shard names", () => {
  const gate = resolveGateTarget(loadCheckManifest(), "rust/contracts")!;
  const deps = gate.referencedTargets!;
  const named = [...resolveShardMembers(gate.id, "public-surface", deps)];
  expect(() => resolveShardMembers(gate.id, "rest", [...deps, deps[0]!])).toThrow(/duplicate/);
  expect(() => resolveShardMembers(gate.id, "rest", named)).toThrow(/Empty rest/);
  expect(() => resolveShardMembers(gate.id, "constructor", deps)).toThrow(/Unknown shard/);
}, 5000);
