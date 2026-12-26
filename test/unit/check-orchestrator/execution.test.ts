import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import {
  runCapturedCommand,
  runLiveCommand,
} from "../../../packages/check-orchestrator/src/cli/execution";

describe("check orchestrator command execution", () => {
  const tempDirs: string[] = [];

  afterEach(() => {
    for (const tempDir of tempDirs.splice(0)) {
      rmSync(tempDir, { force: true, recursive: true });
    }
  });

  it("terminates commands that exceed their declared timeout", async () => {
    const result = await runCapturedCommand(
      {
        executable: process.execPath,
        args: ["-e", "setInterval(() => {}, 1_000)"],
      },
      {
        cwd: process.cwd(),
        env: process.env,
        timeoutMs: 75,
        maxOutputBytes: 1_024,
      },
    );

    expect(result).toMatchObject({
      code: 124,
      error: null,
      timedOut: true,
    });
  });

  it("applies the same process-tree timeout to live commands", async () => {
    const result = await runLiveCommand(
      {
        executable: process.execPath,
        args: ["-e", "setInterval(() => {}, 1_000)"],
      },
      {
        cwd: process.cwd(),
        env: process.env,
        timeoutMs: 75,
      },
    );

    expect(result).toMatchObject({
      code: 124,
      error: null,
      timedOut: true,
    });
  });

  it("keeps a bounded tail and spills the complete output", async () => {
    const tempDir = mkdtempSync(path.join(os.tmpdir(), "omena-check-output-"));
    tempDirs.push(tempDir);
    const spillPath = path.join(tempDir, "gate.log");
    const result = await runCapturedCommand(
      {
        executable: process.execPath,
        args: ["-e", "process.stdout.write('a'.repeat(128))"],
      },
      {
        cwd: process.cwd(),
        env: process.env,
        maxOutputBytes: 32,
        spillPath,
      },
    );

    expect(result).toMatchObject({
      code: 0,
      output: "a".repeat(32),
      outputBytes: 128,
      outputTruncated: true,
      outputPath: spillPath,
      timedOut: false,
    });
    expect(readFileSync(spillPath, "utf8")).toBe("a".repeat(128));
  });

  it("does not create a spill file for bounded output", async () => {
    const tempDir = mkdtempSync(path.join(os.tmpdir(), "omena-check-output-"));
    tempDirs.push(tempDir);
    const spillPath = path.join(tempDir, "gate.log");
    const result = await runCapturedCommand(
      {
        executable: process.execPath,
        args: ["-e", "process.stdout.write('ok')"],
      },
      {
        cwd: process.cwd(),
        env: process.env,
        maxOutputBytes: 32,
        spillPath,
      },
    );

    expect(result).toMatchObject({
      code: 0,
      output: "ok",
      outputBytes: 2,
      outputTruncated: false,
      outputPath: null,
      timedOut: false,
    });
  });

  it.each([0, 7])(
    "drains the complete CI summary before exiting for gate code %i",
    async (code) => {
      const tempDir = mkdtempSync(path.join(os.tmpdir(), "omena-check-summary-"));
      tempDirs.push(tempDir);
      writeFileSync(
        path.join(tempDir, "package.json"),
        JSON.stringify({
          name: "omena-css",
          scripts: { "check:summary-output": "node output.cjs" },
        }),
      );
      const payload = `${"x".repeat(600_000)}\nFINAL-GATE-DIAGNOSTIC\n`;
      writeFileSync(
        path.join(tempDir, "output.cjs"),
        `process.stdout.write(${JSON.stringify(payload)}); process.exitCode = ${code};\n`,
      );
      const git = (...args: string[]) =>
        execFileSync("git", args, { cwd: tempDir, encoding: "utf8" });
      git("init", "--quiet");
      git("add", "output.cjs", "package.json");
      git(
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "--no-gpg-sign",
        "-qm",
        "summary fixture",
      );
      const cli = path.resolve("packages/check-orchestrator/src/cli/main.ts");
      const tsx = createRequire(import.meta.url).resolve("tsx");
      const result = await new Promise<{ code: number | null; output: string; error: string }>(
        (resolve, reject) => {
          const child = spawn(
            process.execPath,
            ["--import", tsx, cli, "run", "check:summary-output", "--summary"],
            {
              cwd: tempDir,
              env: {
                ...process.env,
                GITHUB_ACTIONS: "true",
                GITHUB_SHA: git("rev-parse", "HEAD").trim(),
                GITHUB_WORKSPACE: tempDir,
                OMENA_CHECK_SUMMARY_JSON: path.join(tempDir, "summary.json"),
              },
              stdio: ["ignore", "pipe", "pipe"],
            },
          );
          let output = "",
            error = "";
          child.stdout.on("data", (chunk) => {
            output += chunk.toString();
            // Exercise a pipe whose reader cannot immediately consume a large log.
            child.stdout.pause();
            setTimeout(() => child.stdout.resume(), 10);
          });
          child.stderr.on("data", (chunk) => {
            error += chunk.toString();
          });
          child.once("error", reject);
          child.once("close", (exitCode) => resolve({ code: exitCode, output, error }));
        },
      );
      expect(result.error).toBe("");
      expect(result.code).toBe(code === 0 ? 0 : 1);
      expect(result.output).toContain(payload);
      expect(result.output).toContain("Summary:");
      if (code !== 0) expect(result.output).toContain("::error title=");
    },
    15_000,
  );
});
