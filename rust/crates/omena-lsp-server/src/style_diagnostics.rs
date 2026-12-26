use super::*;
use crate::style_diagnostics_snapshot::{
    LspStyleDiagnosticsRenderInputsV0, attach_workspace_snapshot_id_to_diagnostics,
    current_style_workspace_snapshot_id,
};
pub(crate) fn resolve_style_diagnostics(state: &LspShellState, params: Option<&Value>) -> Value {
    let document_uri = document_uri_from_params(params);
    let mut result = resolve_style_diagnostics_for_uri(state, &document_uri);
    // This opt-in view is evaluated after the normal diagnostics cache. Target
    // observations never enter the target-independent workspace slot.
    let (Some(query), Some(items), Some(document)) = (
        params
            .and_then(|p| p.get("targetQuery"))
            .and_then(Value::as_str),
        result.as_array_mut(),
        state.document(&document_uri),
    ) else {
        return result;
    };
    let text = document.text.as_str();
    let index = omena_syntax::OmenaLineIndexV0::new(text);
    let check = match omena_query::check_omena_query_style_target(&document_uri, text, query) {
        Ok(v) => v,
        Err(reason) => {
            items.push(json!({"source":"omena","code":"targetInputUnavailable","severity":3,"message":reason,
                "range":crate::protocol::parser_range_for_byte_span_with_line_index(text,&index,Default::default())}));
            return result;
        }
    };
    for site in check.conditions {
        if site.witness.provenance_preserved {
            continue;
        }
        let span = omena_query::ParserByteSpanV0 {
            start: site.source_span_start,
            end: site.source_span_end,
        };
        items.push(json!({
            "source":"omena","code":"unverifiedTargetCondition","severity":3,
            "message":format!("Keep @supports {} for {} ({})",site.witness.condition,query,site.witness.reason),
            "range":crate::protocol::parser_range_for_byte_span_with_line_index(text,&index,span),
            "data":{"targetQuery":query,"targetDataSnapshotId":check.target_query.target_data_snapshot_id,
                "profile":check.target_query.profile_id,"documentVersion":document.version,"witness":site.witness}
        }));
    }
    result
}

pub(crate) fn resolve_document_diagnostics_for_uri(
    state: &LspShellState,
    document_uri: &str,
) -> Value {
    if is_style_document_uri(document_uri) {
        resolve_style_diagnostics_for_uri(state, document_uri)
    } else {
        resolve_source_diagnostics_for_uri(state, document_uri)
    }
}

pub(crate) fn resolve_style_diagnostics_for_uri(
    state: &LspShellState,
    document_uri: &str,
) -> Value {
    let Some(document) = state.document(document_uri) else {
        return json!([]);
    };
    let Some((_, candidates)) = style_hover_candidates_for_document(document) else {
        return json!([]);
    };
    let query_candidates = candidates
        .iter()
        .map(query_style_hover_candidate_from_lsp)
        .collect::<Vec<_>>();
    let style_sources = style_sources_from_open_documents(
        state,
        document.workspace_folder_uri.as_deref(),
        Some(document.uri.as_str()),
    );
    let source_documents = source_documents_for_style_absence_diagnostics(
        state,
        document.workspace_folder_uri.as_deref(),
    );
    let external_sifs = state.resolution.external_sifs.as_slice();
    // Resolve aliases identically across usage collection and navigation.
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, document.workspace_folder_uri.as_deref());
    let disk_cache_slot = crate::disk_cache::disk_diagnostics_cache_slot_for_serial_resolve(
        state,
        document.workspace_folder_uri.as_deref(),
        document.uri.as_str(),
        &crate::disk_cache::DiskDiagnosticsCacheEnvironmentComponentsV1 {
            style_sources: style_sources.as_slice(),
            source_documents: source_documents.as_slice(),
            package_manifests: state.resolution.package_manifests.as_slice(),
            external_sifs,
            resolution_inputs: &resolution_inputs,
            severity: state.diagnostics.severity,
            deep_analysis: state.diagnostics.deep_analysis,
        },
    );
    let mut oracle_cached_diagnostics = None;
    if let Some(slot) = disk_cache_slot.as_ref()
        && let Some(cached_diagnostics) = slot.load()
    {
        // Shadow oracle (was wave-only, leaving serial-served corpus shapes
        // unsampled): a verified hit still recomputes and byte-compares.
        if crate::disk_cache::disk_diagnostics_cache_oracle_engaged() {
            oracle_cached_diagnostics = Some(cached_diagnostics);
        } else {
            let surface_snapshot_id = current_style_workspace_snapshot_id(state)
                .or_else(|| slot.load_workspace_snapshot_id());
            return attach_workspace_snapshot_id_to_diagnostics(
                cached_diagnostics,
                surface_snapshot_id,
            );
        }
    }
    // Use the salsa-memoized host (or straight-line fallback without the feature);
    // both arms share query-level per-edge external classification.
    #[cfg(feature = "salsa-style-diagnostics")]
    let (workspace_diagnostics_summary, committed_cross_file_summary, workspace_snapshot_id) = {
        let ledger_epoch = state.tide_ledger.epoch();
        let mut host_slot = state.style_memo_host.borrow_mut();
        let host = host_slot.get_or_insert_with(|| {
            omena_query::OmenaQueryStyleMemoHostV0::with_engine(&state.workspace_engine)
        });
        host.workspace_style_diagnostics_with_selector(
            document.uri.as_str(),
            style_sources.as_slice(),
            source_documents.as_slice(),
            state.resolution.package_manifests.as_slice(),
            external_sifs,
            &resolution_inputs,
        )
        .map(|resolved| {
            let summary = resolved.selector.workspace_cross_file_summary().clone();
            let snapshot_id = current_style_workspace_snapshot_id(state)
                .unwrap_or_else(|| resolved.snapshot_id());
            // A selector was built anyway: feed the loop's reverse-
            // dependency memo so the fan-out scoping never has to build
            // one itself.
            crate::diagnostics_scheduler::refresh_reverse_dependency_index_memo(
                state,
                snapshot_id.revision().value,
                &summary,
                ledger_epoch,
            );
            (Some(resolved.diagnostics), Some(summary), Some(snapshot_id))
        })
        .unwrap_or((None, None, None))
    };
    #[cfg(not(feature = "salsa-style-diagnostics"))]
    let workspace_diagnostics_summary =
        summarize_omena_query_style_diagnostics_for_workspace_file_with_external_mode_and_sifs_and_resolution_inputs(
            document.uri.as_str(),
            style_sources.as_slice(),
            source_documents.as_slice(),
            state.resolution.package_manifests.as_slice(),
            None,
            OmenaQueryExternalModuleModeV0::Auto,
            external_sifs,
            &resolution_inputs,
        );
    #[cfg(not(feature = "salsa-style-diagnostics"))]
    let committed_cross_file_summary: Option<omena_query::OmenaQueryCrossFileSummaryV0> = None;
    #[cfg(not(feature = "salsa-style-diagnostics"))]
    let workspace_snapshot_id = None;
    let diagnostics = finish_style_diagnostics_value(
        &LspStyleDiagnosticsRenderInputsV0 {
            coverage: crate::workspace_index::IndexCoverage::from_view(state),
            document_uri: document.uri.as_str(),
            document_text: document.text.as_str(),
            query_candidates: query_candidates.as_slice(),
            snapshot_id: workspace_snapshot_id,
            deep_analysis: state.diagnostics.deep_analysis,
            configured_severity: state.diagnostics.severity,
        },
        workspace_diagnostics_summary,
        committed_cross_file_summary.as_ref(),
    );
    if let Some(cached) = oracle_cached_diagnostics {
        let cached = attach_workspace_snapshot_id_to_diagnostics(cached, workspace_snapshot_id);
        crate::disk_cache::record_disk_diagnostics_cache_oracle_outcome(
            document.uri.as_str(),
            cached == diagnostics,
        );
    }
    // Cache only the full result and its committed cross-file read set.
    crate::disk_cache::store_disk_diagnostics_shard_for_serial_resolve(
        state,
        disk_cache_slot,
        committed_cross_file_summary.as_ref(),
        document.uri.as_str(),
        &diagnostics,
    );
    diagnostics
}

pub(crate) fn prepare_deferred_style_diagnostics_for_uri(
    state: &LspShellState,
    document_uri: &str,
    tier_plan: DiagnosticsPipelineTierPlanV0,
) -> Option<(Value, LspDeferredDiagnosticsDispatchV0)> {
    #[cfg(not(feature = "salsa-style-diagnostics"))]
    {
        let _ = (state, document_uri, tier_plan);
        None
    }
    #[cfg(feature = "salsa-style-diagnostics")]
    {
        let document = state.document(document_uri)?;
        let (_, candidates) = style_hover_candidates_for_document(document)?;
        let query_candidates = candidates
            .iter()
            .map(query_style_hover_candidate_from_lsp)
            .collect::<Vec<_>>();
        let style_paths = style_path_inputs_from_open_documents(
            state,
            document.workspace_folder_uri.as_deref(),
            Some(document.uri.as_str()),
        );
        let style_sources = style_sources_from_open_documents(
            state,
            document.workspace_folder_uri.as_deref(),
            Some(document.uri.as_str()),
        );
        let source_documents = source_documents_for_style_absence_diagnostics(
            state,
            document.workspace_folder_uri.as_deref(),
        );
        let resolution_inputs =
            resolution_inputs_for_workspace_uri(state, document.workspace_folder_uri.as_deref());
        let disk_cache_slot = crate::disk_cache::disk_diagnostics_cache_slot_for_serial_resolve(
            state,
            document.workspace_folder_uri.as_deref(),
            document.uri.as_str(),
            &crate::disk_cache::DiskDiagnosticsCacheEnvironmentComponentsV1 {
                style_sources: style_sources.as_slice(),
                source_documents: source_documents.as_slice(),
                package_manifests: state.resolution.package_manifests.as_slice(),
                external_sifs: state.resolution.external_sifs.as_slice(),
                resolution_inputs: &resolution_inputs,
                severity: state.diagnostics.severity,
                deep_analysis: state.diagnostics.deep_analysis,
            },
        );
        let snapshot_id = current_style_workspace_snapshot_id(state).or_else(|| {
            disk_cache_slot
                .as_ref()
                .and_then(|slot| slot.load_workspace_snapshot_id())
        });
        let mut baseline_summary = summarize_omena_query_style_diagnostics_for_file(
            document.uri.as_str(),
            document.text.as_str(),
            query_candidates.as_slice(),
        );
        baseline_summary.diagnostics.extend(
            summarize_omena_query_target_unresolved_sass_import_diagnostics_for_workspace_paths(
                document.uri.as_str(),
                document.text.as_str(),
                style_paths.as_slice(),
                state.resolution.package_manifests.as_slice(),
            ),
        );
        baseline_summary.diagnostic_count = baseline_summary.diagnostics.len();
        let baseline_render_inputs = LspStyleDiagnosticsRenderInputsV0 {
            coverage: crate::workspace_index::IndexCoverage::from_view(state),
            document_uri: document.uri.as_str(),
            document_text: document.text.as_str(),
            query_candidates: query_candidates.as_slice(),
            snapshot_id,
            deep_analysis: state.diagnostics.deep_analysis,
            configured_severity: state.diagnostics.severity,
        };
        let baseline_diagnostics =
            render_style_diagnostics_summary_value(&baseline_render_inputs, baseline_summary);
        let ledger_epoch = state.tide_ledger.epoch();
        let dispatch = LspDeferredDiagnosticsDispatchV0 {
            document_version: crate::diagnostics_scheduler::published_document_version(
                state,
                document_uri,
            ),
            input_revision: state.style_workspace_snapshot_revision_hint.max(1),
            publication_epoch: state.diagnostics_publication_epoch,
            source_resource_diagnostics: vec![],
            ledger_epoch,
            uri: document_uri.to_string(),
            coalesce_key: String::new(),
            tier_plan,
            diagnostics_publish_registry: state.diagnostics_publish_digest_registry.clone(),
            reactive_shadow_flush_id: state
                .diagnostics_publish_digest_registry
                .current_reactive_shadow_flush_id(),
            workspace_snapshot_id: snapshot_id,
            render_inputs: DeferredDiagnosticsRenderInputsV0::StyleSnapshot(Box::new(
                state.query_snapshot(),
            )),
        };
        Some((baseline_diagnostics, dispatch))
    }
}

#[cfg(feature = "salsa-style-diagnostics")]
pub(crate) fn owned_style_diagnostics_render_inputs_for_uri(
    state: &dyn LspQueryReadView,
    document_uri: &str,
) -> Option<LspOwnedStyleDiagnosticsRenderInputsV0> {
    let document = state.document(document_uri)?;
    let (_, candidates) = style_hover_candidates_for_document(document)?;
    let query_candidates = candidates
        .iter()
        .map(query_style_hover_candidate_from_lsp)
        .collect::<Vec<_>>();
    let style_sources = style_sources_from_open_documents(
        state,
        document.workspace_folder_uri.as_deref(),
        Some(document.uri.as_str()),
    );
    let source_documents = source_documents_for_style_absence_diagnostics(
        state,
        document.workspace_folder_uri.as_deref(),
    );
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, document.workspace_folder_uri.as_deref());
    Some(LspOwnedStyleDiagnosticsRenderInputsV0 {
        document_uri: document.uri.clone(),
        document_text: document.text.clone(),
        query_candidates,
        snapshot_id: None,
        style_sources,
        source_documents,
        package_manifests: state.query_resolution().package_manifests.clone(),
        external_sifs: state.query_resolution().external_sifs.clone(),
        resolution_inputs,
        deep_analysis: state.query_diagnostics().deep_analysis,
        configured_severity: state.query_diagnostics().severity,
    })
}

/// Worker-safe tail of the style diagnostics pipeline shared by serial and wave paths.
pub(crate) fn finish_style_diagnostics_value(
    inputs: &LspStyleDiagnosticsRenderInputsV0<'_>,
    workspace_diagnostics_summary: Option<omena_query::OmenaQueryStyleDiagnosticsForFileV0>,
    committed_cross_file_summary: Option<&omena_query::OmenaQueryCrossFileSummaryV0>,
) -> Value {
    finish_style_diagnostics_value_with_shared_reachability(
        inputs,
        workspace_diagnostics_summary,
        committed_cross_file_summary,
        None,
    )
}

/// Shared SCC reachability variant used by parallel waves (`None` keeps per-call arm).
pub(crate) fn finish_style_diagnostics_value_with_shared_reachability(
    inputs: &LspStyleDiagnosticsRenderInputsV0<'_>,
    workspace_diagnostics_summary: Option<omena_query::OmenaQueryStyleDiagnosticsForFileV0>,
    committed_cross_file_summary: Option<&omena_query::OmenaQueryCrossFileSummaryV0>,
    shared_reachability: Option<
        &crate::demand_sliced_monotone_fact_propagation_diagnostics::SharedStreamingReachabilityV0,
    >,
) -> Value {
    let mut diagnostics_summary = workspace_diagnostics_summary.unwrap_or_else(|| {
        summarize_omena_query_style_diagnostics_for_file(
            inputs.document_uri,
            inputs.document_text,
            inputs.query_candidates,
        )
    });
    if let Some(committed_cross_file_summary) = committed_cross_file_summary {
        diagnostics_summary
            .diagnostics
            .extend(match shared_reachability {
                Some(shared) => {
                    crate::demand_sliced_monotone_fact_propagation_diagnostics::summarize_cross_file_streaming_reachability_diagnostics_for_lsp_shared(
                        inputs.document_uri,
                        shared,
                    )
                }
                None => summarize_cross_file_streaming_reachability_diagnostics_for_lsp(
                    inputs.document_uri,
                    committed_cross_file_summary,
                ),
            });
    }
    if inputs.deep_analysis {
        diagnostics_summary
            .diagnostics
            .extend(summarize_lsp_opt_in_deep_analysis_diagnostics(
                inputs.document_uri,
                inputs.document_text,
                inputs.query_candidates,
            ));
    }
    diagnostics_summary.diagnostic_count = diagnostics_summary.diagnostics.len();
    render_style_diagnostics_summary_value(inputs, diagnostics_summary)
}

fn render_style_diagnostics_summary_value(
    inputs: &LspStyleDiagnosticsRenderInputsV0<'_>,
    mut diagnostics_summary: omena_query::OmenaQueryStyleDiagnosticsForFileV0,
) -> Value {
    if inputs.coverage.any() {
        diagnostics_summary.retain_observed_diagnostics(
            inputs.document_uri,
            inputs.document_text,
            inputs.query_candidates,
            !inputs.coverage.source_failed,
            !inputs.coverage.style_failed,
        );
    }
    let diagnostics = diagnostics_summary
        .diagnostics
        .into_iter()
        .map(|diagnostic| {
            let tags = diagnostic.tags;
            let query_severity = diagnostic.severity;
            let mut data = serde_json::Map::new();
            data.insert("querySeverity".to_string(), json!(query_severity));
            data.insert("provenance".to_string(), json!(diagnostic.provenance));
            if let Some(snapshot_id) = inputs.snapshot_id {
                data.insert("snapshotId".to_string(), json!(snapshot_id));
            }
            if let Some(create_custom_property) = diagnostic.create_custom_property {
                data.insert(
                    "createCustomProperty".to_string(),
                    json!(create_custom_property),
                );
            }
            if let Some(cascade_narrowing) = diagnostic.cascade_narrowing {
                if let Some(runtime_state) = cascade_narrowing.runtime_state.as_ref() {
                    data.insert("runtimeState".to_string(), json!(runtime_state));
                }
                data.insert("cascadeNarrowing".to_string(), json!(cascade_narrowing));
            }
            if let Some(cascade_confidence) = diagnostic.cascade_confidence {
                data.insert("cascadeConfidence".to_string(), json!(cascade_confidence));
            }
            if let Some(polynomial_provenance) = diagnostic.polynomial_provenance {
                data.insert(
                    "polynomialProvenance".to_string(),
                    json!(polynomial_provenance),
                );
            }
            if let Some(cross_file_scc) = diagnostic.cross_file_scc {
                data.insert("crossFileScc".to_string(), json!(cross_file_scc));
            }

            let mut lsp_diagnostic = json!({
                "range": diagnostic.range,
                "severity": lsp_diagnostic_severity(query_severity, inputs.configured_severity),
                "code": diagnostic.code,
                "source": "omena-css",
                "message": diagnostic.message,
                "data": Value::Object(data),
            });
            if !tags.is_empty() {
                lsp_diagnostic["tags"] = json!(tags);
            }
            lsp_diagnostic
        })
        .collect::<Vec<_>>();

    json!(diagnostics)
}

#[allow(deprecated)]
fn summarize_lsp_opt_in_deep_analysis_diagnostics(
    document_uri: &str,
    text: &str,
    candidates: &[omena_query::OmenaQueryStyleHoverCandidateV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    summarize_omena_query_style_diagnostics_for_file_with_deep_analysis(
        document_uri,
        text,
        candidates,
        true,
    )
    .diagnostics
    .into_iter()
    .filter(|diagnostic| {
        matches!(
            diagnostic.code,
            omena_query::OMENA_QUERY_MULTISCALE_COMPLEXITY_HEURISTIC_COMPATIBILITY_DIAGNOSTIC_CODE_V0
                | "categoricalCascadeEvidenceInconsistency"
                | "cascadeSmtViolation"
        )
    })
    .collect()
}

pub(crate) fn lsp_diagnostic_severity(query_severity: &str, configured_severity: u8) -> u8 {
    if configured_severity != 2 {
        return configured_severity;
    }
    match query_severity {
        "error" => 1,
        "warning" => 2,
        "information" => 3,
        "hint" => 4,
        _ => configured_severity,
    }
}
