import { describe, expect, it } from "vitest";
import { QUERY_CONSUMER_FAMILY } from "../../../scripts/lib/query-consumer-family";
import { CONTRACT_PARITY_SMOKE_FAMILY } from "../../../scripts/lib/contract-parity-smoke-family";
import { CONTRACT_PARITY_GOLDEN_FAMILY } from "../../../scripts/lib/contract-parity-golden-family";

// g131-S6: per-family invariants — table rows == former member count, and
// the id set equals the enumerated former single-file drivers (a dropped or
// renamed row is a silent gate-surface change; this arm makes it loud).
describe("thin-driver families (g131-S6)", () => {
  it("SLUG-BODY BINDING (stage-5 R2): every registry row binds run_<slug> — a swapped run binding is loud (a repointed FUNCTION BODY is out of this arm's reach; disclosed)", () => {
    // VALUE check (R2-confirm lens repair): the bound function's own .name
    // must equal run_<slug>. Immune to formatting/key-order churn, and a
    // swap of two members' run functions REDs with the row named.
    for (const [slug, run] of Object.entries(QUERY_CONSUMER_FAMILY)) {
      expect(run.name, `row "${slug}" must bind run_${slug.replaceAll("-", "_")}`).toBe(
        `run_${slug.replaceAll("-", "_")}`,
      );
    }
    for (const family of [CONTRACT_PARITY_SMOKE_FAMILY, CONTRACT_PARITY_GOLDEN_FAMILY]) {
      for (const [slug, run] of Object.entries(family)) {
        expect(run.name, `row "${slug}" must bind run_${slug.replaceAll("-", "_")}`).toBe(
          `run_${slug.replaceAll("-", "_")}`,
        );
      }
    }
  });

  it("query-consumer family carries exactly the 6 former drivers", () => {
    expect(Object.keys(QUERY_CONSUMER_FAMILY).toSorted()).toEqual([
      "code-action-query-consumer",
      "completion-query-consumer",
      "explain-expression-query-consumer",
      "rename-query-consumer",
      "source-diagnostics-query-consumer",
      "style-diagnostics-query-consumer",
    ]);
  });

  it("contract-parity families carry the 4 former drivers across 2 tables", () => {
    expect(Object.keys(CONTRACT_PARITY_SMOKE_FAMILY).toSorted()).toEqual([
      "contract-parity-v1-smoke",
      "contract-parity-v2-smoke",
    ]);
    expect(Object.keys(CONTRACT_PARITY_GOLDEN_FAMILY).toSorted()).toEqual([
      "contract-parity-v1-golden",
      "contract-parity-v2-golden",
    ]);
  });
});
