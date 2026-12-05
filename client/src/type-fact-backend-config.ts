export type ClientTypeFactBackendSetting = "tsrs" | "tsc-workspace" | "tsgo-workspace";

export function readClientTypeFactBackendSetting(value: unknown): ClientTypeFactBackendSetting {
  if (value === "tsrs" || value === "tsc-workspace" || value === "tsgo-workspace") {
    return value;
  }
  return "tsrs";
}

export function buildTypeFactBackendEnv(
  backend: ClientTypeFactBackendSetting,
  baseEnv: NodeJS.ProcessEnv = process.env,
): NodeJS.ProcessEnv {
  const nextEnv = { ...baseEnv };

  nextEnv.OMENA_TYPE_FACT_BACKEND = backend;
  if (backend === "tsc-workspace" || backend === "tsgo-workspace") {
    nextEnv.OMENA_TSGO_RESOLUTION = "workspace";
  } else if (nextEnv.OMENA_TSGO_RESOLUTION === "workspace") {
    delete nextEnv.OMENA_TSGO_RESOLUTION;
  }
  return nextEnv;
}
