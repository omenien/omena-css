import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { pathToFileURL } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";
import {
  textDocumentPositionParams,
  workspace,
  type CmeWorkspace,
} from "../../packages/vitest-cme/src";

const PACKAGE_VARIABLES_SCSS = `$gray200: #eeeeef;
$gray600: #767678;
`;

const PACKAGE_TYPOGRAPHY_SCSS = `@mixin typography14 {}`;

function writeWorkspaceFiles(workspacePath: string, files: Readonly<Record<string, string>>): void {
  for (const [relativePath, content] of Object.entries(files)) {
    const absPath = path.join(workspacePath, relativePath);
    fs.mkdirSync(path.dirname(absPath), { recursive: true });
    fs.writeFileSync(absPath, content, "utf8");
  }
}

function positionParams(
  source: CmeWorkspace,
  documentUri: string,
  markerName?: string,
): {
  readonly textDocument: { readonly uri: string };
  readonly position: { readonly line: number; readonly character: number };
} {
  return textDocumentPositionParams({
    workspace: source,
    documentUri,
    filePath: documentUri,
    ...(markerName === undefined ? {} : { markerName }),
  });
}

describe("SCSS path alias token protocol integration", () => {
  let client: LspTestClient | null = null;
  let workspacePath: string | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
    if (workspacePath) {
      fs.rmSync(workspacePath, { recursive: true, force: true });
      workspacePath = null;
    }
  });

  it("keeps @use path-alias modules indexed and resolves forwarded package tokens", async () => {
    workspacePath = fs.realpathSync.native(
      fs.mkdtempSync(path.join(os.tmpdir(), "cme-scss-use-alias-")),
    );
    const componentScssUri = pathToFileURL(
      path.join(workspacePath, "src/components/ItemList.module.scss"),
    ).toString();
    const componentTsxUri = pathToFileURL(
      path.join(workspacePath, "src/components/ItemList.tsx"),
    ).toString();

    const useAliasWorkspace = workspace({
      [componentScssUri]: `@use "$/scss/utils" as *;

.font14 { @include ds_typography14; }
.gray600 { color: $ds_gray600; }
.item { position: relative; }
`,
      [componentTsxUri]: `import classNames from 'classnames/bind';
import styles from './ItemList.module.scss';
const cx = classNames.bind(styles);
export function ItemList() {
  return <li className={cx('it/*|*/em')}>item</li>;
}
`,
    });
    const scss = useAliasWorkspace.file(componentScssUri).content;
    const tsx = useAliasWorkspace.file(componentTsxUri).content;

    writeWorkspaceFiles(workspacePath, {
      "tsconfig.json": JSON.stringify(
        { compilerOptions: { baseUrl: ".", paths: { "$/*": ["./*"] } } },
        null,
        2,
      ),
      "src/components/ItemList.module.scss": scss,
      "src/components/ItemList.tsx": tsx,
      "scss/_utils.scss": `@forward "@my-design-system/foundation/scss/variables" as ds_*;
@forward "@my-design-system/foundation/scss/typography" as ds_*;
`,
      "node_modules/@my-design-system/foundation/scss/_variables.scss": PACKAGE_VARIABLES_SCSS,
      "node_modules/@my-design-system/foundation/scss/_typography.scss": PACKAGE_TYPOGRAPHY_SCSS,
    });

    client = createInProcessServer({ workspacePath });
    await client.initialize();
    client.initialized();

    client.didOpen({
      textDocument: {
        uri: componentTsxUri,
        languageId: "typescriptreact",
        version: 1,
        text: tsx,
      },
    });
    expect(await client.waitForDiagnostics(componentTsxUri)).toEqual([]);

    const definition = await client.definition(positionParams(useAliasWorkspace, componentTsxUri));
    expect(definition).not.toBeNull();
    expect((definition as Array<{ uri: string }>)[0]!.uri).toBe(componentScssUri);
  });

  it("resolves legacy @import path-alias forwards to package token definitions", async () => {
    workspacePath = fs.realpathSync.native(
      fs.mkdtempSync(path.join(os.tmpdir(), "cme-scss-import-alias-")),
    );
    const componentScssUri = pathToFileURL(
      path.join(workspacePath, "src/components/ItemList.module.scss"),
    ).toString();
    const importAliasWorkspace = workspace({
      [componentScssUri]: `@import "$shared/utils";

.article {
  border: 1px solid $ds_g/*at:gray200*/ray200;
  color: $ds_g/*at:gray600*/ray600;
}
`,
    });
    const scss = importAliasWorkspace.file(componentScssUri).content;

    writeWorkspaceFiles(workspacePath, {
      "tsconfig.json": JSON.stringify(
        { compilerOptions: { baseUrl: ".", paths: { "$shared/*": ["./shared/*"] } } },
        null,
        2,
      ),
      "src/components/ItemList.module.scss": scss,
      "shared/_utils.scss": `@forward "@my-design-system/foundation/scss/variables" as ds_*;
`,
      "node_modules/@my-design-system/foundation/scss/_variables.scss": PACKAGE_VARIABLES_SCSS,
    });

    client = createInProcessServer({ workspacePath });
    await client.initialize();
    client.initialized();

    client.didOpen({
      textDocument: {
        uri: componentScssUri,
        languageId: "scss",
        version: 1,
        text: scss,
      },
    });

    const gray200Def = await client.definition(
      positionParams(importAliasWorkspace, componentScssUri, "gray200"),
    );
    expect(gray200Def).not.toBeNull();
    expect((gray200Def as Array<{ uri: string }>)[0]!.uri).toMatch(
      /node_modules\/@my-design-system\/foundation\/scss\/_variables\.scss$/u,
    );

    const gray600Def = await client.definition(
      positionParams(importAliasWorkspace, componentScssUri, "gray600"),
    );
    expect(gray600Def).not.toBeNull();
    expect((gray600Def as Array<{ uri: string }>)[0]!.uri).toMatch(
      /node_modules\/@my-design-system\/foundation\/scss\/_variables\.scss$/u,
    );
  });
});
