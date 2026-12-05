import { retiredScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";

export default retiredScanSurface({
  scannerPath: "scripts/contract-parity-v2-fixture-selection.ts",
  reason:
    "Legacy TypeScript-vs-Rust contract-parity v2 fixture selector retired with server/ removal.",
});
