import { expect, test } from "../_fixtures/protocol";
import { textDocumentPositionParams, workspace } from "../../packages/vitest-cme/src";

const SCSS_URI = "file:///fake/workspace/src/Button.module.scss";

interface ReferenceFixture {
  readonly content: string;
  readonly positionParams: {
    readonly textDocument: { readonly uri: string };
    readonly position: { readonly line: number; readonly character: number };
  };
}

function fixture(filePath: string, content: string): ReferenceFixture {
  const source = workspace({ [filePath]: content });
  return {
    content: source.file(filePath).content,
    positionParams: textDocumentPositionParams({
      workspace: source,
      documentUri: filePath,
      filePath,
    }),
  };
}

function referenceParams(
  target: ReferenceFixture,
  includeDeclaration: boolean,
): ReferenceFixture["positionParams"] & {
  readonly context: { readonly includeDeclaration: boolean };
} {
  return {
    ...target.positionParams,
    context: { includeDeclaration },
  };
}

test("references protocol returns TSX sites for cx('indicator')", async ({ makeClient }) => {
  const tsxUri = "file:///fake/workspace/src/Button.tsx";
  const tsx = `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button() {
  return <div className={cx('indicator')}>hi</div>;
}
`;
  const scssFixture = fixture(
    SCSS_URI,
    `.i/*|*/ndicator { color: red; }\n.other { color: blue; }\n`,
  );
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("Button.module.scss") ? scss : null),
    typeResolver: undefined,
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: tsxUri,
      languageId: "typescriptreact",
      version: 1,
      text: tsx,
    },
  });
  await client.waitForDiagnostics(tsxUri);

  const result = await client.references(referenceParams(scssFixture, false));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(1);
  expect(result![0]!.uri).toBe(tsxUri);
  expect(result![0]!.range.start.line).toBe(4);
});

test("references protocol returns TSX sites from a TSX cursor on cx('indicator')", async ({
  makeClient,
}) => {
  const tsxUri = "file:///fake/workspace/src/Button.tsx";
  const tsxFixture = fixture(
    tsxUri,
    `import classNames from 'classnames/bind';
import styles from './Button.module.scss';
const cx = classNames.bind(styles);
export function Button() {
  return <div className={cx('indi/*|*/cator')}>hi</div>;
}
`,
  );
  const tsx = tsxFixture.content;
  const scss = `.indicator { color: red; }\n.other { color: blue; }\n`;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("Button.module.scss") ? scss : null),
    typeResolver: undefined,
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: tsxUri,
      languageId: "typescriptreact",
      version: 1,
      text: tsx,
    },
  });
  await client.waitForDiagnostics(tsxUri);

  const result = await client.references(referenceParams(tsxFixture, false));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(1);
  expect(result![0]!.uri).toBe(tsxUri);
  expect(result![0]!.range.start.line).toBe(4);
});

test("references protocol returns TSX sites for clsx(styles.indicator)", async ({ makeClient }) => {
  const tsxUri = "file:///fake/workspace/src/ClsxButton.tsx";
  const tsx = `import clsx from 'clsx';
import styles from './Button.module.scss';
export function Button() {
  return <div className={clsx(styles.indicator)}>hi</div>;
}
`;
  const scssFixture = fixture(SCSS_URI, `.i/*|*/ndicator { color: red; }\n`);
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("Button.module.scss") ? scss : null),
    typeResolver: undefined,
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: tsxUri,
      languageId: "typescriptreact",
      version: 1,
      text: tsx,
    },
  });
  await client.waitForDiagnostics(tsxUri);

  const result = await client.references(referenceParams(scssFixture, false));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(1);
  expect(result![0]!.uri).toBe(tsxUri);
  expect(result![0]!.range.start.line).toBe(3);
});

test("references protocol returns TSX sites for bracket-access styles['btn-primary']", async ({
  makeClient,
}) => {
  const tsxUri = "file:///fake/workspace/src/StyleAccessButton.tsx";
  const tsx = `import styles from './Button.module.scss';
export function Button() {
  return <div className={styles['btn-primary']}>hi</div>;
}
`;
  const scssFixture = fixture(
    SCSS_URI,
    `.b/*|*/tn-primary { color: red; }\n.note { color: slateblue; }\n`,
  );
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("Button.module.scss") ? scss : null),
    typeResolver: undefined,
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: tsxUri,
      languageId: "typescriptreact",
      version: 1,
      text: tsx,
    },
  });
  await client.waitForDiagnostics(tsxUri);

  const result = await client.references(referenceParams(scssFixture, false));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(1);
  expect(result![0]!.uri).toBe(tsxUri);
  expect(result![0]!.range.start.line).toBe(2);
});

test("references protocol returns TSX sites for locally reassigned cx(variable)", async ({
  makeClient,
}) => {
  const tsxUri = "file:///fake/workspace/src/Sized.tsx";
  const tsx = `import classNames from 'classnames/bind';
import styles from './Sized.module.scss';
const cx = classNames.bind(styles);
export function Sized(flag: boolean) {
  let size = 'sm';
  if (flag) {
    size = 'lg';
  }
  return <div className={cx(size)}>hi</div>;
}
`;
  const scssUri = "file:///fake/workspace/src/Sized.module.scss";
  const scssFixture = fixture(scssUri, `.s/*|*/m { font-size: 12px; }\n.lg { font-size: 20px; }\n`);
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("Sized.module.scss") ? scss : null),
    typeResolver: undefined,
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: tsxUri,
      languageId: "typescriptreact",
      version: 1,
      text: tsx,
    },
  });
  await client.waitForDiagnostics(tsxUri);

  const result = await client.references(referenceParams(scssFixture, false));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(1);
  expect(result![0]!.uri).toBe(tsxUri);
  expect(result![0]!.range.start.line).toBe(8);
});

test("references protocol returns helper-derived TSX sites for finite same-file call results", async ({
  makeClient,
}) => {
  const tsxUri = "file:///fake/workspace/src/Status.tsx";
  const scssUri = "file:///fake/workspace/src/Status.module.scss";
  const tsx = `import classNames from 'classnames/bind';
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
  return <div className={cx('chip', derivedStatusClass)}>hi</div>;
}
`;
  const scssFixture = fixture(
    scssUri,
    `.chip { color: slategray; }\n.st/*|*/ate-idle { color: teal; }\n.state-busy { color: orange; }\n.state-error { color: crimson; }\n`,
  );
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("Status.module.scss") ? scss : null),
    typeResolver: undefined,
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: tsxUri,
      languageId: "typescriptreact",
      version: 1,
      text: tsx,
    },
  });
  await client.waitForDiagnostics(tsxUri);

  const result = await client.references(referenceParams(scssFixture, false));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(1);
  expect(result![0]!.uri).toBe(tsxUri);
  expect(result![0]!.range.start.line).toBe(18);
});

test("references protocol returns suffix-derived TSX sites for unknown-left concatenation", async ({
  makeClient,
}) => {
  const tsxUri = "file:///fake/workspace/src/StateChip.tsx";
  const scssUri = "file:///fake/workspace/src/StateChip.module.scss";
  const tsx = `import classNames from 'classnames/bind';
import styles from './StateChip.module.scss';
const cx = classNames.bind(styles);
type ChipVariant = 'idle' | 'busy' | 'error';
export function StateChip(variant: ChipVariant) {
  const derivedChipClass: \`\${ChipVariant}-chip\` = \`\${variant}-chip\`;
  return <div className={cx('chip', derivedChipClass)}>hi</div>;
}
`;
  const scssFixture = fixture(
    scssUri,
    `.chip { color: slategray; }\n.id/*|*/le-chip { color: teal; }\n.busy-chip { color: orange; }\n.error-chip { color: crimson; }\n`,
  );
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("StateChip.module.scss") ? scss : null),
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: tsxUri,
      languageId: "typescriptreact",
      version: 1,
      text: tsx,
    },
  });
  await client.waitForDiagnostics(tsxUri);

  const result = await client.references(referenceParams(scssFixture, false));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(1);
  expect(result![0]!.uri).toBe(tsxUri);
  expect(result![0]!.range.start.line).toBe(6);
});

test("references protocol returns prefix-suffix-derived TSX sites for known-edge concatenation", async ({
  makeClient,
}) => {
  const tsxUri = "file:///fake/workspace/src/ButtonChip.tsx";
  const scssUri = "file:///fake/workspace/src/ButtonChip.module.scss";
  const tsx = `import classNames from 'classnames/bind';
import styles from './ButtonChip.module.scss';
const cx = classNames.bind(styles);
export function ButtonChip(variant: string) {
  const derivedChipClass = 'btn-' + variant + '-chip';
  return <div className={cx('chip', derivedChipClass)}>hi</div>;
}
`;
  const scssFixture = fixture(
    scssUri,
    `.chip { color: slategray; }\n.btn-i/*|*/dle-chip { color: teal; }\n.btn-busy-chip { color: orange; }\n.btn-error-chip { color: crimson; }\n`,
  );
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("ButtonChip.module.scss") ? scss : null),
    typeResolver: undefined,
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: tsxUri,
      languageId: "typescriptreact",
      version: 1,
      text: tsx,
    },
  });
  await client.waitForDiagnostics(tsxUri);

  const result = await client.references(referenceParams(scssFixture, false));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(1);
  expect(result![0]!.uri).toBe(tsxUri);
  expect(result![0]!.range.start.line).toBe(5);
});

test("references protocol returns same-file Sass symbol references", async ({ makeClient }) => {
  const scssUri = "file:///fake/workspace/src/Button.module.scss";
  const scssFixture = fixture(
    scssUri,
    `$/*|*/gap: 1rem;
.button {
  color: $gap;
  margin: $gap;
}
`,
  );
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("Button.module.scss") ? scss : null),
    typeResolver: undefined,
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: scssUri,
      languageId: "scss",
      version: 1,
      text: scss,
    },
  });

  const result = await client.references(referenceParams(scssFixture, true));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(3);
  expect(result!.every((location) => location.uri === scssUri)).toBe(true);
  expect(result!.map((location) => location.range.start.line)).toEqual([0, 2, 3]);
});

test("references protocol returns custom property declaration and usage references", async ({
  makeClient,
}) => {
  const scssUri = "file:///fake/workspace/src/Button.module.scss";
  const scssFixture = fixture(
    scssUri,
    `:root {
  --brand: #ff3355;
}

.button {
  color: var(--b/*|*/rand);
}
`,
  );
  const scss = scssFixture.content;

  const client = makeClient({
    readStyleFile: (path) => (path.endsWith("Button.module.scss") ? scss : null),
  });

  await client.initialize();
  client.initialized();
  client.didOpen({
    textDocument: {
      uri: scssUri,
      languageId: "scss",
      version: 1,
      text: scss,
    },
  });

  const result = await client.references(referenceParams(scssFixture, true));

  expect(result).not.toBeNull();
  expect(result).toHaveLength(2);
  expect(result!.every((location) => location.uri === scssUri)).toBe(true);
  expect(result!.map((location) => location.range.start.line)).toEqual([1, 5]);
});
