import type {
  OmenaBundlerHostSourceRequestsV0,
  OmenaBundlerHostSourceRequestInputV0,
  OmenaBundleEvidenceManifestV0,
  OmenaBundlerHostNamedExportV0,
  OmenaBundlerHostModuleProjectionV0,
  OmenaBundlerHostResolveModuleResponseV0,
  OmenaClosedWorldDecisionParityV0,
  OmenaClosedWorldOutcomeV0,
  OmenaModuleInstanceKeyV0,
} from "./bundler-host-contract.generated";

export type * from "./bundler-host-contract.generated";

export interface OmenaStyleSourceInput {
  readonly stylePath: string;
  readonly styleSource: string;
}

export interface OmenaPackageManifestInput {
  readonly packageJsonPath: string;
  readonly packageJsonSource: string;
}

export interface OmenaTargetTransformOptionsV0 {
  readonly allowLogicalToPhysical?: boolean;
  readonly allowScopeFlatten?: boolean;
  readonly allowLayerFlatten?: boolean;
  readonly enableSupportsStaticEval?: boolean;
  readonly enableMediaStaticEval?: boolean;
  readonly enableContainerStaticEval?: boolean;
  readonly dropDarkModeMediaQueries?: boolean;
}

export interface OmenaTransformExecutionContextV0 {
  readonly closedStyleWorld?: boolean;
  readonly [field: string]: unknown;
}

export interface OmenaBuildAdapterOptions {
  readonly include?: RegExp | string | readonly (RegExp | string)[] | ((id: string) => boolean);
  readonly passes?: readonly string[];
  readonly minify?: boolean;
  readonly treeShake?: boolean;
  readonly bundle?: boolean;
  /** @deprecated Legacy import-inline emission is scheduled for removal before 1.0. */
  readonly legacyEmission?: boolean;
  readonly closedStyleWorld?: boolean;
  readonly sourceMap?: boolean;
  readonly sources?: readonly string[];
  readonly packageManifests?: readonly string[];
  readonly targetQuery?: string;
  readonly targetOptions?: OmenaTargetTransformOptionsV0;
  readonly context?: OmenaTransformExecutionContextV0;
  readonly cwd?: string;
  readonly configFile?: false | string;
  readonly wasmFallback?: boolean;
  readonly moduleInterface?: boolean;
  readonly devRuntime?: boolean;
  readonly engine?: unknown;
}

export interface OmenaBuildAdapterBundleOptions extends OmenaBuildAdapterOptions {
  readonly bundle: true;
  readonly targetQuery?: undefined;
}

export interface OmenaBuildState {
  root: string;
  command: string;
  cache: Map<string, unknown>;
  generations: Map<string, number>;
  configPromise: Promise<Partial<OmenaBuildAdapterOptions>> | null;
  enginePromise: Promise<unknown> | null;
}

interface OmenaBuildSourceProvenanceIdentityV0 {
  readonly schemaVersion: "0";
  readonly product: "omena-vite.virtual-source-provenance";
  readonly classification: "virtual-with-map" | "virtual-only";
  readonly diskDigest: string | null;
  readonly upstreamMapPresent: boolean;
  readonly upstreamMap: OmenaBuildUpstreamSourceMapV0 | null;
}

interface OmenaBuildUpstreamSourceMapV0 {
  readonly version: 3;
  readonly file?: string;
  readonly sources: readonly string[];
  readonly sourcesContent?: readonly (string | null)[];
  readonly names: readonly string[];
  readonly mappings: string;
}

interface OmenaBuildIdentityContext {
  readonly sourceProvenance?: OmenaBuildSourceProvenanceIdentityV0;
}

export interface OmenaSourceMapV3V0 {
  readonly version: 3;
  readonly file?: string;
  readonly sources: readonly string[];
  readonly sourcesContent?: readonly string[];
  readonly names: readonly string[];
  readonly mappings: string;
  readonly x_omenaMappedSegments?: number;
  readonly x_omenaUnmappedSegments?: number;
  readonly x_omenaComposedSegments?: number;
  readonly x_omenaSchemaVersion?: string;
  readonly x_omenaProduct?: string;
  readonly x_omenaSegmentCount?: number;
  readonly x_omenaPassIds?: readonly string[];
}

export interface OmenaTransformPassExecutionOutcomeV0 {
  readonly passId: string;
  readonly status: "applied" | "noChange" | "plannedOnly";
  readonly inputByteLen: number;
  readonly outputByteLen: number;
  readonly mutationCount: number;
  readonly provenancePreserved: boolean;
  readonly detail: string;
}

export interface OmenaTransformExecutionSummaryV0 {
  readonly schemaVersion: "0";
  readonly product: string;
  readonly requestedPassIds: readonly string[];
  readonly orderedPassIds: readonly string[];
  readonly executedPassIds: readonly string[];
  readonly plannedOnlyPassIds: readonly string[];
  readonly outputCss: string;
  readonly outcomes: readonly OmenaTransformPassExecutionOutcomeV0[];
}

export interface OmenaTransformBundleSourceSummaryV0 {
  readonly schemaVersion: "0";
  readonly product: "omena-transform-bundle.source";
  readonly sourcePath: string;
  readonly dialect: string;
  readonly requiredPassIds: readonly string[];
  readonly plannedPassIds: readonly string[];
  readonly importInlineRequired: boolean;
  readonly moduleEvaluationRequired: boolean;
  readonly cssModulesResolutionRequired: boolean;
  readonly classHashingRequired: boolean;
  readonly valueResolutionRequired: boolean;
  readonly codeSplittingRequired: boolean;
}

export interface OmenaBundleCodeSplitWorkspacePlanOutputV0 {
  readonly sourcePath: string;
  readonly isEntry: boolean;
  readonly splitBoundary: string;
  readonly reachableFromEntries: readonly string[];
}

export interface OmenaBundleExecutionFieldScopeV0 {
  readonly fieldName: string;
  readonly scope: "entry" | "bundle";
  readonly derivation: string;
}

export interface OmenaBundleModuleExecutionByteFactsV0 {
  readonly moduleInstance: OmenaModuleInstanceKeyV0;
  readonly inputByteLen: number;
  readonly outputByteLen: number;
  readonly generatedStart: number;
  readonly generatedEnd: number;
}

export interface OmenaBundleCompositeExecutionByteFactsV0 {
  readonly moduleCount: number;
  readonly summedModuleInputByteLen: number;
  readonly summedModuleOutputByteLen: number;
  readonly interModuleSeparatorByteLen: number;
  readonly materializedOutputByteLen: number;
}

export interface OmenaBundleModuleExecutionV0 {
  readonly moduleInstance: OmenaModuleInstanceKeyV0;
  readonly execution: OmenaTransformExecutionSummaryV0;
}

export interface OmenaLinkedEmissionModuleRegionV0 {
  readonly moduleInstance: OmenaModuleInstanceKeyV0;
  readonly firstGlobalOrderIndex: number | null;
  readonly generatedStart: number;
  readonly generatedEnd: number;
}

export interface OmenaLinkedEmissionOrderEntryRegionV0 {
  readonly globalOrderIndex: number;
  readonly moduleInstance: OmenaModuleInstanceKeyV0;
  readonly generatedStart: number;
  readonly generatedEnd: number;
}

export interface OmenaBundleEmissionExecutionV0 {
  readonly moduleRegions: readonly OmenaLinkedEmissionModuleRegionV0[];
  readonly orderEntryRegions: readonly OmenaLinkedEmissionOrderEntryRegionV0[];
  readonly emittedModuleCount: number;
  readonly globalOrderEntryCount: number;
}

export interface OmenaBundleExecutionSummaryV0 {
  readonly schemaVersion: "0";
  readonly product: "omena-query.bundle-execution";
  readonly entryModuleInstance: OmenaModuleInstanceKeyV0;
  readonly moduleExecutions: readonly OmenaBundleModuleExecutionV0[];
  readonly emissionExecution: OmenaBundleEmissionExecutionV0;
  readonly aggregateMutationCount: number;
  readonly aggregateExecutedPassIds: readonly string[];
  readonly aggregateSemanticRemovalCount: number;
  readonly aggregateClosedWorldRefusalCount: number;
}

export interface OmenaLinkedSourceMapDispositionV0 {
  readonly moduleInstance: OmenaModuleInstanceKeyV0;
  readonly granularity: "cstAnchors" | "wholeModuleFallback";
  readonly fallbackReason?: string;
  readonly segmentCount: number;
}

export interface OmenaBundleExecutionScopeEvidenceV0 {
  readonly schemaVersion: "0";
  readonly product: "omena-query.bundle-execution-scope";
  readonly entryModuleInstance: OmenaModuleInstanceKeyV0;
  readonly fieldScopes: readonly OmenaBundleExecutionFieldScopeV0[];
  readonly moduleExecutions: readonly OmenaBundleModuleExecutionByteFactsV0[];
  readonly bundleComposite: OmenaBundleCompositeExecutionByteFactsV0;
  readonly bundleExecution: OmenaBundleExecutionSummaryV0;
  readonly sourceMapDispositions: readonly OmenaLinkedSourceMapDispositionV0[];
}

export interface OmenaBundleArtifactV0 {
  readonly schemaVersion: "0";
  readonly product: "omena-query.bundle-artifact";
  readonly stylePath: string;
  readonly outputCss: string;
  readonly bundle: OmenaTransformBundleSourceSummaryV0;
  readonly sourceMapV3: OmenaSourceMapV3V0;
  readonly codeSplitOutputs: readonly OmenaBundleCodeSplitWorkspacePlanOutputV0[];
  readonly assetRewrites: readonly unknown[];
  readonly perPassProvenance: readonly OmenaTransformPassExecutionOutcomeV0[];
  readonly execution: OmenaTransformExecutionSummaryV0;
  readonly readySurfaces: readonly string[];
}

export interface OmenaBundleWithEvidenceV0 extends OmenaBundleArtifactV0 {
  readonly closedWorldOutcome: OmenaClosedWorldOutcomeV0;
  readonly closedWorldDecisionParity: OmenaClosedWorldDecisionParityV0;
  readonly evidence: OmenaBundleEvidenceManifestV0;
  readonly executionScope: OmenaBundleExecutionScopeEvidenceV0 | null;
}

export interface OmenaConsumerBuildSummaryV0 {
  readonly schemaVersion?: "0";
  readonly product?: string;
  readonly execution: OmenaTransformExecutionSummaryV0;
  readonly sourceMapV3?: OmenaSourceMapV3V0;
  readonly readySurfaces?: readonly string[];
}

export interface OmenaBuildOutput {
  readonly usage?: {
    readonly reason: string;
    readonly sourceCount: number;
    readonly retainedClasses: readonly string[];
    readonly removedClasses: readonly string[];
    readonly preservedPassIds?: readonly string[];
    /** When present, coverage is limited to this single client entry. */
    readonly entryPath?: string;
    readonly binding?: {
      readonly workspaceRoot: string;
      readonly snapshotId: import("./bundler-host-contract.generated").OmenaWorkspaceSnapshotIdV0;
      readonly inputCommitment: string;
    };
  };
  readonly code: string;
  readonly map: OmenaSourceMapV3V0 | null;
  readonly summary: OmenaConsumerBuildSummaryV0;
  readonly classExports?: Readonly<Record<string, string>>;
  readonly valueExports?: Readonly<Record<string, string>>;
  /** @deprecated V0 candidates by family. Use runtimeNamedExports for JS bindings. */
  readonly namedExports?: readonly OmenaBundlerHostNamedExportV0[];
  /** Named JS exports admitted by the module interface, excluding the namespace objects. */
  readonly runtimeNamedExports?: readonly OmenaBundlerHostNamedExportV0[];
  readonly typescriptDeclaration?: string;
  readonly moduleInterface?: OmenaBundlerHostResolveModuleResponseV0;
}

export interface OmenaBundleBuildOutput extends OmenaBuildOutput {
  readonly map: OmenaSourceMapV3V0 | null;
  readonly summary: OmenaBundleWithEvidenceV0;
}

export declare const DEFAULT_INCLUDE: RegExp;
export declare const MINIFY_PASS_IDS: readonly string[];
export declare const TREE_SHAKE_PASS_IDS: readonly string[];
export declare function composeOmenaSourceMaps(
  map: OmenaSourceMapV3V0 | null,
  inputs: readonly {
    readonly id: string;
    readonly code: string;
    readonly map: OmenaSourceMapV3V0 | string | null;
  }[],
): OmenaSourceMapV3V0 | null;
export declare function createOmenaBuildState(
  options?: OmenaBuildAdapterOptions,
  overrides?: { readonly command?: string },
): OmenaBuildState;
export declare function resolveEffectiveOptions(
  options: OmenaBuildAdapterOptions,
  state: OmenaBuildState,
): Promise<OmenaBuildAdapterOptions>;
export declare function rebuildAndCache(
  filePath: string,
  source: string,
  options: OmenaBuildAdapterBundleOptions,
  state: OmenaBuildState,
  identityContext?: OmenaBuildIdentityContext,
): Promise<OmenaBundleBuildOutput>;
export declare function rebuildAndCache(
  filePath: string,
  source: string,
  options: OmenaBuildAdapterOptions,
  state: OmenaBuildState,
  identityContext?: OmenaBuildIdentityContext,
): Promise<OmenaBuildOutput>;
export declare function resolveOmenaSourceContentDigest(
  filePath: string,
  source: string,
  options: OmenaBuildAdapterOptions,
  state: OmenaBuildState,
): Promise<string | null>;
export declare function runOmenaBuild(
  filePath: string,
  source: string,
  options: OmenaBuildAdapterBundleOptions,
  state: OmenaBuildState,
): Promise<OmenaBundleBuildOutput>;
export declare function runOmenaBuild(
  filePath: string,
  source: string,
  options: OmenaBuildAdapterOptions,
  state: OmenaBuildState,
): Promise<OmenaBuildOutput>;
export declare function normalizeFilePath(filePath: string): string;
export declare function matchesInclude(
  id: string,
  include: OmenaBuildAdapterOptions["include"],
): boolean;
export declare function summarizeCache(cache: Map<string, unknown>): readonly {
  readonly filePath: string;
  readonly updatedAt: number;
  readonly outputBytes: number;
  readonly sourceMapSources: readonly string[];
  readonly readySurfaces: readonly string[];
}[];

export declare function resolveOmenaModuleDeclaration(
  state: OmenaBuildState,
  input: OmenaStyleSourceInput,
  options?: Pick<OmenaBuildAdapterOptions, "engine" | "wasmFallback">,
): Promise<{
  readonly text: string;
  readonly bindings: OmenaBundlerHostModuleProjectionV0["bindings"];
  readonly spans: OmenaBundlerHostModuleProjectionV0["declarationSpans"];
}>;

export declare function readOmenaSourceRequests(
  state: OmenaBuildState,
  input: OmenaBundlerHostSourceRequestInputV0,
  options?: Pick<OmenaBuildAdapterOptions, "engine" | "wasmFallback">,
): Promise<OmenaBundlerHostSourceRequestsV0>;
