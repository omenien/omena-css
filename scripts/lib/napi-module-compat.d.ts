/** Compatibility with clients of the serialized APIs. */
export declare function readBundlerSourceRequestsJson(requestJson: string): string;
export declare function buildTargetWithPassesJson(
  targetPath: string,
  sourcesJson: string,
  targetQuery: string,
  targetOptionsJson: string,
  passIds: string[],
  contextJson: string,
  packageManifestsJson: string,
): string;
export interface Workspace {
  planModuleJson(requestJson: string): string;
  replaceModuleInputsJson(requestJson: string): string;
  queryEntryModuleJson(requestJson: string): string;
}
