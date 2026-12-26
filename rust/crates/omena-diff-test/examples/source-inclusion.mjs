// Strictly bounded programs, independent of the Rust capture's site list.
// node source-inclusion.mjs DIR emits raw sites and the actual runtime observations.
// node source-inclusion.mjs DIR result.jsonl compares a run of the Rust example.
import assert from "node:assert/strict";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { createHash } from "node:crypto";

const [, , directory, result] = process.argv;
const file = (name) => join(directory, name);
const programs = [];
const observe = "styles[/*site*/k]";
const emit = (id, body, options = {}) => {
  const variable = options.key ?? "k";
  const lookup = observe.replace("*/k]", "*/" + variable + "]");
  const code = body.includes("@") ? body.replace("@", lookup) : body + "return " + lookup + ";";
  const params = "styles,x,a,b,c,n,run" + (options.parameter ? ",k" : "");
  const source =
    (options.before ?? "") +
    (options.arrow
      ? "const Card = (" + params + ") => {" + code + "};"
      : (options.async ? "async " : "") + "function Card(" + params + "){" + code + "}");
  assert.equal(source.split("/*site*/").length, 2);
  const offset = Buffer.byteLength(source.slice(0, source.indexOf("/*site*/") + 8));
  assert.equal(
    Buffer.from(source)
      .subarray(offset, offset + variable.length)
      .toString(),
    variable,
  );
  programs.push({
    id,
    source,
    offset,
    variable,
    digest: createHash("sha256").update(source).digest("hex"),
  });
};
emit("literal", "const k='a';");
emit("ternary", "const k=a?'a':'b';");
emit("branch", "let k='a'; if(a) k='b';");
emit("branch-shadow", "let k='a';if(a){let k='b'; k='unused'}");
emit("shadow-block", "let k='a';{const k='b';return @}");
emit("branch-kill", "let v='a';if(a){v=x}else{v='b'} const k=v+'-btn';");
emit("branch-suffix", "const v=a?'a':'b';const k=v+'-btn';");
emit("branch-return", "let k='a'; if(a){k='b';return @} k='c';");
emit("arrow", "const k='a';", { arrow: true });
emit("arrow-nested", "const get=()=>{const k='x';return @};return get();");
emit("alias", "let v='a';const k=v;v='b';");
emit("optional", "let k='a';(a?run:null)?.(()=>{k='b'});");
emit("compound", "let k='a';k+=' b';");
emit("compound-nested", "let k='a';k+=(k='b');");
emit("compound-callee", "let k='a';const add=()=>{k='b';return 'c'}; k+=add();");
emit("update", "let k='1';k++;");
emit("sequence-before", "let k='a'; return [(k='b'),@];");
emit("sequence-after", "let k='a'; return [@,(k='b')];");
emit("preceding-declarator", "let k='a'; const y=(k='b'), z=@;return z;");
emit("inside-test", "let k='a'; if((k='b',@)){return 1}");
emit("inside-call", "let k='a';const set=()=>{k='b';return 1};return [set(),@];");
emit("inside-short", "let k='a';return [(a&&(k='b')),@];");
emit("short", "let k='a';a&&(k='b');");
emit("short-inactive", "let k='a';false&&(k='b');");
emit("short-or", "let k='a';a||(k='b');");
emit("nullish", "let k='a';(a?x:null)??(k='b');");
emit("logical-assignment", "let k=a?'a':''; k||='b';");
emit("switch", "let k='a';switch(n){case 1:k+='b';default:k+='c'}");
emit("switch-break", "let k='a';switch(n){case 1:k='b';break;case 2:k='c';break;default:k='d'}");
emit("switch-test", "let k='a';switch(n){case (k='b',3):break;}");
emit("switch-default-first", "let k='a';switch(n){default:k='b';case 1:k+='c'}");
emit("parameter", "if(a) k='b';", { parameter: true });
emit("uninitialized", "let k;if(a) k='b';");
emit("external", "if(a) k='b';", { before: "let k='a';" });
emit("destructure", "const [k]=['a'];");
emit("destructure-sequence", "let v='a';const [k]=[v,(v='b')];");
emit("destructure-effect", "let k='a';const [v=(k='b')]=[];");
emit("destructure-call", "let k='a';function f(){k='b'}const {v=f()}={};");
emit("destructure-object", "const {v:k}={v:'a'};");
emit("destructure-computed", "let k='a';const {[(k='b')]:v}={};");
emit("getter", "let k='a';const o={get v(){k='b';return 1}}; const w=o.v;");
emit("getter-alias", "let k='a';const o={get v(){k='b';return 1}};const p=o; p.v;");
emit("getter-unrelated", "const k='ok';let v='a';const o={get w(){v='b';return 1}};o.w;");
emit("setter", "let k='a';const o={set v(value){k=value}}; o.v='b';");
emit("eval", "let k='a';eval(\"k='b'\");");
emit("capture", "let k='a';function f(){k='b'}f();");
emit("callback", "let k='a';const fn=()=>{k='b'};run(fn);");
emit("callback-unrelated", "let v='a';const k='still';const fn=()=>{v='b'};run(fn);");
emit("helper-early", "let k='a';function f(){if(a){k='early';return}k='late'}f();");
emit("helper-throw", "let k='a';function f(){k='b';throw 1}try{f()}catch{}");
emit("helper-opaque-return", "function f(){if(a)return 'a';return x}const k=f();");
emit("helper-return-finally", "function f(){try{return 'a'}finally{if(a)return 'b'}}const k=f();");
emit("helper-finally-write", "let k='a';function f(){try{return 1}finally{k='b'}}f();");
emit("helper-shadow", "const f=()=> 'a';{const f=()=> 'b'; const k=f(); return @}");
emit("context", "const f=v=>'x'+v;const q=f('a');const k=f('b');");
emit(
  "instances",
  "const create=v=>()=>v;const f=create('a');const g=create('b');const k=a?f():g();",
);
emit("direct-recursion", "function f(i){if(i<=0)return 'a';return x} const k=f(n);");
emit(
  "recursive-growing",
  "function f(i){if(i<=0)return 'a';return i===1? x : f(i-1)+'-b'}const k=f(n);",
);
emit(
  "mutual",
  "function f(i){if(i<=0)return 'a';return g(i-1)}function g(i){if(i<=0)return 'b';return f(i-1)}const k=f(n);",
);
emit("recursive-effect", "let k='a';function f(i){if(i<=0){k='b';return}f(i-1)}f(n);");
for (const depth of [0, 1, 2, 4]) {
  let chain = "const f0=v=>'key-'+v;";
  for (let i = 1; i <= depth; i++) chain += "const f" + i + "=v=>f" + (i - 1) + "(v);";
  emit("chain-" + depth, chain + "const k=f" + depth + "('ok');");
}
emit("loop-growth", "let k='a';for(let i=0;i<n;i++)k+='b';");
emit("loop", "let k='a';for(let i=0;i<n;i++){@;k='b'}");
emit("loop-init", "let k='a';for(k='b';false;){}");
emit("loop-test", "let k='a';for(;(k='b',false);){}");
emit("loop-continue", "let k='a';for(let i=0;i<n;i++,k='b'){if(a)continue; k='c'}");
emit("do", "let k='a';do{k='b'}while(false);");
emit("while", "let k='a';let i=0;while(i++<n){@;k='b'}");
emit("for-of", "let k='a';for(const y of ['a','b']){k=y;@}");
emit("finally-loop", "let k='a';for(let i=0;i<n;i++){try{@}finally{k='b'}}");
emit("finally-break", "let k='a';while(true){try{break}finally{k='b'}}");
emit("finally-continue", "let k='a';for(let i=0;i<n;i++){try{continue}finally{k='b'}}");
emit("finally-override", "let k='a';while(true){try{throw 1}finally{k='b';break}}");
emit("finally-observe", "let k='a';try{if(a){k='b';return}k='c'}finally{@}");
emit("finally-return-throw", "let k='a';try{if(a){k='b';throw 1}k='d'}catch{k='c'}finally{@}");
emit("catch-throw", "let k='a';try{k='b';throw 1}catch{ @ }");
emit("try-finally", "let k='a';try{if(a) throw 1;k='b'}catch{k='c'}finally{k='d'}");
emit("await", "let k='a';const fn=()=>{k='b'};Promise.resolve().then(fn);await 1;", {
  async: true,
});
emit("await-local", "const k='a';await 1;", { async: true });
emit(
  "yield",
  "function* f(){let k='a';const fn=()=>{k='b'};yield fn;return @}const t=f();t.next().value();t.next();",
);
emit("dynamic-import", "let k='a';await import('data:text/javascript,export default 1');", {
  async: true,
});
emit("never", "let k='a';if(false){@}");
for (const left of ["a", "b", "c"])
  for (const right of ["a", "b", "c"])
    for (const op of ["&&", "||"]) {
      emit(
        "boolean-" + left + "-" + right + "-" + op,
        "let k='start'; (" + left + op + right + ")&&(k='end');",
      );
    }
emit("alias-call", "let k='a'; const f=()=>{k='b'};const g=f; g();");
emit("alias-return", "const f=v=>'x'+v; const g=f; const k=g('a');");
emit("shadow-helper", "const clsx=()=> 'actual';const k=clsx('incorrect');");
emit("impure-join", "const k=['a','b'].join(x);");
emit("destructure-default-skip", "let k='a';const [v=(k='b')]=['ok'];");
emit("destructure-default-conditional", "let k='a';const [v=(k='b')]=a?['ok']:[];");
emit("destructure-assignment-default", "let k='a',v;[v=(k='b')]=[];");
emit("destructure-assignment-key", "let k='a',v;({[(k='b')]:v}={});");
emit("destructure-assignment-setter", "let k='a';const o={set p(v){k='b'}};[o.p]=['b'];");
emit("destructure-getter", "let k='a';const o={get p(){k='b';return 1}};const {p}=o;");
emit("destructure-rest", "let k='a';const o={get p(){k='b';return 1}};const {...p}=o;");
emit("destructure-catch", "let k='a';try{throw {x:1}}catch({x:v=(k='b')}){}");
emit("destructure-for", "let k='a';for (const [v=(k='b')] of [[]]){}");
emit("spread-copy", "let k='a';const o={get p(){k='b';return 1}};const p={...o};");
emit("spread-args", "const f=(a,b)=>b; const k=f(...['a','b'],'c');");
emit("update-key", "let k='a';const o={};o[(k='b')]++;");
emit("update-setter", "let k='a';const o={set x(v){k='b'}};o.x++;");
emit("assignment-key", "let k='a';const o={};o[k='b']=(k='c');");
emit("logical-rhs", "let k='a',v=a;v||=(k='b');");
emit("dynamic-get", "let k='a';const o={get x(){k='b';return 1}};o?.x;");
emit("optional-key", "let k='a';(a?null:{})?.[(k='b')];");
emit("tagged-template", "let k='a';const f=()=>{k='b'}; f\u0060x\u0060;");
emit("tagged-key", "let k='a';const f=()=>0;f\u0060\u0024{(k='b')}\u0060;");
emit("class-field", "let k='a';const O=class {static x=(k='b')};");
emit("class-static", "let k='a';class O{static{k='b'}}");
emit("object-field-key", "let k='a';const o={[(k='b')]:1};");
emit("computed-key-coerce", "let k='a';let o={toString(){k='b';return 'v'}};let v={[o]:1};");
emit(
  "template-coerce",
  "let k='a';let o={toString(){k='b';return 'v'}};let v=\u0060\u0024{o}\u0060;",
);
emit("coerce", "let k='a';let o={toString(){k='b';return 'v'}};let v=o+'';");
emit("arg-order", "let v='a';const f=(x,y)=>x;const k=f(v,v='b');");
emit("template-order", "let v='a';const k=\u0060\u0024{v}\u0024{(v='b')}\u0060;");
emit("short-default", "const k=a && 'b';");
emit("empty-default", "let v='';const k=v || 'b';");
emit("alias-external", "let k='a';let v=()=>{k='b'}; v=()=>{k='c'}; v();");
emit(
  "closure-arg-alias",
  "const f=val=>{let v=val;return ()=>v};const g=f('a');const h=f('b');const k=g();",
);
emit("closure-default", "let k='a';const f=(v=(k='b'))=>v; f();");
emit("closure-eval", "let k='a';function f(){eval(\"k='b'\")} run(f);");
emit("call-same-offset", "const maker=()=>()=> 'z';const k=maker()();");
emit("call-same-factory", "const maker=()=> 'z';const k=maker().toUpperCase();");
emit("callee-loop", "let k='a';function f(){if(a)return 'b';}k=f();");
emit("loop-symbol", "let k='a',v=''; for(let i=0;i<n;++i){v=k;k='b'} k=v;");
emit("try-finally-value", "function f(){let v='a';try{return v;}finally{v='b';}}const k=f();");
emit("recursive-constant", "function f(i){if(i<=0)return 'a';return f(i-1)}const k=f(n);");
emit("recursive-growing-pure", "function f(i){if(i<=0)return 'a';return f(i-1)+'b'}const k=f(n);");
emit("recursive-dynamic", "function f(i){if(i<=0)return x;return f(i-1)}const k=f(n);");
emit(
  "mutual-growth",
  "function f(i){if(i<=0)return 'a';return g(i-1)}function g(i){if(i<=0)return 'b';return f(i-1)+'c'}const k=f(n);",
);
emit(
  "mutual-effects",
  "let k='a'; function f(i){if(i<=0)return;k='b'; g(i-1)}function g(i){if(i<=0)return;k='c'; f(i-1)}f(n);",
);
emit("label", "let k='a';outer:for(let i=0;i<n;++i){if(a)break outer;k='b';}");
emit("redeclared-var", "var k='a';var k;");
emit("function-var", "var k='a';function f(){var k='b'}f();");
emit("optional-direct", "let k='a';const f=()=>{k='b'};f?.();");
emit("arguments", "arguments[7]='b';", { parameter: true });
emit("optional-inner", "let k='a';(k='b',null)?.p[(k='c')];");
emit("optional-inner-call", "let k='a';(k='b',a?{f:()=>{}}:null)?.f(k='c');");
emit("label-block", "let k='a';outer:{if(a)break outer;k='b'}");
emit(
  "label-continue-finally",
  "let k='a';outer:for(let i=0;i<n;i++){for(const t of [1]){try{continue outer}finally{k='b'}}k='c'}",
);
emit("label-multiple", "let k='a';l1:l2:while(a){k='b';break l1}");
emit(
  "import-options",
  "let k='a';await import('data:text/javascript,export default 1',(k='b',{}));",
  { async: true },
);
emit(
  "spread-order",
  "let k='a';const it={*[Symbol.iterator](){k='b'}}; function f(){} f(...(k='c',it));",
);
assert.equal(new Set(programs.map((s) => s.id)).size, programs.length);
const encode = (x) => JSON.stringify(x);
const lines = (name) =>
  readFileSync(file(name), "utf8")
    .trim()
    .split("\n")
    .map((v) => JSON.parse(v));
if (!result) {
  mkdirSync(directory, { recursive: true });
  writeFileSync(file("sites.jsonl"), programs.map(encode).join("\n") + "\n");
  const all = [];
  for (const site of programs) {
    const plain = site.source.replace(/styles\[\/\*site\*\/(\w+)\]/u, "record($1)");
    assert.notEqual(plain, site.source);
    const compile = (s) => Function("record", '"use strict";' + s + ";return Card;");
    const programsToRun = [compile(site.source), compile(plain)];
    let dual = 0;
    for (const x of ["", "a", "b", "a b"])
      for (let g = 0; g < 8; g++)
        for (const n of [0, 1, 2, 4]) {
          const arg = [
            x,
            !!(g & 1),
            !!(g & 2),
            !!(g & 4),
            n,
            (fn) => (g & 4 ? fn() : undefined),
            x,
          ];
          const answers = [];
          for (const make of programsToRun) {
            const seen = [];
            function record(key) {
              seen.push(String(key));
              return "css";
            }
            const Card = make(record);
            const styles = new Proxy(Object.create(null), {
              get(_, name) {
                return record(name);
              },
            });
            try {
              answers.push([seen, await Card(styles, ...arg)]);
            } catch (e) {
              answers.push([seen, "throw", e.name]);
            }
          }
          assert.deepEqual(...answers);
          dual++;
          all.push({ id: site.id, x, g, n, keys: answers[0][0], threw: answers[0][1] === "throw" });
        }
    assert.equal(dual, 128);
  }
  writeFileSync(file("runtime.jsonl"), all.map(encode).join("\n") + "\n");
  console.log(
    "sites",
    programs.length,
    "executions",
    all.length,
    "reads",
    all.reduce((a, b) => a + b.keys.length, 0),
  );
} else {
  const actual = new Map(programs.map((s) => [s.id, []]));
  const expected = new Set();
  for (const { id } of programs)
    for (const x of ["", "a", "b", "a b"])
      for (let g = 0; g < 8; g++) for (const n of [0, 1, 2, 4]) expected.add(encode([id, x, g, n]));
  for (const row of lines("runtime.jsonl")) {
    assert(expected.delete(encode([row.id, row.x, row.g, row.n])), "duplicate or foreign runtime");
    assert.equal(row.threw, false, row.id);
    actual.get(row.id).push(...row.keys);
  }
  assert.equal(expected.size, 0, "missing executed program");
  const required = new Set([
    "literal",
    "ternary",
    "branch",
    "branch-shadow",
    "shadow-block",
    "branch-suffix",
    "branch-return",
    "alias",
    "compound",
    "sequence-after",
    "short",
    "short-inactive",
    "short-or",
    "nullish",
    "logical-assignment",
    "switch-break",
    "switch-test",
    "destructure",
    "destructure-sequence",
    "destructure-effect",
    "destructure-call",
    "destructure-object",
    "getter-unrelated",
    "capture",
    "callback-unrelated",
    "helper-throw",
    "helper-finally-write",
    "context",
    "mutual",
    "chain-0",
    "chain-1",
    "chain-2",
    "chain-4",
    "loop-init",
    "loop-test",
    "loop-continue",
    "do",
    "finally-return-throw",
    "catch-throw",
    "try-finally",
    "await-local",
    "dynamic-import",
    "boolean-a-a-&&",
    "boolean-a-a-||",
    "boolean-a-b-&&",
    "boolean-a-b-||",
    "boolean-a-c-&&",
    "boolean-a-c-||",
    "boolean-b-a-&&",
    "boolean-b-a-||",
    "boolean-b-b-&&",
    "boolean-b-b-||",
    "boolean-b-c-&&",
    "boolean-b-c-||",
    "boolean-c-a-&&",
    "boolean-c-a-||",
    "boolean-c-b-&&",
    "boolean-c-b-||",
    "boolean-c-c-&&",
    "boolean-c-c-||",
    "object-field-key",
    "arg-order",
    "empty-default",
    "recursive-constant",
    "label",
    "function-var",
    "optional-direct",
    "label-multiple",
  ]);
  for (const id of [
    "arrow",
    "compound-callee",
    "optional-inner",
    "label-continue-finally",
    "import-options",
    "inside-call",
    "inside-short",
  ])
    required.add(id);
  const errors = [];
  function holds(v, x) {
    if (!v) return null;
    switch (v.kind) {
      case "exact":
        return x === v.value;
      case "finiteSet":
        return v.values.includes(x);
      case "prefix":
        return x.startsWith(v.prefix);
      case "suffix":
        return x.endsWith(v.suffix);
      case "prefixSuffix":
        return x.startsWith(v.prefix) && x.endsWith(v.suffix) && x.length >= v.minLength;
      case "bottom":
        return false;
      case "top":
        return true;
      default:
        return null;
    }
  }
  const data = lines(result);
  assert.deepEqual(
    data.map((r) => r.id),
    programs.map((p) => p.id),
  );
  assert.deepEqual(lines("sites.jsonl"), programs);
  for (const arm of ["product", "replay", "oxc", "allTop"]) {
    const bad = [],
      finite = [],
      unsupported = [],
      unseen = [],
      over = [];
    let misses = 0,
      checked = 0;
    for (const row of data) {
      const keys = actual.get(row.id);
      const v =
        arm === "product"
          ? row.product.resolvedValue
          : arm === "allTop"
            ? { kind: "top" }
            : row[arm]?.value;
      if (!keys.length) {
        unseen.push(row.id);
        continue;
      }
      const errors = keys.filter((k) => holds(v, k) === false);
      if (keys.some((k) => holds(v, k) === null)) {
        unsupported.push(row.id);
        continue;
      }
      misses += errors.length;
      checked += keys.length;
      if (errors.length) bad.push([row.id, [...new Set(errors)], v]);
      else if (["exact", "finiteSet"].includes(v.kind)) {
        finite.push(row.id);
        if ((v.values ?? [v.value]).some((x) => !keys.includes(x))) over.push(row.id);
      }
    }
    console.log(arm, {
      checked,
      misses,
      bad: bad.length,
      finite: finite.length,
      unsupported: unsupported.length,
      over: over.length,
      unseen: unseen.length,
    });
    if (arm === "product" || arm === "replay") {
      assert.deepEqual(unseen, ["never"]);
      if (bad.length || unsupported.length) errors.push([arm, bad, unsupported]);
      const lost = [...required].filter((id) => !finite.includes(id));
      if (lost.length) errors.push([arm, "lost finite cases", lost]);
    }
    console.log(bad.map((v) => v[0]).join(" "));
    writeFileSync(
      file(result + "." + arm + ".json"),
      JSON.stringify({ checked, misses, bad, finite, unsupported, over, unseen }, null, 2),
    );
  }
  if (process.argv[4] !== "--baseline") assert.deepEqual(errors, []);
}
