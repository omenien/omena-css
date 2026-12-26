// The reusable native producer has only Node and Rust. Start the exact bytes
// about to be archived, without a package install or a Cargo fallback.
import { strict as assert } from "node:assert";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import path from "node:path";

const target = process.platform + "-" + process.arch;
const exe = process.platform === "win32" ? ".exe" : "";
const source = path.resolve("rust/inproc-host/target/release/omena-lsp-inproc" + exe);
const artifact = path.resolve("dist/bin", target, "omena-lsp-server" + exe);
const digest = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");
const expected = digest(source);
assert.equal(digest(artifact), expected, "staged server differs from release build");

const child = spawn(artifact, [], { stdio: ["pipe", "pipe", "inherit"] });
const exit = once(child, "close");
const timeout = setTimeout(() => {
  child.kill();
}, 15000);
function send(method, params, id) {
  const bytes = Buffer.from(JSON.stringify({ jsonrpc: "2.0", method, id, params }));
  child.stdin.write("Content-Length: " + bytes.length + "\r\n\r\n");
  child.stdin.write(bytes);
}
let pending = Buffer.alloc(0);
let stage = 1;
try {
  send("initialize", { processId: process.pid, rootUri: null, capabilities: {} }, 1);
  for await (const chunk of child.stdout) {
    pending = Buffer.concat([pending, chunk]);
    assert(pending.length < 4 * 1024 * 1024, "unexpected LSP message size");
    for (;;) {
      const marker = pending.indexOf("\r\n\r\n");
      if (marker < 0) break;
      const match = /^Content-Length: *(\d+)\r?$/imu.exec(pending.toString("ascii", 0, marker));
      assert(match, "missing Content-Length");
      const end = marker + 4 + Number(match[1]);
      if (pending.length < end) break;
      const rpc = JSON.parse(pending.toString("utf8", marker + 4, end));
      pending = pending.subarray(end);
      if (rpc.method && rpc.id === undefined) continue;
      assert.equal(rpc.jsonrpc, "2.0");
      assert.equal(rpc.id, stage);
      assert(!rpc.error && Object.hasOwn(rpc, "result"), "invalid server response");
      if (stage === 1) {
        assert.equal(rpc.result.serverInfo?.name, "omena-css-rust");
        assert(rpc.result.capabilities?.hoverProvider);
        send("initialized", {});
        send("shutdown", null, 2);
      } else {
        assert.equal(stage, 2);
        assert.equal(rpc.result, null);
        send("exit");
        child.stdin.end();
      }
      stage++;
    }
  }
  assert.deepEqual(await exit, [0, null], "native server did not exit cleanly");
  assert.equal(stage, 3, "missing initialize or shutdown response");
  assert.equal(pending.length, 0);
  assert.equal(digest(artifact), expected);
  console.log(JSON.stringify({ target, sha256: expected, initialize: true, shutdown: true }));
} finally {
  clearTimeout(timeout);
  if (child.exitCode === null && !child.signalCode) child.kill();
}
