import { afterEach, describe, expect, it } from "vitest";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";
import { textDocumentPositionParams, workspace } from "../../packages/vitest-cme/src";

const ROOT_A_URI = "file:///fake/workspace-a";
const ROOT_B_URI = "file:///fake/workspace-b";
const APP_A_URI = `${ROOT_A_URI}/src/Button.tsx`;
const APP_B_URI = `${ROOT_B_URI}/src/Button.tsx`;

const CLSX_WORKSPACE = workspace({
  [APP_A_URI]: `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button() {
  return <div className={cx('foo/*|*/Bar')}>hi</div>;
}
`,
  [APP_B_URI]: `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button() {
  return <div className={cx('foo/*|*/Bar')}>hi</div>;
}
`,
});

const CLSX_TSX = CLSX_WORKSPACE.file(APP_A_URI).content;

describe("multi-root workspace isolation", () => {
  let client: LspTestClient | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
  });

  it("isolates style module definitions per workspace folder", async () => {
    client = createInProcessServer({
      readStyleFile: (filePath) => {
        if (filePath.includes("workspace-a")) return ".fooBar { color: red; }\n";
        if (filePath.includes("workspace-b")) return ".other { color: blue; }\n";
        return null;
      },
    });
    await client.initialize({
      rootUri: ROOT_A_URI,
      workspaceFolders: [
        { uri: ROOT_A_URI, name: "a" },
        { uri: ROOT_B_URI, name: "b" },
      ],
    });
    client.initialized();

    client.didOpen({
      textDocument: {
        uri: APP_A_URI,
        languageId: "typescriptreact",
        version: 1,
        text: CLSX_TSX,
      },
    });
    client.didOpen({
      textDocument: {
        uri: APP_B_URI,
        languageId: "typescriptreact",
        version: 1,
        text: CLSX_TSX,
      },
    });

    expect(await client.waitForDiagnostics(APP_A_URI)).toEqual([]);
    const diagB = await client.waitForDiagnostics(APP_B_URI);
    expect(diagB).toHaveLength(1);

    const definitionA = await client.definition(
      textDocumentPositionParams({
        workspace: CLSX_WORKSPACE,
        documentUri: APP_A_URI,
        filePath: APP_A_URI,
      }),
    );
    expect(definitionA).not.toBeNull();
    expect((definitionA as Array<{ uri: string }>)[0]!.uri).toBe(
      `${ROOT_A_URI}/src/Button.module.scss`,
    );

    const definitionB = await client.definition(
      textDocumentPositionParams({
        workspace: CLSX_WORKSPACE,
        documentUri: APP_B_URI,
        filePath: APP_B_URI,
      }),
    );
    expect(definitionB).toBeNull();
  });
});
