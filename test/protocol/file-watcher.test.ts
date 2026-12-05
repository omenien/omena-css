import { afterEach, describe, expect, it } from "vitest";
import { FileChangeType } from "vscode-languageserver-protocol/node";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";

const BUTTON_TSX = `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button() {
  return <div className={cx('indicator')}>hi</div>;
}
`;

describe("file watcher", () => {
  let client: LspTestClient | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
  });

  it("invalidates the style cache on a Deleted event", async () => {
    let scssContent: string | null = ".indicator { color: red; }";
    client = createInProcessServer({
      readStyleFile: () => scssContent,
    });
    await client.initialize();
    client.initialized();
    const tsxUri = "file:///fake/workspace/src/Button.tsx";
    client.didOpen({
      textDocument: {
        uri: tsxUri,
        languageId: "typescriptreact",
        version: 1,
        text: BUTTON_TSX,
      },
    });
    const first = await client.waitForDiagnostics(tsxUri);
    expect(first).toEqual([]);
    const beforeDelete = await client.definition({
      textDocument: { uri: tsxUri },
      position: { line: 4, character: 30 },
    });
    expect(beforeDelete).not.toBeNull();

    scssContent = null;
    client.didChangeWatchedFiles({
      changes: [
        {
          uri: "file:///fake/workspace/src/Button.module.scss",
          type: FileChangeType.Deleted,
        },
      ],
    });

    const afterDelete = await client.definition({
      textDocument: { uri: tsxUri },
      position: { line: 4, character: 30 },
    });
    expect(afterDelete).toBeNull();
  });

  it("re-runs diagnostics on open docs when a watched SCSS file changes", async () => {
    let scssContent = ".other { color: red; }";
    client = createInProcessServer({
      readStyleFile: () => scssContent,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: "file:///fake/workspace/src/Button.tsx",
        languageId: "typescriptreact",
        version: 1,
        text: BUTTON_TSX,
      },
    });

    const first = await client.waitForDiagnostics("file:///fake/workspace/src/Button.tsx");
    expect(first).toHaveLength(1);
    expect(first[0]!.message).toContain("'.indicator'");

    scssContent = ".indicator { color: blue; }";
    client.didChangeWatchedFiles({
      changes: [
        {
          uri: "file:///fake/workspace/src/Button.module.scss",
          type: FileChangeType.Changed,
        },
      ],
    });

    const second = await client.waitForDiagnostics("file:///fake/workspace/src/Button.tsx");
    expect(second).toEqual([]);
  });

  it("skips TSX recomputation when a watched SCSS change is declaration-only", async () => {
    let scssContent = ".indicator { color: red; }";
    client = createInProcessServer({
      readStyleFile: () => scssContent,
    });
    await client.initialize();
    client.initialized();
    const tsxUri = "file:///fake/workspace/src/Button.tsx";
    client.didOpen({
      textDocument: {
        uri: tsxUri,
        languageId: "typescriptreact",
        version: 1,
        text: BUTTON_TSX,
      },
    });

    expect(await client.waitForDiagnostics(tsxUri)).toEqual([]);

    scssContent = ".indicator { color: blue; }";
    client.didChangeWatchedFiles({
      changes: [
        {
          uri: "file:///fake/workspace/src/Button.module.scss",
          type: FileChangeType.Changed,
        },
      ],
    });

    await expect(client.waitForDiagnostics(tsxUri, 200)).rejects.toThrow(/timed out/u);
  });
});
