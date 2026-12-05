import { retiredScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";

export default retiredScanSurface({
  scannerPath: "scripts/check-packaged-engine-shadow-runner-matrix.mjs",
  reason:
    "engine-shadow-runner is retired from VSIX and release packaging after pure-Rust omena-lsp-inproc cutover.",
});
