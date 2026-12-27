import { mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import {
  CodeActionKind,
  DiagnosticSeverity,
  type CodeActionParams,
  type Diagnostic,
  type Range,
} from "vscode-languageserver-protocol/node";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";

const BUTTON_TSX_URI = "file:///fake/workspace/src/Button.tsx";
const BUTTON_SCSS_URI = "file:///fake/workspace/src/Button.module.scss";
const ZERO_RANGE: Range = {
  start: { line: 0, character: 0 },
  end: { line: 0, character: 0 },
};

const BUTTON_TSX = `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button() {
  return <div className={cx('indicaror')}>hi</div>;
}
`;

const BUTTON_SCSS = `
.indicator { color: red; }
`;

function codeActionParams(
  documentUri: string,
  diagnostics: Diagnostic[],
  range: Range = diagnostics[0]?.range ?? ZERO_RANGE,
): CodeActionParams {
  return {
    textDocument: { uri: documentUri },
    range,
    context: {
      diagnostics,
      triggerKind: 1,
    },
  };
}

describe("code-action protocol", () => {
  let client: LspTestClient | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
  });

  it("advertises codeActionProvider with quickfix kind", async () => {
    client = createInProcessServer();
    const result = await client.initialize();
    expect(result.capabilities.codeActionProvider).toEqual({
      codeActionKinds: ["quickfix", "refactor.extract", "refactor.inline"],
      resolveProvider: false,
    });
  });

  it("returns replace and create actions for a missing-selector diagnostic", async () => {
    client = createInProcessServer({
      readStyleFile: () => BUTTON_SCSS,
      typeResolver: undefined,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: BUTTON_TSX,
      },
    });
    const diagnostics = await client.waitForDiagnostics(BUTTON_TSX_URI);
    expect(diagnostics).toHaveLength(1);
    expect(diagnostics[0]!.data).toMatchObject({
      createSelector: {
        uri: BUTTON_SCSS_URI,
      },
    });

    // Now ask for code actions at the diagnostic range.
    const actions = await client.codeAction(codeActionParams(BUTTON_TSX_URI, diagnostics));
    expect(actions).not.toBeNull();
    const createAction = (
      actions as Array<{
        title: string;
        kind: string;
        edit?: { changes?: Record<string, Array<{ newText: string }>> };
      }>
    ).find((candidate) => candidate.title === "Add '.indicaror' to Button.module.scss");
    expect(createAction).toBeDefined();
    expect(createAction!.kind).toBe(CodeActionKind.QuickFix);
    const styleEdits = createAction!.edit?.changes?.[BUTTON_SCSS_URI];
    expect(styleEdits).toHaveLength(1);
    expect(styleEdits![0]!.newText).toContain(".indicaror");
  });

  it("returns null when the context contains only suggestion-less diagnostics", async () => {
    client = createInProcessServer();
    await client.initialize();
    const actions = await client.codeAction(
      codeActionParams(
        "file:///never/opened.tsx",
        [
          {
            range: { start: { line: 0, character: 0 }, end: { line: 0, character: 5 } },
            severity: DiagnosticSeverity.Warning,
            source: "omena-css",
            message: "whatever",
          },
        ],
        ZERO_RANGE,
      ),
    );
    expect(actions).toBeNull();
  });

  it("returns a create-file action for an unresolved composes module diagnostic", async () => {
    const COMPOSING_SCSS = `
.button {
  composes: base from './Base.module.scss';
  color: red;
}
`;
    client = createInProcessServer({
      readStyleFile: (filePath) =>
        filePath.endsWith("Button.module.scss") ? COMPOSING_SCSS : null,
      typeResolver: undefined,
    });
    await client.initialize({
      capabilities: {
        workspace: { workspaceEdit: { documentChanges: true, resourceOperations: ["create"] } },
      },
    });
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_SCSS_URI,
        languageId: "scss",
        version: 1,
        text: COMPOSING_SCSS,
      },
    });

    const diagnostics = await client.waitForDiagnostics(BUTTON_SCSS_URI);
    const missingModule = diagnostics.find((diagnostic) =>
      diagnostic.message.includes("Cannot resolve composed CSS Module './Base.module.scss'."),
    );
    expect(missingModule).toBeDefined();

    const actions = await client.codeAction(
      codeActionParams(BUTTON_SCSS_URI, [missingModule!], missingModule!.range),
    );
    expect(actions).not.toBeNull();
    const create = actions?.find((item) => item.title === "Create Base.module.scss");
    expect(create).toMatchObject({
      kind: CodeActionKind.QuickFix,
      edit: {
        documentChanges: [
          {
            kind: "create",
            uri: "file:///fake/workspace/src/Base.module.scss",
            options: { overwrite: false, ignoreIfExists: false },
          },
        ],
      },
    });
    const action = (
      actions as Array<{
        title: string;
        kind: string;
        edit?: { documentChanges?: Array<{ edits?: Array<{ newText: string }> }> };
      }>
    ).find((candidate) => candidate.title === "Suppress this diagnostic on the next line");
    expect(action).toBeDefined();
    expect(action!.kind).toBe(CodeActionKind.QuickFix);
    expect(action!.edit?.documentChanges?.[0]?.edits?.[0]?.newText).toContain(
      "omena-ignore-next-line",
    );
  });

  it("checks the live directory again before offering module creation", async () => {
    const tmp = realpathSync.native(mkdtempSync(path.join(os.tmpdir(), "omena-create-")));
    const root = path.join(tmp, "root");
    const outside = path.join(tmp, "outside");
    const folder = path.join(root, "parts");
    const file = path.join(root, "Button.module.scss");
    const uri = pathToFileURL(file).href;
    const text = ".button { composes: base from './parts/Base.module.scss'; }";
    let server: LspTestClient | undefined;
    try {
      mkdirSync(folder, { recursive: true });
      mkdirSync(outside);
      writeFileSync(file, text);
      const active = createInProcessServer({ workspacePath: root });
      server = active;
      await server.initialize({
        capabilities: {
          workspace: { workspaceEdit: { documentChanges: true, resourceOperations: ["create"] } },
        },
      });
      server.initialized();
      server.didOpen({ textDocument: { uri, languageId: "scss", version: 1, text } });
      const missing = (await server.waitForDiagnostics(uri)).find(
        (item) => item.code === "missingComposedModule",
      );
      expect(missing).toBeDefined();
      const request = codeActionParams(uri, [missing!]);
      const getActions = async () => (await active.codeAction(request))?.map((item) => item.title);
      const create = "Create Base.module.scss";
      expect(await getActions()).toContain(create);
      rmSync(folder, { recursive: true });
      symlinkSync(outside, folder, process.platform === "win32" ? "junction" : "dir");
      const moved = await getActions();
      expect(moved).toContain("Suppress this diagnostic on the next line");
      expect(moved).not.toContain(create);
      rmSync(folder);
      mkdirSync(folder);
      expect(await getActions()).toContain(create);
      writeFileSync(path.join(folder, "Base.module.scss"), ".base {}");
      expect((await getActions()) ?? []).not.toContain(create);
    } finally {
      server?.dispose();
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  it("returns an add-selector action for a missing selector in a composed module", async () => {
    const COMPOSING_SCSS = `
.button {
  composes: base from './Base.module.scss';
  color: red;
}
`;
    const BASE_SCSS = `
.other {
  color: blue;
}
`;
    client = createInProcessServer({
      readStyleFile: (filePath) => {
        if (filePath.endsWith("Button.module.scss")) return COMPOSING_SCSS;
        if (filePath.endsWith("Base.module.scss")) return BASE_SCSS;
        return null;
      },
      typeResolver: undefined,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_SCSS_URI,
        languageId: "scss",
        version: 1,
        text: COMPOSING_SCSS,
      },
    });

    const diagnostics = await client.waitForDiagnostics(BUTTON_SCSS_URI);
    const missingSelector = diagnostics.find((diagnostic) =>
      diagnostic.message.includes(
        "Selector '.base' not found in composed module './Base.module.scss'.",
      ),
    );
    expect(missingSelector).toBeDefined();

    const actions = await client.codeAction(
      codeActionParams(BUTTON_SCSS_URI, [missingSelector!], missingSelector!.range),
    );
    expect(actions).not.toBeNull();
    expect(actions?.find((item) => item.title.startsWith("Add '"))).toMatchObject({
      kind: CodeActionKind.QuickFix,
      edit: {
        changes: {
          ["file:///fake/workspace/src/Base.module.scss"]: [{ newText: "\n\n.base {\n}\n" }],
        },
      },
    });
    const action = (
      actions as Array<{
        title: string;
        edit?: { changes?: Record<string, Array<{ newText: string }>> };
      }>
    ).find((candidate) => candidate.title === "Suppress this diagnostic on the next line");
    expect(action).toBeDefined();
    expect(action!.edit?.changes?.[BUTTON_SCSS_URI]?.[0]?.newText).toContain(
      "omena-ignore-next-line",
    );
  });

  it("returns an add-value action for a missing imported @value binding", async () => {
    const VALUE_SCSS = `
@value primary, secondary as accent from './tokens.module.scss';

.button {
  color: accent;
}
`;
    const TOKENS_SCSS = `@value primary: #ff3355;`;
    client = createInProcessServer({
      readStyleFile: (filePath) => {
        if (filePath.endsWith("Button.module.scss")) return VALUE_SCSS;
        if (filePath.endsWith("tokens.module.scss")) return TOKENS_SCSS;
        return null;
      },
      typeResolver: undefined,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_SCSS_URI,
        languageId: "scss",
        version: 1,
        text: VALUE_SCSS,
      },
    });
    client.didOpen({
      textDocument: {
        uri: "file:///fake/workspace/src/tokens.module.scss",
        languageId: "scss",
        version: 1,
        text: TOKENS_SCSS,
      },
    });

    const diagnostics = await client.waitForDiagnostics(BUTTON_SCSS_URI);
    const missingValue = diagnostics.find((diagnostic) =>
      diagnostic.message.includes(
        "@value 'secondary' not found in './tokens.module.scss' for local binding 'accent'.",
      ),
    );
    expect(missingValue).toBeDefined();

    const actions = await client.codeAction(
      codeActionParams(BUTTON_SCSS_URI, [missingValue!], missingValue!.range),
    );
    expect(actions).not.toBeNull();
    expect(actions?.find((item) => item.title.startsWith("Add '"))).toMatchObject({
      kind: CodeActionKind.QuickFix,
      edit: {
        changes: {
          ["file:///fake/workspace/src/tokens.module.scss"]: [{ newText: "\n@value secondary: ;" }],
        },
      },
    });
    const action = (
      actions as Array<{
        title: string;
        edit?: { changes?: Record<string, Array<{ newText: string }>> };
      }>
    ).find((candidate) => candidate.title === "Suppress this diagnostic on the next line");
    expect(action).toBeDefined();
    expect(action!.edit?.changes?.[BUTTON_SCSS_URI]?.[0]?.newText).toContain(
      "omena-ignore-next-line",
    );
  });

  it("returns an add-keyframes action for a missing animation target", async () => {
    const KEYFRAMES_SCSS = `
.button {
  animation: fade 200ms ease-in;
}
`;
    client = createInProcessServer({
      readStyleFile: (filePath) =>
        filePath.endsWith("Button.module.scss") ? KEYFRAMES_SCSS : null,
      typeResolver: undefined,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_SCSS_URI,
        languageId: "scss",
        version: 1,
        text: KEYFRAMES_SCSS,
      },
    });

    const diagnostics = await client.waitForDiagnostics(BUTTON_SCSS_URI);
    const missingKeyframes = diagnostics.find((diagnostic) =>
      diagnostic.message.includes("@keyframes 'fade' not found in this file."),
    );
    expect(missingKeyframes).toBeDefined();

    const actions = await client.codeAction(
      codeActionParams(BUTTON_SCSS_URI, [missingKeyframes!], missingKeyframes!.range),
    );
    expect(actions).not.toBeNull();
    expect(actions?.find((item) => item.title.startsWith("Add '"))).toMatchObject({
      kind: CodeActionKind.QuickFix,
      edit: { changes: { [BUTTON_SCSS_URI]: [{ newText: "@keyframes fade {\n}\n\n" }] } },
    });
    const action = (
      actions as Array<{
        title: string;
        edit?: { changes?: Record<string, Array<{ newText: string }>> };
      }>
    ).find((candidate) => candidate.title === "Suppress this diagnostic on the next line");
    expect(action).toBeDefined();
    expect(action!.edit?.changes?.[BUTTON_SCSS_URI]?.[0]?.newText).toContain(
      "omena-ignore-next-line",
    );
  });

  it("returns an add-Sass-symbol action for an unresolved Sass variable", async () => {
    const SASS_SCSS = `
.button {
  color: $missing;
}
`;
    client = createInProcessServer({
      readStyleFile: (filePath) => (filePath.endsWith("Button.module.scss") ? SASS_SCSS : null),
      typeResolver: undefined,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_SCSS_URI,
        languageId: "scss",
        version: 1,
        text: SASS_SCSS,
      },
    });

    const diagnostics = await client.waitForDiagnostics(BUTTON_SCSS_URI);
    const missingVariable = diagnostics.find((diagnostic) =>
      diagnostic.message.includes("Sass variable '$missing' not found"),
    );
    expect(missingVariable).toBeDefined();

    const actions = await client.codeAction(
      codeActionParams(BUTTON_SCSS_URI, [missingVariable!], missingVariable!.range),
    );
    expect(actions).not.toBeNull();
    expect(actions?.find((item) => item.title.startsWith("Add '"))).toMatchObject({
      kind: CodeActionKind.QuickFix,
      edit: { changes: { [BUTTON_SCSS_URI]: [{ newText: "$missing: ;\n\n" }] } },
    });
    const action = (
      actions as Array<{
        title: string;
        edit?: { changes?: Record<string, Array<{ newText: string }>> };
      }>
    ).find((candidate) => candidate.title === "Suppress this diagnostic on the next line");
    expect(action).toBeDefined();
    expect(action!.edit?.changes?.[BUTTON_SCSS_URI]?.[0]?.newText).toContain(
      "omena-ignore-next-line",
    );
  });

  it("refuses file creation without support and refuses obsolete or forged diagnostics", async () => {
    const text = '.item { composes: x from "./Missing.module.css"; }';
    client = createInProcessServer();
    await client.initialize({
      capabilities: { workspace: { workspaceEdit: { documentChanges: true } } },
    });
    client.initialized();
    client.didOpen({
      textDocument: { uri: BUTTON_SCSS_URI, languageId: "scss", version: 1, text },
    });
    const [diagnostic] = await client.waitForDiagnostics(BUTTON_SCSS_URI);
    expect(diagnostic?.code).toBe("missingComposedModule");
    const params = codeActionParams(BUTTON_SCSS_URI, [diagnostic!]);
    const actions = await client.codeAction(params);
    expect(actions?.length).toBeGreaterThan(0);
    expect(actions?.some((item) => item.title.startsWith("Create "))).toBe(false);
    const forged = {
      ...diagnostic!,
      data: {
        createSelector: {
          uri: BUTTON_TSX_URI,
          newText: "arbitrary",
          selectorName: "forged",
          range: ZERO_RANGE,
        },
      },
    };
    expect(await client.codeAction(codeActionParams(BUTTON_SCSS_URI, [forged]))).toBeNull();
    client.didChange({
      textDocument: { uri: BUTTON_SCSS_URI, version: 2 },
      contentChanges: [{ text: ".item {}" }],
    });
    expect(await client.codeAction(params)).toBeNull();
  });
});
