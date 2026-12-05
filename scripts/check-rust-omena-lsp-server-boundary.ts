import { resolveScanSurfaceForScanner } from "../packages/check-orchestrator/src/evidence/scan-surface-manifest";
import { spawnSync } from "node:child_process";
import { readFileSync, statSync } from "node:fs";
import path from "node:path";
import { strict as assert } from "node:assert";
import { buildServerCapabilities } from "../server/lsp-server/src/server-capabilities";
import { readRustPackageMetadata } from "./rust-package-metadata";

const evidenceScanSurface = resolveScanSurfaceForScanner(import.meta.url);

interface RustOmenaLspServerBoundarySummary {
  readonly schemaVersion: string;
  readonly product: string;
  readonly migrationStatus: string;
  readonly capabilities: {
    readonly textDocumentSync: number;
    readonly definitionProvider: boolean;
    readonly hoverProvider: boolean;
    readonly completionProvider: {
      readonly triggerCharacters: readonly string[];
      readonly resolveProvider: boolean;
    };
    readonly codeActionProvider: {
      readonly codeActionKinds: readonly string[];
      readonly resolveProvider: boolean;
    };
    readonly referencesProvider: boolean;
    readonly codeLensProvider: {
      readonly resolveProvider: boolean;
    };
    readonly renameProvider: {
      readonly prepareProvider: boolean;
    };
    readonly workspace: {
      readonly workspaceFolders: {
        readonly supported: boolean;
        readonly changeNotifications: boolean;
      };
    };
  };
  readonly handlerSurfaces: readonly {
    readonly method: string;
    readonly migrationState: string;
  }[];
  readonly trustBoundary: {
    readonly product: string;
    readonly networkAccess: string;
    readonly verificationOwner: string;
    readonly requestPathPolicy: readonly string[];
    readonly forbiddenRuntimeCapabilities: readonly string[];
    readonly diskWriteSurfaces: readonly CacheWriteSurface[];
  };
  readonly migrationPhases: readonly {
    readonly phase: string;
    readonly goal: string;
    readonly exitGate: string;
  }[];
  readonly blockingWorkPolicy: readonly string[];
  readonly tsgoClientBoundary: {
    readonly product: string;
    readonly runtimeModel: string;
    readonly requestPathPolicy: readonly string[];
  };
  readonly sourceProviderAdapter: {
    readonly product: string;
    readonly candidateOwner: string;
    readonly styleDefinitionOwner: string;
    readonly typeFactOwner: string;
    readonly requestPathPolicy: readonly string[];
    readonly providerSurfaces: readonly string[];
  };
  readonly workspaceRuntimeRegistry: {
    readonly product: string;
    readonly owner: string;
    readonly folderStateOwner: string;
    readonly ownershipPolicy: readonly string[];
    readonly indexedDocumentPolicy: readonly string[];
    readonly requestPathPolicy: readonly string[];
  };
  readonly diagnosticsScheduler: {
    readonly product: string;
    readonly owner: string;
    readonly schedulingModel: string;
    readonly eventPolicy: readonly string[];
    readonly requestPathPolicy: readonly string[];
  };
  readonly queryReuse: {
    readonly product: string;
    readonly owner: string;
    readonly reuseModel: string;
    readonly cachedSurfaces: readonly string[];
    readonly invalidationPolicy: readonly string[];
    readonly requestPathPolicy: readonly string[];
  };
  readonly diskDiagnosticsCache: {
    readonly product: string;
    readonly owner: string;
    readonly cacheModel: string;
    readonly storageLocation: readonly CacheWriteSurface[];
    readonly reusePolicy: readonly string[];
    readonly writePolicy: readonly string[];
    readonly killSwitches: readonly string[];
  };
  readonly thinClientEndpoint: {
    readonly product: string;
    readonly standalonePackage: string;
    readonly splitRepository: string;
    readonly cargoInstallCommand: string;
  };
  readonly multiEditorDistribution: {
    readonly product: string;
    readonly owner: string;
    readonly distributionModel: string;
    readonly supportedEditors: readonly string[];
    readonly installSurfaces: readonly string[];
    readonly documentation: readonly string[];
    readonly endpointPolicy: readonly string[];
  };
  readonly nextDecouplingTargets: readonly string[];
}

interface CacheWriteSurface {
  readonly rootKind: "lspWorkspaceCache" | "bridgeExternalSifCache";
  readonly resolvedRung:
    | "initializationOptions"
    | "environment"
    | "platform"
    | "workspace"
    | "disabled";
  readonly rootShape: string;
  readonly cacheDirectories: readonly string[];
}

const rustSummary = readRustBoundarySummary();
const environmentRustSummary = readRustBoundarySummary({
  OMENA_CACHE_DIR: "/forced-cache-root",
  OMENA_GLOBAL_CACHE_DIR: "",
});
const nodeCapabilities = buildServerCapabilities();
const repoRoot = process.cwd();
const lspPackageMetadata = readRustPackageMetadata("omena-lsp-server", repoRoot);
const lspServerCargoToml = readFileSync(
  path.join(repoRoot, "rust/crates/omena-lsp-server/Cargo.toml"),
  "utf8",
);
const lspServerTestsSource = readFileSync(
  path.join(repoRoot, "rust/crates/omena-lsp-server/src/tests.rs"),
  "utf8",
);
const lspServerDiagnosticsTestsSource = [
  "diagnostics_cascade.rs",
  "diagnostics_publish.rs",
  "diagnostics_sass.rs",
  "diagnostics_style.rs",
]
  .map((filename) =>
    readFileSync(path.join(repoRoot, "rust/crates/omena-lsp-server/src/tests", filename), "utf8"),
  )
  .join("\n");

assert.equal(rustSummary.schemaVersion, "0");
assert.equal(rustSummary.product, "omena-lsp-server.boundary");
assert.equal(rustSummary.migrationStatus, "rustStable");
assert.deepEqual(Object.keys(rustSummary.trustBoundary).toSorted(), [
  "diskWriteSurfaces",
  "forbiddenRuntimeCapabilities",
  "networkAccess",
  "product",
  "requestPathPolicy",
  "verificationOwner",
]);
assert.equal(rustSummary.trustBoundary.product, "omena-lsp-server.trust-boundary");
assert.equal(rustSummary.trustBoundary.networkAccess, "neverFetch");
assert.equal(rustSummary.trustBoundary.verificationOwner, "omena-cli.lock-provenance");
assert.deepEqual(rustSummary.trustBoundary.requestPathPolicy, [
  "analysisTimeUsesLocalWorkspaceOnly",
  "recordedSifEvidenceReadFromDiskWithoutWorkspaceLockAuthority",
  "attestationVerificationOwnedByCli",
  "recordedShardVerdictsVerifiedOfflineWithoutNetworkAuthority",
  "noRegistryFetchOnLspRequestPath",
  "noTransparencyLogLookupOnLspRequestPath",
  "cacheWritesConfinedToDeclaredOwnedRootsNeverNetwork",
]);
assert.deepEqual(rustSummary.trustBoundary.forbiddenRuntimeCapabilities, [
  "registryHttpClient",
  "sigstoreBundleVerifier",
  "transparencyLogClient",
  "socketNetworkIo",
]);
// The hand-authored rung table stays independent of the Rust declaration.
// It includes bridge writes because those execute inside the LSP process.
assert.deepEqual(rustSummary.trustBoundary.diskWriteSurfaces, [
  {
    rootKind: "lspWorkspaceCache",
    resolvedRung: "platform",
    rootShape: "<platformCacheHome>/omena/workspaces/<workspaceIdentityHash>/**",
    cacheDirectories: [
      "diagnostics-cache-v1",
      "source-document-index-v1",
      "source-type-fact-cache-v1",
      "workspace-occurrence-shards-v2",
    ],
  },
  {
    rootKind: "bridgeExternalSifCache",
    resolvedRung: "platform",
    rootShape: "<platformCacheHome>/omena/workspaces/<bridgeWorkspaceIdentityHash>/**",
    cacheDirectories: ["external-sif-v0"],
  },
]);
assert.deepEqual(environmentRustSummary.trustBoundary.diskWriteSurfaces, [
  {
    rootKind: "lspWorkspaceCache",
    resolvedRung: "environment",
    rootShape: "<environmentCacheDir>/omena/workspaces/<workspaceIdentityHash>/**",
    cacheDirectories: [
      "diagnostics-cache-v1",
      "source-document-index-v1",
      "source-type-fact-cache-v1",
      "workspace-occurrence-shards-v2",
    ],
  },
  {
    rootKind: "bridgeExternalSifCache",
    resolvedRung: "environment",
    rootShape: "<environmentCacheDir>/omena/workspaces/<bridgeWorkspaceIdentityHash>/**",
    cacheDirectories: ["external-sif-v0"],
  },
]);
assert.ok(
  !/^\s*engine-style-parser\s*=/.test(lspServerCargoToml),
  "omena-lsp-server must consume style parser facts through omena-query, not a direct engine-style-parser dependency",
);
assert.ok(
  !/^\s*omena-bridge\s*=/.test(lspServerCargoToml),
  "omena-lsp-server must consume source syntax and style URI facts through omena-query, not a direct omena-bridge dependency",
);
assertLspServerHasNoNetworkSurface(repoRoot);
assert.ok(
  [
    "mod diagnostics_cascade;",
    "mod diagnostics_publish;",
    "mod diagnostics_sass;",
    "mod diagnostics_style;",
  ].every((moduleDeclaration) => lspServerTestsSource.includes(moduleDeclaration)),
  "omena-lsp-server tests must keep diagnostics coverage in split diagnostics modules",
);
for (const requiredDiagnosticsTest of [
  "resolves_style_diagnostics_and_code_actions_from_opened_style_documents",
  "resolves_graph_aware_sass_diagnostics_from_opened_style_documents",
  "resolves_unnecessary_tags_for_cascade_style_diagnostics",
  "refreshes_open_document_diagnostics_after_initialized_indexing",
  "dedupes_watched_style_diagnostics_notifications",
]) {
  assert.ok(
    lspServerDiagnosticsTestsSource.includes(requiredDiagnosticsTest),
    `omena-lsp-server diagnostics split must retain ${requiredDiagnosticsTest}`,
  );
}

assert.deepEqual(rustSummary.capabilities, nodeCapabilities);
assert.deepEqual(
  rustSummary.handlerSurfaces.map((surface) => surface.method).toSorted(),
  [
    "$/cancelRequest",
    "omena/clearCaches",
    "omena/explain",
    "omena/explainHoverTrace",
    "omena/rustCascadeAtPosition",
    "omena/rustStyleContextIndex",
    "textDocument/codeAction",
    "textDocument/codeLens",
    "textDocument/colorPresentation",
    "textDocument/completion",
    "textDocument/definition",
    "textDocument/didChange",
    "textDocument/didClose",
    "textDocument/didOpen",
    "textDocument/documentColor",
    "textDocument/documentLink",
    "textDocument/hover",
    "textDocument/prepareRename",
    "textDocument/publishDiagnostics",
    "textDocument/references",
    "textDocument/rename",
    "initialized",
    "workspace/didChangeConfiguration",
    "workspace/didChangeWatchedFiles",
    "workspace/didChangeWorkspaceFolders",
    "workspace/symbol",
  ].toSorted(),
);
assert.ok(
  rustSummary.blockingWorkPolicy.includes("noFullWorkspaceProgramOnRequestPath"),
  "Rust LSP boundary must explicitly reject full workspace program work on request paths",
);
assert.ok(
  rustSummary.blockingWorkPolicy.includes("queuedRequestCancellationBeforeProviderWork"),
  "Rust LSP boundary must advertise queued request cancellation before provider work",
);
assert.ok(
  rustSummary.blockingWorkPolicy.includes("dispatchedRequestCancellationAtCompletionBoundary"),
  "Rust LSP boundary must disclose completion-boundary cancellation for dispatched requests",
);
assert.ok(
  rustSummary.blockingWorkPolicy.includes("noMidComputationCancellationClaim"),
  "Rust LSP boundary must not overclaim mid-computation cancellation",
);
assert.ok(
  rustSummary.blockingWorkPolicy.includes("workerQueriesUseSnapshotReadView"),
  "Rust LSP boundary must disclose the snapshot read-view worker boundary",
);
assert.ok(
  rustSummary.blockingWorkPolicy.includes("tsgoProviderCancellationTokenBoundary"),
  "Rust LSP boundary must keep the tsgo provider cancellation token boundary visible",
);
assert.ok(
  !rustSummary.nextDecouplingTargets.includes("tsgoJsonRpcProviderImplementation"),
  "implemented tsgo JSON-RPC provider should not remain listed as a next target",
);
assert.ok(
  !rustSummary.nextDecouplingTargets.includes("incrementalQueryReuse"),
  "implemented query reuse should not remain listed as a next target",
);
assert.equal(rustSummary.tsgoClientBoundary.product, "omena-tsgo-client.boundary");
assert.equal(rustSummary.tsgoClientBoundary.runtimeModel, "longLivedWorkspaceProcess");
assert.ok(
  rustSummary.tsgoClientBoundary.requestPathPolicy.includes("noSyncWorkspaceFallbackOnRequestPath"),
  "Rust LSP boundary must embed the phase-3 tsgo client request-path contract",
);
assert.equal(
  rustSummary.sourceProviderAdapter.product,
  "omena-lsp-server.source-provider-direct-rust-adapter",
);
assert.equal(rustSummary.sourceProviderAdapter.candidateOwner, "omena-query/sourceSyntaxIndex");
assert.equal(
  rustSummary.sourceProviderAdapter.styleDefinitionOwner,
  "omena-query/styleHoverCandidates",
);
assert.equal(rustSummary.sourceProviderAdapter.typeFactOwner, "omena-tsgo-client");
assert.ok(
  rustSummary.sourceProviderAdapter.requestPathPolicy.includes(
    "noNodeWorkspaceTypeResolverOnSourceProviderPath",
  ),
);
assert.ok(
  rustSummary.sourceProviderAdapter.requestPathPolicy.includes(
    "buildQuerySourceSyntaxIndexOnDocumentChange",
  ),
);
assert.ok(
  rustSummary.sourceProviderAdapter.requestPathPolicy.includes("dedupeTargetAwareSourceCandidates"),
);
assert.ok(
  rustSummary.sourceProviderAdapter.requestPathPolicy.includes("consumeQueryStyleHoverCandidates"),
);
assert.ok(
  rustSummary.sourceProviderAdapter.requestPathPolicy.includes("consumeQuerySassModuleSources"),
);
assert.ok(rustSummary.sourceProviderAdapter.providerSurfaces.includes("textDocument/definition"));
assert.ok(
  rustSummary.sourceProviderAdapter.providerSurfaces.includes("omena/rustCascadeAtPosition"),
);
assert.ok(
  rustSummary.sourceProviderAdapter.providerSurfaces.includes("omena/rustStyleContextIndex"),
);
assert.ok(rustSummary.sourceProviderAdapter.providerSurfaces.includes("omena/explainHoverTrace"));
assert.ok(rustSummary.sourceProviderAdapter.providerSurfaces.includes("omena/explain"));
assertDefaultHostPathHasNoNodeWorkspaceResolver(repoRoot);
assert.equal(
  rustSummary.workspaceRuntimeRegistry.product,
  "omena-lsp-server.workspace-runtime-registry",
);
assert.equal(
  rustSummary.workspaceRuntimeRegistry.owner,
  "omena-lsp-server/runtime/workspaceRuntimeRegistry",
);
assert.ok(
  rustSummary.workspaceRuntimeRegistry.ownershipPolicy.includes("longestWorkspaceRootOwnsDocument"),
);
assert.ok(
  rustSummary.workspaceRuntimeRegistry.ownershipPolicy.includes(
    "filePathComponentBoundariesBeforeUriPrefix",
  ),
);
assert.ok(
  rustSummary.workspaceRuntimeRegistry.indexedDocumentPolicy.includes(
    "openedDocumentsRemainAuthoritative",
  ),
);
assert.ok(
  rustSummary.workspaceRuntimeRegistry.indexedDocumentPolicy.includes(
    "indexSourceDocumentsPerWorkspaceRoot",
  ),
);
assert.ok(
  rustSummary.workspaceRuntimeRegistry.indexedDocumentPolicy.includes(
    "backgroundWorkspaceIndexAppliesOnLoopThread",
  ),
);
assert.ok(
  rustSummary.workspaceRuntimeRegistry.indexedDocumentPolicy.includes(
    "retargetIndexedDocumentsToRemainingOwnerOnWorkspaceRemoval",
  ),
);
assert.ok(
  rustSummary.workspaceRuntimeRegistry.requestPathPolicy.includes(
    "noNodeWorkspaceRuntimeManagerOnRustLspPath",
  ),
);
assert.ok(
  !rustSummary.nextDecouplingTargets.includes("rustWorkspaceRuntimeRegistry"),
  "implemented workspace runtime registry should not remain listed as a next target",
);
assert.equal(rustSummary.diagnosticsScheduler.product, "omena-lsp-server.diagnostics-scheduler");
assert.equal(rustSummary.diagnosticsScheduler.owner, "omena-lsp-server/diagnosticsScheduler");
assert.equal(rustSummary.diagnosticsScheduler.schedulingModel, "deterministicNotificationPlanner");
assert.ok(
  rustSummary.diagnosticsScheduler.eventPolicy.includes("refreshSourceDiagnosticsForStyleChanges"),
);
assert.ok(rustSummary.diagnosticsScheduler.eventPolicy.includes("dedupeWatchedStyleDiagnostics"));
assert.ok(
  rustSummary.diagnosticsScheduler.eventPolicy.includes(
    "coalesceStaleOptimizingDiagnosticsByDocument",
  ),
);
assert.ok(
  rustSummary.diagnosticsScheduler.eventPolicy.includes(
    "tierUpHotStyleDiagnosticsIntoAnalyzedGraphFeedback",
  ),
);
assert.ok(
  rustSummary.diagnosticsScheduler.eventPolicy.includes(
    "refreshSourceDiagnosticsForResolutionConfigChanges",
  ),
);
assert.ok(
  rustSummary.diagnosticsScheduler.eventPolicy.includes(
    "publishIndexedSourceDiagnosticsOnlyWhenOpen",
  ),
);
assert.ok(
  rustSummary.diagnosticsScheduler.requestPathPolicy.includes(
    "noNodeDiagnosticsSchedulerOnRustLspPath",
  ),
);
assert.ok(
  rustSummary.diagnosticsScheduler.requestPathPolicy.includes(
    "delayedOptimizingDiagnosticsUseLatestDocumentGeneration",
  ),
);
assert.ok(
  rustSummary.diagnosticsScheduler.requestPathPolicy.includes(
    "baselineDiagnosticsConsumeOptimizingTierFeedback",
  ),
);
assert.ok(
  rustSummary.diagnosticsScheduler.requestPathPolicy.includes(
    "hoverCompletionProvidersConsumeOptimizingTierFeedback",
  ),
);
assert.ok(
  !rustSummary.nextDecouplingTargets.includes("rustDiagnosticsScheduler"),
  "implemented diagnostics scheduler should not remain listed as a next target",
);
assert.equal(rustSummary.queryReuse.product, "omena-lsp-server.query-reuse");
assert.equal(rustSummary.queryReuse.owner, "omena-lsp-server/documentQueryReuse");
assert.equal(rustSummary.queryReuse.reuseModel, "documentRevisionOwnedReusableIndexes");
assert.deepEqual(rustSummary.queryReuse.cachedSurfaces, [
  "workspaceStyleResolutionInputs",
  "styleDocumentSummary",
  "styleHoverCandidates",
  "optimizingTierFeedback",
  "sourceSyntaxIndex",
  "sourceSelectorCandidates",
  "sourceTypeFactCache",
  "sourceDocumentIndexSidecar",
  "cascadeNarrowingSubstrate",
  "visibleSassSymbolCompletionSubstrate",
]);
assert.deepEqual(rustSummary.queryReuse.invalidationPolicy, [
  "refreshOnDocumentOpen",
  "refreshOnDocumentContentChange",
  "refreshOnWorkspaceFileReload",
  "refreshOnResolutionConfigChange",
  "refreshOnResolutionSettingsChange",
  "rebuildCascadeNarrowingSubstrateOnInputContentMismatch",
  "validateSourceTypeFactCacheAgainstCurrentContentEnvironmentBinaryAndWorkspaceInputs",
  "rebuildSourceDocumentIndexSidecarOnTextResolutionOrLanguageMismatch",
]);
assert.ok(
  rustSummary.queryReuse.requestPathPolicy.includes(
    "typeFactRefreshConsumesCacheBeforeTsgoTransport",
  ),
);
assert.ok(
  rustSummary.queryReuse.requestPathPolicy.includes("providerRequestsConsumeDocumentIndexes"),
);
assert.ok(
  rustSummary.queryReuse.requestPathPolicy.includes(
    "noPackageManifestOrConfigReadOnProviderRequest",
  ),
);
assert.equal(rustSummary.diskDiagnosticsCache.product, "omena-lsp-server.disk-diagnostics-cache");
assert.equal(rustSummary.diskDiagnosticsCache.owner, "omena-lsp-server/diskDiagnosticsCache");
assert.equal(rustSummary.diskDiagnosticsCache.cacheModel, "verifyingTraceStableAddressShardStore");
assert.deepEqual(rustSummary.diskDiagnosticsCache.storageLocation, [
  {
    rootKind: "lspWorkspaceCache",
    resolvedRung: "platform",
    rootShape: "<platformCacheHome>/omena/workspaces/<workspaceIdentityHash>/**",
    cacheDirectories: ["diagnostics-cache-v1"],
  },
]);
assert.deepEqual(environmentRustSummary.diskDiagnosticsCache.storageLocation, [
  {
    rootKind: "lspWorkspaceCache",
    resolvedRung: "environment",
    rootShape: "<environmentCacheDir>/omena/workspaces/<workspaceIdentityHash>/**",
    cacheDirectories: ["diagnostics-cache-v1"],
  },
]);
for (const requiredReusePolicy of [
  "stableAddressPerTargetOneShardEach",
  "recordedReadSetVerifiedPerDependencyContentHash",
  "environmentFingerprintPinsMembershipAndSettings",
  "manifestMustIncludeTargetItself",
  "schemaValidateShardsBeforeServe",
  "oversizedOrUnparsableShardsAreDeletedMisses",
  "readSetCompletenessOracleGatedNotAssumed",
]) {
  assert.ok(
    rustSummary.diskDiagnosticsCache.reusePolicy.includes(requiredReusePolicy),
    `disk diagnostics cache must declare reuse policy ${requiredReusePolicy}`,
  );
}
for (const requiredWritePolicy of [
  "writeBehindAfterComputeOnly",
  "atomicTempFileRenameWrites",
  "failSoftDisableWritesAfterRepeatedIoFailures",
  "boundedShardCountAndTotalBytesWithOldestMtimeEviction",
  "declaredOwnedCacheRootsOnlyNeverNetwork",
]) {
  assert.ok(
    rustSummary.diskDiagnosticsCache.writePolicy.includes(requiredWritePolicy),
    `disk diagnostics cache must declare write policy ${requiredWritePolicy}`,
  );
}
for (const requiredKillSwitch of [
  "envOmenaLspDiskCacheOff",
  "noWorkspaceFolderFilesystemPathDisables",
]) {
  assert.ok(
    rustSummary.diskDiagnosticsCache.killSwitches.includes(requiredKillSwitch),
    `disk diagnostics cache must declare kill switch ${requiredKillSwitch}`,
  );
}
assert.ok(
  !rustSummary.nextDecouplingTargets.includes("thinVsCodeClientHost"),
  "implemented thin VS Code client host should not remain listed as a next target",
);
assert.ok(
  !rustSummary.nextDecouplingTargets.includes("multiEditorDistribution"),
  "implemented multi-editor distribution should not remain listed as a next target",
);
assert.equal(rustSummary.thinClientEndpoint.product, "omena-lsp-server.thin-client-endpoint");
assert.equal(rustSummary.thinClientEndpoint.standalonePackage, "omena-lsp-server");
assert.equal(rustSummary.thinClientEndpoint.splitRepository, lspPackageMetadata.repository);
assert.equal(
  rustSummary.thinClientEndpoint.cargoInstallCommand,
  `cargo install ${lspPackageMetadata.name} --version ${lspPackageMetadata.version}`,
);
assert.equal(
  rustSummary.multiEditorDistribution.product,
  "omena-lsp-server.multi-editor-distribution",
);
assert.equal(rustSummary.multiEditorDistribution.owner, "omena-lsp-server/distribution");
assert.equal(
  rustSummary.multiEditorDistribution.distributionModel,
  "standaloneRustLspServerWithThinEditorHosts",
);
assert.deepEqual(rustSummary.multiEditorDistribution.supportedEditors.toSorted(), [
  "neovim",
  "vscode",
  "zed",
]);
assert.ok(
  rustSummary.multiEditorDistribution.installSurfaces.includes("cargoInstallOmenaLspServer"),
);
assert.ok(rustSummary.multiEditorDistribution.installSurfaces.includes("repoLocalDistBin"));
assert.ok(rustSummary.multiEditorDistribution.documentation.includes("docs/clients/neovim.md"));
assert.ok(rustSummary.multiEditorDistribution.documentation.includes("docs/clients/zed.md"));
assert.ok(
  rustSummary.multiEditorDistribution.endpointPolicy.includes(
    "standaloneRustServerIsPrimaryMultiEditorEndpoint",
  ),
);
assert.ok(
  rustSummary.multiEditorDistribution.endpointPolicy.includes("nodeLspServerIsNotPrimaryEndpoint"),
);
assert.deepEqual(
  rustSummary.migrationPhases.map((phase) => phase.phase),
  [
    "phase-0-boundary",
    "phase-1-shell",
    "phase-2-style-providers",
    "phase-3-source-providers",
    "phase-4-thin-client",
  ],
);
assert.equal(
  rustSummary.migrationPhases.find((phase) => phase.phase === "phase-3-source-providers")?.exitGate,
  "rust/omena-tsgo-client/boundary",
);

process.stdout.write(
  [
    "validated omena-lsp-server boundary:",
    `handlers=${rustSummary.handlerSurfaces.length}`,
    `phases=${rustSummary.migrationPhases.length}`,
    `completionTriggers=${rustSummary.capabilities.completionProvider.triggerCharacters.length}`,
    `migration=${rustSummary.migrationStatus}`,
  ].join(" "),
);
process.stdout.write("\n");

function readRustBoundarySummary(
  environment: Readonly<Record<string, string>> = {},
): RustOmenaLspServerBoundarySummary {
  const result = spawnSync(
    "cargo",
    [
      "run",
      "--manifest-path",
      "rust/Cargo.toml",
      "-p",
      "omena-lsp-server",
      "--bin",
      "omena-lsp-server-boundary",
      "--quiet",
    ],
    {
      cwd: process.cwd(),
      encoding: "utf8",
      env: { ...process.env, ...environment },
      stdio: ["ignore", "pipe", "pipe"],
    },
  );

  assert.equal(
    result.status,
    0,
    [
      "omena-lsp-server boundary binary failed",
      result.error ? `error=${result.error.message}` : null,
      result.stderr.trim() ? `stderr=${result.stderr.trim()}` : null,
    ]
      .filter(Boolean)
      .join("\n"),
  );

  return JSON.parse(result.stdout) as RustOmenaLspServerBoundarySummary;
}

function assertDefaultHostPathHasNoNodeWorkspaceResolver(root: string): void {
  const coreTypeResolverSource = readRepoFile(
    root,
    "server/engine-core-ts/src/core/ts/type-resolver.ts",
  );
  assert.doesNotMatch(
    coreTypeResolverSource,
    /\bclass\s+WorkspaceTypeResolver\b/u,
    "engine-core-ts must keep TypeResolver as a contract only, without the legacy sync workspace resolver implementation",
  );
  assert.doesNotMatch(
    coreTypeResolverSource,
    /\bcreateProgram\b/u,
    "engine-core-ts TypeResolver contract must not expose synchronous ts.Program construction",
  );

  const typeBackendSource = readRepoFile(root, "server/engine-host-node/src/type-backend.ts");
  assert.doesNotMatch(
    typeBackendSource,
    /\bWorkspaceTypeResolver\b/u,
    "type-backend.ts must not import or construct WorkspaceTypeResolver on the default host path",
  );
  assert.doesNotMatch(
    typeBackendSource,
    /\bcreateDefaultProgram\b/u,
    "type-backend.ts must not create a synchronous TypeScript program on the default host path",
  );

  const extensionSource = readRepoFile(root, "client/src/extension.ts");
  assert.doesNotMatch(
    extensionSource,
    /\btypeFactMaxSyncProgramFiles\b|OMENA_TYPE_FACT_MAX_SYNC_PROGRAM_FILES/u,
    "VS Code thin client must not expose sync TypeScript program budget settings",
  );
  assert.match(
    extensionSource,
    /EXPLAIN_HOVER_TRACE_REQUEST\s*=\s*"omena\/explainHoverTrace"/u,
    "VS Code thin client must keep the hover trace request method explicit",
  );
  assert.match(
    extensionSource,
    /sendRequest<ExplainHoverTraceResponse>\(\s*EXPLAIN_HOVER_TRACE_REQUEST/u,
    "VS Code thin client must consume the Rust explain-hover trace request",
  );
  assert.match(
    extensionSource,
    /EXPLAIN_REQUEST\s*=\s*"omena\/explain"/u,
    "VS Code thin client must keep one shared explain request method",
  );
  assert.match(
    extensionSource,
    /sendRequest<Record<string, unknown>>\(EXPLAIN_REQUEST/u,
    "VS Code explain commands must consume the shared Rust explain request",
  );

  const typeFactConfigSource = readRepoFile(root, "client/src/type-fact-backend-config.ts");
  assert.doesNotMatch(
    typeFactConfigSource,
    /typescript-current|OMENA_TYPE_FACT_MAX_SYNC_PROGRAM_FILES|readTypeFactMaxSyncProgramFilesSetting/u,
    "client type-fact config must expose only native in-process tsrs and workspace TS7 opt-in modes",
  );

  const packageJson = JSON.parse(readRepoFile(root, "package.json")) as {
    activationEvents?: readonly string[];
    contributes?: {
      commands?: readonly { command?: string }[];
      configuration?: { properties?: Record<string, unknown> };
    };
  };
  const explainCommands = [
    ["omena.explainHoverTrace", "EXPLAIN_HOVER_TRACE_COMMAND"],
    ["omena.explainDiagnostic", "EXPLAIN_DIAGNOSTIC_COMMAND"],
    ["omena.explainTransform", "EXPLAIN_TRANSFORM_COMMAND"],
    ["omena.whyNotTreeShaken", "EXPLAIN_TREE_SHAKE_COMMAND"],
    ["omena.showStyleGraph", "SHOW_STYLE_GRAPH_COMMAND"],
    ["omena.showPrecisionLedger", "SHOW_PRECISION_LEDGER_COMMAND"],
  ] as const;
  for (const [commandId, constantName] of explainCommands) {
    assert.ok(
      packageJson.activationEvents?.includes(`onCommand:${commandId}`),
      `package activation events must include ${commandId}`,
    );
    assert.ok(
      packageJson.contributes?.commands?.some((command) => command.command === commandId),
      `package command contributions must expose ${commandId}`,
    );
    assert.match(
      extensionSource,
      new RegExp(`registerCommand\\(${constantName}`, "u"),
      `VS Code thin client must register ${commandId}`,
    );
  }
  const properties = packageJson.contributes?.configuration?.properties ?? {};
  assert.ok(
    !Object.hasOwn(properties, "omena.typeFactMaxSyncProgramFiles"),
    "package settings must not expose sync TypeScript resolver budget",
  );
  const typeFactBackend = properties["omena.typeFactBackend"] as
    | { enum?: readonly string[] }
    | undefined;
  assert.deepEqual(
    typeFactBackend?.enum,
    ["tsrs", "tsc-workspace", "tsgo-workspace"],
    "package settings must expose in-process tsrs default plus explicit workspace TS7 modes",
  );
}

function assertLspServerHasNoNetworkSurface(root: string): void {
  const manifest = readRepoFile(root, "rust/crates/omena-lsp-server/Cargo.toml");
  const forbiddenDependencies = [
    "reqwest",
    "ureq",
    "hyper",
    "isahc",
    "curl",
    "surf",
    "native-tls",
    "rustls",
    "webpki-roots",
    "sigstore",
    "sigstore-verify",
    "cosign",
  ];
  for (const dependency of forbiddenDependencies) {
    assert.doesNotMatch(
      manifest,
      new RegExp(`^\\s*${escapeRegExp(dependency)}\\s*=`, "mu"),
      `omena-lsp-server must not depend directly on network/provenance crate ${dependency}`,
    );
  }

  const sourceRoot = path.join(root, "rust/crates/omena-lsp-server/src");
  const forbiddenSourcePatterns: readonly [RegExp, string][] = [
    [/\bstd::net::/u, "std::net"],
    [/\buse\s+std::net\b/u, "std::net import"],
    [/\bTcpStream\b/u, "TcpStream"],
    [/\bTcpListener\b/u, "TcpListener"],
    [/\bUdpSocket\b/u, "UdpSocket"],
    [/\bToSocketAddrs\b/u, "ToSocketAddrs"],
    [/\breqwest::/u, "reqwest"],
    [/\bureq::/u, "ureq"],
    [/\bhyper::/u, "hyper"],
    [/\bcurl::/u, "curl"],
    [/\bisahc::/u, "isahc"],
    [/\bsurf::/u, "surf"],
    [/\bsigstore_verify::/u, "sigstore-verify"],
    [/\bsigstore::/u, "sigstore"],
  ];
  for (const sourcePath of collectFiles(sourceRoot, ".rs")) {
    const source = readFileSync(sourcePath, "utf8");
    for (const [pattern, label] of forbiddenSourcePatterns) {
      assert.doesNotMatch(
        source,
        pattern,
        `omena-lsp-server source must not use ${label} on the LSP request/runtime path: ${path.relative(
          root,
          sourcePath,
        )}`,
      );
    }
  }
}

function collectFiles(root: string, extension: string): string[] {
  const entries = evidenceScanSurface.readdirSync(root);
  const files: string[] = [];
  for (const entry of entries) {
    const absolutePath = path.join(root, entry);
    const stat = statSync(absolutePath);
    if (stat.isDirectory()) {
      files.push(...collectFiles(absolutePath, extension));
    } else if (entry.endsWith(extension)) {
      files.push(absolutePath);
    }
  }
  return files;
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/gu, "\\$&");
}

function readRepoFile(root: string, relativePath: string): string {
  return readFileSync(path.join(root, relativePath), "utf8");
}
