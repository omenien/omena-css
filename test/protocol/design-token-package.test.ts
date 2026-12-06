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

const UTILS_SCSS = `@forward "@design/tokens" as ds_*;`;
const PACKAGE_JSON = `{"name":"@design/tokens","sass":"src/index.scss"}`;
const TOKENS_INDEX_SCSS = `@forward "./colors";
@forward "./typography";
`;
const TOKENS_COLORS_SCSS = `$gray700: #767678;`;
const TOKENS_TYPOGRAPHY_SCSS = `@mixin typography16 {}`;
const TOKENS_VARIABLES_CSS = `:root { --color-gray-700: #767678; }`;

function writeDesignTokenWorkspace(workspacePath: string, buttonScss: string): string {
  const files: Record<string, string> = {
    "src/Button.module.scss": buttonScss,
    "src/_utils.scss": UTILS_SCSS,
    "node_modules/@design/tokens/package.json": PACKAGE_JSON,
    "node_modules/@design/tokens/src/index.scss": TOKENS_INDEX_SCSS,
    "node_modules/@design/tokens/src/_colors.scss": TOKENS_COLORS_SCSS,
    "node_modules/@design/tokens/src/_typography.scss": TOKENS_TYPOGRAPHY_SCSS,
    "node_modules/@design/tokens/variables.css": TOKENS_VARIABLES_CSS,
  };
  for (const [relativePath, content] of Object.entries(files)) {
    const absPath = path.join(workspacePath, relativePath);
    fs.mkdirSync(path.dirname(absPath), { recursive: true });
    fs.writeFileSync(absPath, content, "utf8");
  }
  return pathToFileURL(path.join(workspacePath, "src/Button.module.scss")).toString();
}

function positionParams(source: CmeWorkspace, uri: string, markerName: string) {
  return textDocumentPositionParams({
    workspace: source,
    documentUri: uri,
    filePath: uri,
    markerName,
  });
}

describe("design-token package protocol integration", () => {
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

  it("resolves package CSS variables and forwarded Sass tokens through LSP hover and definition", async () => {
    workspacePath = fs.realpathSync.native(
      fs.mkdtempSync(path.join(os.tmpdir(), "omena-design-tokens-")),
    );
    const buttonUri = pathToFileURL(path.join(workspacePath, "src/Button.module.scss")).toString();
    const refWorkspace = workspace({
      [buttonUri]: `@use "@design/tokens/variables.css";
@use "./utils" as *;

.title {
  color: var(--color-gray-/*at:customProperty*/700);
  border-color: $ds_g/*at:variable*/ray700;
  @include ds_t/*at:mixin*/ypography16;
}
`,
    });
    const refScss = refWorkspace.file(buttonUri).content;
    writeDesignTokenWorkspace(workspacePath, refScss);

    client = createInProcessServer({ workspacePath });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: buttonUri,
        languageId: "scss",
        version: 1,
        text: refScss,
      },
    });

    const varHover = await client.hover(positionParams(refWorkspace, buttonUri, "variable"));
    expect(varHover).not.toBeNull();
    expect((varHover!.contents as { value: string }).value).toContain("$gray700");
    expect((varHover!.contents as { value: string }).value).toContain("#767678");

    const varDef = await client.definition(positionParams(refWorkspace, buttonUri, "variable"));
    expect(varDef).not.toBeNull();
    expect((varDef as Array<{ uri: string }>)[0]!.uri).toMatch(
      /node_modules\/@design\/tokens\/src\/_colors\.scss$/u,
    );

    const mixinDef = await client.definition(positionParams(refWorkspace, buttonUri, "mixin"));
    expect(mixinDef).not.toBeNull();
    expect((mixinDef as Array<{ uri: string }>)[0]!.uri).toMatch(
      /node_modules\/@design\/tokens\/src\/_typography\.scss$/u,
    );
  });

  it("completes forwarded Sass tokens from a design-token package", async () => {
    workspacePath = fs.realpathSync.native(
      fs.mkdtempSync(path.join(os.tmpdir(), "omena-design-tokens-")),
    );
    const buttonUri = pathToFileURL(path.join(workspacePath, "src/Button.module.scss")).toString();
    const compWorkspace = workspace({
      [buttonUri]: `@use "@design/tokens/variables.css";
@use "./utils" as *;

.title {
  border-color: $ds_/*at:variable*/;
  @include ds_typo/*at:mixin*/;
}
`,
    });
    const compScss = compWorkspace.file(buttonUri).content;
    writeDesignTokenWorkspace(workspacePath, compScss);

    client = createInProcessServer({ workspacePath });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: buttonUri,
        languageId: "scss",
        version: 1,
        text: compScss,
      },
    });

    const varCompletion = await client.completion(
      positionParams(compWorkspace, buttonUri, "variable"),
    );
    const varItems = Array.isArray(varCompletion) ? varCompletion : (varCompletion?.items ?? []);
    expect(varItems.map((item) => item.label)).toContain("$ds_gray700");

    const mixinCompletion = await client.completion(
      positionParams(compWorkspace, buttonUri, "mixin"),
    );
    const mixinItems = Array.isArray(mixinCompletion)
      ? mixinCompletion
      : (mixinCompletion?.items ?? []);
    expect(mixinItems.map((item) => item.label)).toContain("ds_typography16");
  });

  it("does not emit missing-Sass-symbol diagnostics on resolved package tokens", async () => {
    workspacePath = fs.realpathSync.native(
      fs.mkdtempSync(path.join(os.tmpdir(), "omena-design-tokens-")),
    );
    const buttonUri = pathToFileURL(path.join(workspacePath, "src/Button.module.scss")).toString();
    const refScss = `@use "@design/tokens/variables.css";
@use "./utils" as *;

.title {
  color: var(--color-gray-700);
  border-color: $ds_gray700;
  @include ds_typography16;
}
`;
    writeDesignTokenWorkspace(workspacePath, refScss);

    client = createInProcessServer({ workspacePath });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: buttonUri,
        languageId: "scss",
        version: 1,
        text: refScss,
      },
    });

    const diagnostics = await client.waitForDiagnostics(buttonUri);
    const sassMissing = diagnostics.filter((d) =>
      String(d.code ?? "").includes("missingSassSymbol"),
    );
    expect(sassMissing).toEqual([]);
  });
});
