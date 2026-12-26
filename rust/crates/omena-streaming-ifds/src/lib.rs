//! Demand-sliced monotone fact propagation scaffold for live LSP analysis.
//!
//! The default live-analysis path is exact (`delta = epsilon = 0`) and
//! wire-compatible with the existing hypergraph substrate.
//!
//! claim_level: product-wired exact default live-analysis mechanism; the polylog
//! backend label is an implementation boundary, not an asymptotic proof claim.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt::Write as _;

#[cfg(test)]
use omena_abstract_value::top_class_value;
use omena_abstract_value::{AbstractClassValueV0, automaton_key};
use omena_cross_file_summary::{
    OmenaUnifiedHypergraphConnectivityOracle, UnifiedHypergraphEdgeKindV0,
    UnifiedHypergraphHyperedgeV0, collect_directed_graph_sccs, collect_reachable_node_ids,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0: &str = "0";
#[deprecated(
    since = "0.4.0",
    note = "legacy layer byte owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
const LEGACY_PROPAGATION_LAYER_BYTES_V0: &str = "streaming-ifds";
#[deprecated(
    since = "0.4.0",
    note = "legacy feature byte owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
const LEGACY_PROPAGATION_FEATURE_BYTES_V0: &str = "streaming-ifds";
#[allow(deprecated)]
const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0: &str =
    LEGACY_PROPAGATION_LAYER_BYTES_V0;
#[allow(deprecated)]
const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0: &str =
    LEGACY_PROPAGATION_FEATURE_BYTES_V0;
pub const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0: &str =
    "demand-sliced-monotone-fact-propagation";
pub const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0: &str =
    "demand-sliced-monotone-fact-propagation";
pub const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0: &str =
    "omena-diff-test.boundary";
pub const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SLOPE_ARTIFACT_PRODUCT_V0: &str =
    "omena-benchmarks.z5-perf-complexity-slope";
pub const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_RELOCATION_APPROVAL_PRODUCT_V0: &str =
    "omena-streaming-ifds.relocation-gate";
pub const DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_MIN_SETTLE_SOAK_REVISION_COUNT_V0: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationUpdateV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub update_id: String,
    pub revision: u64,
    pub previous_revision: Option<u64>,
    pub changed_node_ids: Vec<String>,
    pub refinement_context_digest: Option<u64>,
    pub refinement_context_changed: bool,
    pub delta: u8,
    pub epsilon: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationExactBfsConnectivityWitnessV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub start_node_id: String,
    pub reachable_node_ids: Vec<String>,
    pub polylog_query_bound: usize,
    pub connectivity_algorithm: &'static str,
    pub polylog_bound_scope: &'static str,
    pub exact_default: bool,
    pub wire_compatible_with_batch_oracle: bool,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationExactBfsConnectivityWitnessV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolylogConnectivityWitnessV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub start_node_id: String,
    pub reachable_node_ids: Vec<String>,
    pub polylog_query_bound: usize,
    pub connectivity_algorithm: &'static str,
    pub polylog_bound_scope: &'static str,
    pub exact_default: bool,
    pub wire_compatible_with_batch_oracle: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationEventInputV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub event_id: String,
    pub revision: u64,
    pub event_kind: DemandSlicedMonotoneFactPropagationEventKindV0,
    pub node_id: String,
    pub value: AbstractClassValueV0,
    pub refinement_context_digest: Option<u64>,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DemandSlicedMonotoneFactPropagationEventKindV0 {
    EdgeInsert {
        from: String,
        to: String,
        edge_kind: &'static str,
    },
    EdgeDelete {
        from: String,
        to: String,
        edge_kind: &'static str,
    },
    NodeInsert {
        id: String,
    },
    NodeDelete {
        id: String,
    },
    DigestChange {
        id: String,
    },
    BatchSynthesised {
        event_count: usize,
        original_event_kinds: Vec<&'static str>,
    },
    RefinementContextChange {
        context_digest_before: u64,
        context_digest_after: u64,
        invalidated_supergraph_node_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationFactV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub fact_id: String,
    pub node_id: String,
    pub value: AbstractClassValueV0,
    pub provenance: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationTransferFunctionV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub hyperedge_id: String,
    pub edge_kind: UnifiedHypergraphEdgeKindV0,
    pub tail_node_ids: Vec<String>,
    pub head_node_id: String,
    pub transfer_kind: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub start_node_id: String,
    pub reachable_node_ids: Vec<String>,
    pub fact_keys: Vec<String>,
    pub facts: Vec<DemandSlicedMonotoneFactPropagationFactV0>,
    pub summary_hash: String,
    pub reused_from_previous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DemandSlicedMonotoneFactPropagationFallbackCauseV0 {
    ReachabilityMismatch,
    FactMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationAnalysisReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub update: DemandSlicedMonotoneFactPropagationUpdateV0,
    pub witness: DemandSlicedMonotoneFactPropagationExactBfsConnectivityWitnessV0,
    pub event_count: usize,
    pub input_fact_count: usize,
    pub output_fact_count: usize,
    pub dirty_fact_count: usize,
    pub reused_fact_count: usize,
    pub transfer_function_count: usize,
    pub fallback_causes: Vec<DemandSlicedMonotoneFactPropagationFallbackCauseV0>,
    pub incremental_precision_parity_with_batch: bool,
    pub reachability_parity_with_batch: bool,
    pub reachability_delta_used: bool,
    pub reachability_dirty_node_count: usize,
    pub reachability_work_node_visits: usize,
    pub batch_reachability_work_node_visits: usize,
    pub output_facts: Vec<DemandSlicedMonotoneFactPropagationFactV0>,
    pub incremental_facts_for_diagnosis: Vec<DemandSlicedMonotoneFactPropagationFactV0>,
    pub summary_cache: Vec<DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0>,
}

impl DemandSlicedMonotoneFactPropagationAnalysisReportV0 {
    pub fn fallback_applied_for(
        &self,
        cause: DemandSlicedMonotoneFactPropagationFallbackCauseV0,
    ) -> bool {
        self.fallback_causes.contains(&cause)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationDemandReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub start_node_ids: Vec<String>,
    pub target_node_ids: Vec<String>,
    pub projection_node_ids: Vec<String>,
    pub fact_keys: Vec<String>,
    pub transfer_visit_count: usize,
    pub slice_scc_count: usize,
    pub strict_subset_of_forward_reachable_nodes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationRouteDecisionV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub request_scope: &'static str,
    pub fact_key_engine: &'static str,
    pub relocation_gate_green: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationDemandEagerEquivalenceReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub comparison_kind: &'static str,
    pub demand_fact_key_count: usize,
    pub eager_fact_key_count: usize,
    pub demand_fact_key_sha256: String,
    pub eager_fact_key_sha256: String,
    pub equivalent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationSettleEqualReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub requested_settle_count: usize,
    pub equal_settle_count: usize,
    pub divergence_count: usize,
    pub all_settles_equal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0 {
    pub revision_id: String,
    pub start_node_ids: Vec<String>,
    pub target_node_ids: Vec<String>,
    pub hyperedges: Vec<UnifiedHypergraphHyperedgeV0>,
    pub events: Vec<DemandSlicedMonotoneFactPropagationEventInputV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationSettleSoakRevisionReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub revision_id: String,
    pub content_digest: String,
    pub demand_fact_count: usize,
    pub projected_batch_fact_count: usize,
    pub equal: bool,
    pub has_in_scc_edge_removal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationSettleSoakReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub requested_revision_count: usize,
    pub min_revision_count: usize,
    pub distinct_revision_count: usize,
    pub consecutive_equal_count: usize,
    pub divergence_count: usize,
    pub all_revisions_equal: bool,
    pub has_in_scc_edge_removal: bool,
    pub revisions: Vec<DemandSlicedMonotoneFactPropagationSettleSoakRevisionReportV0>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
    pub green: bool,
    pub source_product: String,
    pub artifact_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0 {
    pub green: bool,
    pub source_product: String,
    pub artifact_sha256: String,
    pub refusal: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandSlicedMonotoneFactPropagationDemandReadinessInputV0 {
    pub fact_key_gate_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    pub deletion_corpus_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    pub complexity_slope_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    pub relocation_approval_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    pub settle_report: DemandSlicedMonotoneFactPropagationSettleSoakReportV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationDemandReadinessReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub fact_key_gate_green: bool,
    pub deletion_corpus_green: bool,
    pub complexity_slope_green: bool,
    pub relocation_approval_green: bool,
    pub fact_key_gate: DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0,
    pub deletion_corpus: DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0,
    pub complexity_slope: DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0,
    pub relocation_approval: DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0,
    pub settle_all_equal: bool,
    pub precondition_count: usize,
    pub green_precondition_count: usize,
    pub demand_primary_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReachabilityDirtySetProfileV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub start_node_id: String,
    pub dirty_node_count: usize,
    pub full_node_count: usize,
    pub dirty_ratio: f64,
    pub incremental_candidate: bool,
    pub dirty_node_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReachabilityDeltaComputationV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub start_node_id: String,
    pub reachable_node_ids: Vec<String>,
    pub dirty_node_ids: Vec<String>,
    pub node_visit_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub target_style_path: String,
    pub start_node_count: usize,
    pub reachable_foreign_path_count: usize,
    pub reachable_foreign_paths: Vec<String>,
    pub analysis_report_count: usize,
    pub exact_reachability_selected: bool,
    pub exact_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationFrameRuleBridgePolicyV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub coarse_policy: &'static str,
    pub fine_policy: &'static str,
    pub activation: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationSolverHygienePolicyV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub summary_cache_feedback_policy: &'static str,
    pub non_product_cache_feedback_scope: &'static str,
    pub cache_feedback_activation: &'static str,
    pub reference_edge_value_policy: &'static str,
    pub concrete_value_owner: &'static str,
    pub deferred_value_flow_candidates: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationLatencyBudgetV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub baseline_p95_ms: u64,
    pub optimizing_p95_ms: u64,
    pub batch_p95_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
}

impl Default for DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0 {
    fn default() -> Self {
        Self {
            schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
            product: "omena-streaming-ifds.exact-connectivity-oracle",
            layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
            feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        }
    }
}

impl OmenaUnifiedHypergraphConnectivityOracle
    for DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0
{
    fn reachable_node_ids(
        &self,
        start_node_id: &str,
        hyperedges: &[UnifiedHypergraphHyperedgeV0],
    ) -> Vec<String> {
        exact_reachable_node_ids(start_node_id, hyperedges)
    }
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExactStreamingConnectivityOracleV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
}

#[allow(deprecated)]
impl Default for ExactStreamingConnectivityOracleV0 {
    fn default() -> Self {
        Self {
            schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
            product: "omena-streaming-ifds.exact-connectivity-oracle",
            layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
            feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
        }
    }
}

#[allow(deprecated)]
impl OmenaUnifiedHypergraphConnectivityOracle for ExactStreamingConnectivityOracleV0 {
    fn reachable_node_ids(
        &self,
        start_node_id: &str,
        hyperedges: &[UnifiedHypergraphHyperedgeV0],
    ) -> Vec<String> {
        exact_reachable_node_ids(start_node_id, hyperedges)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandSlicedMonotoneFactPropagationExactBfsConnectivityBackendV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
}

impl Default for DemandSlicedMonotoneFactPropagationExactBfsConnectivityBackendV0 {
    fn default() -> Self {
        Self {
            schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
            product: "omena-streaming-ifds.exact-bfs-connectivity-backend",
            layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
            feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        }
    }
}

impl OmenaUnifiedHypergraphConnectivityOracle
    for DemandSlicedMonotoneFactPropagationExactBfsConnectivityBackendV0
{
    fn reachable_node_ids(
        &self,
        start_node_id: &str,
        hyperedges: &[UnifiedHypergraphHyperedgeV0],
    ) -> Vec<String> {
        exact_reachable_node_ids(start_node_id, hyperedges)
    }
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationExactBfsConnectivityBackendV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolylogDynamicConnectivityBackendV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
}

#[allow(deprecated)]
impl Default for PolylogDynamicConnectivityBackendV0 {
    fn default() -> Self {
        Self {
            schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
            product: "omena-streaming-ifds.exact-bfs-connectivity-backend",
            layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
            feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
        }
    }
}

#[allow(deprecated)]
impl OmenaUnifiedHypergraphConnectivityOracle for PolylogDynamicConnectivityBackendV0 {
    fn reachable_node_ids(
        &self,
        start_node_id: &str,
        hyperedges: &[UnifiedHypergraphHyperedgeV0],
    ) -> Vec<String> {
        exact_reachable_node_ids(start_node_id, hyperedges)
    }
}

pub fn demand_sliced_monotone_fact_propagation_update_v0(
    update_id: impl Into<String>,
    changed_node_ids: Vec<String>,
    refinement_context_digest: Option<u64>,
) -> DemandSlicedMonotoneFactPropagationUpdateV0 {
    DemandSlicedMonotoneFactPropagationUpdateV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.update",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        update_id: update_id.into(),
        revision: 0,
        previous_revision: None,
        changed_node_ids,
        refinement_context_digest,
        refinement_context_changed: false,
        delta: 0,
        epsilon: 0,
    }
}

pub fn demand_sliced_monotone_fact_propagation_event_input_v0(
    event_id: impl Into<String>,
    revision: u64,
    node_id: impl Into<String>,
    value: AbstractClassValueV0,
    refinement_context_digest: Option<u64>,
) -> DemandSlicedMonotoneFactPropagationEventInputV0 {
    let node_id = node_id.into();
    DemandSlicedMonotoneFactPropagationEventInputV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.event-input",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        event_id: event_id.into(),
        revision,
        event_kind: DemandSlicedMonotoneFactPropagationEventKindV0::DigestChange {
            id: node_id.clone(),
        },
        node_id,
        value,
        refinement_context_digest,
    }
}

pub fn demand_sliced_monotone_fact_propagation_refinement_revision_bump_v0(
    update_id: impl Into<String>,
    previous_revision: u64,
    revision: u64,
    refinement_context_digest: u64,
) -> DemandSlicedMonotoneFactPropagationUpdateV0 {
    let mut update = demand_sliced_monotone_fact_propagation_update_v0(
        update_id,
        Vec::new(),
        Some(refinement_context_digest),
    );
    update.revision = revision;
    update.previous_revision = Some(previous_revision);
    update.refinement_context_changed = true;
    update
}

pub fn demand_sliced_monotone_fact_propagation_exact_bfs_connectivity_witness_v0(
    start_node_id: impl Into<String>,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> DemandSlicedMonotoneFactPropagationExactBfsConnectivityWitnessV0 {
    let start_node_id = start_node_id.into();
    DemandSlicedMonotoneFactPropagationExactBfsConnectivityWitnessV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.exact-connectivity-witness",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        reachable_node_ids: exact_reachable_node_ids(&start_node_id, hyperedges),
        polylog_query_bound: polylog_query_bound(hyperedges.len().saturating_add(1)),
        connectivity_algorithm: "exactBfsReachability",
        polylog_bound_scope: "targetOnlyNotAsymptoticEvidence",
        start_node_id,
        exact_default: true,
        wire_compatible_with_batch_oracle: true,
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_exact_bfs_connectivity_witness_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn polylog_connectivity_witness_v0(
    start_node_id: impl Into<String>,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> PolylogConnectivityWitnessV0 {
    witness_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_exact_bfs_connectivity_witness_v0(
            start_node_id,
            hyperedges,
        ),
    )
}

pub fn summarize_demand_sliced_monotone_fact_propagation_reachability_dirty_set_profile_v0<O>(
    start_node_id: impl Into<String>,
    previous_hyperedges: &[UnifiedHypergraphHyperedgeV0],
    current_hyperedges: &[UnifiedHypergraphHyperedgeV0],
    oracle: &O,
) -> ReachabilityDirtySetProfileV0
where
    O: OmenaUnifiedHypergraphConnectivityOracle,
{
    summarize_reachability_dirty_set_profile_with_wire_v0(
        start_node_id,
        previous_hyperedges,
        current_hyperedges,
        oracle,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
    )
}

#[deprecated(
    since = "0.4.0",
    note = "use summarize_demand_sliced_monotone_fact_propagation_reachability_dirty_set_profile_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn summarize_reachability_dirty_set_profile_v0<O>(
    start_node_id: impl Into<String>,
    previous_hyperedges: &[UnifiedHypergraphHyperedgeV0],
    current_hyperedges: &[UnifiedHypergraphHyperedgeV0],
    oracle: &O,
) -> ReachabilityDirtySetProfileV0
where
    O: OmenaUnifiedHypergraphConnectivityOracle,
{
    summarize_reachability_dirty_set_profile_with_wire_v0(
        start_node_id,
        previous_hyperedges,
        current_hyperedges,
        oracle,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
    )
}

fn summarize_reachability_dirty_set_profile_with_wire_v0<O>(
    start_node_id: impl Into<String>,
    previous_hyperedges: &[UnifiedHypergraphHyperedgeV0],
    current_hyperedges: &[UnifiedHypergraphHyperedgeV0],
    oracle: &O,
    layer_marker: &'static str,
    feature_gate: &'static str,
) -> ReachabilityDirtySetProfileV0
where
    O: OmenaUnifiedHypergraphConnectivityOracle,
{
    let start_node_id = start_node_id.into();
    let previous_signatures = reachability_incidence_signatures(previous_hyperedges);
    let current_signatures = reachability_incidence_signatures(current_hyperedges);
    let all_nodes = previous_signatures
        .keys()
        .chain(current_signatures.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    let dirty_nodes = all_nodes
        .into_iter()
        .filter(|node_id| previous_signatures.get(node_id) != current_signatures.get(node_id))
        .collect::<BTreeSet<_>>();
    let full_nodes = oracle
        .reachable_node_ids(start_node_id.as_str(), current_hyperedges)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let dirty_node_ids = dirty_nodes
        .intersection(&full_nodes)
        .cloned()
        .collect::<Vec<_>>();
    let full_node_count = full_nodes.len();
    let dirty_node_count = dirty_node_ids.len();
    let dirty_ratio = if full_node_count == 0 {
        0.0
    } else {
        dirty_node_count as f64 / full_node_count as f64
    };

    ReachabilityDirtySetProfileV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.reachability-dirty-set-profile",
        layer_marker,
        feature_gate,
        start_node_id,
        dirty_node_count,
        full_node_count,
        dirty_ratio,
        incremental_candidate: dirty_ratio < 0.95,
        dirty_node_ids,
    }
}

pub fn run_demand_sliced_monotone_fact_propagation_exact_v0<O>(
    update_id: impl Into<String>,
    start_node_id: impl Into<String>,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
    oracle: &O,
    previous_cache: Option<&[DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0]>,
) -> DemandSlicedMonotoneFactPropagationAnalysisReportV0
where
    O: OmenaUnifiedHypergraphConnectivityOracle,
{
    let start_node_id = start_node_id.into();
    let changed_node_ids = events
        .iter()
        .map(|event| event.node_id.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let refinement_context_digest = events
        .iter()
        .find_map(|event| event.refinement_context_digest);
    let previous_revision = events
        .iter()
        .map(|event| event.revision)
        .min()
        .and_then(|revision| revision.checked_sub(1));
    let revision = events.iter().map(|event| event.revision).max().unwrap_or(0);
    let mut update = demand_sliced_monotone_fact_propagation_update_v0(
        update_id,
        changed_node_ids,
        refinement_context_digest,
    );
    update.revision = revision;
    update.previous_revision = previous_revision;
    update.refinement_context_changed = events.iter().any(|event| {
        matches!(
            event.event_kind,
            DemandSlicedMonotoneFactPropagationEventKindV0::RefinementContextChange { .. }
        )
    });

    let batch_reachable_node_ids = oracle.reachable_node_ids(&start_node_id, hyperedges);
    let (_, batch_reachability_work_node_visits) =
        reachable_node_ids_with_work(&start_node_id, hyperedges);
    let previous_reachable_node_ids =
        previous_reachable_node_ids_for_start(previous_cache, start_node_id.as_str());
    let reachability_delta = (!previous_reachable_node_ids.is_empty()).then(|| {
        demand_sliced_monotone_fact_propagation_reachability_delta_v0(
            start_node_id.as_str(),
            hyperedges,
            events,
            previous_reachable_node_ids.iter().cloned(),
        )
    });
    let (reachable_node_ids, reachability_parity_with_batch, reachability_delta_used) =
        if let Some(delta) = &reachability_delta {
            let parity = delta.reachable_node_ids == batch_reachable_node_ids;
            (
                if parity {
                    delta.reachable_node_ids.clone()
                } else {
                    batch_reachable_node_ids.clone()
                },
                parity,
                parity,
            )
        } else {
            (batch_reachable_node_ids.clone(), true, false)
        };
    let reachability_dirty_node_count = reachability_delta
        .as_ref()
        .map(|delta| delta.dirty_node_ids.len())
        .unwrap_or(0);
    let reachability_work_node_visits = reachability_delta
        .as_ref()
        .map(|delta| delta.node_visit_count)
        .unwrap_or(batch_reachability_work_node_visits);
    let witness = DemandSlicedMonotoneFactPropagationExactBfsConnectivityWitnessV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.exact-connectivity-witness",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        start_node_id: start_node_id.clone(),
        reachable_node_ids: reachable_node_ids.clone(),
        polylog_query_bound: polylog_query_bound(hyperedges.len().saturating_add(1)),
        connectivity_algorithm: "exactBfsReachability",
        polylog_bound_scope: "targetOnlyNotAsymptoticEvidence",
        exact_default: true,
        wire_compatible_with_batch_oracle: true,
    };

    let previous_facts_by_key = previous_facts_by_key(previous_cache);
    let transfer_table = demand_sliced_monotone_fact_propagation_transfer_table_v0(hyperedges);
    let batch_facts = propagate_monotone_facts_with_table(&transfer_table, events);
    let incremental_facts = if previous_facts_by_key.is_empty() {
        batch_facts.clone()
    } else {
        // The oracle always gets a separate run. A reachability delta can
        // invalidate a *lost* fact, but only from observed edit evidence.
        // An unreported edge deletion remains detectable by the oracle.
        incremental_propagate_monotone_facts(
            &transfer_table,
            events,
            &previous_facts_by_key,
            reachability_delta.as_ref(),
        )
    };
    // Wire keys are descriptions, not a proof of equality. They need not
    // distinguish a '|' in a node from a '|' in a class or a provenance.
    let fact_precision_parity_with_batch = incremental_facts == batch_facts;
    let precision_parity_with_batch =
        fact_precision_parity_with_batch && reachability_parity_with_batch;

    let mut fallback_causes = Vec::new();
    if !reachability_parity_with_batch {
        fallback_causes
            .push(DemandSlicedMonotoneFactPropagationFallbackCauseV0::ReachabilityMismatch);
    }
    if !fact_precision_parity_with_batch {
        fallback_causes.push(DemandSlicedMonotoneFactPropagationFallbackCauseV0::FactMismatch);
    }
    let output_facts = if fact_precision_parity_with_batch {
        incremental_facts.clone()
    } else {
        batch_facts
    };
    // V0 reports retained values, not a CPU work counter. Never count a
    // speculative fact rejected by the final guard as a retained value.
    let reused_fact_count = output_facts
        .iter()
        .filter(|fact| {
            previous_facts_by_key
                .get(&fact_key(&fact.node_id, &fact.value))
                .is_some_and(|prior| prior.node_id == fact.node_id && prior.value == fact.value)
        })
        .count();
    let dirty_fact_count = output_facts.len().saturating_sub(reused_fact_count);
    let summary_cache = vec![
        demand_sliced_monotone_fact_propagation_summary_cache_entry_with_facts_v0(
            start_node_id,
            reachable_node_ids,
            output_facts.clone(),
            reused_fact_count > 0,
        ),
    ];

    DemandSlicedMonotoneFactPropagationAnalysisReportV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.analysis-report",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        update,
        witness,
        event_count: events.len(),
        input_fact_count: events.len(),
        output_fact_count: output_facts.len(),
        dirty_fact_count,
        reused_fact_count,
        transfer_function_count: transfer_table.len(),
        fallback_causes,
        incremental_precision_parity_with_batch: precision_parity_with_batch,
        reachability_parity_with_batch,
        reachability_delta_used,
        reachability_dirty_node_count,
        reachability_work_node_visits,
        batch_reachability_work_node_visits,
        output_facts,
        incremental_facts_for_diagnosis: incremental_facts,
        summary_cache,
    }
}

pub fn demand_sliced_monotone_fact_propagation_batch_fact_keys_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
) -> Vec<String> {
    let transfer_table = demand_sliced_monotone_fact_propagation_transfer_table_v0(hyperedges);
    fact_keys(&propagate_monotone_facts_with_table(
        &transfer_table,
        events,
    ))
}

#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_batch_fact_keys_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(deprecated)]
pub fn omena_streaming_ifds_batch_fact_keys_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[StreamingIfdsEventInputV0],
) -> Vec<String> {
    let canonical_events = events
        .iter()
        .cloned()
        .map(event_into_canonical_v0)
        .collect::<Vec<_>>();
    demand_sliced_monotone_fact_propagation_batch_fact_keys_v0(
        hyperedges,
        canonical_events.as_slice(),
    )
}

pub fn demand_sliced_monotone_fact_propagation_structural_projection_node_ids_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> Vec<String> {
    let mut forward_adjacency = HashMap::<String, BTreeSet<String>>::new();
    let mut incoming_tail_nodes = BTreeMap::<String, BTreeSet<String>>::new();
    for edge in hyperedges {
        for tail_node_id in &edge.tail_node_ids {
            forward_adjacency
                .entry(tail_node_id.clone())
                .or_default()
                .insert(edge.head_node_id.clone());
            incoming_tail_nodes
                .entry(edge.head_node_id.clone())
                .or_default()
                .insert(tail_node_id.clone());
        }
    }

    let backward_nodes = if target_node_ids.is_empty() {
        None
    } else {
        let mut nodes = BTreeSet::<String>::new();
        let mut pending = target_node_ids.iter().cloned().collect::<VecDeque<_>>();
        while let Some(node_id) = pending.pop_front() {
            if !nodes.insert(node_id.clone()) {
                continue;
            }
            if let Some(tails) = incoming_tail_nodes.get(&node_id) {
                pending.extend(tails.iter().cloned());
            }
        }
        Some(nodes)
    };
    collect_forward_nodes_within(start_node_ids, &forward_adjacency, backward_nodes.as_ref())
        .into_iter()
        .collect()
}

pub fn demand_sliced_monotone_fact_propagation_fact_key_route_v0(
    target_node_ids: &[String],
) -> DemandSlicedMonotoneFactPropagationRouteDecisionV0 {
    demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_v0(target_node_ids, false)
}

pub fn demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_v0(
    target_node_ids: &[String],
    relocation_gate_green: bool,
) -> DemandSlicedMonotoneFactPropagationRouteDecisionV0 {
    demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_impl_v0(
        target_node_ids,
        relocation_gate_green,
    )
}

fn demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_impl_v0(
    target_node_ids: &[String],
    relocation_gate_green: bool,
) -> DemandSlicedMonotoneFactPropagationRouteDecisionV0 {
    let query_shaped = !target_node_ids.is_empty();
    let demand_primary = query_shaped && relocation_gate_green;
    DemandSlicedMonotoneFactPropagationRouteDecisionV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.fact-key-route",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        request_scope: if query_shaped {
            "queryShaped"
        } else {
            "workspaceWide"
        },
        fact_key_engine: if demand_primary { "demand" } else { "batch" },
        relocation_gate_green,
    }
}

pub fn demand_sliced_monotone_fact_propagation_demand_eager_equivalence_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
) -> DemandSlicedMonotoneFactPropagationDemandEagerEquivalenceReportV0 {
    let mut demand_fact_keys = run_demand_sliced_monotone_fact_propagation_demand_v0(
        start_node_ids,
        target_node_ids,
        hyperedges,
        events,
    )
    .fact_keys;
    demand_fact_keys.sort();
    demand_fact_keys.dedup();

    let projection_node_ids =
        demand_sliced_monotone_fact_propagation_structural_projection_node_ids_v0(
            start_node_ids,
            target_node_ids,
            hyperedges,
        );
    let mut eager_fact_keys = project_fact_keys_to_nodes(
        &demand_sliced_monotone_fact_propagation_batch_fact_keys_v0(hyperedges, events),
        &projection_node_ids,
    );
    eager_fact_keys.sort();
    eager_fact_keys.dedup();

    demand_sliced_monotone_fact_propagation_demand_eager_equivalence_report_v0(
        demand_fact_keys,
        eager_fact_keys,
    )
}

fn demand_sliced_monotone_fact_propagation_demand_eager_equivalence_report_v0(
    demand_fact_keys: Vec<String>,
    eager_fact_keys: Vec<String>,
) -> DemandSlicedMonotoneFactPropagationDemandEagerEquivalenceReportV0 {
    DemandSlicedMonotoneFactPropagationDemandEagerEquivalenceReportV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.demand-eager-equivalence",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        comparison_kind: "demandVsIndependentProjectedBatch",
        demand_fact_key_count: demand_fact_keys.len(),
        eager_fact_key_count: eager_fact_keys.len(),
        demand_fact_key_sha256: demand_sliced_monotone_fact_propagation_fact_key_set_digest(
            &demand_fact_keys,
        ),
        eager_fact_key_sha256: demand_sliced_monotone_fact_propagation_fact_key_set_digest(
            &eager_fact_keys,
        ),
        equivalent: demand_fact_keys == eager_fact_keys,
    }
}

fn demand_sliced_monotone_fact_propagation_fact_key_set_digest(fact_keys: &[String]) -> String {
    let mut hasher = Sha256::new();
    for fact_key in fact_keys {
        update_digest_part(&mut hasher, fact_key);
    }
    let bytes = hasher.finalize();
    let mut digest = String::with_capacity(64);
    for byte in bytes {
        let _ = write!(&mut digest, "{byte:02x}");
    }
    digest
}

pub fn run_demand_sliced_monotone_fact_propagation_settle_equal_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
    requested_settle_count: usize,
) -> DemandSlicedMonotoneFactPropagationSettleEqualReportV0 {
    let batch_fact_keys =
        demand_sliced_monotone_fact_propagation_batch_fact_keys_v0(hyperedges, events);
    let mut equal_settle_count = 0usize;
    let index = demand_sliced_monotone_fact_propagation_demand_index_v0(hyperedges);
    for _ in 0..requested_settle_count {
        let demand = run_demand_sliced_monotone_fact_propagation_demand_with_index_v0(
            start_node_ids,
            target_node_ids,
            &index,
            events,
        );
        let projection_node_ids =
            demand_sliced_monotone_fact_propagation_structural_projection_node_ids_v0(
                start_node_ids,
                target_node_ids,
                hyperedges,
            );
        let projected_batch_fact_keys =
            project_fact_keys_to_nodes(&batch_fact_keys, &projection_node_ids);
        if demand.fact_keys == projected_batch_fact_keys {
            equal_settle_count = equal_settle_count.saturating_add(1);
        }
    }
    let all_settles_equal =
        requested_settle_count > 0 && equal_settle_count == requested_settle_count;
    DemandSlicedMonotoneFactPropagationSettleEqualReportV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.settle-equal-report",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        requested_settle_count,
        equal_settle_count,
        divergence_count: requested_settle_count.saturating_sub(equal_settle_count),
        all_settles_equal,
    }
}

pub fn demand_sliced_monotone_fact_propagation_settle_soak_revision_v0(
    revision_id: impl Into<String>,
    start_node_ids: Vec<String>,
    target_node_ids: Vec<String>,
    hyperedges: Vec<UnifiedHypergraphHyperedgeV0>,
    events: Vec<DemandSlicedMonotoneFactPropagationEventInputV0>,
) -> DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0 {
    DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0 {
        revision_id: revision_id.into(),
        start_node_ids,
        target_node_ids,
        hyperedges,
        events,
    }
}

pub fn demand_sliced_monotone_fact_propagation_default_settle_soak_revisions_v0()
-> Vec<DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0> {
    let starts = vec!["a".to_string()];
    let targets = vec!["c".to_string()];
    let event = |id: &str, revision: u64| {
        demand_sliced_monotone_fact_propagation_event_input_v0(
            id,
            revision,
            "a",
            AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            None,
        )
    };
    vec![
        demand_sliced_monotone_fact_propagation_settle_soak_revision_v0(
            "base-cycle",
            starts.clone(),
            targets.clone(),
            vec![
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-a-b", "a", "b"),
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-b-c", "b", "c"),
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-c-b", "c", "b"),
            ],
            vec![event("event-base", 1)],
        ),
        demand_sliced_monotone_fact_propagation_settle_soak_revision_v0(
            "removed-cycle-edge",
            starts.clone(),
            targets.clone(),
            vec![
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-a-b", "a", "b"),
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-b-c", "b", "c"),
            ],
            vec![event("event-removed", 2)],
        ),
        demand_sliced_monotone_fact_propagation_settle_soak_revision_v0(
            "extended-tail",
            starts.clone(),
            targets.clone(),
            vec![
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-a-b", "a", "b"),
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-b-c", "b", "c"),
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-c-d", "c", "d"),
            ],
            vec![event("event-tail", 3)],
        ),
        demand_sliced_monotone_fact_propagation_settle_soak_revision_v0(
            "rerouted-tail",
            starts,
            targets,
            vec![
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-a-b", "a", "b"),
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-b-d", "b", "d"),
                demand_sliced_monotone_fact_propagation_soak_hyperedge("edge-d-c", "d", "c"),
            ],
            vec![event("event-rerouted", 4)],
        ),
    ]
}

pub fn run_demand_sliced_monotone_fact_propagation_settle_soak_v0(
    revisions: &[DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0],
) -> DemandSlicedMonotoneFactPropagationSettleSoakReportV0 {
    let mut seen_digests = BTreeSet::<String>::new();
    let mut consecutive_equal_count = 0usize;
    let mut still_consecutive = true;
    let mut revision_reports =
        Vec::<DemandSlicedMonotoneFactPropagationSettleSoakRevisionReportV0>::new();
    let mut previous_hyperedges: Option<&[UnifiedHypergraphHyperedgeV0]> = None;

    for revision in revisions {
        let batch_fact_keys = demand_sliced_monotone_fact_propagation_batch_fact_keys_v0(
            &revision.hyperedges,
            &revision.events,
        );
        let index = demand_sliced_monotone_fact_propagation_demand_index_v0(&revision.hyperedges);
        let demand = run_demand_sliced_monotone_fact_propagation_demand_with_index_v0(
            &revision.start_node_ids,
            &revision.target_node_ids,
            &index,
            &revision.events,
        );
        let projection_node_ids = index
            .structural_projection_node_ids(&revision.start_node_ids, &revision.target_node_ids);
        let projected_batch_fact_keys =
            project_fact_keys_to_nodes(&batch_fact_keys, &projection_node_ids);
        let equal = demand.fact_keys == projected_batch_fact_keys;
        if equal && still_consecutive {
            consecutive_equal_count = consecutive_equal_count.saturating_add(1);
        } else {
            still_consecutive = false;
        }
        let content_digest =
            demand_sliced_monotone_fact_propagation_settle_soak_revision_digest(revision);
        let has_in_scc_edge_removal = previous_hyperedges.is_some_and(|previous| {
            settle_revision_has_in_scc_edge_removal(previous, revision.hyperedges.as_slice())
        });
        seen_digests.insert(content_digest.clone());
        revision_reports.push(
            DemandSlicedMonotoneFactPropagationSettleSoakRevisionReportV0 {
                schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
                product: "omena-streaming-ifds.settle-soak-revision-report",
                layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
                feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
                revision_id: revision.revision_id.clone(),
                content_digest,
                demand_fact_count: demand.fact_keys.len(),
                projected_batch_fact_count: projected_batch_fact_keys.len(),
                equal,
                has_in_scc_edge_removal,
            },
        );
        previous_hyperedges = Some(revision.hyperedges.as_slice());
    }

    let requested_revision_count = revision_reports.len();
    let distinct_revision_count = seen_digests.len();
    let divergence_count = revision_reports
        .iter()
        .filter(|revision| !revision.equal)
        .count();
    let has_in_scc_edge_removal = revision_reports
        .iter()
        .any(|revision| revision.has_in_scc_edge_removal);
    let all_revisions_equal = requested_revision_count
        >= DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_MIN_SETTLE_SOAK_REVISION_COUNT_V0
        && distinct_revision_count == requested_revision_count
        && divergence_count == 0
        && has_in_scc_edge_removal;

    DemandSlicedMonotoneFactPropagationSettleSoakReportV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.settle-soak-report",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        requested_revision_count,
        min_revision_count:
            DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_MIN_SETTLE_SOAK_REVISION_COUNT_V0,
        distinct_revision_count,
        consecutive_equal_count,
        divergence_count,
        all_revisions_equal,
        has_in_scc_edge_removal,
        revisions: revision_reports,
    }
}

fn settle_revision_has_in_scc_edge_removal(
    previous: &[UnifiedHypergraphHyperedgeV0],
    current: &[UnifiedHypergraphHyperedgeV0],
) -> bool {
    let mut adjacency = BTreeMap::<String, BTreeSet<String>>::new();
    for edge in previous {
        adjacency.entry(edge.head_node_id.clone()).or_default();
        for tail in &edge.tail_node_ids {
            adjacency
                .entry(tail.clone())
                .or_default()
                .insert(edge.head_node_id.clone());
        }
    }
    let component_by_node = collect_directed_graph_sccs(&adjacency)
        .into_iter()
        .enumerate()
        .flat_map(|(component, nodes)| nodes.into_iter().map(move |node| (node, component)))
        .collect::<BTreeMap<_, _>>();

    previous.iter().any(|edge| {
        let retained = current.iter().any(|candidate| {
            candidate.hyperedge_id == edge.hyperedge_id
                && candidate.edge_kind == edge.edge_kind
                && candidate.tail_node_ids == edge.tail_node_ids
                && candidate.head_node_id == edge.head_node_id
        });
        !retained
            && edge.tail_node_ids.iter().any(|tail| {
                component_by_node.get(tail) == component_by_node.get(&edge.head_node_id)
            })
    })
}

fn demand_sliced_monotone_fact_propagation_soak_hyperedge(
    id: &str,
    from: &str,
    to: &str,
) -> UnifiedHypergraphHyperedgeV0 {
    let edge_kind = UnifiedHypergraphEdgeKindV0::ComposesLocal;
    let source_edge_kind = edge_kind.as_wire_label();
    UnifiedHypergraphHyperedgeV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.settle-soak-hyperedge",
        layer_marker: "hypergraph-monotone-fact-propagation",
        feature_gate: "hypergraph-monotone-fact-propagation",
        hyperedge_id: id.to_string(),
        edge_kind,
        source_summary_edge_id: id.to_string(),
        source_edge_kind,
        source_status: "known",
        tail_node_ids: vec![from.to_string()],
        head_node_id: to.to_string(),
        order_significant_tail: false,
    }
}

fn demand_sliced_monotone_fact_propagation_settle_soak_revision_digest(
    revision: &DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0,
) -> String {
    let mut hasher = Sha256::new();
    for start in &revision.start_node_ids {
        update_digest_part(&mut hasher, start);
    }
    for target in &revision.target_node_ids {
        update_digest_part(&mut hasher, target);
    }
    let mut hyperedges = revision.hyperedges.iter().collect::<Vec<_>>();
    hyperedges.sort_by(|left, right| left.hyperedge_id.cmp(&right.hyperedge_id));
    for edge in hyperedges {
        update_digest_part(&mut hasher, edge.hyperedge_id.as_str());
        update_digest_part(&mut hasher, edge.edge_kind.as_wire_label());
        for tail in &edge.tail_node_ids {
            update_digest_part(&mut hasher, tail);
        }
        update_digest_part(&mut hasher, edge.head_node_id.as_str());
    }
    let mut events = revision.events.iter().collect::<Vec<_>>();
    events.sort_by(|left, right| {
        left.revision
            .cmp(&right.revision)
            .then_with(|| left.event_id.cmp(&right.event_id))
    });
    for event in events {
        update_digest_part(&mut hasher, event.event_id.as_str());
        update_digest_part(&mut hasher, event.revision.to_string().as_str());
        update_digest_part(&mut hasher, event.node_id.as_str());
        update_digest_part(&mut hasher, abstract_class_value_key(&event.value).as_str());
        update_digest_part(
            &mut hasher,
            event
                .refinement_context_digest
                .map(|digest| digest.to_string())
                .unwrap_or_else(|| "none".to_string())
                .as_str(),
        );
    }
    let bytes = hasher.finalize();
    let mut digest = String::with_capacity(64);
    for byte in bytes {
        let _ = write!(&mut digest, "{byte:02x}");
    }
    digest
}

fn update_digest_part(hasher: &mut Sha256, part: &str) {
    hasher.update(part.len().to_string().as_bytes());
    hasher.update(b":");
    hasher.update(part.as_bytes());
    hasher.update(b";");
}

fn demand_sliced_monotone_fact_propagation_gate_artifact_conjunct_v0(
    verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0,
    expected_product: &'static str,
) -> DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0 {
    let refusal = if verdict.source_product.is_empty() && verdict.artifact_sha256.is_empty() {
        Some("absent artifact verdict")
    } else if verdict.source_product != expected_product {
        Some("unexpected source product")
    } else if !is_sha256_hex(&verdict.artifact_sha256) {
        Some("malformed artifact sha256")
    } else if !verdict.green {
        Some("artifact verdict red")
    } else {
        None
    };
    DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0 {
        green: refusal.is_none(),
        source_product: verdict.source_product,
        artifact_sha256: verdict.artifact_sha256,
        refusal,
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn demand_sliced_monotone_fact_propagation_demand_readiness_v0(
    input: DemandSlicedMonotoneFactPropagationDemandReadinessInputV0,
) -> DemandSlicedMonotoneFactPropagationDemandReadinessReportV0 {
    let fact_key_gate = demand_sliced_monotone_fact_propagation_gate_artifact_conjunct_v0(
        input.fact_key_gate_verdict,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
    );
    let deletion_corpus = demand_sliced_monotone_fact_propagation_gate_artifact_conjunct_v0(
        input.deletion_corpus_verdict,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
    );
    let complexity_slope = demand_sliced_monotone_fact_propagation_gate_artifact_conjunct_v0(
        input.complexity_slope_verdict,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SLOPE_ARTIFACT_PRODUCT_V0,
    );
    let relocation_approval = demand_sliced_monotone_fact_propagation_gate_artifact_conjunct_v0(
        input.relocation_approval_verdict,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_RELOCATION_APPROVAL_PRODUCT_V0,
    );
    let preconditions = [
        fact_key_gate.green,
        deletion_corpus.green,
        complexity_slope.green,
        relocation_approval.green,
        input.settle_report.all_revisions_equal,
    ];
    let green_precondition_count = preconditions.iter().filter(|&&green| green).count();
    let demand_primary_ready = green_precondition_count == preconditions.len();

    DemandSlicedMonotoneFactPropagationDemandReadinessReportV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.demand-readiness-report",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        fact_key_gate_green: fact_key_gate.green,
        deletion_corpus_green: deletion_corpus.green,
        complexity_slope_green: complexity_slope.green,
        relocation_approval_green: relocation_approval.green,
        fact_key_gate,
        deletion_corpus,
        complexity_slope,
        relocation_approval,
        settle_all_equal: input.settle_report.all_revisions_equal,
        precondition_count: preconditions.len(),
        green_precondition_count,
        demand_primary_ready,
    }
}

pub fn run_demand_sliced_monotone_fact_propagation_demand_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
) -> DemandSlicedMonotoneFactPropagationDemandReportV0 {
    let index = demand_sliced_monotone_fact_propagation_demand_index_v0(hyperedges);
    run_demand_sliced_monotone_fact_propagation_demand_with_index_v0(
        start_node_ids,
        target_node_ids,
        &index,
        events,
    )
}

pub fn run_demand_sliced_monotone_fact_propagation_demand_with_index_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    index: &DemandSlicedMonotoneFactPropagationDemandIndexV0,
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
) -> DemandSlicedMonotoneFactPropagationDemandReportV0 {
    let slice = index.slice(start_node_ids, target_node_ids);
    let projection_nodes = slice
        .projection_node_ids
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut intern_table =
        DemandSlicedMonotoneFactPropagationRunInternTableV0::from_transfer_indices(
            &index.transfer_table,
            &slice.transfer_indices,
            events,
        );
    let transfer_indices_by_tail =
        intern_table.transfer_indices_by_tail(&index.transfer_table, slice.transfer_indices());
    let mut seen = BTreeSet::<DemandSlicedMonotoneFactPropagationInternedFactKeyV0>::new();
    let mut pending = VecDeque::<DemandSlicedMonotoneFactPropagationInternedFactV0>::new();
    let mut output = Vec::<DemandSlicedMonotoneFactPropagationInternedFactV0>::new();
    let start_nodes = start_node_ids.iter().collect::<BTreeSet<_>>();
    let mut transfer_visit_count = 0usize;

    for event in events {
        if !start_nodes.contains(&event.node_id) || !projection_nodes.contains(&event.node_id) {
            continue;
        }
        let fact = DemandSlicedMonotoneFactPropagationInternedFactV0 {
            key: intern_table.intern_fact_key(&event.node_id, &event.value),
            provenance: vec![format!("event:{}", event.event_id)],
        };
        if seen.insert(fact.key) {
            pending.push_back(fact.clone());
            output.push(fact);
        }
    }

    while let Some(fact) = pending.pop_front() {
        let value = intern_table.value(fact.key.value).clone();
        for index_id in transfer_indices_by_tail
            .get(&fact.key.node)
            .into_iter()
            .flatten()
        {
            let transfer = &index.transfer_table.transfers[*index_id];
            transfer_visit_count = transfer_visit_count.saturating_add(1);
            let mut provenance = fact.provenance.clone();
            provenance.push(format!("transfer:{}", transfer.hyperedge_id));
            let next_value =
                apply_demand_sliced_monotone_fact_propagation_transfer(transfer, &value);
            let next_fact = DemandSlicedMonotoneFactPropagationInternedFactV0 {
                key: intern_table.intern_fact_key(&transfer.head_node_id, &next_value),
                provenance,
            };
            if seen.insert(next_fact.key) {
                pending.push_back(next_fact.clone());
                output.push(next_fact);
            }
        }
    }

    let mut output = output
        .iter()
        .map(|fact| intern_table.materialize_fact(fact))
        .collect::<Vec<_>>();
    output.sort_by(|left, right| {
        left.node_id
            .cmp(&right.node_id)
            .then(left.fact_id.cmp(&right.fact_id))
    });
    let fact_keys = fact_keys(&output);
    let strict_subset_of_forward_reachable_nodes =
        index.has_forward_reachable_node_outside_projection(target_node_ids, &projection_nodes);
    DemandSlicedMonotoneFactPropagationDemandReportV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.demand-report",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        start_node_ids: start_node_ids.to_vec(),
        target_node_ids: target_node_ids.to_vec(),
        projection_node_ids: slice.projection_node_ids,
        fact_keys,
        transfer_visit_count,
        slice_scc_count: collect_directed_graph_sccs(&slice.adjacency).len(),
        strict_subset_of_forward_reachable_nodes,
    }
}

/// Compute cross-file reachability over the resolved unified hypergraph.
///
/// This is the crate-owned mechanism behind the CLI/product diagnostic. The
/// caller supplies resolved cross-file hyperedges; this function seeds each node
/// owned by the target style file, runs the exact demand-sliced monotone fact propagation oracle, and
/// reports the foreign module paths reached by propagated facts.
pub fn summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0(
    target_style_path: &str,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0 {
    summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_fast_v0(
        target_style_path,
        hyperedges,
    )
    .report
}

/// Target-INDEPENDENT condensation of the reachability graph (rfcs#111, the
/// first C1 slice): node adjacency, SCCs, the SCC DAG, and the node-id
/// grouping by owning path, computed ONCE per wave. Per-target work then
/// reduces to a start-SCC lookup plus a BFS over the SCC DAG — the fast
/// batch arm recomputed all of this on every one of N targets.
#[derive(Debug, Clone)]
pub struct DemandSlicedMonotoneFactPropagationReachabilityCondensationV0 {
    sccs: Vec<Vec<String>>,
    scc_by_node: BTreeMap<String, usize>,
    scc_adjacency: BTreeMap<usize, BTreeSet<usize>>,
    node_ids_by_path: BTreeMap<String, Vec<String>>,
}

pub fn demand_sliced_monotone_fact_propagation_reachability_condensation_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> DemandSlicedMonotoneFactPropagationReachabilityCondensationV0 {
    let adjacency = demand_sliced_monotone_fact_propagation_node_adjacency(hyperedges);
    let sccs = collect_directed_graph_sccs(&adjacency);
    let mut scc_by_node = BTreeMap::<String, usize>::new();
    for (index, scc) in sccs.iter().enumerate() {
        for node_id in scc {
            scc_by_node.insert(node_id.clone(), index);
        }
    }
    let mut scc_adjacency = BTreeMap::<usize, BTreeSet<usize>>::new();
    for (tail, heads) in &adjacency {
        let Some(tail_scc) = scc_by_node.get(tail).copied() else {
            continue;
        };
        scc_adjacency.entry(tail_scc).or_default();
        for head in heads {
            let Some(head_scc) = scc_by_node.get(head).copied() else {
                continue;
            };
            if tail_scc != head_scc {
                scc_adjacency.entry(tail_scc).or_default().insert(head_scc);
            }
        }
    }
    // Mirrors `demand_sliced_monotone_fact_propagation_node_ids_for_path` exactly: every node id from
    // tails + heads, deduped and sorted per owning path.
    let mut grouped = BTreeMap::<String, BTreeSet<String>>::new();
    for edge in hyperedges {
        for node_id in edge
            .tail_node_ids
            .iter()
            .chain(std::iter::once(&edge.head_node_id))
        {
            if let Some(path) = demand_sliced_monotone_fact_propagation_node_path(node_id) {
                grouped
                    .entry(path.to_string())
                    .or_default()
                    .insert(node_id.clone());
            }
        }
    }
    DemandSlicedMonotoneFactPropagationReachabilityCondensationV0 {
        sccs,
        scc_by_node,
        scc_adjacency,
        node_ids_by_path: grouped
            .into_iter()
            .map(|(path, node_ids)| (path, node_ids.into_iter().collect()))
            .collect(),
    }
}

/// Per-target reachability over a prebuilt condensation. Byte-identical to
/// [`summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0`] on the same
/// hyperedges (gated by the parity test below).
pub fn summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_with_condensation_v0(
    target_style_path: &str,
    condensation: &DemandSlicedMonotoneFactPropagationReachabilityCondensationV0,
) -> DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0 {
    let start_node_ids = condensation
        .node_ids_by_path
        .get(target_style_path)
        .cloned()
        .unwrap_or_default();
    let mut seen_sccs = BTreeSet::<usize>::new();
    let mut pending_sccs = VecDeque::<usize>::new();
    for start_node_id in &start_node_ids {
        if let Some(scc_index) = condensation.scc_by_node.get(start_node_id).copied()
            && seen_sccs.insert(scc_index)
        {
            pending_sccs.push_back(scc_index);
        }
    }
    while let Some(scc) = pending_sccs.pop_front() {
        for next_scc in condensation.scc_adjacency.get(&scc).into_iter().flatten() {
            if seen_sccs.insert(*next_scc) {
                pending_sccs.push_back(*next_scc);
            }
        }
    }
    let mut reachable_foreign_paths = BTreeSet::<String>::new();
    for scc in seen_sccs {
        let Some(node_ids) = condensation.sccs.get(scc) else {
            continue;
        };
        for node_id in node_ids {
            if let Some(path) = demand_sliced_monotone_fact_propagation_node_path(node_id)
                && path != target_style_path
            {
                reachable_foreign_paths.insert(path.to_string());
            }
        }
    }
    let reachable_foreign_paths = reachable_foreign_paths.into_iter().collect::<Vec<_>>();
    DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.cross-file-reachability-report",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        target_style_path: target_style_path.to_string(),
        start_node_count: start_node_ids.len(),
        reachable_foreign_path_count: reachable_foreign_paths.len(),
        reachable_foreign_paths,
        analysis_report_count: start_node_ids.len(),
        exact_reachability_selected: true,
        exact_default: true,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DemandSlicedMonotoneFactPropagationCrossFileReachabilityFastSummaryV0 {
    report: DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0,
    traversal_step_count: usize,
}

fn summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_fast_v0(
    target_style_path: &str,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> DemandSlicedMonotoneFactPropagationCrossFileReachabilityFastSummaryV0 {
    let start_node_ids =
        demand_sliced_monotone_fact_propagation_node_ids_for_path(target_style_path, hyperedges);
    let adjacency = demand_sliced_monotone_fact_propagation_node_adjacency(hyperedges);
    let sccs = collect_directed_graph_sccs(&adjacency);
    let mut scc_by_node = BTreeMap::<String, usize>::new();
    for (index, scc) in sccs.iter().enumerate() {
        for node_id in scc {
            scc_by_node.insert(node_id.clone(), index);
        }
    }
    let mut start_sccs = BTreeSet::<usize>::new();
    for start_node_id in &start_node_ids {
        if let Some(scc_index) = scc_by_node.get(start_node_id).copied() {
            start_sccs.insert(scc_index);
        }
    }
    let mut scc_adjacency = BTreeMap::<usize, BTreeSet<usize>>::new();
    let mut traversal_step_count = 0usize;
    for (tail, heads) in &adjacency {
        let Some(tail_scc) = scc_by_node.get(tail).copied() else {
            continue;
        };
        scc_adjacency.entry(tail_scc).or_default();
        for head in heads {
            traversal_step_count = traversal_step_count.saturating_add(1);
            let Some(head_scc) = scc_by_node.get(head).copied() else {
                continue;
            };
            if tail_scc != head_scc {
                scc_adjacency.entry(tail_scc).or_default().insert(head_scc);
            }
        }
    }
    let mut seen_sccs = BTreeSet::<usize>::new();
    let mut pending_sccs = VecDeque::<usize>::new();
    for scc in start_sccs {
        if seen_sccs.insert(scc) {
            pending_sccs.push_back(scc);
        }
    }
    while let Some(scc) = pending_sccs.pop_front() {
        for next_scc in scc_adjacency.get(&scc).into_iter().flatten() {
            traversal_step_count = traversal_step_count.saturating_add(1);
            if seen_sccs.insert(*next_scc) {
                pending_sccs.push_back(*next_scc);
            }
        }
    }
    let mut reachable_foreign_paths = BTreeSet::<String>::new();

    for scc in seen_sccs {
        let Some(node_ids) = sccs.get(scc) else {
            continue;
        };
        for node_id in node_ids {
            if let Some(path) = demand_sliced_monotone_fact_propagation_node_path(node_id)
                && path != target_style_path
            {
                reachable_foreign_paths.insert(path.to_string());
            }
        }
    }

    let reachable_foreign_paths = reachable_foreign_paths.into_iter().collect::<Vec<_>>();
    DemandSlicedMonotoneFactPropagationCrossFileReachabilityFastSummaryV0 {
        report: DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0 {
            schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
            product: "omena-streaming-ifds.cross-file-reachability-report",
            layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
            feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
            target_style_path: target_style_path.to_string(),
            start_node_count: start_node_ids.len(),
            reachable_foreign_path_count: reachable_foreign_paths.len(),
            reachable_foreign_paths,
            analysis_report_count: start_node_ids.len(),
            exact_reachability_selected: true,
            exact_default: true,
        },
        traversal_step_count,
    }
}

#[cfg(test)]
fn summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_oracle_v0(
    target_style_path: &str,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0 {
    let start_node_ids =
        demand_sliced_monotone_fact_propagation_node_ids_for_path(target_style_path, hyperedges);
    let oracle = DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default();
    let mut reachable_foreign_paths = BTreeSet::<String>::new();
    let mut precision_parity_with_batch = true;
    let mut analysis_report_count = 0usize;

    for start_node_id in &start_node_ids {
        let event = demand_sliced_monotone_fact_propagation_event_input_v0(
            format!("foreign-reference-seed:{start_node_id}"),
            0,
            start_node_id.clone(),
            top_class_value(),
            None,
        );
        let report = run_demand_sliced_monotone_fact_propagation_exact_v0(
            format!("cross-file-reachability:{target_style_path}"),
            start_node_id.clone(),
            hyperedges,
            std::slice::from_ref(&event),
            &oracle,
            None,
        );
        analysis_report_count += 1;
        precision_parity_with_batch &= report.incremental_precision_parity_with_batch;
        for fact in &report.output_facts {
            if let Some(path) =
                demand_sliced_monotone_fact_propagation_node_path(fact.node_id.as_str())
                && path != target_style_path
            {
                reachable_foreign_paths.insert(path.to_string());
            }
        }
    }

    let reachable_foreign_paths = reachable_foreign_paths.into_iter().collect::<Vec<_>>();
    DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.cross-file-reachability-report",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        target_style_path: target_style_path.to_string(),
        start_node_count: start_node_ids.len(),
        reachable_foreign_path_count: reachable_foreign_paths.len(),
        reachable_foreign_paths,
        analysis_report_count,
        exact_reachability_selected: precision_parity_with_batch,
        exact_default: true,
    }
}

pub fn demand_sliced_monotone_fact_propagation_transfer_functions_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> Vec<DemandSlicedMonotoneFactPropagationTransferFunctionV0> {
    demand_sliced_monotone_fact_propagation_transfer_table_v0(hyperedges).transfers
}

pub fn demand_sliced_monotone_fact_propagation_demand_index_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> DemandSlicedMonotoneFactPropagationDemandIndexV0 {
    let transfer_table = demand_sliced_monotone_fact_propagation_transfer_table_v0(hyperedges);
    let mut incoming_transfers_by_head_node_id = HashMap::<String, Vec<usize>>::new();
    for (index, transfer) in transfer_table.transfers.iter().enumerate() {
        incoming_transfers_by_head_node_id
            .entry(transfer.head_node_id.clone())
            .or_default()
            .push(index);
    }
    let mut forward_adjacency = HashMap::<String, BTreeSet<String>>::new();
    for transfer in &transfer_table.transfers {
        for tail_node_id in &transfer.tail_node_ids {
            forward_adjacency
                .entry(tail_node_id.clone())
                .or_default()
                .insert(transfer.head_node_id.clone());
        }
    }
    DemandSlicedMonotoneFactPropagationDemandIndexV0 {
        transfer_table,
        incoming_transfers_by_head_node_id,
        forward_adjacency,
    }
}

#[derive(Debug, Clone)]
struct DemandSlicedMonotoneFactPropagationTransferTableV0 {
    transfers: Vec<DemandSlicedMonotoneFactPropagationTransferFunctionV0>,
}

impl DemandSlicedMonotoneFactPropagationTransferTableV0 {
    fn len(&self) -> usize {
        self.transfers.len()
    }
}

#[derive(Debug, Clone)]
pub struct DemandSlicedMonotoneFactPropagationDemandIndexV0 {
    transfer_table: DemandSlicedMonotoneFactPropagationTransferTableV0,
    incoming_transfers_by_head_node_id: HashMap<String, Vec<usize>>,
    forward_adjacency: HashMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone)]
struct DemandSlicedMonotoneFactPropagationDemandSliceV0 {
    projection_node_ids: Vec<String>,
    transfer_indices: Vec<usize>,
    adjacency: BTreeMap<String, BTreeSet<String>>,
}

impl DemandSlicedMonotoneFactPropagationDemandIndexV0 {
    fn slice(
        &self,
        start_node_ids: &[String],
        target_node_ids: &[String],
    ) -> DemandSlicedMonotoneFactPropagationDemandSliceV0 {
        let (projection_nodes, candidate_transfer_indices) =
            self.structural_projection_node_set_with_candidates(start_node_ids, target_node_ids);
        let transfer_indices = self.transfer_indices_for_projection(
            &projection_nodes,
            candidate_transfer_indices.as_ref(),
        );

        let mut adjacency = BTreeMap::<String, BTreeSet<String>>::new();
        for index in &transfer_indices {
            let transfer = &self.transfer_table.transfers[*index];
            if !projection_nodes.contains(&transfer.head_node_id) {
                continue;
            }
            for tail_node_id in &transfer.tail_node_ids {
                if !projection_nodes.contains(tail_node_id) {
                    continue;
                }
                adjacency
                    .entry(tail_node_id.clone())
                    .or_default()
                    .insert(transfer.head_node_id.clone());
            }
        }

        DemandSlicedMonotoneFactPropagationDemandSliceV0 {
            projection_node_ids: projection_nodes.into_iter().collect(),
            transfer_indices: transfer_indices.into_iter().collect(),
            adjacency,
        }
    }

    fn structural_projection_node_ids(
        &self,
        start_node_ids: &[String],
        target_node_ids: &[String],
    ) -> Vec<String> {
        self.structural_projection_node_set(start_node_ids, target_node_ids)
            .into_iter()
            .collect()
    }

    fn structural_projection_node_set(
        &self,
        start_node_ids: &[String],
        target_node_ids: &[String],
    ) -> BTreeSet<String> {
        self.structural_projection_node_set_with_candidates(start_node_ids, target_node_ids)
            .0
    }

    fn structural_projection_node_set_with_candidates(
        &self,
        start_node_ids: &[String],
        target_node_ids: &[String],
    ) -> (BTreeSet<String>, Option<BTreeSet<usize>>) {
        if target_node_ids.is_empty() {
            return (
                collect_forward_nodes_within(start_node_ids, &self.forward_adjacency, None),
                None,
            );
        }

        let (backward_nodes, candidate_indices) = self.backward_slice_from_targets(target_node_ids);
        let candidate_forward_adjacency =
            self.forward_adjacency_for_transfer_indices(&candidate_indices);
        let projection_nodes = collect_forward_nodes_within(
            start_node_ids,
            &candidate_forward_adjacency,
            Some(&backward_nodes),
        );
        (projection_nodes, Some(candidate_indices))
    }

    fn forward_adjacency_for_transfer_indices(
        &self,
        transfer_indices: &BTreeSet<usize>,
    ) -> HashMap<String, BTreeSet<String>> {
        let mut adjacency = HashMap::<String, BTreeSet<String>>::new();
        for index in transfer_indices {
            let transfer = &self.transfer_table.transfers[*index];
            for tail_node_id in &transfer.tail_node_ids {
                adjacency
                    .entry(tail_node_id.clone())
                    .or_default()
                    .insert(transfer.head_node_id.clone());
            }
        }
        adjacency
    }

    fn transfer_indices_for_projection(
        &self,
        projection_nodes: &BTreeSet<String>,
        candidate_indices: Option<&BTreeSet<usize>>,
    ) -> BTreeSet<usize> {
        let indices = candidate_indices
            .cloned()
            .unwrap_or_else(|| (0..self.transfer_table.transfers.len()).collect());
        indices
            .into_iter()
            .filter(|index| {
                let transfer = &self.transfer_table.transfers[*index];
                projection_nodes.contains(&transfer.head_node_id)
                    && transfer
                        .tail_node_ids
                        .iter()
                        .any(|tail| projection_nodes.contains(tail))
            })
            .collect()
    }

    fn has_forward_reachable_node_outside_projection(
        &self,
        target_node_ids: &[String],
        projection_nodes: &BTreeSet<String>,
    ) -> bool {
        !target_node_ids.is_empty()
            && projection_nodes.iter().any(|node_id| {
                self.forward_adjacency
                    .get(node_id)
                    .is_some_and(|heads| heads.iter().any(|head| !projection_nodes.contains(head)))
            })
    }

    fn backward_slice_from_targets(
        &self,
        target_node_ids: &[String],
    ) -> (BTreeSet<String>, BTreeSet<usize>) {
        let mut projection_nodes = BTreeSet::<String>::new();
        let mut transfer_indices = BTreeSet::<usize>::new();
        let mut pending = target_node_ids.iter().cloned().collect::<VecDeque<_>>();
        while let Some(node_id) = pending.pop_front() {
            if !projection_nodes.insert(node_id.clone()) {
                continue;
            }
            if let Some(indices) = self.incoming_transfers_by_head_node_id.get(&node_id) {
                for index in indices {
                    transfer_indices.insert(*index);
                    for tail_node_id in &self.transfer_table.transfers[*index].tail_node_ids {
                        pending.push_back(tail_node_id.clone());
                    }
                }
            }
        }
        (projection_nodes, transfer_indices)
    }
}

fn collect_forward_nodes_within(
    start_node_ids: &[String],
    adjacency: &HashMap<String, BTreeSet<String>>,
    allowed_nodes: Option<&BTreeSet<String>>,
) -> BTreeSet<String> {
    let mut forward = BTreeSet::<String>::new();
    let mut pending = start_node_ids.iter().cloned().collect::<VecDeque<_>>();
    while let Some(node_id) = pending.pop_front() {
        if allowed_nodes.is_some_and(|allowed| !allowed.contains(&node_id))
            || !forward.insert(node_id.clone())
        {
            continue;
        }
        if let Some(next_nodes) = adjacency.get(&node_id) {
            pending.extend(next_nodes.iter().cloned());
        }
    }
    forward
}

impl DemandSlicedMonotoneFactPropagationDemandSliceV0 {
    fn transfer_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.transfer_indices.iter().copied()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct DemandSlicedMonotoneFactPropagationPropagationStatsV0 {
    popped_fact_count: usize,
    transfer_visit_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct DemandSlicedMonotoneFactPropagationInternedNodeKeyV0(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct DemandSlicedMonotoneFactPropagationInternedValueKeyV0(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct DemandSlicedMonotoneFactPropagationInternedFactKeyV0 {
    node: DemandSlicedMonotoneFactPropagationInternedNodeKeyV0,
    value: DemandSlicedMonotoneFactPropagationInternedValueKeyV0,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DemandSlicedMonotoneFactPropagationInternedFactV0 {
    key: DemandSlicedMonotoneFactPropagationInternedFactKeyV0,
    provenance: Vec<String>,
}

#[derive(Debug, Default)]
struct DemandSlicedMonotoneFactPropagationRunInternTableV0 {
    node_ids_by_value: BTreeMap<String, DemandSlicedMonotoneFactPropagationInternedNodeKeyV0>,
    node_values: Vec<String>,
    value_values: Vec<AbstractClassValueV0>,
}

impl DemandSlicedMonotoneFactPropagationRunInternTableV0 {
    fn from_inputs(
        transfer_table: &DemandSlicedMonotoneFactPropagationTransferTableV0,
        events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
    ) -> Self {
        let node_capacity = events.len().saturating_add(
            transfer_table
                .transfers
                .iter()
                .map(|transfer| 1usize.saturating_add(transfer.tail_node_ids.len()))
                .sum(),
        );
        Self::from_transfer_functions(
            transfer_table.transfers.iter(),
            events,
            node_capacity,
            transfer_table.transfers.len(),
        )
    }

    fn from_transfer_indices(
        transfer_table: &DemandSlicedMonotoneFactPropagationTransferTableV0,
        transfer_indices: &[usize],
        events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
    ) -> Self {
        let node_capacity = events.len().saturating_add(
            transfer_indices
                .iter()
                .map(|index| {
                    let transfer = &transfer_table.transfers[*index];
                    1usize.saturating_add(transfer.tail_node_ids.len())
                })
                .sum(),
        );
        Self::from_transfer_functions(
            transfer_indices
                .iter()
                .map(|index| &transfer_table.transfers[*index]),
            events,
            node_capacity,
            transfer_indices.len(),
        )
    }

    fn from_transfer_functions<'a, I>(
        transfers: I,
        events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
        node_capacity: usize,
        transfer_capacity: usize,
    ) -> Self
    where
        I: IntoIterator<Item = &'a DemandSlicedMonotoneFactPropagationTransferFunctionV0>,
    {
        let mut table = Self {
            node_ids_by_value: BTreeMap::new(),
            node_values: Vec::with_capacity(node_capacity),
            value_values: Vec::with_capacity(events.len().saturating_add(transfer_capacity)),
        };
        let initial_node_capacity = table.node_values.capacity();
        for event in events {
            table.intern_node_id(&event.node_id);
        }
        for transfer in transfers {
            table.intern_node_id(&transfer.head_node_id);
            for tail_node_id in &transfer.tail_node_ids {
                table.intern_node_id(tail_node_id);
            }
        }
        debug_assert_eq!(table.node_values.capacity(), initial_node_capacity);
        table
    }

    fn intern_node_id(
        &mut self,
        node_id: &str,
    ) -> DemandSlicedMonotoneFactPropagationInternedNodeKeyV0 {
        if let Some(key) = self.node_ids_by_value.get(node_id) {
            return *key;
        }
        let key = DemandSlicedMonotoneFactPropagationInternedNodeKeyV0(next_intern_index(
            self.node_values.len(),
        ));
        self.node_values.push(node_id.to_string());
        self.node_ids_by_value.insert(node_id.to_string(), key);
        key
    }

    fn intern_value(
        &mut self,
        value: &AbstractClassValueV0,
    ) -> DemandSlicedMonotoneFactPropagationInternedValueKeyV0 {
        if let Some(index) = self
            .value_values
            .iter()
            .position(|candidate| candidate == value)
        {
            return DemandSlicedMonotoneFactPropagationInternedValueKeyV0(next_intern_index(index));
        }
        let key = DemandSlicedMonotoneFactPropagationInternedValueKeyV0(next_intern_index(
            self.value_values.len(),
        ));
        self.value_values.push(value.clone());
        key
    }

    fn intern_fact_key(
        &mut self,
        node_id: &str,
        value: &AbstractClassValueV0,
    ) -> DemandSlicedMonotoneFactPropagationInternedFactKeyV0 {
        let node_key = self.intern_node_id(node_id);
        let value_key = self.intern_value(value);
        DemandSlicedMonotoneFactPropagationInternedFactKeyV0 {
            node: node_key,
            value: value_key,
        }
    }

    fn node_key(
        &self,
        node_id: &str,
    ) -> Option<DemandSlicedMonotoneFactPropagationInternedNodeKeyV0> {
        self.node_ids_by_value.get(node_id).copied()
    }

    fn value(
        &self,
        key: DemandSlicedMonotoneFactPropagationInternedValueKeyV0,
    ) -> &AbstractClassValueV0 {
        &self.value_values[key.0 as usize]
    }

    fn materialize_fact(
        &self,
        fact: &DemandSlicedMonotoneFactPropagationInternedFactV0,
    ) -> DemandSlicedMonotoneFactPropagationFactV0 {
        let node_id = self.node_values[fact.key.node.0 as usize].clone();
        let value = self.value(fact.key.value).clone();
        demand_sliced_monotone_fact_propagation_fact_v0(node_id, value, fact.provenance.clone())
    }

    fn transfer_indices_by_tail(
        &self,
        transfer_table: &DemandSlicedMonotoneFactPropagationTransferTableV0,
        transfer_indices: impl IntoIterator<Item = usize>,
    ) -> BTreeMap<DemandSlicedMonotoneFactPropagationInternedNodeKeyV0, Vec<usize>> {
        let mut indices_by_tail =
            BTreeMap::<DemandSlicedMonotoneFactPropagationInternedNodeKeyV0, Vec<usize>>::new();
        for index in transfer_indices {
            let transfer = &transfer_table.transfers[index];
            for tail_node_id in &transfer.tail_node_ids {
                if let Some(tail_key) = self.node_key(tail_node_id) {
                    indices_by_tail.entry(tail_key).or_default().push(index);
                }
            }
        }
        indices_by_tail
    }
}

#[allow(clippy::panic)]
fn next_intern_index(len: usize) -> u32 {
    match u32::try_from(len) {
        Ok(index) => index,
        Err(_) => {
            panic!("run-local monotone fact propagation intern table exceeded the u32 key space")
        }
    }
}

fn demand_sliced_monotone_fact_propagation_transfer_table_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> DemandSlicedMonotoneFactPropagationTransferTableV0 {
    let transfers = hyperedges
        .iter()
        .map(
            |edge| DemandSlicedMonotoneFactPropagationTransferFunctionV0 {
                schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
                product: "omena-streaming-ifds.transfer-function",
                layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
                feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
                hyperedge_id: edge.hyperedge_id.clone(),
                edge_kind: edge.edge_kind,
                tail_node_ids: edge.tail_node_ids.clone(),
                head_node_id: edge.head_node_id.clone(),
                transfer_kind: demand_sliced_monotone_fact_propagation_transfer_kind(
                    edge.edge_kind,
                ),
            },
        )
        .collect::<Vec<_>>();
    DemandSlicedMonotoneFactPropagationTransferTableV0 { transfers }
}

pub fn demand_sliced_monotone_fact_propagation_summary_cache_entry_v0(
    start_node_id: impl Into<String>,
    reachable_node_ids: Vec<String>,
    fact_keys: Vec<String>,
    reused_from_previous: bool,
) -> DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0 {
    let facts = fact_keys
        .iter()
        .filter_map(|key| legacy_fact_from_key(key))
        .collect();
    demand_sliced_monotone_fact_propagation_summary_cache_entry_from_parts_v0(
        start_node_id.into(),
        reachable_node_ids,
        fact_keys,
        facts,
        reused_from_previous,
    )
}

fn demand_sliced_monotone_fact_propagation_summary_cache_entry_with_facts_v0(
    start_node_id: impl Into<String>,
    reachable_node_ids: Vec<String>,
    facts: Vec<DemandSlicedMonotoneFactPropagationFactV0>,
    reused_from_previous: bool,
) -> DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0 {
    let fact_keys = fact_keys(&facts);
    demand_sliced_monotone_fact_propagation_summary_cache_entry_from_parts_v0(
        start_node_id.into(),
        reachable_node_ids,
        fact_keys,
        facts,
        reused_from_previous,
    )
}

fn demand_sliced_monotone_fact_propagation_summary_cache_entry_from_parts_v0(
    start_node_id: String,
    reachable_node_ids: Vec<String>,
    fact_keys: Vec<String>,
    facts: Vec<DemandSlicedMonotoneFactPropagationFactV0>,
    reused_from_previous: bool,
) -> DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0 {
    let mut canonical_parts = vec![start_node_id];
    canonical_parts.extend(reachable_node_ids.iter().cloned());
    canonical_parts.extend(fact_keys.iter().cloned());
    DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.summary-cache-entry",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        start_node_id: canonical_parts.first().cloned().unwrap_or_default(),
        reachable_node_ids,
        fact_keys,
        facts,
        summary_hash: format!("fnv64:{:016x}", stable_hash(&canonical_parts)),
        reused_from_previous,
    }
}

#[cfg(feature = "with-frame-rule")]
pub fn demand_sliced_monotone_fact_propagation_frame_rule_bridge_policy_v0()
-> DemandSlicedMonotoneFactPropagationFrameRuleBridgePolicyV0 {
    DemandSlicedMonotoneFactPropagationFrameRuleBridgePolicyV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.frame-rule-bridge-policy",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: "with-frame-rule",
        coarse_policy: "frameFootprintReachability",
        fine_policy: "incidfaTouchedFactFilter",
        activation: "onlyWhenDemandSlicedMonotoneFactPropagationAndFrameRuleFeaturesAreEnabled",
    }
}

pub fn demand_sliced_monotone_fact_propagation_solver_hygiene_policy_v0()
-> DemandSlicedMonotoneFactPropagationSolverHygienePolicyV0 {
    DemandSlicedMonotoneFactPropagationSolverHygienePolicyV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.solver-hygiene-policy",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        summary_cache_feedback_policy: "emitEvidenceCacheButDoNotFeedProductPaths",
        non_product_cache_feedback_scope: "engineShadowRunnerPrecisionEvidenceOnly",
        cache_feedback_activation: "requiresNonCountConsumerAndPrecisionParityFallback",
        reference_edge_value_policy: "identityOnReferenceAndAliasEdges",
        concrete_value_owner: "omena-sif.variable-export.value-repr",
        deferred_value_flow_candidates: vec![
            "composesFiniteSetConsumer",
            "icssValueAliasReExportChain",
        ],
    }
}

pub fn demand_sliced_monotone_fact_propagation_latency_budget_v0()
-> DemandSlicedMonotoneFactPropagationLatencyBudgetV0 {
    DemandSlicedMonotoneFactPropagationLatencyBudgetV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.latency-budget",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        baseline_p95_ms: 50,
        optimizing_p95_ms: 250,
        batch_p95_ms: 5_000,
    }
}

#[cfg(test)]
fn propagate_monotone_facts(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
) -> Vec<DemandSlicedMonotoneFactPropagationFactV0> {
    let transfer_table = demand_sliced_monotone_fact_propagation_transfer_table_v0(hyperedges);
    propagate_monotone_facts_with_table(&transfer_table, events)
}

fn propagate_monotone_facts_with_table(
    transfer_table: &DemandSlicedMonotoneFactPropagationTransferTableV0,
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
) -> Vec<DemandSlicedMonotoneFactPropagationFactV0> {
    propagate_monotone_facts_with_table_and_stats(transfer_table, events).0
}

fn propagate_monotone_facts_with_table_and_stats(
    transfer_table: &DemandSlicedMonotoneFactPropagationTransferTableV0,
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
) -> (
    Vec<DemandSlicedMonotoneFactPropagationFactV0>,
    DemandSlicedMonotoneFactPropagationPropagationStatsV0,
) {
    let mut intern_table =
        DemandSlicedMonotoneFactPropagationRunInternTableV0::from_inputs(transfer_table, events);
    let transfer_indices_by_tail =
        intern_table.transfer_indices_by_tail(transfer_table, 0..transfer_table.transfers.len());
    let mut seen = BTreeSet::<DemandSlicedMonotoneFactPropagationInternedFactKeyV0>::new();
    let mut pending = VecDeque::<DemandSlicedMonotoneFactPropagationInternedFactV0>::new();
    let mut output = Vec::<DemandSlicedMonotoneFactPropagationInternedFactV0>::new();
    let mut stats = DemandSlicedMonotoneFactPropagationPropagationStatsV0::default();

    for event in events {
        let fact = DemandSlicedMonotoneFactPropagationInternedFactV0 {
            key: intern_table.intern_fact_key(&event.node_id, &event.value),
            provenance: vec![format!("event:{}", event.event_id)],
        };
        if seen.insert(fact.key) {
            pending.push_back(fact.clone());
            output.push(fact);
        }
    }

    while let Some(fact) = pending.pop_front() {
        stats.popped_fact_count = stats.popped_fact_count.saturating_add(1);
        let value = intern_table.value(fact.key.value).clone();
        for index in transfer_indices_by_tail
            .get(&fact.key.node)
            .into_iter()
            .flatten()
        {
            let transfer = &transfer_table.transfers[*index];
            stats.transfer_visit_count = stats.transfer_visit_count.saturating_add(1);
            let mut provenance = fact.provenance.clone();
            provenance.push(format!("transfer:{}", transfer.hyperedge_id));
            let next_value =
                apply_demand_sliced_monotone_fact_propagation_transfer(transfer, &value);
            let next_fact = DemandSlicedMonotoneFactPropagationInternedFactV0 {
                key: intern_table.intern_fact_key(&transfer.head_node_id, &next_value),
                provenance,
            };
            if seen.insert(next_fact.key) {
                pending.push_back(next_fact.clone());
                output.push(next_fact);
            }
        }
    }

    let mut output = output
        .iter()
        .map(|fact| intern_table.materialize_fact(fact))
        .collect::<Vec<_>>();
    output.sort_by(|left, right| {
        left.node_id
            .cmp(&right.node_id)
            .then(left.fact_id.cmp(&right.fact_id))
    });
    (output, stats)
}

/// Derive the dirty facts once. The new forward closure alone cannot
/// describe a cut. Include the region retracted by this edit, even when
/// the last support of an entire cycle was removed. Never decode ownership
/// by splitting a wire key (real module node ids contain delimiters).
fn incremental_propagate_monotone_facts(
    transfer_table: &DemandSlicedMonotoneFactPropagationTransferTableV0,
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
    previous_facts_by_key: &BTreeMap<String, DemandSlicedMonotoneFactPropagationFactV0>,
    delta: Option<&ReachabilityDeltaComputationV0>,
) -> Vec<DemandSlicedMonotoneFactPropagationFactV0> {
    let mut output = propagate_monotone_facts_with_table(transfer_table, events);
    let dirty_nodes = output
        .iter()
        .map(|fact| fact.node_id.as_str())
        .chain(
            delta
                .into_iter()
                .flat_map(|d| d.dirty_node_ids.iter().map(String::as_str)),
        )
        .collect::<BTreeSet<_>>();
    let retained = previous_facts_by_key
        .values()
        .filter(|fact| !dirty_nodes.contains(fact.node_id.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    output.extend(retained);
    output.sort_by(|left, right| {
        left.node_id
            .cmp(&right.node_id)
            .then(left.fact_id.cmp(&right.fact_id))
    });
    output
}

fn previous_facts_by_key(
    previous_cache: Option<&[DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0]>,
) -> BTreeMap<String, DemandSlicedMonotoneFactPropagationFactV0> {
    let mut facts_by_key = BTreeMap::new();
    for entry in previous_cache.into_iter().flatten() {
        for fact in &entry.facts {
            facts_by_key.insert(fact_key(&fact.node_id, &fact.value), fact.clone());
        }
        for key in &entry.fact_keys {
            if facts_by_key.contains_key(key) {
                continue;
            }
            if let Some(fact) = legacy_fact_from_key(key) {
                facts_by_key.insert(key.clone(), fact);
            }
        }
    }
    facts_by_key
}

/// Decode only value keys whose full typed meaning is present in the legacy
/// representation. Rich values without typed payload are recomputed instead
/// of being coerced into a different lattice variant.
fn legacy_fact_from_key(key: &str) -> Option<DemandSlicedMonotoneFactPropagationFactV0> {
    let (node_id, value_key) = key.split_once('|').unwrap_or((key, ""));
    let value = match value_key {
        "bottom" => AbstractClassValueV0::Bottom,
        "top" => AbstractClassValueV0::Top { provenance: None },
        other if other.starts_with("finiteSet:") => AbstractClassValueV0::FiniteSet {
            values: other
                .trim_start_matches("finiteSet:")
                .split(',')
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .collect(),
        },
        other if other.starts_with("exact:") => AbstractClassValueV0::Exact {
            value: other.trim_start_matches("exact:").to_string(),
        },
        _ => return None,
    };
    Some(DemandSlicedMonotoneFactPropagationFactV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.fact",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        fact_id: format!(
            "fact:{:016x}",
            stable_hash(std::slice::from_ref(&key.to_string()))
        ),
        node_id: node_id.to_string(),
        value,
        provenance: vec![format!("reused:{key}")],
    })
}

fn demand_sliced_monotone_fact_propagation_transfer_kind(
    edge_kind: UnifiedHypergraphEdgeKindV0,
) -> &'static str {
    match edge_kind {
        UnifiedHypergraphEdgeKindV0::ComposesLocal
        | UnifiedHypergraphEdgeKindV0::ComposesGlobal
        | UnifiedHypergraphEdgeKindV0::ComposesExternal => "composeClassSet",
        UnifiedHypergraphEdgeKindV0::Value | UnifiedHypergraphEdgeKindV0::Icss => {
            "valueAliasPreserving"
        }
        UnifiedHypergraphEdgeKindV0::SassUse
        | UnifiedHypergraphEdgeKindV0::SassForward
        | UnifiedHypergraphEdgeKindV0::SassImport
        | UnifiedHypergraphEdgeKindV0::LessImport
        | UnifiedHypergraphEdgeKindV0::LessModuleGraphClosure
        | UnifiedHypergraphEdgeKindV0::ForeignReference => "semanticReferencePreserving",
        _ => "semanticReferencePreserving",
    }
}

fn apply_demand_sliced_monotone_fact_propagation_transfer(
    transfer: &DemandSlicedMonotoneFactPropagationTransferFunctionV0,
    value: &AbstractClassValueV0,
) -> AbstractClassValueV0 {
    match transfer.edge_kind {
        UnifiedHypergraphEdgeKindV0::ComposesLocal
        | UnifiedHypergraphEdgeKindV0::ComposesGlobal
        | UnifiedHypergraphEdgeKindV0::ComposesExternal => {
            widen_class_value_with_composed_head(value, &transfer.head_node_id)
        }
        UnifiedHypergraphEdgeKindV0::Value
        | UnifiedHypergraphEdgeKindV0::Icss
        | UnifiedHypergraphEdgeKindV0::SassUse
        | UnifiedHypergraphEdgeKindV0::SassForward
        | UnifiedHypergraphEdgeKindV0::SassImport
        | UnifiedHypergraphEdgeKindV0::LessImport
        | UnifiedHypergraphEdgeKindV0::LessModuleGraphClosure
        | UnifiedHypergraphEdgeKindV0::ForeignReference => value.clone(),
        _ => value.clone(),
    }
}

fn widen_class_value_with_composed_head(
    value: &AbstractClassValueV0,
    head_node_id: &str,
) -> AbstractClassValueV0 {
    let head_token = class_token_from_node_id(head_node_id);
    match value {
        AbstractClassValueV0::Bottom | AbstractClassValueV0::Top { .. } => value.clone(),
        AbstractClassValueV0::Exact { value } => finite_class_set([value.clone(), head_token]),
        AbstractClassValueV0::FiniteSet { values } => {
            let mut widened = values.clone();
            widened.push(head_token);
            finite_class_set(widened)
        }
        _ => value.clone(),
    }
}

fn finite_class_set(values: impl IntoIterator<Item = String>) -> AbstractClassValueV0 {
    let mut values = values.into_iter().collect::<Vec<_>>();
    values.sort();
    values.dedup();
    AbstractClassValueV0::FiniteSet { values }
}

fn class_token_from_node_id(node_id: &str) -> String {
    node_id
        .rsplit(['/', '#', '.', ':', '|'])
        .find(|segment| !segment.is_empty())
        .unwrap_or(node_id)
        .to_string()
}

fn demand_sliced_monotone_fact_propagation_fact_v0(
    node_id: String,
    value: AbstractClassValueV0,
    provenance: Vec<String>,
) -> DemandSlicedMonotoneFactPropagationFactV0 {
    let key = fact_key(&node_id, &value);
    DemandSlicedMonotoneFactPropagationFactV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.fact",
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
        fact_id: format!("fact:{:016x}", stable_hash(std::slice::from_ref(&key))),
        node_id,
        value,
        provenance,
    }
}

fn fact_keys(facts: &[DemandSlicedMonotoneFactPropagationFactV0]) -> Vec<String> {
    facts
        .iter()
        .map(|fact| fact_key(&fact.node_id, &fact.value))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn project_fact_keys_to_nodes(fact_keys: &[String], node_ids: &[String]) -> Vec<String> {
    let node_ids = node_ids.iter().map(String::as_str).collect::<BTreeSet<_>>();
    fact_keys
        .iter()
        .filter(|key| {
            key.rsplit_once('|')
                .is_some_and(|(node_id, _value)| node_ids.contains(node_id))
        })
        .cloned()
        .collect()
}

fn fact_key(node_id: &str, value: &AbstractClassValueV0) -> String {
    format!("{node_id}|{}", abstract_class_value_key(value))
}

fn abstract_class_value_key(value: &AbstractClassValueV0) -> String {
    match value {
        AbstractClassValueV0::Bottom => "bottom".to_string(),
        AbstractClassValueV0::Exact { value } => format!("exact:{value}"),
        AbstractClassValueV0::FiniteSet { values } => {
            let mut values = values.clone();
            values.sort();
            format!("finiteSet:{}", values.join(","))
        }
        AbstractClassValueV0::Automaton { automaton, .. } => automaton_key(automaton),
        AbstractClassValueV0::Prefix { prefix, .. } => format!("prefix:{prefix}"),
        AbstractClassValueV0::Suffix { suffix, .. } => format!("suffix:{suffix}"),
        AbstractClassValueV0::PrefixSuffix {
            prefix,
            suffix,
            min_length,
            ..
        } => format!("prefixSuffix:{prefix}:{suffix}:{min_length}"),
        AbstractClassValueV0::CharInclusion {
            must_chars,
            may_chars,
            may_include_other_chars,
            ..
        } => format!("charInclusion:{must_chars}:{may_chars}:{may_include_other_chars}"),
        AbstractClassValueV0::Composite {
            prefix,
            suffix,
            min_length,
            must_chars,
            may_chars,
            may_include_other_chars,
            ..
        } => format!(
            "composite:{}:{}:{}:{must_chars}:{may_chars}:{may_include_other_chars}",
            prefix.as_deref().unwrap_or("-"),
            suffix.as_deref().unwrap_or("-"),
            min_length
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".to_string())
        ),
        AbstractClassValueV0::Top { provenance } => {
            automaton_preconstruction_cutoff_provenance_key(*provenance).map_or_else(
                || "top".to_string(),
                |provenance| format!("top:{provenance}"),
            )
        }
    }
}

fn automaton_preconstruction_cutoff_provenance_key(
    provenance: Option<omena_abstract_value::AbstractClassValueProvenanceV0>,
) -> Option<&'static str> {
    use omena_abstract_value::AbstractClassValueProvenanceV0 as Provenance;

    match provenance {
        Some(Provenance::AutomatonLanguageCardinalityLimit) => {
            Some("automatonLanguageCardinalityLimit")
        }
        Some(Provenance::AutomatonMaterializedByteLimit) => Some("automatonMaterializedByteLimit"),
        _ => None,
    }
}

fn stable_hash(parts: &[String]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn polylog_query_bound(node_count: usize) -> usize {
    let log2_ceil = usize::BITS as usize - node_count.max(1).leading_zeros() as usize;
    log2_ceil.saturating_mul(log2_ceil).max(1)
}

fn demand_sliced_monotone_fact_propagation_node_ids_for_path(
    target_style_path: &str,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> Vec<String> {
    hyperedges
        .iter()
        .flat_map(|edge| {
            edge.tail_node_ids
                .iter()
                .chain(std::iter::once(&edge.head_node_id))
        })
        .filter(|node_id| {
            demand_sliced_monotone_fact_propagation_node_path(node_id) == Some(target_style_path)
        })
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn demand_sliced_monotone_fact_propagation_node_path(node_id: &str) -> Option<&str> {
    let mut parts = node_id.splitn(3, '|');
    let _kind = parts.next()?;
    parts.next()
}

fn demand_sliced_monotone_fact_propagation_node_adjacency(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> BTreeMap<String, BTreeSet<String>> {
    let mut adjacency = BTreeMap::<String, BTreeSet<String>>::new();
    for edge in hyperedges {
        adjacency.entry(edge.head_node_id.clone()).or_default();
        for tail in &edge.tail_node_ids {
            adjacency
                .entry(tail.clone())
                .or_default()
                .insert(edge.head_node_id.clone());
        }
    }
    adjacency
}

fn demand_sliced_monotone_fact_propagation_reverse_adjacency(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> BTreeMap<String, BTreeSet<String>> {
    let mut reverse = BTreeMap::<String, BTreeSet<String>>::new();
    for edge in hyperedges {
        reverse.entry(edge.head_node_id.clone()).or_default();
        for tail in &edge.tail_node_ids {
            reverse
                .entry(edge.head_node_id.clone())
                .or_default()
                .insert(tail.clone());
            reverse.entry(tail.clone()).or_default();
        }
    }
    reverse
}

fn reachability_incidence_signatures(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> BTreeMap<String, BTreeSet<String>> {
    let mut signatures = BTreeMap::<String, BTreeSet<String>>::new();
    for edge in hyperedges {
        signatures.entry(edge.head_node_id.clone()).or_default();
        for tail in &edge.tail_node_ids {
            signatures.entry(tail.clone()).or_default().insert(format!(
                "out:{}:{}:{}",
                edge.edge_kind.as_wire_label(),
                edge.hyperedge_id,
                edge.head_node_id
            ));
            signatures
                .entry(edge.head_node_id.clone())
                .or_default()
                .insert(format!(
                    "in:{}:{}:{}",
                    edge.edge_kind.as_wire_label(),
                    edge.hyperedge_id,
                    tail
                ));
        }
    }
    signatures
}

fn reachable_node_ids_with_work(
    start_node_id: &str,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> (Vec<String>, usize) {
    let adjacency = demand_sliced_monotone_fact_propagation_node_adjacency(hyperedges);
    let mut seen = BTreeSet::new();
    let mut pending = VecDeque::from([start_node_id.to_string()]);
    let mut node_visit_count = 0usize;
    while let Some(current) = pending.pop_front() {
        node_visit_count = node_visit_count.saturating_add(1);
        for target in adjacency.get(current.as_str()).into_iter().flatten() {
            if seen.insert(target.clone()) {
                pending.push_back(target.clone());
            }
        }
    }
    (seen.into_iter().collect(), node_visit_count)
}

fn exact_reachable_node_ids(
    start_node_id: &str,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> Vec<String> {
    // Build this crate's OWN adjacency (its node space), but share the single reachability BFS
    // loop owned by omena-cross-file-summary (SLICE-1.5; the duplicate loop is removed here).
    collect_reachable_node_ids(
        start_node_id,
        &demand_sliced_monotone_fact_propagation_node_adjacency(hyperedges),
    )
}

fn previous_reachable_node_ids_for_start(
    previous_cache: Option<&[DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0]>,
    start_node_id: &str,
) -> BTreeSet<String> {
    previous_cache
        .into_iter()
        .flatten()
        .filter(|entry| entry.start_node_id == start_node_id)
        .flat_map(|entry| entry.reachable_node_ids.iter().cloned())
        .collect()
}

pub fn demand_sliced_monotone_fact_propagation_reachability_delta_v0(
    start_node_id: impl Into<String>,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
    previous_reachable: impl IntoIterator<Item = String>,
) -> ReachabilityDeltaComputationV0 {
    incremental_reachable_node_ids_with_wire_v0(
        start_node_id,
        hyperedges,
        events,
        previous_reachable,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
    )
}

#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_reachability_delta_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(deprecated)]
pub fn incremental_reachable_node_ids_zset(
    start_node_id: impl Into<String>,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[StreamingIfdsEventInputV0],
    previous_reachable: impl IntoIterator<Item = String>,
) -> ReachabilityDeltaComputationV0 {
    let canonical_events = events
        .iter()
        .cloned()
        .map(event_into_canonical_v0)
        .collect::<Vec<_>>();
    incremental_reachable_node_ids_with_wire_v0(
        start_node_id,
        hyperedges,
        canonical_events.as_slice(),
        previous_reachable,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
    )
}

fn incremental_reachable_node_ids_with_wire_v0(
    start_node_id: impl Into<String>,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
    previous_reachable: impl IntoIterator<Item = String>,
    layer_marker: &'static str,
    feature_gate: &'static str,
) -> ReachabilityDeltaComputationV0 {
    let start_node_id = start_node_id.into();
    let adjacency = demand_sliced_monotone_fact_propagation_node_adjacency(hyperedges);
    let mut reachable = previous_reachable.into_iter().collect::<BTreeSet<_>>();
    let mut dirty_nodes = BTreeSet::<String>::new();
    let mut node_visit_count = 0usize;
    let mut removed_heads = BTreeSet::new();
    let mut inserted = BTreeSet::new();
    let mut needs_walk = false;
    // Events describe a transition to the supplied graph. They are not
    // successive graph snapshots. Never use a partially updated reachable
    // set as proof that a later event in this batch can be ignored.
    for event in events {
        dirty_nodes.insert(event.node_id.clone());
        use DemandSlicedMonotoneFactPropagationEventKindV0 as Kind;
        match &event.event_kind {
            Kind::EdgeInsert { from, to, .. } => {
                dirty_nodes.extend([from.clone(), to.clone()]);
                inserted.insert((from, to));
            }
            Kind::EdgeDelete { from, to, .. } => {
                dirty_nodes.extend([from.clone(), to.clone()]);
                removed_heads.insert(to.clone());
            }
            Kind::NodeDelete { id } | Kind::NodeInsert { id } => {
                dirty_nodes.insert(id.clone());
                // Incident edges of a removed node cannot be recovered
                // from final adjacency. A node event alone is insufficient.
                needs_walk = true;
            }
            Kind::BatchSynthesised { .. } => needs_walk = true,
            Kind::DigestChange { id } => {
                dirty_nodes.insert(id.clone());
            }
            Kind::RefinementContextChange { .. } => {}
        }
    }
    if needs_walk {
        dirty_nodes.append(&mut reachable);
        node_visit_count = 1;
        for head in adjacency.get(&start_node_id).into_iter().flatten() {
            add_reachable_closure(
                head,
                &adjacency,
                &mut reachable,
                &mut dirty_nodes,
                &mut node_visit_count,
            );
        }
    } else {
        if !removed_heads.is_empty() {
            let reverse = demand_sliced_monotone_fact_propagation_reverse_adjacency(hyperedges);
            let mut affected = BTreeSet::new();
            let mut queue = VecDeque::from_iter(removed_heads);
            while let Some(id) = queue.pop_front() {
                node_visit_count = node_visit_count.saturating_add(1);
                if !reachable.remove(&id) {
                    continue;
                }
                dirty_nodes.insert(id.clone());
                queue.extend(adjacency.get(&id).into_iter().flatten().cloned());
                affected.insert(id);
            }
            // Restore only from outside the over-deleted region. Internal
            // back edges alone are never evidence of a path from the root.
            // The root itself is a result only for a nonempty return path.
            let frontier = affected
                .into_iter()
                .filter(|id| {
                    reverse
                        .get(id)
                        .into_iter()
                        .flatten()
                        .any(|from| from == &start_node_id || reachable.contains(from))
                })
                .collect::<Vec<_>>();
            for id in frontier {
                add_reachable_closure(
                    &id,
                    &adjacency,
                    &mut reachable,
                    &mut dirty_nodes,
                    &mut node_visit_count,
                );
            }
        }
        for (from, to) in inserted {
            if (from == &start_node_id || reachable.contains(from))
                && adjacency.get(from).is_some_and(|edges| edges.contains(to))
            {
                add_reachable_closure(
                    to,
                    &adjacency,
                    &mut reachable,
                    &mut dirty_nodes,
                    &mut node_visit_count,
                );
            }
        }
    }

    ReachabilityDeltaComputationV0 {
        schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
        product: "omena-streaming-ifds.reachability-delta",
        layer_marker,
        feature_gate,
        start_node_id,
        reachable_node_ids: reachable.into_iter().collect(),
        dirty_node_ids: dirty_nodes.into_iter().collect(),
        node_visit_count,
    }
}

fn add_reachable_closure(
    root: &str,
    adjacency: &BTreeMap<String, BTreeSet<String>>,
    reachable: &mut BTreeSet<String>,
    dirty_nodes: &mut BTreeSet<String>,
    node_visit_count: &mut usize,
) {
    let mut pending = VecDeque::from([root.to_string()]);
    while let Some(current) = pending.pop_front() {
        *node_visit_count = (*node_visit_count).saturating_add(1);
        dirty_nodes.insert(current.clone());
        if !reachable.insert(current.clone()) {
            continue;
        }
        for target in adjacency.get(current.as_str()).into_iter().flatten() {
            pending.push_back(target.clone());
        }
    }
}

macro_rules! build_shallow_compatibility_wire_v0 {
    ($legacy:ident, $value:ident { $($field:ident),+ $(,)? }) => {
        $legacy {
            schema_version: $value.schema_version,
            product: $value.product,
            layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
            feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
            $($field: $value.$field),+
        }
    };
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn update_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationUpdateV0,
) -> StreamingIFDSUpdateV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSUpdateV0,
        value {
            update_id,
            revision,
            previous_revision,
            changed_node_ids,
            refinement_context_digest,
            refinement_context_changed,
            delta,
            epsilon
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn witness_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationExactBfsConnectivityWitnessV0,
) -> PolylogConnectivityWitnessV0 {
    build_shallow_compatibility_wire_v0!(
        PolylogConnectivityWitnessV0,
        value {
            start_node_id,
            reachable_node_ids,
            polylog_query_bound,
            connectivity_algorithm,
            polylog_bound_scope,
            exact_default,
            wire_compatible_with_batch_oracle
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn fact_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationFactV0,
) -> StreamingIFDSFactV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSFactV0,
        value {
            fact_id,
            node_id,
            value,
            provenance
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn transfer_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationTransferFunctionV0,
) -> StreamingIFDSTransferFunctionV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSTransferFunctionV0,
        value {
            hyperedge_id,
            edge_kind,
            tail_node_ids,
            head_node_id,
            transfer_kind
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn demand_report_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationDemandReportV0,
) -> StreamingIFDSDemandReportV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSDemandReportV0,
        value {
            start_node_ids,
            target_node_ids,
            projection_node_ids,
            fact_keys,
            transfer_visit_count,
            slice_scc_count,
            strict_subset_of_forward_reachable_nodes
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn route_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationRouteDecisionV0,
) -> StreamingIFDSRouteDecisionV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSRouteDecisionV0,
        value {
            request_scope,
            fact_key_engine,
            relocation_gate_green
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn demand_eager_report_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationDemandEagerEquivalenceReportV0,
) -> StreamingIFDSDemandEagerEquivalenceReportV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSDemandEagerEquivalenceReportV0,
        value {
            comparison_kind,
            demand_fact_key_count,
            eager_fact_key_count,
            demand_fact_key_sha256,
            eager_fact_key_sha256,
            equivalent
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn settle_equal_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationSettleEqualReportV0,
) -> StreamingIFDSSettleEqualReportV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSSettleEqualReportV0,
        value {
            requested_settle_count,
            equal_settle_count,
            divergence_count,
            all_settles_equal
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn settle_revision_report_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationSettleSoakRevisionReportV0,
) -> StreamingIFDSSettleSoakRevisionReportV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSSettleSoakRevisionReportV0,
        value {
            revision_id,
            content_digest,
            demand_fact_count,
            projected_batch_fact_count,
            equal,
            has_in_scc_edge_removal
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn cross_file_report_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0,
) -> StreamingIFDSCrossFileReachabilityReportV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIFDSCrossFileReachabilityReportV0,
        value {
            target_style_path,
            start_node_count,
            reachable_foreign_path_count,
            reachable_foreign_paths,
            analysis_report_count,
            exact_reachability_selected,
            exact_default
        }
    )
}

#[cfg(feature = "with-frame-rule")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn frame_policy_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationFrameRuleBridgePolicyV0,
) -> StreamingIfdsFrameRuleBridgePolicyV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIfdsFrameRuleBridgePolicyV0,
        value {
            coarse_policy,
            fine_policy,
            activation
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn solver_policy_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationSolverHygienePolicyV0,
) -> StreamingIfdsSolverHygienePolicyV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIfdsSolverHygienePolicyV0,
        value {
            summary_cache_feedback_policy,
            non_product_cache_feedback_scope,
            cache_feedback_activation,
            reference_edge_value_policy,
            concrete_value_owner,
            deferred_value_flow_candidates
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn latency_budget_into_compatibility_wire_v0(
    value: DemandSlicedMonotoneFactPropagationLatencyBudgetV0,
) -> StreamingIfdsLatencyBudgetV0 {
    build_shallow_compatibility_wire_v0!(
        StreamingIfdsLatencyBudgetV0,
        value {
            baseline_p95_ms,
            optimizing_p95_ms,
            batch_p95_ms
        }
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn event_kind_into_legacy_v0(
    event_kind: DemandSlicedMonotoneFactPropagationEventKindV0,
) -> StreamingIFDSEventKindV0 {
    match event_kind {
        DemandSlicedMonotoneFactPropagationEventKindV0::EdgeInsert {
            from,
            to,
            edge_kind,
        } => StreamingIFDSEventKindV0::EdgeInsert {
            from,
            to,
            edge_kind,
        },
        DemandSlicedMonotoneFactPropagationEventKindV0::EdgeDelete {
            from,
            to,
            edge_kind,
        } => StreamingIFDSEventKindV0::EdgeDelete {
            from,
            to,
            edge_kind,
        },
        DemandSlicedMonotoneFactPropagationEventKindV0::NodeInsert { id } => {
            StreamingIFDSEventKindV0::NodeInsert { id }
        }
        DemandSlicedMonotoneFactPropagationEventKindV0::NodeDelete { id } => {
            StreamingIFDSEventKindV0::NodeDelete { id }
        }
        DemandSlicedMonotoneFactPropagationEventKindV0::DigestChange { id } => {
            StreamingIFDSEventKindV0::DigestChange { id }
        }
        DemandSlicedMonotoneFactPropagationEventKindV0::BatchSynthesised {
            event_count,
            original_event_kinds,
        } => StreamingIFDSEventKindV0::BatchSynthesised {
            event_count,
            original_event_kinds,
        },
        DemandSlicedMonotoneFactPropagationEventKindV0::RefinementContextChange {
            context_digest_before,
            context_digest_after,
            invalidated_supergraph_node_ids,
        } => StreamingIFDSEventKindV0::RefinementContextChange {
            context_digest_before,
            context_digest_after,
            invalidated_supergraph_node_ids,
        },
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn event_kind_into_canonical_v0(
    event_kind: StreamingIFDSEventKindV0,
) -> DemandSlicedMonotoneFactPropagationEventKindV0 {
    match event_kind {
        StreamingIFDSEventKindV0::EdgeInsert {
            from,
            to,
            edge_kind,
        } => DemandSlicedMonotoneFactPropagationEventKindV0::EdgeInsert {
            from,
            to,
            edge_kind,
        },
        StreamingIFDSEventKindV0::EdgeDelete {
            from,
            to,
            edge_kind,
        } => DemandSlicedMonotoneFactPropagationEventKindV0::EdgeDelete {
            from,
            to,
            edge_kind,
        },
        StreamingIFDSEventKindV0::NodeInsert { id } => {
            DemandSlicedMonotoneFactPropagationEventKindV0::NodeInsert { id }
        }
        StreamingIFDSEventKindV0::NodeDelete { id } => {
            DemandSlicedMonotoneFactPropagationEventKindV0::NodeDelete { id }
        }
        StreamingIFDSEventKindV0::DigestChange { id } => {
            DemandSlicedMonotoneFactPropagationEventKindV0::DigestChange { id }
        }
        StreamingIFDSEventKindV0::BatchSynthesised {
            event_count,
            original_event_kinds,
        } => DemandSlicedMonotoneFactPropagationEventKindV0::BatchSynthesised {
            event_count,
            original_event_kinds,
        },
        StreamingIFDSEventKindV0::RefinementContextChange {
            context_digest_before,
            context_digest_after,
            invalidated_supergraph_node_ids,
        } => DemandSlicedMonotoneFactPropagationEventKindV0::RefinementContextChange {
            context_digest_before,
            context_digest_after,
            invalidated_supergraph_node_ids,
        },
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn event_into_compatibility_wire_v0(
    event: DemandSlicedMonotoneFactPropagationEventInputV0,
) -> StreamingIfdsEventInputV0 {
    StreamingIfdsEventInputV0 {
        schema_version: event.schema_version,
        product: event.product,
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
        event_id: event.event_id,
        revision: event.revision,
        event_kind: event_kind_into_legacy_v0(event.event_kind),
        node_id: event.node_id,
        value: event.value,
        refinement_context_digest: event.refinement_context_digest,
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn event_into_canonical_v0(
    event: StreamingIfdsEventInputV0,
) -> DemandSlicedMonotoneFactPropagationEventInputV0 {
    DemandSlicedMonotoneFactPropagationEventInputV0 {
        schema_version: event.schema_version,
        product: event.product,
        layer_marker: event.layer_marker,
        feature_gate: event.feature_gate,
        event_id: event.event_id,
        revision: event.revision,
        event_kind: event_kind_into_canonical_v0(event.event_kind),
        node_id: event.node_id,
        value: event.value,
        refinement_context_digest: event.refinement_context_digest,
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn fact_into_canonical_v0(fact: StreamingIFDSFactV0) -> DemandSlicedMonotoneFactPropagationFactV0 {
    DemandSlicedMonotoneFactPropagationFactV0 {
        schema_version: fact.schema_version,
        product: fact.product,
        layer_marker: fact.layer_marker,
        feature_gate: fact.feature_gate,
        fact_id: fact.fact_id,
        node_id: fact.node_id,
        value: fact.value,
        provenance: fact.provenance,
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn summary_cache_into_compatibility_wire_v0(
    entry: DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0,
) -> StreamingIFDSSummaryCacheEntryV0 {
    StreamingIFDSSummaryCacheEntryV0 {
        schema_version: entry.schema_version,
        product: entry.product,
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
        start_node_id: entry.start_node_id,
        reachable_node_ids: entry.reachable_node_ids,
        fact_keys: entry.fact_keys,
        facts: entry
            .facts
            .into_iter()
            .map(fact_into_compatibility_wire_v0)
            .collect(),
        summary_hash: entry.summary_hash,
        reused_from_previous: entry.reused_from_previous,
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn summary_cache_into_canonical_v0(
    entry: StreamingIFDSSummaryCacheEntryV0,
) -> DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0 {
    DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0 {
        schema_version: entry.schema_version,
        product: entry.product,
        layer_marker: entry.layer_marker,
        feature_gate: entry.feature_gate,
        start_node_id: entry.start_node_id,
        reachable_node_ids: entry.reachable_node_ids,
        fact_keys: entry.fact_keys,
        facts: entry
            .facts
            .into_iter()
            .map(fact_into_canonical_v0)
            .collect(),
        summary_hash: entry.summary_hash,
        reused_from_previous: entry.reused_from_previous,
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn analysis_report_into_compatibility_wire_v0(
    report: DemandSlicedMonotoneFactPropagationAnalysisReportV0,
) -> StreamingIFDSAnalysisReportV0 {
    StreamingIFDSAnalysisReportV0 {
        schema_version: report.schema_version,
        product: report.product,
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
        update: update_into_compatibility_wire_v0(report.update),
        witness: witness_into_compatibility_wire_v0(report.witness),
        event_count: report.event_count,
        input_fact_count: report.input_fact_count,
        output_fact_count: report.output_fact_count,
        dirty_fact_count: report.dirty_fact_count,
        reused_fact_count: report.reused_fact_count,
        transfer_function_count: report.transfer_function_count,
        fallback_causes: report
            .fallback_causes
            .into_iter()
            .map(|cause| match cause {
                DemandSlicedMonotoneFactPropagationFallbackCauseV0::ReachabilityMismatch => {
                    StreamingIFDSFallbackCauseV0::ReachabilityMismatch
                }
                DemandSlicedMonotoneFactPropagationFallbackCauseV0::FactMismatch => {
                    StreamingIFDSFallbackCauseV0::FactMismatch
                }
            })
            .collect(),
        incremental_precision_parity_with_batch: report.incremental_precision_parity_with_batch,
        reachability_parity_with_batch: report.reachability_parity_with_batch,
        reachability_delta_used: report.reachability_delta_used,
        reachability_dirty_node_count: report.reachability_dirty_node_count,
        reachability_work_node_visits: report.reachability_work_node_visits,
        batch_reachability_work_node_visits: report.batch_reachability_work_node_visits,
        output_facts: report
            .output_facts
            .into_iter()
            .map(fact_into_compatibility_wire_v0)
            .collect(),
        incremental_facts_for_diagnosis: report
            .incremental_facts_for_diagnosis
            .into_iter()
            .map(fact_into_compatibility_wire_v0)
            .collect(),
        summary_cache: report
            .summary_cache
            .into_iter()
            .map(summary_cache_into_compatibility_wire_v0)
            .collect(),
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn settle_revision_into_compatibility_wire_v0(
    revision: DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0,
) -> StreamingIFDSSettleSoakRevisionInputV0 {
    StreamingIFDSSettleSoakRevisionInputV0 {
        revision_id: revision.revision_id,
        start_node_ids: revision.start_node_ids,
        target_node_ids: revision.target_node_ids,
        hyperedges: revision.hyperedges,
        events: revision
            .events
            .into_iter()
            .map(event_into_compatibility_wire_v0)
            .collect(),
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn settle_revision_into_canonical_v0(
    revision: StreamingIFDSSettleSoakRevisionInputV0,
) -> DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0 {
    DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0 {
        revision_id: revision.revision_id,
        start_node_ids: revision.start_node_ids,
        target_node_ids: revision.target_node_ids,
        hyperedges: revision.hyperedges,
        events: revision
            .events
            .into_iter()
            .map(event_into_canonical_v0)
            .collect(),
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn settle_report_into_compatibility_wire_v0(
    report: DemandSlicedMonotoneFactPropagationSettleSoakReportV0,
) -> StreamingIFDSSettleSoakReportV0 {
    StreamingIFDSSettleSoakReportV0 {
        schema_version: report.schema_version,
        product: report.product,
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
        requested_revision_count: report.requested_revision_count,
        min_revision_count: report.min_revision_count,
        distinct_revision_count: report.distinct_revision_count,
        consecutive_equal_count: report.consecutive_equal_count,
        divergence_count: report.divergence_count,
        all_revisions_equal: report.all_revisions_equal,
        has_in_scc_edge_removal: report.has_in_scc_edge_removal,
        revisions: report
            .revisions
            .into_iter()
            .map(settle_revision_report_into_compatibility_wire_v0)
            .collect(),
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn settle_report_into_canonical_v0(
    report: StreamingIFDSSettleSoakReportV0,
) -> DemandSlicedMonotoneFactPropagationSettleSoakReportV0 {
    DemandSlicedMonotoneFactPropagationSettleSoakReportV0 {
        schema_version: report.schema_version,
        product: report.product,
        layer_marker: report.layer_marker,
        feature_gate: report.feature_gate,
        requested_revision_count: report.requested_revision_count,
        min_revision_count: report.min_revision_count,
        distinct_revision_count: report.distinct_revision_count,
        consecutive_equal_count: report.consecutive_equal_count,
        divergence_count: report.divergence_count,
        all_revisions_equal: report.all_revisions_equal,
        has_in_scc_edge_removal: report.has_in_scc_edge_removal,
        revisions: report
            .revisions
            .into_iter()
            .map(
                |revision| DemandSlicedMonotoneFactPropagationSettleSoakRevisionReportV0 {
                    schema_version: revision.schema_version,
                    product: revision.product,
                    layer_marker: revision.layer_marker,
                    feature_gate: revision.feature_gate,
                    revision_id: revision.revision_id,
                    content_digest: revision.content_digest,
                    demand_fact_count: revision.demand_fact_count,
                    projected_batch_fact_count: revision.projected_batch_fact_count,
                    equal: revision.equal,
                    has_in_scc_edge_removal: revision.has_in_scc_edge_removal,
                },
            )
            .collect(),
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn verdict_into_canonical_v0(
    verdict: StreamingIFDSGateArtifactVerdictV0,
) -> DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
    DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
        green: verdict.green,
        source_product: verdict.source_product,
        artifact_sha256: verdict.artifact_sha256,
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "compatibility conversion owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn readiness_report_into_compatibility_wire_v0(
    report: DemandSlicedMonotoneFactPropagationDemandReadinessReportV0,
) -> StreamingIFDSDemandReadinessReportV0 {
    let conjunct = |value: DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0| {
        StreamingIFDSGateArtifactConjunctV0 {
            green: value.green,
            source_product: value.source_product,
            artifact_sha256: value.artifact_sha256,
            refusal: value.refusal,
        }
    };
    StreamingIFDSDemandReadinessReportV0 {
        schema_version: report.schema_version,
        product: report.product,
        layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_LAYER_MARKER_V0,
        feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_COMPATIBILITY_FEATURE_GATE_V0,
        fact_key_gate_green: report.fact_key_gate_green,
        deletion_corpus_green: report.deletion_corpus_green,
        complexity_slope_green: report.complexity_slope_green,
        relocation_approval_green: report.relocation_approval_green,
        fact_key_gate: conjunct(report.fact_key_gate),
        deletion_corpus: conjunct(report.deletion_corpus),
        complexity_slope: conjunct(report.complexity_slope),
        relocation_approval: conjunct(report.relocation_approval),
        settle_all_equal: report.settle_all_equal,
        precondition_count: report.precondition_count,
        green_precondition_count: report.green_precondition_count,
        demand_primary_ready: report.demand_primary_ready,
    }
}

/// Pre-1.0 nominal compatibility surface.
/// Owner: `omena-streaming-ifds` maintainers. Every item below may be removed
/// only after 1.0, downstream migration, and an audited zero non-compat-use census.
#[deprecated(
    since = "0.4.0",
    note = "use DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub const STREAMING_IFDS_SCHEMA_VERSION_V0: &str = "0";

#[deprecated(
    since = "0.4.0",
    note = "use DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub const STREAMING_IFDS_BOUNDARY_ARTIFACT_PRODUCT_V0: &str = "omena-diff-test.boundary";

#[deprecated(
    since = "0.4.0",
    note = "use DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SLOPE_ARTIFACT_PRODUCT_V0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub const STREAMING_IFDS_SLOPE_ARTIFACT_PRODUCT_V0: &str =
    "omena-benchmarks.z5-perf-complexity-slope";

#[deprecated(
    since = "0.4.0",
    note = "use DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_RELOCATION_APPROVAL_PRODUCT_V0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub const STREAMING_IFDS_RELOCATION_APPROVAL_PRODUCT_V0: &str =
    "omena-streaming-ifds.relocation-gate";

#[deprecated(
    since = "0.4.0",
    note = "use DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_MIN_SETTLE_SOAK_REVISION_COUNT_V0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub const STREAMING_IFDS_MIN_SETTLE_SOAK_REVISION_COUNT_V0: usize = 4;

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationUpdateV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSUpdateV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub update_id: String,
    pub revision: u64,
    pub previous_revision: Option<u64>,
    pub changed_node_ids: Vec<String>,
    pub refinement_context_digest: Option<u64>,
    pub refinement_context_changed: bool,
    pub delta: u8,
    pub epsilon: u8,
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationEventInputV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIfdsEventInputV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub event_id: String,
    pub revision: u64,
    pub event_kind: StreamingIFDSEventKindV0,
    pub node_id: String,
    pub value: AbstractClassValueV0,
    pub refinement_context_digest: Option<u64>,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationEventKindV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StreamingIFDSEventKindV0 {
    EdgeInsert {
        from: String,
        to: String,
        edge_kind: &'static str,
    },
    EdgeDelete {
        from: String,
        to: String,
        edge_kind: &'static str,
    },
    NodeInsert {
        id: String,
    },
    NodeDelete {
        id: String,
    },
    DigestChange {
        id: String,
    },
    BatchSynthesised {
        event_count: usize,
        original_event_kinds: Vec<&'static str>,
    },
    RefinementContextChange {
        context_digest_before: u64,
        context_digest_after: u64,
        invalidated_supergraph_node_ids: Vec<String>,
    },
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationFactV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSFactV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub fact_id: String,
    pub node_id: String,
    pub value: AbstractClassValueV0,
    pub provenance: Vec<String>,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationTransferFunctionV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSTransferFunctionV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub hyperedge_id: String,
    pub edge_kind: UnifiedHypergraphEdgeKindV0,
    pub tail_node_ids: Vec<String>,
    pub head_node_id: String,
    pub transfer_kind: &'static str,
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationSummaryCacheEntryV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSSummaryCacheEntryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub start_node_id: String,
    pub reachable_node_ids: Vec<String>,
    pub fact_keys: Vec<String>,
    pub facts: Vec<StreamingIFDSFactV0>,
    pub summary_hash: String,
    pub reused_from_previous: bool,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationFallbackCauseV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamingIFDSFallbackCauseV0 {
    ReachabilityMismatch,
    FactMismatch,
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationAnalysisReportV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSAnalysisReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub update: StreamingIFDSUpdateV0,
    pub witness: PolylogConnectivityWitnessV0,
    pub event_count: usize,
    pub input_fact_count: usize,
    pub output_fact_count: usize,
    pub dirty_fact_count: usize,
    pub reused_fact_count: usize,
    pub transfer_function_count: usize,
    pub fallback_causes: Vec<StreamingIFDSFallbackCauseV0>,
    pub incremental_precision_parity_with_batch: bool,
    pub reachability_parity_with_batch: bool,
    pub reachability_delta_used: bool,
    pub reachability_dirty_node_count: usize,
    pub reachability_work_node_visits: usize,
    pub batch_reachability_work_node_visits: usize,
    pub output_facts: Vec<StreamingIFDSFactV0>,
    pub incremental_facts_for_diagnosis: Vec<StreamingIFDSFactV0>,
    pub summary_cache: Vec<StreamingIFDSSummaryCacheEntryV0>,
}

#[deprecated(
    since = "0.4.0",
    note = "compatibility alias owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(deprecated)]
type CompatibilityAnalysisReportV0 = StreamingIFDSAnalysisReportV0;

#[allow(deprecated)]
impl CompatibilityAnalysisReportV0 {
    #[deprecated(
        since = "0.4.0",
        note = "use DemandSlicedMonotoneFactPropagationAnalysisReportV0::fallback_applied_for; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
    )]
    pub fn fallback_applied_for(&self, cause: StreamingIFDSFallbackCauseV0) -> bool {
        self.fallback_causes.contains(&cause)
    }
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationDemandReportV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSDemandReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub start_node_ids: Vec<String>,
    pub target_node_ids: Vec<String>,
    pub projection_node_ids: Vec<String>,
    pub fact_keys: Vec<String>,
    pub transfer_visit_count: usize,
    pub slice_scc_count: usize,
    pub strict_subset_of_forward_reachable_nodes: bool,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationRouteDecisionV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSRouteDecisionV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub request_scope: &'static str,
    pub fact_key_engine: &'static str,
    pub relocation_gate_green: bool,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationDemandEagerEquivalenceReportV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSDemandEagerEquivalenceReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub comparison_kind: &'static str,
    pub demand_fact_key_count: usize,
    pub eager_fact_key_count: usize,
    pub demand_fact_key_sha256: String,
    pub eager_fact_key_sha256: String,
    pub equivalent: bool,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationSettleEqualReportV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSSettleEqualReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub requested_settle_count: usize,
    pub equal_settle_count: usize,
    pub divergence_count: usize,
    pub all_settles_equal: bool,
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationSettleSoakRevisionInputV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamingIFDSSettleSoakRevisionInputV0 {
    pub revision_id: String,
    pub start_node_ids: Vec<String>,
    pub target_node_ids: Vec<String>,
    pub hyperedges: Vec<UnifiedHypergraphHyperedgeV0>,
    pub events: Vec<StreamingIfdsEventInputV0>,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationSettleSoakRevisionReportV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSSettleSoakRevisionReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub revision_id: String,
    pub content_digest: String,
    pub demand_fact_count: usize,
    pub projected_batch_fact_count: usize,
    pub equal: bool,
    pub has_in_scc_edge_removal: bool,
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationSettleSoakReportV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSSettleSoakReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub requested_revision_count: usize,
    pub min_revision_count: usize,
    pub distinct_revision_count: usize,
    pub consecutive_equal_count: usize,
    pub divergence_count: usize,
    pub all_revisions_equal: bool,
    pub has_in_scc_edge_removal: bool,
    pub revisions: Vec<StreamingIFDSSettleSoakRevisionReportV0>,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSGateArtifactVerdictV0 {
    pub green: bool,
    pub source_product: String,
    pub artifact_sha256: String,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationGateArtifactConjunctV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSGateArtifactConjunctV0 {
    pub green: bool,
    pub source_product: String,
    pub artifact_sha256: String,
    pub refusal: Option<&'static str>,
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationDemandReadinessInputV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamingIFDSDemandReadinessInputV0 {
    pub fact_key_gate_verdict: StreamingIFDSGateArtifactVerdictV0,
    pub deletion_corpus_verdict: StreamingIFDSGateArtifactVerdictV0,
    pub complexity_slope_verdict: StreamingIFDSGateArtifactVerdictV0,
    pub relocation_approval_verdict: StreamingIFDSGateArtifactVerdictV0,
    pub settle_report: StreamingIFDSSettleSoakReportV0,
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationDemandReadinessReportV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSDemandReadinessReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub fact_key_gate_green: bool,
    pub deletion_corpus_green: bool,
    pub complexity_slope_green: bool,
    pub relocation_approval_green: bool,
    pub fact_key_gate: StreamingIFDSGateArtifactConjunctV0,
    pub deletion_corpus: StreamingIFDSGateArtifactConjunctV0,
    pub complexity_slope: StreamingIFDSGateArtifactConjunctV0,
    pub relocation_approval: StreamingIFDSGateArtifactConjunctV0,
    pub settle_all_equal: bool,
    pub precondition_count: usize,
    pub green_precondition_count: usize,
    pub demand_primary_ready: bool,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationCrossFileReachabilityReportV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIFDSCrossFileReachabilityReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub target_style_path: String,
    pub start_node_count: usize,
    pub reachable_foreign_path_count: usize,
    pub reachable_foreign_paths: Vec<String>,
    pub analysis_report_count: usize,
    pub exact_reachability_selected: bool,
    pub exact_default: bool,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationFrameRuleBridgePolicyV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIfdsFrameRuleBridgePolicyV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub coarse_policy: &'static str,
    pub fine_policy: &'static str,
    pub activation: &'static str,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationSolverHygienePolicyV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIfdsSolverHygienePolicyV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub summary_cache_feedback_policy: &'static str,
    pub non_product_cache_feedback_scope: &'static str,
    pub cache_feedback_activation: &'static str,
    pub reference_edge_value_policy: &'static str,
    pub concrete_value_owner: &'static str,
    pub deferred_value_flow_candidates: Vec<&'static str>,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationLatencyBudgetV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingIfdsLatencyBudgetV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub layer_marker: &'static str,
    pub feature_gate: &'static str,
    pub baseline_p95_ms: u64,
    pub optimizing_p95_ms: u64,
    pub batch_p95_ms: u64,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationReachabilityCondensationV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone)]
pub struct StreamingIfdsReachabilityCondensationV0 {
    inner: DemandSlicedMonotoneFactPropagationReachabilityCondensationV0,
}

#[deprecated(
    since = "0.4.0",
    note = "use DemandSlicedMonotoneFactPropagationDemandIndexV0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[derive(Debug, Clone)]
pub struct StreamingIFDSDemandIndexV0 {
    inner: DemandSlicedMonotoneFactPropagationDemandIndexV0,
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_update_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_update_v0(
    update_id: impl Into<String>,
    changed_node_ids: Vec<String>,
    refinement_context_digest: Option<u64>,
) -> StreamingIFDSUpdateV0 {
    update_into_compatibility_wire_v0(demand_sliced_monotone_fact_propagation_update_v0(
        update_id,
        changed_node_ids,
        refinement_context_digest,
    ))
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_event_input_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_event_input_v0(
    event_id: impl Into<String>,
    revision: u64,
    node_id: impl Into<String>,
    value: AbstractClassValueV0,
    refinement_context_digest: Option<u64>,
) -> StreamingIfdsEventInputV0 {
    event_into_compatibility_wire_v0(demand_sliced_monotone_fact_propagation_event_input_v0(
        event_id,
        revision,
        node_id,
        value,
        refinement_context_digest,
    ))
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_refinement_revision_bump_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_refinement_revision_bump_v0(
    update_id: impl Into<String>,
    previous_revision: u64,
    revision: u64,
    refinement_context_digest: u64,
) -> StreamingIFDSUpdateV0 {
    update_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_refinement_revision_bump_v0(
            update_id,
            previous_revision,
            revision,
            refinement_context_digest,
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_structural_projection_node_ids_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_structural_projection_node_ids_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> Vec<String> {
    demand_sliced_monotone_fact_propagation_structural_projection_node_ids_v0(
        start_node_ids,
        target_node_ids,
        hyperedges,
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_reachability_condensation_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_reachability_condensation_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> StreamingIfdsReachabilityCondensationV0 {
    StreamingIfdsReachabilityCondensationV0 {
        inner: demand_sliced_monotone_fact_propagation_reachability_condensation_v0(hyperedges),
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_demand_index_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_demand_index_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> StreamingIFDSDemandIndexV0 {
    StreamingIFDSDemandIndexV0 {
        inner: demand_sliced_monotone_fact_propagation_demand_index_v0(hyperedges),
    }
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_fact_key_route_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_fact_key_route_v0(
    target_node_ids: &[String],
) -> StreamingIFDSRouteDecisionV0 {
    route_into_compatibility_wire_v0(demand_sliced_monotone_fact_propagation_fact_key_route_v0(
        target_node_ids,
    ))
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_fact_key_route_with_gate_v0(
    target_node_ids: &[String],
    relocation_gate_green: bool,
) -> StreamingIFDSRouteDecisionV0 {
    route_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_impl_v0(
            target_node_ids,
            relocation_gate_green,
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_demand_eager_equivalence_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_demand_eager_equivalence_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[StreamingIfdsEventInputV0],
) -> StreamingIFDSDemandEagerEquivalenceReportV0 {
    let canonical_events = events
        .iter()
        .cloned()
        .map(event_into_canonical_v0)
        .collect::<Vec<_>>();
    demand_eager_report_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_demand_eager_equivalence_v0(
            start_node_ids,
            target_node_ids,
            hyperedges,
            canonical_events.as_slice(),
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use run_demand_sliced_monotone_fact_propagation_settle_equal_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn run_streaming_ifds_settle_equal_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[StreamingIfdsEventInputV0],
    requested_settle_count: usize,
) -> StreamingIFDSSettleEqualReportV0 {
    let canonical_events = events
        .iter()
        .cloned()
        .map(event_into_canonical_v0)
        .collect::<Vec<_>>();
    settle_equal_into_compatibility_wire_v0(
        run_demand_sliced_monotone_fact_propagation_settle_equal_v0(
            start_node_ids,
            target_node_ids,
            hyperedges,
            canonical_events.as_slice(),
            requested_settle_count,
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_settle_soak_revision_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_settle_soak_revision_v0(
    revision_id: impl Into<String>,
    start_node_ids: Vec<String>,
    target_node_ids: Vec<String>,
    hyperedges: Vec<UnifiedHypergraphHyperedgeV0>,
    events: Vec<StreamingIfdsEventInputV0>,
) -> StreamingIFDSSettleSoakRevisionInputV0 {
    settle_revision_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_settle_soak_revision_v0(
            revision_id,
            start_node_ids,
            target_node_ids,
            hyperedges,
            events.into_iter().map(event_into_canonical_v0).collect(),
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_default_settle_soak_revisions_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_default_settle_soak_revisions_v0()
-> Vec<StreamingIFDSSettleSoakRevisionInputV0> {
    demand_sliced_monotone_fact_propagation_default_settle_soak_revisions_v0()
        .into_iter()
        .map(settle_revision_into_compatibility_wire_v0)
        .collect()
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use run_demand_sliced_monotone_fact_propagation_settle_soak_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn run_streaming_ifds_settle_soak_v0(
    revisions: &[StreamingIFDSSettleSoakRevisionInputV0],
) -> StreamingIFDSSettleSoakReportV0 {
    let canonical_revisions = revisions
        .iter()
        .cloned()
        .map(settle_revision_into_canonical_v0)
        .collect::<Vec<_>>();
    settle_report_into_compatibility_wire_v0(
        run_demand_sliced_monotone_fact_propagation_settle_soak_v0(canonical_revisions.as_slice()),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_demand_readiness_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_demand_readiness_v0(
    input: StreamingIFDSDemandReadinessInputV0,
) -> StreamingIFDSDemandReadinessReportV0 {
    readiness_report_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_demand_readiness_v0(
            DemandSlicedMonotoneFactPropagationDemandReadinessInputV0 {
                fact_key_gate_verdict: verdict_into_canonical_v0(input.fact_key_gate_verdict),
                deletion_corpus_verdict: verdict_into_canonical_v0(input.deletion_corpus_verdict),
                complexity_slope_verdict: verdict_into_canonical_v0(input.complexity_slope_verdict),
                relocation_approval_verdict: verdict_into_canonical_v0(
                    input.relocation_approval_verdict,
                ),
                settle_report: settle_report_into_canonical_v0(input.settle_report),
            },
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use run_demand_sliced_monotone_fact_propagation_demand_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn run_streaming_ifds_demand_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[StreamingIfdsEventInputV0],
) -> StreamingIFDSDemandReportV0 {
    let canonical_events = events
        .iter()
        .cloned()
        .map(event_into_canonical_v0)
        .collect::<Vec<_>>();
    demand_report_into_compatibility_wire_v0(run_demand_sliced_monotone_fact_propagation_demand_v0(
        start_node_ids,
        target_node_ids,
        hyperedges,
        canonical_events.as_slice(),
    ))
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use run_demand_sliced_monotone_fact_propagation_demand_with_index_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn run_streaming_ifds_demand_with_index_v0(
    start_node_ids: &[String],
    target_node_ids: &[String],
    index: &StreamingIFDSDemandIndexV0,
    events: &[StreamingIfdsEventInputV0],
) -> StreamingIFDSDemandReportV0 {
    let canonical_events = events
        .iter()
        .cloned()
        .map(event_into_canonical_v0)
        .collect::<Vec<_>>();
    demand_report_into_compatibility_wire_v0(
        run_demand_sliced_monotone_fact_propagation_demand_with_index_v0(
            start_node_ids,
            target_node_ids,
            &index.inner,
            canonical_events.as_slice(),
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use run_demand_sliced_monotone_fact_propagation_exact_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn run_streaming_ifds_exact_v0<O>(
    update_id: impl Into<String>,
    start_node_id: impl Into<String>,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
    events: &[StreamingIfdsEventInputV0],
    oracle: &O,
    previous_cache: Option<&[StreamingIFDSSummaryCacheEntryV0]>,
) -> StreamingIFDSAnalysisReportV0
where
    O: OmenaUnifiedHypergraphConnectivityOracle,
{
    let canonical_events = events
        .iter()
        .cloned()
        .map(event_into_canonical_v0)
        .collect::<Vec<_>>();
    let canonical_cache = previous_cache.map(|entries| {
        entries
            .iter()
            .cloned()
            .map(summary_cache_into_canonical_v0)
            .collect::<Vec<_>>()
    });
    analysis_report_into_compatibility_wire_v0(
        run_demand_sliced_monotone_fact_propagation_exact_v0(
            update_id,
            start_node_id,
            hyperedges,
            canonical_events.as_slice(),
            oracle,
            canonical_cache.as_deref(),
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn summarize_streaming_ifds_cross_file_reachability_v0(
    target_style_path: &str,
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> StreamingIFDSCrossFileReachabilityReportV0 {
    cross_file_report_into_compatibility_wire_v0(
        summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0(
            target_style_path,
            hyperedges,
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_with_condensation_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn summarize_streaming_ifds_cross_file_reachability_with_condensation_v0(
    target_style_path: &str,
    condensation: &StreamingIfdsReachabilityCondensationV0,
) -> StreamingIFDSCrossFileReachabilityReportV0 {
    cross_file_report_into_compatibility_wire_v0(
        summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_with_condensation_v0(
        target_style_path,
        &condensation.inner,
        ),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_transfer_functions_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_transfer_functions_v0(
    hyperedges: &[UnifiedHypergraphHyperedgeV0],
) -> Vec<StreamingIFDSTransferFunctionV0> {
    demand_sliced_monotone_fact_propagation_transfer_functions_v0(hyperedges)
        .into_iter()
        .map(transfer_into_compatibility_wire_v0)
        .collect()
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_summary_cache_entry_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_summary_cache_entry_v0(
    start_node_id: impl Into<String>,
    reachable_node_ids: Vec<String>,
    fact_keys: Vec<String>,
    reused_from_previous: bool,
) -> StreamingIFDSSummaryCacheEntryV0 {
    summary_cache_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_summary_cache_entry_v0(
            start_node_id,
            reachable_node_ids,
            fact_keys,
            reused_from_previous,
        ),
    )
}

#[cfg(feature = "with-frame-rule")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_frame_rule_bridge_policy_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_frame_rule_bridge_policy_v0() -> StreamingIfdsFrameRuleBridgePolicyV0 {
    frame_policy_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_frame_rule_bridge_policy_v0(),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_solver_hygiene_policy_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_solver_hygiene_policy_v0() -> StreamingIfdsSolverHygienePolicyV0 {
    solver_policy_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_solver_hygiene_policy_v0(),
    )
}

#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use demand_sliced_monotone_fact_propagation_latency_budget_v0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn streaming_ifds_latency_budget_v0() -> StreamingIfdsLatencyBudgetV0 {
    latency_budget_into_compatibility_wire_v0(
        demand_sliced_monotone_fact_propagation_latency_budget_v0(),
    )
}

/// Deprecated wire marker retained only for callers pinned to the pre-deflation schema.
/// Owner: `omena-streaming-ifds` maintainers. Removal condition: not before 1.0,
/// after downstream migration and zero audited non-compatibility uses.
#[deprecated(
    since = "0.4.0",
    note = "use DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(deprecated)]
pub const STREAMING_IFDS_LAYER_MARKER_V0: &str = LEGACY_PROPAGATION_LAYER_BYTES_V0;

/// Deprecated wire marker retained only for callers pinned to the pre-deflation schema.
/// Owner: `omena-streaming-ifds` maintainers. Removal condition: not before 1.0,
/// after downstream migration and zero audited non-compatibility uses.
#[deprecated(
    since = "0.4.0",
    note = "use DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
#[allow(deprecated)]
pub const STREAMING_IFDS_FEATURE_GATE_V0: &str = LEGACY_PROPAGATION_FEATURE_BYTES_V0;

#[cfg(test)]
fn propagation_wire_fixture_v0() -> (
    Vec<UnifiedHypergraphHyperedgeV0>,
    DemandSlicedMonotoneFactPropagationEventInputV0,
) {
    (
        vec![demand_sliced_monotone_fact_propagation_soak_hyperedge(
            "edge-a-b", "a", "b",
        )],
        demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            1,
            "a",
            top_class_value(),
            None,
        ),
    )
}

#[cfg(test)]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "legacy deep report wire fixture adapter owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn compatibility_propagation_deep_report_serialized_v0()
-> Result<(bool, bool, String), serde_json::Error> {
    let (hyperedges, event) = propagation_wire_fixture_v0();
    let event = event_into_compatibility_wire_v0(event);
    let report = run_streaming_ifds_exact_v0(
        "fixture-update",
        "a",
        &hyperedges,
        std::slice::from_ref(&event),
        &ExactStreamingConnectivityOracleV0::default(),
        None,
    );
    Ok((
        STREAMING_IFDS_LAYER_MARKER_V0 == "streaming-ifds",
        STREAMING_IFDS_FEATURE_GATE_V0 == "streaming-ifds",
        serde_json::to_string(&report)?,
    ))
}

#[cfg(test)]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "legacy neutral connectivity wire fixture adapter owned by omena-streaming-ifds maintainers; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
fn compatibility_connectivity_surfaces_serialized_v0() -> Result<String, serde_json::Error> {
    let (hyperedges, event) = propagation_wire_fixture_v0();
    let event = event_into_compatibility_wire_v0(event);
    let oracle = ExactStreamingConnectivityOracleV0::default();
    let backend = PolylogDynamicConnectivityBackendV0::default();
    let witness = polylog_connectivity_witness_v0("a", &hyperedges);
    let profile = summarize_reachability_dirty_set_profile_v0("a", &[], &hyperedges, &oracle);
    let delta = incremental_reachable_node_ids_zset(
        "a",
        &hyperedges,
        std::slice::from_ref(&event),
        ["b".to_string()],
    );
    serde_json::to_string(&serde_json::json!({
        "oracle": oracle,
        "backend": backend,
        "witness": witness,
        "profile": profile,
        "delta": delta,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut digest = String::with_capacity(64);
        for byte in Sha256::digest(bytes) {
            let _ = write!(&mut digest, "{byte:02x}");
        }
        digest
    }

    #[test]
    #[allow(deprecated)]
    fn compatibility_and_canonical_deep_reports_keep_distinct_exact_wire_bytes()
    -> Result<(), serde_json::Error> {
        let (compatibility_layer_matches, compatibility_feature_matches, compatibility_json) =
            compatibility_propagation_deep_report_serialized_v0()?;
        assert!(compatibility_layer_matches);
        assert!(compatibility_feature_matches);
        assert_eq!(
            sha256_hex(compatibility_json.as_bytes()),
            "75df7d18b954fd506bbc66ebcc1e5bbc32619de52f98f0118935e8ef0225d5d7"
        );

        assert_eq!(
            DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
            "demand-sliced-monotone-fact-propagation"
        );
        assert_eq!(
            DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
            "demand-sliced-monotone-fact-propagation"
        );
        let (hyperedges, event) = propagation_wire_fixture_v0();
        let report = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "fixture-update",
            "a",
            &hyperedges,
            std::slice::from_ref(&event),
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            None,
        );
        let canonical_json = serde_json::to_string(&report)?;
        assert_eq!(
            sha256_hex(canonical_json.as_bytes()),
            "a102d68899bc44f06632b6eda1987f030714311498b6bf278d2fc4351c78d275"
        );
        assert_ne!(canonical_json, compatibility_json);
        Ok(())
    }

    #[test]
    #[allow(deprecated)]
    fn compatibility_and_canonical_connectivity_surfaces_keep_distinct_exact_wire_bytes()
    -> Result<(), serde_json::Error> {
        let compatibility_json = compatibility_connectivity_surfaces_serialized_v0()?;
        assert_eq!(
            sha256_hex(compatibility_json.as_bytes()),
            "dd5bce22ddbf49715360a0dc926d0dadf5f92e7bf7ccdb49af1e4aa6e0658625"
        );

        let (hyperedges, event) = propagation_wire_fixture_v0();
        let oracle = DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default();
        let backend = DemandSlicedMonotoneFactPropagationExactBfsConnectivityBackendV0::default();
        let witness = demand_sliced_monotone_fact_propagation_exact_bfs_connectivity_witness_v0(
            "a",
            &hyperedges,
        );
        let profile =
            summarize_demand_sliced_monotone_fact_propagation_reachability_dirty_set_profile_v0(
                "a",
                &[],
                &hyperedges,
                &oracle,
            );
        let delta = demand_sliced_monotone_fact_propagation_reachability_delta_v0(
            "a",
            &hyperedges,
            std::slice::from_ref(&event),
            ["b".to_string()],
        );
        let canonical_json = serde_json::to_string(&serde_json::json!({
            "oracle": oracle,
            "backend": backend,
            "witness": witness,
            "profile": profile,
            "delta": delta,
        }))?;
        assert_eq!(
            sha256_hex(canonical_json.as_bytes()),
            "0b53a1de6516430ab2dd71bc3db02558aa59311a25e031158720912b806fd866"
        );
        assert_ne!(canonical_json, compatibility_json);
        Ok(())
    }

    fn abstract_class_value_variant_names_from_source() -> Vec<String> {
        let source = include_str!("../../omena-abstract-value/src/types.rs");
        let Some((_, enum_body)) = source.split_once("pub enum AbstractClassValueV0 {") else {
            return Vec::new();
        };
        let mut field_depth = 0usize;
        let mut variants = Vec::new();
        for line in enum_body.lines() {
            let trimmed = line.trim();
            if field_depth == 0 {
                if trimmed.starts_with('}') {
                    break;
                }
                let variant = trimmed
                    .chars()
                    .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
                    .collect::<String>();
                if variant.chars().next().is_some_and(char::is_uppercase) {
                    variants.push(variant);
                }
            }
            field_depth = field_depth
                .saturating_add(trimmed.matches('{').count())
                .saturating_sub(trimmed.matches('}').count());
        }
        variants
    }

    #[allow(clippy::panic)]
    fn representative_class_value(variant_name: &str) -> AbstractClassValueV0 {
        use omena_abstract_value::{
            AbstractClassValueProvenanceV0 as Provenance, AbstractStringAutomatonTransitionV0,
            AbstractStringAutomatonV0,
        };

        match variant_name {
            "Bottom" => AbstractClassValueV0::Bottom,
            "Exact" => AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            "FiniteSet" => AbstractClassValueV0::FiniteSet {
                values: vec!["button".to_string(), "card".to_string()],
            },
            "Automaton" => AbstractClassValueV0::Automaton {
                automaton: Box::new(AbstractStringAutomatonV0 {
                    state_count: 2,
                    start_state: 0,
                    accept_states: vec![1],
                    transitions: vec![AbstractStringAutomatonTransitionV0 {
                        from: 0,
                        symbol: "a".to_string(),
                        to: 1,
                    }],
                }),
                provenance: Some(Provenance::AutomatonJoin),
                precision_witness: None,
            },
            "Prefix" => AbstractClassValueV0::Prefix {
                prefix: "button-".to_string(),
                provenance: Some(Provenance::PrefixJoinLcp),
            },
            "Suffix" => AbstractClassValueV0::Suffix {
                suffix: "-active".to_string(),
                provenance: Some(Provenance::SuffixJoinLcs),
            },
            "PrefixSuffix" => AbstractClassValueV0::PrefixSuffix {
                prefix: "button-".to_string(),
                suffix: "-active".to_string(),
                min_length: 14,
                provenance: Some(Provenance::PrefixSuffixJoin),
            },
            "CharInclusion" => AbstractClassValueV0::CharInclusion {
                must_chars: "ab".to_string(),
                may_chars: "abc".to_string(),
                may_include_other_chars: true,
                provenance: Some(Provenance::FiniteSetWideningChars),
            },
            "Composite" => AbstractClassValueV0::Composite {
                prefix: Some("button-".to_string()),
                suffix: Some("-active".to_string()),
                min_length: Some(14),
                must_chars: "ab".to_string(),
                may_chars: "abc".to_string(),
                may_include_other_chars: true,
                provenance: Some(Provenance::CompositeJoin),
            },
            "Top" => AbstractClassValueV0::Top { provenance: None },
            other => panic!("missing typed cache fixture for AbstractClassValueV0::{other}"),
        }
    }

    #[test]
    fn update_records_exact_default_and_refinement_digest() {
        let update = demand_sliced_monotone_fact_propagation_update_v0(
            "u1",
            vec!["a".to_string()],
            Some(42),
        );
        assert_eq!(update.schema_version, "0");
        assert_eq!(update.revision, 0);
        assert_eq!(update.delta, 0);
        assert_eq!(update.epsilon, 0);
        assert_eq!(update.refinement_context_digest, Some(42));
    }

    #[test]
    fn shared_scc_primitive_reproduces_the_deleted_tarjan_duplicate() {
        // SLICE-A guard-equivalence: the shared `collect_directed_graph_sccs` owner reproduces the
        // exact output the now-deleted demand-sliced-monotone-fact-propagation Tarjan duplicate produced — each component
        // sorted, the `a <-> b` 2-cycle collapsed, the `c` sink kept as a singleton, components in
        // Tarjan reverse-topological discovery order (sink first).
        let adjacency: BTreeMap<String, BTreeSet<String>> = BTreeMap::from([
            ("a".to_string(), BTreeSet::from(["b".to_string()])),
            (
                "b".to_string(),
                BTreeSet::from(["a".to_string(), "c".to_string()]),
            ),
            ("c".to_string(), BTreeSet::new()),
        ]);
        let sccs = collect_directed_graph_sccs(&adjacency);
        assert_eq!(
            sccs,
            vec![
                vec!["c".to_string()],
                vec!["a".to_string(), "b".to_string()],
            ]
        );
    }

    #[test]
    fn shared_reachability_loop_reproduces_the_deleted_bfs_duplicate() {
        // Guard: the shared owner reproduces the deleted BFS loop. The start is not pre-seeded into
        // the result, so it appears only when reachable from itself via a cycle (here `a` via
        // a->c->a; the sink `d` is absent).
        let adjacency: BTreeMap<String, BTreeSet<String>> = BTreeMap::from([
            (
                "a".to_string(),
                BTreeSet::from(["b".to_string(), "c".to_string()]),
            ),
            ("b".to_string(), BTreeSet::from(["d".to_string()])),
            ("c".to_string(), BTreeSet::from(["a".to_string()])),
            ("d".to_string(), BTreeSet::new()),
        ]);
        assert_eq!(
            collect_reachable_node_ids("a", &adjacency),
            vec![
                "a".to_string(),
                "b".to_string(),
                "c".to_string(),
                "d".to_string(),
            ]
        );
        assert_eq!(
            collect_reachable_node_ids("d", &adjacency),
            Vec::<String>::new()
        );
    }

    #[test]
    fn shared_cycle_enumerator_reproduces_the_elementary_circuit_set() {
        use omena_cross_file_summary::{
            collect_directed_graph_cycles, collect_directed_graph_cycles_with_work_cap,
        };
        let ring = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let graph = |edges: &[(&str, &[&str])]| {
            edges
                .iter()
                .map(|(node, targets)| {
                    (
                        node.to_string(),
                        targets
                            .iter()
                            .map(|t| t.to_string())
                            .collect::<BTreeSet<_>>(),
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        // chord {a,b,c} (a->b, a->c, b->c, c->a): two elementary circuits, canonical closed rings.
        let chord = graph(&[("a", &["b", "c"]), ("b", &["c"]), ("c", &["a"])]);
        assert_eq!(
            collect_directed_graph_cycles(&chord),
            vec![ring(&["a", "b", "c", "a"]), ring(&["a", "c", "a"])]
        );
        // complete K4: all 20 elementary circuits in the SCC (len 2:6, len 3:8, len 4:6); the
        // consumer later filters to the 15 that contain a given target.
        let k4 = graph(&[
            ("a", &["b", "c", "d"]),
            ("b", &["a", "c", "d"]),
            ("c", &["a", "b", "d"]),
            ("d", &["a", "b", "c"]),
        ]);
        assert_eq!(collect_directed_graph_cycles(&k4).len(), 20);
        // self-loop singleton is non-trivial; acyclic input short-circuits to no cycles.
        assert_eq!(
            collect_directed_graph_cycles(&graph(&[("a", &["a"])])),
            vec![ring(&["a", "a"])]
        );
        assert!(collect_directed_graph_cycles(&graph(&[("a", &["b"]), ("b", &[])])).is_empty());
        // fail-soft: a tiny work cap degrades the dense K4 SCC to ONE representative (witnessed).
        assert_eq!(collect_directed_graph_cycles_with_work_cap(&k4, 4).len(), 1);
    }

    #[test]
    fn refinement_context_change_invalidates_by_salsa_revision_bump() {
        let update =
            demand_sliced_monotone_fact_propagation_refinement_revision_bump_v0("u2", 7, 8, 4242);
        assert_eq!(update.previous_revision, Some(7));
        assert_eq!(update.revision, 8);
        assert_eq!(update.refinement_context_digest, Some(4242));
        assert!(update.refinement_context_changed);
        assert_eq!(update.delta, 0);
        assert_eq!(update.epsilon, 0);
    }

    #[test]
    fn demand_sliced_monotone_fact_propagation_propagates_facts_and_matches_batch_precision() {
        let hyperedges = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
        ];
        let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            7,
            "a",
            AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            None,
        )];

        let report = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-1",
            "a",
            &hyperedges,
            &events,
            &DemandSlicedMonotoneFactPropagationExactBfsConnectivityBackendV0::default(),
            None,
        );

        assert_eq!(report.schema_version, "0");
        assert_eq!(report.event_count, 1);
        assert_eq!(report.input_fact_count, 1);
        assert_eq!(report.output_fact_count, 3);
        assert_eq!(report.transfer_function_count, 2);
        assert_eq!(
            report.witness.product,
            "omena-streaming-ifds.exact-connectivity-witness"
        );
        assert_eq!(
            report.witness.connectivity_algorithm,
            "exactBfsReachability"
        );
        assert_eq!(
            report.witness.polylog_bound_scope,
            "targetOnlyNotAsymptoticEvidence"
        );
        assert_eq!(report.dirty_fact_count, 3);
        assert_eq!(report.reused_fact_count, 0);
        assert!(report.fallback_causes.is_empty());
        assert!(report.incremental_precision_parity_with_batch);
        assert_eq!(
            report
                .output_facts
                .iter()
                .map(|fact| fact.node_id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            report
                .output_facts
                .iter()
                .map(|fact| abstract_class_value_key(&fact.value))
                .collect::<Vec<_>>(),
            vec![
                "exact:button".to_string(),
                "finiteSet:b,button".to_string(),
                "finiteSet:b,button,c".to_string()
            ]
        );
        assert!(
            demand_sliced_monotone_fact_propagation_transfer_functions_v0(&hyperedges)
                .iter()
                .all(|transfer| transfer.transfer_kind == "composeClassSet")
        );
    }

    #[test]
    fn run_local_fact_interning_preserves_public_facts_and_counters() {
        let hyperedges = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
            hyperedge_with_kind("edge-a-d", "a", "d", UnifiedHypergraphEdgeKindV0::Value),
            hyperedge_with_kind("edge-d-e", "d", "e", UnifiedHypergraphEdgeKindV0::Value),
        ];
        let transfer_table = demand_sliced_monotone_fact_propagation_transfer_table_v0(&hyperedges);
        let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            7,
            "a",
            AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            None,
        )];

        let (interned_facts, interned_stats) =
            propagate_monotone_facts_with_table_and_stats(&transfer_table, &events);
        let (string_facts, string_stats) =
            propagate_monotone_facts_with_table_string_dedup_for_test(&transfer_table, &events);

        assert_eq!(interned_facts, string_facts);
        assert_eq!(interned_stats, string_stats);
        assert!(
            fact_keys(&interned_facts)
                .iter()
                .any(|key| key.contains("finiteSet:b,button")),
            "fixture must exercise value-carrying fact keys"
        );

        let reachable = vec![
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "d".to_string(),
            "e".to_string(),
        ];
        let interned_entry = demand_sliced_monotone_fact_propagation_summary_cache_entry_v0(
            "a",
            reachable.clone(),
            fact_keys(&interned_facts),
            false,
        );
        let string_entry = demand_sliced_monotone_fact_propagation_summary_cache_entry_v0(
            "a",
            reachable,
            fact_keys(&string_facts),
            false,
        );
        assert_eq!(interned_entry, string_entry);
        assert_eq!(
            json_string(&interned_entry),
            json_string(&string_entry),
            "public summary serialization must stay stable across the internal representation"
        );
    }

    #[test]
    fn run_local_fact_interning_restarts_for_each_propagation() {
        let hyperedges = vec![hyperedge("edge-a-b", "a", "b")];
        let transfer_table = demand_sliced_monotone_fact_propagation_transfer_table_v0(&hyperedges);
        let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            1,
            "a",
            AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            None,
        )];

        let mut left_table = DemandSlicedMonotoneFactPropagationRunInternTableV0::from_inputs(
            &transfer_table,
            &events,
        );
        let left_key = left_table.intern_fact_key(
            "a",
            &AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
        );
        let mut second_table = DemandSlicedMonotoneFactPropagationRunInternTableV0::from_inputs(
            &transfer_table,
            &events,
        );
        let second_key = second_table.intern_fact_key(
            "a",
            &AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
        );

        assert_eq!(left_key, second_key);
        let interned = DemandSlicedMonotoneFactPropagationInternedFactV0 {
            key: left_key,
            provenance: vec!["event:event-a".to_string()],
        };
        let left_fact = left_table.materialize_fact(&interned);
        let second_fact = second_table.materialize_fact(&interned);
        assert_eq!(
            fact_key(&left_fact.node_id, &left_fact.value),
            "a|exact:button"
        );
        assert_eq!(left_fact, second_fact);
    }

    #[test]
    fn summary_cache_entry_keeps_string_fact_key_surface() {
        let entry = demand_sliced_monotone_fact_propagation_summary_cache_entry_v0(
            "a",
            vec!["a".to_string(), "b".to_string()],
            vec![
                "a|exact:button".to_string(),
                "b|finiteSet:b,button".to_string(),
            ],
            false,
        );
        let value = json_value(&entry);
        let Some(object) = value.as_object() else {
            assert!(
                value.is_object(),
                "summary cache entry should serialize as a JSON object"
            );
            return;
        };
        let keys = object.keys().cloned().collect::<BTreeSet<_>>();
        assert_eq!(
            keys,
            [
                "factKeys",
                "facts",
                "featureGate",
                "layerMarker",
                "product",
                "reachableNodeIds",
                "reusedFromPrevious",
                "schemaVersion",
                "startNodeId",
                "summaryHash",
            ]
            .into_iter()
            .map(str::to_string)
            .collect::<BTreeSet<_>>()
        );
        assert!(
            object
                .get("factKeys")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .all(serde_json::Value::is_string),
            "summary cache fact keys must remain canonical strings"
        );
        assert!(
            object.keys().all(|key| {
                let normalized = key.to_ascii_lowercase();
                !normalized.contains("intern") && !normalized.contains("factid")
            }),
            "run-local numeric keys must not be exposed on the summary cache surface"
        );
    }

    #[test]
    fn summary_cache_round_trips_every_declared_class_value_variant() {
        let variant_names = abstract_class_value_variant_names_from_source();
        let facts = variant_names
            .iter()
            .map(|variant_name| DemandSlicedMonotoneFactPropagationFactV0 {
                schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
                product: "omena-streaming-ifds.fact",
                layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
                feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
                fact_id: format!("fact-{variant_name}"),
                node_id: format!("node-{variant_name}"),
                value: representative_class_value(variant_name),
                provenance: vec![format!("fixture:{variant_name}")],
            })
            .collect::<Vec<_>>();
        let entry = demand_sliced_monotone_fact_propagation_summary_cache_entry_with_facts_v0(
            "entry",
            Vec::new(),
            facts.clone(),
            false,
        );
        let recovered = previous_facts_by_key(Some(std::slice::from_ref(&entry)));

        assert_eq!(variant_names.len(), 10);
        assert_eq!(recovered.len(), facts.len());
        for fact in facts {
            assert_eq!(
                recovered.get(&fact_key(&fact.node_id, &fact.value)),
                Some(&fact),
                "typed cache must preserve the full fact for {}",
                omena_abstract_value::abstract_class_value_kind(&fact.value)
            );
        }
    }

    #[test]
    fn summary_cache_preserves_preconstruction_cutoff_provenances_distinctly() {
        use omena_abstract_value::AbstractClassValueProvenanceV0 as Provenance;

        let facts = vec![
            demand_sliced_monotone_fact_propagation_fact_v0(
                "same-cutoff-node".to_string(),
                AbstractClassValueV0::Top {
                    provenance: Some(Provenance::AutomatonLanguageCardinalityLimit),
                },
                vec!["fixture:cardinality-cutoff".to_string()],
            ),
            demand_sliced_monotone_fact_propagation_fact_v0(
                "same-cutoff-node".to_string(),
                AbstractClassValueV0::Top {
                    provenance: Some(Provenance::AutomatonMaterializedByteLimit),
                },
                vec!["fixture:materialized-byte-cutoff".to_string()],
            ),
        ];
        let entry = demand_sliced_monotone_fact_propagation_summary_cache_entry_with_facts_v0(
            "entry",
            Vec::new(),
            facts.clone(),
            false,
        );
        let recovered = previous_facts_by_key(Some(std::slice::from_ref(&entry)));

        assert_ne!(
            fact_key(&facts[0].node_id, &facts[0].value),
            fact_key(&facts[1].node_id, &facts[1].value)
        );
        assert_eq!(recovered.len(), 2);

        for fact in &facts {
            assert_eq!(
                recovered.get(&fact_key(&fact.node_id, &fact.value)),
                Some(fact),
                "typed cache must preserve the cutoff provenance for {}",
                fact.node_id
            );
        }

        let serialized = json_value(&entry);
        let serialized_provenances = serialized["facts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|fact| fact["value"]["provenance"].as_str())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            serialized_provenances,
            BTreeSet::from([
                "automatonLanguageCardinalityLimit",
                "automatonMaterializedByteLimit",
            ])
        );
    }

    #[test]
    fn demand_report_matches_projected_batch_fact_keys() {
        let hyperedges = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
            hyperedge("edge-c-d", "c", "d"),
        ];
        let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            7,
            "a",
            AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            None,
        )];
        let starts = vec!["a".to_string()];
        let targets = vec!["c".to_string()];

        let demand = run_demand_sliced_monotone_fact_propagation_demand_v0(
            &starts,
            &targets,
            &hyperedges,
            &events,
        );
        let structural_projection =
            demand_sliced_monotone_fact_propagation_structural_projection_node_ids_v0(
                &starts,
                &targets,
                &hyperedges,
            );
        let projected_nodes = structural_projection
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let batch_fact_keys =
            demand_sliced_monotone_fact_propagation_batch_fact_keys_v0(&hyperedges, &events)
                .into_iter()
                .filter(|key| {
                    key.rsplit_once('|')
                        .is_some_and(|(node, _)| projected_nodes.contains(node))
                })
                .collect::<Vec<_>>();

        assert!(demand.strict_subset_of_forward_reachable_nodes);
        assert_eq!(demand.projection_node_ids, vec!["a", "b", "c"]);
        assert_eq!(structural_projection, vec!["a", "b", "c"]);
        assert_eq!(demand.fact_keys, batch_fact_keys);
        assert_eq!(demand.transfer_visit_count, 2);
        assert_eq!(demand.slice_scc_count, 3);
        assert!(
            demand
                .fact_keys
                .iter()
                .any(|key| key == "c|finiteSet:b,button,c")
        );
    }

    #[test]
    fn structural_projection_excludes_backward_only_noise() {
        let hyperedges = vec![
            hyperedge("edge-root-a", "root", "a"),
            hyperedge("edge-a-target", "a", "target"),
            hyperedge("edge-noise-target", "noise", "target"),
        ];

        let projection = demand_sliced_monotone_fact_propagation_structural_projection_node_ids_v0(
            &["root".to_string()],
            &["target".to_string()],
            &hyperedges,
        );

        assert_eq!(projection, vec!["a", "root", "target"]);
    }

    #[test]
    fn demand_slice_matches_independent_structural_projection_at_a_join() {
        let hyperedges = vec![
            hyperedge("edge-root-left", "root", "left"),
            hyperedge("edge-left-join", "left", "join"),
            hyperedge("edge-root-right", "root", "right"),
            hyperedge("edge-right-join", "right", "join"),
            hyperedge("edge-join-target", "join", "target"),
            hyperedge("edge-noise-target", "noise", "target"),
        ];
        let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-root",
            1,
            "root",
            AbstractClassValueV0::Exact {
                value: "seed".to_string(),
            },
            None,
        )];
        let starts = vec!["root".to_string()];
        let targets = vec!["target".to_string()];

        let demand = run_demand_sliced_monotone_fact_propagation_demand_v0(
            &starts,
            &targets,
            &hyperedges,
            &events,
        );
        let structural = demand_sliced_monotone_fact_propagation_structural_projection_node_ids_v0(
            &starts,
            &targets,
            &hyperedges,
        );

        assert_eq!(structural, vec!["join", "left", "right", "root", "target"]);
        assert_eq!(demand.projection_node_ids, structural);
        assert!(
            demand
                .fact_keys
                .iter()
                .any(|fact| fact.starts_with("target|")),
            "the demand fixpoint must reach the target through the joined slice"
        );
    }

    #[test]
    fn fact_key_route_keeps_batch_until_relocation_gate_is_green() {
        let query =
            demand_sliced_monotone_fact_propagation_fact_key_route_v0(&["target".to_string()]);
        let enabled = demand_sliced_monotone_fact_propagation_fact_key_route_with_gate_v0(
            &["target".to_string()],
            true,
        );
        let workspace = demand_sliced_monotone_fact_propagation_fact_key_route_v0(&[]);

        assert_eq!(query.request_scope, "queryShaped");
        assert_eq!(query.fact_key_engine, "batch");
        assert!(!query.relocation_gate_green);
        assert_eq!(enabled.request_scope, "queryShaped");
        assert_eq!(enabled.fact_key_engine, "demand");
        assert!(enabled.relocation_gate_green);
        assert_eq!(workspace.request_scope, "workspaceWide");
        assert_eq!(workspace.fact_key_engine, "batch");
    }

    #[test]
    fn demand_eager_equivalence_compares_independent_fact_key_paths() {
        let hyperedges = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
        ];
        let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            1,
            "a",
            AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            None,
        )];

        let report = demand_sliced_monotone_fact_propagation_demand_eager_equivalence_v0(
            &["a".to_string()],
            &["b".to_string()],
            &hyperedges,
            &events,
        );

        assert_eq!(report.comparison_kind, "demandVsIndependentProjectedBatch");
        assert!(report.equivalent);
        assert_eq!(report.demand_fact_key_count, report.eager_fact_key_count);
        assert_eq!(report.demand_fact_key_sha256, report.eager_fact_key_sha256);
    }

    #[test]
    fn demand_eager_equivalence_rejects_an_injected_divergence() {
        let report = demand_sliced_monotone_fact_propagation_demand_eager_equivalence_report_v0(
            vec!["a|exact:button".to_string(), "b|exact:button".to_string()],
            vec!["a|exact:button".to_string()],
        );

        assert!(!report.equivalent);
        assert_ne!(report.demand_fact_key_count, report.eager_fact_key_count);
        assert_ne!(report.demand_fact_key_sha256, report.eager_fact_key_sha256);
    }

    #[test]
    fn settle_equal_report_records_repeated_demand_batch_agreement() {
        let hyperedges = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
        ];
        let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            7,
            "a",
            AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            None,
        )];
        let starts = vec!["a".to_string()];
        let targets = vec!["c".to_string()];

        let report = run_demand_sliced_monotone_fact_propagation_settle_equal_v0(
            &starts,
            &targets,
            &hyperedges,
            &events,
            3,
        );

        assert_eq!(report.requested_settle_count, 3);
        assert_eq!(report.equal_settle_count, 3);
        assert_eq!(report.divergence_count, 0);
        assert!(report.all_settles_equal);
    }

    #[test]
    fn settle_soak_report_requires_distinct_revisions() {
        let revisions = demand_sliced_monotone_fact_propagation_default_settle_soak_revisions_v0();
        let report = run_demand_sliced_monotone_fact_propagation_settle_soak_v0(&revisions);

        assert_eq!(report.product, "omena-streaming-ifds.settle-soak-report");
        assert_eq!(report.requested_revision_count, 4);
        assert_eq!(report.min_revision_count, 4);
        assert_eq!(report.distinct_revision_count, 4);
        assert_eq!(report.consecutive_equal_count, 4);
        assert_eq!(report.divergence_count, 0);
        assert!(report.has_in_scc_edge_removal);
        assert!(report.all_revisions_equal);
        assert_eq!(
            report
                .revisions
                .iter()
                .filter(|revision| revision.has_in_scc_edge_removal)
                .map(|revision| revision.revision_id.as_str())
                .collect::<Vec<_>>(),
            vec!["removed-cycle-edge"],
        );
        assert!(
            report
                .revisions
                .iter()
                .all(|revision| revision.content_digest.len() == 64)
        );
    }

    #[test]
    fn settle_soak_derives_in_scc_removal_from_graph_structure() {
        let previous_cycle = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-a", "b", "a"),
        ];
        let current = vec![hyperedge("edge-a-b", "a", "b")];
        assert!(settle_revision_has_in_scc_edge_removal(
            &previous_cycle,
            &current,
        ));

        let previous_chain = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
        ];
        assert!(!settle_revision_has_in_scc_edge_removal(
            &previous_chain,
            &current,
        ));
    }

    #[test]
    fn settle_soak_report_rejects_repeated_input() {
        let mut revisions =
            demand_sliced_monotone_fact_propagation_default_settle_soak_revisions_v0();
        let repeated = revisions[0].clone();
        revisions = vec![
            repeated.clone(),
            repeated.clone(),
            repeated.clone(),
            repeated,
        ];

        let report = run_demand_sliced_monotone_fact_propagation_settle_soak_v0(&revisions);

        assert_eq!(report.requested_revision_count, 4);
        assert_eq!(report.distinct_revision_count, 1);
        assert_eq!(report.consecutive_equal_count, 4);
        assert!(!report.all_revisions_equal);
    }

    #[test]
    fn demand_readiness_requires_every_precondition() {
        let settle_report = green_settle_soak_report();
        let ready_input = DemandSlicedMonotoneFactPropagationDemandReadinessInputV0 {
            fact_key_gate_verdict: green_gate_artifact_verdict(
                DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
            ),
            deletion_corpus_verdict: green_gate_artifact_verdict(
                DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
            ),
            complexity_slope_verdict: green_gate_artifact_verdict(
                DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SLOPE_ARTIFACT_PRODUCT_V0,
            ),
            relocation_approval_verdict: green_gate_artifact_verdict(
                DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_RELOCATION_APPROVAL_PRODUCT_V0,
            ),
            settle_report: settle_report.clone(),
        };
        let ready =
            demand_sliced_monotone_fact_propagation_demand_readiness_v0(ready_input.clone());

        assert_eq!(
            ready.product,
            "omena-streaming-ifds.demand-readiness-report"
        );
        assert_eq!(ready.precondition_count, 5);
        assert_eq!(ready.green_precondition_count, 5);
        assert!(ready.demand_primary_ready);

        let mut missing_fact_key = ready_input.clone();
        missing_fact_key.fact_key_gate_verdict = red_gate_artifact_verdict(
            DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
        );
        let mut missing_deletion = ready_input.clone();
        missing_deletion.deletion_corpus_verdict = red_gate_artifact_verdict(
            DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
        );
        let mut missing_slope = ready_input.clone();
        missing_slope.complexity_slope_verdict = red_gate_artifact_verdict(
            DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SLOPE_ARTIFACT_PRODUCT_V0,
        );
        let mut missing_approval = ready_input.clone();
        missing_approval.relocation_approval_verdict = red_gate_artifact_verdict(
            DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_RELOCATION_APPROVAL_PRODUCT_V0,
        );
        let mut missing_settle = ready_input;
        missing_settle.settle_report = DemandSlicedMonotoneFactPropagationSettleSoakReportV0 {
            consecutive_equal_count: 3,
            divergence_count: 1,
            all_revisions_equal: false,
            ..settle_report.clone()
        };

        for input in [
            missing_fact_key,
            missing_deletion,
            missing_slope,
            missing_approval,
            missing_settle,
        ] {
            let report = demand_sliced_monotone_fact_propagation_demand_readiness_v0(input);
            assert!(!report.demand_primary_ready);
            assert_eq!(report.green_precondition_count, 4);
        }
    }

    #[test]
    fn demand_readiness_refuses_unbound_gate_artifacts() {
        let settle_report = green_settle_soak_report();

        let wrong_product = demand_sliced_monotone_fact_propagation_demand_readiness_v0(
            DemandSlicedMonotoneFactPropagationDemandReadinessInputV0 {
                fact_key_gate_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
                    green: true,
                    source_product: "fabricated.boundary".to_string(),
                    artifact_sha256: "0".repeat(64),
                },
                deletion_corpus_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
                ),
                complexity_slope_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SLOPE_ARTIFACT_PRODUCT_V0,
                ),
                relocation_approval_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_RELOCATION_APPROVAL_PRODUCT_V0,
                ),
                settle_report: settle_report.clone(),
            },
        );
        assert!(!wrong_product.demand_primary_ready);
        assert_eq!(
            wrong_product.fact_key_gate.refusal,
            Some("unexpected source product")
        );

        let malformed_digest = demand_sliced_monotone_fact_propagation_demand_readiness_v0(
            DemandSlicedMonotoneFactPropagationDemandReadinessInputV0 {
                fact_key_gate_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
                ),
                deletion_corpus_verdict: DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
                    green: true,
                    source_product:
                        DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0
                            .to_string(),
                    artifact_sha256: "not-a-sha256".to_string(),
                },
                complexity_slope_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SLOPE_ARTIFACT_PRODUCT_V0,
                ),
                relocation_approval_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_RELOCATION_APPROVAL_PRODUCT_V0,
                ),
                settle_report: settle_report.clone(),
            },
        );
        assert!(!malformed_digest.demand_primary_ready);
        assert_eq!(
            malformed_digest.deletion_corpus.refusal,
            Some("malformed artifact sha256")
        );

        let absent = demand_sliced_monotone_fact_propagation_demand_readiness_v0(
            DemandSlicedMonotoneFactPropagationDemandReadinessInputV0 {
                fact_key_gate_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
                ),
                deletion_corpus_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
                ),
                complexity_slope_verdict:
                    DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0::default(),
                relocation_approval_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_RELOCATION_APPROVAL_PRODUCT_V0,
                ),
                settle_report,
            },
        );
        assert!(!absent.demand_primary_ready);
        assert_eq!(
            absent.complexity_slope.refusal,
            Some("absent artifact verdict")
        );

        let absent_approval = demand_sliced_monotone_fact_propagation_demand_readiness_v0(
            DemandSlicedMonotoneFactPropagationDemandReadinessInputV0 {
                fact_key_gate_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
                ),
                deletion_corpus_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_BOUNDARY_ARTIFACT_PRODUCT_V0,
                ),
                complexity_slope_verdict: green_gate_artifact_verdict(
                    DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SLOPE_ARTIFACT_PRODUCT_V0,
                ),
                relocation_approval_verdict:
                    DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0::default(),
                settle_report: green_settle_soak_report(),
            },
        );
        assert!(!absent_approval.demand_primary_ready);
        assert_eq!(
            absent_approval.relocation_approval.refusal,
            Some("absent artifact verdict")
        );
    }

    #[test]
    fn demand_sliced_monotone_fact_propagation_summary_cache_records_reused_facts() {
        let hyperedges = vec![hyperedge("edge-a-b", "a", "b")];
        let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            11,
            "a",
            AbstractClassValueV0::FiniteSet {
                values: vec!["button".to_string(), "card".to_string()],
            },
            Some(99),
        )];

        let first = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-1",
            "a",
            &hyperedges,
            &events,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            None,
        );
        let second = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-2",
            "a",
            &hyperedges,
            &events,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            Some(&first.summary_cache),
        );

        assert_eq!(second.reused_fact_count, first.output_fact_count);
        assert_eq!(second.dirty_fact_count, 0);
        assert!(second.summary_cache[0].reused_from_previous);
        assert!(second.update.refinement_context_digest.is_some());
    }

    #[test]
    fn warm_cache_reuses_rich_values_without_changing_variant_or_provenance() {
        let hyperedges = vec![
            hyperedge_with_kind("edge-a-b", "a", "b", UnifiedHypergraphEdgeKindV0::SassUse),
            hyperedge_with_kind("edge-b-c", "b", "c", UnifiedHypergraphEdgeKindV0::SassUse),
        ];
        let prefix = representative_class_value("Prefix");
        let automaton = representative_class_value("Automaton");
        let first_events = vec![
            demand_sliced_monotone_fact_propagation_event_input_v0(
                "event-prefix",
                1,
                "a",
                prefix.clone(),
                None,
            ),
            demand_sliced_monotone_fact_propagation_event_input_v0(
                "event-automaton",
                1,
                "detached",
                automaton.clone(),
                None,
            ),
        ];
        let first = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-1",
            "a",
            &hyperedges,
            &first_events,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            None,
        );
        let first_by_key = first
            .output_facts
            .iter()
            .map(|fact| (fact_key(&fact.node_id, &fact.value), fact.clone()))
            .collect::<BTreeMap<_, _>>();
        let second_events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-prefix-next",
            2,
            "b",
            prefix,
            None,
        )];
        let second = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-2",
            "a",
            &hyperedges,
            &second_events,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            Some(&first.summary_cache),
        );

        assert!(
            first.summary_cache[0]
                .facts
                .iter()
                .any(|fact| { matches!(fact.value, AbstractClassValueV0::Automaton { .. }) })
        );
        assert!(
            first.summary_cache[0]
                .facts
                .iter()
                .any(|fact| matches!(fact.value, AbstractClassValueV0::Prefix { .. }))
        );
        for key in [
            fact_key("a", &representative_class_value("Prefix")),
            fact_key("detached", &automaton),
        ] {
            let cached = first_by_key.get(&key);
            let reused = second
                .incremental_facts_for_diagnosis
                .iter()
                .find(|fact| fact_key(&fact.node_id, &fact.value) == key);
            assert_eq!(
                reused, cached,
                "warm reuse must clone the canonical typed fact"
            );
        }
    }

    #[test]
    fn incremental_parity_holds_when_prior_cache_is_consistent() {
        // Old revision: a -> b -> c, fact seeded at a flows to {a, b, c}.
        let old_graph = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
        ];
        let value = AbstractClassValueV0::Exact {
            value: "button".to_string(),
        };
        let seed = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            1,
            "a",
            value.clone(),
            None,
        )];
        let first = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-1",
            "a",
            &old_graph,
            &seed,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            None,
        );

        // New revision: same graph, re-seed a. The prior cache is consistent with
        // the current graph, so the incremental reuse of the {c} fact agrees with
        // the batch recompute and parity holds.
        let next = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a2", 2, "a", value, None,
        )];
        let report = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-2",
            "a",
            &old_graph,
            &next,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            Some(&first.summary_cache),
        );

        assert!(report.incremental_precision_parity_with_batch);
        assert_eq!(report_node_ids(&report), vec!["a", "b", "c"]);
    }

    #[test]
    fn reachability_dirty_profile_measures_changed_hyperedge_frontier() {
        let previous = vec![
            hyperedge_with_kind(
                "edge-entry-theme",
                "styleModule|/workspace/App.module.scss|root",
                "styleSymbol|/workspace/theme.module.scss|theme",
                UnifiedHypergraphEdgeKindV0::SassUse,
            ),
            hyperedge_with_kind(
                "edge-theme-token",
                "styleSymbol|/workspace/theme.module.scss|theme",
                "styleSymbol|/workspace/tokens.module.scss|token",
                UnifiedHypergraphEdgeKindV0::SassForward,
            ),
            hyperedge_with_kind(
                "edge-token-button",
                "styleSymbol|/workspace/tokens.module.scss|token",
                "styleSymbol|/workspace/Button.module.scss|button",
                UnifiedHypergraphEdgeKindV0::ComposesExternal,
            ),
        ];
        let current = previous
            .iter()
            .cloned()
            .chain([hyperedge_with_kind(
                "edge-theme-color",
                "styleSymbol|/workspace/theme.module.scss|theme",
                "styleSymbol|/workspace/colors.module.scss|color",
                UnifiedHypergraphEdgeKindV0::SassForward,
            )])
            .collect::<Vec<_>>();

        let profile =
            summarize_demand_sliced_monotone_fact_propagation_reachability_dirty_set_profile_v0(
                "styleModule|/workspace/App.module.scss|root",
                &previous,
                &current,
                &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            );

        assert_eq!(profile.full_node_count, 4);
        assert_eq!(
            profile.dirty_node_ids,
            vec![
                "styleSymbol|/workspace/colors.module.scss|color".to_string(),
                "styleSymbol|/workspace/theme.module.scss|theme".to_string()
            ]
        );
        assert!(profile.dirty_ratio > 0.0);
        assert!(profile.dirty_ratio < 1.0);
        assert!(profile.incremental_candidate);
    }

    #[test]
    fn reachability_dirty_profile_flags_full_frontier_edits() {
        let previous = clique_reachability_hyperedges("previous", 4);
        let current = clique_reachability_hyperedges("current", 4);
        let profile =
            summarize_demand_sliced_monotone_fact_propagation_reachability_dirty_set_profile_v0(
                "styleModule|/workspace/clique-0.module.scss|root",
                &previous,
                &current,
                &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            );

        assert_eq!(profile.full_node_count, 4);
        assert_eq!(profile.dirty_node_count, profile.full_node_count);
        assert_eq!(profile.dirty_ratio, 1.0);
        assert!(!profile.incremental_candidate);
    }

    #[test]
    fn reachability_delta_retracts_a_detached_cycle_but_keeps_live_joins() {
        // entry -> x -> y -> x; y -> end <- entry. Drop entry -> x.
        let edges = vec![
            hyperedge("xy", "x", "y"),
            hyperedge("yx", "y", "x"),
            hyperedge("ye", "y", "end"),
            hyperedge("ae", "entry", "end"),
        ];
        let edit = edge_delete_event("cut", 2, "entry", "x");
        let prior = ["x", "y", "end"].map(str::to_string);
        let delta = demand_sliced_monotone_fact_propagation_reachability_delta_v0(
            "entry",
            &edges,
            &[edit],
            prior,
        );
        assert_eq!(delta.reachable_node_ids, ["end"]);
        assert!(delta.dirty_node_ids.iter().any(|id| id == "y"));
    }

    #[test]
    fn reachability_delta_agrees_with_walk_for_all_three_node_edit_pairs() {
        // A path has at least one edge. In particular the origin is returned
        // only when a loop leads back to it. Use a matrix, not the production BFS.
        const NAMES: [&str; 3] = ["a", "b", "c"];
        let walk = |bits: u16| {
            let mut reachable = 0u16;
            for _ in 0..3 {
                for i in 0..3 {
                    if i == 0 || reachable & (1 << i) != 0 {
                        reachable |= bits >> (3 * i) & 7;
                    }
                }
            }
            NAMES
                .iter()
                .enumerate()
                .filter(|(i, _)| reachable & (1 << i) != 0)
                .map(|(_, name)| name.to_string())
                .collect::<Vec<_>>()
        };
        let candidates = (0..9)
            .map(|i| hyperedge(&format!("e{i}"), NAMES[i / 3], NAMES[i % 3]))
            .collect::<Vec<_>>();
        for after in 0u16..512 {
            let graph = candidates
                .iter()
                .enumerate()
                .filter(|(i, _)| after & (1 << i) != 0)
                .map(|(_, e)| e.clone())
                .collect::<Vec<_>>();
            let expected = walk(after);
            let edit = |i: usize| {
                let (from, to) = (NAMES[i / 3], NAMES[i % 3]);
                if after & (1 << i) != 0 {
                    edge_insert_event("add", 2, from, to)
                } else {
                    edge_delete_event("drop", 2, from, to)
                }
            };
            for first in 0..9 {
                for second in 0..9 {
                    let before = after ^ ((1 << first) | (1 << second));
                    let edits = [edit(first), edit(second)];
                    let events = if first == second { &edits[..1] } else { &edits };
                    let delta = demand_sliced_monotone_fact_propagation_reachability_delta_v0(
                        "a",
                        &graph,
                        events,
                        walk(before),
                    );
                    assert_eq!(
                        delta.reachable_node_ids, expected,
                        "{before:09b}->{after:09b} [{first},{second}]"
                    );
                }
            }
        }
    }

    #[test]
    fn reachability_delta_retracts_deleted_edge_without_stale_node() {
        let current = vec![hyperedge("edge-a-b", "a", "b")];
        let events = vec![edge_delete_event("event-b-c-delete", 2, "b", "c")];

        let delta = demand_sliced_monotone_fact_propagation_reachability_delta_v0(
            "a",
            &current,
            &events,
            ["b".to_string(), "c".to_string()],
        );
        let batch = DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default()
            .reachable_node_ids("a", &current);

        assert_eq!(delta.reachable_node_ids, vec!["b".to_string()]);
        assert_eq!(delta.reachable_node_ids, batch);
        assert!(delta.dirty_node_ids.contains(&"c".to_string()));
        assert!(delta.node_visit_count > 0);
    }

    #[test]
    fn reachability_delta_extends_inserted_edge_from_cached_reachable_set() {
        let current = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
        ];
        let events = vec![edge_insert_event("event-b-c-insert", 2, "b", "c")];

        let delta = demand_sliced_monotone_fact_propagation_reachability_delta_v0(
            "a",
            &current,
            &events,
            ["b".to_string()],
        );
        let batch = DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default()
            .reachable_node_ids("a", &current);

        assert_eq!(
            delta.reachable_node_ids,
            vec!["b".to_string(), "c".to_string()]
        );
        assert_eq!(delta.reachable_node_ids, batch);
    }

    #[test]
    fn incremental_parity_diverges_when_a_reused_prior_fact_is_stale() {
        // Old revision: a -> b -> c. Fact seeded at a reaches {a, b, c}; cache it.
        let old_graph = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
        ];
        let value = AbstractClassValueV0::Exact {
            value: "button".to_string(),
        };
        let seed = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            1,
            "a",
            value.clone(),
            None,
        )];
        let first = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-1",
            "a",
            &old_graph,
            &seed,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            None,
        );
        assert!(first.incremental_precision_parity_with_batch);

        // New revision: the b -> c edge is removed (edge deletion). Re-seeding a
        // makes the dirty region {a, b}; c is no longer reachable. The batch
        // oracle recomputes {a, b}. The incremental path reuses the prior {c}
        // fact because c lies outside the dirty region and was never invalidated,
        // so the incremental set is {a, b, c}. The two distinct computations
        // disagree and parity is false.
        let new_graph = vec![hyperedge("edge-a-b", "a", "b")];
        let next = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a2", 2, "a", value, None,
        )];
        let report = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-2",
            "a",
            &new_graph,
            &next,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            Some(&first.summary_cache),
        );

        assert!(!report.incremental_precision_parity_with_batch);
        assert!(!report.reachability_parity_with_batch);
        assert!(!report.reachability_delta_used);
        assert!(report.fallback_applied_for(
            DemandSlicedMonotoneFactPropagationFallbackCauseV0::ReachabilityMismatch
        ));
        assert!(report.fallback_applied_for(
            DemandSlicedMonotoneFactPropagationFallbackCauseV0::FactMismatch
        ));
        assert_eq!(report.witness.reachable_node_ids, vec!["b".to_string()]);
        assert_eq!(
            report.summary_cache[0].reachable_node_ids,
            vec!["b".to_string()]
        );
        // Batch (ground truth over the current graph) drops c. The stale reused
        // fact remains available only in the explicitly diagnostic candidate.
        assert_eq!(report_node_ids(&report), vec!["a", "b"]);
        assert_eq!(
            fact_keys(&propagate_monotone_facts(&new_graph, &next)),
            vec![
                "a|exact:button".to_string(),
                "b|finiteSet:b,button".to_string()
            ]
        );
        assert!(!report.output_facts.iter().any(|fact| {
            fact.node_id == "c" && abstract_class_value_key(&fact.value) == "finiteSet:b,button,c"
        }));
        assert!(report.incremental_facts_for_diagnosis.iter().any(|fact| {
            fact.node_id == "c" && abstract_class_value_key(&fact.value) == "finiteSet:b,button,c"
        }));
    }

    #[test]
    fn explicit_cut_invalidates_typed_fact_support_including_delimited_ids() {
        let root = "styleModule|/workspace/a|root";
        let b = "styleSymbol|/workspace/b|theme";
        let c = "styleSymbol|/workspace/c|theme";
        let mut graph = vec![hyperedge("b-c", b, c), hyperedge("c-b", c, b)];
        graph.push(hyperedge("entry", root, b));
        let oracle = DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default();
        let event = |revision: u64| {
            demand_sliced_monotone_fact_propagation_event_input_v0(
                "use",
                revision,
                root,
                omena_abstract_value::exact_class_value("token"),
                None,
            )
        };
        let prior = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "1",
            root,
            &graph,
            &[event(1)],
            &oracle,
            None,
        );
        graph.pop();
        let events = [event(2), edge_delete_event("cut", 2, root, b)];
        let observed = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "2",
            root,
            &graph,
            &events,
            &oracle,
            Some(&prior.summary_cache),
        );
        let expected = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "2", root, &graph, &events, &oracle, None,
        );
        assert_eq!(observed.output_facts, expected.output_facts);
        assert_eq!(
            observed.incremental_facts_for_diagnosis,
            expected.output_facts
        );
        assert!(observed.fallback_causes.is_empty());
        assert_eq!(
            observed.reused_fact_count + observed.dirty_fact_count,
            observed.output_fact_count
        );
        assert!(
            observed
                .output_facts
                .iter()
                .all(|fact| fact.node_id == root)
        );
    }

    #[test]
    fn warm_path_uses_reachability_delta_when_edge_deletion_parity_holds() {
        let old_graph = vec![
            hyperedge("edge-a-b", "a", "b"),
            hyperedge("edge-b-c", "b", "c"),
        ];
        let seed = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
            "event-a",
            1,
            "a",
            AbstractClassValueV0::Exact {
                value: "button".to_string(),
            },
            None,
        )];
        let first = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-1",
            "a",
            &old_graph,
            &seed,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            None,
        );
        let current_graph = vec![hyperedge("edge-a-b", "a", "b")];
        let events = vec![edge_delete_event("event-b-c-delete", 2, "b", "c")];

        let report = run_demand_sliced_monotone_fact_propagation_exact_v0(
            "update-2",
            "a",
            &current_graph,
            &events,
            &DemandSlicedMonotoneFactPropagationExactConnectivityOracleV0::default(),
            Some(&first.summary_cache),
        );

        assert!(report.reachability_parity_with_batch);
        assert!(report.reachability_delta_used);
        assert!(!report.fallback_applied_for(
            DemandSlicedMonotoneFactPropagationFallbackCauseV0::ReachabilityMismatch
        ));
        assert!(report.fallback_applied_for(
            DemandSlicedMonotoneFactPropagationFallbackCauseV0::FactMismatch
        ));
        assert_eq!(report_node_ids(&report), vec!["b"]);
        assert!(!report.incremental_facts_for_diagnosis.is_empty());
        assert_eq!(report.witness.reachable_node_ids, vec!["b".to_string()]);
        assert_eq!(
            report.summary_cache[0].reachable_node_ids,
            vec!["b".to_string()]
        );
        assert!(report.reachability_work_node_visits < report.batch_reachability_work_node_visits);
    }

    #[test]
    fn cross_file_reachability_report_preserves_public_contract() {
        let hyperedges = vec![hyperedge(
            "edge-button-base",
            "styleModule|/workspace/Button.module.scss|root",
            "styleSymbol|/workspace/base.module.scss|base",
        )];
        let report = summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0(
            "/workspace/Button.module.scss",
            &hyperedges,
        );

        assert_eq!(
            report.product,
            "omena-streaming-ifds.cross-file-reachability-report"
        );
        assert_eq!(report.start_node_count, 1);
        assert_eq!(report.analysis_report_count, 1);
        assert!(report.exact_reachability_selected);
        assert!(report.exact_default);
        assert_eq!(
            report.reachable_foreign_paths,
            vec!["/workspace/base.module.scss".to_string()]
        );
    }

    #[test]
    fn cross_file_reachability_report_clears_for_self_contained_graph() {
        let hyperedges = vec![hyperedge(
            "edge-self",
            "styleModule|/workspace/Button.module.scss|root",
            "styleSymbol|/workspace/Button.module.scss|base",
        )];
        let report = summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0(
            "/workspace/Button.module.scss",
            &hyperedges,
        );

        assert_eq!(report.start_node_count, 2);
        assert_eq!(report.reachable_foreign_path_count, 0);
        assert!(report.reachable_foreign_paths.is_empty());
        assert!(report.exact_reachability_selected);
    }

    #[test]
    fn cross_file_reachability_fast_path_matches_monotone_fact_propagation_oracle_for_mixed_edges()
    {
        let target_style_path = "/workspace/Button.module.scss";
        let hyperedges = vec![
            hyperedge_with_kind(
                "edge-root-theme",
                "styleModule|/workspace/Button.module.scss|root",
                "styleSymbol|/workspace/theme.module.scss|theme",
                UnifiedHypergraphEdgeKindV0::SassForward,
            ),
            hyperedge_with_kind(
                "edge-theme-token",
                "styleSymbol|/workspace/theme.module.scss|theme",
                "styleSymbol|/workspace/tokens.module.scss|token",
                UnifiedHypergraphEdgeKindV0::Value,
            ),
            hyperedge_with_kind(
                "edge-token-button",
                "styleSymbol|/workspace/tokens.module.scss|token",
                "styleModule|/workspace/Button.module.scss|root",
                UnifiedHypergraphEdgeKindV0::Icss,
            ),
            hyperedge_with_kind(
                "edge-theme-card",
                "styleSymbol|/workspace/theme.module.scss|theme",
                "styleSymbol|/workspace/Card.module.scss|card",
                UnifiedHypergraphEdgeKindV0::ComposesExternal,
            ),
        ];

        let fast = summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0(
            target_style_path,
            &hyperedges,
        );
        let oracle =
            summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_oracle_v0(
                target_style_path,
                &hyperedges,
            );

        assert_eq!(fast.reachable_foreign_paths, oracle.reachable_foreign_paths);
        assert_eq!(
            fast.reachable_foreign_path_count,
            oracle.reachable_foreign_path_count
        );
        assert_eq!(fast.start_node_count, oracle.start_node_count);
        assert!(
            fast.exact_reachability_selected,
            "fast reachability must retain exact default semantics"
        );
    }

    #[test]
    fn cross_file_reachability_fast_path_growth_stays_near_linear() {
        let samples = [4usize, 8, 16]
            .into_iter()
            .map(|layer_count| {
                let hyperedges = layered_reachability_hyperedges(layer_count);
                let summary = summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_fast_v0(
                    "/workspace/Entry.module.scss",
                    &hyperedges,
                );
                assert!(
                    summary.report.reachable_foreign_path_count >= layer_count,
                    "fixture must keep cross-file reachability live: {summary:?}"
                );
                (hyperedges.len(), summary.traversal_step_count)
            })
            .collect::<Vec<_>>();
        let exponent = fit_growth_exponent(samples.as_slice());
        assert!(
            exponent <= 1.2,
            "cross-file reachability traversal should scale near-linearly; exponent={exponent:.3}, samples={samples:?}"
        );
    }

    #[test]
    fn demand_sliced_monotone_fact_propagation_solver_transfer_index_growth_stays_near_linear() {
        let samples = [8usize, 16, 32]
            .into_iter()
            .map(|layer_count| {
                let hyperedges = layered_identity_monotone_fact_propagation_hyperedges(layer_count);
                let transfer_table = demand_sliced_monotone_fact_propagation_transfer_table_v0(&hyperedges);
                let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
                    "event-entry",
                    1,
                    "entry",
                    AbstractClassValueV0::Exact {
                        value: "button".to_string(),
                    },
                    None,
                )];
                let (facts, stats) =
                    propagate_monotone_facts_with_table_and_stats(&transfer_table, &events);
                assert!(
                    facts.len() >= layer_count.saturating_mul(2),
                    "fixture must keep monotone fact propagation propagation live: layer_count={layer_count}, facts={facts:?}"
                );
                assert_eq!(
                    stats.transfer_visit_count,
                    hyperedges.len(),
                    "indexed dispatch should visit each reachable transfer once"
                );
                (
                    hyperedges.len().saturating_add(facts.len()),
                    stats
                        .transfer_visit_count
                        .saturating_add(stats.popped_fact_count),
                )
            })
            .collect::<Vec<_>>();
        let exponent = fit_growth_exponent(samples.as_slice());
        assert!(
            exponent <= 1.2,
            "monotone fact propagation solver dispatch should scale near-linearly; exponent={exponent:.3}, samples={samples:?}"
        );
    }

    #[test]
    fn demand_fixed_target_work_stays_smaller_than_workspace_slice() {
        let samples = [8usize, 16, 32]
            .into_iter()
            .map(|layer_count| {
                let hyperedges = layered_identity_monotone_fact_propagation_hyperedges(layer_count);
                let events = vec![demand_sliced_monotone_fact_propagation_event_input_v0(
                    "event-entry",
                    1,
                    "entry",
                    AbstractClassValueV0::Exact {
                        value: "button".to_string(),
                    },
                    None,
                )];
                let starts = vec!["entry".to_string()];
                let fixed_targets = vec![identity_monotone_fact_propagation_node(1, "a")];

                let fixed = run_demand_sliced_monotone_fact_propagation_demand_v0(
                    &starts,
                    &fixed_targets,
                    &hyperedges,
                    &events,
                );
                let workspace = run_demand_sliced_monotone_fact_propagation_demand_v0(
                    &starts,
                    &[],
                    &hyperedges,
                    &events,
                );

                assert!(fixed.strict_subset_of_forward_reachable_nodes);
                assert!(
                    workspace.transfer_visit_count > fixed.transfer_visit_count,
                    "workspace slice must remain a discriminating broader workload"
                );
                (
                    layer_count,
                    fixed.transfer_visit_count,
                    workspace.transfer_visit_count,
                )
            })
            .collect::<Vec<_>>();
        let fixed_samples = samples
            .iter()
            .map(|(size, fixed, _workspace)| (*size, *fixed))
            .collect::<Vec<_>>();
        let workspace_samples = samples
            .iter()
            .map(|(size, _fixed, workspace)| (*size, *workspace))
            .collect::<Vec<_>>();
        let fixed_exponent = fit_growth_exponent(fixed_samples.as_slice());
        let workspace_exponent = fit_growth_exponent(workspace_samples.as_slice());

        assert!(
            fixed_exponent <= 0.1,
            "fixed-target demand work should stay flat; exponent={fixed_exponent:.3}, samples={samples:?}"
        );
        assert!(
            workspace_exponent > 0.8,
            "workspace-wide demand work should expose the broader slice; exponent={workspace_exponent:.3}, samples={samples:?}"
        );
    }

    #[test]
    fn demand_sliced_monotone_fact_propagation_solver_hygiene_policy_keeps_cache_feedback_and_reference_values_explicit()
     {
        let policy = demand_sliced_monotone_fact_propagation_solver_hygiene_policy_v0();
        assert_eq!(
            policy.summary_cache_feedback_policy,
            "emitEvidenceCacheButDoNotFeedProductPaths"
        );
        assert_eq!(
            policy.non_product_cache_feedback_scope,
            "engineShadowRunnerPrecisionEvidenceOnly"
        );
        assert_eq!(
            policy.cache_feedback_activation,
            "requiresNonCountConsumerAndPrecisionParityFallback"
        );
        assert_eq!(
            policy.reference_edge_value_policy,
            "identityOnReferenceAndAliasEdges"
        );
        assert_eq!(
            policy.concrete_value_owner,
            "omena-sif.variable-export.value-repr"
        );
        assert_eq!(
            apply_demand_sliced_monotone_fact_propagation_transfer(
                &DemandSlicedMonotoneFactPropagationTransferFunctionV0 {
                    schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
                    product: "test.transfer",
                    layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
                    feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
                    hyperedge_id: "edge-sass-forward".to_string(),
                    edge_kind: UnifiedHypergraphEdgeKindV0::SassForward,
                    tail_node_ids: vec!["a".to_string()],
                    head_node_id: "b".to_string(),
                    transfer_kind: "semanticReferencePreserving",
                },
                &AbstractClassValueV0::Exact {
                    value: "token".to_string()
                },
            ),
            AbstractClassValueV0::Exact {
                value: "token".to_string()
            }
        );
        assert_eq!(
            demand_sliced_monotone_fact_propagation_transfer_kind(
                UnifiedHypergraphEdgeKindV0::LessImport
            ),
            "semanticReferencePreserving"
        );
        assert_eq!(
            demand_sliced_monotone_fact_propagation_transfer_kind(
                UnifiedHypergraphEdgeKindV0::LessModuleGraphClosure
            ),
            "semanticReferencePreserving"
        );
        assert_eq!(
            apply_demand_sliced_monotone_fact_propagation_transfer(
                &DemandSlicedMonotoneFactPropagationTransferFunctionV0 {
                    schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
                    product: "test.transfer",
                    layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
                    feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
                    hyperedge_id: "edge-less-import".to_string(),
                    edge_kind: UnifiedHypergraphEdgeKindV0::LessImport,
                    tail_node_ids: vec!["a".to_string()],
                    head_node_id: "b".to_string(),
                    transfer_kind: "semanticReferencePreserving",
                },
                &AbstractClassValueV0::Exact {
                    value: "token".to_string()
                },
            ),
            AbstractClassValueV0::Exact {
                value: "token".to_string()
            }
        );
    }

    #[cfg(feature = "with-frame-rule")]
    #[test]
    fn frame_rule_bridge_policy_is_feature_gated() {
        let policy = demand_sliced_monotone_fact_propagation_frame_rule_bridge_policy_v0();
        assert_eq!(policy.schema_version, "0");
        assert_eq!(policy.feature_gate, "with-frame-rule");
        assert_eq!(policy.coarse_policy, "frameFootprintReachability");
    }

    fn report_node_ids(report: &DemandSlicedMonotoneFactPropagationAnalysisReportV0) -> Vec<&str> {
        report
            .output_facts
            .iter()
            .map(|fact| fact.node_id.as_str())
            .collect()
    }

    #[test]
    fn condensation_reachability_matches_batch_summarize() {
        // rfcs#111 C1 slice parity gate: the shared-condensation arm must be
        // byte-identical to the per-call batch arm for every target path.
        let hyperedges = vec![
            hyperedge("e1", "sel|a.scss|x", "sel|b.scss|y"),
            hyperedge("e2", "sel|b.scss|y", "sel|c.scss|z"),
            hyperedge("e3", "sel|c.scss|z", "sel|b.scss|y"),
            hyperedge("e4", "sel|d.scss|w", "sel|d.scss|w2"),
        ];
        let condensation =
            demand_sliced_monotone_fact_propagation_reachability_condensation_v0(&hyperedges);
        for target in ["a.scss", "b.scss", "c.scss", "d.scss", "unknown.scss"] {
            let batch =
                summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_v0(
                    target,
                    &hyperedges,
                );
            let shared = summarize_demand_sliced_monotone_fact_propagation_cross_file_reachability_with_condensation_v0(
                target,
                &condensation,
            );
            assert_eq!(shared, batch, "condensation arm diverged for {target}");
        }
    }

    fn propagate_monotone_facts_with_table_string_dedup_for_test(
        transfer_table: &DemandSlicedMonotoneFactPropagationTransferTableV0,
        events: &[DemandSlicedMonotoneFactPropagationEventInputV0],
    ) -> (
        Vec<DemandSlicedMonotoneFactPropagationFactV0>,
        DemandSlicedMonotoneFactPropagationPropagationStatsV0,
    ) {
        let mut seen = BTreeSet::<String>::new();
        let mut pending = VecDeque::<DemandSlicedMonotoneFactPropagationFactV0>::new();
        let mut output = Vec::<DemandSlicedMonotoneFactPropagationFactV0>::new();
        let mut stats = DemandSlicedMonotoneFactPropagationPropagationStatsV0::default();

        for event in events {
            let fact = demand_sliced_monotone_fact_propagation_fact_v0(
                event.node_id.clone(),
                event.value.clone(),
                vec![format!("event:{}", event.event_id)],
            );
            if seen.insert(fact_key(&fact.node_id, &fact.value)) {
                pending.push_back(fact.clone());
                output.push(fact);
            }
        }

        while let Some(fact) = pending.pop_front() {
            stats.popped_fact_count = stats.popped_fact_count.saturating_add(1);
            for transfer in transfer_table.transfers.iter().filter(|transfer| {
                transfer
                    .tail_node_ids
                    .iter()
                    .any(|tail| tail == &fact.node_id)
            }) {
                stats.transfer_visit_count = stats.transfer_visit_count.saturating_add(1);
                let mut provenance = fact.provenance.clone();
                provenance.push(format!("transfer:{}", transfer.hyperedge_id));
                let next_value =
                    apply_demand_sliced_monotone_fact_propagation_transfer(transfer, &fact.value);
                let next_fact = demand_sliced_monotone_fact_propagation_fact_v0(
                    transfer.head_node_id.clone(),
                    next_value,
                    provenance,
                );
                if seen.insert(fact_key(&next_fact.node_id, &next_fact.value)) {
                    pending.push_back(next_fact.clone());
                    output.push(next_fact);
                }
            }
        }

        output.sort_by(|left, right| {
            left.node_id
                .cmp(&right.node_id)
                .then(left.fact_id.cmp(&right.fact_id))
        });
        (output, stats)
    }

    fn json_value(value: &impl Serialize) -> serde_json::Value {
        match serde_json::to_value(value) {
            Ok(value) => value,
            Err(error) => {
                assert!(
                    error.to_string().is_empty(),
                    "value should serialize to JSON: {error}"
                );
                serde_json::Value::Null
            }
        }
    }

    fn json_string(value: &impl Serialize) -> String {
        match serde_json::to_string(value) {
            Ok(value) => value,
            Err(error) => {
                assert!(
                    error.to_string().is_empty(),
                    "value should serialize to JSON string: {error}"
                );
                String::new()
            }
        }
    }

    fn green_gate_artifact_verdict(
        product: &str,
    ) -> DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
        DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
            green: true,
            source_product: product.to_string(),
            artifact_sha256: "a".repeat(64),
        }
    }

    fn red_gate_artifact_verdict(
        product: &str,
    ) -> DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
        DemandSlicedMonotoneFactPropagationGateArtifactVerdictV0 {
            green: false,
            source_product: product.to_string(),
            artifact_sha256: "b".repeat(64),
        }
    }

    fn green_settle_soak_report() -> DemandSlicedMonotoneFactPropagationSettleSoakReportV0 {
        run_demand_sliced_monotone_fact_propagation_settle_soak_v0(
            &demand_sliced_monotone_fact_propagation_default_settle_soak_revisions_v0(),
        )
    }

    fn hyperedge(id: &str, from: &str, to: &str) -> UnifiedHypergraphHyperedgeV0 {
        hyperedge_with_kind(id, from, to, UnifiedHypergraphEdgeKindV0::ComposesLocal)
    }

    fn hyperedge_with_kind(
        id: &str,
        from: &str,
        to: &str,
        edge_kind: UnifiedHypergraphEdgeKindV0,
    ) -> UnifiedHypergraphHyperedgeV0 {
        let source_edge_kind = edge_kind.as_wire_label();
        UnifiedHypergraphHyperedgeV0 {
            schema_version: "0",
            product: "test.hyperedge",
            layer_marker: "hypergraph-monotone-fact-propagation",
            feature_gate: "hypergraph-monotone-fact-propagation",
            hyperedge_id: id.to_string(),
            edge_kind,
            source_summary_edge_id: id.to_string(),
            source_edge_kind,
            source_status: "known",
            tail_node_ids: vec![from.to_string()],
            head_node_id: to.to_string(),
            order_significant_tail: false,
        }
    }

    fn edge_insert_event(
        id: &str,
        revision: u64,
        from: &str,
        to: &str,
    ) -> DemandSlicedMonotoneFactPropagationEventInputV0 {
        edge_change_event(
            id,
            revision,
            from,
            to,
            DemandSlicedMonotoneFactPropagationEventKindV0::EdgeInsert {
                from: from.to_string(),
                to: to.to_string(),
                edge_kind: "composesLocal",
            },
        )
    }

    fn edge_delete_event(
        id: &str,
        revision: u64,
        from: &str,
        to: &str,
    ) -> DemandSlicedMonotoneFactPropagationEventInputV0 {
        edge_change_event(
            id,
            revision,
            from,
            to,
            DemandSlicedMonotoneFactPropagationEventKindV0::EdgeDelete {
                from: from.to_string(),
                to: to.to_string(),
                edge_kind: "composesLocal",
            },
        )
    }

    fn edge_change_event(
        id: &str,
        revision: u64,
        from: &str,
        to: &str,
        event_kind: DemandSlicedMonotoneFactPropagationEventKindV0,
    ) -> DemandSlicedMonotoneFactPropagationEventInputV0 {
        DemandSlicedMonotoneFactPropagationEventInputV0 {
            schema_version: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_SCHEMA_VERSION_V0,
            product: "test.event-input",
            layer_marker: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_LAYER_MARKER_V0,
            feature_gate: DEMAND_SLICED_MONOTONE_FACT_PROPAGATION_FEATURE_GATE_V0,
            event_id: id.to_string(),
            revision,
            event_kind,
            node_id: from.to_string(),
            value: top_class_value(),
            refinement_context_digest: Some(stable_hash(&[from.to_string(), to.to_string()])),
        }
    }

    fn clique_reachability_hyperedges(
        prefix: &str,
        node_count: usize,
    ) -> Vec<UnifiedHypergraphHyperedgeV0> {
        (0..node_count)
            .flat_map(|from| {
                (0..node_count)
                    .filter(move |to| *to != from)
                    .map(move |to| {
                        hyperedge_with_kind(
                            &format!("edge-{prefix}-{from}-{to}"),
                            &format!("styleModule|/workspace/clique-{from}.module.scss|root"),
                            &format!("styleModule|/workspace/clique-{to}.module.scss|root"),
                            UnifiedHypergraphEdgeKindV0::SassUse,
                        )
                    })
            })
            .collect()
    }

    fn layered_reachability_hyperedges(layer_count: usize) -> Vec<UnifiedHypergraphHyperedgeV0> {
        let mut hyperedges = Vec::new();
        let entry = "styleModule|/workspace/Entry.module.scss|root".to_string();
        for branch in ["a", "b"] {
            hyperedges.push(hyperedge_with_kind(
                &format!("edge-entry-{branch}0"),
                entry.as_str(),
                layered_node(0, branch).as_str(),
                UnifiedHypergraphEdgeKindV0::SassUse,
            ));
        }
        for layer in 0..layer_count {
            let next_layer = layer.saturating_add(1);
            for branch in ["a", "b"] {
                for next_branch in ["a", "b"] {
                    let edge_kind = match (layer + branch.len() + next_branch.len()) % 4 {
                        0 => UnifiedHypergraphEdgeKindV0::ComposesExternal,
                        1 => UnifiedHypergraphEdgeKindV0::Icss,
                        2 => UnifiedHypergraphEdgeKindV0::Value,
                        _ => UnifiedHypergraphEdgeKindV0::SassForward,
                    };
                    hyperedges.push(hyperedge_with_kind(
                        &format!("edge-{layer}-{branch}-{next_branch}"),
                        layered_node(layer, branch).as_str(),
                        layered_node(next_layer, next_branch).as_str(),
                        edge_kind,
                    ));
                }
            }
        }
        hyperedges
    }

    fn layered_node(layer: usize, branch: &str) -> String {
        format!("styleSymbol|/workspace/layer-{layer}-{branch}.module.scss|token")
    }

    fn layered_identity_monotone_fact_propagation_hyperedges(
        layer_count: usize,
    ) -> Vec<UnifiedHypergraphHyperedgeV0> {
        let mut hyperedges = Vec::new();
        for branch in ["a", "b"] {
            hyperedges.push(hyperedge_with_kind(
                &format!("edge-entry-{branch}"),
                "entry",
                identity_monotone_fact_propagation_node(0, branch).as_str(),
                UnifiedHypergraphEdgeKindV0::SassUse,
            ));
        }
        for layer in 0..layer_count {
            let next_layer = layer.saturating_add(1);
            for branch in ["a", "b"] {
                hyperedges.push(hyperedge_with_kind(
                    &format!("edge-{layer}-{branch}"),
                    identity_monotone_fact_propagation_node(layer, branch).as_str(),
                    identity_monotone_fact_propagation_node(next_layer, branch).as_str(),
                    UnifiedHypergraphEdgeKindV0::SassForward,
                ));
            }
        }
        hyperedges
    }

    fn identity_monotone_fact_propagation_node(layer: usize, branch: &str) -> String {
        format!("identity:{layer}:{branch}")
    }

    fn fit_growth_exponent(samples: &[(usize, usize)]) -> f64 {
        let n = samples.len() as f64;
        let log_x = samples
            .iter()
            .map(|(size, _)| (*size as f64).ln())
            .collect::<Vec<_>>();
        let log_y = samples
            .iter()
            .map(|(_, cost)| (*cost).max(1) as f64)
            .map(f64::ln)
            .collect::<Vec<_>>();
        let mean_x = log_x.iter().sum::<f64>() / n;
        let mean_y = log_y.iter().sum::<f64>() / n;
        let numerator = log_x
            .iter()
            .zip(log_y.iter())
            .map(|(x, y)| (x - mean_x) * (y - mean_y))
            .sum::<f64>();
        let denominator = log_x
            .iter()
            .map(|x| {
                let centered = x - mean_x;
                centered * centered
            })
            .sum::<f64>();
        if denominator == 0.0 {
            0.0
        } else {
            numerator / denominator
        }
    }
}
