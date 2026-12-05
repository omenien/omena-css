import { retiredScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";

export default retiredScanSurface({
  scannerPath: "scripts/check-provider-host-routing-boundary.ts",
  reason:
    "Legacy TypeScript LSP server (server/) has been retired after Rust omena-lsp-inproc cutover.",
});
