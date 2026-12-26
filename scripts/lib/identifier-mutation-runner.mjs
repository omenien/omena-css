import { fork } from "node:child_process";
import { strict as assert } from "node:assert";

export function expectedRejection(result, signature) {
  if (result?.status !== 1 || result.signal || result.error || !signature) return false;
  const messages = [...result.stderr.matchAll(/^AssertionError \[ERR_ASSERTION\]: ([^\r\n]*)/gmu)];
  return messages.length === 1 && messages[0][1].replace(/(\.rs):\d+:/gu, "$1:#:") === signature;
}

// Stable longest-first assignment. One slot per case even if the environment
// variable is shared by an inventory-write arm and its read-only counterpart.
export function partitionMutations(cases, count) {
  assert([1, 2, 3].includes(count));
  const loads = Array(count).fill(0);
  const seen = new Set();
  const ordered = cases.toSorted((a, b) => b.weight - a.weight || a.id.localeCompare(b.id, "en"));
  return ordered.map((probe) => {
    assert(
      Number.isFinite(probe.weight) && probe.weight > 0 && probe.id && !seen.has(probe.id),
      "invalid mutation schedule",
    );
    seen.add(probe.id);
    const assignedPartition = loads.indexOf(Math.min(...loads));
    loads[assignedPartition] += probe.weight;
    return { ...probe, assignedPartition };
  });
}

// A worker receives exactly one read probe at a time. It can never attest a
// writer or a generated matrix. Broken IPC, a signal or even a clean exit
// without the matching reply fails the entire lane.
export function syntaxWorker() {
  const child = fork(new URL("./rust-identifier-probe.cjs", import.meta.url), [], {
    execArgv: ["--import", "tsx"],
    stdio: ["ignore", "ignore", "inherit", "ipc"],
  });
  let request;
  let id = 0;
  let closing = false;
  let failed;
  const fail = (reason) => {
    failed ??= reason;
    request?.reject(failed);
    request = undefined;
    if (child.connected) child.disconnect();
  };
  const done = new Promise((resolve) => {
    child.once("error", (error) => {
      fail(error);
      resolve();
    });
    child.once("exit", (code, signal) => {
      if (code !== 0 || signal || request || !closing)
        fail(new Error(`syntax probe exited ${code}/${signal} before clean drain`));
      resolve();
    });
  });
  child.on("message", (reply) => {
    if (
      !request ||
      reply.id !== id ||
      reply.variable !== request.variable ||
      !reply.stats ||
      !reply.result
    ) {
      fail(new Error("unexpected identifier probe response"));
      return;
    }
    request.resolve(reply);
    request = undefined;
  });
  return {
    async run(variable) {
      if (failed) throw failed;
      assert(!request && !closing);
      return new Promise((resolve, reject) => {
        request = { resolve, reject, variable };
        child.send({ id: ++id, variable }, (error) => {
          if (error) fail(error);
        });
      });
    },
    async close() {
      closing = true;
      if (child.connected) child.disconnect();
      await done;
      if (failed) throw failed;
    },
  };
}

export async function runMutationLanes(cases, concurrency, execute) {
  const results = Array.from({ length: cases.length });
  let next = 0;
  let stopped = false;
  const jobs = Array.from({ length: Math.min(concurrency, cases.length) }, async () => {
    let worker;
    try {
      while (!stopped && next < cases.length) {
        const index = next++;
        results[index] = await execute(cases[index], () => (worker ??= syntaxWorker()));
      }
    } catch (error) {
      stopped = true;
      throw error;
    } finally {
      await worker?.close();
    }
  });
  for (const r of await Promise.allSettled(jobs)) if (r.status === "rejected") throw r.reason;
  return results;
}
