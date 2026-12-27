import { spawnSync } from "node:child_process";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

// A successful --show-stats exit is not a handshake. With no daemon
// sccache 0.23 emits synthetic zeroes and effective_cache_mode: null.
export function prepareCompilerCache(invoke, required, directory) {
  const plain = (reason) => {
    if (required) throw new Error("sccache required: " + reason);
    return { wrapper: "", mode: "uncached", reason };
  };
  const start = invoke(["--start-server"]);
  if (start.error || start.status !== 0) {
    const reason = /timed out waiting for server startup/iu.test(start.stderr ?? "")
      ? "startup-timeout"
      : "startup-failed";
    return plain(reason);
  }
  const probe = invoke(["--show-stats", "--stats-format=json"]);
  if (probe.error || probe.status !== 0) return plain("probe-failed");
  let info;
  try {
    info = JSON.parse(probe.stdout);
  } catch {
    return plain("invalid-reply");
  }
  if (info?.version !== "0.23.0") return plain("unexpected-version");
  if (!["ReadOnly", "ReadWrite"].includes(info.effective_cache_mode)) return plain("no-server");
  if (!required) {
    // The disk backend reports its directory as a quoted, escaped path.
    // A running server with a different cache or capacity cannot own this job.
    if (
      !directory ||
      info.cache_location !== "Local disk: " + JSON.stringify(directory) ||
      info.max_cache_size !== 256 * 1024 ** 2 ||
      info.effective_cache_mode !== "ReadWrite"
    ) {
      return plain("unexpected-disk-cache");
    }
  } else if (typeof info.cache_location !== "string" || !info.cache_location.startsWith("ghac,")) {
    return plain("unexpected-backend");
  }
  return { wrapper: "sccache", mode: info.effective_cache_mode };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const policy = process.argv[2];
  if (!["optional", "required"].includes(policy)) throw new Error("expected optional or required");
  // The required divergence control intentionally exercises GHAC directly.
  // Fan-out builds share one archive per job, never one API call per object.
  const directory =
    policy === "optional" ? resolve(process.env.RUNNER_TEMP, "omena-objects") : undefined;
  const env = {
    ...process.env,
    SCCACHE_IDLE_TIMEOUT: "0",
    SCCACHE_GHA_ENABLED: directory ? "false" : "true",
    ...(directory && { SCCACHE_DIR: directory, SCCACHE_CACHE_SIZE: "256M" }),
  };
  const started = Date.now();
  // Start one process for this hosted job. Do not let Cargo's first
  // rustc -vV or the first request after a long idle phase spawn it.
  const result = prepareCompilerCache(
    (args) =>
      spawnSync("sccache", args, {
        encoding: "utf8",
        env,
        timeout: 15000,
        stdio: ["ignore", "pipe", "pipe"],
      }),
    policy === "required",
    directory,
  );
  // Never rerun a compiler or a test. A degraded optional job still runs
  // every build and gate, and never supplies the cache-hit control.
  if (result.reason) {
    console.error("::warning::sccache " + result.reason + ", compiling directly");
  }
  // The caller only accepts this finite set of verdicts. Never pass
  // process output through to the runner's environment file.
  console.log(result.mode);
  console.error(
    JSON.stringify({
      compilerCache: result,
      policy,
      backend: directory ? "disk" : "ghac",
      startupMs: Date.now() - started,
    }),
  );
}
