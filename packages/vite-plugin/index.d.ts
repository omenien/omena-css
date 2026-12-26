import type { Plugin } from "vite";

export interface OmenaVitePluginOptions {
  readonly name?: string;
  readonly enforce?: "pre" | "post";
  readonly include?: RegExp | string | readonly (RegExp | string)[] | ((id: string) => boolean);
  readonly passes?: readonly string[];
  readonly minify?: boolean;
  /** Request pruning. A verified consumer and style graph is required. */
  readonly treeShake?: boolean;
  readonly bundle?: boolean;
  /** @deprecated Legacy import-inline emission is scheduled for removal before 1.0. */
  readonly legacyEmission?: boolean;
  /**
   * Assert that this client entry has no out-of-graph consumers (including
   * separate SSR builds and hand-written class tokens). Defaults to false
   * for entry pruning. The native engine must still prove the actual reads.
   */
  readonly closedStyleWorld?: boolean;
  readonly sourceMap?: boolean;
  /** Require transform input to match an existing disk file. Defaults to false. */
  readonly requireDiskSource?: boolean;
  readonly sources?: readonly string[];
  readonly packageManifests?: readonly string[];
  readonly targetQuery?: string;
  readonly targetOptions?: Record<string, unknown>;
  readonly context?: Record<string, unknown>;
  readonly cwd?: string;
  readonly configFile?: false | string;
  readonly wasmFallback?: boolean;
  /** False keeps CSS Modules, including HMR, under Vite ownership in both environments. */
  readonly devRuntime?: boolean;
  /** Opt in to matching host types. Stylesheets require a browser with constructable stylesheets. */
  readonly importAttributes?: readonly ("css" | "text" | "bytes")[];
  /** Require Omena-owned runtime modules to agree with the local TypeScript
   * mapper declaration for the observed .module.css text (disk or current overlay). This does
   * not authorize source edits or compare unsaved editor revisions. */
  readonly requireMapperParity?: boolean;
  /** Complete input provider for a cooperating pre-transform chain. The provider
   * owns that chain once per request and returns absolute dependency paths. */
  readonly styleInput?: (input: {
    readonly id: string;
    readonly code: string;
    readonly command: "serve" | "build";
    /** Register an absolute dependency before reading it, including reads
     * that can fail before the provider returns its dependency list. */
    readonly addWatchFile: (file: string) => void;
  }) => OmenaViteStyleInput | Promise<OmenaViteStyleInput>;
}

export interface OmenaViteStyleInput {
  readonly code: string;
  /** By default the provider supplies source in the original language.
   * Set "css" for fully preprocessed CSS, preserving the original file ID. */
  readonly stage?: "source" | "css";
  readonly map?: unknown;
  readonly dependencies: readonly string[];
}

export declare const MINIFY_PASS_IDS: readonly string[];
export declare const TREE_SHAKE_PASS_IDS: readonly string[];
export declare const VIRTUAL_MODULE_ID: "virtual:omena-css/build-summary";
export type OmenaCssModuleExportDeltaDecision = "styleOnly" | "valueChanged" | "shapeChanged";
export declare function classifyCssModuleExportDelta(
  previousClassMap: Readonly<Record<string, string>> | null | undefined,
  nextClassMap: Readonly<Record<string, string>> | null | undefined,
): OmenaCssModuleExportDeltaDecision;
export declare function omenaCss(options?: OmenaVitePluginOptions): Plugin;
export default omenaCss;
