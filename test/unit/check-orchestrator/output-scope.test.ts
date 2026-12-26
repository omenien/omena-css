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
import { scopedOutputWriter } from "../../../packages/check-orchestrator/src/evidence/writer-runner";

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
      for (const file of ["", "../original", target, "hard-link", "external/original"]) {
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
});
