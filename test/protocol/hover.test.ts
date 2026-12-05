import { afterEach, describe, expect, it } from "vitest";
import { createInProcessServer, type LspTestClient } from "./_harness/in-process-server";
import {
  textDocumentPositionParams,
  workspace,
  type CmeWorkspace,
} from "../../packages/vitest-cme/src";

const BUTTON_TSX_URI = "file:///fake/workspace/src/Button.tsx";
const BUTTON_SCSS_URI = "file:///fake/workspace/src/Button.module.scss";
const STATUS_TSX_URI = "file:///fake/workspace/src/Status.tsx";
const STATE_CHIP_TSX_URI = "file:///fake/workspace/src/StateChip.tsx";
const BUTTON_CHIP_TSX_URI = "file:///fake/workspace/src/ButtonChip.tsx";

const BUTTON_TSX_WORKSPACE = workspace({
  [BUTTON_TSX_URI]: `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button() {
  return <div className={cx('indic/*|*/ator')}>hi</div>;
}
`,
});

const BUTTON_TSX = BUTTON_TSX_WORKSPACE.file(BUTTON_TSX_URI).content;

const BUTTON_SCSS_WORKSPACE = workspace({
  [BUTTON_SCSS_URI]: `
.in/*|*/dicator {
  color: red;
  font-weight: bold;
}
`,
});

const BUTTON_SCSS = BUTTON_SCSS_WORKSPACE.file(BUTTON_SCSS_URI).content;

const SASS_SYMBOL_WORKSPACE = workspace({
  [BUTTON_SCSS_URI]: `$gap: 1rem;
.button {
  color: $g/*|*/ap;
}
`,
});

const SASS_SYMBOL_SCSS = SASS_SYMBOL_WORKSPACE.file(BUTTON_SCSS_URI).content;

const FUNCTION_DYNAMIC_WORKSPACE = workspace({
  [STATUS_TSX_URI]: `import classNames from 'classnames/bind';
import styles from './Status.module.scss';
const cx = classNames.bind(styles);
type Status = 'idle' | 'busy' | 'error';
function resolveStatusClass(status: Status) {
  switch (status) {
    case 'idle':
      return 'state-idle';
    case 'busy':
      return 'state-busy';
    case 'error':
      return 'state-error';
    default:
      return 'state-idle';
  }
}
export function StatusChip(status: Status) {
  const derivedStatusClass = resolveStatusClass(status);
  return <div className={cx('chip', deri/*|*/vedStatusClass)}>hi</div>;
}
`,
});

const FUNCTION_DYNAMIC_TSX = FUNCTION_DYNAMIC_WORKSPACE.file(STATUS_TSX_URI).content;

const FUNCTION_DYNAMIC_SCSS = `
.chip { color: slategray; }
.state-idle { color: teal; }
.state-busy { color: orange; }
.state-error { color: crimson; }
`;

const SUFFIX_DYNAMIC_WORKSPACE = workspace({
  [STATE_CHIP_TSX_URI]: `import classNames from 'classnames/bind';
import styles from './StateChip.module.scss';
const cx = classNames.bind(styles);
type ChipVariant = 'idle' | 'busy' | 'error';
export function StateChip(variant: ChipVariant) {
  const derivedChipClass: \`\${ChipVariant}-chip\` = \`\${variant}-chip\`;
  return <div className={cx('chip', derive/*|*/dChipClass)}>hi</div>;
}
`,
});

const SUFFIX_DYNAMIC_TSX = SUFFIX_DYNAMIC_WORKSPACE.file(STATE_CHIP_TSX_URI).content;

const SUFFIX_DYNAMIC_SCSS = `
.chip { color: slategray; }
.idle-chip { color: teal; }
.busy-chip { color: orange; }
.error-chip { color: crimson; }
`;

const PREFIX_SUFFIX_DYNAMIC_WORKSPACE = workspace({
  [BUTTON_CHIP_TSX_URI]: `import classNames from 'classnames/bind';
import styles from './ButtonChip.module.scss';
const cx = classNames.bind(styles);
type ChipVariant = 'idle' | 'busy' | 'error';
export function ButtonChip(variant: ChipVariant) {
  const derivedChipClass = \`btn-\${variant}-chip\`;
  return <div className={cx('chip', derive/*|*/dChipClass)}>hi</div>;
}
`,
});

const PREFIX_SUFFIX_DYNAMIC_TSX = PREFIX_SUFFIX_DYNAMIC_WORKSPACE.file(BUTTON_CHIP_TSX_URI).content;

const PREFIX_SUFFIX_DYNAMIC_SCSS = `
.chip { color: slategray; }
.btn-idle-chip { color: teal; }
.btn-busy-chip { color: orange; }
.btn-error-chip { color: crimson; }
`;

function fixturePositionParams(source: CmeWorkspace, uri: string) {
  return textDocumentPositionParams({
    workspace: source,
    documentUri: uri,
    filePath: uri,
  });
}

describe("hover protocol / clsx", () => {
  let client: LspTestClient | null = null;
  afterEach(() => {
    client?.dispose();
    client = null;
  });

  const CLSX_TSX_WORKSPACE = workspace({
    [BUTTON_TSX_URI]: `import clsx from 'clsx';
import styles from './Button.module.scss';
export function Button() {
  return <div className={clsx(styles.indic/*|*/ator)}>hi</div>;
}
`,
  });

  const CLSX_TSX = CLSX_TSX_WORKSPACE.file(BUTTON_TSX_URI).content;

  it("returns a markdown Hover for styles.indicator inside clsx()", async () => {
    client = createInProcessServer({
      readStyleFile: () => BUTTON_SCSS,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: CLSX_TSX,
      },
    });
    const hover = await client.hover(fixturePositionParams(CLSX_TSX_WORKSPACE, BUTTON_TSX_URI));
    expect(hover).not.toBeNull();
    expect(hover!.contents).toMatchObject({ kind: "markdown" });
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("indicator");
    expect(value).toContain("color: red;");
  });

  it("keeps real style hover when a template literal contains a resolvable fake import", async () => {
    const poisonedWorkspace = workspace({
      [BUTTON_TSX_URI]: `import styles from './Button.module.scss';
const example = \`import styles from './AFake.module.scss';\`;
export function Button() {
  return <div className={styles.indic/*|*/ator}>{example}</div>;
}
`,
    });
    client = createInProcessServer({
      readStyleFile: (filePath) =>
        filePath.endsWith("Button.module.scss") ? BUTTON_SCSS : ".indicator { color: hotpink; }",
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: poisonedWorkspace.file(BUTTON_TSX_URI).content,
      },
    });

    const hover = await client.hover(fixturePositionParams(poisonedWorkspace, BUTTON_TSX_URI));
    expect(hover).not.toBeNull();
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("color: red;");
    expect(value).not.toContain("hotpink");
  });
});

describe("hover protocol", () => {
  let client: LspTestClient | null = null;

  afterEach(() => {
    client?.dispose();
    client = null;
  });

  it("returns a markdown Hover for cx('indicator')", async () => {
    client = createInProcessServer({
      readStyleFile: () => BUTTON_SCSS,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: BUTTON_TSX,
      },
    });
    const hover = await client.hover(fixturePositionParams(BUTTON_TSX_WORKSPACE, BUTTON_TSX_URI));
    expect(hover).not.toBeNull();
    expect(hover!.contents).toMatchObject({ kind: "markdown" });
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("indicator");
    expect(value).toContain("color: red;");
  });

  it("returns a hover for same-file helper derived class candidates", async () => {
    client = createInProcessServer({
      readStyleFile: (path) => (path.endsWith("Status.module.scss") ? FUNCTION_DYNAMIC_SCSS : null),
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: STATUS_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: FUNCTION_DYNAMIC_TSX,
      },
    });
    const hover = await client.hover(
      fixturePositionParams(FUNCTION_DYNAMIC_WORKSPACE, STATUS_TSX_URI),
    );
    expect(hover).not.toBeNull();
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("state-idle");
    expect(value).toContain("state-busy");
    expect(value).toContain("state-error");
  });

  it("returns a hover for suffix-constrained derived class candidates", async () => {
    client = createInProcessServer({
      readStyleFile: (path) =>
        path.endsWith("StateChip.module.scss") ? SUFFIX_DYNAMIC_SCSS : null,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: STATE_CHIP_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: SUFFIX_DYNAMIC_TSX,
      },
    });
    const hover = await client.hover(
      fixturePositionParams(SUFFIX_DYNAMIC_WORKSPACE, STATE_CHIP_TSX_URI),
    );
    expect(hover).not.toBeNull();
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("idle-chip");
    expect(value).toContain("busy-chip");
    expect(value).toContain("error-chip");
  });

  it("returns a hover for prefix-suffix constrained derived class candidates", async () => {
    client = createInProcessServer({
      readStyleFile: (path) =>
        path.endsWith("ButtonChip.module.scss") ? PREFIX_SUFFIX_DYNAMIC_SCSS : null,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_CHIP_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: PREFIX_SUFFIX_DYNAMIC_TSX,
      },
    });
    const hover = await client.hover(
      fixturePositionParams(PREFIX_SUFFIX_DYNAMIC_WORKSPACE, BUTTON_CHIP_TSX_URI),
    );
    expect(hover).not.toBeNull();
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("btn-idle-chip");
    expect(value).toContain("btn-busy-chip");
    expect(value).toContain("btn-error-chip");
  });

  it("returns a selector hover for SCSS declarations", async () => {
    client = createInProcessServer({
      readStyleFile: (path) => (path.endsWith("Button.module.scss") ? BUTTON_SCSS : null),
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: BUTTON_TSX,
      },
    });
    client.didOpen({
      textDocument: {
        uri: BUTTON_SCSS_URI,
        languageId: "scss",
        version: 1,
        text: BUTTON_SCSS,
      },
    });
    await client.waitForDiagnostics(BUTTON_TSX_URI);

    const hover = await client.hover(fixturePositionParams(BUTTON_SCSS_WORKSPACE, BUTTON_SCSS_URI));
    expect(hover).not.toBeNull();
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("`.indicator`");
    expect(value).toContain("color: red;");
  });

  it("returns null on unknown class", async () => {
    const unknownWorkspace = workspace({
      [BUTTON_TSX_URI]: `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button() {
  return <div className={cx('no/*|*/pe')}>hi</div>;
}
`,
    });
    client = createInProcessServer({
      readStyleFile: () => BUTTON_SCSS,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: unknownWorkspace.file(BUTTON_TSX_URI).content,
      },
    });
    const hover = await client.hover(fixturePositionParams(unknownWorkspace, BUTTON_TSX_URI));
    expect(hover).toBeNull();
  });

  it("returns a Sass symbol hover for same-file references", async () => {
    client = createInProcessServer({
      readStyleFile: (path) => (path.endsWith("Button.module.scss") ? SASS_SYMBOL_SCSS : null),
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_SCSS_URI,
        languageId: "scss",
        version: 1,
        text: SASS_SYMBOL_SCSS,
      },
    });

    const hover = await client.hover(fixturePositionParams(SASS_SYMBOL_WORKSPACE, BUTTON_SCSS_URI));
    expect(hover).not.toBeNull();
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("`$gap`");
  });

  it("includes dynamic candidates for a flow-resolved symbol ref", async () => {
    const flowWorkspace = workspace({
      [BUTTON_TSX_URI]: `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button(enabled: boolean) {
  const size = enabled ? 'indicator' : 'active';
  return <div className={cx(s/*|*/ize)}>hi</div>;
}
`,
    });
    const FLOW_TSX = flowWorkspace.file(BUTTON_TSX_URI).content;
    client = createInProcessServer({
      readStyleFile: (path) =>
        path.endsWith("Button.module.scss") ? `${BUTTON_SCSS}\n.active { color: blue; }\n` : null,
    });
    await client.initialize();
    client.initialized();
    client.didOpen({
      textDocument: {
        uri: BUTTON_TSX_URI,
        languageId: "typescriptreact",
        version: 1,
        text: FLOW_TSX,
      },
    });
    const hover = await client.hover(fixturePositionParams(flowWorkspace, BUTTON_TSX_URI));
    expect(hover).not.toBeNull();
    const value = (hover!.contents as { value: string }).value;
    expect(value).toContain("indicator");
    expect(value).toContain("active");
  });
});
