use omena_evidence_graph::{EvidenceNodeKeyV0, GuaranteeKindV0};
use omena_parser::{
    ClosedWorldBundleV0, ModuleInstanceKeyV0, ModuleQualifiedSymbolSetV0, ParserByteSpanV0,
    ParserPositionV0, ParserRangeV0,
};
use omena_query_core::{FactPrecision, fact_precision_from_analysis_precision};
use omena_query_transform_runner::{
    TransformDecision, TransformExecutionContextV0, TransformSemanticGuaranteeTierV0,
    TransformStrictPolicyEventV0, TransformStrictPolicySummaryV0,
};
use omena_syntax::ident::PropertyNameV0;
use serde::Serialize;

use crate::{
    OmenaQueryCascadeAtPositionV0, OmenaQueryClassSiteValueV0,
    OmenaQuerySourcePrecisionReferenceV0, OmenaQueryStyleDiagnosticV0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaQueryExplainAvailabilityV0 {
    Available,
    NotYetAvailable,
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaQueryExplainCapabilityV0 {
    Diagnostic,
    Transform,
    TreeShake,
    Precision,
    Cascade,
    Bundle,
    HoverTrace,
    ClassSite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OmenaQueryExplainSymbolKindV0 {
    Class,
    Keyframes,
    Value,
    CustomProperty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OmenaQueryExplainTargetV0 {
    ClassUsage {
        style_path: String,
        symbol_name: String,
    },
    Diagnostic {
        style_path: String,
        code: String,
        range: ParserRangeV0,
    },
    Transform {
        pass_id: String,
        decision_ordinal: usize,
    },
    TreeShake {
        symbol_kind: OmenaQueryExplainSymbolKindV0,
        symbol_name: String,
    },
    Precision {
        source_path: String,
        variable_name: String,
        reference_byte_offset: usize,
    },
    Cascade {
        style_path: String,
        position: ParserPositionV0,
    },
    Bundle {
        chunk_reference: String,
    },
    HoverTrace {
        document_uri: String,
        position: Option<ParserPositionV0>,
    },
    ClassSite {
        source_path: String,
        site_byte_span: ParserByteSpanV0,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OmenaQueryExplainFactReferenceV0 {
    ClassUsage {
        style_path: String,
        symbol_name: String,
        snapshot: Option<crate::OmenaWorkspaceSnapshotBindingV0>,
    },
    Diagnostic {
        style_path: String,
        code: String,
        range: ParserRangeV0,
        evidence_node_key: EvidenceNodeKeyV0,
    },
    TransformOutcome {
        pass_id: String,
        decision_ordinal: usize,
        evidence_node_key: EvidenceNodeKeyV0,
    },
    ClosedWorldReachability {
        closure_hash: String,
        symbol_kind: OmenaQueryExplainSymbolKindV0,
        symbol_name: String,
        guarantee: GuaranteeKindV0,
    },
    PrecisionFact {
        source_path: String,
        variable_name: String,
        reference_byte_offset: usize,
    },
    CascadeResolution {
        style_path: String,
        position: ParserPositionV0,
        winner_range: Option<ParserRangeV0>,
    },
    CapabilityGate {
        capability: OmenaQueryExplainCapabilityV0,
    },
    HoverResolution {
        document_uri: String,
        position: Option<ParserPositionV0>,
        reason_code: String,
    },
    ClassSiteFact {
        source_path: String,
        site_byte_span: ParserByteSpanV0,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OmenaQueryExplainFactValueV0 {
    ClassUsage {
        status: &'static str,
        reason: &'static str,
        trace_status: &'static str,
    },
    DiagnosticIdentity {
        severity: String,
    },
    ProvenanceLabel {
        label: String,
    },
    TransformDecision {
        decision_kind: &'static str,
        status: String,
        mutation_count: usize,
        provenance_preserved: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        semantic_guarantee_tier: Option<TransformSemanticGuaranteeTierV0>,
        refused_count: usize,
        rolled_back_count: usize,
        refusal_reasons: Vec<TransformStrictPolicyEventV0>,
        rollback_reasons: Vec<TransformStrictPolicyEventV0>,
    },
    ReachabilityMembership {
        reachable: bool,
    },
    PrecisionClassification {
        precision: FactPrecision,
        resolved_tier: String,
    },
    CascadeResolution {
        status: String,
        candidate_count: usize,
        winner_source_order: Option<usize>,
    },
    CapabilityAvailability {
        availability: OmenaQueryExplainAvailabilityV0,
    },
    HoverResolution {
        matched: bool,
        candidate_count: usize,
        definition_count: usize,
    },
    ClassSiteValue {
        value: Box<OmenaQueryClassSiteValueV0>,
    },
}

/// A fact-backed explanation component.
///
/// The fields are intentionally private so callers cannot construct a prose-only
/// explanation without a typed reference.
///
/// ```compile_fail
/// use omena_query::OmenaQueryExplainFactV0;
///
/// let _ = OmenaQueryExplainFactV0 {};
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryExplainFactV0 {
    reference: OmenaQueryExplainFactReferenceV0,
    value: OmenaQueryExplainFactValueV0,
}

impl OmenaQueryExplainFactV0 {
    fn new(
        reference: OmenaQueryExplainFactReferenceV0,
        value: OmenaQueryExplainFactValueV0,
    ) -> Self {
        Self { reference, value }
    }

    pub fn reference(&self) -> &OmenaQueryExplainFactReferenceV0 {
        &self.reference
    }

    pub fn value(&self) -> &OmenaQueryExplainFactValueV0 {
        &self.value
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryExplainSourceSpanV0 {
    source_path: String,
    range: ParserRangeV0,
    fact_reference: OmenaQueryExplainFactReferenceV0,
}

impl OmenaQueryExplainSourceSpanV0 {
    fn new(
        source_path: impl Into<String>,
        range: ParserRangeV0,
        fact_reference: OmenaQueryExplainFactReferenceV0,
    ) -> Self {
        Self {
            source_path: source_path.into(),
            range,
            fact_reference,
        }
    }
}

/// A projection of the already executed query. Resolution of a name,
/// the value of its binding and the outcome at the use site can differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct CascadeComputation {
    #[serde(skip_serializing_if = "Option::is_none")]
    guarded_math: Option<crate::OmenaQueryGuardedMathV0>,
    reference: String,
    range: ParserRangeV0,
    binding_status: Option<&'static str>,
    binding_value: Option<String>,
    computed_status: Option<&'static str>,
    computed_value: Option<String>,
    invalid_at_computed_value_time: bool,
    indeterminate_reason: Option<&'static str>,
    steps: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryExplainResponseV0 {
    #[serde(skip_serializing_if = "Option::is_none")]
    class_usage: Option<Box<crate::style::ClassUsageExplanation>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cascade_computation: Option<CascadeComputation>,
    schema_version: &'static str,
    product: &'static str,
    target: OmenaQueryExplainTargetV0,
    availability: OmenaQueryExplainAvailabilityV0,
    primary_fact: OmenaQueryExplainFactV0,
    supporting_facts: Vec<OmenaQueryExplainFactV0>,
    related_spans: Vec<OmenaQueryExplainSourceSpanV0>,
}

impl OmenaQueryExplainResponseV0 {
    fn new(
        target: OmenaQueryExplainTargetV0,
        availability: OmenaQueryExplainAvailabilityV0,
        primary_fact: OmenaQueryExplainFactV0,
        supporting_facts: Vec<OmenaQueryExplainFactV0>,
        related_spans: Vec<OmenaQueryExplainSourceSpanV0>,
    ) -> Self {
        Self {
            schema_version: "0",
            product: "omena-query.explain",
            cascade_computation: None,
            class_usage: None,
            target,
            availability,
            primary_fact,
            supporting_facts,
            related_spans,
        }
    }

    /// Positive usage within this response's exact project and input binding.
    pub fn observed_class_read(&self) -> bool {
        self.class_usage
            .as_ref()
            .is_some_and(|e| e.status == crate::style::ClassUsageStatus::Used)
    }

    pub fn target(&self) -> &OmenaQueryExplainTargetV0 {
        &self.target
    }

    pub const fn availability(&self) -> OmenaQueryExplainAvailabilityV0 {
        self.availability
    }

    pub fn primary_fact(&self) -> &OmenaQueryExplainFactV0 {
        &self.primary_fact
    }

    pub fn supporting_facts(&self) -> &[OmenaQueryExplainFactV0] {
        self.supporting_facts.as_slice()
    }

    pub fn related_spans(&self) -> &[OmenaQueryExplainSourceSpanV0] {
        self.related_spans.as_slice()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct OmenaQueryModuleTreeShakeExplanationV0 {
    schema_version: &'static str,
    product: &'static str,
    #[serde(serialize_with = "omena_parser::ModuleInstanceKeyV0::serialize_path")]
    module_instance: ModuleInstanceKeyV0,
    symbol_kind: OmenaQueryExplainSymbolKindV0,
    symbol_name: String,
    availability: OmenaQueryExplainAvailabilityV0,
    reachable: Option<bool>,
    flat_reachable: bool,
    emission_guard_retained: bool,
    closure_hash: String,
    ownership_digest: String,
    guarantee: GuaranteeKindV0,
    provenance_labels: Vec<&'static str>,
}

impl OmenaQueryModuleTreeShakeExplanationV0 {
    pub fn module_instance(&self) -> &ModuleInstanceKeyV0 {
        &self.module_instance
    }

    pub const fn symbol_kind(&self) -> OmenaQueryExplainSymbolKindV0 {
        self.symbol_kind
    }

    pub fn symbol_name(&self) -> &str {
        &self.symbol_name
    }

    pub const fn availability(&self) -> OmenaQueryExplainAvailabilityV0 {
        self.availability
    }

    /// Reports module-qualified semantic liveness.
    ///
    /// A false result does not guarantee byte removal when an emitted-token
    /// collision requires conservative retention.
    pub const fn reachable(&self) -> Option<bool> {
        self.reachable
    }

    pub const fn flat_reachable(&self) -> bool {
        self.flat_reachable
    }

    /// Reports whether supplied emitted-token evidence proves that conservative
    /// collision handling retained bytes despite module-qualified deadness.
    /// The module-only explain input cannot establish that fact and reports
    /// `false`.
    pub const fn emission_guard_retained(&self) -> bool {
        self.emission_guard_retained
    }

    pub fn ownership_digest(&self) -> &str {
        &self.ownership_digest
    }

    pub fn closure_hash(&self) -> &str {
        &self.closure_hash
    }

    pub const fn guarantee(&self) -> GuaranteeKindV0 {
        self.guarantee
    }

    pub fn provenance_labels(&self) -> &[&'static str] {
        self.provenance_labels.as_slice()
    }
}

pub enum OmenaQueryExplainInputV0<'a> {
    /// Query an owner's actual input set. A stale binding never falls back to the latest one.
    ClassUsage {
        workspace: &'a crate::OmenaSdkWorkspaceV0,
        style_path: &'a str,
        symbol_name: &'a str,
        expected: Option<&'a crate::OmenaWorkspaceSnapshotBindingV0>,
    },
    Diagnostic {
        style_path: &'a str,
        diagnostic: &'a OmenaQueryStyleDiagnosticV0,
    },
    Transform {
        decision: &'a TransformDecision,
        decision_ordinal: usize,
    },
    TransformWithPolicy {
        decision: &'a TransformDecision,
        decision_ordinal: usize,
        strict_policy: &'a TransformStrictPolicySummaryV0,
    },
    TreeShake {
        bundle: &'a ClosedWorldBundleV0,
        symbol_kind: OmenaQueryExplainSymbolKindV0,
        symbol_name: &'a str,
    },
    Precision {
        reference: &'a OmenaQuerySourcePrecisionReferenceV0,
    },
    Cascade {
        result: &'a OmenaQueryCascadeAtPositionV0,
    },
    BundleUnavailable {
        chunk_reference: &'a str,
    },
    HoverTrace {
        document_uri: &'a str,
        position: Option<ParserPositionV0>,
        reason_code: &'a str,
        matched: bool,
        candidate_count: usize,
        definition_count: usize,
    },
    ClassSite {
        value: &'a OmenaQueryClassSiteValueV0,
    },
}

pub fn explain_omena_query(input: OmenaQueryExplainInputV0<'_>) -> OmenaQueryExplainResponseV0 {
    match input {
        OmenaQueryExplainInputV0::ClassUsage {
            workspace,
            style_path,
            symbol_name,
            expected,
        } => explain_usage(workspace, style_path, symbol_name, expected),
        OmenaQueryExplainInputV0::Diagnostic {
            style_path,
            diagnostic,
        } => explain_diagnostic(style_path, diagnostic),
        OmenaQueryExplainInputV0::Transform {
            decision,
            decision_ordinal,
        } => explain_transform(
            decision,
            decision_ordinal,
            &TransformStrictPolicySummaryV0::default(),
        ),
        OmenaQueryExplainInputV0::TransformWithPolicy {
            decision,
            decision_ordinal,
            strict_policy,
        } => explain_transform(decision, decision_ordinal, strict_policy),
        OmenaQueryExplainInputV0::TreeShake {
            bundle,
            symbol_kind,
            symbol_name,
        } => explain_tree_shake(bundle, symbol_kind, symbol_name),
        OmenaQueryExplainInputV0::Precision { reference } => explain_precision(reference),
        OmenaQueryExplainInputV0::ClassSite { value } => explain_class_site(value),
        OmenaQueryExplainInputV0::Cascade { result } => explain_cascade(result),
        OmenaQueryExplainInputV0::BundleUnavailable { chunk_reference } => {
            explain_bundle_unavailable(chunk_reference)
        }
        OmenaQueryExplainInputV0::HoverTrace {
            document_uri,
            position,
            reason_code,
            matched,
            candidate_count,
            definition_count,
        } => explain_hover_trace(
            document_uri,
            position,
            reason_code,
            matched,
            candidate_count,
            definition_count,
        ),
    }
}

fn explain_usage(
    workspace: &crate::OmenaSdkWorkspaceV0,
    path: &str,
    name: &str,
    expected: Option<&crate::OmenaWorkspaceSnapshotBindingV0>,
) -> OmenaQueryExplainResponseV0 {
    use crate::style::ClassUsageStatus;
    let explanation = crate::style::explain_class_usage(workspace, path, name, expected);
    let reference = OmenaQueryExplainFactReferenceV0::ClassUsage {
        style_path: path.to_owned(),
        symbol_name: name.to_owned(),
        snapshot: explanation.binding.clone(),
    };
    let status = match explanation.status {
        ClassUsageStatus::Used => "used",
        ClassUsageStatus::NoSuchExport => "noSuchExport",
        ClassUsageStatus::UnusedInScope => "unusedInScope",
        ClassUsageStatus::Unknown => "unknown",
    };
    // A composed key can have several declaration sites in one document.
    // Keep each line index paired with the exact input from this workspace.
    let mut documents = std::collections::BTreeMap::new();
    let spans = explanation
        .origins()
        .take(8)
        .filter_map(|(source, span)| {
            let (text, document) = match documents.entry(source) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let doc = workspace
                        .resident_style_inputs()
                        .iter()
                        .find(|d| d.style_path == source)?;
                    let text = doc.style_source.as_str();
                    entry.insert((text, workspace.document_for_input(source, text, &[])))
                }
            };
            Some(OmenaQueryExplainSourceSpanV0::new(
                source,
                crate::style::parser_range_for_byte_span_with_line_index(
                    text,
                    document.line_index(),
                    span,
                ),
                reference.clone(),
            ))
        })
        .collect();
    let mut response = OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::ClassUsage {
            style_path: path.to_owned(),
            symbol_name: name.to_owned(),
        },
        if explanation.available() {
            OmenaQueryExplainAvailabilityV0::Available
        } else {
            OmenaQueryExplainAvailabilityV0::NotYetAvailable
        },
        OmenaQueryExplainFactV0::new(
            reference,
            OmenaQueryExplainFactValueV0::ClassUsage {
                status,
                reason: explanation.reason,
                trace_status: explanation.trace_status,
            },
        ),
        vec![],
        spans,
    );
    response.class_usage = Some(Box::new(explanation));
    response
}

pub fn explain_omena_query_tree_shake_for_style_source(
    style_path: &str,
    style_source: &str,
    context: &TransformExecutionContextV0,
    symbol_kind: OmenaQueryExplainSymbolKindV0,
    symbol_name: &str,
) -> Option<OmenaQueryExplainResponseV0> {
    let requested_pass_id = match symbol_kind {
        OmenaQueryExplainSymbolKindV0::Class => "tree-shake-class",
        OmenaQueryExplainSymbolKindV0::Keyframes => "tree-shake-keyframes",
        OmenaQueryExplainSymbolKindV0::Value => "tree-shake-value",
        OmenaQueryExplainSymbolKindV0::CustomProperty => "tree-shake-custom-property",
    };
    let bundle = crate::style::build_closed_world_bundle_for_single_style_source_context(
        style_path,
        style_source,
        &[requested_pass_id.to_string()],
        context,
    )?;
    Some(explain_omena_query(OmenaQueryExplainInputV0::TreeShake {
        bundle: &bundle,
        symbol_kind,
        symbol_name,
    }))
}

pub fn explain_omena_query_tree_shake_for_module(
    bundle: &ClosedWorldBundleV0,
    module_instance: &ModuleInstanceKeyV0,
    symbol_kind: OmenaQueryExplainSymbolKindV0,
    symbol_name: &str,
) -> OmenaQueryModuleTreeShakeExplanationV0 {
    let module_symbols = bundle.reachability().symbols_for_module(module_instance);
    let reachable = module_symbols.map(|symbols| {
        symbols.is_reachable() && module_symbol_is_reachable(symbols, symbol_kind, symbol_name)
    });
    let flat_reachable = flat_symbol_is_reachable(bundle, symbol_kind, symbol_name);
    let emission_guard_retained = false;
    let mut provenance_labels = vec!["moduleQualifiedOwnershipObserved"];
    if emission_guard_retained {
        provenance_labels.push("emissionTokenCollisionGuardApplied");
    }

    OmenaQueryModuleTreeShakeExplanationV0 {
        schema_version: "0",
        product: "omena-query.module-tree-shake-explain",
        module_instance: module_instance.clone(),
        symbol_kind,
        symbol_name: symbol_name.to_string(),
        availability: if module_symbols.is_some() {
            OmenaQueryExplainAvailabilityV0::Available
        } else {
            OmenaQueryExplainAvailabilityV0::NotFound
        },
        reachable,
        flat_reachable,
        emission_guard_retained,
        closure_hash: bundle.closure_hash().to_string(),
        ownership_digest: bundle.module_qualified_ownership_digest(),
        guarantee: GuaranteeKindV0::NotClaimedExactTraversal,
        provenance_labels,
    }
}

fn explain_diagnostic(
    style_path: &str,
    diagnostic: &OmenaQueryStyleDiagnosticV0,
) -> OmenaQueryExplainResponseV0 {
    let evidence_node_key = EvidenceNodeKeyV0::new("diagnosticProvenance", diagnostic.code);
    let reference = OmenaQueryExplainFactReferenceV0::Diagnostic {
        style_path: style_path.to_string(),
        code: diagnostic.code.to_string(),
        range: diagnostic.range,
        evidence_node_key,
    };
    let supporting_facts = diagnostic
        .provenance
        .iter()
        .map(|label| {
            OmenaQueryExplainFactV0::new(
                reference.clone(),
                OmenaQueryExplainFactValueV0::ProvenanceLabel {
                    label: (*label).to_string(),
                },
            )
        })
        .collect();

    OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::Diagnostic {
            style_path: style_path.to_string(),
            code: diagnostic.code.to_string(),
            range: diagnostic.range,
        },
        OmenaQueryExplainAvailabilityV0::Available,
        OmenaQueryExplainFactV0::new(
            reference.clone(),
            OmenaQueryExplainFactValueV0::DiagnosticIdentity {
                severity: diagnostic.severity.to_string(),
            },
        ),
        supporting_facts,
        vec![OmenaQueryExplainSourceSpanV0::new(
            style_path,
            diagnostic.range,
            reference,
        )],
    )
}

fn explain_transform(
    decision: &TransformDecision,
    decision_ordinal: usize,
    strict_policy: &TransformStrictPolicySummaryV0,
) -> OmenaQueryExplainResponseV0 {
    let outcome = decision.compatibility_outcome();
    let decision_kind = match decision {
        TransformDecision::Applied { .. } => "applied",
        TransformDecision::NoChange { .. } => "noChange",
        TransformDecision::Blocked { .. } => "blocked",
        TransformDecision::Rejected { .. } => "rejected",
    };
    let reference = OmenaQueryExplainFactReferenceV0::TransformOutcome {
        pass_id: outcome.pass_id.to_string(),
        decision_ordinal,
        evidence_node_key: outcome.evidence_node_key(),
    };
    OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::Transform {
            pass_id: outcome.pass_id.to_string(),
            decision_ordinal,
        },
        OmenaQueryExplainAvailabilityV0::Available,
        OmenaQueryExplainFactV0::new(
            reference,
            OmenaQueryExplainFactValueV0::TransformDecision {
                decision_kind,
                status: format!("{:?}", outcome.status),
                mutation_count: outcome.mutation_count,
                provenance_preserved: outcome.provenance_preserved,
                semantic_guarantee_tier: decision.semantic_guarantee_tier().cloned(),
                refused_count: strict_policy.refused_count,
                rolled_back_count: strict_policy.rolled_back_count,
                refusal_reasons: strict_policy.refusal_reasons.clone(),
                rollback_reasons: strict_policy.rollback_reasons.clone(),
            },
        ),
        Vec::new(),
        Vec::new(),
    )
}

fn explain_tree_shake(
    bundle: &ClosedWorldBundleV0,
    symbol_kind: OmenaQueryExplainSymbolKindV0,
    symbol_name: &str,
) -> OmenaQueryExplainResponseV0 {
    let reachable = flat_symbol_is_reachable(bundle, symbol_kind, symbol_name);
    let reference = OmenaQueryExplainFactReferenceV0::ClosedWorldReachability {
        closure_hash: bundle.closure_hash().to_string(),
        symbol_kind,
        symbol_name: symbol_name.to_string(),
        guarantee: GuaranteeKindV0::NotClaimedExactTraversal,
    };
    OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::TreeShake {
            symbol_kind,
            symbol_name: symbol_name.to_string(),
        },
        OmenaQueryExplainAvailabilityV0::Available,
        OmenaQueryExplainFactV0::new(
            reference.clone(),
            OmenaQueryExplainFactValueV0::ReachabilityMembership { reachable },
        ),
        vec![OmenaQueryExplainFactV0::new(
            reference,
            OmenaQueryExplainFactValueV0::ProvenanceLabel {
                label: "moduleOwnershipUnobserved".to_string(),
            },
        )],
        Vec::new(),
    )
}

fn flat_symbol_is_reachable(
    bundle: &ClosedWorldBundleV0,
    symbol_kind: OmenaQueryExplainSymbolKindV0,
    symbol_name: &str,
) -> bool {
    match symbol_kind {
        OmenaQueryExplainSymbolKindV0::Class => bundle
            .reachability()
            .class_names()
            .iter()
            .any(|candidate| candidate == symbol_name),
        OmenaQueryExplainSymbolKindV0::Keyframes => bundle
            .reachability()
            .keyframe_names()
            .iter()
            .any(|candidate| candidate == symbol_name),
        OmenaQueryExplainSymbolKindV0::Value => bundle
            .reachability()
            .value_names()
            .iter()
            .any(|candidate| candidate == symbol_name),
        OmenaQueryExplainSymbolKindV0::CustomProperty => {
            let symbol_key = PropertyNameV0::canonical_custom_key(symbol_name);
            bundle
                .reachability()
                .custom_property_names()
                .iter()
                .any(|candidate| candidate.to_custom_key() == symbol_key)
        }
    }
}

fn module_symbol_is_reachable(
    symbols: &ModuleQualifiedSymbolSetV0,
    symbol_kind: OmenaQueryExplainSymbolKindV0,
    symbol_name: &str,
) -> bool {
    match symbol_kind {
        OmenaQueryExplainSymbolKindV0::Class => symbols
            .class_names()
            .iter()
            .any(|candidate| candidate == symbol_name),
        OmenaQueryExplainSymbolKindV0::Keyframes => symbols
            .keyframe_names()
            .iter()
            .any(|candidate| candidate == symbol_name),
        OmenaQueryExplainSymbolKindV0::Value => symbols
            .value_names()
            .iter()
            .any(|candidate| candidate == symbol_name),
        OmenaQueryExplainSymbolKindV0::CustomProperty => {
            let symbol_key = PropertyNameV0::canonical_custom_key(symbol_name);
            symbols
                .custom_property_names()
                .iter()
                .any(|candidate| candidate.to_custom_key() == symbol_key)
        }
    }
}

pub fn explain_omena_query_tree_shake_unavailable(
    symbol_kind: OmenaQueryExplainSymbolKindV0,
    symbol_name: &str,
) -> OmenaQueryExplainResponseV0 {
    OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::TreeShake {
            symbol_kind,
            symbol_name: symbol_name.to_string(),
        },
        OmenaQueryExplainAvailabilityV0::NotYetAvailable,
        OmenaQueryExplainFactV0::new(
            OmenaQueryExplainFactReferenceV0::CapabilityGate {
                capability: OmenaQueryExplainCapabilityV0::TreeShake,
            },
            OmenaQueryExplainFactValueV0::CapabilityAvailability {
                availability: OmenaQueryExplainAvailabilityV0::NotYetAvailable,
            },
        ),
        Vec::new(),
        Vec::new(),
    )
}

fn explain_precision(
    precision_reference: &OmenaQuerySourcePrecisionReferenceV0,
) -> OmenaQueryExplainResponseV0 {
    let reference = OmenaQueryExplainFactReferenceV0::PrecisionFact {
        source_path: precision_reference.source_path.clone(),
        variable_name: precision_reference.variable_name.clone(),
        reference_byte_offset: precision_reference.reference_byte_offset,
    };
    OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::Precision {
            source_path: precision_reference.source_path.clone(),
            variable_name: precision_reference.variable_name.clone(),
            reference_byte_offset: precision_reference.reference_byte_offset,
        },
        OmenaQueryExplainAvailabilityV0::Available,
        OmenaQueryExplainFactV0::new(
            reference,
            OmenaQueryExplainFactValueV0::PrecisionClassification {
                precision: fact_precision_from_analysis_precision(&precision_reference.precision),
                resolved_tier: precision_reference.resolved_tier.to_string(),
            },
        ),
        Vec::new(),
        Vec::new(),
    )
}

fn explain_class_site(value: &OmenaQueryClassSiteValueV0) -> OmenaQueryExplainResponseV0 {
    let reference = OmenaQueryExplainFactReferenceV0::ClassSiteFact {
        source_path: value.source_path.clone(),
        site_byte_span: value.site_byte_span,
    };
    OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::ClassSite {
            source_path: value.source_path.clone(),
            site_byte_span: value.site_byte_span,
        },
        OmenaQueryExplainAvailabilityV0::Available,
        OmenaQueryExplainFactV0::new(
            reference,
            OmenaQueryExplainFactValueV0::ClassSiteValue {
                value: Box::new(value.clone()),
            },
        ),
        Vec::new(),
        Vec::new(),
    )
}

fn explain_cascade(result: &OmenaQueryCascadeAtPositionV0) -> OmenaQueryExplainResponseV0 {
    let reference = OmenaQueryExplainFactReferenceV0::CascadeResolution {
        style_path: result.style_path.clone(),
        position: result.query_position,
        winner_range: result.winner_declaration_range,
    };
    let related_spans = result
        .winner_declaration_range
        .map(|range| {
            vec![OmenaQueryExplainSourceSpanV0::new(
                result
                    .winner_declaration_file_path
                    .as_deref()
                    .unwrap_or(result.style_path.as_str()),
                range,
                reference.clone(),
            )]
        })
        .unwrap_or_default();
    let mut report = OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::Cascade {
            style_path: result.style_path.clone(),
            position: result.query_position,
        },
        OmenaQueryExplainAvailabilityV0::Available,
        OmenaQueryExplainFactV0::new(
            reference,
            OmenaQueryExplainFactValueV0::CascadeResolution {
                status: result.status.to_string(),
                candidate_count: result.candidate_declaration_count,
                winner_source_order: result.winner_declaration_source_order,
            },
        ),
        Vec::new(),
        related_spans,
    );
    if let Some((reference, range)) = result.reference_name.as_ref().zip(result.reference_range) {
        report.cascade_computation = Some(CascadeComputation {
            guarded_math: result.guarded_math.clone(),
            reference: reference.clone(),
            range,
            binding_status: result.reference_custom_property_fixed_point_status,
            binding_value: result.reference_custom_property_fixed_point_value.clone(),
            computed_status: result.referenced_declaration_computed_value_status,
            computed_value: result.referenced_declaration_computed_value.clone(),
            invalid_at_computed_value_time: result
                .referenced_declaration_invalid_at_computed_value_time,
            indeterminate_reason: result.referenced_declaration_computed_value_indeterminate_reason,
            steps: result
                .referenced_declaration_computed_value_derivation_steps
                .clone(),
        });
    }
    report
}

fn explain_bundle_unavailable(chunk_reference: &str) -> OmenaQueryExplainResponseV0 {
    OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::Bundle {
            chunk_reference: chunk_reference.to_string(),
        },
        OmenaQueryExplainAvailabilityV0::NotYetAvailable,
        OmenaQueryExplainFactV0::new(
            OmenaQueryExplainFactReferenceV0::CapabilityGate {
                capability: OmenaQueryExplainCapabilityV0::Bundle,
            },
            OmenaQueryExplainFactValueV0::CapabilityAvailability {
                availability: OmenaQueryExplainAvailabilityV0::NotYetAvailable,
            },
        ),
        Vec::new(),
        Vec::new(),
    )
}

fn explain_hover_trace(
    document_uri: &str,
    position: Option<ParserPositionV0>,
    reason_code: &str,
    matched: bool,
    candidate_count: usize,
    definition_count: usize,
) -> OmenaQueryExplainResponseV0 {
    OmenaQueryExplainResponseV0::new(
        OmenaQueryExplainTargetV0::HoverTrace {
            document_uri: document_uri.to_string(),
            position,
        },
        OmenaQueryExplainAvailabilityV0::Available,
        OmenaQueryExplainFactV0::new(
            OmenaQueryExplainFactReferenceV0::HoverResolution {
                document_uri: document_uri.to_string(),
                position,
                reason_code: reason_code.to_string(),
            },
            OmenaQueryExplainFactValueV0::HoverResolution {
                matched,
                candidate_count,
                definition_count,
            },
        ),
        Vec::new(),
        Vec::new(),
    )
}

#[cfg(test)]
mod tests {
    use omena_query_transform_runner::TransformCascadeEnvironmentV0;

    use super::*;

    #[test]
    fn transform_explanation_references_the_production_outcome_evidence_key() {
        let execution = crate::execute_omena_query_transform_passes_from_source(
            "fixture.css",
            ".button {}",
            &["print-css".to_string()],
        );
        let decision = &execution.execution.decisions[0];
        let outcome = decision.compatibility_outcome();
        let response = explain_omena_query(OmenaQueryExplainInputV0::Transform {
            decision,
            decision_ordinal: 0,
        });

        assert_eq!(
            response.availability(),
            OmenaQueryExplainAvailabilityV0::Available
        );
        assert!(matches!(
            response.primary_fact().reference(),
            OmenaQueryExplainFactReferenceV0::TransformOutcome {
                evidence_node_key,
                ..
            } if evidence_node_key == &outcome.evidence_node_key()
        ));
    }

    #[test]
    fn transform_explanation_surfaces_strict_policy_counts_and_reasons() {
        let execution =
            crate::execute_omena_query_consumer_build_style_source_with_context_and_options(
                "fixture.css",
                ".card { color: red; } .card { background: blue; }",
                &["rule-merging".to_string()],
                &TransformExecutionContextV0::default(),
                &crate::OmenaQueryConsumerBuildOptionsV0 {
                    verification_profile: crate::OmenaQueryBuildVerificationProfileV0::Strict,
                    ..crate::OmenaQueryConsumerBuildOptionsV0::default()
                },
            );
        let decision = &execution.execution.decisions[0];
        let response = explain_omena_query(OmenaQueryExplainInputV0::TransformWithPolicy {
            decision,
            decision_ordinal: 0,
            strict_policy: &execution.execution.strict_policy,
        });

        assert!(matches!(
            response.primary_fact().value(),
            OmenaQueryExplainFactValueV0::TransformDecision {
                refused_count: 1,
                rolled_back_count: 0,
                refusal_reasons,
                rollback_reasons,
                ..
            } if refusal_reasons.len() == 1 && rollback_reasons.is_empty()
        ));
    }

    #[test]
    fn transform_explanation_carries_the_typed_semantic_trust_tier() {
        let execution = crate::execute_omena_query_transform_passes_from_source_with_context(
            "fixture.css",
            ".card { color: red; } .card { background: blue; }",
            &["rule-merging".to_string()],
            &TransformExecutionContextV0 {
                cascade_environment: Some(TransformCascadeEnvironmentV0::default()),
                ..TransformExecutionContextV0::default()
            },
        );
        let decision = &execution.execution.decisions[0];
        let response = explain_omena_query(OmenaQueryExplainInputV0::Transform {
            decision,
            decision_ordinal: 0,
        });

        assert!(matches!(
            response.primary_fact().value(),
            OmenaQueryExplainFactValueV0::TransformDecision {
                semantic_guarantee_tier: Some(
                    TransformSemanticGuaranteeTierV0::WinnerEqualityObserved { axes }
                ),
                ..
            } if !axes.is_empty()
        ));
    }

    #[test]
    fn transform_explanation_preserves_typed_trust_absence() {
        let execution = crate::execute_omena_query_transform_passes_from_source(
            "fixture.css",
            "@scope (.root) { .unused {} }",
            &["empty-rule-removal".to_string()],
        );
        let decision = &execution.execution.decisions[0];
        let response = explain_omena_query(OmenaQueryExplainInputV0::Transform {
            decision,
            decision_ordinal: 0,
        });

        assert!(matches!(
            response.primary_fact().value(),
            OmenaQueryExplainFactValueV0::TransformDecision {
                semantic_guarantee_tier: Some(TransformSemanticGuaranteeTierV0::Absent { reasons }),
                ..
            } if !reasons.is_empty()
        ));
    }

    #[test]
    fn tree_shake_explanation_inherits_the_non_exact_traversal_guarantee() -> Result<(), String> {
        let context = TransformExecutionContextV0 {
            reachable_class_names: vec!["button".to_string()],
            ..TransformExecutionContextV0::default()
        };
        let response = explain_omena_query_tree_shake_for_style_source(
            "src/App.module.css",
            ".button { color: red; }",
            &context,
            OmenaQueryExplainSymbolKindV0::Class,
            "button",
        )
        .ok_or_else(|| "linked closed-world fixture should be available".to_string())?;

        assert!(matches!(
            response.primary_fact().reference(),
            OmenaQueryExplainFactReferenceV0::ClosedWorldReachability {
                guarantee: GuaranteeKindV0::NotClaimedExactTraversal,
                ..
            }
        ));
        assert!(matches!(
            response.primary_fact().value(),
            OmenaQueryExplainFactValueV0::ReachabilityMembership { reachable: true }
        ));
        Ok(())
    }

    #[test]
    fn unavailable_bundle_explanation_is_still_fact_backed() {
        let response = explain_omena_query(OmenaQueryExplainInputV0::BundleUnavailable {
            chunk_reference: "main",
        });
        assert_eq!(
            response.availability(),
            OmenaQueryExplainAvailabilityV0::NotYetAvailable
        );
        assert!(matches!(
            response.primary_fact().reference(),
            OmenaQueryExplainFactReferenceV0::CapabilityGate {
                capability: OmenaQueryExplainCapabilityV0::Bundle
            }
        ));
    }

    #[test]
    fn diagnostic_explanation_reuses_product_diagnostic_provenance() -> Result<(), String> {
        let diagnostics = crate::summarize_omena_query_style_diagnostics_for_file(
            "file:///fixture.scss",
            "@import 'legacy';",
            &[],
        );
        let diagnostic = diagnostics
            .diagnostics
            .first()
            .ok_or_else(|| "fixture should produce a Sass import diagnostic".to_string())?;
        let response = explain_omena_query(OmenaQueryExplainInputV0::Diagnostic {
            style_path: "file:///fixture.scss",
            diagnostic,
        });

        assert_eq!(
            response.supporting_facts().len(),
            diagnostic.provenance.len()
        );
        assert!(matches!(
            response.primary_fact().reference(),
            OmenaQueryExplainFactReferenceV0::Diagnostic {
                code,
                evidence_node_key,
                ..
            } if code == diagnostic.code
                && evidence_node_key == &EvidenceNodeKeyV0::new("diagnosticProvenance", diagnostic.code)
        ));
        assert_eq!(response.related_spans().len(), 1);
        Ok(())
    }

    #[test]
    fn precision_explanation_uses_the_authoritative_precision_adapter() -> Result<(), String> {
        let source = "const className = 'button';\nclassName;";
        let reference_byte_offset = source
            .rfind("className")
            .ok_or_else(|| "fixture reference should exist".to_string())?;
        let reference = crate::resolve_omena_query_source_precision_for_source(
            "fixture.ts",
            source,
            Some("typescript"),
            "className",
            reference_byte_offset,
        );
        let response = explain_omena_query(OmenaQueryExplainInputV0::Precision {
            reference: &reference,
        });

        assert!(matches!(
            response.primary_fact().value(),
            OmenaQueryExplainFactValueV0::PrecisionClassification {
                precision: FactPrecision::Conservative,
                ..
            }
        ));
        Ok(())
    }
}
