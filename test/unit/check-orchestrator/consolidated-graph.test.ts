import { prepareCompilerCache } from "../../../scripts/prepare-compiler-cache.mjs";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { loadCiWorkflowRegistry } from "../../../packages/check-orchestrator/src/manifest/ci-workflow";

import {
  verifyParserBuild,
  measuredParserReplay,
  compareParserDigests,
} from "../../../scripts/check-sccache-divergence.mjs";

const repoRoot = path.resolve(__dirname, "../../..");

// g131-S3: the consolidation's two mandatory arms.
//
// ORDERING ARM — the verify barrier was replaced by direct leaf needs; the
// failure matrix alone cannot catch a mis-rewire that lets package or
// extension-host-smoke START before a former verify leaf finished. The
// golden below asserts the transitive needs closure of each former consumer
// still contains EVERY former verify leaf (verify-docs folded into
// verify-core, so the post-merge leaf set is the golden).
const FORMER_VERIFY_LEAVES = ["verify-core", "verify-native-linux", "build-output"] as const;

function needsClosure(
  jobs: readonly { name: string; needs: readonly string[] }[],
  root: string,
): Set<string> {
  const byName = new Map(jobs.map((job) => [job.name, job.needs]));
  const closure = new Set<string>();
  const queue = [...(byName.get(root) ?? [])];
  while (queue.length > 0) {
    const name = queue.pop();
    if (!name || closure.has(name)) continue;
    closure.add(name);
    queue.push(...(byName.get(name) ?? []));
  }
  return closure;
}

describe("consolidated CI graph (g131-S3)", () => {
  const registry = loadCiWorkflowRegistry(repoRoot);
  if (!registry) throw new Error("ci-workflow.json missing");
  const jobs = registry.jobs.map((job) => ({ name: job.name, needs: job.needs }));

  it("ORDERING ARM: package and extension-host-smoke transitively need every former verify leaf", () => {
    // The green case runs THE golden itself (R2-confirm: the inline
    // re-derivation left the RED-proof exercising a different predicate).
    expect(orderingGoldenErrors(jobs)).toEqual([]);
  });

  // The golden itself, extracted so the RED-proof exercises THE SAME
  // assertion the green case runs (stage-5 R2: the old arm re-derived the
  // closure by hand and never touched the golden — a legitimate re-route
  // would have failed the arm while the golden stayed correctly green).
  function orderingGoldenErrors(
    graph: readonly { name: string; needs: readonly string[] }[],
  ): string[] {
    const errors: string[] = [];
    for (const consumer of ["package", "extension-host-smoke"]) {
      const closure = needsClosure(graph, consumer);
      for (const leaf of FORMER_VERIFY_LEAVES) {
        if (!closure.has(leaf)) errors.push(`${consumer} no longer waits on ${leaf}`);
      }
    }
    return errors;
  }

  it("ORDERING ARM RED-PROOF: a mis-rewire fails the golden; an equivalent re-route stays green", () => {
    // Mis-rewire: drop a former leaf from package's needs -> golden RED.
    const misWired = jobs.map((job) =>
      job.name === "package"
        ? { ...job, needs: job.needs.filter((need) => need !== "verify-native-linux") }
        : job,
    );
    expect(orderingGoldenErrors(misWired)).toEqual([
      "package no longer waits on verify-native-linux",
    ]);
    // BOTH consumers are pinned (R2-confirm: narrowing the golden's consumer
    // loop to package alone must fail here).
    const ehsMisWired = jobs.map((job) =>
      job.name === "extension-host-smoke"
        ? { ...job, needs: job.needs.filter((need) => need !== "verify-core") }
        : job,
    );
    expect(orderingGoldenErrors(ehsMisWired)).toEqual([
      "extension-host-smoke no longer waits on verify-core",
    ]);
    // Equivalent re-route: package waits on extension-host-smoke which waits
    // on all three leaves -> transitively ordered, golden stays GREEN.
    const rerouted = jobs.map((job) =>
      job.name === "package"
        ? { ...job, needs: ["extension-host-smoke", "native-darwin", "native-windows"] }
        : job,
    );
    expect(orderingGoldenErrors(rerouted)).toEqual([]);
  });

  it("keeps both platform checks required while isolating Darwin artifact consumers", () => {
    const names = (id: string) => needsClosure(jobs, id);
    const protocol = names("protocol-matrix");
    expect(protocol.has("native-darwin")).toBe(true);
    expect(protocol.has("native-windows")).toBe(false);
    expect(protocol.has("verify-native-darwin")).toBe(false);
    for (const platform of ["native-darwin", "native-windows"]) {
      expect(names("package").has(platform)).toBe(true);
      expect(names("verify-native-darwin").has(platform)).toBe(false);
    }
    const job = (name: string) => registry.jobs.find((j) => j.name === name)!;
    for (const [id, os] of [
      ["native-darwin", "macos-latest"],
      ["native-windows", "windows-latest"],
    ] as const) {
      expect(job(id).block.join("\n")).toContain(`os-matrix: '["${os}"]'`);
      expect(job(id).block.join("\n")).toContain(
        "omena-sccache: ${{ vars.OMENA_SCCACHE || 'on' }}",
      );
      expect(job(id).requiredAnnotation).toBe(true);
    }
    expect(job("protocol-matrix").block.join("\n")).toContain(
      "OMENA_PROTOCOL_REQUIRE_PACKAGED: '1'",
    );
    expect(job("verify-native-darwin").requiredAnnotation).toBe(true);
    expect(job("verify-native-darwin").block.join("\n")).toContain("os: [macos-latest]");
    const commands = job("verify-native-darwin").block.filter((line) =>
      line.includes("pnpm omena-check"),
    );
    expect(commands.map((c) => c.trim())).toEqual([
      "- run: pnpm omena-check run core/build/omena-napi --summary",
      "- run: pnpm omena-check run release/check/packaged-omena-napi-crossplatform --summary",
    ]);
  });

  it("REQUIRED MODEL: ci-required needs exactly the required-annotated jobs and every job reaches it or is advisory", () => {
    const ciRequired = registry.jobs.find((job) => job.name === "ci-required")!;
    const required = registry.jobs
      .filter((job) => job.requiredAnnotation === true)
      .map((job) => job.name)
      .toSorted();
    expect([...ciRequired.needs].toSorted()).toEqual(required);
    // The five former aggregator-only jobs are gone.
    for (const gone of [
      "verify",
      "rust-product-tests",
      "rust-workspace",
      "benchmark-gates",
      "closure-fast",
    ]) {
      expect(registry.jobs.some((job) => job.name === gone)).toBe(false);
    }
  });

  it("requires a live job-local store on fan-out and GHAC on the divergence control", () => {
    const ready = {
      version: "0.23.0",
      effective_cache_mode: "ReadWrite",
      cache_location: "ghac, name: test",
    };
    const failure = { status: 2, stderr: "sccache: error: Timed out waiting for server startup" };
    for (const [start, status, output, reason] of [
      [failure, 0, ready, "startup-timeout"],
      [{ status: 2 }, 0, ready, "startup-failed"],
      [{ status: 0 }, 1, ready, "probe-failed"],
      [{ status: 0 }, 0, undefined, "invalid-reply"],
      [
        { status: 0 },
        0,
        { ...ready, effective_cache_mode: null, stats: { compile_requests: 0 } },
        "no-server",
      ],
      [{ status: 0 }, 0, { ...ready, cache_location: "Local disk" }, "unexpected-backend"],
      [{ status: 0 }, 0, { ...ready, version: "0.22.0" }, "unexpected-version"],
      [{ status: 0 }, 0, ready, ""],
      [{ status: 0 }, 0, { ...ready, effective_cache_mode: "ReadOnly" }, ""],
    ] as const) {
      for (const required of [false, true]) {
        const calls: string[][] = [];
        const invoke = (args: string[]) => {
          calls.push(args);
          if (args[0] === "--start-server") return start;
          return { status, stdout: JSON.stringify(output) };
        };
        if (required && reason) {
          expect(() => prepareCompilerCache(invoke, required)).toThrow(reason);
        } else {
          const verdict = prepareCompilerCache(invoke, required);
          const expected =
            required || (reason && reason !== "unexpected-backend")
              ? reason
              : "unexpected-disk-cache";
          expect(verdict.wrapper).toBe(expected ? "" : "sccache");
          expect(verdict.mode).toBe(expected ? "uncached" : output?.effective_cache_mode);
          if (expected) expect(verdict.reason).toBe(expected);
        }
        expect(calls).toEqual(
          start.status === 0
            ? [["--start-server"], ["--show-stats", "--stats-format=json"]]
            : [["--start-server"]],
        );
      }
    }
    for (const directory of ["/runner/_temp/omena-objects", "D:\\a\\_temp\\omena-objects"]) {
      const disk = {
        ...ready,
        cache_location: "Local disk: " + JSON.stringify(directory),
        max_cache_size: 256 * 1024 ** 2,
      };
      const invoke = (info: typeof disk) => () => ({ status: 0, stdout: JSON.stringify(info) });
      expect(prepareCompilerCache(invoke(disk), false, directory).wrapper).toBe("sccache");
      expect(() => prepareCompilerCache(invoke(disk), true)).toThrow("unexpected-backend");
      for (const changed of [
        { cache_location: disk.cache_location + "other" },
        { max_cache_size: 1024 ** 3 },
        { effective_cache_mode: "ReadOnly" },
      ]) {
        expect(
          prepareCompilerCache(invoke({ ...disk, ...changed }), false, directory),
        ).toMatchObject({
          wrapper: "",
          reason: "unexpected-disk-cache",
        });
      }
    }
    for (const [file, policy] of [
      [".github/actions/cache-rust/action.yml", "optional"],
      [".github/workflows/sccache-divergence.yml", "required"],
    ]) {
      const workflow = readFileSync(path.join(repoRoot, file), "utf8");
      expect(workflow).toContain('version: "v0.23.0"');
      expect(workflow).toContain("node ./scripts/prepare-compiler-cache.mjs " + policy);
      expect(workflow).not.toMatch(/prepare-compiler-cache\.mjs.*GITHUB_ENV/);
      if (policy === "optional") {
        expect(workflow).toContain("path: ${{ runner.temp }}/omena-objects");
        const archive = workflow.split("\n").find((line) => line.includes("key: omena-objects-"));
        for (const scope of [
          "runner.os",
          "runner.arch",
          "inputs.shared-key",
          "github.job",
          "env.OMENA_CI_MATRIX_LEG",
          "rust/Cargo.lock",
          "rust/inproc-host/Cargo.lock",
          "action.yml",
        ]) {
          expect(archive).toContain(scope);
        }
        expect(workflow).toContain('case "$mode" in');
        expect(workflow).toContain("*) exit 1 ;;");
        expect(workflow.match(/^.*>> "\$GITHUB_ENV"$/gm)?.map((line) => line.trim())).toEqual([
          "echo 'SCCACHE_GHA_ENABLED=false' >> \"$GITHUB_ENV\"",
          "echo 'SCCACHE_CACHE_SIZE=256M' >> \"$GITHUB_ENV\"",
          "echo 'RUSTC_WRAPPER=sccache' >> \"$GITHUB_ENV\"",
          "echo 'SCCACHE_GHA_ENABLED=false' >> \"$GITHUB_ENV\"",
          "echo 'RUSTC_WRAPPER=' >> \"$GITHUB_ENV\"",
        ]);
      }
    }
  });

  it("SCCACHE GUARD (g131-S4): the wrapper rides behind the OMENA_SCCACHE switch with a variable kill switch", () => {
    const ci = readFileSync(path.join(repoRoot, ".github/workflows/ci.yml"), "utf8");
    // Kill switch: a repo variable overrides the default without a commit.
    expect(ci).toContain("OMENA_SCCACHE: ${{ vars.OMENA_SCCACHE || 'on' }}");
    const cacheRust = readFileSync(
      path.join(repoRoot, ".github/actions/cache-rust/action.yml"),
      "utf8",
    );
    // Every sccache step is gated on the switch — flipping the variable to
    // "off" must leave ZERO ungated sccache surface in the action.
    const steps = cacheRust
      .split("\n    - ")
      .slice(1)
      .map((segment) =>
        segment
          .split("\n")
          .filter((line) => !line.trim().startsWith("#"))
          .join("\n"),
      );
    for (const step of steps) {
      // Gate the steps that USE sccache (comments naming it are not steps).
      if (
        !step.includes("sccache-action") &&
        !step.includes("RUSTC_WRAPPER") &&
        !step.includes("omena-objects")
      )
        continue;
      expect(step, "sccache step must be gated on OMENA_SCCACHE").toContain(
        "if: ${{ env.OMENA_SCCACHE == 'on' }}",
      );
    }
    // The divergence lane exists, is weekly, and escalates on failure.
    const divergence = readFileSync(
      path.join(repoRoot, ".github/workflows/sccache-divergence.yml"),
      "utf8",
    );
    expect(divergence).toContain("cron:");
    expect(divergence).toContain("issues: write");
    expect(divergence).toContain("escalate-ci-failure");
    expect(divergence).toContain("node ./scripts/check-sccache-divergence.mjs");
  });

  it("requires one actual Rust cache service on the rebuilt parser and byte agreement", async () => {
    const file = "/target/debug/libomena_parser.rlib";
    const parser = {
      reason: "compiler-artifact",
      target: { name: "omena_parser", kind: ["lib"] },
      profile: { test: false },
      fresh: false,
      filenames: [file],
    };
    const stats = {
      cache_hits: { counts: { Rust: 1 } },
      cache_misses: { counts: {} },
      compilations: 0,
      compile_fails: 0,
      requests_executed: 1,
    };
    const log = (...units: unknown[]) =>
      [...units, { reason: "build-finished", success: true }]
        .map((v) => JSON.stringify(v))
        .join("\n");
    expect(verifyParserBuild(log(parser), file, stats)).toMatchObject({ target: parser.target });
    for (const changes of [
      { requests_executed: 0 },
      { cache_hits: { counts: { Rust: 0 } } },
      { compilations: 1 },
      { cache_misses: { counts: { Rust: 1 } } },
    ])
      expect(() => verifyParserBuild(log(parser), file, { ...stats, ...changes })).toThrow();
    for (const logData of [
      log(),
      log(parser, parser),
      log({ ...parser, fresh: true }),
      log({ ...parser, filenames: ["stale.rlib"] }),
      log({ ...parser, target: { name: "dependency" } }),
    ])
      expect(() => verifyParserBuild(logData, file, stats)).toThrow();
    const failedBackend = {
      ...stats,
      cache_errors: { counts: { Rust: 1 } },
      cache_read_errors: 1,
      cache_write_errors: 1,
      cache_hits: { counts: {} },
      cache_misses: { counts: { Rust: 1 } },
      compilations: 1,
    };
    const probe = (first: unknown, second: unknown, messages = log(parser)) => {
      const calls: string[] = [];
      const done = measuredParserReplay(
        file,
        (attempt: number) => {
          calls.push("play" + attempt);
          return {
            messages: attempt === 1 ? messages : log(parser),
            stats: attempt === 1 ? first : second,
          };
        },
        () => {
          calls.push("prime");
        },
      );
      return { calls, done };
    };
    const retry = probe(failedBackend, stats);
    await expect(retry.done).resolves.toMatchObject({ cached: log(parser) });
    expect(retry.calls).toEqual(["play1", "prime", "play2"]);
    const persistent = probe(failedBackend, failedBackend);
    await expect(persistent.done).rejects.toThrow();
    expect(persistent.calls).toEqual(["play1", "prime", "play2"]);
    const invalidSamples = [
      probe({ ...failedBackend, cache_errors: { counts: {} }, cache_read_errors: 0 }, stats),
      probe(failedBackend, stats, log({ ...parser, fresh: true })),
      probe({ ...failedBackend, compile_fails: 1 }, stats),
      probe({ ...stats, cache_read_errors: 1 }, stats),
      probe(undefined, stats),
    ];
    await Promise.all(
      invalidSamples.map(async (bad) => {
        await expect(bad.done).rejects.toThrow();
        expect(bad.calls).toEqual(["play1"]);
      }),
    );
    await expect(probe(failedBackend, undefined).done).rejects.toThrow();
    expect(() => compareParserDigests("", "")).toThrow();
    expect(() => compareParserDigests("1".repeat(64), "2".repeat(64))).toThrow();
    compareParserDigests("1".repeat(64), "1".repeat(64));
  });

  it(
    "LEAF-FAILURE MATRIX: the root judge REDs when ANY required leaf fails and stays green on all-success",
    { timeout: 60_000 },
    () => {
      const ciRequired = registry.jobs.find((job) => job.name === "ci-required")!;
      const judge = (results: Record<string, { result: string }>): number => {
        try {
          execFileSync("node", ["./scripts/check-ci-required-results.mjs"], {
            cwd: repoRoot,
            env: {
              ...process.env,
              GITHUB_JOB: "ci-required",
              OMENA_CI_REQUIRED_RESULTS: JSON.stringify(results),
            },
            stdio: "pipe",
          });
          return 0;
        } catch (error) {
          return (error as { status?: number }).status ?? 1;
        }
      };
      const allGreen = Object.fromEntries(
        ciRequired.needs.map((need) => [need, { result: "success" }]),
      );
      expect(judge(allGreen)).toBe(0);
      expect(judge({ ...allGreen, unknown: { result: "success" } })).not.toBe(0);
      // Missing, skipped, cancelled or failed leaves must each flip the judge RED.
      for (const need of ciRequired.needs) {
        const partial = { ...allGreen };
        delete partial[need];
        expect(judge(partial), `missing ${need} must RED the judge`).not.toBe(0);
        for (const outcome of ["failure", "skipped", "cancelled"]) {
          const mutated = { ...allGreen, [need]: { result: outcome } };
          expect(judge(mutated), `${need}=${outcome} must RED the judge`).not.toBe(0);
        }
      }
    },
  );
});
