use omena_query_transform_runner::{
    TargetTransformOptionsV0, all_transform_pass_kinds, plan_target_transforms_from_query,
    plan_transform_passes_checked,
};
use omena_resolver::omena_resolver_style_identity_generation;
use omena_sif::{compute_omena_sif_leaf_hash_v1, write_omena_canonical_json_bytes_v1};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{OmenaQueryStylePackageManifestV0, OmenaQueryStyleSourceInputV0};

const BUILD_SNAPSHOT_SCHEMA_VERSION_V0: &str = "0";
const BUILD_SNAPSHOT_PRODUCT_V0: &str = "omena-query.build-snapshot-digest";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryBuildSnapshotContentInputV0 {
    pub path: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryBuildSnapshotIdentityInputV0 {
    pub target_path: String,
    pub style_sources: Vec<OmenaQueryStyleSourceInputV0>,
    #[serde(default)]
    pub package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
    #[serde(default)]
    pub config_inputs: Vec<OmenaQueryBuildSnapshotContentInputV0>,
    #[serde(default)]
    pub pass_ids: Vec<String>,
    pub target_query: Option<String>,
    #[serde(default)]
    pub target_options: TargetTransformOptionsV0,
    #[serde(default)]
    pub adapter_environment: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryBuildSnapshotContentDigestV0 {
    pub path: String,
    pub content_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryBuildSnapshotIdentityV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub content_hash_algorithm: &'static str,
    pub digest: String,
    pub target_source_digest: String,
    pub style_source_digests: Vec<OmenaQueryBuildSnapshotContentDigestV0>,
    pub package_manifest_digests: Vec<OmenaQueryBuildSnapshotContentDigestV0>,
    pub config_digests: Vec<OmenaQueryBuildSnapshotContentDigestV0>,
    pub resolver_generation: u64,
    pub target_data_snapshot_id: String,
    pub engine_abi_version: String,
    pub pass_plan_digest: String,
    pub requested_pass_ids: Vec<String>,
    pub ordered_pass_ids: Vec<String>,
    pub unknown_pass_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct BuildSnapshotNativeIdentityV0 {
    resolver_generation: u64,
    target_data_snapshot_id: String,
    engine_abi_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct BuildSnapshotDigestMaterialV0<'a> {
    schema_version: &'static str,
    product: &'static str,
    target_path: &'a str,
    target_source_digest: &'a str,
    style_source_digests: &'a [OmenaQueryBuildSnapshotContentDigestV0],
    package_manifest_digests: &'a [OmenaQueryBuildSnapshotContentDigestV0],
    config_digests: &'a [OmenaQueryBuildSnapshotContentDigestV0],
    native_identity: &'a BuildSnapshotNativeIdentityV0,
    pass_plan_digest: &'a str,
    requested_pass_ids: &'a [String],
    ordered_pass_ids: &'a [String],
    unknown_pass_ids: &'a [String],
    target_query: &'a Option<String>,
    target_options: TargetTransformOptionsV0,
    adapter_environment: &'a Value,
}

/// Build the adapter's target plan from exactly the sources and manifests
/// supplied for this request. The desktop convenience API may discover project
/// files on disk. A cacheable adapter request cannot acquire such hidden inputs.
pub fn build_omena_query_target_from_inputs_v0(
    path: &str,
    sources: &[OmenaQueryStyleSourceInputV0],
    query: &str,
    options: TargetTransformOptionsV0,
    passes: &[String],
    context: &crate::OmenaQueryTransformExecutionContextV0,
    package_manifests: Vec<OmenaQueryStylePackageManifestV0>,
) -> Result<crate::OmenaQueryConsumerBuildSummaryV0, String> {
    let resolution = crate::OmenaQueryStyleResolutionInputsV0 {
        package_manifests,
        ..Default::default()
    };
    let mut summary = crate::execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_build_inputs(
        path, sources, query, context, crate::OmenaQueryTargetConsumerBuildInputsV0 {
            target_options: options, additional_pass_ids: passes, resolution_inputs: &resolution,
            build_options: &Default::default(),
        },
    )?;
    crate::attach_omena_query_consumer_build_source_map_v3_with_sources_and_resolution_inputs(
        &mut summary,
        sources,
        &resolution,
    );
    Ok(summary)
}

pub fn compute_omena_query_build_snapshot_identity_v0(
    input: &OmenaQueryBuildSnapshotIdentityInputV0,
) -> Result<OmenaQueryBuildSnapshotIdentityV0, String> {
    let target_plan = plan_target_transforms_from_query(
        input.target_query.as_deref().unwrap_or("modern"),
        input.target_options,
    );
    let native_identity = BuildSnapshotNativeIdentityV0 {
        resolver_generation: omena_resolver_style_identity_generation(),
        target_data_snapshot_id: target_plan.target_data_snapshot_id,
        engine_abi_version: format!("omena-query@{}", env!("CARGO_PKG_VERSION")),
    };
    compute_build_snapshot_identity_with_native_facts(input, native_identity)
}

fn compute_build_snapshot_identity_with_native_facts(
    input: &OmenaQueryBuildSnapshotIdentityInputV0,
    native_identity: BuildSnapshotNativeIdentityV0,
) -> Result<OmenaQueryBuildSnapshotIdentityV0, String> {
    let style_source_digests = digest_style_sources(input.style_sources.as_slice())?;
    let package_manifest_digests = digest_package_manifests(input.package_manifests.as_slice())?;
    let config_digests = digest_content_inputs(input.config_inputs.as_slice(), "config")?;
    let target_source_digest = style_source_digests
        .iter()
        .find(|entry| entry.path == input.target_path)
        .map(|entry| entry.content_digest.clone())
        .ok_or_else(|| {
            format!(
                "build snapshot target {} is absent from styleSources",
                input.target_path
            )
        })?;

    let available_passes = all_transform_pass_kinds();
    let mut requested_passes = Vec::new();
    let mut unknown_pass_ids = Vec::new();
    let effective = if let Some(query) = &input.target_query {
        let target = plan_target_transforms_from_query(query, input.target_options);
        let source = input
            .style_sources
            .iter()
            .find(|s| s.style_path == input.target_path)
            .ok_or("missing target source")?;
        let stages = input
            .adapter_environment
            .get("inputStages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|v| v.get("stage").and_then(Value::as_str) == Some("preprocessed"))
            .filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect();
        crate::style::snapshot_target_pass_ids(
            input,
            &source.style_source,
            stages,
            &target.transform_plan,
        )
    } else {
        crate::style::compute_effective_pass_ids(&input.pass_ids)
    };
    for pass_id in &effective {
        match available_passes
            .iter()
            .copied()
            .find(|candidate| candidate.id() == pass_id)
        {
            Some(pass) => requested_passes.push(pass),
            None => unknown_pass_ids.push(pass_id.clone()),
        }
    }
    let pass_plan = plan_transform_passes_checked(requested_passes.as_slice())
        .map_err(|error| format!("transform pass planning rejected: {error:?}"))?;
    let ordered_pass_ids = pass_plan
        .ordered_pass_ids
        .iter()
        .map(|pass_id| (*pass_id).to_owned())
        .collect::<Vec<_>>();
    // Include registry contracts, target policy and staged input selection.
    // Two equal orderings can still differ in proof and execution obligations.
    let pass_plan_digest = canonical_digest(&(
        &pass_plan,
        registry_digest()?,
        native_identity.target_data_snapshot_id.as_str(),
        &input.target_query,
        input.target_options,
    ))?;

    let material = BuildSnapshotDigestMaterialV0 {
        schema_version: BUILD_SNAPSHOT_SCHEMA_VERSION_V0,
        product: BUILD_SNAPSHOT_PRODUCT_V0,
        target_path: input.target_path.as_str(),
        target_source_digest: target_source_digest.as_str(),
        style_source_digests: style_source_digests.as_slice(),
        package_manifest_digests: package_manifest_digests.as_slice(),
        config_digests: config_digests.as_slice(),
        native_identity: &native_identity,
        pass_plan_digest: pass_plan_digest.as_str(),
        requested_pass_ids: input.pass_ids.as_slice(),
        ordered_pass_ids: ordered_pass_ids.as_slice(),
        unknown_pass_ids: unknown_pass_ids.as_slice(),
        target_query: &input.target_query,
        target_options: input.target_options,
        adapter_environment: &input.adapter_environment,
    };
    let digest = canonical_digest(&material)?;

    Ok(OmenaQueryBuildSnapshotIdentityV0 {
        schema_version: BUILD_SNAPSHOT_SCHEMA_VERSION_V0,
        product: BUILD_SNAPSHOT_PRODUCT_V0,
        content_hash_algorithm: "blake3",
        digest,
        target_source_digest,
        style_source_digests,
        package_manifest_digests,
        config_digests,
        resolver_generation: native_identity.resolver_generation,
        target_data_snapshot_id: native_identity.target_data_snapshot_id,
        engine_abi_version: native_identity.engine_abi_version,
        pass_plan_digest,
        requested_pass_ids: input.pass_ids.clone(),
        ordered_pass_ids,
        unknown_pass_ids,
    })
}

fn registry_digest() -> Result<&'static str, String> {
    static REGISTRY: std::sync::OnceLock<Result<String, String>> = std::sync::OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            canonical_digest(&omena_query_transform_runner::default_transform_pass_registry())
        })
        .as_deref()
        .map_err(Clone::clone)
}

fn digest_style_sources(
    inputs: &[OmenaQueryStyleSourceInputV0],
) -> Result<Vec<OmenaQueryBuildSnapshotContentDigestV0>, String> {
    digest_path_sources(
        inputs
            .iter()
            .map(|input| (input.style_path.as_str(), input.style_source.as_str())),
        "style source",
    )
}

fn digest_package_manifests(
    inputs: &[OmenaQueryStylePackageManifestV0],
) -> Result<Vec<OmenaQueryBuildSnapshotContentDigestV0>, String> {
    digest_path_sources(
        inputs.iter().map(|input| {
            (
                input.package_json_path.as_str(),
                input.package_json_source.as_str(),
            )
        }),
        "package manifest",
    )
}

fn digest_content_inputs(
    inputs: &[OmenaQueryBuildSnapshotContentInputV0],
    kind: &str,
) -> Result<Vec<OmenaQueryBuildSnapshotContentDigestV0>, String> {
    digest_path_sources(
        inputs
            .iter()
            .map(|input| (input.path.as_str(), input.source.as_str())),
        kind,
    )
}

fn digest_path_sources<'a>(
    inputs: impl IntoIterator<Item = (&'a str, &'a str)>,
    kind: &str,
) -> Result<Vec<OmenaQueryBuildSnapshotContentDigestV0>, String> {
    let mut digests = inputs
        .into_iter()
        .map(|(path, source)| OmenaQueryBuildSnapshotContentDigestV0 {
            path: path.to_owned(),
            content_digest: compute_omena_sif_leaf_hash_v1(source.as_bytes())
                .as_str()
                .to_owned(),
        })
        .collect::<Vec<_>>();
    digests.sort_by(|left, right| left.path.cmp(&right.path));
    for pair in digests.windows(2) {
        if pair[0].path == pair[1].path {
            return Err(format!("duplicate {kind} path: {}", pair[0].path));
        }
    }
    Ok(digests)
}

fn canonical_digest(value: &impl Serialize) -> Result<String, String> {
    let bytes = write_omena_canonical_json_bytes_v1(value)
        .map_err(|error| format!("build snapshot canonicalization failed: {error}"))?;
    Ok(compute_omena_sif_leaf_hash_v1(bytes.as_slice())
        .as_str()
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use omena_resolver::invalidate_omena_resolver_style_identity_cache;

    fn fixture_input() -> OmenaQueryBuildSnapshotIdentityInputV0 {
        OmenaQueryBuildSnapshotIdentityInputV0 {
            target_path: "/workspace/App.module.css".to_owned(),
            style_sources: vec![
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/workspace/App.module.css".to_owned(),
                    style_source: "@import \"./tokens.module.css\";".to_owned(),
                },
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/workspace/tokens.module.css".to_owned(),
                    style_source: ":root { --brand: red; }".to_owned(),
                },
            ],
            package_manifests: vec![OmenaQueryStylePackageManifestV0 {
                package_json_path: "/workspace/package.json".to_owned(),
                package_json_source: "{\"exports\":{}}".to_owned(),
            }],
            config_inputs: vec![OmenaQueryBuildSnapshotContentInputV0 {
                path: "/workspace/omena.config.json".to_owned(),
                source: "{\"build\":{\"minify\":false}}".to_owned(),
            }],
            pass_ids: vec!["comment-strip".to_owned()],
            target_query: Some("chrome 122".to_owned()),
            target_options: TargetTransformOptionsV0::default(),
            adapter_environment: serde_json::json!({"sourceMap": true}),
        }
    }

    fn native_facts() -> BuildSnapshotNativeIdentityV0 {
        BuildSnapshotNativeIdentityV0 {
            resolver_generation: 7,
            target_data_snapshot_id: "blake3:target-data".to_owned(),
            engine_abi_version: "omena-query@0.4.0".to_owned(),
        }
    }

    #[test]
    fn every_content_family_changes_the_build_snapshot_digest() -> Result<(), String> {
        let baseline = fixture_input();
        let baseline_digest =
            compute_build_snapshot_identity_with_native_facts(&baseline, native_facts())?.digest;

        let mut source_changed = baseline.clone();
        source_changed.style_sources[1].style_source = ":root { --brand: blue; }".to_owned();
        let mut manifest_changed = baseline.clone();
        manifest_changed.package_manifests[0].package_json_source =
            "{\"exports\":{\".\":\"./blue.css\"}}".to_owned();
        let mut config_changed = baseline.clone();
        config_changed.config_inputs[0].source = "{\"build\":{\"minify\":true}}".to_owned();

        for (family, changed) in [
            ("style-source", source_changed),
            ("package-manifest", manifest_changed),
            ("config", config_changed),
        ] {
            let digest =
                compute_build_snapshot_identity_with_native_facts(&changed, native_facts())?.digest;
            assert_ne!(
                digest, baseline_digest,
                "{family} content must change the build snapshot digest"
            );
        }
        Ok(())
    }

    #[test]
    fn every_native_identity_family_changes_the_build_snapshot_digest() -> Result<(), String> {
        let input = fixture_input();
        let baseline = compute_build_snapshot_identity_with_native_facts(&input, native_facts())?;

        let mut resolver_changed = native_facts();
        resolver_changed.resolver_generation += 1;
        let mut target_data_changed = native_facts();
        target_data_changed.target_data_snapshot_id = "blake3:new-target-data".to_owned();
        let mut abi_changed = native_facts();
        abi_changed.engine_abi_version = "omena-query@next".to_owned();

        for (family, facts) in [
            ("resolver-generation", resolver_changed),
            ("target-data-snapshot", target_data_changed),
            ("engine-abi", abi_changed),
        ] {
            let changed = compute_build_snapshot_identity_with_native_facts(&input, facts)?;
            assert_ne!(
                changed.digest, baseline.digest,
                "{family} must change the build snapshot digest"
            );
        }
        Ok(())
    }

    #[test]
    fn adapter_environment_and_target_options_change_the_build_snapshot_digest()
    -> Result<(), String> {
        let baseline = fixture_input();
        let baseline_digest =
            compute_build_snapshot_identity_with_native_facts(&baseline, native_facts())?.digest;

        let mut environment_changed = baseline.clone();
        environment_changed.adapter_environment = serde_json::json!({"sourceMap": false});
        let environment_digest = compute_build_snapshot_identity_with_native_facts(
            &environment_changed,
            native_facts(),
        )?
        .digest;

        let mut target_options_changed = baseline;
        target_options_changed.target_options.allow_scope_flatten = true;
        let target_options_digest = compute_build_snapshot_identity_with_native_facts(
            &target_options_changed,
            native_facts(),
        )?
        .digest;

        assert_ne!(environment_digest, baseline_digest);
        assert_ne!(target_options_digest, baseline_digest);
        assert_ne!(target_options_digest, environment_digest);
        Ok(())
    }

    #[test]
    fn live_resolver_generation_changes_the_public_build_snapshot_digest() -> Result<(), String> {
        let input = fixture_input();
        let before = compute_omena_query_build_snapshot_identity_v0(&input)?;
        invalidate_omena_resolver_style_identity_cache();
        let after = compute_omena_query_build_snapshot_identity_v0(&input)?;

        assert_eq!(after.resolver_generation, before.resolver_generation + 1);
        assert_ne!(after.digest, before.digest);
        Ok(())
    }

    #[test]
    fn pass_plan_and_target_query_changes_are_bound() -> Result<(), String> {
        let baseline = fixture_input();
        let baseline_identity =
            compute_build_snapshot_identity_with_native_facts(&baseline, native_facts())?;

        let mut pass_changed = baseline.clone();
        pass_changed.pass_ids.push("color-compression".to_owned());
        let pass_identity =
            compute_build_snapshot_identity_with_native_facts(&pass_changed, native_facts())?;
        assert_ne!(
            pass_identity.pass_plan_digest,
            baseline_identity.pass_plan_digest
        );
        assert_ne!(pass_identity.digest, baseline_identity.digest);

        let mut target_changed = baseline;
        target_changed.target_query = Some("safari 16.2".to_owned());
        let target_identity =
            compute_build_snapshot_identity_with_native_facts(&target_changed, native_facts())?;
        assert_ne!(target_identity.digest, baseline_identity.digest);
        Ok(())
    }

    #[test]
    fn target_identity_matches_actual_execution_including_conflicts_and_automatic_passes()
    -> Result<(), String> {
        let mut input = fixture_input();
        input.target_query = Some("ie 11".into());
        input.pass_ids = vec!["comment-strip".into()];
        for (source, feature) in [
            (
                "/* color-mix( */ .x{color:color(srgb 1 0 0)}",
                Some("color-function-lowering"),
            ),
            (
                ".x{color:color-mix(in srgb, red, blue);content:'color('}",
                Some("color-mix-lowering"),
            ),
            (".x{color:black}", None),
        ] {
            input.style_sources[0].style_source = source.into();
            let snapshot =
                compute_build_snapshot_identity_with_native_facts(&input, native_facts())?;
            let built=crate::execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes(
                &input.target_path,source,"ie 11",&Default::default(),input.target_options,&input.pass_ids);
            assert_eq!(snapshot.ordered_pass_ids, built.execution.ordered_pass_ids);
            if let Some(id) = feature {
                assert!(
                    built.execution.executed_pass_ids.contains(&id),
                    "{:?}",
                    built.execution.ordered_pass_ids
                );
            }
        }
        let source = "/* must survive */ .a{color:color-mix(in srgb,color(srgb 1 0 0),blue)}";
        input.style_sources[0].style_source = source.into();
        let result = compute_build_snapshot_identity_with_native_facts(&input, native_facts());
        assert!(matches!(result,Err(reason) if reason.contains("UnorderedPassConflict")));
        let actual=crate::execute_omena_query_consumer_build_style_source_for_target_query_with_context_options_and_additional_passes(
            &input.target_path,source,"ie 11",&Default::default(),input.target_options,&input.pass_ids);
        assert_eq!(actual.execution.output_css, source);
        assert!(actual.execution.executed_pass_ids.is_empty());
        assert_eq!(
            actual
                .execution
                .pass_plan
                .conflicting_unordered_pass_pairs
                .len(),
            1
        );
        let plan = crate::summarize_omena_query_transform_plan_from_target_query(
            &input.target_path,
            source,
            "ie 11",
            input.target_options,
            crate::default_omena_query_transform_print_options(),
        );
        assert_eq!(
            plan.combined_plan.conflicting_unordered_pass_pairs,
            actual.execution.pass_plan.conflicting_unordered_pass_pairs
        );
        assert_eq!(plan.execution.mutation_count, 0);
        assert_eq!(plan.print.css, source);
        Ok(())
    }

    #[test]
    fn duplicate_or_missing_style_paths_fail_closed() -> Result<(), String> {
        let mut missing = fixture_input();
        missing.style_sources.remove(0);
        let missing_error =
            match compute_build_snapshot_identity_with_native_facts(&missing, native_facts()) {
                Err(error) => error,
                Ok(_) => return Err("a missing target source must fail closed".to_owned()),
            };
        assert!(
            missing_error.contains("absent from styleSources"),
            "missing target source failure must identify the absent style source"
        );

        let mut duplicate = fixture_input();
        duplicate
            .style_sources
            .push(duplicate.style_sources[0].clone());
        let duplicate_error =
            match compute_build_snapshot_identity_with_native_facts(&duplicate, native_facts()) {
                Err(error) => error,
                Ok(_) => return Err("a duplicate style source path must fail closed".to_owned()),
            };
        assert!(
            duplicate_error.contains("duplicate style source path"),
            "duplicate style source failure must identify the duplicated path"
        );
        Ok(())
    }
    #[test]
    fn phase_ten_contributions_participate_in_target_selection() -> Result<(), String> {
        let root = "/app/entry.css";
        let mut input = OmenaQueryBuildSnapshotIdentityInputV0 {
            target_path: root.into(),
            style_sources: vec![
                OmenaQueryStyleSourceInputV0 {
                    style_path: root.into(),
                    style_source: "@import \"./child.css\";".into(),
                },
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/app/child.css".into(),
                    style_source: String::new(),
                },
            ],
            package_manifests: vec![],
            config_inputs: vec![],
            pass_ids: vec![],
            target_query: Some("chrome 100".into()),
            target_options: Default::default(),
            adapter_environment: serde_json::Value::Null,
        };
        let build = |sources: &[_]| {
            crate::execute_omena_query_consumer_build_style_sources_for_target_query_with_options(
                root,
                sources,
                "chrome 100",
                Default::default(),
                &[],
            )
        };
        for (css, pass, name) in [
            (
                ".a{color:color(srgb 1 0 0)}",
                "color-function-lowering",
                "color(",
            ),
            (
                ".a{color:color-mix(in srgb, red, blue)}",
                "color-mix-lowering",
                "color-mix(",
            ),
        ] {
            input.style_sources[1].style_source = css.into();
            let s = compute_build_snapshot_identity_with_native_facts(
                &input,
                BuildSnapshotNativeIdentityV0 {
                    resolver_generation: 1,
                    target_data_snapshot_id: "t".into(),
                    engine_abi_version: "v".into(),
                },
            )?;
            let built = build(&input.style_sources)?;
            assert_eq!(s.ordered_pass_ids, built.execution.ordered_pass_ids);
            assert!(
                s.ordered_pass_ids.iter().any(|id| id == pass),
                "{:?} {}",
                s.ordered_pass_ids,
                built.execution.output_css
            );
            assert!(
                !built.execution.output_css.contains(name),
                "{}",
                built.execution.output_css
            );
        }
        input.style_sources[1]
            .style_source
            .push_str(".b{color:color(srgb 1 0 0)}");
        let rejected = build(&input.style_sources)?;
        assert_eq!(
            rejected.execution.output_css,
            input.style_sources[0].style_source
        );
        assert!(rejected.execution.executed_pass_ids.is_empty());
        assert_eq!(rejected.execution.mutation_count, 0);
        assert!(!rejected.execution.decisions.is_empty());
        assert!(
            build_omena_query_target_from_inputs_v0(
                root,
                &input.style_sources,
                "chrome 100",
                Default::default(),
                &["comment-strip".into()],
                &Default::default(),
                vec![]
            )
            .is_err()
        );
        assert!(
            compute_build_snapshot_identity_with_native_facts(
                &input,
                BuildSnapshotNativeIdentityV0 {
                    resolver_generation: 1,
                    target_data_snapshot_id: "t".into(),
                    engine_abi_version: "v".into()
                }
            )
            .is_err()
        );
        Ok(())
    }
    #[test]
    fn target_input_api_consumes_the_passes_in_its_snapshot_and_maps_the_output()
    -> Result<(), String> {
        let path = "/work/App.css";
        let source = "/*gone*/ .a{color:color(srgb 1 0 0)}";
        let input = OmenaQueryBuildSnapshotIdentityInputV0 {
            target_path: path.into(),
            style_sources: vec![OmenaQueryStyleSourceInputV0 {
                style_path: path.into(),
                style_source: source.into(),
            }],
            package_manifests: vec![],
            config_inputs: vec![],
            pass_ids: vec!["comment-strip".into()],
            target_query: Some("chrome 100".into()),
            target_options: Default::default(),
            adapter_environment: Value::Null,
        };
        let plan = compute_build_snapshot_identity_with_native_facts(
            &input,
            BuildSnapshotNativeIdentityV0 {
                resolver_generation: 0,
                target_data_snapshot_id: "test".into(),
                engine_abi_version: "test".into(),
            },
        )?;
        let build = |ids: &[String]| {
            build_omena_query_target_from_inputs_v0(
                path,
                &input.style_sources,
                "chrome 100",
                input.target_options,
                ids,
                &Default::default(),
                vec![],
            )
        };
        let result = build(&input.pass_ids)?;
        assert_eq!(plan.ordered_pass_ids, result.execution.ordered_pass_ids);
        assert!(
            result
                .execution
                .executed_pass_ids
                .contains(&"comment-strip")
        );
        assert!(!result.execution.output_css.contains("gone"));
        assert!(!result.execution.output_css.contains("color("));
        assert!(result.source_map_v3.is_some());
        assert!(build(&["unknown-pass".into()]).is_err());
        Ok(())
    }

    #[test]
    fn target_planning_tracks_routed_values_and_preserves_legacy_refusals() -> Result<(), String> {
        let mut input = fixture_input();
        input.style_sources.truncate(1);
        input.style_sources[0].style_source = ".btn { color:var(--brand); }".into();
        input.target_query = Some("chrome 100".into());
        input.pass_ids = vec!["design-token-routing".into()];
        input.adapter_environment = serde_json::json!({"context":{"designTokenRoutes":[{"tokenName":"--brand","routedValue":"color(srgb 1 0 0)"}]}});
        let ctx = serde_json::from_value(input.adapter_environment["context"].clone())
            .map_err(|e| e.to_string())?;
        let identity = compute_build_snapshot_identity_with_native_facts(&input, native_facts())?;
        let result = build_omena_query_target_from_inputs_v0(
            &input.target_path,
            &input.style_sources,
            "chrome 100",
            input.target_options,
            &input.pass_ids,
            &ctx,
            vec![],
        )?;
        assert_eq!(identity.ordered_pass_ids, result.execution.ordered_pass_ids);
        assert!(
            result.execution.output_css.contains("rgb(255 0 0)"),
            "{}",
            result.execution.output_css
        );
        let dual = ".btn{background:color-mix(in srgb,red,blue)}@supports(color:color(display-p3 1 0 0)){.btn{background:color(display-p3 1 0 0)}}";
        input.style_sources[0].style_source = dual.into();
        let result=crate::execute_omena_query_consumer_build_style_sources_for_target_query_with_context_and_options(&input.target_path,&input.style_sources,"chrome 100",&Default::default(),input.target_options,&[])?;
        assert_eq!(result.execution.output_css, dual);
        assert_eq!(result.execution.mutation_count, 0);
        assert!(result.execution.executed_pass_ids.is_empty());
        assert!(!result.execution.decisions.is_empty());
        Ok(())
    }
}
