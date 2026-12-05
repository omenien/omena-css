import { test, expect } from "../_fixtures/protocol";

const UNKNOWN_DOCUMENT_POSITION = { line: 0, character: 0 };

test("returns capabilities including definitionProvider on initialize", async ({ makeClient }) => {
  const client = makeClient();
  const result = await client.initialize();
  expect(result.capabilities.definitionProvider).toBe(true);
  expect(result.capabilities.hoverProvider).toBe(true);
  expect(result.serverInfo?.name).toBe("omena-css-rust");
});

test("advertises completionProvider with every trigger character", async ({ makeClient }) => {
  const client = makeClient();
  const result = await client.initialize();
  const provider = result.capabilities.completionProvider;
  expect(provider).toBeDefined();
  expect(provider?.triggerCharacters).toEqual(["'", '"', "`", ",", ".", "$", "@", "-"]);
  expect(provider?.resolveProvider).toBe(false);
});

test("completes the initialize → initialized → shutdown handshake cleanly", async ({
  makeClient,
}) => {
  const client = makeClient();
  await client.initialize();
  client.initialized();
  await client.shutdown();
  client.exit();
});

test("shuts down cleanly after opening and closing workspace documents", async ({ makeClient }) => {
  const client = makeClient({
    readStyleFile: () => ".btn { color: red; }\n",
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: "file:///fake/workspace/src/Button.tsx",
      languageId: "typescriptreact",
      version: 1,
      text: `import styles from './Button.module.scss';\nexport const Button = () => <div className={styles.btn} />;\n`,
    },
  });
  await client.waitForDiagnostics("file:///fake/workspace/src/Button.tsx");
  client.didClose({
    textDocument: { uri: "file:///fake/workspace/src/Button.tsx" },
  });
  await client.shutdown();
  client.exit();
});

test("returns null for a definition request on an unknown document", async ({ makeClient }) => {
  const client = makeClient();
  const result = await client.definition({
    textDocument: { uri: "file:///never/opened.tsx" },
    position: UNKNOWN_DOCUMENT_POSITION,
  });
  expect(result).toBeNull();
});
