import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  lstatSync,
  mkdirSync,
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
  }
  const identity = rootIdentity(input.repoRoot);
  try {
    if (input.requireFreshReproduction) {
      for (const snapshot of outputsBefore) {
        if (exemptOutputPaths.has(snapshot.outputPath)) continue;
        unlinkSync(outputFile(identity.root, snapshot.outputPath));
      }
    }
    const child = spawn(executable, args, {
      cwd: identity.root,
      env: process.env,
      shell: false,
      stdio: "inherit",
    });
    const exited = new Promise<number>((resolve, reject) => {
      child.once("error", reject);
      child.once("close", (code) => resolve(code ?? 1));
    });
    const [status, hook] = await Promise.allSettled([
      exited,
      Promise.resolve().then(input.onStartedForTest),
    ]);
    if (status.status === "rejected") throw status.reason;
    if (hook.status === "rejected") throw hook.reason;
    const exitCode = status.value;
    if (exitCode !== 0)
      throw new Error(`evidence writer exited ${exitCode}: ${input.command.join(" ")}`);
    identity.verify();
    const inputsAfter = digestPaths(input.repoRoot, input.inputPaths);
    const changedInput = [...inputsBefore].find(
      ([file, digest]) => inputsAfter.get(file) !== digest,
    );
    if (changedInput)
      throw new Error(
        `evidence writer concurrent-skew: input changed before post-exit acceptance: ${changedInput[0]}`,
      );
    for (const { outputPath, bytes } of outputsBefore) {
      const file = outputFile(identity.root, outputPath);
      if (!existsSync(file))
        throw new Error(
          `evidence writer successful no-op: declared output was not reproduced: ${outputPath}`,
        );
      if (
        (input.requireFreshReproduction || exemptOutputPaths.size > 0) &&
        bytes !== null &&
        !readFileSync(file).equals(bytes)
      ) {
        throw new Error(
          `evidence writer fresh reproduction diverged from committed bytes: ${outputPath}`,
        );
      }
    }
    return { command: [...input.command], outputPaths: [...input.outputPaths], exitCode };
  } catch (error) {
    identity.verify();
    restoreOutputs(identity.root, outputsBefore, error);
    throw error;
  }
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
    const absolutePath = outputFile(realpathSync(repoRoot), outputPath);
    return {
      outputPath,
      bytes: existsSync(absolutePath) ? readFileSync(absolutePath) : null,
    };
  });
}

function restoreOutputs(
  repoRoot: string,
  snapshots: readonly OutputSnapshot[],
  failure: unknown,
): void {
  const failures: unknown[] = [];
  for (const { outputPath, bytes } of snapshots) {
    try {
      const file = outputFile(repoRoot, outputPath, bytes !== null);
      if (bytes === null) {
        if (existsSync(file)) unlinkSync(file);
      } else writeOutput(repoRoot, outputPath, bytes);
    } catch (error) {
      failures.push(error);
    }
  }
  if (failures.length)
    throw new AggregateError(
      [failure, ...failures],
      "writer failed and some outputs could not be safely restored",
    );
}

function rootIdentity(root: string) {
  const base = path.resolve(root);
  const actual = realpathSync(base);
  const identity = lstatSync(actual, { bigint: true });
  if (!identity.isDirectory()) throw new Error("expected a directory for staged outputs");
  return {
    root: actual,
    verify() {
      const current = lstatSync(actual, { bigint: true });
      if (
        current.ino !== identity.ino ||
        current.dev !== identity.dev ||
        realpathSync(base) !== actual ||
        !current.isDirectory()
      ) {
        throw new Error("staging directory changed during the run");
      }
    },
  };
}

// Fixture staging, mutation replay, and restoring a snapshot share one write boundary.
// Keep the lexical root for macOS /var aliases. Check every existing child against
// the real root before writing. Callers own the private directory for its lifetime.
export function scopedOutputWriter(root: string, options: { createOnly?: boolean } = {}) {
  const base = path.resolve(root);
  const identity = rootIdentity(root);
  return (file: string, content: string | Buffer) => {
    identity.verify();
    if (file.split(/[\\/]/u).includes(".."))
      throw new Error("output escaped its staging root: " + file);
    writeOutput(
      identity.root,
      path.relative(base, path.resolve(base, file)),
      content,
      options.createOnly,
    );
  };
}

// Check parents from the root outward after validating the lexical path.
// Build a missing directory one component at a time during rollback. Never
// follow a substituted parent or unlink an output through it.
function outputFile(root: string, relative: string, restoreParents = false): string {
  const parts = relative.split(/[\\/]/u);
  if (
    !relative ||
    path.isAbsolute(relative) ||
    path.win32.isAbsolute(relative) ||
    parts.includes("..") ||
    parts.includes(".") ||
    parts.includes("")
  ) {
    throw new Error("output escaped its staging root: " + relative);
  }
  let parent = root;
  const file = parts.pop()!;
  for (const segment of parts) {
    parent = path.join(parent, segment);
    const meta = lstatSync(parent, { throwIfNoEntry: false });
    if (!meta) {
      if (restoreParents) mkdirSync(parent);
      else continue;
    }
    if (!(meta ?? lstatSync(parent)).isDirectory())
      throw new Error("linked output parent: " + parent);
  }
  const absolutePath = path.join(parent, file);
  const previous = lstatSync(absolutePath, { throwIfNoEntry: false });
  if (previous && (!previous.isFile() || previous.nlink !== 1))
    throw new Error("refusing linked or special output: " + absolutePath);
  return absolutePath;
}

function writeOutput(
  root: string,
  relative: string,
  content: string | Buffer,
  createOnly = false,
): void {
  const absolutePath = outputFile(root, relative);
  writeFileSync(absolutePath, content, { flag: createOnly ? "wx" : "w" });
}
