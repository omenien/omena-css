//! Public transform planning, execution, provenance, and context contracts.
//!
//! These data models are the stable JSON-facing boundary for Omena CSS transform
//! passes. Runtime modules own mutation execution, while this module keeps the
//! pass registry, execution summaries, semantic-removal witnesses, fuzz reports,
//! and cross-file transform context shapes serializable for `omena-query`,
//! bindings, CLI runners, and release gates.

use omena_abstract_value::{AbstractCssValueV0, FactPrecision};
use omena_cascade::{
    CascadeDeclaration, CascadeLevel, CascadeOriginV0, CascadeOutcome, CascadeProof,
    ElementSignature, GuardedCascadeWinnerAuthorityV0, GuardedCascadeWinnerPlaneAnswerV0,
    GuardedCascadeWinnerRootV0, SupportsTargetCapabilityV0,
};
use omena_cascade_proof::{
    CanonicalSmtInputV0, DischargeLedgerLookupStatusV0, DischargeLedgerLookupV0,
    DischargeLedgerVerdictV0,
};
use omena_evidence_graph::{
    EvidenceDemandEdgeV0, EvidenceGraphBuildErrorV0, EvidenceGraphV0, EvidenceNodeKeyV0,
    EvidenceNodeSeedV0, GuaranteeFamilyV0, GuaranteeKindV0, build_evidence_graph_from_edges_v0,
};
use omena_incremental::{IncrementalComputationPlanV0, IncrementalSnapshotV0};
use omena_parser::ModuleInstanceKeyV0;
use omena_syntax::ident::AuthoredPropertyTextV0;
use omena_transform_cst::{
    StableNodeKeyU64V0, TransformBuildProfileV0, TransformDagEdgeV0, TransformPassContractV0,
    TransformPassDescriptorV0, TransformPassKind, TransformStrictPolicyDescriptorV0,
    strict_policy_descriptor_for_profile,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const TRANSFORM_PASS_OUTCOME_EVIDENCE_QUERY_V0: &str =
    "omena-transform-passes.transform-pass-execution-outcome";
const TRANSFORM_PROVENANCE_NODE_EVIDENCE_QUERY_V0: &str =
    "omena-transform-passes.provenance-derivation-node";
const TRANSFORM_EVIDENCE_EDGE_KIND_V0: &str = "transform-evidence";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformPassExecutionStatus {
    RegistryAndPlannerReady,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformPassDispatchKindV0 {
    TextLocalSliceRewrite,
    StructuralIrTransaction,
    ModuleEvaluationHandler,
    EmissionBoundary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformPassRegistryEntryV0 {
    pub contract: TransformPassContractV0,
    pub descriptor: TransformPassDescriptorV0,
    pub module_family: &'static str,
    pub query_family: &'static str,
    pub dispatch_kind: TransformPassDispatchKindV0,
    pub execution_status: TransformPassExecutionStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformPassRegistryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub entries: Vec<TransformPassRegistryEntryV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformPassesBoundarySummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub registry_entries: Vec<TransformPassRegistryEntryV0>,
    pub dag_edges: Vec<TransformDagEdgeV0>,
    pub pass_count: usize,
    pub full_catalog_registered: bool,
    pub semantic_aware_pass_count: usize,
    pub cascade_aware_pass_count: usize,
    pub structural_pass_count: usize,
    pub text_local_pass_count: usize,
    pub module_evaluation_pass_count: usize,
    pub planner_enforces_dag_edges: bool,
    pub planner_uses_pass_descriptors: bool,
    pub ordinal_has_execution_semantics: bool,
    pub execution_runtime_ready: bool,
    pub incremental_execution_runtime_ready: bool,
    pub module_evaluation_native_output_marker: &'static str,
    pub module_evaluation_requires_native_product_output: bool,
    pub module_evaluation_requires_oracle_readiness: bool,
    pub module_evaluation_legacy_output_is_oracle_only: bool,
    pub module_evaluation_preserves_source_without_native_output: bool,
    pub implemented_mutation_pass_ids: Vec<&'static str>,
    pub next_surfaces: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformPassPlanV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub build_profile: TransformBuildProfileV0,
    pub requested_pass_ids: Vec<&'static str>,
    pub ordered_pass_ids: Vec<&'static str>,
    pub satisfied_dag_edge_count: usize,
    pub violated_dag_edge_count: usize,
    pub all_requested_registered: bool,
    pub conflicting_unordered_pass_pairs: Vec<TransformPlanPassConflictV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformPlanPassConflictV0 {
    pub pass_a: &'static str,
    pub pass_b: &'static str,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
/// One dependency edge in a transform-planner cycle witness.
pub struct TransformPlanDependencyEdgeV0 {
    pub prerequisite_pass_id: &'static str,
    pub dependent_pass_id: &'static str,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
/// A closed dependency path that prevents the planner from selecting a next pass.
pub struct TransformPlanDependencyCycleV0 {
    /// Pass identifiers in traversal order, with the first identifier repeated at the end.
    pub cycle_path: Vec<&'static str>,
    pub dependency_edges: Vec<TransformPlanDependencyEdgeV0>,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
/// Typed failures returned by checked transform-pass planning.
pub enum TransformPassPlanningErrorV0 {
    InvalidRegistry {
        pass_id: &'static str,
        prerequisite: Option<&'static str>,
    },
    DependencyCycle {
        cycle: TransformPlanDependencyCycleV0,
    },
    UnorderedPassConflict {
        conflict: TransformPlanPassConflictV0,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformStructuralIrShadowFieldReportV0 {
    pub field: &'static str,
    pub string_path_values: Vec<String>,
    pub ir_path_values: Vec<String>,
    pub typed_path_values: Vec<String>,
    pub matches: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformStructuralIrShadowFixtureReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub fixture: String,
    pub pass_id: &'static str,
    pub dialect: &'static str,
    pub string_path_mutation_count: Option<usize>,
    pub ir_path_mutation_count: Option<usize>,
    pub typed_path_mutation_count: Option<usize>,
    pub ir_path_transaction_commit_count: Option<u64>,
    pub typed_payload_projections_consumed: usize,
    pub typed_payload_memo_hits: usize,
    pub fields: Vec<TransformStructuralIrShadowFieldReportV0>,
    pub all_fields_match: bool,
    pub all_typed_path_fields_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformStructuralIrShadowEquivalenceReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub fixture_count: usize,
    pub compared_pass_ids: Vec<&'static str>,
    pub compared_fields: Vec<&'static str>,
    pub reports: Vec<TransformStructuralIrShadowFixtureReportV0>,
    pub all_fields_match: bool,
    pub all_typed_path_fields_match: bool,
    pub typed_payload_projections_consumed: usize,
    pub typed_payload_memo_hits: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformPassRuntimeStatus {
    Applied,
    NoChange,
    PlannedOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformPassExecutionOutcomeV0 {
    pub pass_id: &'static str,
    pub status: TransformPassRuntimeStatus,
    pub input_byte_len: usize,
    pub output_byte_len: usize,
    pub mutation_count: usize,
    pub provenance_preserved: bool,
    pub detail: &'static str,
}

impl TransformPassExecutionOutcomeV0 {
    pub fn evidence_node_key(&self) -> EvidenceNodeKeyV0 {
        EvidenceNodeKeyV0::new(TRANSFORM_PASS_OUTCOME_EVIDENCE_QUERY_V0, self.pass_id)
    }

    pub fn evidence_node_seed(&self) -> EvidenceNodeSeedV0 {
        EvidenceNodeSeedV0::new(
            self.evidence_node_key(),
            vec![
                ["pass:", self.pass_id].concat(),
                ["detail:", self.detail].concat(),
                ["mutationCount:", self.mutation_count.to_string().as_str()].concat(),
                [
                    "provenancePreserved:",
                    self.provenance_preserved.to_string().as_str(),
                ]
                .concat(),
            ],
            GuaranteeKindV0::for_label_less_family(),
        )
    }

    pub fn evidence_demand_edge(&self) -> EvidenceDemandEdgeV0 {
        EvidenceDemandEdgeV0::new(
            TRANSFORM_PASS_OUTCOME_EVIDENCE_QUERY_V0,
            self.evidence_node_key(),
            TRANSFORM_EVIDENCE_EDGE_KIND_V0,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformEvaluationProfileV0 {
    Scss,
    Less,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TransformPreconditionV0 {
    EvaluatorOutput {
        profile: TransformEvaluationProfileV0,
    },
    ResolvedImportReplacements,
    CssModulesComposesResolution,
    DesignTokenRoutes,
    SelectorIdentity,
    ClosedStyleWorldBundle,
    ClosedWorldBundle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TransformNoChangeReasonV0 {
    UnverifiedTargetSyntax,
    NoMutation,
    EmissionBoundary,
    ProfileNotApplicable {
        profile: TransformEvaluationProfileV0,
    },
    NoMatchingSelectorRewrite,
    DialectNotApplicable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransformBlockedReasonV0 {
    Planning {
        error: TransformPassPlanningErrorV0,
    },
    MissingPrecondition {
        precondition: TransformPreconditionV0,
    },
    PrecisionBelowFloor {
        required: FactPrecision,
        observed: FactPrecision,
    },
    DischargeMissing {
        lookup_status: Option<DischargeLedgerLookupStatusV0>,
        verdict: Option<DischargeLedgerVerdictV0>,
    },
    StrictVerification {
        reasons: Vec<TransformStrictPolicyReasonV0>,
    },
    PassImplementation,
    ClosedWorldAdmission {
        reasons: Vec<TransformStrictPolicyReasonV0>,
    },
    NodeKeyIssuance {
        error: omena_transform_cst::StableNodeKeyCollisionErrorV0,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TransformRejectionReasonV0 {
    IrTransaction {
        pass: TransformPassKind,
    },
    SemanticPreservation,
    StrictVerification {
        reasons: Vec<TransformStrictPolicyReasonV0>,
    },
    ModuleExportPreservation {
        pass: TransformPassKind,
        reason: String,
    },
    NodeKeyIssuance {
        error: omena_transform_cst::StableNodeKeyCollisionErrorV0,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransformStructuralDecisionClassV0 {
    FactConsuming { required_precision: FactPrecision },
    StaticExact,
    ObligationDischarge,
    NonRemovalRewrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformStructuralDecisionPolicyV0 {
    pub pass: TransformPassKind,
    pub class: TransformStructuralDecisionClassV0,
    pub reason: &'static str,
}

impl TransformStructuralDecisionPolicyV0 {
    pub const fn new(
        pass: TransformPassKind,
        class: TransformStructuralDecisionClassV0,
        reason: &'static str,
    ) -> Self {
        Self {
            pass,
            class,
            reason,
        }
    }

    pub const fn required_precision(self) -> Option<FactPrecision> {
        match self.class {
            TransformStructuralDecisionClassV0::FactConsuming { required_precision } => {
                Some(required_precision)
            }
            TransformStructuralDecisionClassV0::StaticExact
            | TransformStructuralDecisionClassV0::ObligationDischarge
            | TransformStructuralDecisionClassV0::NonRemovalRewrite => None,
        }
    }
}

pub const TRANSFORM_STRUCTURAL_DECISION_POLICIES_V0: &[TransformStructuralDecisionPolicyV0] = &[
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::ImportInline,
        TransformStructuralDecisionClassV0::NonRemovalRewrite,
        "materializes explicitly resolved imports without reachability pruning",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::ResolveCssModulesComposes,
        TransformStructuralDecisionClassV0::NonRemovalRewrite,
        "materializes explicit CSS Modules composition resolution",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::DesignTokenRouting,
        TransformStructuralDecisionClassV0::NonRemovalRewrite,
        "rewrites values through explicit design-token routes",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::HashCssModuleClassNames,
        TransformStructuralDecisionClassV0::NonRemovalRewrite,
        "rewrites selectors through an explicit identity map",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::RuleDeduplication,
        TransformStructuralDecisionClassV0::StaticExact,
        "removes only statically equivalent duplicate rules",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::RuleMerging,
        TransformStructuralDecisionClassV0::NonRemovalRewrite,
        "combines adjacent declarations without reachability pruning",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::SelectorMerging,
        TransformStructuralDecisionClassV0::NonRemovalRewrite,
        "combines equivalent selector blocks without reachability pruning",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::NestingUnwrap,
        TransformStructuralDecisionClassV0::NonRemovalRewrite,
        "expands nested selectors without reachability pruning",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::ScopeFlatten,
        TransformStructuralDecisionClassV0::ObligationDischarge,
        "requires accepted scope-flatten obligations",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::LayerFlatten,
        TransformStructuralDecisionClassV0::ObligationDischarge,
        "requires accepted layer-flatten obligations",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::SupportsStaticEval,
        TransformStructuralDecisionClassV0::StaticExact,
        "removes only statically decided supports branches",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::MediaStaticEval,
        TransformStructuralDecisionClassV0::StaticExact,
        "removes only statically unsatisfiable media branches",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::ContainerStaticEval,
        TransformStructuralDecisionClassV0::StaticExact,
        "removes only statically unsatisfiable container branches",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::NativeCssStaticEval,
        TransformStructuralDecisionClassV0::StaticExact,
        "folds only statically evaluable native CSS expressions",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::DeadMediaBranchRemoval,
        TransformStructuralDecisionClassV0::StaticExact,
        "removes only media branches selected by explicit static policy",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::DeadSupportsBranchRemoval,
        TransformStructuralDecisionClassV0::StaticExact,
        "removes only statically decided supports branches",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::TreeShakeClass,
        TransformStructuralDecisionClassV0::FactConsuming {
            required_precision: FactPrecision::Conservative,
        },
        "removes class rules only from a closed-world reachability over-approximation",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::TreeShakeKeyframes,
        TransformStructuralDecisionClassV0::FactConsuming {
            required_precision: FactPrecision::Conservative,
        },
        "removes keyframes only from a closed-world reachability over-approximation",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::TreeShakeValue,
        TransformStructuralDecisionClassV0::FactConsuming {
            required_precision: FactPrecision::Conservative,
        },
        "removes CSS Modules values only from a closed-world reachability over-approximation",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::TreeShakeCustomProperty,
        TransformStructuralDecisionClassV0::FactConsuming {
            required_precision: FactPrecision::Conservative,
        },
        "removes custom properties only from a closed-world reachability over-approximation",
    ),
    TransformStructuralDecisionPolicyV0::new(
        TransformPassKind::EmptyRuleRemoval,
        TransformStructuralDecisionClassV0::StaticExact,
        "removes only structurally empty rules",
    ),
];

pub fn transform_structural_decision_policy(
    pass: TransformPassKind,
) -> Option<&'static TransformStructuralDecisionPolicyV0> {
    TRANSFORM_STRUCTURAL_DECISION_POLICIES_V0
        .iter()
        .find(|policy| policy.pass == pass)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RollbackScopeV0 {
    RejectPreservedInput,
    InversePatch,
    CommittedIrrecoverable,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackReceiptV0 {
    pub pass_id: String,
    pub attempted_mutation_count: Option<usize>,
    pub input_content_signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_preserved_content_signature: Option<String>,
    pub restorable: RollbackScopeV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformDischargeEvidenceV0 {
    pub evidence_node_key: EvidenceNodeKeyV0,
    pub guarantee_family: GuaranteeFamilyV0,
    pub ledger_cell_key: String,
    pub boundedness_kind: String,
}

/// Cascade dimensions covered by an observed winner-equality comparison.
///
/// Coverage is explicit so consumers do not mistake a partial observation for
/// a guarantee over cascade dimensions that have no production driver yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformWinnerEqualityAxisV0 {
    CascadeLevel,
    LayerRank,
    ScopeProximity,
    Specificity,
    SourceOrder,
}

/// Why a winner-equality observation could not cover one cascade dimension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransformWinnerEqualityAbsenceReasonV0 {
    DriverUnavailable {
        level: Option<CascadeLevel>,
    },
    AffectedPairUnavailable,
    SpecificityInexact,
    WinnerNotDefinite,
    WinnerChanged,
    GuardedWinnerFunctionsDiffer {
        input_root: GuardedCascadeWinnerRootV0,
        output_root: GuardedCascadeWinnerRootV0,
    },
    GuardedWinnerPlaneDisagreement {
        side: &'static str,
        canonical_mtbdd: GuardedCascadeWinnerPlaneAnswerV0,
        scenario_sweep: GuardedCascadeWinnerPlaneAnswerV0,
    },
}

/// A typed precision boundary for a missing winner-equality observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformWinnerEqualityAbsenceV0 {
    pub axis: TransformWinnerEqualityAxisV0,
    pub reason: TransformWinnerEqualityAbsenceReasonV0,
}

/// The semantic location whose cascade winner is compared across a transform.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformWinnerEqualityAffectedPairV0 {
    pub element_signature: ElementSignature,
    pub property: AuthoredPropertyTextV0,
}

impl PartialEq for TransformWinnerEqualityAffectedPairV0 {
    fn eq(&self, other: &Self) -> bool {
        self.element_signature == other.element_signature
            && self
                .property
                .to_property_name()
                .same_as(&other.property.to_property_name())
    }
}

impl Eq for TransformWinnerEqualityAffectedPairV0 {}

/// A definite winner and the proof emitted by the cascade authority.
///
/// Keeping the authority-owned types here prevents transform code from
/// reconstructing winner order or proof fields independently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformWinnerEqualityWitnessV0 {
    pub winner: CascadeDeclaration,
    pub proof: CascadeProof,
}

impl TransformWinnerEqualityWitnessV0 {
    pub fn from_cascade_outcome(outcome: &CascadeOutcome) -> Option<Self> {
        match outcome {
            CascadeOutcome::Definite { winner, proof, .. } => Some(Self {
                winner: winner.clone(),
                proof: proof.as_ref().clone(),
            }),
            CascadeOutcome::RankedSet(_) | CascadeOutcome::Inherit | CascadeOutcome::Top => None,
        }
    }
}

/// Result of comparing authority-produced cascade witnesses for one affected pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransformWinnerEqualityObservationV0 {
    ObservedEqual {
        axes: Vec<TransformWinnerEqualityAxisV0>,
        input: TransformWinnerEqualityWitnessV0,
        output: TransformWinnerEqualityWitnessV0,
    },
    ObservedDifferent {
        axes: Vec<TransformWinnerEqualityAxisV0>,
        input: TransformWinnerEqualityWitnessV0,
        output: TransformWinnerEqualityWitnessV0,
    },
    Absent {
        reasons: Vec<TransformWinnerEqualityAbsenceV0>,
    },
    ObservedGuardedEqual {
        axes: Vec<TransformWinnerEqualityAxisV0>,
        input: TransformWinnerEqualityWitnessV0,
        output: TransformWinnerEqualityWitnessV0,
        authority: GuardedCascadeWinnerAuthorityV0,
    },
}

/// A cascade-winner comparison requested for one admitted transform mutation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformWinnerEqualityObligationV0 {
    pub pass_id: &'static str,
    pub affected_pair: TransformWinnerEqualityAffectedPairV0,
    pub observation: TransformWinnerEqualityObservationV0,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransformExecutionPolicyV0 {
    pub strict_policy: Option<TransformStrictPolicyDescriptorV0>,
}

impl TransformExecutionPolicyV0 {
    pub fn for_profile(profile_id: &str) -> Option<Self> {
        strict_policy_descriptor_for_profile(profile_id).map(|strict_policy| Self {
            strict_policy: Some(strict_policy),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransformStrictPolicyReasonV0 {
    RequiredAxisUnavailable {
        axis: TransformWinnerEqualityAxisV0,
    },
    CascadeEnvironmentUnavailable,
    WinnerChanged {
        axes: Vec<TransformWinnerEqualityAxisV0>,
    },
    ObservationUnavailable {
        reasons: Vec<TransformWinnerEqualityAbsenceV0>,
    },
    UnknownPass,
    ClosedWorldEvidenceUnavailable,
    DecisionCoverageIncomplete,
    ClosedWorldEvidenceIncomplete {
        missing: Vec<String>,
    },
    LivenessNotClosed {
        symbol: String,
        from_module: ModuleInstanceKeyV0,
        via_edge: &'static str,
    },
    EvidenceUnavailable,
    OwnershipNotSeparable {
        token: String,
        module_paths: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum CssModuleTokenCollisionPathScopeV0 {
    BothPaths,
    ImportInlineLegacyOnly,
    LinkedOrderOnly,
}

impl CssModuleTokenCollisionPathScopeV0 {
    pub const fn as_wire_label(self) -> &'static str {
        match self {
            Self::BothPaths => "bothPaths",
            Self::ImportInlineLegacyOnly => "importInlineLegacyOnly",
            Self::LinkedOrderOnly => "linkedOrderOnly",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CssModuleTokenOwnershipV0 {
    pub emitted_token: String,
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_paths")]
    pub module_instances: Vec<ModuleInstanceKeyV0>,
    pub module_paths: Vec<String>,
    pub original_names: Vec<String>,
}

impl CssModuleTokenOwnershipV0 {
    pub fn new(
        emitted_token: impl Into<String>,
        module_instances: Vec<ModuleInstanceKeyV0>,
        module_paths: Vec<String>,
        original_names: Vec<String>,
    ) -> Self {
        Self {
            emitted_token: emitted_token.into(),
            module_instances,
            module_paths,
            original_names,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CssModuleTokenCollisionV0 {
    pub emitted_token: String,
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_paths")]
    pub module_instances: Vec<ModuleInstanceKeyV0>,
    pub module_paths: Vec<String>,
    pub original_names: Vec<String>,
    pub observed_emission_paths: Vec<&'static str>,
    pub path_scope: CssModuleTokenCollisionPathScopeV0,
}

impl CssModuleTokenCollisionV0 {
    pub fn new(
        ownership: CssModuleTokenOwnershipV0,
        observed_emission_paths: Vec<&'static str>,
        path_scope: CssModuleTokenCollisionPathScopeV0,
    ) -> Self {
        Self {
            emitted_token: ownership.emitted_token,
            module_instances: ownership.module_instances,
            module_paths: ownership.module_paths,
            original_names: ownership.original_names,
            observed_emission_paths,
            path_scope,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CssModuleTokenInterfaceMismatchV0 {
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_path")]
    pub module_instance: ModuleInstanceKeyV0,
    pub module_path: String,
    pub original_name: String,
    pub promised_token: String,
    pub emitted_token: String,
}

impl CssModuleTokenInterfaceMismatchV0 {
    pub fn new(
        module_instance: ModuleInstanceKeyV0,
        module_path: impl Into<String>,
        original_name: impl Into<String>,
        promised_token: impl Into<String>,
        emitted_token: impl Into<String>,
    ) -> Self {
        Self {
            module_instance,
            module_path: module_path.into(),
            original_name: original_name.into(),
            promised_token: promised_token.into(),
            emitted_token: emitted_token.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CssModuleTokenOwnershipCensusV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub scope: &'static str,
    pub emission_path: &'static str,
    pub complete: bool,
    pub modeled_preimage_count: usize,
    pub emitted_token_count: usize,
    pub token_ownerships: Vec<CssModuleTokenOwnershipV0>,
    pub module_token_collision_count: usize,
    pub module_token_collisions: Vec<CssModuleTokenCollisionV0>,
    pub unattributed_emitted_tokens: Vec<String>,
    pub interface_mismatches: Vec<CssModuleTokenInterfaceMismatchV0>,
    pub unavailable_reasons: Vec<String>,
}

impl CssModuleTokenOwnershipCensusV0 {
    pub fn new(
        emission_path: &'static str,
        modeled_preimage_count: usize,
        token_ownerships: Vec<CssModuleTokenOwnershipV0>,
        module_token_collisions: Vec<CssModuleTokenCollisionV0>,
        unattributed_emitted_tokens: Vec<String>,
        interface_mismatches: Vec<CssModuleTokenInterfaceMismatchV0>,
    ) -> Self {
        let module_token_collision_count = module_token_collisions.len();
        let emitted_token_count = token_ownerships.len() + unattributed_emitted_tokens.len();
        Self {
            schema_version: "0",
            product: "omena-query.css-module-token-ownership-census",
            scope: "bundleEmission",
            emission_path,
            complete: unattributed_emitted_tokens.is_empty(),
            modeled_preimage_count,
            emitted_token_count,
            token_ownerships,
            module_token_collision_count,
            module_token_collisions,
            unattributed_emitted_tokens,
            interface_mismatches,
            unavailable_reasons: Vec::new(),
        }
    }

    pub fn unavailable(emission_path: &'static str, reason: impl Into<String>) -> Self {
        Self {
            schema_version: "0",
            product: "omena-query.css-module-token-ownership-census",
            scope: "bundleEmission",
            emission_path,
            complete: false,
            modeled_preimage_count: 0,
            emitted_token_count: 0,
            token_ownerships: Vec::new(),
            module_token_collision_count: 0,
            module_token_collisions: Vec::new(),
            unattributed_emitted_tokens: Vec::new(),
            interface_mismatches: Vec::new(),
            unavailable_reasons: vec![reason.into()],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformStrictPolicyEventV0 {
    pub pass_id: String,
    pub reasons: Vec<TransformStrictPolicyReasonV0>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformStrictPolicySummaryV0 {
    pub profile_id: Option<String>,
    pub refused_count: usize,
    pub rolled_back_count: usize,
    pub refusal_reasons: Vec<TransformStrictPolicyEventV0>,
    pub rollback_reasons: Vec<TransformStrictPolicyEventV0>,
}

impl TransformStrictPolicySummaryV0 {
    pub fn for_profile(profile_id: &str) -> Self {
        Self {
            profile_id: Some(profile_id.to_string()),
            ..Self::default()
        }
    }

    pub fn record_refusal(
        &mut self,
        pass_id: impl Into<String>,
        reasons: Vec<TransformStrictPolicyReasonV0>,
    ) {
        self.refusal_reasons.push(TransformStrictPolicyEventV0 {
            pass_id: pass_id.into(),
            reasons,
        });
        self.refused_count = self.refusal_reasons.len();
    }

    pub fn record_rollback(
        &mut self,
        pass_id: impl Into<String>,
        reasons: Vec<TransformStrictPolicyReasonV0>,
    ) {
        self.rollback_reasons.push(TransformStrictPolicyEventV0 {
            pass_id: pass_id.into(),
            reasons,
        });
        self.rolled_back_count = self.rollback_reasons.len();
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClosedWorldAdmissionTierV0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformClosedWorldAdmissionEventV0 {
    pub pass_id: String,
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_optional_path")]
    pub module_instance: Option<ModuleInstanceKeyV0>,
    pub reasons: Vec<TransformStrictPolicyReasonV0>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformClosedWorldAdmissionSummaryV0 {
    pub refused_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence_scope: Option<&'static str>,
    pub refusal_reasons: Vec<TransformClosedWorldAdmissionEventV0>,
}

impl TransformClosedWorldAdmissionSummaryV0 {
    pub fn record_refusal(
        &mut self,
        pass_id: impl Into<String>,
        module_instance: Option<ModuleInstanceKeyV0>,
        reasons: Vec<TransformStrictPolicyReasonV0>,
    ) {
        self.refusal_reasons
            .push(TransformClosedWorldAdmissionEventV0 {
                pass_id: pass_id.into(),
                module_instance,
                reasons,
            });
        self.refused_count = self.refusal_reasons.len();
    }
}

/// Trust carried by an admitted transform decision.
///
/// This is descriptive evidence for default and other non-strict profiles. The
/// enum itself never participates in admission. An opt-in strict profile may
/// separately enforce the underlying typed obligations while leaving the base
/// admission predicate unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransformSemanticGuaranteeTierV0 {
    L0Observed,
    WinnerEqualityObserved {
        axes: Vec<TransformWinnerEqualityAxisV0>,
    },
    Absent {
        reasons: Vec<TransformWinnerEqualityAbsenceV0>,
    },
}

impl RollbackReceiptV0 {
    pub fn preserves_rejected_input(&self) -> bool {
        self.restorable == RollbackScopeV0::RejectPreservedInput
            && self.output_preserved_content_signature.as_deref()
                == Some(self.input_content_signature.as_str())
    }

    pub fn covers_inverse_patch(
        &self,
        inverse_patch_count: usize,
        input_content_signature: &str,
    ) -> bool {
        self.restorable == RollbackScopeV0::InversePatch
            && self.attempted_mutation_count == Some(inverse_patch_count)
            && self.input_content_signature == input_content_signature
            && self.output_preserved_content_signature.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransformDecision {
    Applied {
        outcome: TransformPassExecutionOutcomeV0,
        rollback_receipt: RollbackReceiptV0,
        #[serde(skip_serializing_if = "Option::is_none")]
        semantic_guarantee_tier: Option<TransformSemanticGuaranteeTierV0>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        discharge_evidence: Vec<TransformDischargeEvidenceV0>,
    },
    NoChange {
        reason: TransformNoChangeReasonV0,
        outcome: TransformPassExecutionOutcomeV0,
    },
    Blocked {
        reason: TransformBlockedReasonV0,
        outcome: TransformPassExecutionOutcomeV0,
    },
    Rejected {
        reason: TransformRejectionReasonV0,
        outcome: TransformPassExecutionOutcomeV0,
        rollback_receipt: RollbackReceiptV0,
    },
}

impl TransformDecision {
    pub fn compatibility_outcome(&self) -> &TransformPassExecutionOutcomeV0 {
        match self {
            Self::Applied { outcome, .. }
            | Self::NoChange { outcome, .. }
            | Self::Blocked { outcome, .. }
            | Self::Rejected { outcome, .. } => outcome,
        }
    }

    pub fn into_compatibility_outcome(self) -> TransformPassExecutionOutcomeV0 {
        match self {
            Self::Applied { outcome, .. }
            | Self::NoChange { outcome, .. }
            | Self::Blocked { outcome, .. }
            | Self::Rejected { outcome, .. } => outcome,
        }
    }

    pub fn rollback_receipt(&self) -> Option<&RollbackReceiptV0> {
        match self {
            Self::Applied {
                rollback_receipt, ..
            }
            | Self::Rejected {
                rollback_receipt, ..
            } => Some(rollback_receipt),
            Self::NoChange { .. } | Self::Blocked { .. } => None,
        }
    }

    pub fn semantic_guarantee_tier(&self) -> Option<&TransformSemanticGuaranteeTierV0> {
        match self {
            Self::Applied {
                semantic_guarantee_tier,
                ..
            } => semantic_guarantee_tier.as_ref(),
            Self::NoChange { .. } | Self::Blocked { .. } | Self::Rejected { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformProvenanceDerivationForestV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub root_count: usize,
    pub node_count: usize,
    pub nodes: Vec<TransformProvenanceDerivationNodeV0>,
}

impl TransformProvenanceDerivationForestV0 {
    pub fn evidence_graph(&self) -> Result<EvidenceGraphV0, EvidenceGraphBuildErrorV0> {
        build_evidence_graph_from_edges_v0(
            self.nodes
                .iter()
                .map(TransformProvenanceDerivationNodeV0::evidence_node_seed),
            self.nodes
                .iter()
                .map(TransformProvenanceDerivationNodeV0::evidence_demand_edge),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformProvenanceDerivationNodeV0 {
    pub node_index: usize,
    pub parent_index: Option<usize>,
    pub pass_id: &'static str,
    pub status: TransformPassRuntimeStatus,
    pub input_byte_len: usize,
    pub output_byte_len: usize,
    pub source_span_start: usize,
    pub source_span_end: usize,
    pub generated_span_start: usize,
    pub generated_span_end: usize,
    pub mutation_spans: Vec<TransformProvenanceMutationSpanV0>,
    pub mutation_count: usize,
    pub provenance_preserved: bool,
    pub detail: &'static str,
}

impl TransformProvenanceDerivationNodeV0 {
    pub fn evidence_node_key(&self) -> EvidenceNodeKeyV0 {
        EvidenceNodeKeyV0::new(
            TRANSFORM_PROVENANCE_NODE_EVIDENCE_QUERY_V0,
            format!("{}#{}", self.pass_id, self.node_index),
        )
    }

    pub fn evidence_node_seed(&self) -> EvidenceNodeSeedV0 {
        EvidenceNodeSeedV0::new(
            self.evidence_node_key(),
            vec![
                ["pass:", self.pass_id].concat(),
                ["detail:", self.detail].concat(),
                ["mutationCount:", self.mutation_count.to_string().as_str()].concat(),
                [
                    "provenancePreserved:",
                    self.provenance_preserved.to_string().as_str(),
                ]
                .concat(),
            ],
            GuaranteeKindV0::for_label_less_family(),
        )
    }

    pub fn evidence_demand_edge(&self) -> EvidenceDemandEdgeV0 {
        EvidenceDemandEdgeV0::new(
            TRANSFORM_PROVENANCE_NODE_EVIDENCE_QUERY_V0,
            self.evidence_node_key(),
            TRANSFORM_EVIDENCE_EDGE_KIND_V0,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformProvenanceMutationSpanV0 {
    pub source_span_start: usize,
    pub source_span_end: usize,
    pub generated_span_start: usize,
    pub generated_span_end: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_key: Option<StableNodeKeyU64V0>,
}

/// Counts incremental lex-splice outcomes inside a transform execution.
///
/// A fallback is conservative: the cache declines to reuse token ranges and the
/// next consumer re-lexes the generated source normally.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformLexCacheSpliceTelemetryV0 {
    /// Number of generated token streams inserted through bounded splicing.
    pub splice_hit_count: u64,
    /// Number of active-cache attempts that intentionally fell back to full re-lex.
    pub full_relex_fallback_count: u64,
    /// Fallbacks caused by invalid or non-projectable mutation windows.
    pub window_derivation_fallback_count: u64,
    /// Fallbacks where the safe restart window covers the full generated output.
    pub full_output_window_fallback_count: u64,
    /// Fallbacks caused by token offset arithmetic or projection failure.
    pub token_offset_fallback_count: u64,
}

/// Counts structural IR transaction outcomes that matter for String-currency
/// retirement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct TransformStructuralIrTransactionTelemetryV0 {
    pub transaction_commit_count: u64,
    pub ir_metadata_refresh_count: u64,
    pub ir_transaction_commit_count: u64,
    pub ir_materialization_count: u64,
    pub ir_mutation_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformSemanticObservationKeyAxisV0 {
    Selector,
    Property,
    Context,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformSemanticObservationValueAxisV0 {
    Value,
    Important,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformSemanticObservationOrderingRuleV0 {
    SourceOrder,
    ImportantPrecedence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformSemanticUnobservedAxisV0 {
    InterSelectorSpecificityCompetition,
    CascadeLayerOrder,
    Origin,
    ScopeProximity,
    DomDependentMatching,
    Inheritance,
    CustomPropertyEnvironment,
    AnimationAndTransition,
    NonStyleRuleDeclarationCarriers,
    IntraRuleDeclarationOrdering,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformSemanticPreservationClaimScopeV0 {
    ObservedSurfaceOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransformSemanticPreservationVocabularyReviewV0 {
    DeferredUntilFullCascadeObservation,
}

/// Declares exactly which semantic projection the transform guard compares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformSemanticObservationSurfaceV0 {
    pub key_axes: Vec<TransformSemanticObservationKeyAxisV0>,
    pub value_axes: Vec<TransformSemanticObservationValueAxisV0>,
    pub ordering_rules: Vec<TransformSemanticObservationOrderingRuleV0>,
    pub unobserved_axes: Vec<TransformSemanticUnobservedAxisV0>,
    pub claim_scope: TransformSemanticPreservationClaimScopeV0,
    pub vocabulary_review: TransformSemanticPreservationVocabularyReviewV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformSemanticPreservationTelemetryV0 {
    pub observed_pass_count: u64,
    pub preserved_pass_count: u64,
    pub blocked_pass_count: u64,
    pub observed_surface: TransformSemanticObservationSurfaceV0,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformDischargeLedgerTelemetryV0 {
    pub lookup_count: u64,
    pub matched_lookup_count: u64,
    pub accepted_stamp_count: u64,
    pub blocked_lookup_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformModuleExportPreservationEvidenceV0 {
    pub pass_id: &'static str,
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_path")]
    pub module_instance: ModuleInstanceKeyV0,
    pub before_premise_digest: String,
    pub after_premise_digest: String,
    pub catalog_schema_id: &'static str,
    pub catalog_content_digest: String,
    pub checked_rule_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformModuleExportPreservationTelemetryV0 {
    pub certificate_construction_count: u64,
    pub checked_token_count: u64,
    pub rejected_certificate_count: u64,
    pub evidence: Vec<TransformModuleExportPreservationEvidenceV0>,
}

impl TransformModuleExportPreservationTelemetryV0 {
    pub fn is_empty(&self) -> bool {
        self.certificate_construction_count == 0
            && self.checked_token_count == 0
            && self.rejected_certificate_count == 0
            && self.evidence.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformExecutionSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub input_byte_len: usize,
    pub output_byte_len: usize,
    pub requested_pass_ids: Vec<&'static str>,
    pub ordered_pass_ids: Vec<&'static str>,
    pub executed_pass_ids: Vec<&'static str>,
    pub planned_only_pass_ids: Vec<&'static str>,
    pub mutation_count: usize,
    pub provenance_preserved: bool,
    pub output_css: String,
    pub css_module_evaluation: Option<TransformModuleEvaluationV0>,
    pub css_import_inlines: Vec<TransformImportInlineV0>,
    pub css_module_composes_exports: Vec<TransformCssModuleComposesResolutionV0>,
    pub design_token_routes: Vec<TransformDesignTokenRouteV0>,
    pub semantic_removals: Vec<TransformSemanticRemovalV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_qualified_shake: Option<TransformModuleQualifiedShakeSummaryV0>,
    pub cascade_proof_obligations: TransformCascadeProofObligationReportV0,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub winner_equality_obligations: Vec<TransformWinnerEqualityObligationV0>,
    pub provenance_derivation_forest: TransformProvenanceDerivationForestV0,
    pub structural_ir_transaction_telemetry: TransformStructuralIrTransactionTelemetryV0,
    pub semantic_preservation_telemetry: TransformSemanticPreservationTelemetryV0,
    pub discharge_ledger_telemetry: TransformDischargeLedgerTelemetryV0,
    #[serde(skip_serializing_if = "TransformModuleExportPreservationTelemetryV0::is_empty")]
    pub module_export_preservation_telemetry: TransformModuleExportPreservationTelemetryV0,
    pub strict_policy: TransformStrictPolicySummaryV0,
    pub closed_world_admission: TransformClosedWorldAdmissionSummaryV0,
    pub decisions: Vec<TransformDecision>,
    pub outcomes: Vec<TransformPassExecutionOutcomeV0>,
    pub pass_plan: TransformPassPlanV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformModuleQualifiedShakeSummaryV0 {
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_path")]
    pub module_instance: ModuleInstanceKeyV0,
    pub removed_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransformModuleQualifiedExecutionErrorV0 {
    UnknownModuleInstance {
        module_instance: ModuleInstanceKeyV0,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformCascadeProofObligationReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub obligation_count: usize,
    pub accepted_count: usize,
    pub blocked_count: usize,
    pub checked_pass_ids: Vec<&'static str>,
    pub obligations: Vec<TransformCascadeProofObligationV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformCascadeProofObligationV0 {
    pub pass_id: &'static str,
    pub proof_product: &'static str,
    pub accepted: bool,
    pub blocked_reason: Option<String>,
    pub provenance_preserved: bool,
    pub cascade_safe_witness: String,
    pub source_span_start: Option<usize>,
    pub source_span_end: Option<usize>,
    pub checked_obligations: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_smt_input: Option<CanonicalSmtInputV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discharge_ledger_lookup: Option<DischargeLedgerLookupV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discharge_evidence: Option<TransformDischargeEvidenceV0>,
    pub proof_payload: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformSemanticRemovalV0 {
    pub pass_id: &'static str,
    pub symbol_kind: &'static str,
    pub name: String,
    pub source_span_start: usize,
    pub source_span_end: usize,
    pub reason: &'static str,
    pub certainty: &'static str,
    pub derivation_steps: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TransformSemanticRemovalCandidate {
    pub(crate) symbol_kind: &'static str,
    pub(crate) name: String,
    pub(crate) source_span_start: usize,
    pub(crate) source_span_end: usize,
    pub(crate) reason: &'static str,
}

impl TransformSemanticRemovalCandidate {
    pub(crate) fn into_public(self, pass_id: &'static str) -> TransformSemanticRemovalV0 {
        TransformSemanticRemovalV0 {
            pass_id,
            symbol_kind: self.symbol_kind,
            name: self.name,
            source_span_start: self.source_span_start,
            source_span_end: self.source_span_end,
            reason: self.reason,
            certainty: "high",
            derivation_steps: vec![
                "closedStyleWorld",
                "reachableRootSetComputed",
                "symbolNotMarkedReachable",
                "sourceRangeRemoved",
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformIncrementalExecutionSummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub incremental_engine: &'static str,
    pub query_model: &'static str,
    pub reuse_policy: &'static str,
    pub reused_previous_execution: bool,
    pub incremental_plan: IncrementalComputationPlanV0,
    pub next_snapshot: IncrementalSnapshotV0,
    pub execution: TransformExecutionSummaryV0,
    pub ready_surfaces: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformCascadeSafetyFuzzCaseV0 {
    pub seed: u64,
    pub pass_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformCascadeSafetyFuzzResultV0 {
    pub seed: u64,
    pub pass_count: usize,
    pub requested_pass_ids: Vec<&'static str>,
    pub executed_pass_ids: Vec<&'static str>,
    pub output_byte_len: usize,
    pub output_token_count: usize,
    pub output_error_count: usize,
    pub provenance_node_count: usize,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformFuzzSeedReportV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub case_count: usize,
    pub passed_count: usize,
    pub failed_count: usize,
    pub results: Vec<TransformCascadeSafetyFuzzResultV0>,
}

pub use omena_cascade::SupportsSyntaxV0;

/// Native result of resolving an actual query. It does not round-trip through
/// user-supplied TransformExecutionContextV0 JSON. Prefix removal requires
/// both a property and its exact value form, in addition to the cascade proof.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformTargetSyntaxPolicyV0 {
    pub supports: SupportsSyntaxV0,
    pub selector_is: bool,
    pub selector_where: bool,
    pub selector_has: bool,
    pub space_rgb: bool,
    pub any_color_scheme: bool,
    pub known_targets: bool,
    pub broad_prefix_fallback: bool,
    pub unprefixed_properties:
        std::collections::BTreeSet<omena_syntax::ident::CanonicalStandardPropertyNameV0>,
    pub unprefixed_values: std::collections::BTreeSet<String>,
    pub required_prefixes: std::collections::BTreeSet<String>,
    pub prefixed_display_values: std::collections::BTreeSet<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TransformExecutionContextV0 {
    /// A negative request is a veto. A positive request is never a proof.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_style_world: Option<bool>,
    pub drop_dark_mode_media_queries: bool,
    pub supports_target_capability: Option<SupportsTargetCapabilityV0>,
    pub vendor_prefix_policy: Option<TransformVendorPrefixPolicyV0>,
    #[serde(skip)]
    pub resolved_target_syntax: Option<std::sync::Arc<TransformTargetSyntaxPolicyV0>>,
    pub reachable_class_names: Vec<String>,
    pub reachable_keyframe_names: Vec<String>,
    pub reachable_value_names: Vec<String>,
    pub reachable_custom_property_names: Vec<AuthoredPropertyTextV0>,
    /// Failed identity issuance invalidates derived evaluation before any pass can mutate.
    /// Deserializing this refusal data cannot issue a node identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_key_issuance_error: Option<omena_transform_cst::StableNodeKeyCollisionErrorV0>,
    /// Issued only by native preparation from resolved source inputs.
    #[serde(skip)]
    pub prepared_stylesheet: Option<crate::PreparedStylesheetV0>,
    /// Current assembly only. Never accept an externally supplied census.
    #[serde(skip)]
    pub cascade_peers: Option<crate::CascadePeersV0>,
    pub scss_module_evaluation: Option<TransformModuleEvaluationV0>,
    pub less_module_evaluation: Option<TransformModuleEvaluationV0>,
    pub import_inlines: Vec<TransformImportInlineV0>,
    /// Identity root shared by the linked CSS emitter and its JS projection.
    /// It never grants access to the filesystem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_workspace_root: Option<String>,
    /// A host has already projected the module bindings. Emit the remaining
    /// stylesheet without the compile-time ICSS export blocks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emit_module_css: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preprocessed_css_paths: Option<Vec<String>>,
    pub class_name_rewrites: Vec<TransformClassNameRewriteV0>,
    pub css_module_composes_resolutions: Vec<TransformCssModuleComposesResolutionV0>,
    pub css_module_value_resolutions: Vec<TransformCssModuleValueResolutionV0>,
    pub design_token_routes: Vec<TransformDesignTokenRouteV0>,
    /// Complete declarations outside the transformed stylesheet that may
    /// participate in the cascade. Absence keeps winner trust fail-closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cascade_environment: Option<TransformCascadeEnvironmentV0>,
}

impl TransformExecutionContextV0 {
    pub(crate) fn supports_assumption(&self) -> omena_cascade::StaticSupportsAssumptionV0 {
        use omena_cascade::StaticSupportsAssumptionV0 as A;
        match (
            &self.resolved_target_syntax,
            self.supports_target_capability,
        ) {
            (Some(policy), features) => A::Resolved {
                features: features.unwrap_or_default(),
                syntax: policy.supports,
            },
            (None, Some(features)) => A::TargetCapability(features),
            (None, None) => A::ModernBrowser,
        }
    }

    /// Caller-supplied symbol lists are not an upper bound on program uses.
    /// Preserve all other controls when crossing an unverified boundary.
    pub fn without_usage_authority(mut self) -> Self {
        self.reachable_class_names.clear();
        self.reachable_keyframe_names.clear();
        self.reachable_value_names.clear();
        self.reachable_custom_property_names.clear();
        self
    }
}

impl PartialEq for TransformExecutionContextV0 {
    fn eq(&self, other: &Self) -> bool {
        self.closed_style_world == other.closed_style_world
            && self.drop_dark_mode_media_queries == other.drop_dark_mode_media_queries
            && self.supports_target_capability == other.supports_target_capability
            && self.vendor_prefix_policy == other.vendor_prefix_policy
            && self.resolved_target_syntax == other.resolved_target_syntax
            && self.reachable_class_names == other.reachable_class_names
            && self.reachable_keyframe_names == other.reachable_keyframe_names
            && self.reachable_value_names == other.reachable_value_names
            && authored_custom_property_sequences_same(
                &self.reachable_custom_property_names,
                &other.reachable_custom_property_names,
            )
            && self.node_key_issuance_error == other.node_key_issuance_error
            && self.prepared_stylesheet == other.prepared_stylesheet
            && self.cascade_peers == other.cascade_peers
            && self.scss_module_evaluation == other.scss_module_evaluation
            && self.less_module_evaluation == other.less_module_evaluation
            && self.emit_module_css == other.emit_module_css
            && self.preprocessed_css_paths == other.preprocessed_css_paths
            && self.bundle_workspace_root == other.bundle_workspace_root
            && self.import_inlines == other.import_inlines
            && self.class_name_rewrites == other.class_name_rewrites
            && self.css_module_composes_resolutions == other.css_module_composes_resolutions
            && self.css_module_value_resolutions == other.css_module_value_resolutions
            && self.design_token_routes == other.design_token_routes
            && self.cascade_environment == other.cascade_environment
    }
}

impl Eq for TransformExecutionContextV0 {}

fn authored_custom_property_sequences_same(
    left: &[AuthoredPropertyTextV0],
    right: &[AuthoredPropertyTextV0],
) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.to_custom_key() == right.to_custom_key())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TransformCascadeEnvironmentV0 {
    /// Global source-order coordinate assigned to the first declaration in
    /// the transformed stylesheet.
    pub stylesheet_source_order_base: u32,
    pub declarations: Vec<TransformCascadeEnvironmentDeclarationV0>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformCascadeEnvironmentDeclarationV0 {
    pub declaration_id: String,
    pub selector: String,
    pub property: AuthoredPropertyTextV0,
    pub value: String,
    pub origin: CascadeOriginV0,
    pub important: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_rank: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_proximity: Option<u32>,
    pub source_order: u32,
}

impl PartialEq for TransformCascadeEnvironmentDeclarationV0 {
    fn eq(&self, other: &Self) -> bool {
        self.declaration_id == other.declaration_id
            && self.selector == other.selector
            && self
                .property
                .to_property_name()
                .same_as(&other.property.to_property_name())
            && self.value == other.value
            && self.origin == other.origin
            && self.important == other.important
            && self.layer_rank == other.layer_rank
            && self.scope_proximity == other.scope_proximity
            && self.source_order == other.source_order
    }
}

impl Eq for TransformCascadeEnvironmentDeclarationV0 {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformVendorPrefixPolicyV0 {
    pub webkit: bool,
    pub moz: bool,
    pub ms: bool,
}

impl TransformVendorPrefixPolicyV0 {
    pub const fn none() -> Self {
        Self {
            webkit: false,
            moz: false,
            ms: false,
        }
    }

    pub const fn conservative() -> Self {
        Self {
            webkit: true,
            moz: true,
            ms: true,
        }
    }

    pub const fn is_empty(self) -> bool {
        !(self.webkit || self.moz || self.ms)
    }

    pub fn allows_prefix(self, prefixed_name: &str) -> bool {
        if prefixed_name.starts_with("-webkit-") {
            return self.webkit;
        }
        if prefixed_name.starts_with("-moz-") {
            return self.moz;
        }
        if prefixed_name.starts_with("-ms-") {
            return self.ms;
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformModuleEvaluationV0 {
    pub evaluator: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_output_source: Option<String>,
    pub evaluated_css: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_edit_output: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_replacements: Vec<TransformModuleEvaluationNativeReplacementV0>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_edits: Vec<TransformModuleEvaluationNativeEditV0>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oracle: Option<TransformModuleEvaluationOracleV0>,
}

impl TransformModuleEvaluationV0 {
    pub fn declares_native_product_output(&self) -> bool {
        self.product_output_source
            .as_deref()
            .is_some_and(|source| source == "nativeEditOutput")
    }

    // HONESTY NOTE: `divergence_count == 0` is a value-WELL-FORMEDNESS self-check on the
    // native-edit output (every native-emitted declaration value canonically round-trips), NOT a
    // differential against an external SCSS/Less compiler. So this gate means "native output is
    // self-consistent and value-preserving", NOT "native agrees with dart-sass/lessc". External
    // agreement is witnessed separately by the `externalDifferential` gate
    // (`scripts/check-rust-omena-diff-test-external-corpus-differential.ts`, pinned dart-sass/lessc) over
    // its covered fixture slices only; this self-check stays the cheap inner oracle for every
    // evaluated candidate, and the production rail remains a self-comparison.
    pub fn oracle_allows_native_product_output(&self) -> bool {
        self.oracle.as_ref().is_some_and(|oracle| {
            oracle.mode == "oracleOnly"
                && oracle.divergence_count == 0
                && oracle.all_legacy_declaration_values_preserved
        })
    }

    pub fn may_consume_native_product_output(&self) -> bool {
        self.declares_native_product_output() && self.oracle_allows_native_product_output()
    }

    // NOTE: the "retained oracle" here is the retained product-output string (`evaluated_css`),
    // which in the production rail is itself native-derived — so this is a byte-equality
    // self-consistency check between two native-derived strings, not a comparison to an
    // independent external evaluator.
    pub fn native_output_matches_retained_oracle(&self, native_output: &str) -> bool {
        self.oracle
            .as_ref()
            .is_some_and(|_| native_output == self.evaluated_css)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformModuleEvaluationNativeReplacementV0 {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendered_value: Option<String>,
    pub abstract_value: AbstractCssValueV0,
    pub abstract_value_kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformModuleEvaluationNativeEditV0 {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
    pub edit_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abstract_value: Option<AbstractCssValueV0>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abstract_value_kind: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TransformModuleEvaluationOracleV0 {
    pub mode: String,
    pub product_output_source: String,
    pub legacy_declaration_value_count: usize,
    pub abstract_value_count: usize,
    pub exact_value_count: usize,
    pub raw_value_count: usize,
    pub bottom_value_count: usize,
    pub top_value_count: usize,
    pub divergence_count: usize,
    pub all_legacy_declaration_values_preserved: bool,
    pub native_replacement_count: usize,
    pub native_replacement_legacy_reflection_count: usize,
    pub native_replacement_legacy_unreflected_count: usize,
    pub native_value_reference_count: usize,
    pub native_resolved_value_count: usize,
    pub native_raw_value_count: usize,
    pub native_top_value_count: usize,
    pub native_cycle_count: usize,
    pub native_fuel_exhausted_count: usize,
    pub native_unresolved_reference_count: usize,
    pub native_unsupported_dynamic_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformImportInlineV0 {
    pub import_source: String,
    pub replacement_css: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransformLessInlineLiteralPlaceholderV0 {
    pub placeholder: String,
    pub literal_css: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformClassNameRewriteV0 {
    pub original_name: String,
    pub rewritten_name: String,
}

/// Module-qualified CSS Modules rewrite input.
///
/// Consumers that need different rewrites for identical class spellings in
/// different modules use this carrier instead of flattening those rewrites
/// into [`TransformExecutionContextV0::class_name_rewrites`]. The module key is
/// compared before the canonical class-name key. Under an equal compound key,
/// the consumer-supplied record is the first witness and wins independently of
/// raw spelling or later presentation sorting.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct TransformModuleCssModuleContextV0 {
    pub module_instance: ModuleInstanceKeyV0,
    pub class_name_rewrites: Vec<TransformClassNameRewriteV0>,
    pub composes_resolutions: Vec<TransformCssModuleComposesResolutionV0>,
}

impl TransformModuleCssModuleContextV0 {
    pub fn new(module_instance: ModuleInstanceKeyV0) -> Self {
        Self {
            module_instance,
            class_name_rewrites: Vec::new(),
            composes_resolutions: Vec::new(),
        }
    }

    pub fn with_class_name_rewrites(
        mut self,
        class_name_rewrites: Vec<TransformClassNameRewriteV0>,
    ) -> Self {
        self.class_name_rewrites = class_name_rewrites;
        self
    }

    pub fn with_composes_resolutions(
        mut self,
        composes_resolutions: Vec<TransformCssModuleComposesResolutionV0>,
    ) -> Self {
        self.composes_resolutions = composes_resolutions;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformCssModuleComposesResolutionV0 {
    pub local_class_name: String,
    pub exported_class_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformCssModuleValueResolutionV0 {
    pub local_name: String,
    pub resolved_value: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformDesignTokenRouteV0 {
    pub token_name: AuthoredPropertyTextV0,
    pub routed_value: String,
}

impl PartialEq for TransformDesignTokenRouteV0 {
    fn eq(&self, other: &Self) -> bool {
        self.token_name.to_custom_key() == other.token_name.to_custom_key()
            && self.routed_value == other.routed_value
    }
}

impl Eq for TransformDesignTokenRouteV0 {}

#[cfg(test)]
mod authored_property_identity_tests {
    use super::*;

    #[test]
    fn winner_equality_affected_pair_identity_uses_sealed_property_keys() {
        let pair = |property: &str| TransformWinnerEqualityAffectedPairV0 {
            element_signature: ElementSignature::concrete(
                None::<String>,
                None::<String>,
                ["button"],
            ),
            property: AuthoredPropertyTextV0::new(property),
        };

        assert_eq!(pair("COLOR"), pair(r"C\4f LOR"));
        assert_ne!(pair("--foo"), pair("--FOO"));
    }

    #[test]
    fn execution_context_identity_uses_custom_property_keys() {
        let context = |property: &str| TransformExecutionContextV0 {
            reachable_custom_property_names: vec![AuthoredPropertyTextV0::new(property)],
            ..TransformExecutionContextV0::default()
        };

        assert_eq!(context(r"--f\6f o"), context("--foo"));
        assert_ne!(context("--foo"), context("--FOO"));
    }

    #[test]
    fn cascade_environment_declaration_identity_uses_sealed_property_keys() {
        let declaration = |property: &str| TransformCascadeEnvironmentDeclarationV0 {
            declaration_id: "declaration".to_string(),
            selector: ".button".to_string(),
            property: AuthoredPropertyTextV0::new(property),
            value: "red".to_string(),
            origin: CascadeOriginV0::Author,
            important: false,
            layer_rank: None,
            scope_proximity: None,
            source_order: 0,
        };

        assert_eq!(declaration("COLOR"), declaration(r"C\4f LOR"));
        assert_ne!(declaration("--foo"), declaration("--FOO"));
    }

    #[test]
    fn design_token_route_identity_uses_custom_property_keys() {
        let route = |name: &str| TransformDesignTokenRouteV0 {
            token_name: AuthoredPropertyTextV0::new(name),
            routed_value: "red".to_string(),
        };

        assert_eq!(route(r"--f\6f o"), route("--foo"));
        assert_ne!(route("--foo"), route("--FOO"));
    }
}

#[cfg(test)]
mod evidence_graph_tests {
    use super::*;
    use omena_cascade::{
        CascadeKey, CascadeValue, LayerOrdinal, OpenWorldTieEvidence, Specificity,
        cascade_property, normalized_layer_rank,
    };

    fn winner_equality_test_declaration(
        id: &str,
        value: &str,
        source_order: u32,
    ) -> CascadeDeclaration {
        CascadeDeclaration {
            id: id.to_string(),
            property: omena_syntax::ident::AuthoredPropertyTextV0::new("color"),
            property_key: omena_syntax::ident::PropertyNameV0::standard("color").canonical_key(),
            value: CascadeValue::Literal(value.to_string()),
            key: CascadeKey::new(
                CascadeLevel::AuthorNormal,
                normalized_layer_rank(false, LayerOrdinal::new(0)),
                0,
                Specificity::new(0, 1, 0),
                source_order,
            ),
            open_world_tie_evidence: OpenWorldTieEvidence::NONE,
            specificity_exactness: omena_cascade::SpecificityExactnessV0::Exact,
        }
    }

    #[test]
    fn winner_equality_witness_consumes_the_cascade_authority_outcome() -> Result<(), String> {
        let outcome = cascade_property(
            [
                winner_equality_test_declaration("earlier", "red", 0),
                winner_equality_test_declaration("later", "blue", 1),
            ],
            "color",
        );
        let witness = TransformWinnerEqualityWitnessV0::from_cascade_outcome(&outcome)
            .ok_or_else(|| "the closed cascade should have a definite winner".to_string())?;

        assert_eq!(witness.winner.id, "later");
        assert_eq!(
            witness.proof,
            CascadeProof::from_declaration(&witness.winner)
        );
        Ok(())
    }

    #[test]
    fn winner_equality_witness_stays_absent_for_non_definite_outcomes() {
        assert!(
            TransformWinnerEqualityWitnessV0::from_cascade_outcome(&CascadeOutcome::Top).is_none()
        );
        assert!(
            TransformWinnerEqualityWitnessV0::from_cascade_outcome(&CascadeOutcome::Inherit)
                .is_none()
        );
    }

    #[test]
    fn winner_equality_trust_records_name_covered_axes() -> Result<(), serde_json::Error> {
        let tier = TransformSemanticGuaranteeTierV0::WinnerEqualityObserved {
            axes: vec![
                TransformWinnerEqualityAxisV0::CascadeLevel,
                TransformWinnerEqualityAxisV0::LayerRank,
            ],
        };

        assert_eq!(
            serde_json::to_value(tier)?,
            serde_json::json!({
                "kind": "winnerEqualityObserved",
                "axes": ["cascadeLevel", "layerRank"]
            })
        );
        Ok(())
    }

    #[test]
    fn winner_equality_absence_names_the_undriven_level() -> Result<(), serde_json::Error> {
        let tier = TransformSemanticGuaranteeTierV0::Absent {
            reasons: vec![TransformWinnerEqualityAbsenceV0 {
                axis: TransformWinnerEqualityAxisV0::CascadeLevel,
                reason: TransformWinnerEqualityAbsenceReasonV0::DriverUnavailable {
                    level: Some(CascadeLevel::Animation),
                },
            }],
        };

        assert_eq!(
            serde_json::to_value(tier)?,
            serde_json::json!({
                "kind": "absent",
                "reasons": [{
                    "axis": "cascadeLevel",
                    "reason": {
                        "kind": "driverUnavailable",
                        "level": "animation"
                    }
                }]
            })
        );
        Ok(())
    }

    #[test]
    fn transform_outcome_evidence_graph_preserves_public_shape() -> Result<(), serde_json::Error> {
        let outcome = TransformPassExecutionOutcomeV0 {
            pass_id: "number-compression",
            status: TransformPassRuntimeStatus::Applied,
            input_byte_len: 32,
            output_byte_len: 28,
            mutation_count: 1,
            provenance_preserved: true,
            detail: "fixture pass",
        };

        let before = serde_json::to_value(&outcome)?;
        let node = outcome.evidence_node_seed();
        let graph = build_evidence_graph_from_edges_v0([node], [outcome.evidence_demand_edge()])
            .map_err(|_| serde::ser::Error::custom("outcome edge must target its node"))?;
        let after = serde_json::to_value(&outcome)?;

        assert_eq!(before, after);
        assert_eq!(graph.nodes.len(), 1);
        assert_eq!(graph.nodes[0].key.input_identity, "number-compression");
        assert_eq!(graph.nodes[0].guarantee, GuaranteeKindV0::Floor);
        assert!(
            graph.nodes[0]
                .provenance
                .iter()
                .any(|item| item == "mutationCount:1")
        );
        Ok(())
    }

    #[test]
    fn transform_derivation_forest_evidence_graph_preserves_public_shape()
    -> Result<(), serde_json::Error> {
        let forest = TransformProvenanceDerivationForestV0 {
            schema_version: "0",
            product: "omena-transform-passes.provenance-derivation-forest",
            root_count: 1,
            node_count: 1,
            nodes: vec![TransformProvenanceDerivationNodeV0 {
                node_index: 0,
                parent_index: None,
                pass_id: "comment-strip",
                status: TransformPassRuntimeStatus::Applied,
                input_byte_len: 48,
                output_byte_len: 36,
                source_span_start: 0,
                source_span_end: 12,
                generated_span_start: 0,
                generated_span_end: 0,
                mutation_spans: Vec::new(),
                mutation_count: 1,
                provenance_preserved: true,
                detail: "fixture derivation",
            }],
        };

        let before = serde_json::to_value(&forest)?;
        let graph = forest
            .evidence_graph()
            .map_err(|_| serde::ser::Error::custom("forest edge must target its node"))?;
        let after = serde_json::to_value(&forest)?;

        assert_eq!(before, after);
        assert_eq!(graph.nodes.len(), 1);
        assert_eq!(graph.nodes[0].key.input_identity, "comment-strip#0");
        assert_eq!(graph.nodes[0].guarantee, GuaranteeKindV0::Floor);
        Ok(())
    }
}
