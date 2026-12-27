import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { lstatSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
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
    assert.equal(stats.cache_errors?.counts?.Rust ?? 0, 0, "cache service reported Rust errors");
    assert.equal(stats.cache_read_errors ?? 0, 0);
    assert.equal(stats.cache_write_errors ?? 0, 0);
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

// A backend error may leave us with one valid *compilation*, never evidence
// of a hit. Retry just that case once after a cache service rate window.
// Do not retry on a normal miss, a wrong unit, an unexpected stat or any
// mismatch. A successful retry still needs the original clean control.
export async function measuredParserReplay(expected, replay, reprime) {
  const first = replay(1);
  assert.ok(first.stats, "missing sccache statistics");
  const { stats } = first;
  const failedRead =
    stats.requests_executed === 1 &&
    stats.cache_errors?.counts?.Rust === 1 &&
    stats.cache_read_errors === 1 &&
    (stats.cache_hits.counts.Rust ?? 0) === 0 &&
    stats.cache_misses.counts.Rust === 1 &&
    stats.compilations === 1 &&
    stats.compile_fails === 0;
  if (failedRead) {
    const original = verifyParserBuild(first.messages, expected);
    await reprime();
    const retry = replay(2);
    assert.ok(retry.stats, "missing sccache retry statistics");
    const unit = verifyParserBuild(retry.messages, expected, retry.stats);
    assert.deepEqual(unit, original, "parser unit changed on retry");
    return { cached: retry.messages, unit };
  }
  return { cached: first.messages, unit: verifyParserBuild(first.messages, expected, stats) };
}

async function compare() {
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
  // Compile the same downstream consumer against each actual archive.
  // cargo test --lib would recompile the crate under cfg(test) instead.
  const consumer = (messages) => {
    // Resolve the actual library directories from Cargo (including layouts
    // in which build/<package>/<hash>/out replaces the shared deps path).
    const directories = new Set();
    for (const line of messages.trim().split("\n")) {
      const event = JSON.parse(line);
      if (event.reason !== "compiler-artifact" || event.target.name === "omena_parser") continue;
      for (const file of event.filenames) directories.add(path.dirname(file));
    }
    assert.ok(directories.size);
    const program = path.join(dir, "parser-consumer");
    execFileSync(
      "rustc",
      [
        "--edition=2024",
        "--extern",
        "omena_parser=" + expected,
        ...Array.from(directories, (dir) => "-Ldependency=" + dir),
        "-o",
        program,
        "-",
      ],
      {
        encoding: "utf8",
        env,
        input: `
      use omena_parser::{ParsedStyleDocumentV0, StyleDialect};
      fn main() {
          let css = "div/* .fake */.button{color:blue}:global(.theme) .hero{color:red}";
          let doc = ParsedStyleDocumentV0::for_css_module(css, StyleDialect::Css);
          assert_eq!(doc.parsed().source_text().as_deref(), Some(css));
          assert!(doc.parsed().errors().is_empty());
          let sites = doc.class_sites();
          assert_eq!(sites.len(), 3);
          assert_eq!(sites.iter().map(|s| s.global).collect::<Vec<_>>(), [false, true, false]);
          for site in sites {
              assert!(site.definition);
              println!("{:?}", site);
          }
      }
    `,
      },
    );
    return invoke(program, [], "");
  };
  const times = {};
  const timed = (phase, wrapper) => {
    const start = performance.now();
    const result = build(wrapper);
    times[phase] = performance.now() - start;
    return result;
  };
  try {
    timed("prepareMs", "sccache");
    const { cached, unit } = await measuredParserReplay(
      expected,
      (attempt) => {
        reset();
        invoke("sccache", ["--zero-stats"]);
        const messages = timed(attempt === 1 ? "hitMs" : "retryHitMs", "sccache");
        const { stats } = JSON.parse(invoke("sccache", ["--show-stats", "--stats-format", "json"]));
        console.log(JSON.stringify({ phase: "cache", attempt, stats }));
        return { messages, stats };
      },
      async () => {
        console.log(JSON.stringify({ phase: "backend-read-error", retryAfterMs: 60_000 }));
        await delay(60_000);
        reset();
        verifyParserBuild(timed("reprimeMs", "sccache"), expected);
      },
    );
    const cacheDigest = digest();
    const cachedOutput = consumer(cached);
    reset();
    const plain = timed("plainMs", "");
    assert.deepEqual(verifyParserBuild(plain, expected), unit);
    const plainDigest = digest();
    const plainOutput = consumer(plain);
    console.log(
      JSON.stringify({
        head: invoke("git", ["rev-parse", "HEAD"]).trim(),
        run: process.env.GITHUB_RUN_ID,
        attempt: process.env.GITHUB_RUN_ATTEMPT,
        compiler: invoke("rustc", ["-Vv"]),
        unit,
        times,
        cacheDigest,
        plainDigest,
        cachedOutput,
        plainOutput,
      }),
    );
    assert.equal(cachedOutput, plainOutput, "parser consumer output differs");
    compareParserDigests(cacheDigest, plainDigest);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await compare();
