/**
 * Compatibility re-export of the shared TS7 Surface-1 migration seam.
 *
 * Active packages and scripts import `shared/src/ts-facade` directly; this
 * shim stays only for legacy `server/` consumers until Phase 5.5 retirement.
 */
// oxlint-disable-next-line import/no-default-export -- Preserve existing compiler API call-site shape behind the seam.
export { default } from "../../../shared/src/ts-facade";
export {
  compilerApi,
  nodeStart,
  nodeEnd,
  nodeText,
  lineCharOfPosition,
  positionOfLineChar,
} from "../../../shared/src/ts-facade";
