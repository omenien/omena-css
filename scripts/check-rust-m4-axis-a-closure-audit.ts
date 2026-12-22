import { strict as assert } from "node:assert";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";

const root = process.cwd();
const packageJson = JSON.parse(read("package.json")) as {
  readonly scripts: Record<string, string>;
};
const readinessScript = requiredScript("check:rust-m4-axis-a-readiness");

for (const target of [
  "rust/omena-diff-test-boundary",
  "rust/omena-parser/style-facts-parity",
  "rust/omena-parser/differential-corpus",
  "rust/omena-spec-audit-boundary",
  "rust/omena-meta-macros-boundary",
  "rust/omena-transform-target/boundary",
  "rust/omena-testkit/boundary",
  "tooling/cme-checker-boundary",
  "rust/m4-axis-a-closure-audit",
] as const) {
  assertIncludes(readinessScript, target, `M4 Axis A readiness must include ${target}`);
}

const wptManifest = readJson<WptSeedManifestV0>(
  "rust/crates/omena-diff-test/wpt-corpus/manifest.json",
);
const wptPolicy = read("rust/crates/omena-diff-test/known-failures/wpt-seed-policy.toml");
const wptChunks = wptManifest.chunks.map((chunkManifest) => {
  const chunkPath = path.join("rust/crates/omena-diff-test/wpt-corpus", chunkManifest.path);
  const chunkSource = read(chunkPath);
  const chunk = JSON.parse(chunkSource) as WptSeedChunkV0;
  const sha256 = createHash("sha256").update(chunkSource).digest("hex");
  assert.equal(chunk.fixtures.length, chunkManifest.fixtureCount);
  assert.deepEqual(
    chunkManifest.sparsePathFixtureCounts,
    countSparsePathFixtures(wptManifest.source.sparsePaths, chunk.fixtures),
    `${chunkManifest.path} sparse-path fixture counts drift`,
  );
  assert.equal(sha256, chunkManifest.sha256);
  return { manifest: chunkManifest, chunk };
});
const wptFixtures = wptChunks.flatMap((chunk) => chunk.chunk.fixtures);
const wptSparsePathFixtureCounts = countSparsePathFixtures(
  wptManifest.source.sparsePaths,
  wptFixtures,
);
const wptBlockingChunks = wptChunks.filter((chunk) => chunk.manifest.stage === "stage2-blocking");
const wptAdvisoryFixtureCount = wptChunks
  .filter((chunk) => chunk.manifest.stage === "stage1-advisory")
  .reduce((count, chunk) => count + chunk.chunk.fixtures.length, 0);
assert.equal(wptBlockingChunks.length, 1);
const wptBlockingFixtureCount = wptBlockingChunks[0]?.chunk.fixtures.length ?? 0;
const wptPolicyStage2Blocking = readTomlBoolean(wptPolicy, "stage2_blocking");
const wptPolicyConsecutiveGreenRuns = readTomlNumber(wptPolicy, "consecutive_green_runs");
const wptPolicyRequiredGreenRuns = readTomlNumber(wptPolicy, "required_consecutive_green_runs");
const wptPolicyRequiredFixtureCount = readTomlNumber(
  wptPolicy,
  "required_min_fixture_count_for_stage2",
);
const greenRunEntries = [...wptPolicy.matchAll(/\[\[green_run\]\]/gu)].length;

assert.equal(wptManifest.stage, "stage2-blocking");
assert.equal(wptManifest.knownFailurePolicy.stage2Blocking, true);
assert.equal(wptPolicyStage2Blocking, true);
assert.equal(wptPolicyConsecutiveGreenRuns, greenRunEntries);
assert.ok(wptPolicyConsecutiveGreenRuns >= wptPolicyRequiredGreenRuns);
assert.ok(wptBlockingFixtureCount >= wptPolicyRequiredFixtureCount);
assert.ok(wptAdvisoryFixtureCount > 0, "M4 Axis A must keep a stage1 advisory WPT lane");
assert.ok(wptManifest.source.sparsePaths.includes("css/css-values"));
assert.ok(wptManifest.source.sparsePaths.includes("css/css-color"));
assert.ok(
  wptManifest.source.sparsePaths.includes("css/css-sizing"),
  "M4 Axis A must keep css-sizing in the pinned WPT sparse path policy",
);
assert.ok(
  wptManifest.source.sparsePaths.includes("css/css-backgrounds"),
  "M4 Axis A must keep css-backgrounds in the pinned WPT sparse path policy",
);
assert.ok(
  wptManifest.source.sparsePaths.includes("css/css-display"),
  "M4 Axis A must keep css-display in the pinned WPT sparse path policy",
);
assert.ok(
  wptManifest.source.sparsePaths.includes("css/css-position"),
  "M4 Axis A must keep css-position in the pinned WPT sparse path policy",
);
assert.ok(
  wptManifest.source.sparsePaths.includes("css/css-ui"),
  "M4 Axis A must keep css-ui in the pinned WPT sparse path policy",
);
assert.ok(
  wptManifest.source.sparsePaths.includes("css/css-transforms"),
  "M4 Axis A must keep css-transforms in the pinned WPT sparse path policy",
);
assert.ok(
  wptManifest.source.sparsePaths.includes("css/css-fonts"),
  "M4 Axis A must keep css-fonts in the pinned WPT sparse path policy",
);
assert.ok(
  wptManifest.source.sparsePaths.includes("css/css-text"),
  "M4 Axis A must keep css-text in the pinned WPT sparse path policy",
);
assert.ok(
  wptSparsePathFixtureCounts.every((count) => count.fixtureCount > 0),
  "every pinned WPT sparse path must have fixture coverage",
);
assert.ok(
  wptSparsePathFixtureCounts.some(
    (count) => count.sparsePath === "css/css-sizing" && count.fixtureCount >= 6,
  ),
  "css-sizing WPT coverage must retain the width and height advisory fixture sets",
);
assert.ok(
  wptSparsePathFixtureCounts.some(
    (count) => count.sparsePath === "css/css-backgrounds" && count.fixtureCount >= 7,
  ),
  "css-backgrounds WPT coverage must retain the background longhand and border-radius advisory fixture set",
);
assert.ok(
  wptSparsePathFixtureCounts.some(
    (count) => count.sparsePath === "css/css-display" && count.fixtureCount >= 4,
  ),
  "css-display WPT coverage must retain the display advisory fixture set",
);
assert.ok(
  wptSparsePathFixtureCounts.some(
    (count) => count.sparsePath === "css/css-position" && count.fixtureCount >= 5,
  ),
  "css-position WPT coverage must retain the position advisory fixture set",
);
assert.ok(
  wptSparsePathFixtureCounts.some(
    (count) => count.sparsePath === "css/css-ui" && count.fixtureCount >= 2,
  ),
  "css-ui WPT coverage must retain the box-sizing advisory fixture set",
);
assert.ok(
  wptSparsePathFixtureCounts.some(
    (count) => count.sparsePath === "css/css-transforms" && count.fixtureCount >= 4,
  ),
  "css-transforms WPT coverage must retain the expanded transform advisory fixture set",
);
assert.ok(
  wptSparsePathFixtureCounts.some(
    (count) => count.sparsePath === "css/css-fonts" && count.fixtureCount >= 4,
  ),
  "css-fonts WPT coverage must retain the font advisory fixture set including font-family",
);
assert.ok(
  wptSparsePathFixtureCounts.some(
    (count) => count.sparsePath === "css/css-text" && count.fixtureCount >= 3,
  ),
  "css-text WPT coverage must retain the text advisory fixture set including text-transform",
);
assert.deepEqual(
  wptManifest.sparsePathFixtureCounts,
  wptSparsePathFixtureCounts,
  "manifest sparse-path fixture counts drift",
);
assert.ok(wptManifest.source.helperClasses.includes("test_valid_value"));
assert.ok(wptManifest.source.layoutDependentHelpersExcluded.includes("test_computed_value"));

const specSources = readJson<SpecSourcePinsV0>(
  "rust/crates/omena-spec-audit/data/spec-sources.json",
);
const specManifest = readJson<OmenaSpecManifestV0>(
  "rust/crates/omena-spec-audit/data/omena-spec-manifest.json",
);
// Only specification sources join the per-entry coverage table. The Rust
// auditor checks oracle pins and WPT modules against their own inventories.
const allSources = new Map(specSources.sources.map((source) => [source.name, source]));
assert.equal(allSources.size, specSources.sources.length, "duplicate source pin");
const oracleLock = readJson<{
  npmPackages: Record<string, { version: string }>;
  sassSpecArchive: { pin: string };
}>("rust/crates/omena-spec-audit/data/oracle-source-lock.json");
const oracleRoles = new Map([
  ["dart-sass", "external-sass-oracle"],
  ["lightningcss", "external-css-parser-oracle"],
  ["sass-spec-archive", "external-corpus-archive"],
]);
for (const [name, role] of oracleRoles) {
  const pin = allSources.get(name);
  assert.ok(pin && pin.role === role, `missing or misclassified oracle: ${name}`);
  if (name === "sass-spec-archive") {
    assert.equal(pin.repoPin, oracleLock.sassSpecArchive.pin);
  } else {
    const pkg = name === "dart-sass" ? "sass" : "lightningcss";
    assert.equal(pin.package, pkg);
    assert.equal(pin.version, oracleLock.npmPackages[pkg]!.version);
  }
}
const wptPins = specSources.sources.filter((s) => s.role === "external-wpt-corpus-module");
assert.deepEqual(
  wptPins.map((pin) => pin.modulePath).toSorted(),
  wptManifest.extraction.moduleCoverage.map((m) => m.wptPath).toSorted(),
  "WPT source pins must cover the extracted modules",
);
for (const pin of wptPins) assert.equal(pin.repoPin, wptManifest.extraction.sourcePin);
const sourceNames = new Set(
  specSources.sources
    .filter((s) => !oracleRoles.has(s.name) && s.role !== "external-wpt-corpus-module")
    .map((s) => s.name),
);
assert.equal(sourceNames.size + oracleRoles.size + wptPins.length, allSources.size);
for (const sourceName of [
  "webref-css",
  "web-specs",
  "web-features",
  "mdn-browser-compat-data",
] as const) {
  assert.ok(sourceNames.has(sourceName), `spec audit must pin ${sourceName}`);
}
assert.equal(specSources.generatedDataReviewGate.humanReviewRequired, true);
assert.equal(specSources.generatedDataReviewGate.changedGeneratedDataRequiresReview, true);
assert.equal(specSources.generatedDataReviewGate.autoMergeAllowed, false);
assert.equal(specManifest.stage, "stage1-advisory");
const cssSizingWidthEntry = specManifest.entries.find(
  (entry) => entry.id === "css-sizing/properties/width",
);
assert.ok(cssSizingWidthEntry, "spec audit must retain css-sizing width coverage");
assert.equal(cssSizingWidthEntry.priority, "P0");
assert.equal(cssSizingWidthEntry.status, "covered");
for (const evidence of [
  "WPT css/css-sizing/parsing/width-valid.html",
  "css-sizing-width-min-content-advisory",
  "css-sizing-width-calc-advisory",
  "css-sizing-width-fit-content-advisory",
] as const) {
  assert.ok(
    cssSizingWidthEntry.evidence?.includes(evidence),
    `css-sizing width spec audit evidence must include ${evidence}`,
  );
}
const cssBackgroundColorEntry = specManifest.entries.find(
  (entry) => entry.id === "css-backgrounds/properties/background-color",
);
const cssBackgroundLonghandEntries = [
  {
    id: "css-backgrounds/properties/background-image",
    evidence: [
      "WPT css/css-backgrounds/parsing/background-image-valid.html",
      "css-background-image-none-advisory",
    ],
  },
  {
    id: "css-backgrounds/properties/background-repeat",
    evidence: [
      "WPT css/css-backgrounds/parsing/background-repeat-valid.html",
      "css-background-repeat-repeat-advisory",
    ],
  },
  {
    id: "css-backgrounds/properties/background-position",
    evidence: [
      "WPT css/css-backgrounds/parsing/background-position-valid.html",
      "css-background-position-top-left-advisory",
    ],
  },
  {
    id: "css-backgrounds/properties/background-size",
    evidence: [
      "WPT css/css-backgrounds/parsing/background-size-valid.html",
      "css-background-size-cover-advisory",
    ],
  },
  {
    id: "css-backgrounds/properties/border-radius",
    evidence: [
      "WPT css/css-backgrounds/parsing/border-radius-valid.html",
      "css-background-border-radius-advisory",
    ],
  },
] as const;
const cssSizingHeightEntry = specManifest.entries.find(
  (entry) => entry.id === "css-sizing/properties/height",
);
const cssDisplayEntry = specManifest.entries.find(
  (entry) => entry.id === "css-display/properties/display",
);
const cssPositionEntry = specManifest.entries.find(
  (entry) => entry.id === "css-position/properties/position",
);
const cssUiBoxSizingEntry = specManifest.entries.find(
  (entry) => entry.id === "css-ui/properties/box-sizing",
);
const cssTransformsEntry = specManifest.entries.find(
  (entry) => entry.id === "css-transforms/properties/transform",
);
const cssFontsFontWeightEntry = specManifest.entries.find(
  (entry) => entry.id === "css-fonts/properties/font-weight",
);
const cssFontsFontStyleEntry = specManifest.entries.find(
  (entry) => entry.id === "css-fonts/properties/font-style",
);
const cssFontsFontFamilyEntry = specManifest.entries.find(
  (entry) => entry.id === "css-fonts/properties/font-family",
);
const cssTextTextAlignEntry = specManifest.entries.find(
  (entry) => entry.id === "css-text/properties/text-align",
);
const cssTextLetterSpacingEntry = specManifest.entries.find(
  (entry) => entry.id === "css-text/properties/letter-spacing",
);
const cssTextTextTransformEntry = specManifest.entries.find(
  (entry) => entry.id === "css-text/properties/text-transform",
);
assert.ok(cssSizingHeightEntry, "spec audit must retain css-sizing height coverage");
assert.equal(cssSizingHeightEntry.priority, "P0");
assert.equal(cssSizingHeightEntry.status, "covered");
for (const evidence of [
  "WPT css/css-sizing/parsing/height-valid.html",
  "css-sizing-height-min-content-advisory",
  "css-sizing-height-calc-advisory",
  "css-sizing-height-fit-content-advisory",
] as const) {
  assert.ok(
    cssSizingHeightEntry.evidence?.includes(evidence),
    `css-sizing height spec audit evidence must include ${evidence}`,
  );
}
assert.ok(
  cssBackgroundColorEntry,
  "spec audit must retain css-backgrounds background-color coverage",
);
assert.equal(cssBackgroundColorEntry.priority, "P0");
assert.equal(cssBackgroundColorEntry.status, "covered");
for (const evidence of [
  "WPT css/css-backgrounds/parsing/background-color-valid.html",
  "css-background-color-red-advisory",
  "css-background-color-green-hex-advisory",
] as const) {
  assert.ok(
    cssBackgroundColorEntry.evidence?.includes(evidence),
    `css-backgrounds background-color spec audit evidence must include ${evidence}`,
  );
}
for (const requiredEntry of cssBackgroundLonghandEntries) {
  const backgroundEntry = specManifest.entries.find((entry) => entry.id === requiredEntry.id);
  assert.ok(backgroundEntry, `spec audit must retain ${requiredEntry.id} coverage`);
  assert.equal(backgroundEntry.priority, "P0");
  assert.equal(backgroundEntry.status, "covered");
  for (const evidence of requiredEntry.evidence) {
    assert.ok(
      backgroundEntry.evidence?.includes(evidence),
      `${requiredEntry.id} spec audit evidence must include ${evidence}`,
    );
  }
}
assert.ok(cssDisplayEntry, "spec audit must retain css-display display coverage");
assert.equal(cssDisplayEntry.priority, "P0");
assert.equal(cssDisplayEntry.status, "covered");
for (const evidence of [
  "WPT css/css-display/parsing/display-valid.html",
  "css-display-grid-advisory",
  "css-display-inline-grid-advisory",
  "css-display-flex-advisory",
  "css-display-contents-advisory",
] as const) {
  assert.ok(
    cssDisplayEntry.evidence?.includes(evidence),
    `css-display display spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssPositionEntry, "spec audit must retain css-position position coverage");
assert.equal(cssPositionEntry.priority, "P0");
assert.equal(cssPositionEntry.status, "covered");
for (const evidence of [
  "WPT css/css-position/parsing/position-valid.html",
  "css-position-static-advisory",
  "css-position-relative-advisory",
  "css-position-absolute-advisory",
  "css-position-sticky-advisory",
  "css-position-fixed-advisory",
] as const) {
  assert.ok(
    cssPositionEntry.evidence?.includes(evidence),
    `css-position position spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssUiBoxSizingEntry, "spec audit must retain css-ui box-sizing coverage");
assert.equal(cssUiBoxSizingEntry.priority, "P0");
assert.equal(cssUiBoxSizingEntry.status, "covered");
for (const evidence of [
  "WPT css/css-ui/parsing/box-sizing-valid.html",
  "css-ui-box-sizing-content-box-advisory",
  "css-ui-box-sizing-border-box-advisory",
] as const) {
  assert.ok(
    cssUiBoxSizingEntry.evidence?.includes(evidence),
    `css-ui box-sizing spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssTransformsEntry, "spec audit must retain css-transforms transform coverage");
assert.equal(cssTransformsEntry.priority, "P0");
assert.equal(cssTransformsEntry.status, "covered");
for (const evidence of [
  "WPT css/css-transforms/parsing/transform-valid.html",
  "css-transforms-none-advisory",
  "css-transforms-translate-x-advisory",
  "css-transforms-rotate-advisory",
  "css-transforms-scale-advisory",
] as const) {
  assert.ok(
    cssTransformsEntry.evidence?.includes(evidence),
    `css-transforms transform spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssFontsFontWeightEntry, "spec audit must retain css-fonts font-weight coverage");
assert.equal(cssFontsFontWeightEntry.priority, "P0");
assert.equal(cssFontsFontWeightEntry.status, "covered");
for (const evidence of [
  "WPT css/css-fonts/parsing/font-weight-valid.html",
  "css-fonts-font-weight-normal-advisory",
  "css-fonts-font-weight-bold-advisory",
] as const) {
  assert.ok(
    cssFontsFontWeightEntry.evidence?.includes(evidence),
    `css-fonts font-weight spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssFontsFontStyleEntry, "spec audit must retain css-fonts font-style coverage");
assert.equal(cssFontsFontStyleEntry.priority, "P0");
assert.equal(cssFontsFontStyleEntry.status, "covered");
for (const evidence of [
  "WPT css/css-fonts/parsing/font-style-valid.html",
  "css-fonts-font-style-italic-advisory",
] as const) {
  assert.ok(
    cssFontsFontStyleEntry.evidence?.includes(evidence),
    `css-fonts font-style spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssFontsFontFamilyEntry, "spec audit must retain css-fonts font-family coverage");
assert.equal(cssFontsFontFamilyEntry.priority, "P0");
assert.equal(cssFontsFontFamilyEntry.status, "covered");
for (const evidence of [
  "WPT css/css-fonts/parsing/font-family-valid.html",
  "css-fonts-font-family-list-advisory",
] as const) {
  assert.ok(
    cssFontsFontFamilyEntry.evidence?.includes(evidence),
    `css-fonts font-family spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssTextTextAlignEntry, "spec audit must retain css-text text-align coverage");
assert.equal(cssTextTextAlignEntry.priority, "P0");
assert.equal(cssTextTextAlignEntry.status, "covered");
for (const evidence of [
  "WPT css/css-text/parsing/text-align-valid.html",
  "css-text-text-align-match-parent-advisory",
] as const) {
  assert.ok(
    cssTextTextAlignEntry.evidence?.includes(evidence),
    `css-text text-align spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssTextLetterSpacingEntry, "spec audit must retain css-text letter-spacing coverage");
assert.equal(cssTextLetterSpacingEntry.priority, "P0");
assert.equal(cssTextLetterSpacingEntry.status, "covered");
for (const evidence of [
  "WPT css/css-text/parsing/letter-spacing-valid.html",
  "css-text-letter-spacing-negative-advisory",
] as const) {
  assert.ok(
    cssTextLetterSpacingEntry.evidence?.includes(evidence),
    `css-text letter-spacing spec audit evidence must include ${evidence}`,
  );
}
assert.ok(cssTextTextTransformEntry, "spec audit must retain css-text text-transform coverage");
assert.equal(cssTextTextTransformEntry.priority, "P0");
assert.equal(cssTextTextTransformEntry.status, "covered");
for (const evidence of [
  "WPT css/css-text/parsing/text-transform-valid.html",
  "css-text-text-transform-uppercase-advisory",
] as const) {
  assert.ok(
    cssTextTextTransformEntry.evidence?.includes(evidence),
    `css-text text-transform spec audit evidence must include ${evidence}`,
  );
}
const specSourceLinkedEntries = specManifest.entries.filter((entry) =>
  sourceNames.has(entry.sourceName),
);
const specManifestEntryIds = new Set(specManifest.entries.map((entry) => entry.id));
const specSourceCoverageNames = new Set(
  specManifest.sourceCoverage.map((coverage) => coverage.sourceName),
);
assert.equal(
  specSourceCoverageNames.size,
  specManifest.sourceCoverage.length,
  "duplicate source coverage",
);
for (const sourceName of sourceNames) {
  assert.ok(
    specSourceCoverageNames.has(sourceName),
    `spec manifest source coverage must include ${sourceName}`,
  );
}
for (const coverage of specManifest.sourceCoverage) {
  assert.ok(sourceNames.has(coverage.sourceName), "source coverage must reference a pinned source");
  assert.ok(coverage.usage.trim().length > 0, "source coverage must declare usage");
  assert.ok(coverage.sourceKeys.length > 0, "source coverage must declare source keys");
  assert.ok(
    coverage.sourceKeys.every((sourceKey) => sourceKey.trim().length > 0),
    "source coverage keys must be non-empty",
  );
  assert.ok(
    coverage.entryIds.every((entryId) => specManifestEntryIds.has(entryId)),
    "source coverage entry ids must reference manifest entries",
  );
}
assert.ok(
  specManifest.sourceCoverage.every((coverage) =>
    coverage.entryIds.includes("css-sizing/properties/width"),
  ),
  "cross-source spec coverage must retain css-sizing width joins",
);
assert.ok(
  specManifest.sourceCoverage.every((coverage) =>
    coverage.entryIds.includes("css-sizing/properties/height"),
  ),
  "cross-source spec coverage must retain css-sizing height joins",
);
assert.ok(
  specManifest.sourceCoverage.every((coverage) =>
    coverage.entryIds.includes("css-backgrounds/properties/background-color"),
  ),
  "cross-source spec coverage must retain css-backgrounds background-color joins",
);
for (const requiredEntry of cssBackgroundLonghandEntries) {
  assert.ok(
    specManifest.sourceCoverage.every((coverage) => coverage.entryIds.includes(requiredEntry.id)),
    `cross-source spec coverage must retain ${requiredEntry.id} joins`,
  );
}
assert.ok(
  specManifest.sourceCoverage.every((coverage) =>
    coverage.entryIds.includes("css-display/properties/display"),
  ),
  "cross-source spec coverage must retain css-display display joins",
);
assert.ok(
  specManifest.sourceCoverage.every((coverage) =>
    coverage.entryIds.includes("css-position/properties/position"),
  ),
  "cross-source spec coverage must retain css-position position joins",
);
assert.ok(
  specManifest.sourceCoverage.every((coverage) =>
    coverage.entryIds.includes("css-ui/properties/box-sizing"),
  ),
  "cross-source spec coverage must retain css-ui box-sizing joins",
);
assert.ok(
  specManifest.sourceCoverage.every((coverage) =>
    coverage.entryIds.includes("css-transforms/properties/transform"),
  ),
  "cross-source spec coverage must retain css-transforms transform joins",
);
for (const entryId of [
  "css-fonts/properties/font-weight",
  "css-fonts/properties/font-style",
  "css-fonts/properties/font-family",
  "css-text/properties/text-align",
  "css-text/properties/letter-spacing",
  "css-text/properties/text-transform",
] as const) {
  assert.ok(
    specManifest.sourceCoverage.every((coverage) => coverage.entryIds.includes(entryId)),
    `cross-source spec coverage must retain ${entryId} joins`,
  );
}
assert.ok(
  specManifest.entries
    .filter((entry) => entry.priority === "P0")
    .every((entry) => entry.status === "covered" || hasRationale(entry)),
  "P0 spec gaps must be covered or explicitly rationalized",
);
assert.equal(
  specSourceLinkedEntries.length,
  specManifest.entries.length,
  "every spec manifest entry must link to a pinned source",
);
assert.ok(
  specManifest.entries.every((entry) => entry.specUrl.startsWith("https://")),
  "every spec manifest entry must carry a spec URL",
);
assert.ok(
  specManifest.entries.every((entry) => entry.webrefId.length > 0),
  "every spec manifest entry must carry a webref id",
);

const metaMacroSource = read("rust/crates/omena-meta-macros/src/lib.rs");
for (const marker of [
  "pub fn spec",
  "pub fn pass",
  "validate_priority",
  "validate_ordinal",
  "reject_unknown_keys",
] as const) {
  assertIncludes(metaMacroSource, marker, `metadata macro substrate must retain ${marker}`);
}

const transformTargetSource = read("rust/crates/omena-transform-target/src/lib.rs");
const browserThresholds = read("rust/crates/omena-transform-target/data/browser-thresholds.toml");
const passFeatureBindings = read(
  "rust/crates/omena-transform-target/data/pass-feature-bindings.toml",
);
assertIncludes(
  transformTargetSource,
  "browser_data_quorum_valid",
  "target boundary must expose browser quorum",
);
assertIncludes(
  transformTargetSource,
  "browser_data_bindings_valid",
  "target boundary must expose pass-feature binding validation",
);
assert.ok(readTomlNumber(browserThresholds, "quorum_min_sources") >= 2);
assert.ok(countOccurrences(browserThresholds, "source_quorum = [") >= 2);
assertIncludes(
  passFeatureBindings,
  'pass_id = "light-dark-lowering"',
  "light-dark binding required",
);
assertIncludes(passFeatureBindings, 'pass_id = "color-mix-lowering"', "color-mix binding required");

const testkitBoundary = read("rust/crates/omena-testkit/src/boundary.rs");
const testkitFixture = read("rust/crates/omena-testkit/src/fixture.rs");
const testkitScenario = read("rust/crates/omena-testkit/src/scenario.rs");
const testkitSnapshot = read("rust/crates/omena-testkit/src/snapshot.rs");
for (const marker of [
  "sharedFixtureParserOwnedByOmenaTestkit",
  "crossLanguageFixtureGrammar",
  "fixtureHeaderMetadata",
  "fixtureMarkerOffsets",
  "lspScenarioMacro",
  "shadowOmenaVerbIntrospection",
  "snapshotGovernanceKnownFailurePolicy",
] as const) {
  assertIncludes(testkitBoundary, marker, `testkit boundary must retain ${marker}`);
}
assertIncludes(testkitFixture, "parse_omena_fixture_v0", "testkit must own the fixture parser");
assertIncludes(testkitScenario, "CmeScenarioArchetypeV0", "testkit must own scenario archetypes");
assertIncludes(
  testkitSnapshot,
  "allow_global_disable: false",
  "testkit snapshots must reject global disable",
);

const cmeCheckerSource = read("packages/cme-checker/src/testkit.ts");
for (const marker of [
  'bundle: "source-missing"',
  'bundle: "style-unused"',
  'bundle: "style-recovery"',
] as const) {
  assertIncludes(cmeCheckerSource, marker, `cme-checker testkit archetypes must retain ${marker}`);
}

const parserStyleFactsParity = read("scripts/check-rust-omena-parser-style-facts-parity.ts");
for (const marker of [
  "css-modules-value-facts",
  "css-modules-composes-facts",
  "icss-import-export-facts",
  "scss-sass-symbol-facts",
  "less-selector-facts",
] as const) {
  assertIncludes(
    parserStyleFactsParity,
    marker,
    `M4 Axis A parser style-facts parity must retain ${marker}`,
  );
}
assertIncludes(
  parserStyleFactsParity,
  "legacy.customProperties.declNames",
  "parser style-facts parity must compare against the legacy parser oracle",
);

const parserDifferentialCorpus = read("scripts/check-rust-omena-parser-differential-corpus.ts");
for (const marker of [
  "LEGACY_SUPPORTED_CORPUS",
  "SASS_INDENTED_CORPUS",
  "PARSER_ONLY_CORPUS",
  "LIGHTNINGCSS_CSS_CORPUS",
  "sass-indented-nested-bem",
  "scss-module-config-preludes",
  "scss-control-at-rules",
  "less-import-options",
  "less-detached-ruleset-and-namespaced-variable",
  "css-modules-icss-import-export",
  "css-modules-value-facts",
  "css-modules-composes-facts",
  "runLegacyIndex",
  "summarizeLightningCss",
] as const) {
  assertIncludes(
    parserDifferentialCorpus,
    marker,
    `M4 Axis A parser differential corpus must retain ${marker}`,
  );
}

process.stdout.write(
  JSON.stringify(
    {
      product: "rust.m4-axis-a-closure-audit",
      wpt: {
        stage: wptManifest.stage,
        fixtureCount: wptBlockingFixtureCount + wptAdvisoryFixtureCount,
        blockingFixtureCount: wptBlockingFixtureCount,
        advisoryFixtureCount: wptAdvisoryFixtureCount,
        sparsePathFixtureCounts: wptSparsePathFixtureCounts,
        generatedSparsePathCountsValid: true,
        chunkCount: wptChunks.length,
        consecutiveGreenRuns: wptPolicyConsecutiveGreenRuns,
        stage2Blocking: wptPolicyStage2Blocking,
      },
      specAudit: {
        stage: specManifest.stage,
        sourceCount: specSources.sources.length,
        oracleSourceCount: oracleRoles.size,
        wptSourceCount: wptPins.length,
        p0EntryCount: specManifest.entries.filter((entry) => entry.priority === "P0").length,
        sourceLinkedEntryCount: specSourceLinkedEntries.length,
        sourceCoverageCount: specManifest.sourceCoverage.length,
      },
      browserData: {
        thresholdTables: uniqueTomlValues(browserThresholds, "table").length,
        passFeatureBindingCount: countOccurrences(passFeatureBindings, "[[binding]]"),
      },
      testkit: {
        fixtureGrammar: "omena-fixture-v0",
        checkerArchetypes: ["source-missing", "style-unused", "style-recovery"],
      },
      parserStyleFactsParity: {
        gate: "rust/omena-parser/style-facts-parity",
        requiredFixtures: [
          "css-modules-value-facts",
          "css-modules-composes-facts",
          "icss-import-export-facts",
          "scss-sass-symbol-facts",
          "less-selector-facts",
        ],
      },
      parserDifferentialCorpus: {
        gate: "rust/omena-parser/differential-corpus",
        requiredCorpora: [
          "legacy-supported-css-scss-less",
          "sass-indented",
          "parser-only-modern-css-scss-less-css-modules",
          "lightningcss-css",
        ],
        requiredFixtures: [
          "sass-indented-nested-bem",
          "scss-module-config-preludes",
          "scss-control-at-rules",
          "less-import-options",
          "less-detached-ruleset-and-namespaced-variable",
          "css-modules-icss-import-export",
          "css-modules-value-facts",
          "css-modules-composes-facts",
        ],
      },
    },
    null,
    2,
  ),
);
process.stdout.write("\n");

interface WptSeedManifestV0 {
  readonly stage: string;
  readonly extraction: {
    readonly sourcePin: string;
    readonly moduleCoverage: readonly { readonly wptPath: string }[];
  };
  readonly source: {
    readonly sparsePaths: readonly string[];
    readonly helperClasses: readonly string[];
    readonly layoutDependentHelpersExcluded: readonly string[];
  };
  readonly sparsePathFixtureCounts: readonly WptSparsePathFixtureCountV0[];
  readonly knownFailurePolicy: {
    readonly stage2Blocking: boolean;
  };
  readonly chunks: readonly {
    readonly path: string;
    readonly stage: string;
    readonly sha256: string;
    readonly fixtureCount: number;
    readonly sparsePathFixtureCounts: readonly WptSparsePathFixtureCountV0[];
  }[];
}

interface WptSparsePathFixtureCountV0 {
  readonly sparsePath: string;
  readonly fixtureCount: number;
}

interface WptSeedChunkV0 {
  readonly fixtures: readonly {
    readonly wptPath: string;
  }[];
}

interface SpecSourcePinsV0 {
  readonly generatedDataReviewGate: {
    readonly humanReviewRequired: boolean;
    readonly changedGeneratedDataRequiresReview: boolean;
    readonly autoMergeAllowed: boolean;
  };
  readonly sources: readonly {
    readonly name: string;
    readonly role: string;
    readonly package: string;
    readonly version: string;
    readonly repoPin?: string;
    readonly modulePath?: string;
  }[];
}

interface OmenaSpecManifestV0 {
  readonly stage: string;
  readonly sourceCoverage: readonly {
    readonly sourceName: string;
    readonly usage: string;
    readonly entryIds: readonly string[];
    readonly sourceKeys: readonly string[];
  }[];
  readonly entries: readonly {
    readonly id: string;
    readonly priority: string;
    readonly status: string;
    readonly rationale?: string;
    readonly evidence?: readonly string[];
    readonly sourceName: string;
    readonly specUrl: string;
    readonly webrefId: string;
  }[];
}

function read(relativePath: string): string {
  return readFileSync(path.join(root, relativePath), "utf8");
}

function readJson<T>(relativePath: string): T {
  return JSON.parse(read(relativePath)) as T;
}

function requiredScript(name: string): string {
  const script = packageJson.scripts[name];
  assert.equal(typeof script, "string", `${name} must be declared in package.json`);
  return script;
}

function assertIncludes(source: string, marker: string, message: string): void {
  assert.ok(source.includes(marker), message);
}

function countSparsePathFixtures(
  sparsePaths: readonly string[],
  fixtureSet: readonly { readonly wptPath: string }[],
): readonly WptSparsePathFixtureCountV0[] {
  return sparsePaths.map((sparsePath) => ({
    sparsePath,
    fixtureCount: fixtureSet.filter((fixture) => fixture.wptPath.startsWith(`${sparsePath}/`))
      .length,
  }));
}

function readTomlNumber(source: string, key: string): number {
  const match = new RegExp(`^${key}\\s*=\\s*(\\d+)`, "mu").exec(source);
  assert.ok(match, `missing TOML number ${key}`);
  return Number(match[1]);
}

function readTomlBoolean(source: string, key: string): boolean {
  const match = new RegExp(`^${key}\\s*=\\s*(true|false)`, "mu").exec(source);
  assert.ok(match, `missing TOML boolean ${key}`);
  return match[1] === "true";
}

function countOccurrences(source: string, marker: string): number {
  return source.split(marker).length - 1;
}

function uniqueTomlValues(source: string, key: string): readonly string[] {
  const values = [...source.matchAll(new RegExp(`^${key}\\s*=\\s*"([^"]+)"`, "gmu"))].map(
    (match) => match[1]!,
  );
  return [...new Set(values)].toSorted();
}

function hasRationale(entry: { readonly rationale?: string }): boolean {
  return Boolean(entry.rationale?.trim());
}
