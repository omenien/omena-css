import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  lstatSync,
  readFileSync,
  realpathSync,
  unlinkSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";

export interface DigestPinnedWriterInput {
  readonly repoRoot: string;
  readonly command: readonly string[];
  readonly inputPaths: readonly string[];
  readonly outputPaths: readonly string[];
  /**
   * Remove every declared output before invocation and require the writer to
   * reproduce the exact committed bytes. This distinguishes a real writer
   * recipe from a successful command that merely leaves old evidence in place.
   */
  readonly requireFreshReproduction?: boolean;
  readonly freshReproductionExemptOutputPaths?: readonly string[];
  readonly onStartedForTest?: () => void | Promise<void>;
}

export interface DigestPinnedWriterResult {
  readonly command: readonly string[];
  readonly outputPaths: readonly string[];
  readonly exitCode: number;
}

export function resolveEvidenceWriterCommand(
  command: readonly string[],
  requiredEnvironmentKeys: readonly string[],
  environment: NodeJS.ProcessEnv = process.env,
): readonly string[] {
  const declaredEnvironmentKeys = new Set(requiredEnvironmentKeys);
  const missingEnvironmentKeys = [...declaredEnvironmentKeys]
    .filter((environmentKey) => !environment[environmentKey])
    .toSorted();
  if (missingEnvironmentKeys.length > 0) {
    throw new Error(
      `evidence writer NOT-PREVIEWABLE external inputs are absent: ${missingEnvironmentKeys.join(", ")}`,
    );
  }
  return command.map((word) =>
    word.replace(/\$\{([A-Z0-9_]+)\}/gu, (_match, environmentKey: string) => {
      if (!declaredEnvironmentKeys.has(environmentKey)) {
        throw new Error(
          `evidence writer command references undeclared environment key ${environmentKey}`,
        );
      }
      const value = environment[environmentKey];
      if (value === undefined) {
        throw new Error(
          `evidence writer command environment key became unavailable ${environmentKey}`,
        );
      }
      return value;
    }),
  );
}

export async function runDigestPinnedWriter(
  input: DigestPinnedWriterInput,
): Promise<DigestPinnedWriterResult> {
  const [executable, ...args] = input.command;
  if (!executable) throw new Error("evidence writer command is empty");
  const inputsBefore = digestPaths(input.repoRoot, input.inputPaths);
  const outputsBefore = snapshotOutputs(input.repoRoot, input.outputPaths);
  const exemptOutputPaths = new Set(input.freshReproductionExemptOutputPaths ?? []);
  const undeclaredExemption = [...exemptOutputPaths].find(
    (outputPath) => !input.outputPaths.includes(outputPath),
  );
  if (undeclaredExemption) {
    throw new Error(
      `fresh evidence reproduction exemption is not a declared output: ${undeclaredExemption}`,
    );
  }
  if (input.requireFreshReproduction) {
    const absentBaseline = outputsBefore.find((snapshot) => snapshot.bytes === null);
    if (absentBaseline) {
      throw new Error(
        `fresh evidence reproduction requires committed baseline bytes: ${absentBaseline.outputPath}`,
      );
    }
    for (const snapshot of outputsBefore) {
      if (exemptOutputPaths.has(snapshot.outputPath)) continue;
      const absolutePath = path.join(input.repoRoot, snapshot.outputPath);
      if (existsSync(absolutePath)) unlinkSync(absolutePath);
    }
  }
  const child = spawn(executable, args, {
    cwd: input.repoRoot,
    env: process.env,
    shell: false,
    stdio: "inherit",
  });
  await input.onStartedForTest?.();
  let exitCode: number;
  try {
    exitCode = await new Promise<number>((resolve, reject) => {
      child.once("error", reject);
      child.once("close", (code) => resolve(code ?? 1));
    });
  } catch (error) {
    restoreOutputs(input.repoRoot, outputsBefore);
    throw error;
  }
  if (exitCode !== 0) {
    restoreOutputs(input.repoRoot, outputsBefore);
    throw new Error(`evidence writer exited ${exitCode}: ${input.command.join(" ")}`);
  }
  const inputsAfter = digestPaths(input.repoRoot, input.inputPaths);
  const changedInput = [...inputsBefore].find(
    ([inputPath, digest]) => inputsAfter.get(inputPath) !== digest,
  );
  if (changedInput) {
    restoreOutputs(input.repoRoot, outputsBefore);
    throw new Error(
      `evidence writer concurrent-skew: input changed before post-exit acceptance: ${changedInput[0]}`,
    );
  }
  const missingOutput = [...new Set(input.outputPaths)].find(
    (outputPath) => !existsSync(path.join(input.repoRoot, outputPath)),
  );
  if (missingOutput) {
    restoreOutputs(input.repoRoot, outputsBefore);
    throw new Error(
      `evidence writer successful no-op: declared output was not reproduced: ${missingOutput}`,
    );
  }
  if (input.requireFreshReproduction || exemptOutputPaths.size > 0) {
    const divergentOutput = outputsBefore.find(
      (snapshot) =>
        snapshot.bytes !== null &&
        !readFileSync(path.join(input.repoRoot, snapshot.outputPath)).equals(snapshot.bytes),
    );
    if (divergentOutput) {
      restoreOutputs(input.repoRoot, outputsBefore);
      throw new Error(
        `evidence writer fresh reproduction diverged from committed bytes: ${divergentOutput.outputPath}`,
      );
    }
  }
  return { command: [...input.command], outputPaths: [...input.outputPaths], exitCode };
}

function digestPaths(repoRoot: string, paths: readonly string[]): ReadonlyMap<string, string> {
  return new Map(
    [...new Set(paths)].toSorted().map((inputPath) => {
      const absolutePath = path.join(repoRoot, inputPath);
      const digest = existsSync(absolutePath)
        ? createHash("sha256").update(readFileSync(absolutePath)).digest("hex")
        : "ABSENT";
      return [inputPath, digest] as const;
    }),
  );
}

interface OutputSnapshot {
  readonly outputPath: string;
  readonly bytes: Buffer | null;
}

function snapshotOutputs(repoRoot: string, paths: readonly string[]): readonly OutputSnapshot[] {
  return [...new Set(paths)].map((outputPath) => {
    const absolutePath = path.join(repoRoot, outputPath);
    return {
      outputPath,
      bytes: existsSync(absolutePath) ? readFileSync(absolutePath) : null,
    };
  });
}

function restoreOutputs(repoRoot: string, snapshots: readonly OutputSnapshot[]): void {
  for (const snapshot of snapshots) {
    const absolutePath = path.join(repoRoot, snapshot.outputPath);
    if (snapshot.bytes === null) {
      if (existsSync(absolutePath)) unlinkSync(absolutePath);
    } else {
      writeOutput(repoRoot, snapshot.outputPath, snapshot.bytes);
    }
  }
}

// Fixture staging, mutation replay, and restoring a snapshot share one write boundary.
// Keep the lexical root for macOS /var aliases. Check every existing child against
// the real root before writing. Callers own the private directory for its lifetime.
export function scopedOutputWriter(root: string, options: { createOnly?: boolean } = {}) {
  const base = path.resolve(root);
  const actual = realpathSync(base);
  const identity = lstatSync(actual, { bigint: true });
  if (!identity.isDirectory()) throw new Error("expected a directory for staged outputs");
  return (file: string, content: string | Buffer) => {
    const current = lstatSync(actual, { bigint: true });
    if (
      current.ino !== identity.ino ||
      current.dev !== identity.dev ||
      !current.isDirectory() ||
      realpathSync(base) !== actual
    ) {
      throw new Error("staging directory changed during the run");
    }
    const relative = path.relative(base, path.resolve(base, file));
    writeOutput(actual, relative, content, options.createOnly);
  };
}

function writeOutput(
  root: string,
  relative: string,
  content: string | Buffer,
  createOnly = false,
): void {
  if (!relative || path.isAbsolute(relative) || relative.split(path.sep).includes("..")) {
    throw new Error("output escaped its staging root: " + relative);
  }
  const base = realpathSync(root);
  const absolutePath = path.resolve(base, relative);
  let parent = path.dirname(absolutePath);
  while (parent !== base) {
    if (!parent.startsWith(base + path.sep) || lstatSync(parent).isSymbolicLink()) {
      throw new Error("linked output parent: " + parent);
    }
    parent = path.dirname(parent);
  }
  const previous = lstatSync(absolutePath, { throwIfNoEntry: false });
  if (previous && (!previous.isFile() || previous.nlink !== 1)) {
    throw new Error("refusing linked or special output: " + absolutePath);
  }
  writeFileSync(absolutePath, content, { flag: createOnly ? "wx" : "w" });
}
