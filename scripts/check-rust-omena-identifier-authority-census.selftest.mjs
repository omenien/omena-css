#!/usr/bin/env node

import {
  expectedRejection,
  partitionMutations,
  runMutationLanes,
} from "./lib/identifier-mutation-runner.mjs";
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir, availableParallelism } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const rawScanChecker = "scripts/check-rust-omena-syntax-authority-raw-scan-census.ts";
const identifierChecker = "scripts/check-rust-omena-identifier-authority-census.ts";
const identifierCheckerSource = readFileSync(path.join(repoRoot, identifierChecker), "utf8");
const retiredCarrierComparatorCertificateMarkers = [
  ["customPropertyFamily", "GuardSelectsBindings"].join(""),
  ["mechanicalCarrier", "NameDelegation"].join(""),
  ["OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_DELEGATION_", "GUARD_LAUNDERING"].join(""),
  ["OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_DELEGATION_", "GUARD_SHADOWING"].join(""),
];
const retainedCarrierComparatorCertificateMarkers =
  retiredCarrierComparatorCertificateMarkers.filter((marker) =>
    identifierCheckerSource.includes(marker),
  );
if (retainedCarrierComparatorCertificateMarkers.length > 0) {
  throw new Error(
    `retired carrier comparator lexical certificate remains: ${retainedCarrierComparatorCertificateMarkers.join(", ")}`,
  );
}
process.stdout.write(
  "ok   carrier comparator lexical certificate retired; guard laundering and shadowing targets are absent; pinned cargo product tests own semantics\n",
);
const generatedMatrixOnly = process.argv.includes("--generated-matrix-only");
const mutationPartitionCountVariable = "OMENA_IDENTIFIER_AUTHORITY_MUTATION_PARTITION_COUNT";
const mutationPartitionIndexVariable = "OMENA_IDENTIFIER_AUTHORITY_MUTATION_PARTITION_INDEX";
const mutationPartitionCountText = process.env[mutationPartitionCountVariable];
const mutationPartitionIndexText = process.env[mutationPartitionIndexVariable];
if ((mutationPartitionCountText === undefined) !== (mutationPartitionIndexText === undefined)) {
  throw new Error(
    `${mutationPartitionCountVariable} and ${mutationPartitionIndexVariable} must be paired`,
  );
}
const mutationPartitionCount = Number.parseInt(mutationPartitionCountText ?? "1", 10);
const mutationPartitionIndex = Number.parseInt(mutationPartitionIndexText ?? "0", 10);
if (
  !/^[1-3]$/u.test(mutationPartitionCountText ?? "1") ||
  !/^[0-2]$/u.test(mutationPartitionIndexText ?? "0") ||
  !Number.isSafeInteger(mutationPartitionCount) ||
  ![1, 2, 3].includes(mutationPartitionCount) ||
  !Number.isSafeInteger(mutationPartitionIndex) ||
  mutationPartitionIndex < 0 ||
  mutationPartitionIndex >= mutationPartitionCount
) {
  throw new Error(
    `invalid authority mutation partition ${mutationPartitionIndex}/${mutationPartitionCount}; supported counts are 1, 2, and 3`,
  );
}

const nightlySoakWorkflow = readFileSync(
  path.join(repoRoot, ".github/workflows/nightly-soak.yml"),
  "utf8",
);
const requiredMutationPartitionWiring = [
  "      matrix:\n        partition: [0, 1, 2]",
  `      ${mutationPartitionCountVariable}: 3`,
  `      ${mutationPartitionIndexVariable}: \${{ matrix.partition }}`,
  "pnpm omena-check run rust/omena-identifier-authority-mutations --summary",
];
for (const wiring of requiredMutationPartitionWiring) {
  if (!nightlySoakWorkflow.includes(wiring)) {
    throw new Error(`authority mutation nightly workflow partition wiring is absent: ${wiring}`);
  }
}

if (!generatedMatrixOnly) {
  const summaryTempRoot = mkdtempSync(path.join(tmpdir(), "omena-authority-summary-"));
  const summaryPath = path.join(summaryTempRoot, "summary.json");
  try {
    const summaryRun = spawnSync(
      process.execPath,
      [
        "--import",
        "tsx",
        "packages/check-orchestrator/src/cli/main.ts",
        "run",
        "docs/version-strings",
        "--summary",
      ],
      {
        cwd: repoRoot,
        encoding: "utf8",
        env: {
          ...process.env,
          OMENA_CHECK_SUMMARY_JSON: summaryPath,
          [mutationPartitionCountVariable]: "3",
          [mutationPartitionIndexVariable]: "2",
        },
      },
    );
    if (summaryRun.status !== 0) {
      throw new Error(
        `summary partition fixture failed (${summaryRun.status}):\n${summaryRun.stdout}${summaryRun.stderr}`,
      );
    }
    const summary = JSON.parse(readFileSync(summaryPath, "utf8"));
    const actualPartition = JSON.stringify(summary.runnerPartition);
    const expectedPartition = JSON.stringify({
      kind: "identifier-authority-mutation",
      index: 2,
      count: 3,
    });
    if (actualPartition !== expectedPartition) {
      throw new Error(
        `summary artifact lost mutation partition identity: expected ${expectedPartition}, got ${actualPartition}`,
      );
    }
  } finally {
    rmSync(summaryTempRoot, { recursive: true, force: true });
  }
}

const generatedOrigins = [
  "field-access",
  "tuple-field-access",
  "bare-parameter",
  "fqn-parameter",
  "alias-parameter",
  "generic-bound-parameter",
  "self-receiver",
  "closure-inferred",
  "for-loop-binding",
  "while-let-binding",
  "if-let-binding",
  "let-else-binding",
  "let-chain-binding",
  "match-arm-binding",
  "at-binding",
  "or-pattern-binding",
  "struct-destructuring",
  "tuple-destructuring",
  "slice-pattern",
  "two-statement-local",
  "wrapper-function",
  "two-step-wrapper",
  "trait-method-return",
  "accessor-return-inline",
  "macro-rules-body",
  "named-escape",
];
const generatedComparisonGrammars = [
  "binary-eq",
  "binary-ne",
  "method-eq",
  "method-ne",
  "eq-ignore-ascii-case",
  "cmp-is-eq",
  "partial-cmp-is-eq",
  "ufcs-str-eq",
  "ufcs-partial-eq",
  "map-insert",
  "map-get",
  "map-entry",
  "map-contains-key",
  "map-remove",
  "set-insert",
  "set-get",
  "set-contains",
  "set-remove",
  "sort",
  "sort-by",
  "sort-by-key",
  "sort-by-cached-key",
  "sort-unstable",
  "sort-unstable-by",
  "sort-unstable-by-key",
  "dedup",
  "dedup-by",
  "dedup-by-key",
  "binary-search",
  "binary-search-by",
  "binary-search-by-key",
  "match-literal",
  "matches-literal",
  "to-ascii-lowercase-fold",
  "to-uppercase-fold",
  "to-lowercase-fold",
  "strip-prefix-normalize",
  "trim-matches-normalize",
  "entry-format-key",
  "manual-partialeq-newtype",
  "manual-hash-newtype",
  "macro-rules-compare",
  "derived-ord-sort",
  "write-into-buffer-compare",
  "map-to-string-collect-sort",
  "chars-eq",
  "bytes-eq",
  "len-and-starts-with",
  "depth-two-return-compare",
  "argument-position-compare",
];
const generatedPositions = ["same-file", "cross-file", "authority-zero-file"];
const generatedEscapeGrammars = [
  "write-into-call",
  "write-into-ufcs",
  "write-into-fn-pointer",
  "render-authored-helper",
  "serde-json-to-string",
  "serde-json-to-string-pretty",
  "serde-json-to-vec",
  "serde-json-to-vec-pretty",
  "serde-json-to-writer",
  "serde-json-to-writer-pretty",
  "serde-json-to-value",
  "serde-json-value-to-string",
  "json-macro",
  "serde-yaml-to-string",
  "serde-yaml-to-writer",
  "toml-to-string",
  "toml-to-string-pretty",
  "toml-value-to-string",
  "toml-serializer",
  "serde-wasm-bindgen-to-value",
  "serialize-method-call",
  "napi-serde-egress",
  "serializer-impl",
  "debug-format-spec",
  "debug-fmt-ufcs",
  "dbg-macro",
  "format-args-debug",
  "write-debug",
  "writeln-debug",
  "tracing-debug-sigil",
  "aliased-escape-path",
  "serde-json-serializer",
  "serde-json-value-serializer",
  "serde-yaml-to-value",
  "serde-yaml-serializer",
  "serde-yaml-value-serializer",
  "toml-value-serializer",
  "serde-wasm-bindgen-serializer",
];

const pinnedOriginBaseline = [
  "field-access",
  "bare-parameter",
  "fqn-parameter",
  "alias-parameter",
  "closure-inferred",
  "two-statement-local",
  "wrapper-function",
  "named-escape",
];
const pinnedComparisonBaseline = generatedComparisonGrammars.slice(0, 33);
const axisBaselines = {
  origins: "7976976895e7c7c6e6041b58cc4738c1a85b321a9fdd5828489591dc89ada27d",
  comparisons: "4f0b68e1929f55090fddf2560e81fd292006d390ac1a5ec94c5ad32b3b26c19e",
  positions: "ffd26a47bdfef655e9e2cafa05f544deb48354f1153ab53ced4f88285008744e",
};

function vectorComparisonBody(operation) {
  return `{ let mut values: Vec<String> = Vec::new(); values.push(value); ${operation}; true }`;
}

function mapComparisonBody(operation) {
  return `{ let mut values: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new(); values.insert(value, 1); ${operation}; true }`;
}

function comparisonBody(grammar) {
  switch (grammar) {
    case "binary-eq":
      return "value == expected";
    case "binary-ne":
      return "value != expected";
    case "method-eq":
      return "value.eq(expected)";
    case "method-ne":
      return "value.ne(expected)";
    case "eq-ignore-ascii-case":
      return "value.eq_ignore_ascii_case(expected)";
    case "cmp-is-eq":
      return "value.cmp(&expected.to_string()).is_eq()";
    case "partial-cmp-is-eq":
      return "value.partial_cmp(&expected.to_string()).is_some_and(std::cmp::Ordering::is_eq)";
    case "ufcs-str-eq":
      return "str::eq(value.as_str(), expected)";
    case "ufcs-partial-eq":
      return "PartialEq::eq(&value, &expected.to_string())";
    case "map-insert":
      return "{ let mut values: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new(); values.insert(value, 1); true }";
    case "map-get":
      return mapComparisonBody("let _ = values.get(expected)");
    case "map-entry":
      return mapComparisonBody("let _ = values.entry(expected.to_string())");
    case "map-contains-key":
      return mapComparisonBody("let _ = values.contains_key(expected)");
    case "map-remove":
      return mapComparisonBody("let _ = values.remove(expected)");
    case "set-insert":
      return "{ let mut values: std::collections::BTreeSet<String> = std::collections::BTreeSet::new(); values.insert(value); true }";
    case "set-get":
      return "{ let mut values: std::collections::BTreeSet<String> = std::collections::BTreeSet::new(); values.insert(value); let _ = values.get(expected); true }";
    case "set-contains":
      return "{ let mut values: std::collections::BTreeSet<String> = std::collections::BTreeSet::new(); values.insert(value); let _ = values.contains(expected); true }";
    case "set-remove":
      return "{ let mut values: std::collections::BTreeSet<String> = std::collections::BTreeSet::new(); values.insert(value); let _ = values.remove(expected); true }";
    case "sort":
      return vectorComparisonBody("values.sort() ");
    case "sort-by":
      return vectorComparisonBody("values.sort_by(|left, right| left.cmp(right))");
    case "sort-by-key":
      return vectorComparisonBody("values.sort_by_key(|item| item.clone())");
    case "sort-by-cached-key":
      return vectorComparisonBody("values.sort_by_cached_key(|item| item.clone())");
    case "sort-unstable":
      return vectorComparisonBody("values.sort_unstable() ");
    case "sort-unstable-by":
      return vectorComparisonBody("values.sort_unstable_by(|left, right| left.cmp(right))");
    case "sort-unstable-by-key":
      return vectorComparisonBody("values.sort_unstable_by_key(|item| item.clone())");
    case "dedup":
      return vectorComparisonBody("values.dedup() ");
    case "dedup-by":
      return vectorComparisonBody("values.dedup_by(|left, right| left == right)");
    case "dedup-by-key":
      return vectorComparisonBody("values.dedup_by_key(|item| item.clone())");
    case "binary-search":
      return vectorComparisonBody("let _ = values.binary_search(&expected.to_string())");
    case "binary-search-by":
      return vectorComparisonBody(
        "let _ = values.binary_search_by(|item| item.as_str().cmp(expected))",
      );
    case "binary-search-by-key":
      return vectorComparisonBody(
        "let _ = values.binary_search_by_key(&expected.to_string(), |item| item.clone())",
      );
    case "match-literal":
      return 'match value.as_str() { "--token" => true, _ => false }';
    case "matches-literal":
      return 'matches!(value.as_str(), "--token")';
    case "to-ascii-lowercase-fold":
      return "value.to_ascii_lowercase() == expected";
    case "to-uppercase-fold":
      return "value.to_uppercase() == expected";
    case "to-lowercase-fold":
      return "value.to_lowercase() == expected";
    case "strip-prefix-normalize":
      return 'value.strip_prefix("--").unwrap_or(value.as_str()) == expected';
    case "trim-matches-normalize":
      return "value.trim_matches('-') == expected";
    case "entry-format-key":
      return '{ let mut values = std::collections::BTreeMap::new(); values.entry(format!("{value}")).or_insert(1); true }';
    case "manual-partialeq-newtype":
      return "ManualPropertyText(value).eq(&ManualPropertyText(expected.to_string()))";
    case "manual-hash-newtype":
      return "{ let mut state = std::collections::hash_map::DefaultHasher::new(); ManualPropertyText(value).hash(&mut state); state.finish() == 0 }";
    case "macro-rules-compare":
      return "raw_property_compare!(value, expected)";
    case "derived-ord-sort":
      return "{ let mut values = vec![DerivedPropertyText(value)]; values.sort(); true }";
    case "write-into-buffer-compare":
      return "{ let mut rendered = String::new(); let _ = std::fmt::Write::write_str(&mut rendered, value.as_str()); rendered == expected }";
    case "map-to-string-collect-sort":
      return "{ let mut values = [value].into_iter().map(ToString::to_string).collect::<Vec<_>>(); values.sort(); true }";
    case "chars-eq":
      return "value.chars().eq(expected.chars())";
    case "bytes-eq":
      return "value.bytes().eq(expected.bytes())";
    case "len-and-starts-with":
      return "value.len() == expected.len() && value.starts_with(expected)";
    case "depth-two-return-compare":
      return "compare_depth_two(pass_depth_one(value), expected)";
    case "argument-position-compare":
      return "compare_argument_position(value, expected)";
    default:
      throw new Error(`unknown generated comparison grammar: ${grammar}`);
  }
}

function originBinding(origin, carrierType) {
  switch (origin) {
    case "field-access":
      return "let authored = &carrier.property;";
    case "tuple-field-access":
      return "let authored = &tuple_carrier.0;";
    case "bare-parameter":
      return "let authored = property;";
    case "fqn-parameter":
      return "let authored = fqn_property;";
    case "alias-parameter":
      return "let authored = alias_property;";
    case "generic-bound-parameter":
      return "let authored = generic_property.as_ref();";
    case "self-receiver":
      return "let authored = &self_value.property;";
    case "closure-inferred":
      return "let authored = carriers.iter().map(|carrier| &carrier.property).next().unwrap();";
    case "for-loop-binding":
      return "let mut authored = property; for carrier in carriers { authored = &carrier.property; break; }";
    case "while-let-binding":
      return "let mut iterator = carriers.iter(); let authored = while let Some(carrier) = iterator.next() { break &carrier.property; };";
    case "if-let-binding":
      return "let authored = if let Some(carrier) = carriers.first() { &carrier.property } else { property };";
    case "let-else-binding":
      return "let Some(carrier) = carriers.first() else { return false; }; let authored = &carrier.property;";
    case "let-chain-binding":
      return "let authored = if let Some(carrier) = carriers.first() && let true = !carrier.property.is_empty() { &carrier.property } else { property };";
    case "match-arm-binding":
      return "let authored = match carriers.first() { Some(carrier) => &carrier.property, None => property };";
    case "at-binding":
      return "let authored_carrier @ _ = carrier; let authored = &authored_carrier.property;";
    case "or-pattern-binding":
      return "let authored = match (Some(carrier), Some(carrier)) { (Some(bound), _) | (_, Some(bound)) if carriers.is_empty() => &bound.property, _ => property };";
    case "struct-destructuring":
      return `let ${carrierType} { property: authored } = carrier;`;
    case "tuple-destructuring":
      return "let (authored, _) = (&tuple_carrier.0, 0_u8);";
    case "slice-pattern":
      return "let authored = match carriers { [first, ..] => &first.property, [] => property };";
    case "two-statement-local":
      return "let first = &carrier.property; let authored = first;";
    case "wrapper-function":
      return "let authored = authored_wrapper(&carrier.property);";
    case "two-step-wrapper":
      return "let authored = authored_wrapper_two(authored_wrapper_one(&carrier.property));";
    case "trait-method-return":
      return "let authored = AuthoredAccess::authored(carrier);";
    case "accessor-return-inline":
      return "let authored = carrier.authored();";
    case "macro-rules-body":
      return "let authored = authored_from_macro!(carrier);";
    case "named-escape":
      return "let authored = named_authored_escape(&carrier.property);";
    default:
      throw new Error(`unknown generated origin: ${origin}`);
  }
}

function escapeBody(escape) {
  switch (escape) {
    case "write-into-call":
      return "let mut value = String::new(); authored.write_into(&mut value).unwrap();";
    case "write-into-ufcs":
      return "let mut value = String::new(); AuthoredPropertyTextV0::write_into(authored, &mut value).unwrap();";
    case "write-into-fn-pointer":
      return "let emit = AuthoredPropertyTextV0::write_into; let mut value = String::new(); emit(authored, &mut value).unwrap();";
    case "render-authored-helper":
      return "let mut value = String::new(); render_authored(authored, &mut value).unwrap();";
    case "serde-json-to-string":
      return "let value = serde_json::to_string(authored).unwrap();";
    case "serde-json-to-string-pretty":
      return "let value = serde_json::to_string_pretty(authored).unwrap();";
    case "serde-json-to-vec":
      return "let value = String::from_utf8(serde_json::to_vec(authored).unwrap()).unwrap();";
    case "serde-json-to-vec-pretty":
      return "let value = String::from_utf8(serde_json::to_vec_pretty(authored).unwrap()).unwrap();";
    case "serde-json-to-writer":
      return "let mut bytes = Vec::new(); serde_json::to_writer(&mut bytes, authored).unwrap(); let value = String::from_utf8(bytes).unwrap();";
    case "serde-json-to-writer-pretty":
      return "let mut bytes = Vec::new(); serde_json::to_writer_pretty(&mut bytes, authored).unwrap(); let value = String::from_utf8(bytes).unwrap();";
    case "serde-json-to-value":
      return "let value = serde_json::to_value(authored).unwrap().to_string();";
    case "serde-json-value-to-string":
      return "let json_value = serde_json::to_value(authored).unwrap(); let value = serde_json::Value::to_string(&json_value);";
    case "json-macro":
      return "let value = serde_json::json!(authored).to_string();";
    case "serde-yaml-to-string":
      return "let value = serde_yaml_ng::to_string(authored).unwrap();";
    case "serde-yaml-to-writer":
      return "let mut bytes = Vec::new(); serde_yaml_ng::to_writer(&mut bytes, authored).unwrap(); let value = String::from_utf8(bytes).unwrap();";
    case "toml-to-string":
      return "let value = toml::to_string(authored).unwrap();";
    case "toml-to-string-pretty":
      return "let value = toml::to_string_pretty(authored).unwrap();";
    case "toml-value-to-string":
      return "let value = toml::Value::try_from(authored).unwrap().to_string();";
    case "toml-serializer":
      return "let value = authored.serialize(toml::Serializer::new(String::new())).unwrap();";
    case "serde-wasm-bindgen-to-value":
      return "let value = serde_wasm_bindgen::to_value(authored).unwrap();";
    case "serialize-method-call":
      return "let serializer = product_serializer(); let value = authored.serialize(serializer).unwrap().to_string();";
    case "napi-serde-egress":
      return "let value = napi_serde_egress(authored);";
    case "serializer-impl":
      return "let value = product_serializer_impl(authored);";
    case "debug-format-spec":
      return 'let value = format!("{authored:#?}");';
    case "debug-fmt-ufcs":
      return "let mut value = String::new(); std::fmt::Debug::fmt(authored, &mut value).unwrap();";
    case "dbg-macro":
      return 'let value = format!("{:?}", dbg!(authored));';
    case "format-args-debug":
      return 'let value = std::fmt::format(format_args!("{authored:?}"));';
    case "write-debug":
      return 'let mut value = String::new(); let _ = write!(&mut value, "{authored:?}");';
    case "writeln-debug":
      return 'let mut value = String::new(); let _ = writeln!(&mut value, "{authored:#?}");';
    case "tracing-debug-sigil":
      return "let value = tracing_debug_value(debug = ?authored);";
    case "aliased-escape-path":
      return "use serde_json::to_string as encode_authored; let value = encode_authored(authored).unwrap();";
    case "serde-json-serializer":
      return "let mut bytes = Vec::new(); let mut serializer = serde_json::Serializer::new(&mut bytes); authored.serialize(&mut serializer).unwrap(); let value = String::from_utf8(bytes).unwrap();";
    case "serde-json-value-serializer":
      return "let value = authored.serialize(serde_json::value::Serializer).unwrap().to_string();";
    case "serde-yaml-to-value":
      return "let value = serde_yaml_ng::to_value(authored).unwrap().to_string();";
    case "serde-yaml-serializer":
      return "let mut out = String::new(); let serializer = serde_yaml_ng::Serializer::new(&mut out); let value = authored.serialize(serializer).unwrap().to_string();";
    case "serde-yaml-value-serializer":
      return "let value = authored.serialize(serde_yaml_ng::value::Serializer).unwrap().to_string();";
    case "toml-value-serializer":
      return "let value = authored.serialize(toml::ser::ValueSerializer::new()).unwrap().to_string();";
    case "serde-wasm-bindgen-serializer":
      return "let serializer = serde_wasm_bindgen::Serializer::json_compatible(); let value = authored.serialize(&serializer).unwrap();";
    default:
      throw new Error(`unknown generated escape grammar: ${escape}`);
  }
}

function generatedCellSource(functionName, origin, carrierType, grammar, escape) {
  const operation = comparisonBody(grammar);
  const production = originBinding(origin, carrierType);
  const escaping = escape ? escapeBody(escape) : escapeBody("render-authored-helper");
  return `fn ${functionName}<T: AsRef<AuthoredPropertyTextV0>>(carrier: &${carrierType}, tuple_carrier: &(AuthoredPropertyTextV0, u8), carriers: &[${carrierType}], property: &AuthoredPropertyTextV0, fqn_property: &omena_syntax::ident::AuthoredPropertyTextV0, alias_property: &AuthoredText, generic_property: T, self_value: &${carrierType}, expected: &str) -> bool { ${production} ${escaping} ${operation} }`;
}

function generatedMatrixManifest() {
  const sources = [];
  const fullProductCells = [];
  const escapeCoveringCells = [];
  for (const [positionIndex, position] of generatedPositions.entries()) {
    const carrierName = `GeneratedPropertyCarrier${positionIndex}`;
    const carrierPath =
      position === "cross-file"
        ? "rust/crates/omena-cascade/src/generated_property_matrix_axis_order.rs"
        : `rust/crates/omena-query/src/generated_property_matrix_${positionIndex}.rs`;
    const consumerPath =
      position === "cross-file"
        ? "rust/crates/omena-cascade/src/generated_property_matrix_ranking.rs"
        : carrierPath;
    const prelude = `use omena_syntax::ident::AuthoredPropertyTextV0;\nuse omena_syntax::ident::AuthoredPropertyTextV0 as AuthoredText;\nstruct ${carrierName} { property: AuthoredPropertyTextV0 }\n`;
    if (carrierPath !== consumerPath) sources.push({ relativePath: carrierPath, source: prelude });
    const functions = [];
    for (const [originIndex, origin] of generatedOrigins.entries()) {
      for (const [grammarIndex, grammar] of generatedComparisonGrammars.entries()) {
        const functionName = `generated_property_full_${positionIndex}_${originIndex}_${grammarIndex}`;
        fullProductCells.push({ functionName, origin, comparison: grammar, position });
        functions.push(generatedCellSource(functionName, origin, carrierName, grammar));
      }
    }
    for (const [escapeIndex, escape] of generatedEscapeGrammars.entries()) {
      for (const [grammarIndex, grammar] of generatedComparisonGrammars.entries()) {
        const originIndex = grammarIndex % generatedOrigins.length;
        const targetPositionIndex = grammarIndex % generatedPositions.length;
        if (targetPositionIndex !== positionIndex) continue;
        const origin = generatedOrigins[originIndex];
        const functionName = `generated_property_escape_${positionIndex}_${escapeIndex}_${grammarIndex}`;
        escapeCoveringCells.push({
          functionName,
          escape,
          origin,
          comparison: grammar,
          position,
        });
        functions.push(generatedCellSource(functionName, origin, carrierName, grammar, escape));
      }
    }
    sources.push({
      relativePath: consumerPath,
      source: `${carrierPath === consumerPath ? prelude : `use crate::axis_order::${carrierName};\nuse omena_syntax::ident::AuthoredPropertyTextV0;\nuse omena_syntax::ident::AuthoredPropertyTextV0 as AuthoredText;\n`}\n${functions.join("\n")}`,
    });
  }
  return {
    schemaVersion: "1",
    axes: {
      origins: generatedOrigins,
      comparisons: generatedComparisonGrammars,
      positions: generatedPositions,
      escapes: generatedEscapeGrammars,
      pinnedOriginBaseline,
      pinnedComparisonBaseline,
      axisBaselines,
    },
    sources,
    fullProductCells,
    escapeCoveringCells,
  };
}

const refusal = {
  token: "parser syntax-token case comparisons must route through matches_ignore_ascii_case",
  exemption:
    "named token-case exemption must resolve exactly once: rust/crates/omena-parser/src/extension.rs#at_rule_spec.to_ascii_lowercase",
  less: "legacy Less statement splitting must remain behind one named module-interface seam",
  selector: "selector canonicalization must have exactly one CanonicalSelectorAst authority",
  sealed: "SelectorCanonicalIdentityV0 construction must not bypass its sealed constructor",
  report: "the selector report must bind every projected name through the CST authority",
  nesting: "nesting expansion must not retain raw replace('&', ...) sites",
  classEq: "ClassNameV0 derives must not expose structural equality or ordering",
  unclassified:
    "identifier authority census found unclassified sites; route or exempt each site explicitly",
  rawProperty:
    "property identity census found raw-string identity sites; convert each boundary to PropertyNameV0 or a sealed canonical key",
  preserveCase: "custom property canonicalization must preserve decoded case",
  decoder: "property identity must share the CSS identifier escape decoder",
  stale: "identifier authority census is stale; review new sites before regeneration",
  canonical:
    "residual class inventory changed for canonical-text-carrier; rerun only after review with --accept-inventory-change",
  entry:
    "residual class inventory changed for entry-parameter; rerun only after review with --accept-inventory-change",
  literal:
    "residual class inventory changed for static-standard-literal; rerun only after review with --accept-inventory-change",
  nonProperty:
    "residual class inventory changed for non-property; rerun only after review with --accept-inventory-change",
  consumers:
    "residual raw-property carriers have identity-shaped consumers; add a sealed key to each carrier and migrate those consumers",
  origin:
    "consumerless residual carrier binding-form audit must equal the authored origin axis byte-for-byte",
  inventory:
    "authored escape inventory gained 1 site(s); review each site and rerun with --accept-inventory-change",
  writeInto:
    "write_into site inventory changed; rerun only after review with --accept-inventory-change",
  leaf: "external leaf type inventory changed; rerun only after review with --accept-inventory-change",
  tainted: "authored-bearing escape result reached a property identity operation",
  derived:
    "authored-bearing carrier regained derived identity: rust/crates/omena-cascade/src/axis_order.rs:InjectedDerivedAuthoredCarrier:PartialEq, Eq",
  selectorSort:
    "write_into escape reached an unresolved sink: rust/crates/omena-query/src/style/source_refs.rs:#:summarize_omena_query_style_selector_definitions",
  sink: "write_into escape reached an unresolved sink: rust/crates/omena-cascade/src/axis_order.rs:#:injected_unresolved_write_into_sink",
  receiver: "authored-bearing escape reached a mutation outside the closed std receiver table",
  carrierBoundary:
    "counted cannotSee boundary increased: carrier-comparator-product-test-boundary baseline=2 current=3",
  needle: "source needle locator selected its own call instead of the mechanism",
  serde:
    "serde front-end dependency is not registered as an escape family or a named non-egress helper",
  zeroBranch: "zero-branch evidence gate is absent from the generated check registry",
  cfgMask: "authored escape identity flow inventory retained rows on #[cfg(test)]-masked lines",
  comparisonBoundary:
    "counted cannotSee boundary increased: collection-callback-comparison-grammar baseline=0 current=1",
};

// Rounded relative durations from the e34362560 full isolated replay. Weights
// affect the order only. Each probe still owns an independent expected refusal.
const redCases = [
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_RAW_SCAN",
    [],
    "the decrease-only census cannot adopt new raw syntax scan sites",
    3,
  ],
  [rawScanChecker, "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_TOKEN_CASE_COMPARE", [], refusal.token, 3],
  [rawScanChecker, "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_LEXER_CASE_COMPARE", [], refusal.token, 3],
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_TOKEN_CASE_EXEMPTION_DRIFT",
    [],
    refusal.exemption,
    3,
  ],
  [rawScanChecker, "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_LESS_SCANNER_CALL", [], refusal.less, 3],
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_CLASS_SCANNER",
    [],
    "the decrease-only census cannot adopt new class selector scanner sites",
    3,
  ],
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_SECOND_SELECTOR_AUTHORITY",
    [],
    refusal.selector,
    3,
  ],
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_SELECTOR_REPORT_STRUCT_LITERAL",
    [],
    refusal.sealed,
    3,
  ],
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_SELECTOR_REPORT_AUTHORITY_SEVERANCE",
    [],
    refusal.report,
    3,
  ],
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_RAW_NESTING_REPLACE",
    [],
    refusal.nesting,
    3,
  ],
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_RAW_NESTING_REPLACE_DOUBLE_QUOTE",
    [],
    refusal.nesting,
    3,
  ],
  [
    rawScanChecker,
    "OMENA_SYNTAX_AUTHORITY_TEST_INJECT_RAW_NESTING_REPLACEN",
    [],
    refusal.nesting,
    3,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CLASSNAME_EQUALITY",
    [],
    refusal.classEq,
    2,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_EGRESS",
    [],
    refusal.unclassified,
    35,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_EGRESS",
    ["--write"],
    refusal.unclassified,
    34,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_LABELLED_COMPARISON",
    [],
    refusal.unclassified,
    35,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PREDICATE_COPY",
    [],
    refusal.unclassified,
    36,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PREDICATE_COPY_EXPLICIT",
    [],
    refusal.unclassified,
    36,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PREDICATE_COPY_REVERSED",
    [],
    refusal.unclassified,
    36,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_STRUCTURAL_EQUALITY",
    [],
    refusal.rawProperty,
    53,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_ROUNDTRIP_EQUALITY",
    [],
    refusal.rawProperty,
    53,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_RAW_MAP",
    [],
    refusal.rawProperty,
    54,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_RAW_CANONICALIZATION",
    [],
    refusal.rawProperty,
    44,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_FQN_RAW_MAP",
    [],
    refusal.rawProperty,
    44,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_VALUES_RAW_MAP",
    [],
    refusal.rawProperty,
    43,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_SAME_LINE_RAW_OPERATION",
    [],
    refusal.rawProperty,
    41,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_NEW_FILE_RAW_COMPARISON",
    [],
    refusal.rawProperty,
    41,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_NEW_FILE_RAW_CANONICALIZATION",
    [],
    refusal.rawProperty,
    41,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_TRIM_CHAIN",
    [],
    refusal.rawProperty,
    41,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_CONTEXT_RAW_OPERATIONS",
    [],
    refusal.rawProperty,
    42,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_CASE_FOLD",
    [],
    refusal.preserveCase,
    5,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_DECODE_NEUTER",
    [],
    refusal.decoder,
    5,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_UPPERCASE_TRANSFORM",
    [],
    refusal.rawProperty,
    62,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_TRIM_MATCHES_TRANSFORM",
    [],
    refusal.rawProperty,
    48,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_STRIP_PREFIX_TRANSFORM",
    [],
    refusal.rawProperty,
    47,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_KEYED_CARRIER_WITHOUT_JOIN",
    [],
    refusal.unclassified,
    42,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_KEYED_CARRIER_WITH_JOIN",
    [],
    refusal.unclassified,
    39,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CONTAINER_PREDICATE_REVERT",
    [],
    refusal.stale,
    43,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CANONICAL_VECTOR_CARRIER",
    [],
    refusal.stale,
    44,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CANONICAL_VECTOR_CARRIER",
    ["--write"],
    refusal.canonical,
    41,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_ENTRY_PARAMETER_INVENTORY",
    ["--write"],
    refusal.entry,
    39,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_STATIC_LITERAL_INVENTORY",
    ["--write"],
    refusal.literal,
    39,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_NON_PROPERTY_INVENTORY",
    ["--write"],
    refusal.nonProperty,
    38,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_IDENTITY_CONSUMER",
    [],
    refusal.consumers,
    41,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_DROP_RESIDUAL_EMPTY_BINDING_FORM",
    [],
    refusal.origin,
    39,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_SANCTIONED_ESCAPE_INVENTORY",
    ["--write"],
    refusal.inventory,
    92,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_WRITE_INTO_INVENTORY",
    ["--write"],
    refusal.writeInto,
    47,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_EXTERNAL_LEAF_INVENTORY",
    ["--write"],
    refusal.leaf,
    53,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_WRAPPER_ESCAPE_IDENTITY",
    [],
    refusal.tainted,
    57,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_CONTAINER_ESCAPE_IDENTITY",
    [],
    refusal.tainted,
    43,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_NAME_ESCAPE_IDENTITY",
    [],
    refusal.tainted,
    34,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_DERIVED_CARRIER_IDENTITY",
    [],
    refusal.derived,
    34,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RAW_SELECTOR_DEFINITION_SORT",
    [],
    refusal.selectorSort,
    33,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RAW_TRANSFORM_NODE_SORT",
    [],
    refusal.tainted,
    33,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_INLINE_ESCAPE_IDENTITIES",
    [],
    refusal.tainted,
    32,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PATTERN_ESCAPE_IDENTITIES",
    [],
    refusal.tainted,
    32,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_NESTED_ESCAPE_IDENTITIES",
    [],
    refusal.tainted,
    31,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_MULTILINE_DEBUG_ESCAPE_IDENTITY",
    [],
    refusal.tainted,
    30,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_ESCAPE_ALIAS_AND_CALL_IDENTITIES",
    [],
    refusal.tainted,
    30,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNRESOLVED_WRITE_INTO_SINK",
    [],
    refusal.sink,
    31,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CFG_NOT_TEST_ESCAPE_IDENTITY",
    [],
    refusal.tainted,
    30,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CONTAINER_MUTATION_ESCAPE_IDENTITIES",
    [],
    refusal.tainted,
    31,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNSUPPORTED_RECEIVER_MUTATION",
    [],
    refusal.receiver,
    32,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_FIELD_IDENTITY_CONSUMER",
    [],
    refusal.rawProperty,
    37,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_FIELD_FLOW_IDENTITIES",
    [],
    refusal.tainted,
    31,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_COMPARATOR_BOUNDARY_GROWTH",
    [],
    refusal.carrierBoundary,
    66,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_SOURCE_NEEDLE_SELF_REFERENCE_FILTER",
    [],
    refusal.needle,
    1,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNQUALIFIED_CARRIER_ESCAPE_IDENTITY",
    [],
    refusal.tainted,
    30,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_OUT_PARAMETER_ESCAPE_IDENTITY",
    [],
    refusal.tainted,
    30,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_ARGUMENT_PARAMETER_ESCAPE_IDENTITY",
    [],
    refusal.tainted,
    29,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_WRITE_MACRO_DEBUG_ESCAPE_IDENTITIES",
    [],
    refusal.tainted,
    30,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNREGISTERED_SERDE_FRONTEND",
    [],
    refusal.serde,
    1,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_ZERO_BRANCH_GATE_REGISTRY_ENTRY",
    [],
    refusal.zeroBranch,
    36,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_INVENTORY_BUILD_CFG_MASK",
    [],
    refusal.cfgMask,
    31,
  ],
  [
    identifierChecker,
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_COUNTED_BOUNDARY_GROWTH",
    [],
    refusal.comparisonBoundary,
    71,
  ],
];

const requiredMutationReceipts = new Map([
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_KEYED_CARRIER_WITHOUT_JOIN\0",
    ["residualKeyedCarrierWithoutJoin=inventoried"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_KEYED_CARRIER_WITH_JOIN\0",
    ["residualKeyedCarrierWithJoin=inventoried", "rawPropertyIdentitySiteCount="],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CONTAINER_PREDICATE_REVERT\0",
    ["knownAuthoredVectorCarrier=missing-after-container-predicate-revert"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CANONICAL_VECTOR_CARRIER\0",
    ["canonicalVectorCarrier=p-canonical:R4"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CANONICAL_VECTOR_CARRIER\0--write",
    [
      "canonicalVectorCarrier=p-canonical:R4",
      "residual class inventory changed for canonical-text-carrier",
    ],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_ENTRY_PARAMETER_INVENTORY\0--write",
    ["residual class inventory changed for entry-parameter"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_STATIC_LITERAL_INVENTORY\0--write",
    ["residual class inventory changed for static-standard-literal"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_NON_PROPERTY_INVENTORY\0--write",
    ["residual class inventory changed for non-property"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_SANCTIONED_ESCAPE_INVENTORY\0--write",
    ["authored escape inventory gained"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_DROP_RESIDUAL_EMPTY_BINDING_FORM\0",
    [
      "consumerless residual carrier binding-form audit must equal the authored origin axis byte-for-byte",
    ],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_WRITE_INTO_INVENTORY\0--write",
    ["write_into site inventory changed"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_EXTERNAL_LEAF_INVENTORY\0--write",
    ["external leaf type inventory changed"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_WRAPPER_ESCAPE_IDENTITY\0",
    ["authoredEscapeIdentityViolationCount=1", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_CONTAINER_ESCAPE_IDENTITY\0",
    ["authoredEscapeIdentityViolationCount=1", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_NAME_ESCAPE_IDENTITY\0",
    ["authoredEscapeIdentityViolationCount=1", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_DERIVED_CARRIER_IDENTITY\0",
    ["authored-bearing carrier regained derived identity"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RAW_SELECTOR_DEFINITION_SORT\0",
    [
      "unresolvedWriteIntoSiteCount=1",
      "summarize_omena_query_style_selector_definitions",
      "write_into escape reached an unresolved sink",
    ],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RAW_TRANSFORM_NODE_SORT\0",
    ["authoredEscapeIdentityViolationCount=1", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_INLINE_ESCAPE_IDENTITIES\0",
    ["authoredEscapeIdentityViolationCount=5", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PATTERN_ESCAPE_IDENTITIES\0",
    ["authoredEscapeIdentityViolationCount=6", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_NESTED_ESCAPE_IDENTITIES\0",
    ["authoredEscapeIdentityViolationCount=4", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_MULTILINE_DEBUG_ESCAPE_IDENTITY\0",
    ["authoredEscapeIdentityViolationCount=1", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_ESCAPE_ALIAS_AND_CALL_IDENTITIES\0",
    ["authoredEscapeIdentityViolationCount=5", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNRESOLVED_WRITE_INTO_SINK\0",
    ["unresolvedWriteIntoSiteCount=1", "write_into escape reached an unresolved sink"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CFG_NOT_TEST_ESCAPE_IDENTITY\0",
    ["authoredEscapeIdentityViolationCount=1", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CONTAINER_MUTATION_ESCAPE_IDENTITIES\0",
    ["authoredEscapeIdentityViolationCount=17", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNSUPPORTED_RECEIVER_MUTATION\0",
    ["authored-bearing escape reached a mutation outside the closed std receiver table"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_FIELD_IDENTITY_CONSUMER\0",
    ["rawPropertyIdentitySiteCount=2", "property identity census found raw-string identity sites"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_FIELD_FLOW_IDENTITIES\0",
    ["authoredEscapeIdentityViolationCount=5", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_COMPARATOR_BOUNDARY_GROWTH\0",
    [
      "countedCannotSee.carrier-comparator-product-test-boundary=3",
      "counted cannotSee boundary increased: carrier-comparator-product-test-boundary baseline=2 current=3",
    ],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_SOURCE_NEEDLE_SELF_REFERENCE_FILTER\0",
    ["source needle locator selected its own call instead of the mechanism"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNQUALIFIED_CARRIER_ESCAPE_IDENTITY\0",
    ["authoredEscapeIdentityViolationCount=1", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_OUT_PARAMETER_ESCAPE_IDENTITY\0",
    ["authoredEscapeIdentityViolationCount=3", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_ARGUMENT_PARAMETER_ESCAPE_IDENTITY\0",
    ["authoredEscapeIdentityViolationCount=1", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_WRITE_MACRO_DEBUG_ESCAPE_IDENTITIES\0",
    ["authoredEscapeIdentityViolationCount=2", "authored-bearing escape result reached"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNREGISTERED_SERDE_FRONTEND\0",
    ["serde front-end dependency is not registered"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_ZERO_BRANCH_GATE_REGISTRY_ENTRY\0",
    ["zero-branch evidence gate is absent from the generated check registry"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_INVENTORY_BUILD_CFG_MASK\0",
    ["inventory retained rows on #[cfg(test)]-masked lines"],
  ],
  [
    "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_COUNTED_BOUNDARY_GROWTH\0",
    ["counted cannotSee boundary increased: collection-callback-comparison-grammar"],
  ],
]);

const rawPropertyMutationVariables = new Set([
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_STRUCTURAL_EQUALITY",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_ROUNDTRIP_EQUALITY",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_RAW_MAP",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_RAW_CANONICALIZATION",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_FQN_RAW_MAP",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_VALUES_RAW_MAP",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_SAME_LINE_RAW_OPERATION",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_NEW_FILE_RAW_COMPARISON",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_NEW_FILE_RAW_CANONICALIZATION",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_TRIM_CHAIN",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_CONTEXT_RAW_OPERATIONS",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_UPPERCASE_TRANSFORM",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_TRIM_MATCHES_TRANSFORM",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_AUTHORED_STRIP_PREFIX_TRANSFORM",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_KEYED_CARRIER_WITH_JOIN",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_CARRIER_FIELD_IDENTITY_CONSUMER",
]);
const residualConsumerMutationVariables = new Set([
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_RESIDUAL_IDENTITY_CONSUMER",
]);

function spawnCaptured(command, args, options) {
  return new Promise((resolve, reject) => {
    const child = spawn(command, args, options);
    let stdout = "";
    let stderr = "";
    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (chunk) => {
      stdout += chunk;
    });
    child.stderr.on("data", (chunk) => {
      stderr += chunk;
    });
    child.once("error", reject);
    child.once("close", (status, signal) => {
      resolve({ status, signal, stdout, stderr });
    });
  });
}

const committedLaunderingCensusPath = path.join(
  repoRoot,
  "rust/omena-identifier-authority-census.json",
);
const originalLaunderingCensus = readFileSync(committedLaunderingCensusPath);
const baselineAuthorityCount = JSON.parse(originalLaunderingCensus.toString("utf8"))
  .propertyIdentity.authoritySiteCount;
const escapeLaunderingVariables = [
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_INLINE_ESCAPE_IDENTITIES",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_NESTED_ESCAPE_IDENTITIES",
  "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_MULTILINE_DEBUG_ESCAPE_IDENTITY",
];

async function runExactLaundering() {
  const tempRoot = mkdtempSync(path.join(tmpdir(), "omena-identifier-laundering-"));
  const censusPath = path.join(tempRoot, "census.json");
  writeFileSync(censusPath, originalLaunderingCensus);
  let passed = false;
  let writeCount = 0;
  let recheckCount = 0;
  let writeAuthorityCount = 0;
  let recheckAuthorityCount = 0;
  try {
    const writeAttempt = await spawnCaptured(
      "node",
      ["--import", "tsx", identifierChecker, "--write"],
      {
        cwd: repoRoot,
        env: {
          ...process.env,
          OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_AUTHORITY_DECREASE_LAUNDERING: "1",
          OMENA_IDENTIFIER_AUTHORITY_CENSUS_PATH: censusPath,
        },
        stdio: ["ignore", "pipe", "pipe"],
      },
    );
    const writeOutput = `${writeAttempt.stdout ?? ""}\n${writeAttempt.stderr ?? ""}`;
    writeCount = Number(writeOutput.match(/rawPropertyIdentitySiteCount=(\d+)/u)?.[1] ?? "0");
    writeAuthorityCount = Number(
      writeOutput.match(/propertyAuthoritySiteCount=(\d+)/u)?.[1] ?? "0",
    );
    const censusUnchangedAfterWrite = readFileSync(censusPath).equals(originalLaunderingCensus);

    const recheck = await spawnCaptured("node", ["--import", "tsx", identifierChecker], {
      cwd: repoRoot,
      env: {
        ...process.env,
        OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_PROPERTY_AUTHORITY_DECREASE_LAUNDERING: "1",
        OMENA_IDENTIFIER_AUTHORITY_CENSUS_PATH: censusPath,
      },
      stdio: ["ignore", "pipe", "pipe"],
    });
    const recheckOutput = `${recheck.stdout ?? ""}\n${recheck.stderr ?? ""}`;
    recheckCount = Number(recheckOutput.match(/rawPropertyIdentitySiteCount=(\d+)/u)?.[1] ?? "0");
    recheckAuthorityCount = Number(
      recheckOutput.match(/propertyAuthoritySiteCount=(\d+)/u)?.[1] ?? "0",
    );
    const censusUnchangedAfterRecheck = readFileSync(censusPath).equals(originalLaunderingCensus);

    passed =
      expectedRejection(writeAttempt, refusal.rawProperty) &&
      writeCount > 0 &&
      writeAuthorityCount === baselineAuthorityCount - 1 &&
      expectedRejection(recheck, refusal.rawProperty) &&
      recheckCount > 0 &&
      recheckAuthorityCount === baselineAuthorityCount - 1 &&
      censusUnchangedAfterWrite &&
      censusUnchangedAfterRecheck;
  } catch (error) {
    process.stderr.write(`${error instanceof Error ? error.message : String(error)}\n`);
  } finally {
    rmSync(tempRoot, { recursive: true, force: true });
  }
  return { passed, writeCount, recheckCount, writeAuthorityCount, recheckAuthorityCount };
}

let failures = 0;
let unlabelledControlResult = null;
let exactLaunderingResult = null;
let escapeLaunderingTempRoot = null;
let escapeLaunderingCases = [];
let escapeLaunderingResults = [];
let assignedRedCaseCount = redCases.length;
let exactLaunderingAssigned = true;
let assignedEscapeLaunderingCount = escapeLaunderingVariables.length;
let disclosedControlAssigned = true;
if (!generatedMatrixOnly) {
  escapeLaunderingTempRoot = mkdtempSync(path.join(tmpdir(), "omena-escape-laundering-"));
  escapeLaunderingCases = escapeLaunderingVariables.map((variable, index) => {
    const censusPath = path.join(escapeLaunderingTempRoot, `census-${index}.json`);
    return { variable, censusPath };
  });
  const executionCases = partitionMutations(
    [
      { kind: "exact", id: "exact", weight: 80 },
      ...escapeLaunderingCases.map((probe, index) => ({
        ...probe,
        index,
        kind: "escape",
        id: "escape/" + probe.variable,
        weight: [45, 34, 31][index],
      })),
      ...redCases.map(([checker, variable, args, signature, weight], index) => ({
        kind: "red",
        id: [checker, variable, ...args].join(" "),
        index,
        checker,
        variable,
        args,
        signature,
        weight,
      })),
      {
        kind: "control",
        id: "control",
        weight: 70,
        checker: identifierChecker,
        variable: "OMENA_IDENTIFIER_AUTHORITY_TEST_INJECT_UNLABELLED_COMPARISON",
        args: [],
      },
    ],
    mutationPartitionCount,
  );
  const assignedExecutionCases = executionCases.filter(
    (probe) => probe.assignedPartition === mutationPartitionIndex,
  );
  const assignedRedCaseIndexes = new Set(
    assignedExecutionCases.filter((probe) => probe.kind === "red").map((probe) => probe.index),
  );
  assignedRedCaseCount = assignedRedCaseIndexes.size;
  const partitions = Array.from({ length: mutationPartitionCount }, (_, i) =>
    executionCases.filter((p) => p.kind === "red" && p.assignedPartition === i).map((p) => p.index),
  );
  if (
    partitions.some((p) => p.length === 0) ||
    new Set(partitions.flat()).size !== redCases.length ||
    partitions.flat().length !== redCases.length ||
    assignedRedCaseCount !== partitions[mutationPartitionIndex].length
  )
    throw new Error("incomplete authority mutation partition");
  exactLaunderingAssigned = assignedExecutionCases.some((testCase) => testCase.kind === "exact");
  assignedEscapeLaunderingCount = assignedExecutionCases.filter(
    (testCase) => testCase.kind === "escape",
  ).length;
  disclosedControlAssigned = assignedExecutionCases.some((testCase) => testCase.kind === "control");
  const isolated = process.argv.includes("--isolated");
  // Peak process-tree RSS includes retained syntax, tsx and a separate Rust
  // process. Keep at least a quarter free and budget 1.75 GiB per lane.
  const workers = Math.max(
    1,
    Math.min(
      4,
      availableParallelism(),
      Math.floor((process.availableMemory() * 0.75) / (1792 * 1024 * 1024)),
    ),
  );
  const earlyRefusals = new Set([
    refusal.classEq,
    refusal.preserveCase,
    refusal.decoder,
    refusal.needle,
    refusal.serde,
  ]);
  const executionResults = await runMutationLanes(
    assignedExecutionCases,
    workers,
    async (testCase, getWorker) => {
      const before = performance.now();
      const { kind, variable } = testCase;
      let result, syntax;
      if (kind === "exact") result = await runExactLaundering();
      else if (
        !isolated &&
        kind === "red" &&
        testCase.checker === identifierChecker &&
        testCase.args.length === 0 &&
        !variable.endsWith("_DELETE_INVENTORY_BUILD_CFG_MASK")
      ) {
        const reply = await getWorker().run(variable);
        if (reply.stats.transfers === 0 && !earlyRefusals.has(testCase.signature))
          throw new Error("identifier mutation did not execute semantic transfer: " + variable);
        result = reply.result;
        syntax = { ...reply.stats, durationMs: reply.durationMs };
      } else {
        const checker = testCase.checker ?? identifierChecker;
        const args = kind === "escape" ? ["--write", "--accept-inventory-change"] : testCase.args;
        const censusPath =
          kind === "escape"
            ? testCase.censusPath
            : args.includes("--write")
              ? path.join(escapeLaunderingTempRoot, "red-" + testCase.index + ".json")
              : undefined;
        if (censusPath) writeFileSync(censusPath, originalLaunderingCensus);
        result = await spawnCaptured("node", ["--import", "tsx", checker, ...args], {
          cwd: repoRoot,
          env: {
            ...process.env,
            [variable]: "1",
            ...(censusPath ? { OMENA_IDENTIFIER_AUTHORITY_CENSUS_PATH: censusPath } : {}),
          },
          stdio: ["ignore", "pipe", "pipe"],
        });
        if (censusPath && !readFileSync(censusPath).equals(originalLaunderingCensus))
          throw new Error("mutation modified its private census: " + variable);
      }
      return { ...testCase, result, elapsed: performance.now() - before, syntax };
    },
  );
  if (process.argv.includes("--observations-json")) {
    process.stdout.write(
      "identifierMutationObservations=" + JSON.stringify({ workers, executionResults }) + "\n",
    );
  }
  if (!readFileSync(committedLaunderingCensusPath).equals(originalLaunderingCensus))
    throw new Error("committed identifier inventory changed during mutation run");
  const redCaseResults = Array.from({ length: redCases.length });
  escapeLaunderingResults = Array.from({ length: escapeLaunderingCases.length });
  for (const testResult of executionResults) {
    if (testResult.kind === "exact") exactLaunderingResult = testResult.result;
    if (testResult.kind === "red") redCaseResults[testResult.index] = testResult.result;
    if (testResult.kind === "escape") {
      escapeLaunderingResults[testResult.index] = testResult.result;
    }
    if (testResult.kind === "control") unlabelledControlResult = testResult.result;
  }
  for (const [index, [, variable, args, signature]] of redCases.entries()) {
    if (!assignedRedCaseIndexes.has(index)) continue;
    const result = redCaseResults[index];
    const output = `${result.stdout ?? ""}\n${result.stderr ?? ""}`;
    const rawPropertySiteCount = Number(
      output.match(/rawPropertyIdentitySiteCount=(\d+)/u)?.[1] ?? "0",
    );
    const residualIdentityConsumerCount = Number(
      output.match(/residualIdentityShapedConsumerCount=(\d+)/u)?.[1] ?? "0",
    );
    const requiresRawPropertySite = rawPropertyMutationVariables.has(variable);
    const requiresResidualIdentityConsumer = residualConsumerMutationVariables.has(variable);
    const requiredReceipts = requiredMutationReceipts.get(`${variable}\0${args.join(" ")}`) ?? [];
    const passed =
      expectedRejection(result, signature) &&
      (!requiresRawPropertySite || rawPropertySiteCount > 0) &&
      (!requiresResidualIdentityConsumer || residualIdentityConsumerCount > 0) &&
      requiredReceipts.every((receipt) => output.includes(receipt));
    if (!passed) {
      failures += 1;
      process.stderr.write(variable + " expected " + signature + "\n" + output.slice(0, 6000));
    }
    const suffix = args.length > 0 ? ` ${args.join(" ")}` : "";
    const rawReceipt = requiresRawPropertySite
      ? `; rawPropertyIdentitySiteCount=${rawPropertySiteCount}`
      : "";
    const residualReceipt = requiresResidualIdentityConsumer
      ? `; residualIdentityShapedConsumerCount=${residualIdentityConsumerCount}`
      : "";
    process.stdout.write(
      `${passed ? "ok  " : "FAIL"} ${variable}${suffix} exits non-zero${rawReceipt}${residualReceipt}\n`,
    );
  }
}
const redFailures = failures;

const runGeneratedMatrixHere = generatedMatrixOnly || mutationPartitionCount === 1;
let generatedFullProductCount = 0;
let generatedEscapeCoveringCount = 0;
let generatedPassed = true;
let generatedMutationFailures = 0;
const generatedManifest = runGeneratedMatrixHere ? generatedMatrixManifest() : null;
if (runGeneratedMatrixHere && generatedManifest) {
  const generatedTempRoot = mkdtempSync(path.join(tmpdir(), "omena-identifier-matrix-"));
  const generatedManifestPath = path.join(generatedTempRoot, "manifest.json");
  writeFileSync(generatedManifestPath, `${JSON.stringify(generatedManifest)}\n`);
  const orPatternCompile = spawnSync(
    "rustc",
    [
      "--edition=2024",
      "--crate-type=lib",
      "-o",
      path.join(generatedTempRoot, "or-pattern-fixture.rlib"),
      "-",
    ],
    {
      cwd: repoRoot,
      encoding: "utf8",
      input:
        "fn valid_or_pattern<'a>(carrier: &'a u8, carriers: &[u8], property: &'a u8) -> &'a u8 { match (Some(carrier), Some(carrier)) { (Some(bound), _) | (_, Some(bound)) if carriers.is_empty() => bound, _ => property } }\n",
    },
  );
  const orPatternCompiled = orPatternCompile.status === 0;
  if (!orPatternCompiled) {
    failures += 1;
    process.stderr.write(`${orPatternCompile.stdout ?? ""}${orPatternCompile.stderr ?? ""}`);
  }
  process.stdout.write(
    `${orPatternCompiled ? "ok  " : "FAIL"} generated or-pattern fixture compiles without E0408\n`,
  );
  const generatedResult = spawnSync(
    "node",
    ["--import", "tsx", identifierChecker, "--generated-fixture-only"],
    {
      cwd: repoRoot,
      encoding: "utf8",
      env: {
        ...process.env,
        OMENA_IDENTIFIER_AUTHORITY_GENERATED_FIXTURE_MANIFEST: generatedManifestPath,
      },
      maxBuffer: 16 * 1024 * 1024,
    },
  );
  const generatedOutput = `${generatedResult.stdout ?? ""}\n${generatedResult.stderr ?? ""}`;
  generatedFullProductCount = Number(
    generatedOutput.match(/generatedFullProductCellCount=(\d+)/u)?.[1] ?? "0",
  );
  generatedEscapeCoveringCount = Number(
    generatedOutput.match(/generatedEscapeCoveringCellCount=(\d+)/u)?.[1] ?? "0",
  );
  const generatedPairFamilyCount = Number(
    generatedOutput.match(/generatedPairFamilies=(\d+)\/6/u)?.[1] ?? "0",
  );
  generatedPassed =
    orPatternCompiled &&
    generatedResult.status === 0 &&
    generatedFullProductCount === generatedManifest.fullProductCells.length &&
    generatedEscapeCoveringCount === generatedManifest.escapeCoveringCells.length &&
    generatedPairFamilyCount === 6;
  if (!generatedPassed) {
    failures += 1;
    process.stderr.write(generatedOutput);
  }
  process.stdout.write(
    `${generatedPassed ? "ok  " : "FAIL"} generated paired-detector authored matrix: ${generatedFullProductCount}/${generatedManifest.fullProductCells.length} full-product cells + ${generatedEscapeCoveringCount}/${generatedManifest.escapeCoveringCells.length} escape covering cells; ${generatedPairFamilyCount}/6 pair families; ${generatedOrigins.length} origins x ${generatedComparisonGrammars.length} comparisons x ${generatedPositions.length} positions; ${generatedEscapeGrammars.length} entry-derived escapes\n`,
  );
  const generatedMutationCases = [
    [
      "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_PAIRED_DETECTOR_FOR_LOOP_ARM",
      "generated_property_full_0_8_0: no authored origin arm fired",
    ],
    [
      "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_PAIRED_DETECTOR_ARGUMENT_RETURN_ARM",
      "generated_property_full_0_0_49: no comparison arm fired",
    ],
    [
      "OMENA_IDENTIFIER_AUTHORITY_TEST_DELETE_ENTRY_POINT_ID",
      "serialization entry point has no escape id or the escape grammar shrank",
    ],
  ];
  for (const [variable, receipt] of generatedMutationCases) {
    const mutation = spawnSync(
      "node",
      ["--import", "tsx", identifierChecker, "--generated-fixture-only"],
      {
        cwd: repoRoot,
        encoding: "utf8",
        env: {
          ...process.env,
          [variable]: "1",
          OMENA_IDENTIFIER_AUTHORITY_GENERATED_FIXTURE_MANIFEST: generatedManifestPath,
        },
        maxBuffer: 16 * 1024 * 1024,
      },
    );
    const output = `${mutation.stdout ?? ""}\n${mutation.stderr ?? ""}`;
    const passed =
      mutation.status === 1 &&
      !mutation.signal &&
      !mutation.error &&
      /^AssertionError \[ERR_ASSERTION\]: /mu.test(mutation.stderr) &&
      output.includes(receipt);
    if (!passed) {
      failures += 1;
      generatedMutationFailures += 1;
      process.stderr.write(output);
    }
    process.stdout.write(
      `${passed ? "ok  " : "FAIL"} ${variable} RED names ${JSON.stringify(receipt)}\n`,
    );
  }
  rmSync(generatedTempRoot, { recursive: true, force: true });
  if (generatedMatrixOnly) {
    process.exit(generatedPassed && generatedMutationFailures === 0 ? 0 : 1);
  }
}

const exactLaunderingPassed = !exactLaunderingAssigned || exactLaunderingResult?.passed === true;
if (!exactLaunderingPassed) failures += 1;
if (exactLaunderingAssigned) {
  process.stdout.write(
    `${exactLaunderingPassed ? "ok  " : "FAIL"} exact laundering: eq_ignore_ascii_case; authority ${baselineAuthorityCount}->${exactLaunderingResult?.writeAuthorityCount ?? 0}; --write ${(exactLaunderingResult?.writeCount ?? 0) > 0 ? "RED" : "MISS"} raw=${exactLaunderingResult?.writeCount ?? 0}; recheck ${(exactLaunderingResult?.recheckCount ?? 0) > 0 ? "RED" : "MISS"} raw=${exactLaunderingResult?.recheckCount ?? 0}; census unchanged; in-memory mutation\n`,
  );
}
let escapeLaunderingPassedCount = 0;
for (const [index, result] of escapeLaunderingResults.entries()) {
  if (result === undefined) continue;
  const output = `${result.stdout ?? ""}\n${result.stderr ?? ""}`;
  const violationCount = Number(
    output.match(/authoredEscapeIdentityViolationCount=(\d+)/u)?.[1] ?? "0",
  );
  const passed =
    expectedRejection(result, refusal.tainted) &&
    violationCount > 0 &&
    output.includes("authored-bearing escape result reached");
  if (passed) escapeLaunderingPassedCount += 1;
  else process.stderr.write(`${escapeLaunderingCases[index].variable}\n${output}`);
}
const escapeLaunderingCensusUnchanged = escapeLaunderingCases.every(
  (testCase, index) =>
    escapeLaunderingResults[index] === undefined ||
    readFileSync(testCase.censusPath).equals(originalLaunderingCensus),
);
const escapeLaunderingPassed =
  escapeLaunderingPassedCount === assignedEscapeLaunderingCount && escapeLaunderingCensusUnchanged;
if (!escapeLaunderingPassed) failures += 1;
process.stdout.write(
  `${escapeLaunderingPassed ? "ok  " : "FAIL"} authored escape laundering: ${escapeLaunderingPassedCount}/${assignedEscapeLaunderingCount} assigned --write --accept-inventory-change attempts RED; census unchanged\n`,
);
rmSync(escapeLaunderingTempRoot, { recursive: true, force: true });

const control =
  unlabelledControlResult?.status === 0 ? JSON.parse(unlabelledControlResult.stdout) : undefined;
const blindSpotDisclosed =
  !disclosedControlAssigned ||
  (control?.product === "omena.identifier-authority.census" &&
    control.propertyAuthoritySiteCount === baselineAuthorityCount &&
    control.rawPropertyIdentitySiteCount === 0);
if (!blindSpotDisclosed) {
  failures += 1;
  // Preserve the child failure even when the full inventory diff is too
  // large for the job log. A stale baseline is not a missed injection.
  const { status, signal, stderr } = unlabelledControlResult ?? {};
  process.stderr.write(
    `unlabelled control: ${JSON.stringify({ status, signal, baselineAuthorityCount, control })}\n${stderr?.slice(0, 4096) ?? ""}\n`,
  );
}
if (disclosedControlAssigned) {
  process.stdout.write(
    `${blindSpotDisclosed ? "ok  " : "FAIL"} disclosed GREEN control: unlabelled class binding remains outside the idiom arm\n`,
  );
}

const partitionPrefix =
  mutationPartitionCount === 1
    ? ""
    : `partition ${mutationPartitionIndex + 1}/${mutationPartitionCount}: `;
const generatedSummary = generatedManifest
  ? `${generatedPassed ? `${generatedFullProductCount + generatedEscapeCoveringCount}/${generatedManifest.fullProductCells.length + generatedManifest.escapeCoveringCells.length}` : `0/${generatedManifest.fullProductCells.length + generatedManifest.escapeCoveringCells.length}`} generated matrix cells with 6/6 pair families`
  : "generated matrix delegated to rust-identifier-authority-matrix";
process.stdout.write(
  `\n${partitionPrefix}${assignedRedCaseCount - redFailures}/${assignedRedCaseCount} assigned injected RED mutation arms (${redCases.length} total); ${generatedSummary}; exact laundering ${exactLaunderingAssigned ? (exactLaunderingPassed ? "1/1" : "0/1") : "delegated"}; escape laundering ${escapeLaunderingPassedCount}/${assignedEscapeLaunderingCount} assigned; disclosed GREEN control ${disclosedControlAssigned ? (blindSpotDisclosed ? "1/1" : "0/1") : "delegated"}\n`,
);
process.exit(failures === 0 ? 0 : 1);
