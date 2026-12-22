import type { PluginCreator } from "postcss";

export interface OmenaPostcssPluginOptions {
  readonly name?: string;
  readonly from?: string;
  /** Use "css" when a preceding plugin compiled the source language to CSS. */
  readonly inputStage?: "source" | "css";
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
  readonly targetOptions?: Record<string, unknown>;
  readonly context?: Record<string, unknown>;
  readonly cwd?: string;
  readonly configFile?: false | string;
  readonly wasmFallback?: boolean;
  readonly engine?: unknown;
}

export declare const MINIFY_PASS_IDS: readonly string[];
export declare const TREE_SHAKE_PASS_IDS: readonly string[];
export declare const omenaPostcss: PluginCreator<OmenaPostcssPluginOptions>;
export default omenaPostcss;
