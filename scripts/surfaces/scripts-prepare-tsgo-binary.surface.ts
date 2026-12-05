import { retiredScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";

export default retiredScanSurface({
  scannerPath: "scripts/prepare-tsgo-binary.mjs",
  reason:
    "VSIX no longer stages tsgo binaries after pure-Rust omena-lsp-inproc single-binary cutover.",
});
