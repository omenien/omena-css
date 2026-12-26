import { describe, expect, it } from "vitest";
import {
  linkSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import {
  runDigestPinnedWriter,
  scopedOutputWriter,
} from "../../../packages/check-orchestrator/src/evidence/writer-runner";

describe("private evidence and fixture outputs", () => {
  it("accepts edits within the owned root, and refuses to clobber earlier evidence", () => {
    const root = mkdtempSync(path.join(tmpdir(), "omena-evidence-"));
    try {
      mkdirSync(path.join(root, "sub"));
      const save = scopedOutputWriter(root, { createOnly: true });
      const write = scopedOutputWriter(root);
      save("sub/a", "first");
      expect(() => save("sub/a", "second")).toThrow();
      expect(readFileSync(path.join(root, "sub", "a"), "utf8")).toBe("first");
      write(path.join(root, "sub", "a"), Buffer.from("new"));
      expect(readFileSync(path.join(root, "sub", "a"), "utf8")).toBe("new");
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
  it("blocks traversal, linked files and replacement of the staging directory", () => {
    const temp = mkdtempSync(path.join(tmpdir(), "omena-evidence-"));
    const root = path.join(temp, "working");
    const target = path.join(temp, "original");
    try {
      mkdirSync(root);
      writeFileSync(target, "untouched");
      const write = scopedOutputWriter(root);
      linkSync(target, path.join(root, "hard-link"));
      symlinkSync(temp, path.join(root, "external"), "junction");
      for (const file of [
        "",
        "../original",
        "..\\original",
        "sub/../original",
        target,
        "hard-link",
        "external/original",
      ]) {
        expect(() => write(file, "changed")).toThrow();
      }
      renameSync(root, path.join(temp, "old"));
      symlinkSync(temp, root, "junction");
      expect(() => write("original", "changed")).toThrow();
      expect(readFileSync(target, "utf8")).toBe("untouched");
    } finally {
      rmSync(temp, { recursive: true, force: true });
    }
  });
  it("restores deleted parents and all sibling bytes after a failed writer", async () => {
    const root = mkdtempSync(path.join(tmpdir(), "omena-recover-"));
    try {
      mkdirSync(path.join(root, "nested"));
      const outputs = ["nested/a", "sibling"];
      for (const file of outputs) writeFileSync(path.join(root, file), file);
      await expect(
        runDigestPinnedWriter({
          repoRoot: root,
          inputPaths: [],
          outputPaths: outputs,
          requireFreshReproduction: true,
          command: [
            process.execPath,
            "-e",
            "require('node:fs').rmSync('nested',{recursive:true});process.exit(7)",
          ],
        }),
      ).rejects.toThrow(/exited 7/u);
      for (const file of outputs) expect(readFileSync(path.join(root, file), "utf8")).toBe(file);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
  it("rejects replaced parents and still restores every independent sibling", async () => {
    const temp = mkdtempSync(path.join(tmpdir(), "omena-restore-"));
    const root = path.join(temp, "working");
    const elsewhere = path.join(temp, "other");
    try {
      mkdirSync(root);
      mkdirSync(elsewhere);
      mkdirSync(path.join(root, "nested"));
      for (const file of ["nested/a", "b"]) writeFileSync(path.join(root, file), file);
      writeFileSync(path.join(elsewhere, "a"), "protected");
      await expect(
        runDigestPinnedWriter({
          repoRoot: root,
          inputPaths: [],
          outputPaths: ["nested/a", "b"],
          requireFreshReproduction: true,
          command: [
            process.execPath,
            "-e",
            "const fs=require('node:fs');fs.rmdirSync('nested');fs.symlinkSync(require('node:path').resolve('../other'),'nested','junction');process.exit(8)",
          ],
        }),
      ).rejects.toThrow(/safely restored/u);
      expect(readFileSync(path.join(root, "b"), "utf8")).toBe("b");
      expect(readFileSync(path.join(elsewhere, "a"), "utf8")).toBe("protected");
    } finally {
      rmSync(temp, { recursive: true, force: true });
    }
  });
});
