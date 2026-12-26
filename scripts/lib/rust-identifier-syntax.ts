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
  | "iterators"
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

// The input has comments and literals masked without moving offsets. Walk
// adjacent calls, never a greedy span ending at an unrelated argument's ')'.
export function rustIteratorClosures(source: string) {
  const result: {
    index: number;
    receiver: string;
    into: boolean;
    pattern: string;
    simple: string | undefined;
  }[] = [];
  if (!source.includes("iter")) return result;
  const method = /\s*\.\s*([A-Za-z_]\w*)\s*\(\s*/uy;
  const target = /^(?:any|all|map|filter|filter_map|find|find_map|for_each|position|rposition)$/u;
  const closure = /(?:move\s*)?\|([^|;{}]+)\|/uy;
  const pairs = new Map<number, number>();
  const stack: number[] = [];
  // Incomplete calls or adapters with their own binding are boundaries.
  for (const match of source.matchAll(/[()|;{}]/gu)) {
    if (match[0] === "(") stack.push(match.index);
    else if (match[0] === ")") {
      const open = stack.pop();
      if (open !== undefined) pairs.set(open, match.index);
    } else stack.length = 0;
  }
  for (const start of source.matchAll(/\.\s*(iter|into_iter)\s*\(\s*\)/gu)) {
    let index = start.index;
    while (index && /\s/u.test(source[index - 1])) index--;
    const end = index;
    // Plain receiver or field path only. Do not bind a method return to
    // a preceding field name, including a suffix of a call expression.
    while (index && /[\w.]/u.test(source[index - 1])) index--;
    const receiver = source.slice(index, end);
    if (!/^[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*$/u.test(receiver)) continue;
    method.lastIndex = start.index + start[0].length;
    for (let call; (call = method.exec(source));) {
      closure.lastIndex = method.lastIndex;
      const binding = target.test(call[1]) && closure.exec(source);
      if (binding) {
        const pattern = binding[1];
        result.push({
          index,
          receiver,
          into: start[1] === "into_iter",
          pattern,
          simple: /^\s*&?\s*(?:mut\s+)?([A-Za-z_]\w*)/u.exec(pattern)?.[1],
        });
        break;
      }
      const close = pairs.get(call.index + call[0].lastIndexOf("("));
      if (close === undefined) break;
      method.lastIndex = close + 1;
    }
  }
  return result;
}
