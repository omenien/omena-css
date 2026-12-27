import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

type IdentityTier = "session-stable" | "snapshot-local" | "session-runtime";

interface ScannedCollection {
  readonly id: string;
  readonly sourcePath: string;
  readonly sourceAnchor: string;
  readonly owner: string;
  readonly name: string;
  readonly collectionType: string;
  readonly keyType: string;
}

interface InventoryEntry extends ScannedCollection {
  readonly identityTier: IdentityTier;
  readonly persistentIdentityKey: boolean;
  readonly justification: string;
}

interface ScanTarget {
  readonly sourcePath: string;
  readonly structOwners?: readonly string[];
  readonly functionParameters?: readonly {
    readonly functionName: string;
    readonly parameterName: string;
  }[];
}

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const contractPath = "rust/omena-two-tier-identity-contract.md";
const inventoryPath = "rust/omena-two-tier-identity-inventory.json";

const crossSessionPersistentStoreTargets = [
  "rust/crates/omena-lsp-server/src/disk_cache.rs",
  "rust/crates/omena-lsp-server/src/source_document_cache.rs",
  "rust/crates/omena-lsp-server/src/source_type_fact_cache.rs",
  "rust/crates/omena-lsp-server/src/workspace_occurrence_cache.rs",
] as const;

const sessionStableStringKeyCollections = new Set([
  "rust/crates/omena-lsp-server/src/state.rs#LspFileIdentityInterner.ids_by_storage_uri",
  "rust/crates/omena-lsp-server/src/state.rs#LspFileIdentityInterner.ids_by_uri_alias",
  "rust/crates/omena-lsp-server/src/state.rs#LspResolutionSettings.bridge_external_sif_urls",
  "rust/crates/omena-lsp-server/src/state.rs#LspResolutionSettings.config_inputs",
  "rust/crates/omena-lsp-server/src/state.rs#LspResolutionSettings.workspace_style_resolution_inputs",
  "rust/crates/omena-lsp-server/src/state.rs#LspShellState.foreign_read_gaps",
  "rust/crates/omena-lsp-server/src/state.rs#LspShellState.index_edits",
  "rust/crates/omena-lsp-server/src/state.rs#LspShellState.source_type_fact_cache",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleMemoHostV0.committed_module_interface_changed_paths",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleMemoHostV0.files_by_path",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleMemoHostV0.registered_style_paths",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleMemoHostV0.source_files_by_path",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleRevisionSelectorV0.changed_module_interface_paths",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleRevisionSelectorV0.files_by_path",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleWorkspaceTransactionCommitV0.changed_module_interface_paths",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleWorkspaceTransactionCommitV0.changed_style_paths",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleWorkspaceTransactionCoreCommitV0.changed_module_interface_paths",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleWorkspaceTransactionCoreCommitV0.changed_style_paths",
  "rust/crates/omena-query/src/style/salsa_memo.rs#OmenaQueryStyleWorkspaceTransactionV0.registered_style_paths",
]);

const sessionStablePathKeyCollections = new Set([
  "rust/crates/omena-lsp-server/src/state.rs#LspShellState.swept_legacy_cache_roots",
]);

const scanTargets: readonly ScanTarget[] = [
  {
    sourcePath: "rust/crates/omena-query/src/style/salsa_memo.rs",
    structOwners: [
      "OmenaQueryStyleRevisionSelectorV0",
      "OmenaQueryStyleWorkspaceTransactionCommitV0",
      "OmenaQueryStyleWorkspaceTransactionCoreCommitV0",
      "OmenaQueryStyleWorkspaceTransactionV0",
      "OmenaQueryStyleMemoHostV0",
    ],
  },
  {
    sourcePath: "rust/crates/omena-lsp-server/src/state.rs",
    structOwners: [
      "LspFileIdentityInterner",
      "LspResolutionSettings",
      "LspReverseDependencyIndexMemo",
      "LspShellState",
    ],
  },
  {
    sourcePath: "rust/crates/omena-lsp-server/src/tide/demand.rs",
    structOwners: ["TideRepublishConeV0"],
  },
  {
    sourcePath: "rust/crates/omena-parser/src/closed_world/authority.rs",
    functionParameters: [
      {
        functionName: "compute_reachability",
        parameterName: "by_instance",
      },
      {
        functionName: "stable_closure_hash",
        parameterName: "by_instance",
      },
    ],
  },
];

function main(): void {
  assertStringKeyClassificationPolicy();
  assertNoSessionScopedIdsInCrossSessionStores();
  const expected = buildExpectedInventory();
  const inventoryFullPath = path.join(repoRoot, inventoryPath);
  if (process.argv.includes("--write")) {
    writeFileSync(inventoryFullPath, `${stableJson(expected)}\n`);
    console.log(`wrote ${inventoryPath}: entries=${expected.length}`);
    return;
  }

  assertContractText();
  assert.ok(existsSync(inventoryFullPath), `${inventoryPath} must exist`);
  let actual = JSON.parse(readFileSync(inventoryFullPath, "utf8")) as readonly InventoryEntry[];
  if (process.argv.includes("--inject-missing-file-id-collection")) {
    actual = actual.filter(
      (entry) =>
        entry.id !== "rust/crates/omena-lsp-server/src/tide/demand.rs#TideRepublishConeV0.members",
    );
  }
  assert.deepEqual(
    actual,
    expected,
    `${inventoryPath} is out of date; run this check with --write`,
  );

  const persistentSnapshotLocal = actual.filter(
    (entry) => entry.identityTier === "snapshot-local" && entry.persistentIdentityKey,
  );
  assert.deepEqual(
    persistentSnapshotLocal,
    [],
    "snapshot-local keys must not key persistent identity stores",
  );

  const tierBuckets = new Set(actual.map((entry) => entry.identityTier));
  assert.ok(tierBuckets.has("session-stable"), "inventory must cover session-stable entries");
  assert.ok(tierBuckets.has("session-runtime"), "inventory must cover session-runtime entries");
  assert.ok(
    actual.length >= 14,
    `inventory must cover a non-vacuous structure count; got ${actual.length}`,
  );

  console.log(
    `two-tier identity contract: entries=${actual.length} sessionStable=${
      actual.filter((entry) => entry.identityTier === "session-stable").length
    } sessionRuntime=${actual.filter((entry) => entry.identityTier === "session-runtime").length}`,
  );
}

function assertContractText(): void {
  const text = readFileSync(path.join(repoRoot, contractPath), "utf8");
  for (const required of [
    "Clause T1",
    "Clause T2",
    "Clause T3",
    "Clause T4",
    "ModuleIdV0",
    "ModuleInstanceKeyV0",
    "LspFileId",
    "StableNodeKeyU64V0",
    "OmenaWorkspaceSnapshotIdV0",
    "STYLE_IDENTITY_CACHE_VERSION",
    "CANONICALIZE_PATH_CACHE_VERSION",
    "Fact-Key Interning",
    "Cache Generation Clocks",
    "RE-KEY-NOT-GENESIS",
    "mints no new id space",
    "hand-curated scan allowlist",
  ]) {
    assert.ok(text.includes(required), `${contractPath} must include ${required}`);
  }
}

function buildExpectedInventory(): readonly InventoryEntry[] {
  const scannedCollections = scanTargets.flatMap((target) => scanTarget(target));
  const scannedIds = new Set(scannedCollections.map((entry) => entry.id));
  const staleStringKeyClassifications = [...sessionStableStringKeyCollections].filter(
    (id) => !scannedIds.has(id),
  );
  assert.deepEqual(
    staleStringKeyClassifications,
    [],
    "session-stable String-key classifications must name live scanned collections",
  );
  const stalePathKeyClassifications = [...sessionStablePathKeyCollections].filter(
    (id) => !scannedIds.has(id),
  );
  assert.deepEqual(
    stalePathKeyClassifications,
    [],
    "session-stable PathBuf-key classifications must name live scanned collections",
  );
  return [
    ...scannedCollections.map(classifyCollection),
    declaredIdentityTypeEntry(
      "rust/crates/omena-incremental/src/lib.rs",
      "OmenaWorkspaceSnapshotIdV0",
      "session-stable",
      "OmenaWorkspaceSnapshotIdV0 re-keys IncrementalRevisionV0 for snapshot-consuming result surfaces.",
    ),
  ].sort((left, right) => left.id.localeCompare(right.id));
}

function scanTarget(target: ScanTarget): readonly ScannedCollection[] {
  const fullPath = path.join(repoRoot, target.sourcePath);
  const source = readFileSync(fullPath, "utf8");
  const lines = source.split(/\r?\n/);
  const entries: ScannedCollection[] = [];
  let activeStruct: string | null = null;
  let structDepth = 0;
  let activeFunction: string | null = null;
  let functionParenDepth = 0;

  lines.forEach((line, index) => {
    const lineNumber = index + 1;
    const structMatch = /^\s*(?:pub(?:\([^)]*\))?\s+)?struct\s+([A-Za-z0-9_]+)/.exec(line);
    if (structMatch) {
      activeStruct = structMatch[1];
      structDepth = braceDelta(line);
    } else if (activeStruct) {
      structDepth += braceDelta(line);
      if (structDepth <= 0) activeStruct = null;
    }

    const functionMatch = /^\s*fn\s+([A-Za-z0-9_]+)\s*\(/.exec(line);
    if (functionMatch) {
      activeFunction = functionMatch[1];
      functionParenDepth = parenDelta(line);
    }

    if (activeStruct && target.structOwners?.includes(activeStruct)) {
      const collection = parseCollectionDeclaration(line);
      if (collection) {
        entries.push(toScannedCollection(target.sourcePath, lineNumber, activeStruct, collection));
      }
    }

    if (target.functionParameters && activeFunction) {
      const shouldScan = target.functionParameters.some(
        (parameter) =>
          parameter.functionName === activeFunction && line.includes(`${parameter.parameterName}:`),
      );
      if (shouldScan) {
        const collection = parseCollectionDeclaration(line);
        if (collection) {
          entries.push(
            toScannedCollection(target.sourcePath, lineNumber, activeFunction, collection),
          );
        }
      }
    }

    if (activeFunction) {
      if (!functionMatch) {
        functionParenDepth += parenDelta(line);
      }
      if (functionParenDepth <= 0) activeFunction = null;
    }
  });

  return entries;
}

function declaredIdentityTypeEntry(
  sourcePath: string,
  typeName: string,
  identityTier: IdentityTier,
  justification: string,
): InventoryEntry {
  const source = readFileSync(path.join(repoRoot, sourcePath), "utf8");
  const lineIndex = source.split(/\r?\n/).findIndex((line) => line.includes(`struct ${typeName}`));
  assert.ok(lineIndex >= 0, `${typeName} must exist in ${sourcePath}`);
  return {
    id: `${sourcePath}#${typeName}`,
    sourcePath,
    sourceAnchor: `${sourcePath}:${lineIndex + 1}`,
    owner: "DeclaredIdentityType",
    name: typeName,
    collectionType: "IdentityType",
    keyType: typeName,
    identityTier,
    persistentIdentityKey: true,
    justification,
  };
}

function toScannedCollection(
  sourcePath: string,
  lineNumber: number,
  owner: string,
  collection: Omit<ScannedCollection, "id" | "sourcePath" | "sourceAnchor" | "owner">,
): ScannedCollection {
  return {
    id: `${sourcePath}#${owner}.${collection.name}`,
    sourcePath,
    sourceAnchor: `${sourcePath}:${lineNumber}`,
    owner,
    ...collection,
  };
}

function parseCollectionDeclaration(
  line: string,
): Omit<ScannedCollection, "id" | "sourcePath" | "sourceAnchor" | "owner"> | null {
  const match =
    /(?:pub(?:\([^)]*\))?\s+)?(?<name>[A-Za-z0-9_]+)\s*:\s*&?(?<type>(?:BTreeMap|HashMap|IndexMap|BTreeSet|HashSet)<.+>)/.exec(
      line,
    );
  if (!match?.groups) return null;
  const collectionType = normalizeType(match.groups.type.replace(/[,;]\s*$/, ""));
  const container = /^([A-Za-z0-9_]+)</.exec(collectionType)?.[1];
  assert.ok(container, `missing container in ${line}`);
  const inner = collectionType.slice(container.length + 1, -1);
  const args = splitTopLevel(inner);
  const keyType = container.endsWith("Set") ? args[0] : args[0];
  return {
    name: match.groups.name,
    collectionType,
    keyType: normalizeType(keyType),
  };
}

function classifyCollection(entry: ScannedCollection): InventoryEntry {
  const lowerName = entry.name.toLowerCase();
  const lowerKey = entry.keyType.toLowerCase();

  if (lowerName.includes("progress_request_token")) {
    return {
      ...entry,
      identityTier: "session-runtime",
      persistentIdentityKey: false,
      justification:
        "LSP server request tokens are protocol runtime state, not cross-snapshot identity keys.",
    };
  }

  if (lowerKey.includes("usize") || lowerKey.includes("span") || lowerKey.includes("range")) {
    return {
      ...entry,
      identityTier: "snapshot-local",
      persistentIdentityKey: true,
      justification:
        "Byte positions, spans, and arena indices are snapshot-local and cannot key persistent stores.",
    };
  }

  if (entry.keyType === "String" && sessionStableStringKeyCollections.has(entry.id)) {
    return {
      ...entry,
      identityTier: "session-stable",
      persistentIdentityKey: true,
      justification:
        "String key is a canonical style path, URI, URL, or content hash in the scanned persistent store.",
    };
  }

  if (entry.keyType === "PathBuf" && sessionStablePathKeyCollections.has(entry.id)) {
    return {
      ...entry,
      identityTier: "session-stable",
      persistentIdentityKey: true,
      justification:
        "PathBuf is a workspace cache root retained only to deduplicate legacy-cache maintenance within one LSP session.",
    };
  }

  if (entry.keyType === "LspFileId") {
    return {
      ...entry,
      identityTier: "session-stable",
      persistentIdentityKey: true,
      justification:
        "LspFileId is assigned by the session file-identity interner and is stable across revisions in memory; cross-session disk stores are separately forbidden from naming it.",
    };
  }

  if (entry.keyType === "ModuleInstanceKeyV0") {
    return {
      ...entry,
      identityTier: "session-stable",
      persistentIdentityKey: true,
      justification:
        "ModuleInstanceKeyV0 keys a module path plus configuration in the closed-world linker.",
    };
  }

  throw new Error(`unclassified scanned identity key ${entry.id}: ${entry.keyType}`);
}

function assertNoSessionScopedIdsInCrossSessionStores(): void {
  const injected = process.argv.includes("--inject-persistent-lsp-file-id")
    ? "\nstruct InjectedShard { by_file: BTreeMap<LspFileId, Vec<u8>> }\n"
    : "";
  const violations = crossSessionPersistentStoreTargets.flatMap((sourcePath, index) => {
    const source = `${readFileSync(path.join(repoRoot, sourcePath), "utf8")}${
      index === 0 ? injected : ""
    }`;
    return source
      .split(/\r?\n/u)
      .flatMap((line, lineIndex) =>
        line.includes("LspFileId") ? [`${sourcePath}:${lineIndex + 1}`] : [],
      );
  });
  assert.deepEqual(
    violations,
    [],
    "session-scoped LspFileId must not reach a cross-session persistent cache store",
  );
}

function assertStringKeyClassificationPolicy(): void {
  const unknownStringKey: ScannedCollection = {
    id: "synthetic#ScratchState.fact_key",
    sourcePath: "synthetic.rs",
    sourceAnchor: "synthetic.rs:1",
    owner: "ScratchState",
    name: "fact_key",
    collectionType: "BTreeMap<String, u32>",
    keyType: "String",
  };
  assert.throws(
    () => classifyCollection(unknownStringKey),
    /unclassified scanned identity key/u,
    "new String-keyed stores must require an explicit identity classification",
  );
}

function splitTopLevel(value: string): readonly string[] {
  const parts: string[] = [];
  let depth = 0;
  let start = 0;
  for (let index = 0; index < value.length; index += 1) {
    const char = value[index];
    if (char === "<" || char === "(" || char === "[" || char === "{") depth += 1;
    if (char === ">" || char === ")" || char === "]" || char === "}") depth -= 1;
    if (char === "," && depth === 0) {
      parts.push(normalizeType(value.slice(start, index)));
      start = index + 1;
    }
  }
  parts.push(normalizeType(value.slice(start)));
  return parts;
}

function normalizeType(value: string): string {
  return value.replace(/\s+/g, " ").trim();
}

function braceDelta(line: string): number {
  let delta = 0;
  for (const char of line) {
    if (char === "{") delta += 1;
    if (char === "}") delta -= 1;
  }
  return delta;
}

function parenDelta(line: string): number {
  let delta = 0;
  for (const char of line) {
    if (char === "(") delta += 1;
    if (char === ")") delta -= 1;
  }
  return delta;
}

function stableJson(value: unknown): string {
  return JSON.stringify(value, null, 2);
}

main();
