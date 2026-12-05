import { describe, expect, it } from "vitest";
import {
  buildTypeFactBackendEnv,
  readClientTypeFactBackendSetting,
} from "../../../client/src/type-fact-backend-config";

describe("client type-fact backend config", () => {
  it("defaults invalid setting values to in-process tsrs", () => {
    expect(readClientTypeFactBackendSetting("future")).toBe("tsrs");
    expect(readClientTypeFactBackendSetting(undefined)).toBe("tsrs");
  });

  it("maps in-process tsrs to the server env without workspace resolution", () => {
    expect(
      buildTypeFactBackendEnv("tsrs", {
        OMENA_TSGO_RESOLUTION: "workspace",
      }),
    ).toMatchObject({
      OMENA_TYPE_FACT_BACKEND: "tsrs",
    });
    expect(
      buildTypeFactBackendEnv("tsrs", { OMENA_TSGO_RESOLUTION: "workspace" }),
    ).not.toHaveProperty("OMENA_TSGO_RESOLUTION");
  });

  it("keeps workspace tsc and tsgo as explicit power-user modes", () => {
    expect(buildTypeFactBackendEnv("tsc-workspace", {})).toMatchObject({
      OMENA_TYPE_FACT_BACKEND: "tsc-workspace",
      OMENA_TSGO_RESOLUTION: "workspace",
    });
    expect(buildTypeFactBackendEnv("tsgo-workspace", {})).toMatchObject({
      OMENA_TYPE_FACT_BACKEND: "tsgo-workspace",
      OMENA_TSGO_RESOLUTION: "workspace",
    });
  });
});
