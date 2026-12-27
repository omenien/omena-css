import "@typespec/json-schema";
import "../engine-v2/main.tsp";

using TypeSpec.JsonSchema;

@jsonSchema
namespace Omena.EngineNapi;

enum EngineNapiBoundaryErrorKindV0 {
  parseError: "parse-error",
  serializeError: "serialize-error",
  unsupportedMode: "unsupported-mode",
}

model EngineNapiBoundaryErrorV0 {
  kind: EngineNapiBoundaryErrorKindV0;
  message: string;
  functionName?: string;
}

model EngineNapiVendorPrefixPolicyV0 {
  webkit: boolean;
  moz: boolean;
  ms: boolean;
}

model EngineNapiTransformImportInlineV0 {
  importSource: string;
  replacementCss: string;
}

model EngineNapiClassNameRewriteV0 {
  originalName: string;
  rewrittenName: string;
}

model EngineNapiCssModuleComposesResolutionV0 {
  localClassName: string;
  exportedClassNames: string[];
}

model EngineNapiCssModuleValueResolutionV0 {
  localName: string;
  resolvedValue: string;
}

model EngineNapiDesignTokenRouteV0 {
  tokenName: string;
  routedValue: string;
}

enum EngineNapiCascadeOriginV0 {
  userAgent,
  user,
  author,
  inline,
}

model EngineNapiCascadeEnvironmentDeclarationV0 {
  declarationId: string;
  selector: string;
  property: string;
  value: string;
  origin: EngineNapiCascadeOriginV0;
  important: boolean;
  layerRank?: int32;
  scopeProximity?: uint32;
  sourceOrder: uint32;
}

model EngineNapiCascadeEnvironmentV0 {
  stylesheetSourceOrderBase?: uint32;
  declarations: EngineNapiCascadeEnvironmentDeclarationV0[];
}

model EngineNapiTransformExecutionContextV0 {
  /** An explicit false vetoes pruning. A request cannot establish complete coverage. */
  closedStyleWorld?: boolean;
  dropDarkModeMediaQueries?: boolean;
  supportsTargetCapability?: unknown;
  vendorPrefixPolicy?: EngineNapiVendorPrefixPolicyV0;
  reachableClassNames?: string[];
  reachableKeyframeNames?: string[];
  reachableValueNames?: string[];
  reachableCustomPropertyNames?: string[];
  scssModuleEvaluation?: unknown;
  lessModuleEvaluation?: unknown;
  importInlines?: EngineNapiTransformImportInlineV0[];
  bundleWorkspaceRoot?: string;
  emitModuleCss?: boolean;
  preprocessedCssPaths?: string[];
  classNameRewrites?: EngineNapiClassNameRewriteV0[];
  cssModuleComposesResolutions?: EngineNapiCssModuleComposesResolutionV0[];
  cssModuleValueResolutions?: EngineNapiCssModuleValueResolutionV0[];
  designTokenRoutes?: EngineNapiDesignTokenRouteV0[];
  cascadeEnvironment?: EngineNapiCascadeEnvironmentV0;
}

model EngineNapiTargetTransformOptionsV0 {
  allowLogicalToPhysical?: boolean;
  allowScopeFlatten?: boolean;
  allowLayerFlatten?: boolean;
  enableSupportsStaticEval?: boolean;
  enableMediaStaticEval?: boolean;
  enableContainerStaticEval?: boolean;
  dropDarkModeMediaQueries?: boolean;
}

model EngineNapiStyleSourceInputV0 {
  stylePath: string;
  styleSource: string;
}

model EngineNapiStylePackageManifestV0 {
  packageJsonPath: string;
  packageJsonSource: string;
}

model EngineNapiSourceDocumentInputV0 {
  sourcePath: string;
  sourceSource: string;
  hasUnresolvedStyleImport?: boolean;
}

model EngineNapiPositionV0 {
  line: int32;
  character: int32;
}

model EngineNapiRangeV0 {
  start: EngineNapiPositionV0;
  end: EngineNapiPositionV0;
}

/** Explicit local filesystem access. In-memory diagnostics remain pure. */
model EngineNapiLocalStyleWorkspaceV0 {
  workspaceRoot: string;
  targetPath: string;
  sources: EngineNapiStyleSourceInputV0[];
  sourceDocuments: EngineNapiSourceDocumentInputV0[];
}

/** The read-only subset consumed by rule reporters, without edit actions. */
model EngineNapiStyleFindingV0 {
  code: string;
  severity: string;
  message: string;
  range: EngineNapiRangeV0;
}

model EngineNapiLocalStyleReportV0 {
  targetPath: string;
  diagnostics: EngineNapiStyleFindingV0[];
}

model EngineNapiSourceMissingSelectorDiagnosticCandidateV0 {
  targetStyleUri: string;
  targetStyleSource: string;
  selectorName: string;
  sourceReferenceRange: EngineNapiRangeV0;
}

model EngineNapiSourceStyleImportResolutionV0 {
  declarationId: string;
  styleUri: string;
}

model EngineNapiEngineInputV2 extends Omena.EngineV2.EngineInputV2 {}

model EngineNapiConsumerBuildSummaryV0 {
  schemaVersion: string;
  product: string;
  stylePath: string;
  dialect: string;
  requestedPassIds: string[];
  effectivePassIds: string[];
  targetQuery?: unknown;
  unknownPassIds: string[];
  execution: unknown;
  semanticRemovalCount: int32;
  bundle?: unknown;
  bundleEmissionPath?: "linkedOrder" | "importInlineLegacy";
  sourceMapV3?: unknown;
  openWorldSnapshot?: unknown;
  readySurfaces: string[];
}

model EngineNapiBoundarySurfaceV0 {
  context: EngineNapiTransformExecutionContextV0;
  targetOptions: EngineNapiTargetTransformOptionsV0;
  input: EngineNapiEngineInputV2;
  sources: EngineNapiStyleSourceInputV0[];
  packageManifests: EngineNapiStylePackageManifestV0[];
  sourceDocuments: EngineNapiSourceDocumentInputV0[];
  candidates: EngineNapiSourceMissingSelectorDiagnosticCandidateV0[];
  styleImportResolutions: EngineNapiSourceStyleImportResolutionV0[];
  buildSummary: EngineNapiConsumerBuildSummaryV0;
  boundaryError: EngineNapiBoundaryErrorV0;
}
