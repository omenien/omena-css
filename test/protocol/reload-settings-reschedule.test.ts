import { afterEach, describe, expect, it } from "vitest";
import { DiagnosticSeverity } from "vscode-languageserver-protocol/node";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";

const BUTTON_SCSS = `.btn-primary { color: red; }
`;

const APP_TSX = `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function App() {
  return <div className={cx('missing-class')}>hi</div>;
}
`;

describe("reloadSettings reschedules open documents on diagnostic settings change", () => {
  let client: LspTestClient | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
  });

  it("diagnostic severity change republishes open document diagnostics with the updated severity", async () => {
    client = createInProcessServer({
      readStyleFile: () => BUTTON_SCSS,
    });
    await client.initialize();
    client.initialized();

    const TSX_URI = "file:///fake/workspace/src/App.tsx";
    client.didOpen({
      textDocument: { uri: TSX_URI, languageId: "typescriptreact", version: 1, text: APP_TSX },
    });
    const initial = await client.waitForDiagnostics(TSX_URI);
    expect(initial).toHaveLength(1);
    expect(initial[0]!.severity).toBe(DiagnosticSeverity.Warning);

    client.setConfiguration("omena", {
      diagnostics: { severity: "error" },
    });
    client.didChangeConfiguration();

    const updated = await client.waitForDiagnostics(TSX_URI);
    expect(updated).toHaveLength(1);
    expect(updated[0]!.severity).toBe(DiagnosticSeverity.Error);
  });
});
