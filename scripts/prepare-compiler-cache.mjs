import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";

// A successful --show-stats exit is not a handshake. With no daemon
// sccache 0.23 emits synthetic zeroes and effective_cache_mode: null.
export function prepareCompilerCache(invoke, required) {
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
  if (typeof info.cache_location !== "string" || !info.cache_location.startsWith("ghac,")) {
    return plain("unexpected-backend");
  }
  return { wrapper: "sccache", mode: info.effective_cache_mode };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const policy = process.argv[2];
  if (!["optional", "required"].includes(policy)) throw new Error("expected optional or required");
  const started = Date.now();
  // Start one process for this hosted job. Do not let Cargo's first
  // rustc -vV or the first request after a long idle phase spawn it.
  const result = prepareCompilerCache(
    (args) =>
      spawnSync("sccache", args, {
        encoding: "utf8",
        env: { ...process.env, SCCACHE_GHA_ENABLED: "true", SCCACHE_IDLE_TIMEOUT: "0" },
        timeout: 15000,
        stdio: ["ignore", "pipe", "pipe"],
      }),
    policy === "required",
  );
  // Never rerun a compiler or a test. A degraded optional job still runs
  // every build and gate, and never supplies the cache-hit control.
  if (result.reason) {
    console.error("::warning::sccache " + result.reason + ", compiling directly");
  }
  const env = [
    "SCCACHE_GHA_ENABLED=" + Boolean(result.wrapper),
    "OMENA_COMPILER_CACHE_MODE=" + result.mode,
  ];
  if (policy === "optional") env.push("RUSTC_WRAPPER=" + result.wrapper);
  // Only fixed, validated job settings go to stdout. Never forward daemon output.
  console.log(env.join("\n"));
  console.error(JSON.stringify({ compilerCache: result, policy, startupMs: Date.now() - started }));
}
