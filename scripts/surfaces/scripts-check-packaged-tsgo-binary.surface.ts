import { retiredScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";

export default retiredScanSurface({
  scannerPath: "scripts/check-packaged-tsgo-binary.mjs",
  reason:
    "VSIX no longer bundles tsgo or lib.d.ts after pure-Rust omena-lsp-inproc single-binary cutover.",
});
