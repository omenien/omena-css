import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { FileChangeType } from "vscode-languageserver-protocol/node";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";
import { textDocumentPositionParams, workspace } from "../../packages/vitest-cme/src";

describe("source-watcher → semantic reference freshness", () => {
  let client: LspTestClient | null = null;
  let workspaceDir: string | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
    if (workspaceDir) {
      rmSync(workspaceDir, { recursive: true, force: true });
      workspaceDir = null;
    }
  });

  it("source file save invalidates type facts and refreshes semantic reference expansions", async () => {
    workspaceDir = realpathSync.native(mkdtempSync(path.join(os.tmpdir(), "omena-src-watch-")));
    const srcDir = path.join(workspaceDir, "src");
    mkdirSync(srcDir, { recursive: true });
    writeFileSync(
      path.join(workspaceDir, "tsconfig.json"),
      JSON.stringify({
        compilerOptions: {
          target: "ES2022",
          module: "ESNext",
          moduleResolution: "Bundler",
          jsx: "react-jsx",
          strict: true,
          noEmit: true,
        },
        include: ["src/**/*.ts", "src/**/*.tsx"],
      }),
    );

    const tsxPath = path.join(srcDir, "App.tsx");
    const scssPath = path.join(srcDir, "app.module.scss");
    const themePath = path.join(srcDir, "theme.ts");
    const tsxUri = pathToFileURL(tsxPath).toString();
    const scssUri = pathToFileURL(scssPath).toString();
    const themeUri = pathToFileURL(themePath).toString();

    const scssWorkspace = workspace({
      [scssUri]: ".s/*at:small*/mall { color: red; }\n.l/*at:large*/arge { color: blue; }\n",
    });
    const scssContent = scssWorkspace.file(scssUri).content;
    const appTsx = `import classNames from 'classnames/bind';
import styles from './app.module.scss';
import { size } from './theme';
const cx = classNames.bind(styles);
export function App() {
  return <div className={cx(size)}>hi</div>;
}
`;
    writeFileSync(scssPath, scssContent, "utf8");
    writeFileSync(themePath, `export const size: 'small' = 'small';\n`, "utf8");
    writeFileSync(tsxPath, appTsx, "utf8");

    const referenceParams = (markerName: string) => ({
      ...textDocumentPositionParams({
        workspace: scssWorkspace,
        documentUri: scssUri,
        filePath: scssUri,
        markerName,
      }),
      context: { includeDeclaration: false },
    });

    client = createInProcessServer({ workspacePath: workspaceDir });
    await client.initialize();
    client.initialized();

    client.didOpen({
      textDocument: {
        uri: tsxUri,
        languageId: "typescriptreact",
        version: 1,
        text: appTsx,
      },
    });
    await client.waitForDiagnostics(tsxUri);

    const refsSmall = await client.references(referenceParams("small"));
    expect(refsSmall).not.toBeNull();
    expect(refsSmall!.some((loc) => loc.uri === tsxUri)).toBe(true);

    const refsLargeBefore = await client.references(referenceParams("large"));
    const hadLargeBefore =
      refsLargeBefore !== null && refsLargeBefore.some((loc) => loc.uri === tsxUri);
    expect(hadLargeBefore).toBe(false);

    writeFileSync(themePath, `export const size: 'large' = 'large';\n`, "utf8");
    client.didChangeWatchedFiles({
      changes: [{ uri: themeUri, type: FileChangeType.Changed }],
    });

    const refsLargeAfter = await client.references(referenceParams("large"));
    expect(refsLargeAfter).not.toBeNull();
    expect(refsLargeAfter!.some((loc) => loc.uri === tsxUri)).toBe(true);
  });

  it("unrelated source file save does not reschedule open docs", async () => {
    workspaceDir = realpathSync.native(mkdtempSync(path.join(os.tmpdir(), "omena-src-watch-")));
    const srcDir = path.join(workspaceDir, "src");
    mkdirSync(srcDir, { recursive: true });
    const tsxPath = path.join(srcDir, "App.tsx");
    const scssPath = path.join(srcDir, "app.module.scss");
    const tsxUri = pathToFileURL(tsxPath).toString();
    const unrelatedUri = pathToFileURL(path.join(srcDir, "unrelated.ts")).toString();

    const appTsx = `import classNames from 'classnames/bind';
import styles from './app.module.scss';
const cx = classNames.bind(styles);
export function App() {
  return <div className={cx('small')}>hi</div>;
}
`;
    writeFileSync(scssPath, ".small { color: red; }\n.large { color: blue; }\n", "utf8");
    writeFileSync(tsxPath, appTsx, "utf8");

    client = createInProcessServer({ workspacePath: workspaceDir });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: tsxUri,
        languageId: "typescriptreact",
        version: 1,
        text: appTsx,
      },
    });
    await client.waitForDiagnostics(tsxUri);

    client.didChangeWatchedFiles({
      changes: [{ uri: unrelatedUri, type: FileChangeType.Changed }],
    });
    await expect(client.waitForDiagnostics(tsxUri, 200)).rejects.toThrow(/timed out/u);
  });
});
