import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";

interface RustInput {
  readonly relativePath: string;
  readonly source: string;
}
type NativeSite = readonly [number, number, string];
interface Observation {
  readonly file: string;
  readonly function: string;
  readonly kind: string;
  readonly line: number;
  readonly detail: string;
}
interface FlowReport {
  readonly product: string;
  readonly scope: string;
  readonly sourceSha256: string;
  readonly inputErrors: readonly string[];
  readonly converged: boolean;
  readonly auditedFileCount: number;
  readonly selectedFunctionCount: number;
  readonly totalCrateFunctions: number;
  readonly membershipSha256: string;
  readonly classification: {
    readonly exits: Readonly<
      Record<
        string,
        readonly {
          body: [number, number];
          end: [number, number];
          expressions: readonly [number, number, number, number][];
        }[]
      >
    >;
    readonly sites: Readonly<Record<string, readonly NativeSite[]>>;
  };
  readonly pinnedTestAudits: readonly {
    file: string;
    testName: string;
    passed: boolean;
    bodySha256: string;
  }[];
  readonly unresolvedCallEdges: readonly Observation[];
  readonly unresolvedBindingEdges: readonly Observation[];
  readonly identitySinkFindings: readonly Observation[];
  readonly staticDispatchEdges: readonly {
    file: string;
    function: string;
    line: number;
    field: string;
    targets: string[];
  }[];
}

export interface FlowWitness {
  readonly file: string;
  readonly line: number;
  readonly column: number;
  readonly kind: string;
}

function sha(text: string): string {
  return createHash("sha256").update(text).digest("hex");
}

export function loadIdentifierFlow(root: string, inputs: readonly RustInput[]) {
  const rows = inputs
    .map(({ relativePath, source }) => {
      // The lexical mask preserves offsets but is not necessarily legal Rust.
      // Parse the complete source and let syn filter cfg(test) on the AST.
      const raw = readFileSync(path.join(root, relativePath), "utf8");
      assert.equal(raw.length, source.length, "inventory mask changed UTF-16 offsets");
      return [relativePath.split("/")[2], relativePath, raw] as const;
    })
    .sort(
      (a, b) =>
        Buffer.compare(Buffer.from(a[0]), Buffer.from(b[0])) ||
        Buffer.compare(Buffer.from(a[1]), Buffer.from(b[1])),
    );
  const hashes = createHash("sha256");
  const lines = new Map<string, string[]>();
  for (const row of rows) {
    assert(!lines.has(row[1]), "duplicate native flow root");
    lines.set(row[1], row[2].split("\n"));
    for (const part of row) {
      const buf = Buffer.alloc(8);
      buf.writeBigUInt64BE(BigInt(Buffer.byteLength(part)));
      hashes.update(buf).update(part);
    }
  }
  const result = spawnSync(
    "cargo",
    [
      "run",
      "--locked",
      "--quiet",
      "--manifest-path",
      "tools/identifier-flow/Cargo.toml",
      "--",
      "--stdin",
    ],
    { cwd: root, input: JSON.stringify(rows), encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
  );
  assert.ifError(result.error);
  assert.ok(result.stdout, `native flow produced no report ${result.stderr}`);
  const report = JSON.parse(result.stdout) as FlowReport;
  assert.deepEqual(report.inputErrors, [], "native input errors");
  assert.equal(result.status, 0, result.stderr);
  assert.equal(report.product, "omena.rust-identifier-flow-engine");
  assert.equal(report.scope, "production-census");
  assert.equal(
    report.sourceSha256,
    hashes.digest("hex"),
    "identifier flow received different input bytes",
  );
  assert.equal(report.auditedFileCount, rows.length);
  assert.equal(report.converged, true, "native flow incomplete");
  assert.equal(report.totalCrateFunctions, report.selectedFunctionCount);
  assert(report.selectedFunctionCount > 0 && report.staticDispatchEdges.length > 0);
  const bodies = new Map<string, Map<number, string>>();
  const exitTables = new Map<string, Map<number, readonly string[]>>();
  const byPath = new Map(inputs.map((input) => [input.relativePath, input.source]));
  for (const [file, functions] of Object.entries(report.classification.exits)) {
    const source = lines.get(file)?.join("\n");
    assert(source !== undefined);
    const starts = [0];
    for (const match of source.matchAll(/\n/gu)) starts.push(match.index + 1);
    const offset = (line: number, column: number) => {
      const start = starts[line - 1];
      assert(start !== undefined);
      const value = source.slice(start, starts[line] ?? source.length);
      // proc_macro2 columns count scalars, JS string offsets count UTF-16 units.
      return start + Array.from(value).slice(0, column).join("").length;
    };
    const table = new Map<number, readonly string[]>();
    const contexts = new Map<number, string>();
    bodies.set(file, contexts);
    // Keep the smallest enclosing function when nested items share a line.
    for (const { body, end, expressions } of [...functions].sort(
      (a, b) => b.end[0] - b.body[0] - (a.end[0] - a.body[0]),
    )) {
      const start = offset(...body);
      const bodyHash = sha(source.slice(start, offset(...end)));
      for (let line = body[0]; line <= end[0]; ++line) contexts.set(line, bodyHash);
      assert.equal(source[start - 1], "{", "invalid function span from native solver");
      assert(!table.has(start), "ambiguous function body");
      table.set(
        start,
        expressions.map(([a, b, c, d]) => source.slice(offset(a, b), offset(c, d))),
      );
    }
    exitTables.set(file, table);
  }
  const locations = new Map<string, Set<string>>();
  for (const [file, sites] of Object.entries(report.classification.sites)) {
    assert(lines.has(file), "native site outside source inventory");
    for (const [line, column, kind] of sites) {
      const key = JSON.stringify([file, line, column]);
      const operations = locations.get(key) ?? new Set<string>();
      operations.add(kind);
      locations.set(key, operations);
    }
  }
  function witness(
    file: string,
    line: number,
    column: number,
    operation: string,
  ): FlowWitness | undefined {
    const candidates = locations.get(JSON.stringify([file, line, column]));
    if (!candidates) return undefined;
    const [type, detail] = operation.split(":");
    const kinds =
      type === "place-expression-argument"
        ? ["annotation", "borrow", "borrow-callback"]
        : type === "place-expression-receiver"
          ? [`mutate:${detail}`]
          : type === "assignment-form-container-write"
            ? ["assignment"]
            : type === "non-string-container-egress"
              ? [`egress:${detail.split(".").at(-1)}`]
              : type === "carrier-field-spelling" && detail === "field-name-not-name"
                ? ["field"]
                : type === "carrier-field-spelling" && detail === "match-pattern"
                  ? ["match-binding"]
                  : type === "carrier-field-spelling" && detail === "closure-binder"
                    ? ["callback", "callback-union"]
                    : type === "collection-callback-comparison"
                      ? ["callback-method:" + (detail === "iter().any" ? "any" : detail)]
                      : [];
    const kind = kinds.find((k) => candidates.has(k));
    return kind === undefined ? undefined : { file, line, column, kind };
  }
  function fingerprint(site: Observation) {
    const source = lines.get(site.file)?.[site.line - 1]?.trim();
    assert(source, `missing native site at ${site.file}:${site.line}`);
    const { line: _, ...identity } = site;
    const enclosing = bodies.get(site.file)?.get(site.line);
    assert(enclosing, `native observation lacks an enclosing body at ${site.file}:${site.line}`);
    return sha(JSON.stringify([identity, source, enclosing]));
  }
  // This is deliberately a second, conservative candidate set. A tainted
  // receiver may contain an unrelated payload. Its presence is not a waiver
  // for an exact escape, identity operation or unresolved edge.
  const candidates = report.identitySinkFindings.map(fingerprint).sort();
  const binding = report.unresolvedBindingEdges.map(fingerprint).sort();
  const calls = report.unresolvedCallEdges.map(fingerprint).sort();
  const solverDigest = sha(
    [
      "rust/crates/omena-diff-test/src/identifier_flow.rs",
      "tools/identifier-flow/src/main.rs",
      "tools/identifier-flow/Cargo.lock",
    ]
      .map((file) => readFileSync(path.join(root, file), "utf8"))
      .join("\0"),
  );
  return {
    exits: (file: string, source: string, start: number) =>
      byPath.get(file) === source ? exitTables.get(file)?.get(start) : undefined,
    verifiedGuard(file: string, source: string, line: number, column: number) {
      return (
        byPath.get(file) === source &&
        locations.get(JSON.stringify([file, line, column]))?.has("guarded-non-property-write") ===
          true
      );
    },
    receiver(file: string, source: string, line: number, column: number, method: string) {
      if (byPath.get(file) !== source) return undefined;
      const keys = locations.get(JSON.stringify([file, line, column]));
      const tags = [...(keys ?? [])].filter(
        (k) => k.startsWith("std-receiver:") && k.endsWith(":" + method),
      );
      return tags.length === 1 ? tags[0].split(":")[1] : undefined;
    },
    witness,
    summary: {
      solverDigest,
      sourceDigest: report.sourceSha256,
      functions: report.selectedFunctionCount,
      membershipDigest: report.membershipSha256,
      dispatch: report.staticDispatchEdges,
      pins: report.pinnedTestAudits.map(({ file, testName, bodySha256, passed }) => ({
        file,
        testName,
        bodySha256,
        passed,
      })),
      candidates,
      binding,
      calls,
    },
  };
}
