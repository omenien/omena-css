import { afterEach, describe, expect, it } from "vitest";
import { FileChangeType } from "vscode-languageserver-protocol/node";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";
import { textDocumentPositionParams, workspace } from "../../packages/vitest-cme/src";

const TSX_URI = "file:///fake/workspace/src/App.tsx";
const SCSS_URI = "file:///fake/workspace/src/app.module.scss";

const APP_TSX = `import classNames from 'classnames/bind';
import styles from './app.module.scss';
const cx = classNames.bind(styles);
export function App(size: 'small' | 'large') {
  return <div className={cx(\`btn-\${size}\`)}>hi</div>;
}
`;

const INITIAL_SCSS_WORKSPACE = workspace({
  [SCSS_URI]: ".bt/*at:small*/n-small { color: red; }\n",
});

const UPDATED_SCSS_WORKSPACE = workspace({
  [SCSS_URI]: ".bt/*at:small*/n-small { color: red; }\n.bt/*at:large*/n-large { color: blue; }\n",
});

function referenceParams(source: ReturnType<typeof workspace>, markerName: string) {
  return {
    ...textDocumentPositionParams({
      workspace: source,
      documentUri: SCSS_URI,
      filePath: SCSS_URI,
      markerName,
    }),
    context: { includeDeclaration: false },
  };
}

describe("semantic reference staleness on watched SCSS change", () => {
  let client: LspTestClient | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
  });

  it("adding a class to a watched SCSS module invalidates cached semantic reference expansions", async () => {
    let scssContent = INITIAL_SCSS_WORKSPACE.file(SCSS_URI).content;
    client = createInProcessServer({
      readStyleFile: () => scssContent,
    });
    await client.initialize();
    client.initialized();

    client.didOpen({
      textDocument: {
        uri: TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: APP_TSX,
      },
    });

    await client.waitForDiagnostics(TSX_URI);

    const initialRefs = await client.references(referenceParams(INITIAL_SCSS_WORKSPACE, "small"));
    expect(initialRefs).not.toBeNull();
    expect(initialRefs!.some((loc) => loc.uri === TSX_URI)).toBe(true);

    scssContent = UPDATED_SCSS_WORKSPACE.file(SCSS_URI).content;
    client.didChangeWatchedFiles({
      changes: [
        {
          uri: SCSS_URI,
          type: FileChangeType.Changed,
        },
      ],
    });

    const refsAfter = await client.references(referenceParams(UPDATED_SCSS_WORKSPACE, "large"));
    expect(refsAfter).not.toBeNull();
    expect(refsAfter!.some((loc) => loc.uri === TSX_URI)).toBe(true);
  });
});
