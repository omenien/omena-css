import { strict as assert } from "node:assert";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";

export const resolverPath = "rust/crates/omena-transform-target/data/resolver-versions.json";
type Versions = Record<string, readonly (readonly [number, number])[]>;

// Regeneration queries the very resolver that will consume the table. Checking
// a clean checkout only needs Cargo.lock and the native-test-backed snapshot.
export function resolverCatalog(root: string, refresh = false) {
  const packages = readFileSync(path.resolve(root, "rust/Cargo.lock"), "utf8")
    .split("[[package]]")
    .filter((block) => /^name = "oxc-browserslist"$/mu.test(block));
  assert.equal(packages.length, 1, "Expect exactly one locked oxc-browserslist");
  const version = /^version = "([^"]+)"$/mu.exec(packages[0]!)?.[1];
  const checksum = /^checksum = "([0-9a-f]{64})"$/mu.exec(packages[0]!)?.[1];
  assert.ok(version && checksum, "resolver identity missing from Cargo.lock");
  const pin = { schemaVersion: "0", package: "oxc-browserslist", version, checksum };
  const value = refresh
    ? {
        ...pin,
        versions: JSON.parse(
          execFileSync(
            "cargo",
            [
              "run",
              "--locked",
              "--manifest-path",
              "rust/Cargo.toml",
              "--quiet",
              "-p",
              "omena-transform-target",
              "--example",
              "resolver_versions",
            ],
            { cwd: root, encoding: "utf8" },
          ),
        ),
      }
    : JSON.parse(readFileSync(path.resolve(root, resolverPath), "utf8"));
  const { versions, ...actual } = value as typeof pin & { versions: Versions };
  assert.deepEqual(actual, pin, "Refresh transform compatibility against the locked resolver");
  for (const [browser, entries] of Object.entries(versions)) {
    assert.ok(entries.length > 0, browser);
    let prev = [-1, -1];
    for (const pair of entries) {
      assert.ok(
        pair.length === 2 &&
          pair.every((n) => Number.isSafeInteger(n) && n >= 0) &&
          (pair[0] > prev[0]! || (pair[0] === prev[0] && pair[1] > prev[1]!)),
        browser,
      );
      prev = [...pair];
    }
  }
  return { versions, text: JSON.stringify({ ...pin, versions }) + "\n" };
}
