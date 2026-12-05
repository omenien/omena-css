import { retiredScanSurface } from "../../packages/check-orchestrator/src/evidence/scan-surface";

export default retiredScanSurface({
  scannerPath: "scripts/check-rust-source-frontend-parity-ledger.ts",
  reason: "Legacy TypeScript-vs-Rust source-frontend parity ledger retired with server/ removal.",
});
