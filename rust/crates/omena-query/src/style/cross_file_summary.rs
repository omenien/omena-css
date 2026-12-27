use super::*;
use omena_syntax::ident::CanonicalCustomPropertyNameV0;

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static WORKSPACE_CROSS_FILE_SUMMARY_DIRECT_RECOMPUTES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
    static WORKSPACE_CROSS_FILE_SUMMARY_INTERNAL_COMPUTES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
}

#[cfg(any(test, feature = "test-support"))]
pub fn reset_workspace_cross_file_summary_direct_recompute_count_for_test() {
    WORKSPACE_CROSS_FILE_SUMMARY_DIRECT_RECOMPUTES.with(|count| count.set(0));
}

#[cfg(any(test, feature = "test-support"))]
pub fn read_workspace_cross_file_summary_direct_recompute_count_for_test() -> u64 {
    WORKSPACE_CROSS_FILE_SUMMARY_DIRECT_RECOMPUTES.with(|count| count.get())
}

#[cfg(any(test, feature = "test-support"))]
pub fn reset_workspace_cross_file_summary_internal_compute_count_for_test() {
    WORKSPACE_CROSS_FILE_SUMMARY_INTERNAL_COMPUTES.with(|count| count.set(0));
}

#[cfg(any(test, feature = "test-support"))]
pub fn read_workspace_cross_file_summary_internal_compute_count_for_test() -> u64 {
    WORKSPACE_CROSS_FILE_SUMMARY_INTERNAL_COMPUTES.with(|count| count.get())
}

#[cfg(any(test, feature = "test-support"))]
fn record_workspace_cross_file_summary_direct_recompute_for_test() {
    WORKSPACE_CROSS_FILE_SUMMARY_DIRECT_RECOMPUTES.with(|count| {
        count.set(count.get() + 1);
    });
}

#[cfg(any(test, feature = "test-support"))]
fn record_workspace_cross_file_summary_internal_compute_for_test() {
    WORKSPACE_CROSS_FILE_SUMMARY_INTERNAL_COMPUTES.with(|count| {
        count.set(count.get() + 1);
    });
}

pub(super) fn summarize_omena_query_cross_file_summary(
    style_fact_entries: &[OmenaQueryStyleFactEntry],
    css_modules_resolution: &OmenaQueryCssModulesCrossFileResolutionV0,
    sass_module_resolution: &OmenaQuerySassModuleCrossFileResolutionV0,
) -> OmenaQueryCrossFileSummaryV0 {
    let design_token_surfaces = style_fact_entries
        .iter()
        .map(style_design_token_surface_for_entry)
        .collect::<Vec<_>>();
    summarize_omena_query_cross_file_summary_from_design_token_surfaces(
        style_fact_entries.len(),
        design_token_surfaces.as_slice(),
        css_modules_resolution,
        sass_module_resolution,
    )
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
pub(super) fn summarize_omena_query_cross_file_summary_from_module_interfaces(
    module_interfaces: &[OmenaQueryModuleInterfaceProjectionV0],
    css_modules_resolution: &OmenaQueryCssModulesCrossFileResolutionV0,
    sass_module_resolution: &OmenaQuerySassModuleCrossFileResolutionV0,
) -> OmenaQueryCrossFileSummaryV0 {
    let design_token_surfaces = module_interfaces
        .iter()
        .map(style_design_token_surface_for_module_interface)
        .collect::<Vec<_>>();
    summarize_omena_query_cross_file_summary_from_design_token_surfaces(
        module_interfaces.len(),
        design_token_surfaces.as_slice(),
        css_modules_resolution,
        sass_module_resolution,
    )
}

fn summarize_omena_query_cross_file_summary_from_design_token_surfaces(
    style_count: usize,
    design_token_surfaces: &[OmenaQueryStyleDesignTokenSurfaceV0],
    css_modules_resolution: &OmenaQueryCssModulesCrossFileResolutionV0,
    sass_module_resolution: &OmenaQuerySassModuleCrossFileResolutionV0,
) -> OmenaQueryCrossFileSummaryV0 {
    #[cfg(any(test, feature = "test-support"))]
    record_workspace_cross_file_summary_internal_compute_for_test();

    let mut edges = Vec::new();

    for edge in &css_modules_resolution.edges {
        let edge_kind = match edge.import_kind {
            "composes" => "cssModulesComposesImport",
            "value" => "cssModulesValueImport",
            "icss" => "cssModulesIcssImport",
            _ => "cssModulesImport",
        };
        let provenance = match edge.import_kind {
            "composes" => vec![
                "omena-query.css-modules-cross-file-resolution",
                "omena-parser.css-module-composes-facts",
            ],
            "value" => vec![
                "omena-query.css-modules-cross-file-resolution",
                "omena-parser.css-module-value-facts",
            ],
            "icss" => vec![
                "omena-query.css-modules-cross-file-resolution",
                "omena-parser.icss-facts",
            ],
            _ => vec!["omena-query.css-modules-cross-file-resolution"],
        };
        edges.push(build_omena_query_cross_file_summary_edge(
            OmenaQueryCrossFileSummaryEdgeInput {
                edge_kind,
                from_kind: "style",
                from_path: edge.from_style_path.clone(),
                target_kind: edge.resolved_style_path.as_ref().map(|_| "style"),
                target_path: edge.resolved_style_path.clone(),
                source: Some(edge.source.clone()),
                owner_selector_name: None,
                local_name: None,
                remote_name: None,
                target_names: edge.imported_names.clone(),
                status: edge.status,
                provenance,
            },
        ));
    }

    for edge in &css_modules_resolution.composes_closure_edges {
        edges.push(build_omena_query_cross_file_summary_edge(
            OmenaQueryCrossFileSummaryEdgeInput {
                edge_kind: "cssModulesComposesClosure",
                from_kind: "style",
                from_path: edge.from_style_path.clone(),
                target_kind: Some("style"),
                target_path: Some(edge.target_style_path.clone()),
                source: None,
                owner_selector_name: Some(edge.owner_selector_name.clone()),
                local_name: None,
                remote_name: Some(edge.target_selector_name.clone()),
                target_names: vec![edge.target_selector_name.clone()],
                status: "reachable",
                provenance: omena_query_evidence_graph_provenance![
                    "omena-query.css-modules-cross-file-resolution",
                    "omena-parser.css-module-composes-facts",
                ],
            },
        ));
    }

    for edge in &css_modules_resolution.value_closure_edges {
        edges.push(build_omena_query_cross_file_summary_edge(
            OmenaQueryCrossFileSummaryEdgeInput {
                edge_kind: "cssModulesValueClosure",
                from_kind: "style",
                from_path: edge.from_style_path.clone(),
                target_kind: Some("style"),
                target_path: Some(edge.target_style_path.clone()),
                source: None,
                owner_selector_name: None,
                local_name: Some(edge.value_name.clone()),
                remote_name: Some(edge.target_value_name.clone()),
                target_names: vec![edge.target_value_name.clone()],
                status: "reachable",
                provenance: omena_query_evidence_graph_provenance![
                    "omena-query.css-modules-cross-file-resolution",
                    "omena-parser.css-module-value-facts",
                ],
            },
        ));
    }

    for edge in &css_modules_resolution.icss_closure_edges {
        edges.push(build_omena_query_cross_file_summary_edge(
            OmenaQueryCrossFileSummaryEdgeInput {
                edge_kind: "cssModulesIcssClosure",
                from_kind: "style",
                from_path: edge.from_style_path.clone(),
                target_kind: Some("style"),
                target_path: Some(edge.target_style_path.clone()),
                source: None,
                owner_selector_name: None,
                local_name: Some(edge.name.clone()),
                remote_name: Some(edge.target_name.clone()),
                target_names: vec![edge.target_name.clone()],
                status: "reachable",
                provenance: omena_query_evidence_graph_provenance![
                    "omena-query.css-modules-cross-file-resolution",
                    "omena-parser.icss-facts",
                ],
            },
        ));
    }

    for edge in &sass_module_resolution.edges {
        let edge_kind = cross_file_summary_module_edge_kind_for_style_path(
            edge.edge_kind,
            &edge.from_style_path,
        );
        edges.push(build_omena_query_cross_file_summary_edge(
            OmenaQueryCrossFileSummaryEdgeInput {
                edge_kind,
                from_kind: "style",
                from_path: edge.from_style_path.clone(),
                target_kind: edge.resolved_style_path.as_ref().map(|_| "style"),
                target_path: edge.resolved_style_path.clone(),
                source: Some(edge.source.clone()),
                owner_selector_name: None,
                local_name: edge.namespace.clone(),
                remote_name: edge.forward_prefix.clone(),
                target_names: edge.visibility_filter_names.clone(),
                status: edge.status,
                provenance: omena_query_evidence_graph_provenance![
                    "omena-query.sass-module-cross-file-resolution",
                    "omena-parser.sass-module-facts",
                ],
            },
        ));
    }

    for edge in &sass_module_resolution.graph_closure_edges {
        let edge_kind =
            cross_file_summary_module_graph_closure_edge_kind_for_style_path(&edge.from_style_path);
        edges.push(build_omena_query_cross_file_summary_edge(
            OmenaQueryCrossFileSummaryEdgeInput {
                edge_kind,
                from_kind: "style",
                from_path: edge.from_style_path.clone(),
                target_kind: Some("style"),
                target_path: Some(edge.target_style_path.clone()),
                source: None,
                owner_selector_name: None,
                local_name: edge.namespace.clone(),
                remote_name: edge.forward_prefix.clone(),
                target_names: edge.visibility_filter_names.clone(),
                status: "reachable",
                provenance: omena_query_evidence_graph_provenance![
                    "omena-query.sass-module-cross-file-resolution",
                    "omena-parser.sass-module-facts",
                ],
            },
        ));
    }

    let design_token_declarations =
        collect_design_token_declarations_by_name(design_token_surfaces);
    let design_token_reachability =
        collect_design_token_reachable_style_paths_by_origin(sass_module_resolution);

    for surface in design_token_surfaces {
        let local_declaration_keys = surface.custom_property_declarations.keys().collect();
        for (property_key, authored) in &surface.custom_property_references {
            let target = resolve_design_token_reference_target(
                surface.style_path.as_str(),
                property_key,
                &local_declaration_keys,
                &design_token_declarations,
                &design_token_reachability,
            );
            let provenance = target.provenance();
            let target_style_path = target.target_style_path;
            let status = target.status;
            let mut rendered_authored = String::new();
            let _ = omena_syntax::ident::render_authored(authored, &mut rendered_authored);
            edges.push(build_omena_query_cross_file_summary_edge(
                OmenaQueryCrossFileSummaryEdgeInput {
                    edge_kind: "styleDesignTokenReference",
                    from_kind: "style",
                    from_path: surface.style_path.clone(),
                    target_kind: target_style_path.as_ref().map(|_| "style"),
                    target_path: target_style_path,
                    source: None,
                    owner_selector_name: None,
                    local_name: Some(rendered_authored.clone()),
                    remote_name: None,
                    target_names: vec![rendered_authored],
                    status,
                    provenance,
                },
            ));
        }
    }

    edges.sort_by_key(|edge| edge.edge_id.clone());
    let summary_hash = stable_omena_query_cross_file_summary_hash(&edges);

    OmenaQueryCrossFileSummaryV0 {
        schema_version: "0",
        product: "omena-query.cross-file-summary",
        status: "summaryEdgeSeed",
        summary_scope: "styleSemanticGraphBatch",
        style_count,
        summary_edge_count: edges.len(),
        edge_kind_counts: summarize_omena_query_cross_file_summary_edge_kind_counts(&edges),
        summary_hash,
        edges,
        capabilities: OmenaQueryCrossFileSummaryCapabilitiesV0 {
            css_modules_composes_edges_ready: true,
            css_modules_value_edges_ready: true,
            css_modules_icss_edges_ready: true,
            sass_module_edges_ready: true,
            style_design_token_reference_edges_ready: true,
            source_selector_reference_edges_ready: false,
            stable_summary_hash_ready: true,
            linear_provenance_ready: true,
            linear_provenance_round_trip_ready: true,
            linear_provenance_semiring_laws_hold:
                summarize_omena_query_linear_provenance_semiring_laws().all_fixture_laws_hold,
        },
        next_priorities: vec![
            "sourceSelectorReferenceSummaryEdges",
            "summaryEdgeEquivalenceGate",
        ],
    }
}

#[derive(Debug, Clone)]
struct DesignTokenReferenceTarget {
    target_style_path: Option<String>,
    status: &'static str,
    resolution_provenance: Option<&'static str>,
}

impl DesignTokenReferenceTarget {
    fn provenance(&self) -> Vec<&'static str> {
        let mut provenance = vec![
            "omena-query.style-semantic-graph-batch",
            "omena-parser.custom-property-facts",
        ];
        if let Some(resolution_provenance) = self.resolution_provenance {
            provenance.push(resolution_provenance);
        }
        provenance
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct DesignTokenReachableStylePath {
    distance: usize,
    target_style_path: String,
}

#[derive(Debug, Clone)]
struct OmenaQueryStyleDesignTokenSurfaceV0 {
    style_path: String,
    custom_property_declarations: BTreeMap<CanonicalCustomPropertyNameV0, AuthoredPropertyTextV0>,
    custom_property_references: BTreeMap<CanonicalCustomPropertyNameV0, AuthoredPropertyTextV0>,
}

fn style_design_token_surface_for_entry(
    entry: &OmenaQueryStyleFactEntry,
) -> OmenaQueryStyleDesignTokenSurfaceV0 {
    let (custom_property_declarations, custom_property_references) =
        custom_property_index_names_for_entry(entry);
    OmenaQueryStyleDesignTokenSurfaceV0 {
        style_path: entry.style_path.clone(),
        custom_property_declarations,
        custom_property_references,
    }
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn style_design_token_surface_for_module_interface(
    projection: &OmenaQueryModuleInterfaceProjectionV0,
) -> OmenaQueryStyleDesignTokenSurfaceV0 {
    OmenaQueryStyleDesignTokenSurfaceV0 {
        style_path: projection.style_path.clone(),
        custom_property_declarations: projection
            .custom_property_decl_names
            .iter()
            .map(|key| {
                (
                    key.clone(),
                    AuthoredPropertyTextV0::new(key.as_str().to_string()),
                )
            })
            .collect(),
        custom_property_references: projection
            .custom_property_ref_names
            .iter()
            .map(|key| {
                (
                    key.clone(),
                    AuthoredPropertyTextV0::new(key.as_str().to_string()),
                )
            })
            .collect(),
    }
}

fn collect_design_token_declarations_by_name(
    design_token_surfaces: &[OmenaQueryStyleDesignTokenSurfaceV0],
) -> BTreeMap<CanonicalCustomPropertyNameV0, BTreeSet<String>> {
    let mut declarations_by_name =
        BTreeMap::<CanonicalCustomPropertyNameV0, BTreeSet<String>>::new();
    for surface in design_token_surfaces {
        for property_key in surface.custom_property_declarations.keys() {
            declarations_by_name
                .entry(property_key.clone())
                .or_default()
                .insert(surface.style_path.clone());
        }
    }
    declarations_by_name
}

fn collect_design_token_reachable_style_paths_by_origin(
    sass_module_resolution: &OmenaQuerySassModuleCrossFileResolutionV0,
) -> BTreeMap<String, Vec<DesignTokenReachableStylePath>> {
    let mut reachable_by_origin =
        BTreeMap::<String, BTreeSet<DesignTokenReachableStylePath>>::new();

    for edge in &sass_module_resolution.edges {
        if edge.status != "resolved" {
            continue;
        }
        let Some(target_style_path) = edge.resolved_style_path.as_ref() else {
            continue;
        };
        reachable_by_origin
            .entry(edge.from_style_path.clone())
            .or_default()
            .insert(DesignTokenReachableStylePath {
                distance: 1,
                target_style_path: target_style_path.clone(),
            });
    }

    for edge in &sass_module_resolution.graph_closure_edges {
        reachable_by_origin
            .entry(edge.from_style_path.clone())
            .or_default()
            .insert(DesignTokenReachableStylePath {
                distance: edge.depth,
                target_style_path: edge.target_style_path.clone(),
            });
    }

    reachable_by_origin
        .into_iter()
        .map(|(origin, reachable)| (origin, reachable.into_iter().collect()))
        .collect()
}

fn custom_property_index_names_for_entry(
    entry: &OmenaQueryStyleFactEntry,
) -> (
    BTreeMap<CanonicalCustomPropertyNameV0, AuthoredPropertyTextV0>,
    BTreeMap<CanonicalCustomPropertyNameV0, AuthoredPropertyTextV0>,
) {
    let (declaration_names, reference_names) =
        if let Some(index) = entry.semantic_runtime_index.as_ref() {
            (
                index.custom_property_decl_names.as_slice(),
                index.custom_property_ref_names.as_slice(),
            )
        } else {
            (
                entry.facts.custom_property_decl_names.as_slice(),
                entry.facts.custom_property_ref_names.as_slice(),
            )
        };

    (
        canonical_custom_property_spellings(declaration_names.iter()),
        canonical_custom_property_spellings(reference_names.iter()),
    )
}

fn canonical_custom_property_spellings<'a>(
    names: impl IntoIterator<Item = &'a AuthoredPropertyTextV0>,
) -> BTreeMap<CanonicalCustomPropertyNameV0, AuthoredPropertyTextV0> {
    names
        .into_iter()
        .map(|name| (name.to_custom_key(), name.clone()))
        .collect()
}

fn resolve_design_token_reference_target(
    from_style_path: &str,
    property_key: &CanonicalCustomPropertyNameV0,
    local_declarations: &BTreeSet<&CanonicalCustomPropertyNameV0>,
    declarations_by_name: &BTreeMap<CanonicalCustomPropertyNameV0, BTreeSet<String>>,
    reachable_by_origin: &BTreeMap<String, Vec<DesignTokenReachableStylePath>>,
) -> DesignTokenReferenceTarget {
    if local_declarations.contains(property_key) {
        return DesignTokenReferenceTarget {
            target_style_path: Some(from_style_path.to_string()),
            status: "localResolved",
            resolution_provenance: None,
        };
    }

    let Some(declaration_paths) = declarations_by_name.get(property_key) else {
        return DesignTokenReferenceTarget {
            target_style_path: None,
            status: "unresolvedReference",
            resolution_provenance: None,
        };
    };

    let Some(reachable_paths) = reachable_by_origin.get(from_style_path) else {
        return DesignTokenReferenceTarget {
            target_style_path: None,
            status: "unresolvedReference",
            resolution_provenance: None,
        };
    };

    let target_style_path = reachable_paths
        .iter()
        .filter(|reachable| declaration_paths.contains(reachable.target_style_path.as_str()))
        .min_by_key(|reachable| (reachable.distance, reachable.target_style_path.as_str()))
        .map(|reachable| reachable.target_style_path.clone());

    if let Some(target_style_path) = target_style_path {
        DesignTokenReferenceTarget {
            target_style_path: Some(target_style_path),
            status: "importResolved",
            resolution_provenance: Some("omena-query.sass-module-cross-file-resolution"),
        }
    } else {
        DesignTokenReferenceTarget {
            target_style_path: None,
            status: "unresolvedReference",
            resolution_provenance: None,
        }
    }
}

pub fn summarize_omena_query_source_selector_reference_cross_file_summary(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryCrossFileSummaryV0 {
    summarize_omena_query_source_selector_reference_cross_file_summary_with_resolution_inputs(
        style_sources,
        source_documents,
        package_manifests,
        &OmenaQueryStyleResolutionInputsV0::default(),
    )
}

pub fn summarize_omena_query_source_selector_reference_cross_file_summary_with_resolution_inputs(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryCrossFileSummaryV0 {
    let definitions =
        super::source_refs::summarize_omena_query_style_selector_definitions(style_sources);
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index = build_omena_resolver_style_module_confirmation_identity_index(
        &available_style_paths,
        resolution_inputs.disk_style_path_identities.as_slice(),
    );
    summarize_omena_query_source_selector_reference_cross_file_summary_with_definitions(
        style_sources,
        source_documents,
        package_manifests,
        resolution_inputs,
        definitions.as_slice(),
        None,
        Some(&resolver_identity_index),
    )
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
fn summarize_omena_query_source_selector_reference_cross_file_summary_from_module_interfaces(
    module_interfaces: &[OmenaQueryModuleInterfaceProjectionV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> OmenaQueryCrossFileSummaryV0 {
    let style_sources = module_interfaces
        .iter()
        .map(|projection| OmenaQueryStyleSourceInputV0 {
            style_path: projection.style_path.clone(),
            style_source: String::new(),
        })
        .collect::<Vec<_>>();
    let mut definitions = module_interfaces
        .iter()
        .flat_map(|projection| projection.style_selector_definitions.clone())
        .collect::<Vec<_>>();
    definitions.sort_by_key(|definition| {
        (
            definition.uri.clone(),
            definition.range.start.line,
            definition.range.start.character,
            definition.name.clone(),
        )
    });
    definitions.dedup_by(|left, right| {
        left.uri == right.uri && left.name == right.name && left.range == right.range
    });
    summarize_omena_query_source_selector_reference_cross_file_summary_with_definitions(
        style_sources.as_slice(),
        source_documents,
        package_manifests,
        resolution_inputs,
        definitions.as_slice(),
        Some(module_interfaces),
        resolver_identity_index,
    )
}

fn summarize_omena_query_source_selector_reference_cross_file_summary_with_definitions(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    definitions: &[OmenaQueryStyleSelectorDefinitionV0],
    modules: Option<&[OmenaQueryModuleInterfaceProjectionV0]>,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> OmenaQueryCrossFileSummaryV0 {
    let references = super::source_refs::references_on_interface(
        style_sources,
        source_documents,
        package_manifests,
        resolution_inputs,
        resolver_identity_index,
        modules,
        None,
    );
    let mut edges = references
        .into_iter()
        .map(|reference| {
            let candidate = reference.candidate;
            let source_candidate = OmenaQuerySourceSelectorCandidateV0 {
                kind: candidate.kind,
                name: candidate.name.clone(),
                range: candidate.range,
                source: candidate.source,
                target_style_uri: candidate.target_style_uri.clone(),
            };
            let matched_definitions =
                resolve_omena_query_style_selector_definitions_for_source_candidate(
                    &source_candidate,
                    definitions,
                );
            let target_names = if candidate.kind == "sourceSelectorPrefixReference" {
                matched_definitions
                    .iter()
                    .map(|definition| definition.name.clone())
                    .collect::<Vec<_>>()
            } else {
                vec![candidate.name.clone()]
            };
            let status = if matched_definitions.is_empty() {
                "unresolved"
            } else {
                "resolved"
            };
            build_omena_query_cross_file_summary_edge(OmenaQueryCrossFileSummaryEdgeInput {
                edge_kind: if candidate.kind == "sourceSelectorPrefixReference" {
                    candidate.kind
                } else {
                    "sourceSelectorReference"
                },
                from_kind: "source",
                from_path: candidate.uri,
                target_kind: candidate.target_style_uri.as_ref().map(|_| "style"),
                target_path: candidate.target_style_uri,
                source: None,
                owner_selector_name: None,
                local_name: Some(candidate.name),
                remote_name: None,
                target_names,
                status,
                provenance: omena_query_evidence_graph_provenance![
                    "omena-query.source-selector-references",
                    "omena-query.style-selector-definitions",
                ],
            })
        })
        .collect::<Vec<_>>();

    edges.sort_by_key(|edge| edge.edge_id.clone());
    let summary_hash = stable_omena_query_cross_file_summary_hash(&edges);

    OmenaQueryCrossFileSummaryV0 {
        schema_version: "0",
        product: "omena-query.cross-file-summary",
        status: "sourceSelectorSummaryEdgeSeed",
        summary_scope: "sourceSelectorReferences",
        style_count: style_sources.len(),
        summary_edge_count: edges.len(),
        edge_kind_counts: summarize_omena_query_cross_file_summary_edge_kind_counts(&edges),
        summary_hash,
        edges,
        capabilities: OmenaQueryCrossFileSummaryCapabilitiesV0 {
            css_modules_composes_edges_ready: false,
            css_modules_value_edges_ready: false,
            css_modules_icss_edges_ready: false,
            sass_module_edges_ready: false,
            style_design_token_reference_edges_ready: false,
            source_selector_reference_edges_ready: true,
            stable_summary_hash_ready: true,
            linear_provenance_ready: true,
            linear_provenance_round_trip_ready: true,
            linear_provenance_semiring_laws_hold:
                summarize_omena_query_linear_provenance_semiring_laws().all_fixture_laws_hold,
        },
        next_priorities: Vec::new(),
    }
}

pub fn summarize_omena_query_workspace_cross_file_summary(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
) -> OmenaQueryCrossFileSummaryV0 {
    summarize_omena_query_workspace_cross_file_summary_with_resolution_inputs(
        style_sources,
        source_documents,
        package_manifests,
        &OmenaQueryStyleResolutionInputsV0::default(),
    )
}

pub(in crate::style) struct OmenaQueryWorkspaceCrossFileSummarySubstrateV0<'a> {
    pub(in crate::style) style_fact_entries: &'a [OmenaQueryStyleFactEntry],
    pub(in crate::style) css_modules_resolution: &'a OmenaQueryCssModulesCrossFileResolutionV0,
    pub(in crate::style) sass_module_resolution: &'a OmenaQuerySassModuleCrossFileResolutionV0,
}

pub fn summarize_omena_query_workspace_cross_file_summary_with_resolution_inputs(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> OmenaQueryCrossFileSummaryV0 {
    let available_style_paths = style_sources
        .iter()
        .map(|source| source.style_path.as_str())
        .collect::<BTreeSet<_>>();
    let resolver_identity_index = build_omena_resolver_style_module_confirmation_identity_index(
        &available_style_paths,
        resolution_inputs.disk_style_path_identities.as_slice(),
    );
    #[cfg(feature = "salsa-memo")]
    {
        let mut host = super::salsa_memo::OmenaQueryStyleMemoHostV0::new();
        if let Some(selector) = host.workspace_revision_selector_with_identity_index(
            style_sources,
            source_documents,
            package_manifests,
            &[],
            resolution_inputs,
            &resolver_identity_index,
        ) {
            return selector.workspace_cross_file_summary().clone();
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    record_workspace_cross_file_summary_direct_recompute_for_test();

    let style_pairs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = super::collect_omena_query_style_fact_entries(style_pairs.as_slice());
    let css_modules_resolution =
        super::summarize_css_modules_cross_file_resolution_with_resolution_inputs_and_identity_index(
            &style_fact_entries,
            package_manifests,
            resolution_inputs,
            &resolver_identity_index,
        );
    let sass_module_resolution = super::summarize_sass_module_cross_file_resolution(
        &style_fact_entries,
        package_manifests,
        &resolution_inputs.bundler_path_mappings,
        &resolution_inputs.tsconfig_path_mappings,
        resolution_inputs.sass_load_paths.as_deref(),
    );
    summarize_omena_query_workspace_cross_file_summary_with_substrate(
        style_sources,
        source_documents,
        package_manifests,
        OmenaQueryWorkspaceCrossFileSummarySubstrateV0 {
            style_fact_entries: &style_fact_entries,
            css_modules_resolution: &css_modules_resolution,
            sass_module_resolution: &sass_module_resolution,
        },
        resolution_inputs,
        Some(&resolver_identity_index),
    )
}

/// Substrate-threaded core of the workspace cross-file summary (RFC 0009 Pillar B
/// stage-2, #65): the workspace-diagnostics monolith hands in its precomputed ENTRIES /
/// css-modules (RES-E) / Sass-without-path-mappings (RES-C) slots instead of letting
/// this function rebuild them from the same corpus. The source-selector leg still
/// re-parses `source_documents` internally (not covered by the substrate). The pub
/// entry point above keeps collecting for its external callers.
pub(super) fn summarize_omena_query_workspace_cross_file_summary_with_substrate(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    substrate: OmenaQueryWorkspaceCrossFileSummarySubstrateV0<'_>,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> OmenaQueryCrossFileSummaryV0 {
    let style_summary = summarize_omena_query_cross_file_summary(
        substrate.style_fact_entries,
        substrate.css_modules_resolution,
        substrate.sass_module_resolution,
    );
    summarize_omena_query_workspace_cross_file_summary_from_style_summary(
        style_sources,
        source_documents,
        package_manifests,
        style_summary,
        resolution_inputs,
        resolver_identity_index,
    )
}

pub(super) fn summarize_omena_query_workspace_cross_file_summary_from_style_summary(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    style_summary: OmenaQueryCrossFileSummaryV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> OmenaQueryCrossFileSummaryV0 {
    #[cfg(any(test, feature = "test-support"))]
    record_workspace_cross_file_summary_internal_compute_for_test();

    let definitions =
        super::source_refs::summarize_omena_query_style_selector_definitions(style_sources);
    let source_summary =
        summarize_omena_query_source_selector_reference_cross_file_summary_with_definitions(
            style_sources,
            source_documents,
            package_manifests,
            resolution_inputs,
            definitions.as_slice(),
            None,
            resolver_identity_index,
        );

    merge_omena_query_cross_file_summaries(
        "workspaceSummaryEdgeSeed",
        "workspaceStyleAndSource",
        style_sources.len(),
        &[style_summary, source_summary],
    )
}

#[cfg_attr(not(feature = "salsa-memo"), allow(dead_code))]
pub(super) fn summarize_omena_query_workspace_cross_file_summary_from_module_interfaces(
    module_interfaces: &[OmenaQueryModuleInterfaceProjectionV0],
    source_documents: &[OmenaQuerySourceDocumentInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    style_summary: OmenaQueryCrossFileSummaryV0,
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    resolver_identity_index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
) -> OmenaQueryCrossFileSummaryV0 {
    #[cfg(any(test, feature = "test-support"))]
    record_workspace_cross_file_summary_internal_compute_for_test();

    let source_summary =
        summarize_omena_query_source_selector_reference_cross_file_summary_from_module_interfaces(
            module_interfaces,
            source_documents,
            package_manifests,
            resolution_inputs,
            resolver_identity_index,
        );

    merge_omena_query_cross_file_summaries(
        "workspaceSummaryEdgeSeed",
        "workspaceStyleAndSource",
        module_interfaces.len(),
        &[style_summary, source_summary],
    )
}

pub fn summarize_omena_query_categorical_design_system_cross_project_summary(
    project_summaries: &[(&str, &OmenaQueryCrossFileSummaryV0)],
) -> OmenaQueryCategoricalDesignSystemCrossProjectSummaryV0 {
    let models = project_summaries
        .iter()
        .map(|(project_id, summary)| {
            build_omena_query_checker_design_system_model_from_project_summary_v0(
                "omena-query.cross-project-design-system-theory",
                DesignSystemProjectSummaryInputV0 {
                    schema_version: CATEGORICAL_SCHEMA_VERSION_V0,
                    product: "omena-categorical.design-system-project-summary-input",
                    layer_marker: CATEGORICAL_LAYER_MARKER_V0,
                    feature_gate: CATEGORICAL_FEATURE_GATE_V0,
                    project_id: (*project_id).to_string(),
                    source_product: summary.product,
                    summary_hash: summary.summary_hash.clone(),
                    summary_edge_count: summary.summary_edge_count,
                    edge_kind_counts: summary
                        .edge_kind_counts
                        .iter()
                        .map(|entry| DesignSystemEdgeKindCountV0 {
                            schema_version: CATEGORICAL_SCHEMA_VERSION_V0,
                            product: "omena-categorical.design-system-edge-kind-count",
                            layer_marker: CATEGORICAL_LAYER_MARKER_V0,
                            feature_gate: CATEGORICAL_FEATURE_GATE_V0,
                            edge_kind: entry.edge_kind.to_string(),
                            count: entry.count,
                        })
                        .collect(),
                },
            )
        })
        .collect::<Vec<_>>();
    let invariant_summary = compare_omena_query_checker_design_system_models_for_invariant_v0(
        "omena-query.cross-project-design-system-edge-kind-symmetry",
        &models,
    );
    let product_path_evidence_ready =
        project_summaries.len() >= 2 && invariant_summary.model_count == project_summaries.len();

    OmenaQueryCategoricalDesignSystemCrossProjectSummaryV0 {
        schema_version: "0",
        product: "omena-query.categorical-design-system-cross-project-summary",
        claim_scope: "productPathComputedCrossProjectSummary",
        source_product: "omena-query.cross-file-summary",
        theory_product: "omena-categorical.design-system-theory",
        project_count: project_summaries.len(),
        product_path_evidence_ready,
        models,
        invariant_summary,
        deferred_residuals: vec!["rust/omena-categorical/verify-cross-project-symmetry"],
    }
}

const M4_AXIS_C_REQUIRED_EDGE_KINDS: [&str; 14] = [
    "cssModulesComposesImport",
    "cssModulesComposesClosure",
    "cssModulesValueImport",
    "cssModulesValueClosure",
    "cssModulesIcssImport",
    "cssModulesIcssClosure",
    "sassUse",
    "sassForward",
    "sassImport",
    "sassModuleGraphClosure",
    "lessImport",
    "lessModuleGraphClosure",
    "styleDesignTokenReference",
    "sourceSelectorReference",
];

pub fn summarize_omena_query_m4_axis_c_readiness() -> OmenaQueryM4AxisCReadinessSummaryV0 {
    let button_style_source = m4_axis_c_button_style_source("./base.module.scss");
    let style_sources = m4_axis_c_style_sources(button_style_source.as_str());
    let source_documents = m4_axis_c_source_documents("styles.root");
    let package_manifests = m4_axis_c_package_manifests("./dist/theme.css");
    let style_pairs = style_sources
        .iter()
        .map(|source| (source.style_path.as_str(), source.style_source.as_str()))
        .collect::<Vec<_>>();
    let style_fact_entries = super::collect_omena_query_style_fact_entries(style_pairs.as_slice());
    let css_modules_resolution =
        super::summarize_css_modules_cross_file_resolution(&style_fact_entries, &package_manifests);
    let sass_module_resolution = super::summarize_sass_module_cross_file_resolution(
        &style_fact_entries,
        &package_manifests,
        &[],
        &[],
        None,
    );
    let style_summary = summarize_omena_query_cross_file_summary(
        &style_fact_entries,
        &css_modules_resolution,
        &sass_module_resolution,
    );
    let source_summary = summarize_omena_query_source_selector_reference_cross_file_summary(
        style_sources.as_slice(),
        source_documents.as_slice(),
        package_manifests.as_slice(),
    );
    let workspace_summary = merge_omena_query_cross_file_summaries(
        "workspaceSummaryEdgeSeed",
        "workspaceStyleAndSource",
        style_sources.len(),
        &[style_summary.clone(), source_summary.clone()],
    );

    let required_edge_kind_counts =
        m4_axis_c_required_edge_kind_counts(&workspace_summary.edge_kind_counts);
    let required_edge_kinds_ready = required_edge_kind_counts
        .iter()
        .all(|entry| entry.count > 0);
    let issue_63_provenance_round_trip_ready =
        workspace_summary.capabilities.linear_provenance_ready
            && workspace_summary
                .capabilities
                .linear_provenance_round_trip_ready
            && workspace_summary.linear_provenance_round_trips_legacy_labels();
    let issue_65_summary_edge_equivalence_ready = required_edge_kinds_ready
        && style_summary.summary_edge_count
            == m4_axis_c_expected_style_summary_edge_count(
                &style_fact_entries,
                &css_modules_resolution,
                &sass_module_resolution,
            )
        && source_summary.edges.iter().any(|edge| {
            edge.edge_kind == "sourceSelectorReference"
                && edge.local_name.as_deref() == Some("root")
                && edge.status == "resolved"
        })
        && workspace_summary.summary_edge_count
            == m4_axis_c_merged_edge_id_count(&style_summary, &source_summary);

    let source_changed = summarize_omena_query_workspace_cross_file_summary(
        style_sources.as_slice(),
        m4_axis_c_source_documents("styles.missing").as_slice(),
        package_manifests.as_slice(),
    );
    let style_changed = summarize_omena_query_workspace_cross_file_summary(
        m4_axis_c_style_sources(m4_axis_c_button_style_source("./missing.module.scss").as_str())
            .as_slice(),
        source_documents.as_slice(),
        package_manifests.as_slice(),
    );
    let package_changed = summarize_omena_query_workspace_cross_file_summary(
        style_sources.as_slice(),
        source_documents.as_slice(),
        m4_axis_c_package_manifests("./dist/alt.css").as_slice(),
    );
    let summary_hash_invalidation_ready = workspace_summary.summary_hash
        != source_changed.summary_hash
        && workspace_summary.summary_hash != style_changed.summary_hash
        && workspace_summary.summary_hash != package_changed.summary_hash;
    let ready = issue_63_provenance_round_trip_ready
        && issue_65_summary_edge_equivalence_ready
        && summary_hash_invalidation_ready;

    OmenaQueryM4AxisCReadinessSummaryV0 {
        schema_version: "0",
        product: "omena-query.m4-axis-c-readiness",
        status: if ready {
            "m4AxisCReady"
        } else {
            "m4AxisCNeedsWork"
        },
        required_edge_kind_count: M4_AXIS_C_REQUIRED_EDGE_KINDS.len(),
        required_edge_kind_counts,
        workspace_edge_count: workspace_summary.summary_edge_count,
        issue_63_provenance_round_trip_ready,
        issue_65_summary_edge_equivalence_ready,
        summary_hash_invalidation_ready,
        summary_hash_samples: OmenaQueryM4AxisCSummaryHashSamplesV0 {
            baseline: workspace_summary.summary_hash,
            source_selector_change: source_changed.summary_hash,
            style_edge_change: style_changed.summary_hash,
            package_manifest_change: package_changed.summary_hash,
        },
        checked_surfaces: vec![
            "linear-provenance-round-trip",
            "summary-edge-resolution-equivalence",
            "source-selector-summary-edge",
            "less-module-edge-vocabulary",
            "workspace-summary-hash-source-invalidation",
            "workspace-summary-hash-style-invalidation",
            "workspace-summary-hash-package-manifest-invalidation",
        ],
        next_priorities: if ready {
            vec![]
        } else {
            vec![
                "completeM4AxisCProvenanceRoundTrip",
                "completeM4AxisCSummaryEdgeEquivalence",
                "completeM4AxisCSummaryHashInvalidation",
            ]
        },
    }
}

fn m4_axis_c_button_style_source(composes_target: &str) -> String {
    format!(
        r#"@use "@design/tokens/theme";
@forward "./palette";
@import "./legacy";
@value primary as localPrimary from "./tokens.module.scss";
:import("./tokens.module.scss") {{ imported: exported; }}
:export {{ forwarded: imported; }}
.root {{ composes: base from "{composes_target}"; color: var(--brand); }}"#
    )
}

fn m4_axis_c_style_sources(button_style_source: &str) -> Vec<OmenaQueryStyleSourceInputV0> {
    vec![
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/node_modules/@design/tokens/dist/theme.css".to_string(),
            style_source: ":root { --brand: theme; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/node_modules/@design/tokens/dist/alt.css".to_string(),
            style_source: ":root { --brand: alt; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/src/base.module.scss".to_string(),
            style_source: ".base { display: block; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/src/tokens.module.scss".to_string(),
            style_source: "@value primary: red; :export { raw: red; exported: raw; }".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/src/_palette.scss".to_string(),
            style_source: "$tone: red;".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/src/_legacy.scss".to_string(),
            style_source: "$legacy: blue;".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/src/tokens.less".to_string(),
            style_source: "@tone: red;".to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/src/Button.module.less".to_string(),
            style_source: r#"@import "./tokens.less"; .button { color: @tone; }"#.to_string(),
        },
        OmenaQueryStyleSourceInputV0 {
            style_path: "/fake/workspace/src/Button.module.scss".to_string(),
            style_source: button_style_source.to_string(),
        },
    ]
}

fn m4_axis_c_source_documents(class_expression: &str) -> Vec<OmenaQuerySourceDocumentInputV0> {
    vec![OmenaQuerySourceDocumentInputV0 {
        source_path: "/fake/workspace/src/Button.tsx".to_string(),
        source_source: format!(
            "import styles from './Button.module.scss';\nconst cls = {class_expression};\n"
        ),
        source_syntax_index: None,
        has_unresolved_style_import: false,
    }]
}

fn m4_axis_c_package_manifests(style_export_target: &str) -> Vec<OmenaQueryStylePackageManifestV0> {
    vec![OmenaQueryStylePackageManifestV0 {
        package_json_path: "/fake/workspace/node_modules/@design/tokens/package.json".to_string(),
        package_json_source: format!(
            r#"{{"exports":{{"./theme":{{"style":"{style_export_target}"}}}}}}"#
        ),
    }]
}

fn m4_axis_c_required_edge_kind_counts(
    edge_kind_counts: &[OmenaQueryCrossFileSummaryEdgeKindCountV0],
) -> Vec<OmenaQueryCrossFileSummaryEdgeKindCountV0> {
    let observed = edge_kind_counts
        .iter()
        .map(|entry| (entry.edge_kind, entry.count))
        .collect::<BTreeMap<_, _>>();
    M4_AXIS_C_REQUIRED_EDGE_KINDS
        .iter()
        .map(|edge_kind| OmenaQueryCrossFileSummaryEdgeKindCountV0 {
            edge_kind,
            count: observed.get(edge_kind).copied().unwrap_or(0),
        })
        .collect()
}

fn m4_axis_c_expected_style_summary_edge_count(
    style_fact_entries: &[super::OmenaQueryStyleFactEntry],
    css_modules_resolution: &OmenaQueryCssModulesCrossFileResolutionV0,
    sass_module_resolution: &OmenaQuerySassModuleCrossFileResolutionV0,
) -> usize {
    let custom_property_reference_count = style_fact_entries
        .iter()
        .map(|entry| custom_property_index_names_for_entry(entry).1.len())
        .sum::<usize>();

    css_modules_resolution.edges.len()
        + css_modules_resolution.composes_closure_edges.len()
        + css_modules_resolution.value_closure_edges.len()
        + css_modules_resolution.icss_closure_edges.len()
        + sass_module_resolution.edges.len()
        + sass_module_resolution.graph_closure_edges.len()
        + custom_property_reference_count
}

fn m4_axis_c_merged_edge_id_count(
    style_summary: &OmenaQueryCrossFileSummaryV0,
    source_summary: &OmenaQueryCrossFileSummaryV0,
) -> usize {
    style_summary
        .edges
        .iter()
        .chain(source_summary.edges.iter())
        .map(|edge| edge.edge_id.as_str())
        .collect::<BTreeSet<_>>()
        .len()
}

fn cross_file_summary_module_edge_kind_for_style_path(
    edge_kind: &'static str,
    style_path: &str,
) -> &'static str {
    if edge_kind == "sassImport"
        && omena_parser_dialect_for_style_path(style_path) == omena_parser::StyleDialect::Less
    {
        return "lessImport";
    }
    edge_kind
}

fn cross_file_summary_module_graph_closure_edge_kind_for_style_path(
    style_path: &str,
) -> &'static str {
    if omena_parser_dialect_for_style_path(style_path) == omena_parser::StyleDialect::Less {
        "lessModuleGraphClosure"
    } else {
        "sassModuleGraphClosure"
    }
}

fn merge_omena_query_cross_file_summaries(
    status: &'static str,
    summary_scope: &'static str,
    style_count: usize,
    summaries: &[OmenaQueryCrossFileSummaryV0],
) -> OmenaQueryCrossFileSummaryV0 {
    let mut edges = summaries
        .iter()
        .flat_map(|summary| summary.edges.clone())
        .collect::<Vec<_>>();
    edges.sort_by_key(|edge| edge.edge_id.clone());
    edges.dedup_by(|left, right| left.edge_id == right.edge_id);
    let summary_hash = stable_omena_query_cross_file_summary_hash(edges.as_slice());

    OmenaQueryCrossFileSummaryV0 {
        schema_version: "0",
        product: "omena-query.cross-file-summary",
        status,
        summary_scope,
        style_count,
        summary_edge_count: edges.len(),
        edge_kind_counts: summarize_omena_query_cross_file_summary_edge_kind_counts(&edges),
        summary_hash,
        edges,
        capabilities: merge_omena_query_cross_file_summary_capabilities(summaries),
        next_priorities: vec!["workspaceSummaryHashInvalidationGate"],
    }
}

fn merge_omena_query_cross_file_summary_capabilities(
    summaries: &[OmenaQueryCrossFileSummaryV0],
) -> OmenaQueryCrossFileSummaryCapabilitiesV0 {
    OmenaQueryCrossFileSummaryCapabilitiesV0 {
        css_modules_composes_edges_ready: summaries
            .iter()
            .any(|summary| summary.capabilities.css_modules_composes_edges_ready),
        css_modules_value_edges_ready: summaries
            .iter()
            .any(|summary| summary.capabilities.css_modules_value_edges_ready),
        css_modules_icss_edges_ready: summaries
            .iter()
            .any(|summary| summary.capabilities.css_modules_icss_edges_ready),
        sass_module_edges_ready: summaries
            .iter()
            .any(|summary| summary.capabilities.sass_module_edges_ready),
        style_design_token_reference_edges_ready: summaries.iter().any(|summary| {
            summary
                .capabilities
                .style_design_token_reference_edges_ready
        }),
        source_selector_reference_edges_ready: summaries
            .iter()
            .any(|summary| summary.capabilities.source_selector_reference_edges_ready),
        stable_summary_hash_ready: summaries
            .iter()
            .all(|summary| summary.capabilities.stable_summary_hash_ready),
        linear_provenance_ready: summaries
            .iter()
            .all(|summary| summary.capabilities.linear_provenance_ready),
        linear_provenance_round_trip_ready: summaries
            .iter()
            .all(|summary| summary.capabilities.linear_provenance_round_trip_ready)
            && summaries
                .iter()
                .all(OmenaQueryCrossFileSummaryV0::linear_provenance_round_trips_legacy_labels),
        linear_provenance_semiring_laws_hold: summaries
            .iter()
            .all(|summary| summary.capabilities.linear_provenance_semiring_laws_hold),
    }
}

#[derive(Debug, Clone)]
struct OmenaQueryCrossFileSummaryEdgeInput {
    edge_kind: &'static str,
    from_kind: &'static str,
    target_kind: Option<&'static str>,
    from_path: String,
    target_path: Option<String>,
    source: Option<String>,
    owner_selector_name: Option<String>,
    local_name: Option<String>,
    remote_name: Option<String>,
    target_names: Vec<String>,
    status: &'static str,
    provenance: Vec<&'static str>,
}

fn build_omena_query_cross_file_summary_edge(
    input: OmenaQueryCrossFileSummaryEdgeInput,
) -> OmenaQueryCrossFileSummaryEdgeV0 {
    let edge_id = omena_query_cross_file_summary_edge_id(&input);
    let linear_provenance = summarize_omena_query_linear_provenance_with_support_count(
        input.provenance.as_slice(),
        linear_provenance_support_count(&input),
    );

    OmenaQueryCrossFileSummaryEdgeV0 {
        edge_id,
        edge_kind: input.edge_kind,
        from_kind: input.from_kind,
        from_path: input.from_path,
        target_kind: input.target_kind,
        target_path: input.target_path,
        source: input.source,
        owner_selector_name: input.owner_selector_name,
        local_name: input.local_name,
        remote_name: input.remote_name,
        target_names: input.target_names,
        status: input.status,
        provenance: input.provenance,
        linear_provenance,
    }
}

fn linear_provenance_support_count(input: &OmenaQueryCrossFileSummaryEdgeInput) -> u8 {
    if !cross_file_summary_status_has_supported_target(input.status) {
        return 0;
    }
    input.target_names.len().max(1).min(usize::from(u8::MAX)) as u8
}

fn cross_file_summary_status_has_supported_target(status: &str) -> bool {
    matches!(
        status,
        "resolved" | "reachable" | "localResolved" | "importResolved" | "external"
    )
}

fn omena_query_cross_file_summary_edge_id(input: &OmenaQueryCrossFileSummaryEdgeInput) -> String {
    format!(
        "{}|fromKind:{}|from:{}|targetKind:{}|target:{}|source:{}|owner:{}|local:{}|remote:{}|names:{}",
        input.edge_kind,
        input.from_kind,
        input.from_path,
        input.target_kind.unwrap_or("-"),
        input.target_path.as_deref().unwrap_or("-"),
        input.source.as_deref().unwrap_or("-"),
        input.owner_selector_name.as_deref().unwrap_or("-"),
        input.local_name.as_deref().unwrap_or("-"),
        input.remote_name.as_deref().unwrap_or("-"),
        input.target_names.join(",")
    )
}

fn stable_omena_query_cross_file_summary_hash(
    edges: &[OmenaQueryCrossFileSummaryEdgeV0],
) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    stable_omena_query_hash_piece(&mut hash, "omena-query.cross-file-summary");
    stable_omena_query_hash_piece(&mut hash, "0");
    for edge in edges {
        stable_omena_query_hash_piece(&mut hash, edge.edge_id.as_str());
        stable_omena_query_hash_piece(&mut hash, edge.status);
        stable_omena_query_hash_piece(&mut hash, edge.linear_provenance.semiring_identifier());
        let term_count = edge.linear_provenance.term_count.to_string();
        stable_omena_query_hash_piece(&mut hash, term_count.as_str());
        for term in &edge.linear_provenance.terms {
            let coefficient = term.coefficient.to_string();
            stable_omena_query_hash_piece(&mut hash, coefficient.as_str());
            stable_omena_query_hash_piece(&mut hash, term.label);
        }
    }
    format!("{hash:016x}")
}

fn summarize_omena_query_cross_file_summary_edge_kind_counts(
    edges: &[OmenaQueryCrossFileSummaryEdgeV0],
) -> Vec<OmenaQueryCrossFileSummaryEdgeKindCountV0> {
    let mut counts = BTreeMap::<&'static str, usize>::new();
    for edge in edges {
        *counts.entry(edge.edge_kind).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(edge_kind, count)| OmenaQueryCrossFileSummaryEdgeKindCountV0 { edge_kind, count })
        .collect()
}

fn stable_omena_query_hash_piece(hash: &mut u64, piece: &str) {
    for byte in piece.as_bytes() {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x100000001b3);
    }
    *hash ^= 0xff;
    *hash = hash.wrapping_mul(0x100000001b3);
}
