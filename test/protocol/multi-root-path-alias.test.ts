import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";
import { textDocumentPositionParams, workspace } from "../../packages/vitest-cme/src";

describe("multi-root pathAlias", () => {
  let client: LspTestClient | null = null;
  let tempRoot: string | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
    if (tempRoot) {
      rmSync(tempRoot, { recursive: true, force: true });
      tempRoot = null;
    }
  });

  it("resolves tsconfig path aliases per workspace folder", async () => {
    tempRoot = realpathSync.native(mkdtempSync(path.join(os.tmpdir(), "omena-multi-alias-")));
    const rootA = path.join(tempRoot, "workspace-a");
    const rootB = path.join(tempRoot, "workspace-b");
    mkdirSync(path.join(rootA, "src/styles-a"), { recursive: true });
    mkdirSync(path.join(rootB, "src/styles-b"), { recursive: true });

    writeFileSync(
      path.join(rootA, "tsconfig.json"),
      JSON.stringify({
        compilerOptions: { baseUrl: ".", paths: { "@styles/*": ["src/styles-a/*"] } },
      }),
    );
    writeFileSync(
      path.join(rootB, "tsconfig.json"),
      JSON.stringify({
        compilerOptions: { baseUrl: ".", paths: { "@styles/*": ["src/styles-b/*"] } },
      }),
    );
    const styleAPath = path.join(rootA, "src/styles-a/Button.module.scss");
    const styleBPath = path.join(rootB, "src/styles-b/Button.module.scss");
    writeFileSync(styleAPath, ".button { color: red; }\n", "utf8");
    writeFileSync(styleBPath, ".button { color: blue; }\n", "utf8");

    const rootAUri = pathToFileURL(rootA).toString();
    const rootBUri = pathToFileURL(rootB).toString();
    const appAUri = pathToFileURL(path.join(rootA, "src/App.tsx")).toString();
    const appBUri = pathToFileURL(path.join(rootB, "src/App.tsx")).toString();

    const appWorkspace = workspace({
      [appAUri]: `import classNames from 'classnames/bind';
import styles from '@styles/Button.module.scss';
const cx = classNames.bind(styles);
export function App() {
  return <div className={cx('/*|*/button')}>ok</div>;
}
`,
      [appBUri]: `import classNames from 'classnames/bind';
import styles from '@styles/Button.module.scss';
const cx = classNames.bind(styles);
export function App() {
  return <div className={cx('/*|*/button')}>ok</div>;
}
`,
    });

    client = createInProcessServer({ workspacePath: rootA });
    await client.initialize({
      rootUri: rootAUri,
      workspaceFolders: [
        { uri: rootAUri, name: "a" },
        { uri: rootBUri, name: "b" },
      ],
    });
    client.initialized();

    client.didOpen({
      textDocument: {
        uri: appAUri,
        languageId: "typescriptreact",
        version: 1,
        text: appWorkspace.file(appAUri).content,
      },
    });
    client.didOpen({
      textDocument: {
        uri: appBUri,
        languageId: "typescriptreact",
        version: 1,
        text: appWorkspace.file(appBUri).content,
      },
    });

    expect(await client.waitForDiagnostics(appAUri)).toEqual([]);
    expect(await client.waitForDiagnostics(appBUri)).toEqual([]);

    const definitionA = await client.definition(
      textDocumentPositionParams({
        workspace: appWorkspace,
        documentUri: appAUri,
        filePath: appAUri,
      }),
    );
    expect(definitionA).not.toBeNull();
    expect((definitionA as Array<{ uri: string }>)[0]!.uri).toBe(
      pathToFileURL(styleAPath).toString(),
    );

    const definitionB = await client.definition(
      textDocumentPositionParams({
        workspace: appWorkspace,
        documentUri: appBUri,
        filePath: appBUri,
      }),
    );
    expect(definitionB).not.toBeNull();
    expect((definitionB as Array<{ uri: string }>)[0]!.uri).toBe(
      pathToFileURL(styleBPath).toString(),
    );
  });
});
