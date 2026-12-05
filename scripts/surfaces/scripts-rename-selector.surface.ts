import { retiredScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";

export default retiredScanSurface({
  scannerPath: "scripts/rename-selector.ts",
  reason: "Legacy TypeScript server rename-selector CLI helper retired with server/ removal.",
});
