// Each fork has one read-only syntax baseline. Re-evaluate the entire checker
// in a fresh module per probe. No result, closure, binding, fact or worklist
// from the previous checker can contribute to the next verdict.
const { AssertionError, strict: assert } = require("node:assert");
const { inspect } = require("node:util");
const { beginSyntaxBatch, finishSyntaxProbe } = require("./rust-identifier-syntax.ts");
const {
  clearScanSurfaceResolverSnapshot,
} = require("../../packages/check-orchestrator/src/evidence/scan-surface.ts");
const checker = require.resolve("../check-rust-omena-identifier-authority-census.ts");
beginSyntaxBatch();
assert(!Object.keys(process.env).some((k) => k.startsWith("OMENA_IDENTIFIER_AUTHORITY_TEST_")));
assert(process.send);
let lastId = 0;
process.on("message", ({ id, variable }) => {
  assert.equal(id, ++lastId);
  assert.match(variable, /^OMENA_IDENTIFIER_AUTHORITY_TEST_[A-Z0-9_]+$/u);
  assert(!variable.endsWith("_DELETE_INVENTORY_BUILD_CFG_MASK"));
  assert(!process.argv.includes("--write"));
  clearScanSurfaceResolverSnapshot();
  const start = performance.now();
  const out = process.stdout.write;
  const err = process.stderr.write;
  const result = { status: 0, signal: null, stdout: "", stderr: "" };
  process.stdout.write = (chunk) => {
    result.stdout += chunk;
    return true;
  };
  process.stderr.write = (chunk) => {
    result.stderr += chunk;
    return true;
  };
  process.env[variable] = "1";
  try {
    assert(!require.cache[checker]);
    require(checker);
  } catch (error) {
    if (!(error instanceof AssertionError)) throw error;
    result.status = 1;
    result.stderr += inspect(error, { colors: false, customInspect: false, depth: 4 }) + "\n";
  } finally {
    process.stdout.write = out;
    process.stderr.write = err;
    delete process.env[variable];
    delete require.cache[checker];
    module.children = module.children.filter((child) => child.filename !== checker);
  }
  const stats = finishSyntaxProbe();
  process.send({ id, variable, result, stats, durationMs: performance.now() - start });
});
