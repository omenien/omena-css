import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { lstatSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";

// A hit on a dependency must never be used as proof of a hit on the parser.
export function verifyParserBuild(messages, expected, stats) {
  const events = messages
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line));
  assert.equal(events.at(-1)?.reason, "build-finished");
  assert.equal(events.at(-1)?.success, true);
  const rebuilt = events.filter((event) => event.reason === "compiler-artifact" && !event.fresh);
  assert.equal(rebuilt.length, 1, "expected just one rebuilt target");
  const [unit] = rebuilt;
  assert.equal(unit.fresh, false);
  assert.equal(unit.target.name, "omena_parser");
  assert.deepEqual(unit.target.kind, ["lib"]);
  assert.equal(unit.profile.test, false);
  assert.deepEqual(
    unit.filenames.filter((file) => file.endsWith(".rlib")),
    [expected],
    "missing or stale parser archive",
  );
  if (stats) {
    assert.equal(stats.requests_executed, 1, "expected one compile request");
    assert.equal(stats.cache_hits.counts.Rust, 1, "expected one Rust cache hit");
    assert.equal(stats.cache_misses.counts.Rust ?? 0, 0, "unexpected Rust miss");
    assert.equal(stats.compilations, 0, "cache replay compiled from source");
    assert.equal(stats.compile_fails, 0);
  }
  return {
    package: unit.package_id,
    profile: unit.profile,
    features: unit.features,
    target: unit.target,
  };
}

export function compareParserDigests(cached, plain) {
  for (const digest of [cached, plain]) assert.match(digest, /^[0-9a-f]{64}$/u);
  assert.equal(cached, plain, "sccache-served and plain rlib bytes differ");
}

function compare() {
  const dir = mkdtempSync(path.join(tmpdir(), "omena-sccache-"));
  const target = path.join(dir, "target");
  const expected = path.join(target, "debug", "libomena_parser.rlib");
  const env = { ...process.env, CARGO_TARGET_DIR: target, CARGO_INCREMENTAL: "0" };
  delete env.RUSTC_WORKSPACE_WRAPPER;
  const invoke = (program, args, wrapper = "sccache") =>
    execFileSync(program, args, {
      env: { ...env, RUSTC_WRAPPER: wrapper },
      encoding: "utf8",
      stdio: ["ignore", "pipe", "inherit"],
      maxBuffer: 64 * 1024 * 1024,
    });
  const selection = ["--manifest-path", "rust/Cargo.toml", "--locked", "-p", "omena-parser"];
  const build = (wrapper) =>
    invoke(
      "cargo",
      ["build", ...selection, "--lib", "--message-format=json-render-diagnostics"],
      wrapper,
    );
  const reset = () => {
    invoke("cargo", ["clean", ...selection]);
    assert.equal(
      lstatSync(expected, { throwIfNoEntry: false }),
      undefined,
      "parser survived cargo clean",
    );
  };
  const digest = () => {
    const file = lstatSync(expected);
    assert.ok(file.isFile() && file.size > 0, "missing parser bytes");
    return createHash("sha256").update(readFileSync(expected)).digest("hex");
  };
  try {
    build("sccache");
    reset();
    invoke("sccache", ["--zero-stats"]);
    const cached = build("sccache");
    const { stats } = JSON.parse(invoke("sccache", ["--show-stats", "--stats-format", "json"]));
    assert.ok(stats, "missing sccache statistics");
    console.log(JSON.stringify({ phase: "cache", stats }));
    const unit = verifyParserBuild(cached, expected, stats);
    const cacheDigest = digest();
    reset();
    const plain = build("");
    assert.deepEqual(verifyParserBuild(plain, expected), unit);
    const plainDigest = digest();
    console.log(JSON.stringify({ unit, cacheDigest, plainDigest }));
    compareParserDigests(cacheDigest, plainDigest);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) compare();
