import * as ast from "typescript/ast";
import {
  API,
  ModuleKind as SyncModuleKind,
  type CreateSourceFileOptions,
  type TranspileOptions,
  type TranspileOutput,
} from "typescript/sync";

let sharedSyncApi: API | undefined;
let exitHookRegistered = false;

interface NodeProcessLike {
  once?: (event: string, listener: () => void) => void;
}

function getSyncApi(): API {
  if (!sharedSyncApi) {
    sharedSyncApi = new API();
    if (!exitHookRegistered) {
      exitHookRegistered = true;
      const closeApi = (): void => {
        if (!sharedSyncApi) return;
        const current = sharedSyncApi;
        sharedSyncApi = undefined;
        try {
          current.close();
        } catch {
          // Ignore teardown errors during process shutdown.
        }
      };
      const nodeProcess = (globalThis as { readonly process?: NodeProcessLike }).process;
      nodeProcess?.once?.("beforeExit", closeApi);
      nodeProcess?.once?.("exit", closeApi);
    }
  }
  return sharedSyncApi;
}

function createSourceFile(
  fileName: string,
  sourceText: string,
  languageVersionOrOptions: ast.ScriptTarget | CreateSourceFileOptions,
  _setParentNodes?: boolean,
  scriptKind?: ast.ScriptKind,
): ast.SourceFile {
  const options: CreateSourceFileOptions =
    typeof languageVersionOrOptions === "number"
      ? scriptKind !== undefined
        ? { scriptKind }
        : {}
      : {
          ...languageVersionOrOptions,
          ...(scriptKind !== undefined ? { scriptKind } : {}),
        };
  const retained = getSyncApi().createSourceFile(fileName, sourceText, options);
  const sourceFile = retained.sourceFile;
  retained.dispose();
  if (sourceFile.fileName !== fileName) {
    Object.defineProperty(sourceFile, "fileName", {
      value: fileName,
      enumerable: true,
      configurable: true,
    });
  }
  return sourceFile;
}

function transpileModule(input: string, options?: TranspileOptions): TranspileOutput {
  return getSyncApi().transpileModule(input, options);
}

function forEachChild<T>(
  node: ast.Node,
  cbNode: (node: ast.Node) => T,
  cbNodes?: (nodes: ast.NodeArray<ast.Node>) => T,
): T | undefined {
  return node.forEachChild(cbNode, cbNodes);
}

function getLineAndCharacterOfPosition(
  sourceFile: ast.SourceFile,
  position: number,
): ast.LineAndCharacter {
  return sourceFile.getLineAndCharacterOfPosition(position);
}

function getPositionOfLineAndCharacter(
  sourceFile: ast.SourceFile,
  line: number,
  character: number,
): number {
  return sourceFile.getPositionOfLineAndCharacter(line, character);
}

/**
 * TypeScript 7.1 native AST and compiler API seam.
 *
 * Keeps all TypeScript syntax and transpilation access behind this module using
 * official `typescript/ast` and `typescript/sync` entrypoints.
 */
export const compilerApi = {
  ...ast,
  ModuleKind: SyncModuleKind,
  isParameter: ast.isParameterDeclaration,
  isTypeAssertionExpression: ast.isTypeAssertion,
  createSourceFile,
  transpileModule,
  forEachChild,
  getLineAndCharacterOfPosition,
  getPositionOfLineAndCharacter,
} as const;

// oxlint-disable-next-line typescript/no-namespace -- Provide merged default value+type namespace for `import type tsTypes from ".../ts-facade"`.
declare namespace ts {
  export type ArrayLiteralExpression = ast.ArrayLiteralExpression;
  export type ArrowFunction = ast.ArrowFunction;
  export type BindingName = ast.BindingName;
  export type Block = ast.Block;
  export type CallExpression = ast.CallExpression;
  export type Expression = ast.Expression;
  export type FunctionDeclaration = ast.FunctionDeclaration;
  export type FunctionExpression = ast.FunctionExpression;
  export type FunctionLikeDeclaration = ast.FunctionLikeDeclaration;
  export type Identifier = ast.Identifier;
  export type ImportDeclaration = ast.ImportDeclaration;
  export type LineAndCharacter = ast.LineAndCharacter;
  export type ModuleKind = SyncModuleKind;
  export type NoSubstitutionTemplateLiteral = ast.NoSubstitutionTemplateLiteral;
  export type Node = ast.Node;
  export type NodeArray<T extends ast.Node> = ast.NodeArray<T>;
  export type NodeFlags = ast.NodeFlags;
  export type ObjectLiteralExpression = ast.ObjectLiteralExpression;
  export type PropertyName = ast.PropertyName;
  export type ScriptKind = ast.ScriptKind;
  export type ScriptTarget = ast.ScriptTarget;
  export type SourceFile = ast.SourceFile;
  export type Statement = ast.Statement;
  export type StringLiteral = ast.StringLiteral;
  export type SyntaxKind = ast.SyntaxKind;
  export type TypeNode = ast.TypeNode;
  export type VariableDeclaration = ast.VariableDeclaration;
}

const ts = compilerApi;

// oxlint-disable-next-line import/no-default-export -- Preserve existing compiler API call-site shape behind the seam.
export default ts;

export function nodeStart(node: ast.Node, sourceFile?: ast.SourceFile): number {
  return node.getStart(sourceFile);
}

export function nodeEnd(node: ast.Node): number {
  return node.end;
}

export function nodeText(node: ast.Node, sourceFile?: ast.SourceFile): string {
  return node.getText(sourceFile);
}

export function lineCharOfPosition(
  sourceFile: ast.SourceFile,
  position: number,
): ast.LineAndCharacter {
  return ts.getLineAndCharacterOfPosition(sourceFile, position);
}

export function positionOfLineChar(
  sourceFile: ast.SourceFile,
  lineChar: ast.LineAndCharacter,
): number {
  return ts.getPositionOfLineAndCharacter(sourceFile, lineChar.line, lineChar.character);
}
