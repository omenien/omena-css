import { retiredScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";

export default retiredScanSurface({
  scannerPath: "scripts/check-rust-selected-query-workspace.ts",
  reason:
    "Legacy engine-shadow-runner selected-query workspace probe retired after omena-lsp-inproc cutover.",
});
