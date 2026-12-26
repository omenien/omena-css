export interface BundleShardTable {
  readonly [shardName: string]: readonly string[];
}

const REST_SHARD_NAME = "rest";

export const BUNDLE_SHARDS: { readonly [bundleId: string]: BundleShardTable } = {
  "rust/closure-fast": {
    "query-api-authority": [
      "rust/runtime-query-api-hardening",
      "rust/omena-syntax-authority-raw-scan-census",
    ],
    "query-core": [
      "rust/omena-query/core-contract",
      "rust/omena-query/runtime-contract",
      "rust/omena-query/dead-reexports",
      "rust/omena-query/visibility-experiment",
      "rust/omena-query/public-surface-all-features",
    ],
    "query-transform-lsp": [
      "rust/omena-query/transform-contract",
      "rust/omena-lsp-server/boundary",
    ],
    "query-cascade": ["rust/omena-cascade/boundary"],
    "diff-core": [
      "rust/omena-diff-test-core",
      "rust/omena-diff-test-extended",
      "rust/omena-bundler/linked-emission-byte-differential",
      "rust/omena-bundler/linked-emission-falsifier-disclosure",
    ],
    "diff-specs": ["rust/omena-diff-test-wpt", "rust/omena-diff-test-sass-spec"],
    "semantic-analysis": [
      "rust/demand-sliced-monotone-fact-propagation-relocation-gate",
      "rust/demand-sliced-monotone-fact-propagation-settle-soak",
      "rust/discharge-ledger",
      "rust/semantic/preservation-model-conformance",
      "rust/translation-validation-kill-rate",
      "rust/verification-plane-closure",
      "rust/oss-corpus-farm-determinism",
      "rust/oss-corpus-farm-regressions",
      "rust/lint-finding-census",
      "rust/ranked-set-loss-census",
      "rust/proof-kernel",
      "rust/proof-kernel-self-produced-census",
      "rust/guarded-cascade-winner-closure",
    ],
  },
  // Measured partition (ledger p95, target <=8m). The FFD proposal
  // put public-surface-clean in rest; it is deliberately co-located with
  // public-surface instead — its 1.2s measurement rides the rustdoc JSON the
  // member just built (a rest-side solo run would rebuild it for minutes).
  // Named shard p95 ~7.5m, rest ~4.6m.
  "rust/contracts": {
    "public-surface": [
      "rust/omena-reactive/public-surface",
      "rust/omena-reactive/public-surface-clean",
      "rust/omena-lsp-server/tide-sole-authority",
    ],
  },
  "rust/product-test-contracts": {
    "api-surface": [
      "rust/omena-bundler/public-surface",
      "rust/omena-cascade/layer-rank-construction",
      "rust/published-crate-surface-register",
      "rust/line-index-authority",
    ],
  },
};

export function bundleShardNames(bundleId: string): readonly string[] {
  const table = BUNDLE_SHARDS[bundleId];
  if (!table) {
    return [];
  }
  return [...Object.keys(table), REST_SHARD_NAME];
}

export function resolveShardMembers(
  bundleId: string,
  shardName: string,
  bundleDeps: readonly string[],
): ReadonlySet<string> {
  const table = BUNDLE_SHARDS[bundleId];
  if (!table) {
    throw new Error(`Bundle "${bundleId}" has no shard table.`);
  }
  if (bundleDeps.length === 0) {
    throw new Error(`Bundle "${bundleId}" has no resolvable deps for sharding.`);
  }
  const depSet = new Set(bundleDeps);
  if (depSet.size !== bundleDeps.length)
    throw new Error(`Bundle "${bundleId}" contains duplicate deps`);
  const named = new Set<string>();
  for (const [name, members] of Object.entries(table)) {
    if (!members.length || name === REST_SHARD_NAME)
      throw new Error(`Empty or reserved shard "${name}" in "${bundleId}"`);
    for (const member of members) {
      if (!depSet.has(member)) {
        throw new Error(
          `Shard "${name}" of bundle "${bundleId}" pins "${member}", which is not a bundle dep.`,
        );
      }
      if (named.has(member)) {
        throw new Error(
          `Gate "${member}" appears in more than one named shard of bundle "${bundleId}".`,
        );
      }
      named.add(member);
    }
  }
  if (named.size === depSet.size) throw new Error(`Empty rest shard in "${bundleId}"`);
  if (shardName === REST_SHARD_NAME) {
    return new Set(bundleDeps.filter((dep) => !named.has(dep)));
  }
  const members = table[shardName];
  if (!Object.hasOwn(table, shardName) || !members) {
    throw new Error(
      `Unknown shard "${shardName}" for bundle "${bundleId}". Known: ${bundleShardNames(bundleId).join(", ")}.`,
    );
  }
  return new Set(members);
}
