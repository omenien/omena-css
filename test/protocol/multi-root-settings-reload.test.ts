import { afterEach, describe, expect, it } from "vitest";
import { DiagnosticSeverity } from "vscode-languageserver-protocol/node";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";

const ROOT_A_URI = "file:///fake/workspace-a";
const ROOT_B_URI = "file:///fake/workspace-b";

const BUTTON_SCSS = `.btn-primary { color: red; }
`;

const APP_TSX = `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function App() {
  return <div className={cx('missing-class')}>hi</div>;
}
`;

describe("multi-root settings reload", () => {
  let client: LspTestClient | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
  });

  it("republishes open diagnostics across workspace roots on diagnostic severity change", async () => {
    client = createInProcessServer({
      readStyleFile: () => BUTTON_SCSS,
    });
    await client.initialize({
      rootUri: ROOT_A_URI,
      workspaceFolders: [
        { uri: ROOT_A_URI, name: "a" },
        { uri: ROOT_B_URI, name: "b" },
      ],
    });
    client.initialized();

    const tsxAUri = `${ROOT_A_URI}/src/App.tsx`;
    const tsxBUri = `${ROOT_B_URI}/src/App.tsx`;

    client.didOpen({
      textDocument: { uri: tsxAUri, languageId: "typescriptreact", version: 1, text: APP_TSX },
    });
    client.didOpen({
      textDocument: { uri: tsxBUri, languageId: "typescriptreact", version: 1, text: APP_TSX },
    });

    const initialA = await client.waitForDiagnostics(tsxAUri);
    const initialB = await client.waitForDiagnostics(tsxBUri);
    expect(initialA[0]!.severity).toBe(DiagnosticSeverity.Warning);
    expect(initialB[0]!.severity).toBe(DiagnosticSeverity.Warning);

    client.setConfiguration("omena", {
      diagnostics: { severity: "error" },
    });
    client.didChangeConfiguration();

    const updatedA = await client.waitForDiagnostics(tsxAUri);
    const updatedB = await client.waitForDiagnostics(tsxBUri);
    expect(updatedA[0]!.severity).toBe(DiagnosticSeverity.Error);
    expect(updatedB[0]!.severity).toBe(DiagnosticSeverity.Error);
  });
});
