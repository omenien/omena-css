import { afterEach, describe, expect, it } from "vitest";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";

const BUTTON_SCSS = `.btn { color: red; }
.other { color: blue; }
`;

const APP_TSX = `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function App() {
  return <div className={cx('btn')}>hi</div>;
}
`;

const OTHER_TSX = `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Other() {
  return <div className={cx('other')}>hi</div>;
}
`;

describe("document close forgets semantic reference contributions", () => {
  let client: LspTestClient | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
  });

  it("closing a TSX file drops its semantic reference sites so SCSS unused-check re-flags the selector", async () => {
    client = createInProcessServer({
      readStyleFile: () => BUTTON_SCSS,
    });
    await client.initialize();
    client.initialized();

    const SCSS_URI = "file:///fake/workspace/src/Button.module.scss";
    const TSX_URI = "file:///fake/workspace/src/App.tsx";
    const OTHER_TSX_URI = "file:///fake/workspace/src/Other.tsx";

    client.didOpen({
      textDocument: {
        uri: OTHER_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: OTHER_TSX,
      },
    });
    await client.waitForDiagnostics(OTHER_TSX_URI);

    client.didOpen({
      textDocument: { uri: TSX_URI, languageId: "typescriptreact", version: 1, text: APP_TSX },
    });
    await client.waitForDiagnostics(TSX_URI);

    client.didOpen({
      textDocument: { uri: SCSS_URI, languageId: "scss", version: 1, text: BUTTON_SCSS },
    });
    const scssWhileTsxOpen = await client.waitForDiagnostics(SCSS_URI);
    expect(scssWhileTsxOpen.find((d) => d.message.includes("'.btn'"))).toBeUndefined();

    client.didClose({ textDocument: { uri: TSX_URI } });

    client.didChange({
      textDocument: { uri: SCSS_URI, version: 2 },
      contentChanges: [{ text: `${BUTTON_SCSS}\n` }],
    });
    const scssAfterClose = await client.waitForDiagnostics(SCSS_URI);
    expect(scssAfterClose.find((d) => d.message.includes("'.btn'"))).toBeDefined();
  });
});
