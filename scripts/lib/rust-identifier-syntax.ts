// Only literal offsets, unbound calls and immutable syntax may cross a probe boundary.
// Keys are complete strings (not file names, hashes or line numbers). A different
// Rust body always misses, including a change to a comment or a closing delimiter.
// A batch retains at most its first pass. Later misses live only for that pass.
type SyntaxKind =
  | "cfg"
  | "masked"
  | "strings"
  | "characters"
  | "literals"
  | "impl"
  | "functions"
  | "calls"
  | "statements";
type Tables = Map<SyntaxKind, Map<string, unknown>>;
let baseline: Tables | undefined;
let share = false;
let active = false;

export function beginSyntaxBatch(): void {
  if (share || active) throw new Error("identifier syntax batch already started");
  share = true;
}

export function syntaxPass() {
  if (active) throw new Error("overlapping identifier probes");
  active = true;
  const overlay: Tables = new Map();
  const stats = { hits: 0, reused: 0, parsed: 0, transfers: 0 };
  function table<T extends string | readonly object[]>(kind: SyntaxKind) {
    const local = new Map<string, T>();
    if (overlay.has(kind)) throw new Error("duplicate syntax table");
    overlay.set(kind, local);
    const parent = baseline?.get(kind);
    return {
      get(text: string): T | undefined {
        const result = local.get(text);
        if (result !== undefined) {
          stats.hits++;
          return result;
        }
        const prior = parent?.get(text) as T | undefined;
        if (prior !== undefined) stats.reused++;
        return prior;
      },
      set(text: string, value: T): T {
        stats.parsed++;
        if (typeof value !== "string") {
          for (const row of value) Object.freeze(row);
          Object.freeze(value);
        }
        local.set(text, value);
        return value;
      },
    };
  }
  function finish() {
    if (!active) throw new Error("identifier syntax pass already finished");
    active = false;
    if (share) baseline ??= overlay;
    return stats;
  }
  if (share) finishProbe = finish;
  return { table, stats };
}

let finishProbe:
  | (() => { hits: number; reused: number; parsed: number; transfers: number })
  | undefined;
export function finishSyntaxProbe() {
  const end = finishProbe;
  finishProbe = undefined;
  if (!end) throw new Error("fresh identifier scan did not execute");
  return end();
}
