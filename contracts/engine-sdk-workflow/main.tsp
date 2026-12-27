import "@typespec/json-schema";
import "../engine-napi/main.tsp";

using TypeSpec.JsonSchema;

@jsonSchema
namespace Omena.EngineSdkWorkflow;

model OmenaWorkspaceSnapshotIdV0 {
  value: safeint;
}

model OmenaWorkspaceSnapshotBindingV0 {
  workspaceRoot: string;
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  inputCommitment: string;
}

model OmenaWorkspaceSnapshotSourceV0 {
  sourcePath: string;
  sourceSource: string;
  languageId: string;
  providerInputs?: OmenaWorkspaceSourceProviderInputsV0;
}

model OmenaWorkspaceProviderSpanV0 {
  start: safeint;
  end: safeint;
}
model OmenaWorkspaceProviderResolvedTypeV0 {
  kind: string;
  values: string[];
}
model OmenaWorkspaceProviderResultV0 {
  filePath: string;
  expressionId: string;
  byteSpan: OmenaWorkspaceProviderSpanV0;
  resolvedType: OmenaWorkspaceProviderResolvedTypeV0;
}
model OmenaWorkspaceProviderSpanResultV0 {
  filePath: string;
  expressionId: string;
  byteSpan: OmenaWorkspaceProviderSpanV0;
  outcome: string;
  reason: string;
  spanExact: boolean;
  nonNullishMemberCount: safeint;
  resolvedMemberCount: safeint;
  resolvedType: OmenaWorkspaceProviderResolvedTypeV0;
}
model OmenaWorkspaceProviderUnavailableV0 {
  expressionId: string;
  byteSpan: OmenaWorkspaceProviderSpanV0;
  reason: string;
}
model OmenaWorkspaceSourceProviderInputsV0 {
  providerId: "tsgo";
  sourceDigest: string;
  entries: OmenaWorkspaceProviderResultV0[];
  spanEntries: OmenaWorkspaceProviderSpanResultV0[];
  unavailable: OmenaWorkspaceProviderUnavailableV0[];
}

model OmenaWorkspaceSnapshotSettingsV0 {
  diagnosticSeverity: uint8;
  deepAnalysis: boolean;
  definition: boolean;
  hover: boolean;
  completion: boolean;
  references: boolean;
  rename: boolean;
  configContentDigest?: string;
}

model OmenaWorkspaceTsconfigPathMappingV0 {
  basePath: string;
  pattern: string;
  targetPatterns: string[];
}

model OmenaWorkspaceBundlerPathMappingV0 {
  pattern: string;
  targetPath: string;
}

model OmenaWorkspaceDiskStyleIdentityV0 {
  stylePath: string;
  metadataIdentity: string;
  /** Disk winner when the lexical candidate is a link. Open overlays keep their own identity. */
  canonicalStylePath?: string;
}

model OmenaWorkspaceResolutionInputsV0 {
  packageManifests: Omena.EngineNapi.EngineNapiStylePackageManifestV0[];
  /** Ordered absolute Sass load paths. Omission allows a unique legacy path match. */
  sassLoadPaths?: string[];
  tsconfigPathMappings: OmenaWorkspaceTsconfigPathMappingV0[];
  bundlerPathMappings: OmenaWorkspaceBundlerPathMappingV0[];
  diskStylePathIdentities?: OmenaWorkspaceDiskStyleIdentityV0[];
  externalSifCacheFingerprint?: string;
}

model OmenaWorkspaceSnapshotTransferV0 {
  sources: OmenaWorkspaceSnapshotSourceV0[];
  packageManifests: Omena.EngineNapi.EngineNapiStylePackageManifestV0[];
  resolutionInputs: OmenaWorkspaceResolutionInputsV0;
  settings: OmenaWorkspaceSnapshotSettingsV0;
  sourceCorpusComplete: boolean;
}

model OmenaWorkspaceBoundRequestV1 {
  contractVersion: "1";
  snapshotBinding: OmenaWorkspaceSnapshotBindingV0;
  request: unknown;
}

model OmenaWorkspaceBoundResponseV1 {
  contractVersion: "1";
  snapshotBinding: OmenaWorkspaceSnapshotBindingV0;
  response: unknown;
}

model OmenaWorkspaceBoundHandshakeV1 {
  contractVersion: "1";
  snapshotBinding: OmenaWorkspaceSnapshotBindingV0;
  snapshotInputs: OmenaWorkspaceSnapshotTransferV0;
  request: OmenaWorkspaceSessionHandshakeRequestV0;
}

enum OmenaSdkResponsePartitionV0 {
  public: "public",
  debug: "debug",
}

enum OmenaErrorClassV0 {
  input: "input",
  workspace: "workspace",
  resolution: "resolution",
  analysis: "analysis",
  transform: "transform",
  unsupported: "unsupported",
  internal: "internal",
  unknownError: "unknown",
}

enum OmenaErrorSeverityV0 {
  error: "error",
  warning: "warning",
  information: "information",
}

enum OmenaErrorRecoverabilityV0 {
  retry: "retry",
  userAction: "user-action",
  notRecoverable: "not-recoverable",
}

model OmenaErrorEvidenceReferenceV0 {
  queryIdentity: string;
  inputIdentity: string;
}

model OmenaErrorContextV0 {
  code: string;
  severity: OmenaErrorSeverityV0;
  recoverability: OmenaErrorRecoverabilityV0;
  evidence?: OmenaErrorEvidenceReferenceV0[];
}

model OmenaErrorV0 {
  class: OmenaErrorClassV0;
  message: string;
  context: OmenaErrorContextV0;
}

model OmenaSdkErrorEnvelopeV0 {
  error: OmenaErrorV0;
}

model OmenaCliResponseEnvelopeV0 {
  schemaVersion: "0";
  product: string;
  configContentDigest?: string;
  payload: unknown;
}

model OmenaSdkSnapshotRequestV0 {
  workspaceRoot: string;
}

model OmenaSdkSnapshotResponseV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  partition: OmenaSdkResponsePartitionV0;
  workspaceRoot: string;
}

/** Selected by queryKind cssModuleBuild and capability moduleBuild.
 * Stage, module identity and output kind have one owner. */
model OmenaSdkModuleBuildInputV0 {
  /** Select the live owner's source corpus. A serialized claim cannot authorize deletion. */
  usageBinding?: OmenaWorkspaceSnapshotBindingV0;
  /** Select the V0 wire shape of a linked result. Never changes token authority. */
  legacyEmission?: boolean;
  linked: boolean;
  passIds: string[];
  context?: Omena.EngineNapi.EngineNapiTransformExecutionContextV0;
  targetQuery?: string;
  targetOptions?: Omena.EngineNapi.EngineNapiTargetTransformOptionsV0;
}

/** Native-only, per-build comparison to the selected disk entry. The text
 * supplied here can veto the read, never assert coverage or issue a binding. */
model OmenaBundlerHostEntryQueryV0 {
  entry: OmenaBundlerHostSourceRequestInputV0;
  request: OmenaSdkQueryRequestV0;
}

model OmenaSdkModuleUsageDecisionV0 {
  /** Requested tree shaking passes for which this scope supplies no evidence. */
  preservedPassIds?: string[];
  /** Native entry proof covers only this independently built program. */
  entryPath?: string;
  reason: string;
  sourceCount: safeint;
  retainedClasses: string[];
  removedClasses: string[];
  binding?: OmenaWorkspaceSnapshotBindingV0;
}

model OmenaSdkModuleBuildResultV0 {
  usage?: OmenaSdkModuleUsageDecisionV0;
  moduleInterface: OmenaBundlerHostResolveModuleResponseV0;
  /** Absent when module diagnostics prevent a runtime build. */
  summary?: Record<unknown>;
}

model OmenaSdkStyleQueryInputV0 {
  build?: OmenaSdkModuleBuildInputV0;
  stylePath: string;
  className?: string;
  newName?: string;
  view?: OmenaBundlerHostViewV0;
  preprocessedCssPaths?: string[];
}

model OmenaSdkQueryRequestV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  queryKind: string;
  input?: OmenaSdkStyleQueryInputV0;
}

model OmenaSdkQueryResponseV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  partition: OmenaSdkResponsePartitionV0;
  payload: unknown;
}

model OmenaSdkDiagnosticsRequestV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  stylePath: string;
  styleSource: string;
}

model OmenaSdkSourceDiagnosticsRequestV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  sourcePath: string;
}

model OmenaSdkDiagnosticsSummaryV0 {
  schemaVersion: string;
  product: string;
  stylePath: string;
  dialect: string;
  tokenCount: safeint;
  parserErrorCount: safeint;
  classSelectorCount: safeint;
  customPropertyCount: safeint;
  keyframeCount: safeint;
  readySurfaces: string[];
}

model OmenaSdkDiagnosticsResponseV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  partition: OmenaSdkResponsePartitionV0;
  summary: OmenaSdkDiagnosticsSummaryV0;
}

model OmenaSdkDiagnosticsDebugReportV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  partition: OmenaSdkResponsePartitionV0;
  publicResponse: OmenaSdkDiagnosticsResponseV0;
  analysis: unknown;
}

enum OmenaSdkBuildVerificationProfileV0 {
  descriptive: "descriptive",
  strict: "strict",
}

enum OmenaSdkBuildVerificationReasonV0 {
  requiredAxisUnavailable: "requiredAxisUnavailable",
  cascadeEnvironmentUnavailable: "cascadeEnvironmentUnavailable",
  winnerChanged: "winnerChanged",
  observationUnavailable: "observationUnavailable",
  unknownPass: "unknownPass",
  closedWorldEvidenceUnavailable: "closedWorldEvidenceUnavailable",
  decisionCoverageIncomplete: "decisionCoverageIncomplete",
}

model OmenaSdkBuildVerificationEventV0 {
  passId: string;
  reasons: OmenaSdkBuildVerificationReasonV0[];
}

model OmenaSdkBuildVerificationSummaryV0 {
  profileId?: string;
  refusedCount: safeint;
  rolledBackCount: safeint;
  refusalReasons: OmenaSdkBuildVerificationEventV0[];
  rollbackReasons: OmenaSdkBuildVerificationEventV0[];
}

model OmenaSdkBuildRequestV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  stylePath: string;
  styleSource: string;
  passIds: string[];
  verificationProfile?: OmenaSdkBuildVerificationProfileV0;
  context?: Omena.EngineNapi.EngineNapiTransformExecutionContextV0;
}

model OmenaSdkBuildResponseV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  partition: OmenaSdkResponsePartitionV0;
  verification: OmenaSdkBuildVerificationSummaryV0;
  summary: unknown;
}

model OmenaSdkExplainPositionV0 {
  line: int32;
  character: int32;
}

model OmenaSdkExplainRequestV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  stylePath: string;
  position: OmenaSdkExplainPositionV0;
}

model OmenaSdkExplainResponseV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  partition: OmenaSdkResponsePartitionV0;
  report: unknown;
}

enum OmenaWorkspaceSessionOperationV0 {
  diagnostics: "diagnostics",
  format: "format",
  lint: "lint",
  check: "check",
  explain: "explain",
  replaceStyleSources: "replaceStyleSources",
  cancel: "cancel",
  shutdown: "shutdown",
}

model OmenaWorkspaceSessionLimitsV0 {
  deadlineMs: safeint;
  maxResponseBytes: safeint;
}

model OmenaWorkspaceSessionHandshakeRequestV0 {
  protocolVersion: "0";
  workspaceRoot: string;
  configContentDigest?: string;
  styleSources: Omena.EngineNapi.EngineNapiStyleSourceInputV0[];
  limits: OmenaWorkspaceSessionLimitsV0;
}

model OmenaWorkspaceSessionHandshakeResponseV0 {
  protocolVersion: "0";
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  partition: OmenaSdkResponsePartitionV0;
  workspaceRoot: string;
  configContentDigest?: string;
  capabilities: string[];
}

model OmenaWorkspaceSessionRequestV0 {
  requestId: string;
  protocolVersion: "0";
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  operation: OmenaWorkspaceSessionOperationV0;
  limits: OmenaWorkspaceSessionLimitsV0;
  payload?: unknown;
}

model OmenaWorkspaceSessionResponseV0 {
  requestId: string;
  protocolVersion: "0";
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  partition: OmenaSdkResponsePartitionV0;
  ok: boolean;
  payload?: unknown;
  error?: OmenaErrorV0;
}

/** OXC observation over the supplied importer bytes. A host must check
 * the actual resolver and runtime separately before lowering a request. */
model OmenaBundlerHostSourceRequestInputV0 {
  sourcePath: string;
  source: string;
}
enum OmenaBundlerHostResourceKindV0 {
  stylesheet: "stylesheet",
  text: "text",
  bytes: "bytes",
  unsupportedPhase: "unsupportedPhase",
  unknownAttributes: "unknownAttributes",
  unknownQualifier: "unknownQualifier",
  dynamicOptions: "dynamicOptions",
  nonLiteral: "nonLiteral",
}
model OmenaBundlerHostSourceOccurrenceV0 {
  kind: OmenaBundlerHostResourceKindV0;
  specifier: string;
  dynamic: boolean;
  /** Half-open UTF-8 byte range of the contents of the authored literal. */
  startByte: safeint;
  endByte: safeint;
  /** End of the complete source expression, before the options separator. */
  sourceEndByte: safeint;
  attributesEndByte: safeint;
}
model OmenaBundlerHostSourceRequestsV0 {
  protocolVersion: "0";
  complete: boolean;
  occurrences: OmenaBundlerHostSourceOccurrenceV0[];
}

model OmenaBundlerHostCapabilitiesV0 {
  protocolVersion: "0";
  capabilities: string[];
}

enum OmenaBundlerHostViewV0 {
  plan: "plan",
  declaration: "declaration",
  runtime: "runtime",
}

model OmenaBundlerHostResolveModuleRequestV0 {
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  workspaceRoot: string;
  stylePath: string;
  styleSources: Omena.EngineNapi.EngineNapiStyleSourceInputV0[];
  packageManifests: Omena.EngineNapi.EngineNapiStylePackageManifestV0[];
}

model OmenaBundlerHostProjectModuleRequestV0 {
  ...OmenaBundlerHostResolveModuleRequestV0;
  view?: OmenaBundlerHostViewV0;
  preprocessedCssPaths?: string[];
}

model OmenaBundlerHostComposesEdgeV0 {
  exportedName: string;
  moduleId: string;
  className: string;
}

enum OmenaBundlerHostExportKindV0 {
  class: "class",
  value: "value",
}

model OmenaBundlerHostNamedExportV0 {
  exportedName: string;
  kind: OmenaBundlerHostExportKindV0;
  value: string;
}

model OmenaBundlerHostDiagnosticSourceAnchorV0 {
  stylePath: string;
  kind: OmenaBundlerHostExportKindV0;
  startByte: safeint;
  endByte: safeint;
}

model OmenaBundlerHostDiagnosticV0 {
  code: string;
  message: string;
  sourceAnchors: OmenaBundlerHostDiagnosticSourceAnchorV0[];
}

// This opt-in view refines V0 without changing the legacy namespace tables.
model OmenaBundlerHostBindingV0 {
  name: string;
  canonicalName: string;
  kind: OmenaBundlerHostExportKindV0;
  namedExport?: string;
  namedRejection?: string;
  origins: OmenaBundlerHostDiagnosticSourceAnchorV0[];
}

model OmenaBundlerHostDeclarationSpanV0 {
  bindingIndex: safeint;
  /** Present only for a unique byte-preserving source range in this revision. */
  source?: OmenaBundlerHostDiagnosticSourceAnchorV0;
  startByte: safeint;
  endByte: safeint;
}

model OmenaBundlerHostClassTokenV0 {
  global?: boolean;
  moduleId: string;
  className: string;
  token: string;
}

model OmenaBundlerHostClassEmissionV0 {
  exportedName: string;
  local: OmenaBundlerHostClassTokenV0;
  composed: OmenaBundlerHostClassTokenV0[];
}

model OmenaBundlerHostModuleProjectionV0 {
  view: OmenaBundlerHostViewV0;
  bindings: OmenaBundlerHostBindingV0[];
  declarationSpans: OmenaBundlerHostDeclarationSpanV0[];
  emissions: OmenaBundlerHostClassEmissionV0[];
}

model OmenaBundlerHostDependencyV0 {
  kind: string;
  specifier: string;
  ordinal: safeint;
  startByte: safeint;
  endByte: safeint;
}

model OmenaBundlerHostDecisionV0 {
  importer: string;
  request: OmenaBundlerHostDependencyV0;
  target: string;
  phase: string;
  targetStage: string;
  watchPaths: string[];
  missingCandidates: string[];
  completeReads: boolean;
}

model OmenaBundlerHostModuleInputsV0 {
  stylePath: string;
  styleSources: Omena.EngineNapi.EngineNapiStyleSourceInputV0[];
  packageManifests: Omena.EngineNapi.EngineNapiStylePackageManifestV0[];
  preprocessedCssPaths: string[];
  environment: string;
  conditions: string[];
  decisions: OmenaBundlerHostDecisionV0[];
}

model OmenaBundlerHostPlanRequestV0 {
  stylePath: string;
  styleSource: string;
  preprocessed: boolean;
}

model OmenaBundlerHostInputPlanV0 {
  requests?: OmenaBundlerHostDependencyV0[];
  dialect: string;
  plannedPassIds: string[];
  compositionImports: string[];
  /** Local ICSS and @value requests. This list only discovers inputs. */
  valueImports?: string[];
  /** Local CSS requests, preserving source order and multiplicity. */
  stylesheetImports?: string[];
}

model OmenaBundlerHostResolveModuleResponseV0 {
  inputPlan?: OmenaBundlerHostInputPlanV0;
  snapshotId: OmenaWorkspaceSnapshotIdV0;
  protocolVersion: "0";
  moduleId: string;
  classExports: Record<string>;
  valueExports: Record<string>;
  /** V0 typed family candidates, including collisions. Only moduleProjection.bindings
   * with a namedExport authorize a runtime named export. */
  namedExports: OmenaBundlerHostNamedExportV0[];
  moduleProjection?: OmenaBundlerHostModuleProjectionV0;
  typescriptDeclaration: string;
  composesEdges: OmenaBundlerHostComposesEdgeV0[];
  diagnostics: OmenaBundlerHostDiagnosticV0[];
  ready: boolean;
}

model OmenaModuleInstanceKeyV0 {
  module: string;
  configuration: string;
}

model OmenaClosedWorldEmptyEntrypointsBlockerV0 {
  kind: "emptyEntrypoints";
}

model OmenaClosedWorldMissingEntrypointBlockerV0 {
  kind: "missingEntrypoint";
  sourcePath: string;
}

model OmenaClosedWorldAmbiguousModulePathBlockerV0 {
  kind: "ambiguousModulePath";
  sourcePath: string;
}

model OmenaClosedWorldMissingDependencyBlockerV0 {
  kind: "missingDependency";
  sourcePath: string;
  importSource: string;
}

model OmenaClosedWorldMissingModuleInstanceBlockerV0 {
  kind: "missingModuleInstance";
  module: OmenaModuleInstanceKeyV0;
}

model OmenaClosedWorldMissingModuleDependencyBlockerV0 {
  kind: "missingModuleDependency";
  module: OmenaModuleInstanceKeyV0;
  dependency: OmenaModuleInstanceKeyV0;
}

model OmenaClosedWorldPassUnavailableBlockerV0 {
  kind: "closedWorldPassUnavailable";
  requestedPassIds: string[];
}

enum OmenaEmissionCycleDialectV0 {
  css: "css",
  scss: "scss",
  sass: "sass",
  less: "less",
  mixed: "mixed",
}

enum OmenaEmissionCycleClassV0 {
  importEdges: "import",
  composition: "composition",
  mixed: "mixed",
}

enum OmenaTransformBundleEdgeKindV0 {
  sassUse: "sassUse",
  sassForward: "sassForward",
  sassImport: "sassImport",
  cssImport: "cssImport",
  lessImport: "lessImport",
  cssModuleValueImport: "cssModuleValueImport",
  cssModuleComposesLocal: "cssModuleComposesLocal",
  cssModuleComposesExternal: "cssModuleComposesExternal",
  icssImport: "icssImport",
}

model OmenaClosedWorldUnsupportedDialectEmissionCycleBlockerV0 {
  kind: "unsupportedDialectEmissionCycle";
  dialect: OmenaEmissionCycleDialectV0;
  class: OmenaEmissionCycleClassV0;
  edgeKinds: OmenaTransformBundleEdgeKindV0[];
}

union OmenaClosedWorldBlockerV0 {
  emptyEntrypoints: OmenaClosedWorldEmptyEntrypointsBlockerV0,
  missingEntrypoint: OmenaClosedWorldMissingEntrypointBlockerV0,
  ambiguousModulePath: OmenaClosedWorldAmbiguousModulePathBlockerV0,
  missingDependency: OmenaClosedWorldMissingDependencyBlockerV0,
  missingModuleInstance: OmenaClosedWorldMissingModuleInstanceBlockerV0,
  missingModuleDependency: OmenaClosedWorldMissingModuleDependencyBlockerV0,
  closedWorldPassUnavailable: OmenaClosedWorldPassUnavailableBlockerV0,
  unsupportedDialectEmissionCycle: OmenaClosedWorldUnsupportedDialectEmissionCycleBlockerV0,
}

model OmenaModuleQualifiedSymbolSetV0 {
  moduleInstance: OmenaModuleInstanceKeyV0;
  reachable: boolean;
  classNames: string[];
  keyframeNames: string[];
  valueNames: string[];
  customPropertyNames: string[];
}

model OmenaClosedWorldReachabilityIndexV0 {
  moduleInstances: OmenaModuleInstanceKeyV0[];
  moduleQualifiedSymbols: OmenaModuleQualifiedSymbolSetV0[];
  classNames: string[];
  keyframeNames: string[];
  valueNames: string[];
  customPropertyNames: string[];
}

model OmenaClosedWorldInterfaceHashKnownV0 {
  status: "known";
  interfaceHash: string;
}

model OmenaClosedWorldInterfaceHashAbsentV0 {
  status: "absent";
}

union OmenaClosedWorldInterfaceHashAvailabilityV0 {
  known: OmenaClosedWorldInterfaceHashKnownV0,
  absent: OmenaClosedWorldInterfaceHashAbsentV0,
}

model OmenaClosedWorldInterfaceHashEntryV0 {
  moduleInstance: OmenaModuleInstanceKeyV0;
  availability: OmenaClosedWorldInterfaceHashAvailabilityV0;
}

model OmenaClosedWorldInterfaceHashSetV0 {
  entries: OmenaClosedWorldInterfaceHashEntryV0[];
}

model OmenaClosedWorldSourcePrecisionSummaryV0 {
  exactSourceCount: safeint;
  conservativeSourceCount: safeint;
  heuristicSourceCount: safeint;
  unknownSourceCount: safeint;
}

model OmenaClosedWorldComposesEdgeV0 {
  fromModule: OmenaModuleInstanceKeyV0;
  fromSymbol: string;
  toModule: OmenaModuleInstanceKeyV0;
  toSymbol: string;
}

model OmenaClosedWorldBundleV0 {
  entrypoints: OmenaModuleInstanceKeyV0[];
  linkedModules: OmenaModuleInstanceKeyV0[];
  reachability: OmenaClosedWorldReachabilityIndexV0;
  closureHash: string;
  interfaceHashes?: OmenaClosedWorldInterfaceHashSetV0;
  sourcePrecision?: OmenaClosedWorldSourcePrecisionSummaryV0;
  composesEdges?: OmenaClosedWorldComposesEdgeV0[];
}

model OmenaClosedWorldClosedOutcomeV0 {
  status: "closed";
  bundle: OmenaClosedWorldBundleV0;
}

model OmenaClosedWorldOpenOutcomeV0 {
  status: "open";
  blockers: OmenaClosedWorldBlockerV0[];
}

union OmenaClosedWorldOutcomeV0 {
  closed: OmenaClosedWorldClosedOutcomeV0,
  open: OmenaClosedWorldOpenOutcomeV0,
}

model OmenaClosedWorldDecisionParityV0 {
  legacyOpenDecision: boolean;
  typedOutcomeOpen: boolean;
  equivalent: boolean;
}

model OmenaBundleEvidenceGateV0 {
  name: string;
  passed: boolean;
}

union OmenaGuaranteeKindV0 {
  floor: "floor",
  sampledFixtureWitness: "sampledFixtureWitness",
  schedulerPriorityFixtureWitness: "schedulerPriorityFixtureWitness",
  metricInputFixtureWitness: "metricInputFixtureWitness",
  incrementalLayerEvidenceOnly: "incrementalLayerEvidenceOnly",
  alphaRenamingStableHashFixtureWitness: "alphaRenamingStableHashFixtureWitness",
  notClaimedExactTraversal: "notClaimedExactTraversal",
}

model OmenaBundleReachabilityEvidenceV0 {
  guarantee: OmenaGuaranteeKindV0;
  interpretation: string;
  moduleInstances: OmenaModuleInstanceKeyV0[];
  closureHash: string;
}

model OmenaBundleEvidenceManifestV0 {
  schemaVersion: "0";
  product: "omena-query.bundle-evidence";
  stylePath: string;
  outcomeStatus: "closed" | "open";
  reachability: OmenaBundleReachabilityEvidenceV0 | null;
  gates: OmenaBundleEvidenceGateV0[];
  blockers: OmenaClosedWorldBlockerV0[];
  interfaceHashes: OmenaClosedWorldInterfaceHashEntryV0[];
  sourcePrecision: OmenaClosedWorldSourcePrecisionSummaryV0 | null;
}

model OmenaBundlerHostBundleAdmissionV0 {
  closedWorldOutcome: OmenaClosedWorldOutcomeV0;
  closedWorldDecisionParity: OmenaClosedWorldDecisionParityV0;
  evidence: OmenaBundleEvidenceManifestV0;
}

model OmenaBundlerHostPackageContractV0 {
  moduleInputs: OmenaBundlerHostModuleInputsV0;
  planRequest: OmenaBundlerHostPlanRequestV0;
  sourceRequestInput: OmenaBundlerHostSourceRequestInputV0;
  sourceRequests: OmenaBundlerHostSourceRequestsV0;
  resolveModuleResponse: OmenaBundlerHostResolveModuleResponseV0;
  bundleAdmission: OmenaBundlerHostBundleAdmissionV0;
}

/** Declaration roots for the JS hosts. A type collection, never a wire request. */
model OmenaBundlerHostBindingContractV0 {
  bundler: OmenaBundlerHostPackageContractV0;
  entryQuery: OmenaBundlerHostEntryQueryV0;
  queryResponse: OmenaSdkQueryResponseV0;
  snapshotResponse: OmenaSdkSnapshotResponseV0;
  moduleBuildResult: OmenaSdkModuleBuildResultV0;
  summary: Omena.EngineNapi.EngineNapiConsumerBuildSummaryV0;
}

model OmenaSdkWorkflowSurfaceV0 {
  entryQuery: OmenaBundlerHostEntryQueryV0;
  moduleInputs: OmenaBundlerHostModuleInputsV0;
  planRequest: OmenaBundlerHostPlanRequestV0;
  sourceRequestInput: OmenaBundlerHostSourceRequestInputV0;
  sourceRequests: OmenaBundlerHostSourceRequestsV0;
  boundRequest: OmenaWorkspaceBoundRequestV1;
  boundResponse: OmenaWorkspaceBoundResponseV1;
  boundHandshake: OmenaWorkspaceBoundHandshakeV1;
  errorEnvelope: OmenaSdkErrorEnvelopeV0;
  cliResponseEnvelope: OmenaCliResponseEnvelopeV0;
  snapshotRequest: OmenaSdkSnapshotRequestV0;
  snapshotResponse: OmenaSdkSnapshotResponseV0;
  queryRequest: OmenaSdkQueryRequestV0;
  queryResponse: OmenaSdkQueryResponseV0;
  moduleBuildResult: OmenaSdkModuleBuildResultV0;
  diagnosticsRequest: OmenaSdkDiagnosticsRequestV0;
  sourceDiagnosticsRequest: OmenaSdkSourceDiagnosticsRequestV0;
  diagnosticsResponse: OmenaSdkDiagnosticsResponseV0;
  diagnosticsDebugReport: OmenaSdkDiagnosticsDebugReportV0;
  buildRequest: OmenaSdkBuildRequestV0;
  buildResponse: OmenaSdkBuildResponseV0;
  explainRequest: OmenaSdkExplainRequestV0;
  explainResponse: OmenaSdkExplainResponseV0;
  workspaceSessionHandshakeRequest: OmenaWorkspaceSessionHandshakeRequestV0;
  workspaceSessionHandshakeResponse: OmenaWorkspaceSessionHandshakeResponseV0;
  workspaceSessionRequest: OmenaWorkspaceSessionRequestV0;
  workspaceSessionResponse: OmenaWorkspaceSessionResponseV0;
  bundlerHostCapabilities: OmenaBundlerHostCapabilitiesV0;
  bundlerHostResolveModuleRequest: OmenaBundlerHostResolveModuleRequestV0;
  bundlerHostProjectModuleRequest: OmenaBundlerHostProjectModuleRequestV0;
  bundlerHostResolveModuleResponse: OmenaBundlerHostResolveModuleResponseV0;
  bundlerHostBundleAdmission: OmenaBundlerHostBundleAdmissionV0;
}
