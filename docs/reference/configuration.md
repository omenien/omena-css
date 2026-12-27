---
title: Configuration reference
description: Generated keys and typed owners for omena.toml.
kind: reference
status: stable
products: [configuration]
owner: cli
sourceOfTruth: generated
---

<!-- Generated from product code. Do not edit by hand. -->

# Configuration reference

Canonical `omena.toml` keys use camelCase. Nested override entries are shown with `[]`.

| Key path                                           | Typed owner                   |
| -------------------------------------------------- | ----------------------------- |
| `build.allowLayerFlatten`                          | `OmenaBuildConfig`            |
| `build.allowLogicalToPhysical`                     | `OmenaBuildConfig`            |
| `build.allowScopeFlatten`                          | `OmenaBuildConfig`            |
| `build.bundle`                                     | `OmenaBuildConfig`            |
| `build.bundleEntries`                              | `OmenaBuildConfig`            |
| `build.closedStyleWorld`                           | `OmenaBuildConfig`            |
| `build.contextJson`                                | `OmenaBuildConfig`            |
| `build.dropDarkModeMediaQueries`                   | `OmenaBuildConfig`            |
| `build.enableContainerStaticEval`                  | `OmenaBuildConfig`            |
| `build.enableMediaStaticEval`                      | `OmenaBuildConfig`            |
| `build.enableSupportsStaticEval`                   | `OmenaBuildConfig`            |
| `build.engineInputJson`                            | `OmenaBuildConfig`            |
| `build.inputSourceMaps`                            | `OmenaBuildConfig`            |
| `build.legacyEmission`                             | `OmenaBuildConfig`            |
| `build.minify`                                     | `OmenaBuildConfig`            |
| `build.output`                                     | `OmenaBuildConfig`            |
| `build.packageManifests`                           | `OmenaBuildConfig`            |
| `build.passes`                                     | `OmenaBuildConfig`            |
| `build.postcssCompat`                              | `OmenaBuildConfig`            |
| `build.sourceMap`                                  | `OmenaBuildConfig`            |
| `build.sources`                                    | `OmenaBuildConfig`            |
| `build.splitOutDir`                                | `OmenaBuildConfig`            |
| `build.targetQuery`                                | `OmenaBuildConfig`            |
| `build.treeShake`                                  | `OmenaBuildConfig`            |
| `ci.precisionRegression`                           | `OmenaCiConfig`               |
| `ci.transformRejection`                            | `OmenaCiConfig`               |
| `extends`                                          | `OmenaConfig`                 |
| `format.indentWidth`                               | `OmenaFormatConfig`           |
| `format.lineWidth`                                 | `OmenaFormatConfig`           |
| `format.mode`                                      | `OmenaFormatConfig`           |
| `intelligence.tailwind.classFunctions`             | `OmenaTailwindConfig`         |
| `intelligence.tailwind.configPath`                 | `OmenaTailwindConfig`         |
| `intelligence.tailwind.enabled`                    | `OmenaTailwindConfig`         |
| `lint.profile`                                     | `OmenaLintConfig`             |
| `lint.stylelintCompat`                             | `OmenaLintConfig`             |
| `minify.profile`                                   | `OmenaMinifyConfig`           |
| `minify.target`                                    | `OmenaMinifyConfig`           |
| `modules.declarationDir`                           | `OmenaModulesConfig`          |
| `modules.hashStrategy`                             | `OmenaModulesConfig`          |
| `modules.include`                                  | `OmenaModulesConfig`          |
| `modules.interfaceFile`                            | `OmenaModulesConfig`          |
| `modules.typedDefinitions`                         | `OmenaModulesConfig`          |
| `overrides[].build.allowLayerFlatten`              | `OmenaBuildConfig`            |
| `overrides[].build.allowLogicalToPhysical`         | `OmenaBuildConfig`            |
| `overrides[].build.allowScopeFlatten`              | `OmenaBuildConfig`            |
| `overrides[].build.bundle`                         | `OmenaBuildConfig`            |
| `overrides[].build.bundleEntries`                  | `OmenaBuildConfig`            |
| `overrides[].build.closedStyleWorld`               | `OmenaBuildConfig`            |
| `overrides[].build.contextJson`                    | `OmenaBuildConfig`            |
| `overrides[].build.dropDarkModeMediaQueries`       | `OmenaBuildConfig`            |
| `overrides[].build.enableContainerStaticEval`      | `OmenaBuildConfig`            |
| `overrides[].build.enableMediaStaticEval`          | `OmenaBuildConfig`            |
| `overrides[].build.enableSupportsStaticEval`       | `OmenaBuildConfig`            |
| `overrides[].build.engineInputJson`                | `OmenaBuildConfig`            |
| `overrides[].build.inputSourceMaps`                | `OmenaBuildConfig`            |
| `overrides[].build.legacyEmission`                 | `OmenaBuildConfig`            |
| `overrides[].build.minify`                         | `OmenaBuildConfig`            |
| `overrides[].build.output`                         | `OmenaBuildConfig`            |
| `overrides[].build.packageManifests`               | `OmenaBuildConfig`            |
| `overrides[].build.passes`                         | `OmenaBuildConfig`            |
| `overrides[].build.postcssCompat`                  | `OmenaBuildConfig`            |
| `overrides[].build.sourceMap`                      | `OmenaBuildConfig`            |
| `overrides[].build.sources`                        | `OmenaBuildConfig`            |
| `overrides[].build.splitOutDir`                    | `OmenaBuildConfig`            |
| `overrides[].build.targetQuery`                    | `OmenaBuildConfig`            |
| `overrides[].build.treeShake`                      | `OmenaBuildConfig`            |
| `overrides[].ci.precisionRegression`               | `OmenaCiConfig`               |
| `overrides[].ci.transformRejection`                | `OmenaCiConfig`               |
| `overrides[].format.indentWidth`                   | `OmenaFormatConfig`           |
| `overrides[].format.lineWidth`                     | `OmenaFormatConfig`           |
| `overrides[].format.mode`                          | `OmenaFormatConfig`           |
| `overrides[].intelligence.tailwind.classFunctions` | `OmenaTailwindConfig`         |
| `overrides[].intelligence.tailwind.configPath`     | `OmenaTailwindConfig`         |
| `overrides[].intelligence.tailwind.enabled`        | `OmenaTailwindConfig`         |
| `overrides[].lint.profile`                         | `OmenaLintConfig`             |
| `overrides[].lint.stylelintCompat`                 | `OmenaLintConfig`             |
| `overrides[].minify.profile`                       | `OmenaMinifyConfig`           |
| `overrides[].minify.target`                        | `OmenaMinifyConfig`           |
| `overrides[].modules.declarationDir`               | `OmenaModulesConfig`          |
| `overrides[].modules.hashStrategy`                 | `OmenaModulesConfig`          |
| `overrides[].modules.include`                      | `OmenaModulesConfig`          |
| `overrides[].modules.interfaceFile`                | `OmenaModulesConfig`          |
| `overrides[].modules.typedDefinitions`             | `OmenaModulesConfig`          |
| `overrides[].patterns`                             | `OmenaConfigOverride`         |
| `overrides[].sass.loadPaths`                       | `OmenaSassConfig`             |
| `overrides[].sass.oracle`                          | `OmenaSassConfig`             |
| `overrides[].sass.sif`                             | `OmenaSassConfig`             |
| `overrides[].style.languages`                      | `OmenaStyleConfig`            |
| `overrides[].style.sourceLanguages`                | `OmenaStyleConfig`            |
| `overrides[].verify.evidence`                      | `OmenaVerifyConfig`           |
| `overrides[].verify.externalCorpus`                | `OmenaVerifyConfig`           |
| `overrides[].verify.translationValidation`         | `OmenaVerifyConfig`           |
| `overrides[].workspace.roots`                      | `OmenaWorkspaceConfig`        |
| `overrides[].workspace.session.enabled`            | `OmenaWorkspaceSessionConfig` |
| `overrides[].workspace.session.idleTimeoutMs`      | `OmenaWorkspaceSessionConfig` |
| `overrides[].workspace.session.maxResponseBytes`   | `OmenaWorkspaceSessionConfig` |
| `overrides[].workspace.session.requestDeadlineMs`  | `OmenaWorkspaceSessionConfig` |
| `sass.loadPaths`                                   | `OmenaSassConfig`             |
| `sass.oracle`                                      | `OmenaSassConfig`             |
| `sass.sif`                                         | `OmenaSassConfig`             |
| `style.languages`                                  | `OmenaStyleConfig`            |
| `style.sourceLanguages`                            | `OmenaStyleConfig`            |
| `verify.evidence`                                  | `OmenaVerifyConfig`           |
| `verify.externalCorpus`                            | `OmenaVerifyConfig`           |
| `verify.translationValidation`                     | `OmenaVerifyConfig`           |
| `workspace.roots`                                  | `OmenaWorkspaceConfig`        |
| `workspace.session.enabled`                        | `OmenaWorkspaceSessionConfig` |
| `workspace.session.idleTimeoutMs`                  | `OmenaWorkspaceSessionConfig` |
| `workspace.session.maxResponseBytes`               | `OmenaWorkspaceSessionConfig` |
| `workspace.session.requestDeadlineMs`              | `OmenaWorkspaceSessionConfig` |
