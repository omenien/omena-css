export interface ParserSassSeedFactsV0 {
  readonly variableDeclNames: readonly string[];
  readonly symbolDeclFacts?: readonly unknown[];
  readonly variableParameterNames: readonly string[];
  readonly variableRefNames: readonly string[];
  readonly selectorsWithVariableRefsNames: readonly string[];
  readonly selectorsWithResolvedVariableRefsNames: readonly string[];
  readonly selectorsWithUnresolvedVariableRefsNames: readonly string[];
  readonly mixinDeclNames: readonly string[];
  readonly mixinIncludeNames: readonly string[];
  readonly selectorsWithMixinIncludesNames: readonly string[];
  readonly selectorsWithResolvedMixinIncludesNames: readonly string[];
  readonly selectorsWithUnresolvedMixinIncludesNames: readonly string[];
  readonly functionDeclNames: readonly string[];
  readonly functionCallNames: readonly string[];
  readonly selectorsWithFunctionCallsNames: readonly string[];
  readonly selectorSymbolFacts: readonly ParserSassSelectorSymbolFactV0[];
  readonly moduleUseSources: readonly string[];
  readonly moduleUseEdges: readonly ParserSassModuleUseFactV0[];
  readonly moduleForwardSources: readonly string[];
  readonly moduleForwardEdges?: readonly unknown[];
  readonly moduleImportSources: readonly string[];
  readonly sameFileResolution: ParserSassSameFileResolutionFactsV0;
}

export interface ParserSassModuleUseFactV0 {
  readonly source: string;
  readonly namespaceKind: "default" | "alias" | "wildcard";
  readonly namespace: string | null;
}

export interface ParserSassSameFileResolutionFactsV0 {
  readonly resolvedVariableRefNames: readonly string[];
  readonly unresolvedVariableRefNames: readonly string[];
  readonly resolvedMixinIncludeNames: readonly string[];
  readonly unresolvedMixinIncludeNames: readonly string[];
  readonly resolvedFunctionCallNames: readonly string[];
}

export interface ParserByteSpanV0 {
  readonly start: number;
  readonly end: number;
}

export interface ParserPositionV0 {
  readonly line: number;
  readonly character: number;
}

export interface ParserRangeV0 {
  readonly start: ParserPositionV0;
  readonly end: ParserPositionV0;
}

export interface ParserSassSelectorSymbolFactV0 {
  readonly selectorName: string;
  readonly symbolKind: "variable" | "mixin" | "function";
  readonly name: string;
  readonly namespace: string | null;
  readonly role: "reference" | "include" | "call";
  readonly resolution: "resolved" | "unresolved" | "external";
  readonly byteSpan: ParserByteSpanV0;
  readonly range: ParserRangeV0;
}
