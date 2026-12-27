//! Transform pass execution over source text and explicit workspace context.
//!
//! The executor is the mutation boundary for ordered transform plans. It applies
//! registered pass kinds, records provenance outcomes, and preserves semantic
//! removal evidence for downstream query and consumer surfaces.

use std::collections::BTreeSet;

use omena_abstract_value::FactPrecision;

use omena_cascade_proof::{
    DischargeLedgerLookupStatusV0, ModuleExportKeyV0, ModuleExportObservationV0,
    ModuleExportPreservationCertV0, ModuleExportRenameDeltaV0,
    REWRITE_CERTIFICATE_SCHEMA_VERSION_V0, REWRITE_RULE_CATALOG_SCHEMA_VERSION_V0,
    RewriteCertificateEnvelopeV0, RewriteCertificateV0, RewriteIssuanceTokenV0, RewriteOperatorV0,
    RewritePatternV0, RewriteRuleCatalogV0, RewriteRuleV0, RewriteSideConditionKindV0,
    RewriteSubstitutionEntryV0, RewriteTermV0, SideConditionCertV0, TokenOwnershipCertEntryV0,
    TokenOwnershipSeparabilityCertV0, check_rewrite_certificate_v0,
    module_export_preservation_rule_catalog_v0, module_export_preservation_rule_id_v0,
};
use omena_evidence_graph::GuaranteeFamilyV0;
use omena_parser::{
    ClosedWorldBundleV0, ClosedWorldComposesScanStateV0, ClosedWorldInterfaceHashAvailabilityV0,
    ClosedWorldModuleReachabilityEvidenceV0, ModuleInstanceKeyV0, ModuleQualifiedSymbolSetV0,
    ParsedSelectorFactKind, StyleDialect, facts_from_cst, parse_only,
};
use omena_syntax::ident::ClassNameV0;
use omena_transform_cst::{
    IrNodeKindV0, StableTransformIrNodeV0, TransformIrV0, TransformPassClassV0, TransformPassKind,
    build_stable_transform_ir_from_source, lower_transform_ir_from_source,
    strict_verification_build_profile, transform_build_profile_from_passes,
    transform_pass_requires_closed_world_bundle,
};

use super::{
    cascade_proof::{
        collect_cascade_proof_obligations_for_ir_pass_input,
        collect_cascade_proof_obligations_for_pass_input, summarize_cascade_proof_obligations,
    },
    outcome::{mutation_outcome, no_change_outcome, planned_only_outcome},
    planner::{
        default_transform_pass_registry, plan_transform_passes_checked, transform_pass_kind_from_id,
    },
    provenance::{derive_transform_mutation_spans, provenance_derivation_forest_from_outcomes},
    semantic_preservation::{
        SemanticObservationProjectionV0, SemanticObservationScopeV0,
        compare_semantic_observation_for_pass_with_scopes, semantic_preservation_applies,
    },
    winner_equality::{
        TransformWinnerEqualityContextV0, TransformWinnerEqualityEvaluationV0,
        driven_transform_axes, evaluate_transform_winner_equality, strict_required_winner_axes,
    },
};
use crate::helpers::ir_transaction::{
    reset_structural_ir_transaction_mutation_span_batches,
    reset_structural_ir_transaction_telemetry, structural_ir_transaction_telemetry_snapshot,
    take_structural_ir_transaction_mutation_span_batches,
};
use crate::model::{
    CssModuleTokenOwnershipCensusV0, RollbackReceiptV0, RollbackScopeV0, TransformBlockedReasonV0,
    TransformCascadeProofObligationV0, TransformClosedWorldAdmissionSummaryV0,
    TransformCssModuleComposesResolutionV0, TransformDecision, TransformDesignTokenRouteV0,
    TransformDischargeEvidenceV0, TransformDischargeLedgerTelemetryV0,
    TransformEvaluationProfileV0, TransformExecutionContextV0, TransformExecutionPolicyV0,
    TransformExecutionSummaryV0, TransformImportInlineV0, TransformModuleEvaluationV0,
    TransformModuleExportPreservationEvidenceV0, TransformModuleExportPreservationTelemetryV0,
    TransformModuleQualifiedExecutionErrorV0, TransformModuleQualifiedShakeSummaryV0,
    TransformNoChangeReasonV0, TransformPassDispatchKindV0, TransformPassExecutionOutcomeV0,
    TransformPassRegistryEntryV0, TransformPassRuntimeStatus, TransformPreconditionV0,
    TransformProvenanceMutationSpanV0, TransformRejectionReasonV0,
    TransformSemanticGuaranteeTierV0, TransformSemanticPreservationTelemetryV0,
    TransformSemanticRemovalV0, TransformStrictPolicyReasonV0, TransformStrictPolicySummaryV0,
    TransformStructuralDecisionClassV0, TransformStructuralDecisionPolicyV0,
    TransformVendorPrefixPolicyV0, TransformWinnerEqualityAxisV0,
    TransformWinnerEqualityObligationV0, TransformWinnerEqualityObservationV0,
    transform_structural_decision_policy,
};
use crate::registry::{
    add_css_vendor_prefixes, combine_css_shorthands, compress_css_colors,
    compress_css_is_where_selectors, compress_css_numbers, css_module_composes_resolutions_for_ir,
    dedupe_exact_css_rules_in_ir, evaluate_dead_media_branch_rules_in_ir,
    evaluate_native_css_static_values_in_ir, evaluate_static_container_rules_in_ir,
    evaluate_static_media_rules_in_ir, evaluate_static_supports_rules_in_ir,
    flatten_css_layers_in_ir, flatten_css_scopes_in_ir, inline_css_imports_in_ir,
    lower_css_color_function, lower_css_color_mix, lower_css_light_dark,
    lower_css_logical_to_physical, lower_css_oklab_oklch, lower_relative_color,
    merge_adjacent_same_block_css_selectors_in_ir, merge_adjacent_same_selector_css_rules_in_ir,
    normalize_css_string_quotes, normalize_css_units, normalize_css_whitespace,
    remove_empty_css_rules_in_ir, remove_stale_css_vendor_prefixes,
    resolve_css_module_composes_in_ir, resolve_static_css_modules_values,
    rewrite_css_module_class_names_in_ir, route_design_token_values_in_ir, strip_css_comments,
    strip_css_url_quotes, substitute_static_css_custom_properties,
    tree_shake_css_class_rules_in_ir, tree_shake_css_custom_properties_in_ir,
    tree_shake_css_keyframes_in_ir, tree_shake_css_modules_values_in_ir, unwrap_css_nesting_in_ir,
};

type TransformTextLocalRunnerV0 =
    for<'a> fn(TransformTextLocalPassInputV0<'a>) -> TransformTextLocalPassOutputV0<'a>;

#[derive(Clone, Copy)]
struct TransformTextLocalPassHandlerV0 {
    kind: TransformPassKind,
    window_scope: TransformTextLocalWindowScopeV0,
    execution_mode: TransformTextLocalExecutionModeV0,
    detail: &'static str,
    run: TransformTextLocalRunnerV0,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TransformTextLocalWindowScopeV0 {
    DocumentTokenStream,
    Selector,
    DeclarationBlock,
    DeclarationValue,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TransformTextLocalExecutionModeV0 {
    FullDocument,
    WindowBatch,
}

struct TransformPassDispatchResultV0 {
    next_textual_css: Option<String>,
    document_ir_updated: bool,
    decision: TransformDecisionDraftV0,
    css_module_evaluation: Option<TransformModuleEvaluationV0>,
    css_import_inlines: Vec<TransformImportInlineV0>,
    css_module_composes_exports: Vec<TransformCssModuleComposesResolutionV0>,
    design_token_routes: Vec<TransformDesignTokenRouteV0>,
    semantic_removals: Vec<TransformSemanticRemovalV0>,
    provenance_mutation_spans: Option<Vec<TransformProvenanceMutationSpanV0>>,
}

enum TransformDecisionDraftV0 {
    Applied {
        outcome: TransformPassExecutionOutcomeV0,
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
    },
}

#[derive(Clone, Copy)]
enum TransformSemanticTrustRecordingV0 {
    Record,
    OmitForMeasurement,
}

impl TransformSemanticTrustRecordingV0 {
    fn decision_tier(
        self,
        pass: Option<TransformPassKind>,
        winner_tier: Option<TransformSemanticGuaranteeTierV0>,
    ) -> Option<TransformSemanticGuaranteeTierV0> {
        match self {
            Self::Record => winner_tier.or_else(|| {
                pass.filter(|pass| semantic_preservation_applies(*pass))
                    .map(|_| TransformSemanticGuaranteeTierV0::L0Observed)
            }),
            Self::OmitForMeasurement => None,
        }
    }

    fn records(self) -> bool {
        matches!(self, Self::Record)
    }
}

#[derive(Clone, Copy)]
struct TransformExecutionRuntimePolicyV0<'a> {
    verification: &'a TransformExecutionPolicyV0,
    semantic_trust_recording: TransformSemanticTrustRecordingV0,
    module_qualified_symbols: Option<&'a ModuleQualifiedSymbolSetV0>,
    retained_class_names: &'a [String],
    token_ownership_census: Option<&'a CssModuleTokenOwnershipCensusV0>,
    token_ownership_module_instance: Option<&'a ModuleInstanceKeyV0>,
}

impl TransformDecisionDraftV0 {
    fn applied_outcome(&self) -> Option<&TransformPassExecutionOutcomeV0> {
        match self {
            Self::Applied { outcome } => Some(outcome),
            Self::NoChange { .. } | Self::Blocked { .. } | Self::Rejected { .. } => None,
        }
    }

    #[cfg(test)]
    fn compatibility_outcome(&self) -> &TransformPassExecutionOutcomeV0 {
        match self {
            Self::Applied { outcome }
            | Self::NoChange { outcome, .. }
            | Self::Blocked { outcome, .. }
            | Self::Rejected { outcome, .. } => outcome,
        }
    }

    fn finalize(
        self,
        input_content_signature: String,
        preserved_output_signature: String,
        discharge_evidence: Vec<TransformDischargeEvidenceV0>,
        semantic_guarantee_tier: Option<TransformSemanticGuaranteeTierV0>,
    ) -> TransformDecision {
        match self {
            Self::Applied { outcome } => TransformDecision::Applied {
                rollback_receipt: RollbackReceiptV0 {
                    pass_id: outcome.pass_id.to_string(),
                    attempted_mutation_count: Some(outcome.mutation_count),
                    input_content_signature,
                    output_preserved_content_signature: None,
                    restorable: RollbackScopeV0::CommittedIrrecoverable,
                },
                semantic_guarantee_tier,
                discharge_evidence,
                outcome,
            },
            Self::NoChange { reason, outcome } => TransformDecision::NoChange { reason, outcome },
            Self::Blocked { reason, outcome } => TransformDecision::Blocked { reason, outcome },
            Self::Rejected { reason, outcome } => {
                assert_eq!(input_content_signature, preserved_output_signature);
                TransformDecision::Rejected {
                    rollback_receipt: RollbackReceiptV0 {
                        pass_id: outcome.pass_id.to_string(),
                        attempted_mutation_count: None,
                        input_content_signature,
                        output_preserved_content_signature: Some(preserved_output_signature),
                        restorable: RollbackScopeV0::RejectPreservedInput,
                    },
                    reason,
                    outcome,
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum TransformRuntimePassImplementationV0 {
    TextLocal(TransformTextLocalPassHandlerV0),
    Structural(TransformStructuralPassHandlerV0),
    ModuleEvaluation(TransformPassKind),
    Emission(TransformPassKind),
}

struct TransformRuntimePassEntryV0<'a> {
    registry_entry: &'a TransformPassRegistryEntryV0,
    implementation: TransformRuntimePassImplementationV0,
}

fn runtime_pass_entry_for_kind<'a>(
    kind: TransformPassKind,
    registry_entries: &'a [TransformPassRegistryEntryV0],
) -> Option<TransformRuntimePassEntryV0<'a>> {
    let registry_entry = registry_entries
        .iter()
        .find(|entry| entry.contract.kind == kind)?;
    let implementation = runtime_pass_implementation_for_entry(registry_entry)?;
    Some(TransformRuntimePassEntryV0 {
        registry_entry,
        implementation,
    })
}

fn runtime_pass_implementation_for_entry(
    entry: &TransformPassRegistryEntryV0,
) -> Option<TransformRuntimePassImplementationV0> {
    match entry.dispatch_kind {
        TransformPassDispatchKindV0::TextLocalSliceRewrite => text_local_pass_handlers()
            .iter()
            .find(|handler| handler.kind == entry.contract.kind)
            .copied()
            .map(TransformRuntimePassImplementationV0::TextLocal),
        TransformPassDispatchKindV0::StructuralIrTransaction => structural_pass_handlers()
            .iter()
            .find(|handler| handler.kind == entry.contract.kind)
            .copied()
            .map(TransformRuntimePassImplementationV0::Structural),
        TransformPassDispatchKindV0::ModuleEvaluationHandler => Some(
            TransformRuntimePassImplementationV0::ModuleEvaluation(entry.contract.kind),
        ),
        TransformPassDispatchKindV0::EmissionBoundary => Some(
            TransformRuntimePassImplementationV0::Emission(entry.contract.kind),
        ),
    }
}

#[derive(Default)]
struct TransformTextualBridgeSnapshotV0 {
    css: Option<String>,
}

impl TransformTextualBridgeSnapshotV0 {
    fn materialize_current_css<'a>(
        &'a mut self,
        document: &TransformExecutionDocumentV0,
    ) -> &'a str {
        self.css
            .get_or_insert_with(|| document.current_css().to_string())
            .as_str()
    }
}

impl TransformPassDispatchResultV0 {
    fn semantic_mutation_spans(&self) -> Vec<TransformProvenanceMutationSpanV0> {
        let Some(outcome) = self.decision.applied_outcome() else {
            return Vec::new();
        };
        if outcome.mutation_count == 0 {
            return Vec::new();
        }
        self.provenance_mutation_spans.clone().unwrap_or_else(|| {
            vec![TransformProvenanceMutationSpanV0 {
                source_span_start: 0,
                source_span_end: outcome.input_byte_len,
                generated_span_start: 0,
                generated_span_end: outcome.output_byte_len,
                node_key: None,
            }]
        })
    }

    fn from_decision(next_textual_css: Option<String>, decision: TransformDecisionDraftV0) -> Self {
        Self {
            next_textual_css,
            document_ir_updated: false,
            decision,
            css_module_evaluation: None,
            css_import_inlines: Vec::new(),
            css_module_composes_exports: Vec::new(),
            design_token_routes: Vec::new(),
            semantic_removals: Vec::new(),
            provenance_mutation_spans: None,
        }
    }

    fn textual_mutation(
        pass_id: &'static str,
        input_byte_len: usize,
        next_css: String,
        mutation_count: usize,
        detail: &'static str,
    ) -> Self {
        let outcome = mutation_outcome(
            pass_id,
            input_byte_len,
            next_css.len(),
            mutation_count,
            detail,
        );
        Self::from_mutation_outcome(Some(next_css), outcome)
    }

    fn ir_mutation(
        pass_id: &'static str,
        input_byte_len: usize,
        output_byte_len: usize,
        mutation_count: usize,
        detail: &'static str,
    ) -> Self {
        let outcome = mutation_outcome(
            pass_id,
            input_byte_len,
            output_byte_len,
            mutation_count,
            detail,
        );
        let mut result = Self::from_mutation_outcome(None, outcome);
        if mutation_count != 0 {
            result.document_ir_updated = true;
        }
        result
    }

    fn from_mutation_outcome(
        next_textual_css: Option<String>,
        outcome: TransformPassExecutionOutcomeV0,
    ) -> Self {
        let decision = match outcome.status {
            TransformPassRuntimeStatus::Applied => TransformDecisionDraftV0::Applied { outcome },
            TransformPassRuntimeStatus::NoChange => TransformDecisionDraftV0::NoChange {
                reason: TransformNoChangeReasonV0::NoMutation,
                outcome,
            },
            TransformPassRuntimeStatus::PlannedOnly => {
                unreachable!("mutation outcomes cannot be planned-only")
            }
        };
        Self::from_decision(next_textual_css, decision)
    }

    fn no_change(
        pass_id: &'static str,
        input_byte_len: usize,
        reason: TransformNoChangeReasonV0,
        detail: &'static str,
    ) -> Self {
        let outcome = no_change_outcome(pass_id, input_byte_len, input_byte_len, detail);
        Self::from_decision(None, TransformDecisionDraftV0::NoChange { reason, outcome })
    }

    fn profile_only(
        pass_id: &'static str,
        input_byte_len: usize,
        profile: TransformEvaluationProfileV0,
        detail: &'static str,
    ) -> Self {
        let outcome = planned_only_outcome(pass_id, input_byte_len, input_byte_len, detail);
        Self::from_decision(
            None,
            TransformDecisionDraftV0::NoChange {
                reason: TransformNoChangeReasonV0::ProfileNotApplicable { profile },
                outcome,
            },
        )
    }

    fn blocked(
        pass_id: &'static str,
        input_byte_len: usize,
        reason: TransformBlockedReasonV0,
        detail: &'static str,
    ) -> Self {
        let outcome = planned_only_outcome(pass_id, input_byte_len, input_byte_len, detail);
        Self::from_decision(None, TransformDecisionDraftV0::Blocked { reason, outcome })
    }

    fn rejected(
        pass_id: &'static str,
        input_byte_len: usize,
        reason: TransformRejectionReasonV0,
        detail: &'static str,
    ) -> Self {
        let outcome = planned_only_outcome(pass_id, input_byte_len, input_byte_len, detail);
        Self::from_decision(None, TransformDecisionDraftV0::Rejected { reason, outcome })
    }
}

fn text_local_pass_handlers() -> &'static [TransformTextLocalPassHandlerV0] {
    &TEXT_LOCAL_PASS_HANDLERS
}

fn text_local_execution_mode_for_kind(
    kind: TransformPassKind,
) -> Option<TransformTextLocalExecutionModeV0> {
    text_local_pass_handlers()
        .iter()
        .find(|handler| handler.kind == kind)
        .map(|handler| handler.execution_mode)
}

#[derive(Clone, Copy)]
struct TransformTextLocalIrWindowV0<'a> {
    source: &'a str,
    source_span_start: usize,
    source_span_end: usize,
}

impl<'a> TransformTextLocalIrWindowV0<'a> {
    fn full_document(ir: &'a TransformIrV0) -> Vec<Self> {
        vec![Self {
            source: ir.source_text(),
            source_span_start: 0,
            source_span_end: ir.source_text().len(),
        }]
    }

    fn for_scope(ir: &'a TransformIrV0, scope: TransformTextLocalWindowScopeV0) -> Vec<Self> {
        match scope {
            TransformTextLocalWindowScopeV0::DocumentTokenStream
            | TransformTextLocalWindowScopeV0::Selector => Self::full_document(ir),
            TransformTextLocalWindowScopeV0::DeclarationBlock
            | TransformTextLocalWindowScopeV0::DeclarationValue => {
                Self::root_rule_windows(ir).unwrap_or_else(|| Self::full_document(ir))
            }
        }
    }

    fn root_rule_windows(ir: &'a TransformIrV0) -> Option<Vec<Self>> {
        let mut windows = ir
            .root_nodes()
            .iter()
            .filter_map(|node_id| {
                let node = ir.node(node_id).ok()?;
                matches!(node.kind, IrNodeKindV0::StyleRule | IrNodeKindV0::AtRule).then(|| Self {
                    source: ir.source_text(),
                    source_span_start: node.source_span_start,
                    source_span_end: node.source_span_end,
                })
            })
            .collect::<Vec<_>>();
        windows.sort_by_key(|window| (window.source_span_start, window.source_span_end));
        (!windows.is_empty() && windows_are_non_overlapping(windows.as_slice())).then_some(windows)
    }

    fn source_text(self) -> &'a str {
        self.source
            .get(self.source_span_start..self.source_span_end)
            .unwrap_or_default()
    }
}

fn windows_are_non_overlapping(windows: &[TransformTextLocalIrWindowV0<'_>]) -> bool {
    windows
        .windows(2)
        .all(|pair| pair[0].source_span_end <= pair[1].source_span_start)
}

struct TransformTextLocalPassInputV0<'a> {
    source: &'a str,
    source_windows: Vec<TransformTextLocalIrWindowV0<'a>>,
    execution_mode: TransformTextLocalExecutionModeV0,
    dialect: StyleDialect,
    context: &'a TransformExecutionContextV0,
}

impl<'a> TransformTextLocalPassInputV0<'a> {
    fn from_ir(
        ir: &'a TransformIrV0,
        scope: TransformTextLocalWindowScopeV0,
        execution_mode: TransformTextLocalExecutionModeV0,
        dialect: StyleDialect,
        context: &'a TransformExecutionContextV0,
    ) -> Self {
        Self {
            source: ir.source_text(),
            source_windows: TransformTextLocalIrWindowV0::for_scope(ir, scope),
            execution_mode,
            dialect,
            context,
        }
    }

    fn rewrite_text_local(
        self,
        rewrite: impl FnMut(&str, StyleDialect, &TransformExecutionContextV0) -> (String, usize),
    ) -> TransformTextLocalPassOutputV0<'a> {
        match self.execution_mode {
            TransformTextLocalExecutionModeV0::FullDocument => self.rewrite_full_document(rewrite),
            TransformTextLocalExecutionModeV0::WindowBatch => self.rewrite_windows(rewrite),
        }
    }

    fn rewrite_windows(
        self,
        mut rewrite: impl FnMut(&str, StyleDialect, &TransformExecutionContextV0) -> (String, usize),
    ) -> TransformTextLocalPassOutputV0<'a> {
        let mut rewrites = Vec::new();
        let mut mutation_count = 0usize;
        for window in &self.source_windows {
            let window_source = window.source_text();
            let (rewritten_css, window_mutation_count) =
                rewrite(window_source, self.dialect, self.context);
            mutation_count += window_mutation_count;
            if window_mutation_count > 0 || rewritten_css != window_source {
                rewrites.push(TransformTextLocalWindowRewriteV0 {
                    source_span_start: window.source_span_start,
                    source_span_end: window.source_span_end,
                    rewritten_css,
                });
            }
        }

        TransformTextLocalPassOutputV0 {
            input_byte_len: self.source.len(),
            rewritten_css: apply_text_local_window_rewrites(self.source, rewrites.as_slice()),
            provenance_mutation_spans: derive_text_local_window_mutation_spans(
                self.source,
                rewrites.as_slice(),
            ),
            mutation_count,
            _lifetime: std::marker::PhantomData,
        }
    }

    fn rewrite_full_document(
        self,
        mut rewrite: impl FnMut(&str, StyleDialect, &TransformExecutionContextV0) -> (String, usize),
    ) -> TransformTextLocalPassOutputV0<'a> {
        let (rewritten_css, mutation_count) = rewrite(self.source, self.dialect, self.context);
        let provenance_mutation_spans =
            derive_transform_mutation_spans(self.source, rewritten_css.as_str());
        TransformTextLocalPassOutputV0 {
            input_byte_len: self.source.len(),
            rewritten_css,
            provenance_mutation_spans,
            mutation_count,
            _lifetime: std::marker::PhantomData,
        }
    }
}

struct TransformTextLocalWindowRewriteV0 {
    source_span_start: usize,
    source_span_end: usize,
    rewritten_css: String,
}

struct TransformTextLocalPassOutputV0<'a> {
    input_byte_len: usize,
    rewritten_css: String,
    provenance_mutation_spans: Vec<TransformProvenanceMutationSpanV0>,
    mutation_count: usize,
    _lifetime: std::marker::PhantomData<&'a str>,
}

impl TransformTextLocalPassOutputV0<'_> {
    fn input_byte_len(&self) -> usize {
        self.input_byte_len
    }

    fn provenance_mutation_spans(&self) -> &[TransformProvenanceMutationSpanV0] {
        self.provenance_mutation_spans.as_slice()
    }

    fn into_document_css(self) -> String {
        self.rewritten_css
    }
}

fn apply_text_local_window_rewrites(
    source: &str,
    rewrites: &[TransformTextLocalWindowRewriteV0],
) -> String {
    if rewrites.is_empty() {
        return source.to_string();
    }

    let mut output = String::with_capacity(source.len());
    let mut cursor = 0usize;
    for rewrite in rewrites {
        if rewrite.source_span_start < cursor {
            continue;
        }
        if rewrite.source_span_start > cursor {
            output.push_str(&source[cursor..rewrite.source_span_start]);
        }
        output.push_str(&rewrite.rewritten_css);
        cursor = rewrite.source_span_end;
    }
    if cursor < source.len() {
        output.push_str(&source[cursor..]);
    }
    output
}

fn derive_text_local_window_mutation_spans(
    source: &str,
    rewrites: &[TransformTextLocalWindowRewriteV0],
) -> Vec<TransformProvenanceMutationSpanV0> {
    let mut spans = Vec::new();
    let mut generated_delta = 0isize;
    for rewrite in rewrites {
        let Some(source_window) = source.get(rewrite.source_span_start..rewrite.source_span_end)
        else {
            let rewritten_css = apply_text_local_window_rewrites(source, rewrites);
            return derive_transform_mutation_spans(source, rewritten_css.as_str());
        };
        let Some(generated_window_start) =
            add_signed_offset(rewrite.source_span_start, generated_delta)
        else {
            let rewritten_css = apply_text_local_window_rewrites(source, rewrites);
            return derive_transform_mutation_spans(source, rewritten_css.as_str());
        };
        spans.extend(
            derive_transform_mutation_spans(source_window, &rewrite.rewritten_css)
                .into_iter()
                .map(|span| TransformProvenanceMutationSpanV0 {
                    source_span_start: rewrite.source_span_start + span.source_span_start,
                    source_span_end: rewrite.source_span_start + span.source_span_end,
                    generated_span_start: generated_window_start + span.generated_span_start,
                    generated_span_end: generated_window_start + span.generated_span_end,
                    node_key: None,
                }),
        );
        generated_delta += rewrite.rewritten_css.len() as isize
            - rewrite
                .source_span_end
                .saturating_sub(rewrite.source_span_start) as isize;
    }
    spans
}

fn add_signed_offset(value: usize, offset: isize) -> Option<usize> {
    if offset >= 0 {
        value.checked_add(offset as usize)
    } else {
        value.checked_sub((-offset) as usize)
    }
}

type TransformStructuralRunnerV0 =
    for<'a> fn(TransformStructuralPassInputV0<'a>) -> TransformPassDispatchResultV0;

#[derive(Clone, Copy)]
struct TransformStructuralPassHandlerV0 {
    kind: TransformPassKind,
    run: TransformStructuralRunnerV0,
}

struct TransformStructuralPassInputV0<'a> {
    pass_id: &'static str,
    kind: TransformPassKind,
    decision_policy: &'static TransformStructuralDecisionPolicyV0,
    reachability_precision: FactPrecision,
    current_ir: &'a mut TransformIrV0,
    input_byte_len: usize,
    dialect: StyleDialect,
    context: &'a TransformExecutionContextV0,
    closed_world_bundle: Option<&'a ClosedWorldBundleV0>,
    module_qualified_symbols: Option<&'a ModuleQualifiedSymbolSetV0>,
    module_reachable_class_names: Option<&'a [String]>,
}

impl TransformStructuralPassInputV0<'_> {
    fn current_ir_mut(&mut self) -> &mut TransformIrV0 {
        self.current_ir
    }

    fn closed_world_bundle(&self) -> Option<&ClosedWorldBundleV0> {
        self.closed_world_bundle
    }

    fn precision_blocker(&self) -> Option<TransformBlockedReasonV0> {
        let required = self.decision_policy.required_precision()?;
        (!self.reachability_precision.satisfies(required)).then_some(
            TransformBlockedReasonV0::PrecisionBelowFloor {
                required,
                observed: self.reachability_precision,
            },
        )
    }

    fn ir_mutation_result(
        &self,
        mutation_count: usize,
        detail: &'static str,
    ) -> TransformPassDispatchResultV0 {
        TransformPassDispatchResultV0::ir_mutation(
            self.pass_id,
            self.input_byte_len,
            self.current_ir.source_text().len(),
            mutation_count,
            detail,
        )
    }

    fn ir_rejected(&self, detail: &'static str) -> TransformPassDispatchResultV0 {
        TransformPassDispatchResultV0::rejected(
            self.pass_id,
            self.input_byte_len,
            TransformRejectionReasonV0::IrTransaction { pass: self.kind },
            detail,
        )
    }
}

fn structural_pass_handlers() -> &'static [TransformStructuralPassHandlerV0] {
    &STRUCTURAL_PASS_HANDLERS
}

struct TransformExecutionDocumentV0 {
    current_ir: TransformIrV0,
    dialect: StyleDialect,
}

impl TransformExecutionDocumentV0 {
    fn new(source: &str, dialect: StyleDialect) -> Self {
        Self {
            current_ir: lower_transform_ir_from_source(
                source,
                dialect,
                "omena-transform-passes.execution.current",
            ),
            dialect,
        }
    }

    fn current_css(&self) -> &str {
        self.current_ir.source_text()
    }

    fn current_byte_len(&self) -> usize {
        self.current_css().len()
    }

    fn replace_with_css(&mut self, css: String) {
        self.current_ir = lower_transform_ir_from_source(
            css.as_str(),
            self.dialect,
            "omena-transform-passes.execution.current",
        );
    }

    fn output_css(&self) -> String {
        self.current_css().to_string()
    }
}

fn transform_content_signature(source: &str) -> String {
    blake3::hash(source.as_bytes()).to_hex().to_string()
}

static TEXT_LOCAL_PASS_HANDLERS: [TransformTextLocalPassHandlerV0; 20] = [
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::WhitespaceStrip,
        window_scope: TransformTextLocalWindowScopeV0::DocumentTokenStream,
        execution_mode: TransformTextLocalExecutionModeV0::FullDocument,
        detail: "normalized lexer trivia where adjacent token boundaries remain unambiguous",
        run: run_whitespace_strip_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::CommentStrip,
        window_scope: TransformTextLocalWindowScopeV0::DocumentTokenStream,
        execution_mode: TransformTextLocalExecutionModeV0::FullDocument,
        detail: "removed CSS block comments outside string literals",
        run: run_comment_strip_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::NumberCompression,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "compressed lexer numeric tokens without touching identifiers or strings",
        run: run_number_compression_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::UnitNormalization,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "normalized zero length units and known CSS unit casing inside declaration contexts",
        run: run_unit_normalization_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::ColorCompression,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "compressed static declaration color values and hex color tokens",
        run: run_color_compression_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::UrlQuoteStrip,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "stripped quotes from safe url() string arguments",
        run: run_url_quote_strip_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::StringQuoteNormalize,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "normalized safe CSS string tokens, declaration-scoped font family strings, and static font keyword aliases",
        run: run_string_quote_normalize_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::SelectorIsWhereCompression,
        window_scope: TransformTextLocalWindowScopeV0::Selector,
        execution_mode: TransformTextLocalExecutionModeV0::FullDocument,
        detail: "compressed :is/:where selector functions and keyframe selector aliases only when matching semantics are preserved",
        run: run_selector_is_where_compression_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::ShorthandCombining,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationBlock,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "combined safe shorthand declarations and adjacent longhands only with cascade-preserving proofs",
        run: run_shorthand_combining_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::VendorPrefixing,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationBlock,
        execution_mode: TransformTextLocalExecutionModeV0::FullDocument,
        detail: "inserted target-aware vendor-prefixed declaration synonyms when absent",
        run: run_vendor_prefixing_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::StalePrefixRemoval,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationBlock,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "removed explicit stale prefixed declarations only when an exact unprefixed peer proves equivalence",
        run: run_stale_prefix_removal_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::LightDarkLowering,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::FullDocument,
        detail: "lowered verified light-dark() colors with target-specific scheme fallbacks",
        run: run_light_dark_lowering_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::ColorMixLowering,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "lowered static srgb color-mix() references with static color operands",
        run: run_color_mix_lowering_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::OklchOklabLowering,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "lowered in-gamut oklab()/oklch() color references to srgb",
        run: run_oklch_oklab_lowering_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::ColorFunctionLowering,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "lowered static color(...) references with static channels",
        run: run_color_function_lowering_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::RelativeColorLowering,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "lowered static rgb(from ...) relative-color references to absolute srgb",
        run: run_relative_color_lowering_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::LogicalToPhysical,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationBlock,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "lowered logical properties only under static horizontal writing direction",
        run: run_logical_to_physical_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::ValueResolution,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::FullDocument,
        detail: "resolved whole-value references from unique local literal CSS Modules @value declarations",
        run: run_value_resolution_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::StaticVarSubstitution,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::FullDocument,
        detail: "resolved whole-value var() references from unique static :root custom properties",
        run: run_static_var_substitution_text_local,
    },
    TransformTextLocalPassHandlerV0 {
        kind: TransformPassKind::CalcReduction,
        window_scope: TransformTextLocalWindowScopeV0::DeclarationValue,
        execution_mode: TransformTextLocalExecutionModeV0::WindowBatch,
        detail: "reduced whole-value CSS math functions with static same-unit arithmetic and identity operations",
        run: run_calc_reduction_text_local,
    },
];

static STRUCTURAL_PASS_HANDLERS: [TransformStructuralPassHandlerV0; 21] = [
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::ImportInline,
        run: run_import_inline_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::ResolveCssModulesComposes,
        run: run_resolve_css_modules_composes_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::DesignTokenRouting,
        run: run_design_token_routing_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::HashCssModuleClassNames,
        run: run_hash_css_module_class_names_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::RuleDeduplication,
        run: run_rule_deduplication_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::RuleMerging,
        run: run_rule_merging_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::SelectorMerging,
        run: run_selector_merging_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::NestingUnwrap,
        run: run_nesting_unwrap_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::ScopeFlatten,
        run: run_scope_flatten_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::LayerFlatten,
        run: run_layer_flatten_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::SupportsStaticEval,
        run: run_supports_static_eval_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::MediaStaticEval,
        run: run_media_static_eval_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::ContainerStaticEval,
        run: run_container_static_eval_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::NativeCssStaticEval,
        run: run_native_css_static_eval_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::DeadMediaBranchRemoval,
        run: run_dead_media_branch_removal_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::DeadSupportsBranchRemoval,
        run: run_dead_supports_branch_removal_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::TreeShakeClass,
        run: run_tree_shake_class_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::TreeShakeKeyframes,
        run: run_tree_shake_keyframes_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::TreeShakeValue,
        run: run_tree_shake_value_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::TreeShakeCustomProperty,
        run: run_tree_shake_custom_property_structural,
    },
    TransformStructuralPassHandlerV0 {
        kind: TransformPassKind::EmptyRuleRemoval,
        run: run_empty_rule_removal_structural,
    },
];

pub fn execute_transform_passes_on_source(
    source: &str,
    requested: &[TransformPassKind],
) -> TransformExecutionSummaryV0 {
    execute_transform_passes_on_source_with_dialect(source, StyleDialect::Css, requested)
}

pub fn execute_transform_passes_on_source_with_dialect(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
) -> TransformExecutionSummaryV0 {
    let context = TransformExecutionContextV0::default();
    execute_transform_passes_on_source_with_dialect_and_context(
        source, dialect, requested, &context,
    )
}

#[cfg(feature = "transform-catalog-trace")]
pub fn execute_transform_passes_on_source_with_transform_catalog_trace(
    source: &str,
    requested: &[TransformPassKind],
) -> (
    TransformExecutionSummaryV0,
    omena_lawvere::TransformCatalogModelTraceV0,
) {
    execute_transform_passes_on_source_with_transform_catalog_trace_and_dialect(
        source,
        StyleDialect::Css,
        requested,
    )
}

#[cfg(feature = "transform-catalog-trace")]
pub fn execute_transform_passes_on_source_with_transform_catalog_trace_and_dialect(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
) -> (
    TransformExecutionSummaryV0,
    omena_lawvere::TransformCatalogModelTraceV0,
) {
    let summary = execute_transform_passes_on_source_with_dialect(source, dialect, requested);
    let trace = omena_lawvere::trace_transform_catalog_model_v0(
        requested,
        summary.ordered_pass_ids.clone(),
    );
    (summary, trace)
}

#[cfg(feature = "transform-catalog-trace")]
pub fn evaluate_transform_catalog_reorderability_with_differential_corpus(
    left: TransformPassKind,
    right: TransformPassKind,
    fixtures: &[&str],
) -> (
    omena_lawvere::ReorderabilityCertificateV0,
    omena_lawvere::TransformCatalogDifferentialCommutativityWitnessV0,
) {
    let cases = fixtures
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let left_first = execute_transform_passes_on_source(source, &[left]);
            let left_then_right =
                execute_transform_passes_on_source(&left_first.output_css, &[right]);
            let right_first = execute_transform_passes_on_source(source, &[right]);
            let right_then_left =
                execute_transform_passes_on_source(&right_first.output_css, &[left]);
            let left_then_right_mutation_count =
                left_first.mutation_count + left_then_right.mutation_count;
            let right_then_left_mutation_count =
                right_first.mutation_count + right_then_left.mutation_count;

            omena_lawvere::TransformCatalogDifferentialCommutativityCaseV0 {
                label: format!("fixture-{index}"),
                input_css: (*source).to_string(),
                left_then_right_css: left_then_right.output_css.clone(),
                right_then_left_css: right_then_left.output_css.clone(),
                left_then_right_mutation_count,
                right_then_left_mutation_count,
                equal_output: left_then_right.output_css == right_then_left.output_css,
            }
        })
        .collect::<Vec<_>>();
    let witness =
        omena_lawvere::transform_catalog_differential_commutativity_witness_v0(left, right, cases);
    let certificate =
        omena_lawvere::transform_catalog_reorderability_certificate_from_differential_v0(
            left, right, &witness,
        );
    (certificate, witness)
}

#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use execute_transform_passes_on_source_with_transform_catalog_trace; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn execute_transform_passes_on_source_with_lawvere_trace(
    source: &str,
    requested: &[TransformPassKind],
) -> (
    TransformExecutionSummaryV0,
    omena_lawvere::LawvereModelTraceV0,
) {
    execute_transform_passes_on_source_with_lawvere_trace_and_dialect(
        source,
        StyleDialect::Css,
        requested,
    )
}

#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use execute_transform_passes_on_source_with_transform_catalog_trace_and_dialect; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn execute_transform_passes_on_source_with_lawvere_trace_and_dialect(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
) -> (
    TransformExecutionSummaryV0,
    omena_lawvere::LawvereModelTraceV0,
) {
    let summary = execute_transform_passes_on_source_with_dialect(source, dialect, requested);
    let trace = omena_lawvere::trace_lawvere_model_v0(requested, summary.ordered_pass_ids.clone());
    (summary, trace)
}

#[cfg(feature = "transform-catalog-trace")]
#[allow(deprecated)]
#[deprecated(
    since = "0.4.0",
    note = "use evaluate_transform_catalog_reorderability_with_differential_corpus; removal is not before 1.0 and requires downstream migration plus zero audited non-compatibility uses"
)]
pub fn evaluate_lawvere_reorderability_with_differential_corpus(
    left: TransformPassKind,
    right: TransformPassKind,
    fixtures: &[&str],
) -> (
    omena_lawvere::ReorderabilityCertificateV0,
    omena_lawvere::LawvereDifferentialCommutativityWitnessV0,
) {
    let cases = fixtures
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let left_first = execute_transform_passes_on_source(source, &[left]);
            let left_then_right =
                execute_transform_passes_on_source(&left_first.output_css, &[right]);
            let right_first = execute_transform_passes_on_source(source, &[right]);
            let right_then_left =
                execute_transform_passes_on_source(&right_first.output_css, &[left]);
            let left_then_right_mutation_count =
                left_first.mutation_count + left_then_right.mutation_count;
            let right_then_left_mutation_count =
                right_first.mutation_count + right_then_left.mutation_count;

            omena_lawvere::LawvereDifferentialCommutativityCaseV0 {
                label: format!("fixture-{index}"),
                input_css: (*source).to_string(),
                left_then_right_css: left_then_right.output_css.clone(),
                right_then_left_css: right_then_left.output_css.clone(),
                left_then_right_mutation_count,
                right_then_left_mutation_count,
                equal_output: left_then_right.output_css == right_then_left.output_css,
            }
        })
        .collect::<Vec<_>>();
    let witness = omena_lawvere::lawvere_differential_commutativity_witness_v0(left, right, cases);
    let certificate =
        omena_lawvere::reorderability_certificate_from_differential_v0(left, right, &witness);
    (certificate, witness)
}

pub fn execute_transform_passes_on_source_with_dialect_and_context(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
) -> TransformExecutionSummaryV0 {
    execute_transform_passes_on_source_with_dialect_context_and_policy(
        source,
        dialect,
        requested,
        context,
        &TransformExecutionPolicyV0::default(),
    )
}

pub fn execute_transform_passes_on_source_with_dialect_context_and_policy(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    execution_policy: &TransformExecutionPolicyV0,
) -> TransformExecutionSummaryV0 {
    super::lex_cache::with_transform_lex_cache(|| {
        execute_transform_passes_on_source_with_active_lex_cache(
            source,
            dialect,
            requested,
            context,
            None,
            None,
            TransformExecutionRuntimePolicyV0 {
                verification: execution_policy,
                semantic_trust_recording: TransformSemanticTrustRecordingV0::Record,
                module_qualified_symbols: None,
                retained_class_names: &[],
                token_ownership_census: None,
                token_ownership_module_instance: None,
            },
        )
    })
}

pub fn execute_transform_passes_on_source_with_dialect_context_and_closed_world_bundle(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
) -> TransformExecutionSummaryV0 {
    execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_and_precision(
        source,
        dialect,
        requested,
        context,
        closed_world_bundle,
        classify_transform_reachability_precision(context, true, None),
    )
}

pub fn execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_and_precision(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    reachability_precision: FactPrecision,
) -> TransformExecutionSummaryV0 {
    execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_precision_and_policy(
        source,
        dialect,
        requested,
        context,
        closed_world_bundle,
        reachability_precision,
        &TransformExecutionPolicyV0::default(),
    )
}

pub fn execute_transform_passes_on_source_with_dialect_context_closed_world_bundle_precision_and_policy(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    reachability_precision: FactPrecision,
    execution_policy: &TransformExecutionPolicyV0,
) -> TransformExecutionSummaryV0 {
    super::lex_cache::with_transform_lex_cache(|| {
        execute_transform_passes_on_source_with_active_lex_cache(
            source,
            dialect,
            requested,
            context,
            Some(closed_world_bundle),
            Some(reachability_precision),
            TransformExecutionRuntimePolicyV0 {
                verification: execution_policy,
                semantic_trust_recording: TransformSemanticTrustRecordingV0::Record,
                module_qualified_symbols: None,
                retained_class_names: &[],
                token_ownership_census: None,
                token_ownership_module_instance: None,
            },
        )
    })
}

pub fn execute_transform_passes_on_module_with_dialect_context_and_closed_world_bundle(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    module_instance: &ModuleInstanceKeyV0,
) -> Result<TransformExecutionSummaryV0, TransformModuleQualifiedExecutionErrorV0> {
    execute_transform_passes_on_module_with_dialect_context_policy_and_closed_world_bundle(
        source,
        dialect,
        requested,
        context,
        closed_world_bundle,
        module_instance,
        classify_transform_reachability_precision(context, true, None),
        &TransformExecutionPolicyV0::default(),
    )
}

// Keep each execution authority explicit at this compatibility boundary.
#[allow(clippy::too_many_arguments)]
pub fn execute_transform_passes_on_module_with_dialect_context_policy_and_closed_world_bundle(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    module_instance: &ModuleInstanceKeyV0,
    reachability_precision: FactPrecision,
    execution_policy: &TransformExecutionPolicyV0,
) -> Result<TransformExecutionSummaryV0, TransformModuleQualifiedExecutionErrorV0> {
    execute_transform_passes_on_module_with_dialect_context_policy_and_closed_world_bundle_and_retained_class_names(
        source,
        dialect,
        requested,
        context,
        closed_world_bundle,
        module_instance,
        reachability_precision,
        execution_policy,
        &[],
    )
}

// Keep each execution authority explicit at this compatibility boundary.
#[allow(clippy::too_many_arguments)]
pub fn execute_transform_passes_on_module_with_dialect_context_policy_and_closed_world_bundle_and_retained_class_names(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    module_instance: &ModuleInstanceKeyV0,
    reachability_precision: FactPrecision,
    execution_policy: &TransformExecutionPolicyV0,
    retained_class_names: &[String],
) -> Result<TransformExecutionSummaryV0, TransformModuleQualifiedExecutionErrorV0> {
    execute_transform_passes_on_module_with_optional_token_ownership_census(
        source,
        dialect,
        requested,
        context,
        closed_world_bundle,
        module_instance,
        reachability_precision,
        execution_policy,
        retained_class_names,
        None,
        None,
    )
}

impl CssModuleTokenOwnershipCensusV0 {
    /// Executes one module while using this product census as ownership admission authority.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_module_transform_passes_with_ownership_admission(
        &self,
        source: &str,
        dialect: StyleDialect,
        requested: &[TransformPassKind],
        context: &TransformExecutionContextV0,
        closed_world_bundle: &ClosedWorldBundleV0,
        module_instance: &ModuleInstanceKeyV0,
        reachability_precision: FactPrecision,
        execution_policy: &TransformExecutionPolicyV0,
        retained_class_names: &[String],
    ) -> Result<TransformExecutionSummaryV0, TransformModuleQualifiedExecutionErrorV0> {
        self.execute_module_transform_passes_with_ownership_admission_for_identity(
            source,
            dialect,
            requested,
            context,
            closed_world_bundle,
            module_instance,
            module_instance,
            reachability_precision,
            execution_policy,
            retained_class_names,
        )
    }

    /// Executes one module while comparing ownership evidence in its census identity space.
    ///
    /// `module_instance` remains the sealed-bundle lookup and diagnostic identity. The separate
    /// `ownership_module_instance` is the identity used by the census producer, which can be
    /// workspace-root relative even when bundle keys are absolute.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_module_transform_passes_with_ownership_admission_for_identity(
        &self,
        source: &str,
        dialect: StyleDialect,
        requested: &[TransformPassKind],
        context: &TransformExecutionContextV0,
        closed_world_bundle: &ClosedWorldBundleV0,
        module_instance: &ModuleInstanceKeyV0,
        ownership_module_instance: &ModuleInstanceKeyV0,
        reachability_precision: FactPrecision,
        execution_policy: &TransformExecutionPolicyV0,
        retained_class_names: &[String],
    ) -> Result<TransformExecutionSummaryV0, TransformModuleQualifiedExecutionErrorV0> {
        execute_transform_passes_on_module_with_optional_token_ownership_census(
            source,
            dialect,
            requested,
            context,
            closed_world_bundle,
            module_instance,
            reachability_precision,
            execution_policy,
            retained_class_names,
            Some(self),
            Some(ownership_module_instance),
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_transform_passes_on_module_with_optional_token_ownership_census(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    closed_world_bundle: &ClosedWorldBundleV0,
    module_instance: &ModuleInstanceKeyV0,
    reachability_precision: FactPrecision,
    execution_policy: &TransformExecutionPolicyV0,
    retained_class_names: &[String],
    token_ownership_census: Option<&CssModuleTokenOwnershipCensusV0>,
    token_ownership_module_instance: Option<&ModuleInstanceKeyV0>,
) -> Result<TransformExecutionSummaryV0, TransformModuleQualifiedExecutionErrorV0> {
    let Some(module_qualified_symbols) = closed_world_bundle
        .reachability()
        .symbols_for_module(module_instance)
    else {
        return Err(
            TransformModuleQualifiedExecutionErrorV0::UnknownModuleInstance {
                module_instance: module_instance.clone(),
            },
        );
    };

    Ok(super::lex_cache::with_transform_lex_cache(|| {
        execute_transform_passes_on_source_with_active_lex_cache(
            source,
            dialect,
            requested,
            context,
            Some(closed_world_bundle),
            Some(reachability_precision),
            TransformExecutionRuntimePolicyV0 {
                verification: execution_policy,
                semantic_trust_recording: TransformSemanticTrustRecordingV0::Record,
                module_qualified_symbols: Some(module_qualified_symbols),
                retained_class_names,
                token_ownership_census,
                token_ownership_module_instance,
            },
        )
    }))
}

#[doc(hidden)]
pub fn execute_transform_passes_on_source_with_dialect_and_context_without_lex_cache_for_measurement(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
) -> TransformExecutionSummaryV0 {
    execute_transform_passes_on_source_with_active_lex_cache(
        source,
        dialect,
        requested,
        context,
        None,
        None,
        TransformExecutionRuntimePolicyV0 {
            verification: &TransformExecutionPolicyV0::default(),
            semantic_trust_recording: TransformSemanticTrustRecordingV0::Record,
            module_qualified_symbols: None,
            retained_class_names: &[],
            token_ownership_census: None,
            token_ownership_module_instance: None,
        },
    )
}

#[doc(hidden)]
pub fn execute_transform_passes_on_source_with_dialect_and_context_without_semantic_trust_for_measurement(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
) -> TransformExecutionSummaryV0 {
    super::lex_cache::with_transform_lex_cache(|| {
        execute_transform_passes_on_source_with_active_lex_cache(
            source,
            dialect,
            requested,
            context,
            None,
            None,
            TransformExecutionRuntimePolicyV0 {
                verification: &TransformExecutionPolicyV0::default(),
                semantic_trust_recording: TransformSemanticTrustRecordingV0::OmitForMeasurement,
                module_qualified_symbols: None,
                retained_class_names: &[],
                token_ownership_census: None,
                token_ownership_module_instance: None,
            },
        )
    })
}

fn dispatch_text_local_pass(
    pass_id: &'static str,
    handler: TransformTextLocalPassHandlerV0,
    current_ir: &TransformIrV0,
    dialect: StyleDialect,
    linked_stylesheets: bool,
    context: &TransformExecutionContextV0,
) -> Option<TransformPassDispatchResultV0> {
    debug_assert_eq!(
        omena_transform_cst::transform_pass_class(handler.kind),
        TransformPassClassV0::TextLocal
    );
    if context
        .resolved_target_syntax
        .as_deref()
        .is_some_and(|p| !p.known_targets)
        && matches!(
            handler.kind,
            TransformPassKind::VendorPrefixing
                | TransformPassKind::StalePrefixRemoval
                | TransformPassKind::LightDarkLowering
                | TransformPassKind::ColorMixLowering
                | TransformPassKind::OklchOklabLowering
                | TransformPassKind::ColorFunctionLowering
                | TransformPassKind::RelativeColorLowering
                | TransformPassKind::LogicalToPhysical
        )
    {
        return Some(TransformPassDispatchResultV0::no_change(
            pass_id,
            current_ir.source_text().len(),
            TransformNoChangeReasonV0::UnverifiedTargetSyntax,
            "a resolved browser release and syntax evidence are required for target rewrites",
        ));
    }
    if handler.kind == TransformPassKind::StaticVarSubstitution
        && (context.closed_style_world == Some(false)
            || linked_stylesheets
            || context.cascade_peers.is_some())
    {
        return Some(TransformPassDispatchResultV0::blocked(
            pass_id,
            current_ir.source_text().len(),
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::ClosedStyleWorldBundle,
            },
            "static variable resolution requires the complete selected declaration environment",
        ));
    }
    let input = TransformTextLocalPassInputV0::from_ir(
        current_ir,
        handler.window_scope,
        handler.execution_mode,
        dialect,
        context,
    );
    let output = (handler.run)(input);
    let input_byte_len = output.input_byte_len();
    let mutation_count = output.mutation_count;
    let provenance_mutation_spans = output.provenance_mutation_spans().to_vec();
    let next_css = output.into_document_css();
    if handler.kind == TransformPassKind::StaticVarSubstitution
        && mutation_count == 0
        && !crate::domains::custom_property::collect_custom_property_references_in_value(&next_css)
            .is_empty()
    {
        return Some(TransformPassDispatchResultV0::blocked(
            pass_id,
            input_byte_len,
            TransformBlockedReasonV0::PrecisionBelowFloor {
                required: FactPrecision::Exact,
                observed: FactPrecision::Unknown,
            },
            "no element-scoped variable substitution has a proven stable and grammar-valid result",
        ));
    }
    let mut result = TransformPassDispatchResultV0::textual_mutation(
        pass_id,
        input_byte_len,
        next_css,
        mutation_count,
        handler.detail,
    );
    if !provenance_mutation_spans.is_empty() {
        result.provenance_mutation_spans = Some(provenance_mutation_spans);
    }
    Some(result)
}

fn run_whitespace_strip_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| normalize_css_whitespace(source, dialect))
}

fn run_comment_strip_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| strip_css_comments(source, dialect))
}

fn run_number_compression_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| compress_css_numbers(source, dialect))
}

fn run_unit_normalization_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| normalize_css_units(source, dialect))
}

fn run_color_compression_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| compress_css_colors(source, dialect))
}

fn run_url_quote_strip_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| strip_css_url_quotes(source, dialect))
}

fn run_string_quote_normalize_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| {
        normalize_css_string_quotes(source, dialect)
    })
}

fn run_selector_is_where_compression_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| {
        compress_css_is_where_selectors(source, dialect)
    })
}

fn run_shorthand_combining_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| combine_css_shorthands(source, dialect))
}

fn run_vendor_prefixing_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        let vendor_prefix_policy = context
            .vendor_prefix_policy
            .unwrap_or_else(TransformVendorPrefixPolicyV0::conservative);
        add_css_vendor_prefixes(
            source,
            dialect,
            vendor_prefix_policy,
            context.resolved_target_syntax.as_deref(),
        )
    })
}

fn run_stale_prefix_removal_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        remove_stale_css_vendor_prefixes(source, dialect, context.resolved_target_syntax.as_deref())
    })
}

fn run_light_dark_lowering_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        lower_css_light_dark(source, dialect, context.resolved_target_syntax.as_deref())
    })
}

fn run_color_mix_lowering_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        lower_css_color_mix(source, dialect, context.resolved_target_syntax.as_deref())
    })
}

fn run_oklch_oklab_lowering_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        lower_css_oklab_oklch(source, dialect, context.resolved_target_syntax.as_deref())
    })
}

fn run_color_function_lowering_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        lower_css_color_function(source, dialect, context.resolved_target_syntax.as_deref())
    })
}

fn run_relative_color_lowering_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        lower_relative_color(source, dialect, context.resolved_target_syntax.as_deref())
    })
}

fn run_logical_to_physical_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        lower_css_logical_to_physical(source, dialect, context.resolved_target_syntax.is_some())
    })
}

fn run_value_resolution_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, context| {
        resolve_static_css_modules_values(source, dialect, &context.css_module_value_resolutions)
    })
}

fn run_static_var_substitution_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    input.rewrite_text_local(|source, dialect, _context| {
        substitute_static_css_custom_properties(source, dialect)
    })
}

fn run_calc_reduction_text_local(
    input: TransformTextLocalPassInputV0<'_>,
) -> TransformTextLocalPassOutputV0<'_> {
    let mut folds = crate::domains::calc::CalcFolds::default();
    input.rewrite_text_local(|source, dialect, _| {
        crate::domains::calc::reduce_css_calc_with_lexer(source, dialect, &mut folds)
    })
}

fn dispatch_module_evaluation_pass(
    pass_id: &'static str,
    pass: TransformPassKind,
    input_css: &str,
    dialect: StyleDialect,
    context: &TransformExecutionContextV0,
) -> Option<TransformPassDispatchResultV0> {
    let input_byte_len = input_css.len();
    match pass {
        TransformPassKind::ScssModuleEvaluate
            if matches!(dialect, StyleDialect::Scss | StyleDialect::Sass) =>
        {
            if let Some(evaluation) = context.scss_module_evaluation.as_ref() {
                let materialized = materialize_transform_module_evaluation_output(
                    input_css,
                    dialect,
                    context,
                    evaluation,
                    "applied explicit SCSS module evaluation native edit output from the evaluator boundary",
                    "preserved SCSS source because native evaluator edits did not match the oracle boundary",
                );
                let mutation_count = usize::from(input_css != materialized.css);
                let mut result = TransformPassDispatchResultV0::textual_mutation(
                    pass_id,
                    input_byte_len,
                    materialized.css,
                    mutation_count,
                    materialized.detail,
                );
                result.css_module_evaluation = Some(evaluation.clone());
                Some(result)
            } else {
                Some(TransformPassDispatchResultV0::blocked(
                    pass_id,
                    input_byte_len,
                    TransformBlockedReasonV0::MissingPrecondition {
                        precondition: TransformPreconditionV0::EvaluatorOutput {
                            profile: TransformEvaluationProfileV0::Scss,
                        },
                    },
                    "requires explicit SCSS evaluator output before mutation",
                ))
            }
        }
        TransformPassKind::ScssModuleEvaluate => Some(TransformPassDispatchResultV0::profile_only(
            pass_id,
            input_byte_len,
            TransformEvaluationProfileV0::Scss,
            "requires explicit SCSS evaluator output before mutation",
        )),
        TransformPassKind::LessModuleEvaluate if dialect == StyleDialect::Less => {
            if let Some(evaluation) = context.less_module_evaluation.as_ref() {
                let materialized = materialize_transform_module_evaluation_output(
                    input_css,
                    dialect,
                    context,
                    evaluation,
                    "applied explicit Less module evaluation native edit output from the evaluator boundary",
                    "preserved Less source because native evaluator edits did not match the oracle boundary",
                );
                let mutation_count = usize::from(input_css != materialized.css);
                let mut result = TransformPassDispatchResultV0::textual_mutation(
                    pass_id,
                    input_byte_len,
                    materialized.css,
                    mutation_count,
                    materialized.detail,
                );
                result.css_module_evaluation = Some(evaluation.clone());
                Some(result)
            } else {
                Some(TransformPassDispatchResultV0::blocked(
                    pass_id,
                    input_byte_len,
                    TransformBlockedReasonV0::MissingPrecondition {
                        precondition: TransformPreconditionV0::EvaluatorOutput {
                            profile: TransformEvaluationProfileV0::Less,
                        },
                    },
                    "requires explicit Less evaluator output before mutation",
                ))
            }
        }
        TransformPassKind::LessModuleEvaluate => Some(TransformPassDispatchResultV0::profile_only(
            pass_id,
            input_byte_len,
            TransformEvaluationProfileV0::Less,
            "requires explicit Less evaluator output before mutation",
        )),
        _ => None,
    }
}

fn dispatch_structural_pass(
    pass_id: &'static str,
    handler: TransformStructuralPassHandlerV0,
    current_ir: &mut TransformIrV0,
    context: TransformStructuralDispatchContextV0<'_>,
) -> Option<TransformPassDispatchResultV0> {
    debug_assert_eq!(
        omena_transform_cst::transform_pass_class(handler.kind),
        TransformPassClassV0::Structural
    );
    if context
        .execution
        .resolved_target_syntax
        .as_deref()
        .is_some_and(|p| !p.known_targets)
        && matches!(
            handler.kind,
            TransformPassKind::NestingUnwrap
                | TransformPassKind::ScopeFlatten
                | TransformPassKind::LayerFlatten
                | TransformPassKind::SupportsStaticEval
                | TransformPassKind::DeadSupportsBranchRemoval
        )
    {
        return Some(TransformPassDispatchResultV0::no_change(
            pass_id,
            current_ir.source_text().len(),
            TransformNoChangeReasonV0::UnverifiedTargetSyntax,
            "structural lowering requires a known browser release and syntax evidence",
        ));
    }
    let decision_policy = transform_structural_decision_policy(handler.kind)?;
    let input_byte_len = current_ir.source_text().len();
    reset_structural_ir_transaction_mutation_span_batches();
    let mut result = (handler.run)(TransformStructuralPassInputV0 {
        pass_id,
        kind: handler.kind,
        decision_policy,
        reachability_precision: classify_transform_reachability_precision(
            context.execution,
            context.closed_world_bundle.is_some(),
            context.reachability_precision_ceiling,
        ),
        current_ir,
        input_byte_len,
        dialect: context.dialect,
        context: context.execution,
        closed_world_bundle: context.closed_world_bundle,
        module_qualified_symbols: context.module_qualified_symbols,
        module_reachable_class_names: context.module_reachable_class_names,
    });
    let span_batches = take_structural_ir_transaction_mutation_span_batches();
    #[cfg(test)]
    if result.document_ir_updated && REJECT_AFTER_MUTATION.replace(false) {
        return Some(TransformPassDispatchResultV0::rejected(
            pass_id,
            input_byte_len,
            TransformRejectionReasonV0::IrTransaction { pass: handler.kind },
            "injected rejection after materialization",
        ));
    }
    if !result.document_ir_updated {
        // An abandoned intermediate commit is not publication evidence.
        result.provenance_mutation_spans = None;
        return Some(result);
    }
    if let Some(mutation_spans) = compose_ir_transaction_mutation_span_batches(
        input_byte_len,
        current_ir.source_text().len(),
        span_batches.as_slice(),
    ) {
        result.provenance_mutation_spans = Some(mutation_spans);
    }
    Some(result)
}

#[derive(Clone, Copy)]
struct TransformStructuralDispatchContextV0<'a> {
    dialect: StyleDialect,
    execution: &'a TransformExecutionContextV0,
    closed_world_bundle: Option<&'a ClosedWorldBundleV0>,
    module_qualified_symbols: Option<&'a ModuleQualifiedSymbolSetV0>,
    module_reachable_class_names: Option<&'a [String]>,
    reachability_precision_ceiling: Option<FactPrecision>,
}

pub fn classify_transform_reachability_precision(
    context: &TransformExecutionContextV0,
    closed_world_bundle_available: bool,
    precision_ceiling: Option<FactPrecision>,
) -> FactPrecision {
    let observed = if closed_world_bundle_available {
        // A closed bundle is conservative by default; only a witness-derived ceiling preserves Exact.
        if precision_ceiling == Some(FactPrecision::Exact) {
            FactPrecision::Exact
        } else {
            FactPrecision::Conservative
        }
    } else if !context.reachable_class_names.is_empty()
        || !context.reachable_keyframe_names.is_empty()
        || !context.reachable_value_names.is_empty()
        || !context.reachable_custom_property_names.is_empty()
    {
        FactPrecision::Heuristic
    } else {
        FactPrecision::Unknown
    };
    precision_ceiling.map_or(observed, |ceiling| observed.bounded_by(ceiling))
}

fn dispatch_emission_pass(
    pass_id: &'static str,
    pass: TransformPassKind,
    input_byte_len: usize,
) -> Option<TransformPassDispatchResultV0> {
    match pass {
        TransformPassKind::PrintCss => Some(TransformPassDispatchResultV0::no_change(
            pass_id,
            input_byte_len,
            TransformNoChangeReasonV0::EmissionBoundary,
            "observed final emission boundary",
        )),
        _ => None,
    }
}

fn run_import_inline_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    if input.dialect != StyleDialect::Less && input.context.import_inlines.is_empty() {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::ResolvedImportReplacements,
            },
            "requires explicit resolved import replacements before mutation",
        );
    }
    let dialect = input.dialect;
    let import_inlines = input.context.import_inlines.clone();
    let linked = input.module_qualified_symbols.is_some();
    let Ok(mutation_count) =
        inline_css_imports_in_ir(input.current_ir_mut(), dialect, &import_inlines, linked)
    else {
        return input
            .ir_rejected("typed IR transaction rejected the import-inline structural rewrite");
    };
    let mut result = input.ir_mutation_result(
        mutation_count,
        "replaced resolved @import directives and optional Less imports",
    );
    result.css_import_inlines = import_inlines;
    result
}

fn run_resolve_css_modules_composes_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let explicit_resolutions = input.context.css_module_composes_resolutions.clone();
    let resolutions =
        css_module_composes_resolutions_for_ir(input.current_ir, dialect, &explicit_resolutions);
    if resolutions.is_empty() {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::CssModulesComposesResolution,
            },
            "requires CSS Modules composes declarations or an explicit export set before mutation",
        );
    }
    let Ok(mutation_count) =
        resolve_css_module_composes_in_ir(input.current_ir_mut(), dialect, &resolutions)
    else {
        return input.ir_rejected(
            "typed IR transaction rejected the CSS Modules composes structural rewrite",
        );
    };
    let mut result = input.ir_mutation_result(
        mutation_count,
        "removed resolved CSS Modules composes declarations using an explicit export set",
    );
    result.css_module_composes_exports = resolutions;
    result
}

fn run_design_token_routing_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    if input.context.design_token_routes.is_empty() {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::DesignTokenRoutes,
            },
            "requires explicit bridge design-token routes before mutation",
        );
    }
    let dialect = input.dialect;
    let design_token_routes = input.context.design_token_routes.clone();
    let Ok(mutation_count) =
        route_design_token_values_in_ir(input.current_ir_mut(), dialect, &design_token_routes)
    else {
        return input
            .ir_rejected("typed IR transaction rejected the design-token structural rewrite");
    };
    let mut result = input.ir_mutation_result(
        mutation_count,
        "routed whole-value design-token references through explicit bridge token routes",
    );
    result.design_token_routes = design_token_routes;
    result
}

fn run_hash_css_module_class_names_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let class_name_rewrites = input.context.class_name_rewrites.clone();
    let emit_module_css = input.context.emit_module_css == Some(true);
    let Ok(mutation_count) = rewrite_css_module_class_names_in_ir(
        input.current_ir_mut(),
        dialect,
        &class_name_rewrites,
        emit_module_css,
    ) else {
        return input.ir_rejected(
            "typed IR transaction rejected the CSS Modules class hashing structural rewrite",
        );
    };
    if !emit_module_css && mutation_count == 0 && class_name_rewrites.is_empty() {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::SelectorIdentity,
            },
            "requires an explicit selector identity map or CSS Modules scope markers before mutation",
        );
    }
    if mutation_count == 0 {
        return TransformPassDispatchResultV0::no_change(
            input.pass_id,
            input.input_byte_len,
            TransformNoChangeReasonV0::NoMatchingSelectorRewrite,
            "observed CSS Modules class hashing boundary without matching selector rewrites",
        );
    }
    input.ir_mutation_result(
        mutation_count,
        "rewrote CSS Modules class selectors and scope markers through the structural IR boundary",
    )
}

fn run_rule_deduplication_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let mutation_count = match dedupe_exact_css_rules_in_ir(input.current_ir_mut(), dialect) {
        Ok(result) => result,
        Err(_) => {
            return input
                .ir_rejected("typed IR transaction rejected the rule deduplication rewrite");
        }
    };
    input.ir_mutation_result(
        mutation_count,
        "removed cascade-safe duplicate ordinary rules while preserving the final occurrence",
    )
}

fn run_rule_merging_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let Ok(mutation_count) =
        merge_adjacent_same_selector_css_rules_in_ir(input.current_ir_mut(), dialect)
    else {
        return input.ir_rejected("typed IR transaction rejected the rule merging rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "merged adjacent same-selector ordinary rule runs without reordering declarations",
    )
}

fn run_selector_merging_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let Ok(mutation_count) =
        merge_adjacent_same_block_css_selectors_in_ir(input.current_ir_mut(), dialect)
    else {
        return input.ir_rejected("typed IR transaction rejected the selector merging rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "merged adjacent ordinary rule runs with identical declaration blocks",
    )
}

fn run_nesting_unwrap_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let policy = input.context.resolved_target_syntax.clone();
    let Ok(mutation_count) =
        unwrap_css_nesting_in_ir(input.current_ir_mut(), dialect, policy.as_deref())
    else {
        return input.ir_rejected("typed IR transaction rejected the nesting structural rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "unwrapped nested ordinary rules and conditional group rules",
    )
}

fn run_scope_flatten_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let Ok(mutation_count) = flatten_css_scopes_in_ir(input.current_ir_mut(), dialect) else {
        return input.ir_rejected("typed IR transaction rejected the scope structural rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "flattened only @scope candidates accepted by the cascade scope-flatten proof",
    )
}

fn run_layer_flatten_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    if input.closed_world_bundle().is_some() {
        let dialect = input.dialect;
        let Ok(mutation_count) = flatten_css_layers_in_ir(input.current_ir_mut(), dialect, true)
        else {
            return input.ir_rejected("typed IR transaction rejected the layer structural rewrite");
        };
        input.ir_mutation_result(
            mutation_count,
            "flattened only @layer candidates accepted by the closed-bundle cascade proof",
        )
    } else {
        TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::ClosedStyleWorldBundle,
            },
            "requires an explicit closed-style-world bundle witness before mutation",
        )
    }
}

fn run_supports_static_eval_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let assumption = input.context.supports_assumption();
    let Ok(mutation_count) =
        evaluate_static_supports_rules_in_ir(input.current_ir_mut(), dialect, assumption)
    else {
        return input
            .ir_rejected("typed IR transaction rejected the supports static structural rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "evaluated simple @supports branches with cascade supports-static witness",
    )
}

fn run_media_static_eval_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let Ok(mutation_count) = evaluate_static_media_rules_in_ir(input.current_ir_mut(), dialect)
    else {
        return input
            .ir_rejected("typed IR transaction rejected the media static structural rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "evaluated literal @media all/not all branches and normalized simple min/max media ranges",
    )
}

fn run_container_static_eval_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let Ok(mutation_count) = evaluate_static_container_rules_in_ir(input.current_ir_mut(), dialect)
    else {
        return input
            .ir_rejected("typed IR transaction rejected the container static structural rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "removed @container branches whose size condition is provably unsatisfiable",
    )
}

fn run_native_css_static_eval_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    if input.dialect == StyleDialect::Css {
        let dialect = input.dialect;
        let mutation_count = match evaluate_native_css_static_values_in_ir(input.current_ir_mut(), dialect) {
            Ok(count) => count,
            Err(crate::helpers::ir_transaction::TransformIrSourceReplacementErrorV0::NodeKeyIssuance(error)) => {
                return TransformPassDispatchResultV0::rejected(
                    input.pass_id,
                    input.input_byte_len,
                    TransformRejectionReasonV0::NodeKeyIssuance { error },
                    "checked node key issuance rejected native CSS evaluation before mutation",
                );
            }
            Err(_) => return input.ir_rejected("typed IR transaction rejected the native CSS static structural rewrite"),
        };
        input.ir_mutation_result(
            mutation_count,
            "folded fully static native CSS if() values and native CSS function calls while preserving runtime-dependent constructs",
        )
    } else {
        TransformPassDispatchResultV0::no_change(
            input.pass_id,
            input.input_byte_len,
            TransformNoChangeReasonV0::DialectNotApplicable,
            "preserved non-CSS dialect because native CSS static evaluation is CSS-only",
        )
    }
}

fn run_dead_media_branch_removal_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let drop_dark_mode_media_queries = input.context.drop_dark_mode_media_queries;
    let Ok(mutation_count) = evaluate_dead_media_branch_rules_in_ir(
        input.current_ir_mut(),
        dialect,
        drop_dark_mode_media_queries,
    ) else {
        return input
            .ir_rejected("typed IR transaction rejected the dead media structural rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "removed dead @media branches through the static cascade witness evaluator",
    )
}

fn run_dead_supports_branch_removal_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let assumption = input.context.supports_assumption();
    let Ok(mutation_count) =
        evaluate_static_supports_rules_in_ir(input.current_ir_mut(), dialect, assumption)
    else {
        return input
            .ir_rejected("typed IR transaction rejected the dead supports structural rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "removed dead @supports branches through the static cascade witness evaluator",
    )
}

fn run_tree_shake_class_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    if let Some(reason) = input.precision_blocker() {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            reason,
            "requires an explicit closed-world bundle before mutation",
        );
    }
    let Some(bundle) = input.closed_world_bundle() else {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::ClosedWorldBundle,
            },
            "requires an explicit closed-world bundle before mutation",
        );
    };
    let dialect = input.dialect;
    let reachable_class_names = input.module_reachable_class_names.map_or_else(
        || bundle.reachability().class_names().to_vec(),
        <[String]>::to_vec,
    );
    let Ok(removals) =
        tree_shake_css_class_rules_in_ir(input.current_ir_mut(), dialect, &reachable_class_names)
    else {
        return input
            .ir_rejected("typed IR transaction rejected the class tree-shake structural rewrite");
    };
    let mutation_count = removals.len();
    let mut result = input.ir_mutation_result(
        mutation_count,
        "removed unreachable class-owned selector rules under an explicit closed-world bundle",
    );
    result.semantic_removals = removals
        .into_iter()
        .map(|removal| removal.into_public(input.pass_id))
        .collect();
    result
}

fn run_tree_shake_keyframes_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    if let Some(reason) = input.precision_blocker() {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            reason,
            "requires an explicit closed-world bundle before mutation",
        );
    }
    let Some(bundle) = input.closed_world_bundle() else {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::ClosedWorldBundle,
            },
            "requires an explicit closed-world bundle before mutation",
        );
    };
    let dialect = input.dialect;
    let reachable_keyframe_names = input.module_qualified_symbols.map_or_else(
        || bundle.reachability().keyframe_names().to_vec(),
        |symbols| symbols.keyframe_names().to_vec(),
    );
    let reachable_class_names = input.module_reachable_class_names.map_or_else(
        || bundle.reachability().class_names().to_vec(),
        <[String]>::to_vec,
    );
    let Ok(removals) = tree_shake_css_keyframes_in_ir(
        input.current_ir_mut(),
        dialect,
        &reachable_keyframe_names,
        &reachable_class_names,
    ) else {
        return input.ir_rejected(
            "typed IR transaction rejected the keyframes tree-shake structural rewrite",
        );
    };
    let mutation_count = removals.len();
    let mut result = input.ir_mutation_result(
        mutation_count,
        "removed unreferenced @keyframes under an explicit closed-world bundle",
    );
    result.semantic_removals = removals
        .into_iter()
        .map(|removal| removal.into_public(input.pass_id))
        .collect();
    result
}

fn run_tree_shake_value_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    if let Some(reason) = input.precision_blocker() {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            reason,
            "requires an explicit closed-world bundle before mutation",
        );
    }
    let Some(bundle) = input.closed_world_bundle() else {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::ClosedWorldBundle,
            },
            "requires an explicit closed-world bundle before mutation",
        );
    };
    let dialect = input.dialect;
    let reachable_value_names = input.module_qualified_symbols.map_or_else(
        || bundle.reachability().value_names().to_vec(),
        |symbols| symbols.value_names().to_vec(),
    );
    let reachable_keyframe_names = input.module_qualified_symbols.map_or_else(
        || bundle.reachability().keyframe_names().to_vec(),
        |symbols| symbols.keyframe_names().to_vec(),
    );
    let reachable_class_names = input.module_reachable_class_names.map_or_else(
        || bundle.reachability().class_names().to_vec(),
        <[String]>::to_vec,
    );
    let Ok(removals) = tree_shake_css_modules_values_in_ir(
        input.current_ir_mut(),
        dialect,
        &reachable_value_names,
        &reachable_keyframe_names,
        &reachable_class_names,
    ) else {
        return input.ir_rejected(
            "typed IR transaction rejected the CSS Modules value tree-shake structural rewrite",
        );
    };
    let mutation_count = removals.len();
    let mut result = input.ir_mutation_result(
        mutation_count,
        "removed unreachable local CSS Modules @value declarations under an explicit closed-world bundle",
    );
    result.semantic_removals = removals
        .into_iter()
        .map(|removal| removal.into_public(input.pass_id))
        .collect();
    result
}

fn run_tree_shake_custom_property_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    if let Some(reason) = input.precision_blocker() {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            reason,
            "requires an explicit closed-world bundle before mutation",
        );
    }
    let Some(bundle) = input.closed_world_bundle() else {
        return TransformPassDispatchResultV0::blocked(
            input.pass_id,
            input.input_byte_len,
            TransformBlockedReasonV0::MissingPrecondition {
                precondition: TransformPreconditionV0::ClosedWorldBundle,
            },
            "requires an explicit closed-world bundle before mutation",
        );
    };
    let dialect = input.dialect;
    let reachable_custom_property_names = input.module_qualified_symbols.map_or_else(
        || bundle.reachability().custom_property_names().to_vec(),
        |symbols| symbols.custom_property_names().to_vec(),
    );
    let reachable_keyframe_names = input.module_qualified_symbols.map_or_else(
        || bundle.reachability().keyframe_names().to_vec(),
        |symbols| symbols.keyframe_names().to_vec(),
    );
    let reachable_class_names = input.module_reachable_class_names.map_or_else(
        || bundle.reachability().class_names().to_vec(),
        <[String]>::to_vec,
    );
    let Ok(removals) = tree_shake_css_custom_properties_in_ir(
        input.current_ir_mut(),
        dialect,
        &reachable_custom_property_names,
        &reachable_keyframe_names,
        &reachable_class_names,
    ) else {
        return input.ir_rejected(
            "typed IR transaction rejected the custom-property tree-shake structural rewrite",
        );
    };
    let mutation_count = removals.len();
    let mut result = input.ir_mutation_result(
        mutation_count,
        "removed unreachable custom-property declarations under an explicit closed-world bundle",
    );
    result.semantic_removals = removals
        .into_iter()
        .map(|removal| removal.into_public(input.pass_id))
        .collect();
    result
}

fn run_empty_rule_removal_structural(
    mut input: TransformStructuralPassInputV0<'_>,
) -> TransformPassDispatchResultV0 {
    let dialect = input.dialect;
    let Ok(mutation_count) = remove_empty_css_rules_in_ir(input.current_ir_mut(), dialect) else {
        return input
            .ir_rejected("typed IR transaction rejected the empty-rule structural rewrite");
    };
    input.ir_mutation_result(
        mutation_count,
        "removed ordinary empty rules with no comments or at-rule semantics",
    )
}

fn execute_transform_passes_on_source_with_active_lex_cache(
    source: &str,
    dialect: StyleDialect,
    requested: &[TransformPassKind],
    context: &TransformExecutionContextV0,
    explicit_closed_world_bundle: Option<&ClosedWorldBundleV0>,
    reachability_precision_ceiling: Option<FactPrecision>,
    runtime_policy: TransformExecutionRuntimePolicyV0<'_>,
) -> TransformExecutionSummaryV0 {
    reset_structural_ir_transaction_telemetry();
    let refuse = |failure| {
        // All passes form one publication. Never retain effects or receipts
        // from a prefix when the evidence for a later mutation cannot be issued.
        reset_structural_ir_transaction_telemetry();
        refused_transform_execution_summary(
            source,
            requested,
            failure,
            runtime_policy
                .verification
                .strict_policy
                .as_ref()
                .map(|policy| policy.profile_id),
        )
    };
    if let Some(error) = &context.node_key_issuance_error {
        return refuse(ExecutionRefusal::NodeKey(error.clone()));
    }
    let pass_plan = match plan_transform_passes_checked(requested) {
        Ok(plan) => plan,
        Err(error) => return refuse(ExecutionRefusal::Planning(error)),
    };
    let pass_registry = default_transform_pass_registry();
    let stable_ir =
        build_stable_transform_ir_from_source(source, dialect, "omena-transform-passes.execution");
    let stable_ir_nodes = stable_ir.into_nodes();
    let mut coordinate_map = TransformSpanCoordinateMapV0::new(source.len());
    let requested_pass_ids = requested.iter().map(|pass| pass.id()).collect::<Vec<_>>();
    let ordered_pass_ids = pass_plan.ordered_pass_ids.clone();
    let mut document = TransformExecutionDocumentV0::new(source, dialect);
    let closed_world_bundle = explicit_closed_world_bundle;
    let module_qualified_symbols = runtime_policy.module_qualified_symbols;
    let module_reachable_class_names = module_qualified_symbols.map(|symbols| {
        let mut class_names = symbols.class_names().to_vec();
        class_names.extend(runtime_policy.retained_class_names.iter().cloned());
        class_names.sort();
        class_names.dedup();
        class_names
    });
    let mut decisions = Vec::new();
    let mut outcomes = Vec::new();
    let mut css_module_evaluation = None;
    let mut css_import_inlines = Vec::new();
    let mut css_module_composes_exports = Vec::new();
    let mut design_token_routes = Vec::new();
    let mut semantic_removals = Vec::new();
    let mut outcome_mutation_spans = Vec::new();
    let mut cascade_proof_obligations = Vec::new();
    let mut winner_equality_obligations = Vec::<TransformWinnerEqualityObligationV0>::new();
    let mut semantic_preservation_telemetry = TransformSemanticPreservationTelemetryV0::default();
    let mut module_export_preservation_telemetry =
        TransformModuleExportPreservationTelemetryV0::default();
    let strict_policy = runtime_policy.verification.strict_policy.as_ref();
    let semantic_trust_recording = runtime_policy.semantic_trust_recording;
    let strict_pass_ids = strict_policy
        .filter(|policy| policy.enforce_winner_equality)
        .map(|_| {
            strict_verification_build_profile()
                .pass_ids
                .into_iter()
                .collect::<BTreeSet<_>>()
        })
        .unwrap_or_default();
    let mut strict_policy_summary = strict_policy
        .map_or_else(TransformStrictPolicySummaryV0::default, |policy| {
            TransformStrictPolicySummaryV0::for_profile(policy.profile_id)
        });
    let mut closed_world_admission_summary = TransformClosedWorldAdmissionSummaryV0::default();

    for (pass_index, pass_id) in ordered_pass_ids.iter().enumerate() {
        let should_maintain_document_lex_cache =
            next_document_lex_cache_consumer(ordered_pass_ids.as_slice(), pass_index)
                == Some(TransformTextLocalExecutionModeV0::FullDocument);
        let pass = transform_pass_kind_from_id(pass_id);
        let runtime_entry = pass
            .and_then(|kind| runtime_pass_entry_for_kind(kind, pass_registry.entries.as_slice()));
        let dispatch_kind = runtime_entry
            .as_ref()
            .map(|entry| entry.registry_entry.dispatch_kind);
        let input_byte_len = document.current_byte_len();
        let input_content_signature = transform_content_signature(document.current_css());
        let module_export_preservation_input_css = pass
            .filter(|kind| pass_claims_module_export_preservation_v0(*kind))
            .filter(|_| runtime_policy.token_ownership_census.is_some())
            .filter(|_| runtime_policy.token_ownership_module_instance.is_some())
            .map(|_| document.current_css().to_owned());
        let structural =
            dispatch_kind == Some(TransformPassDispatchKindV0::StructuralIrTransaction);
        let mut semantic_preservation_input_ir = pass
            .filter(|kind| semantic_preservation_applies(*kind) && !structural)
            .map(|_| document.current_ir.clone());
        let semantic_preservation_projection = pass
            .filter(|kind| semantic_preservation_applies(*kind))
            .map(|kind| {
                SemanticObservationProjectionV0::for_pass_input(
                    kind,
                    &document.current_ir,
                    dialect,
                    closed_world_bundle,
                    module_qualified_symbols,
                    module_reachable_class_names.as_deref(),
                )
            })
            .unwrap_or_default();
        let mut textual_bridge = TransformTextualBridgeSnapshotV0::default();
        // The reachability seal proves symbol closure, not the complete
        // declaration order. Require actual siblings before erasing wrappers.
        let missing_siblings = matches!(
            pass,
            Some(TransformPassKind::ScopeFlatten | TransformPassKind::LayerFlatten)
        ) && closed_world_bundle.is_some_and(|bundle| {
            bundle.linked_modules().len() > 1
                && !context.cascade_peers.as_ref().is_some_and(|peers| {
                    peers.covers_bundle(
                        bundle,
                        module_qualified_symbols.map(ModuleQualifiedSymbolSetV0::module_instance),
                        source,
                    )
                })
        });
        let pass_cascade_proof_obligations = if missing_siblings {
            vec![super::cascade_proof::coverage_refusal(
                pass_id,
                "missing or stale linked stylesheet inventory",
                source.len(),
            )]
        } else if dispatch_kind == Some(TransformPassDispatchKindV0::StructuralIrTransaction) {
            collect_cascade_proof_obligations_for_ir_pass_input(
                pass_id,
                pass,
                &document.current_ir,
                context,
                closed_world_bundle,
            )
        } else {
            let pass_input_css = textual_bridge.materialize_current_css(&document);
            collect_cascade_proof_obligations_for_pass_input(
                pass_id,
                pass,
                pass_input_css,
                dialect,
                context,
                closed_world_bundle,
            )
        };
        let discharge_evidence =
            flatten_discharge_evidence(pass, pass_cascade_proof_obligations.as_slice());
        let flatten_precondition_failure =
            flatten_discharge_precondition_failure(pass, pass_cascade_proof_obligations.as_slice());
        cascade_proof_obligations.extend(pass_cascade_proof_obligations);
        let closed_world_precondition_failure = pass
            .filter(|pass| transform_pass_requires_closed_world_bundle(*pass))
            .filter(|_| closed_world_bundle.is_none())
            .map(|pass| {
                let observed = classify_transform_reachability_precision(
                    context,
                    closed_world_bundle.is_some(),
                    reachability_precision_ceiling,
                );
                transform_structural_decision_policy(pass)
                    .and_then(|policy| policy.required_precision())
                    .filter(|required| !observed.satisfies(*required))
                    .map_or(
                        TransformBlockedReasonV0::MissingPrecondition {
                            precondition: TransformPreconditionV0::ClosedWorldBundle,
                        },
                        |required| TransformBlockedReasonV0::PrecisionBelowFloor {
                            required,
                            observed,
                        },
                    )
            });
        let strict_refusal_reasons = pass
            .filter(|pass| strict_pass_ids.contains(pass.id()))
            .map(|pass| strict_plan_refusal_reasons(pass, context))
            .unwrap_or_default();
        let fact_consuming_pass = pass.is_some_and(|pass| {
            matches!(
                transform_structural_decision_policy(pass).map(|policy| policy.class),
                Some(TransformStructuralDecisionClassV0::FactConsuming { .. })
            )
        });
        let closed_world_admission_reasons = pass
            .filter(|_| fact_consuming_pass)
            .and_then(|pass_kind| {
                closed_world_bundle.map(|bundle| {
                    let o3 = closed_world_admission_o3_reasons(bundle, module_qualified_symbols);
                    let mut reasons = closed_world_admission_o1_reasons(
                        runtime_policy.token_ownership_census,
                        runtime_policy
                            .token_ownership_module_instance
                            .or(o3.module_instance),
                        pass_kind,
                    );
                    reasons.extend(o3.reasons);
                    reasons.extend(closed_world_admission_o2_reasons(
                        bundle,
                        module_qualified_symbols,
                        module_reachable_class_names.as_deref(),
                        pass_kind,
                    ));
                    reasons
                })
            })
            .unwrap_or_default();
        if fact_consuming_pass
            && closed_world_bundle.is_some_and(|bundle| {
                bundle.composes_scan_state() == ClosedWorldComposesScanStateV0::SourceSetOpen
            })
        {
            closed_world_admission_summary.evidence_scope = Some("sourceSetOpen");
        }
        let strict_refused_before_dispatch = !strict_refusal_reasons.is_empty();
        let mut dispatch_result = if !strict_refusal_reasons.is_empty() {
            strict_policy_summary.record_refusal(*pass_id, strict_refusal_reasons.clone());
            TransformPassDispatchResultV0::blocked(
                pass_id,
                input_byte_len,
                TransformBlockedReasonV0::StrictVerification {
                    reasons: strict_refusal_reasons,
                },
                "strict verification evidence was unavailable before dispatch",
            )
        } else if !closed_world_admission_reasons.is_empty() {
            let module_instance = closed_world_admission_module_instance(
                closed_world_bundle,
                module_qualified_symbols,
            )
            .cloned();
            closed_world_admission_summary.record_refusal(
                *pass_id,
                module_instance,
                closed_world_admission_reasons.clone(),
            );
            TransformPassDispatchResultV0::blocked(
                pass_id,
                input_byte_len,
                TransformBlockedReasonV0::ClosedWorldAdmission {
                    reasons: closed_world_admission_reasons,
                },
                "closed-world admission evidence was incomplete before destructive dispatch",
            )
        } else if let Some(reason) = flatten_precondition_failure {
            TransformPassDispatchResultV0::blocked(
                pass_id,
                input_byte_len,
                reason,
                "fresh discharge ledger evidence required for flatten rewrite",
            )
        } else if let Some(reason) = closed_world_precondition_failure {
            TransformPassDispatchResultV0::blocked(
                pass_id,
                input_byte_len,
                reason,
                "closed-world bundle required before mutation",
            )
        } else {
            match runtime_entry.as_ref().map(|entry| entry.implementation) {
                Some(TransformRuntimePassImplementationV0::TextLocal(handler)) => {
                    dispatch_text_local_pass(
                        pass_id,
                        handler,
                        &document.current_ir,
                        dialect,
                        closed_world_bundle.is_some_and(|b| b.linked_modules().len() > 1),
                        context,
                    )
                }
                Some(TransformRuntimePassImplementationV0::ModuleEvaluation(pass)) => {
                    let pass_input_css = textual_bridge.materialize_current_css(&document);
                    dispatch_module_evaluation_pass(pass_id, pass, pass_input_css, dialect, context)
                }
                Some(TransformRuntimePassImplementationV0::Structural(handler)) => {
                    if should_maintain_document_lex_cache {
                        textual_bridge.materialize_current_css(&document);
                    }
                    // Commit + print can fail after earlier edits. Keep the original
                    // arena (and its handles) unmodified until the whole pass is
                    // admitted. Reuse the candidate as the semantic snapshot on
                    // success, avoiding a second copy of the graph.
                    let mut candidate = document.current_ir.clone();
                    let result = dispatch_structural_pass(
                        pass_id,
                        handler,
                        &mut candidate,
                        TransformStructuralDispatchContextV0 {
                            dialect,
                            execution: context,
                            closed_world_bundle,
                            module_qualified_symbols,
                            module_reachable_class_names: module_reachable_class_names.as_deref(),
                            reachability_precision_ceiling,
                        },
                    );
                    if result.as_ref().is_some_and(|r| r.document_ir_updated) {
                        std::mem::swap(&mut document.current_ir, &mut candidate);
                        semantic_preservation_input_ir = Some(candidate);
                    } else if semantic_preservation_applies(handler.kind)
                        && result.as_ref().is_some_and(|r| {
                            matches!(r.decision, TransformDecisionDraftV0::NoChange { .. })
                        })
                    {
                        // A genuine no-op has no mutation scope to discharge.
                        // The rejected or unchanged working copy is always dropped.
                        if candidate.ir_epoch() == document.current_ir.ir_epoch() {
                            semantic_preservation_input_ir = Some(candidate);
                        }
                    }
                    result
                }
                Some(TransformRuntimePassImplementationV0::Emission(pass)) => {
                    dispatch_emission_pass(pass_id, pass, input_byte_len)
                }
                None => None,
            }
            .unwrap_or_else(|| {
                TransformPassDispatchResultV0::blocked(
                    pass_id,
                    input_byte_len,
                    TransformBlockedReasonV0::PassImplementation,
                    "unknown pass id in execution plan",
                )
            })
        };

        if let TransformDecisionDraftV0::Rejected {
            reason: TransformRejectionReasonV0::NodeKeyIssuance { error },
            ..
        } = &dispatch_result.decision
        {
            return refuse(ExecutionRefusal::NodeKey(error.clone()));
        }
        let semantic_mutation_spans = dispatch_result.semantic_mutation_spans();
        let mut winner_equality_tier = None;
        let blocked_before_semantic_observation = matches!(
            dispatch_result.decision,
            TransformDecisionDraftV0::Blocked { .. }
        );
        if !strict_refused_before_dispatch
            && blocked_before_semantic_observation
            && pass.is_some_and(semantic_preservation_applies)
        {
            semantic_preservation_telemetry.record_blocked_before_observation();
        } else if !strict_refused_before_dispatch
            && pass.is_some_and(semantic_preservation_applies)
            && let (Some(pass_kind), Some(input_ir)) =
                (pass, semantic_preservation_input_ir.as_ref())
        {
            let enforcement_context = TransformSemanticPreservationEnforcementContextV0 {
                closed_world_bundle,
                module_qualified_symbols,
                module_reachable_class_names: module_reachable_class_names.as_deref(),
                projection: &semantic_preservation_projection,
                mutation_spans: semantic_mutation_spans.as_slice(),
                cascade_environment: context.cascade_environment.as_ref(),
                observe_pending_textual_output: strict_pass_ids.contains(pass_kind.id()),
            };
            let (enforced, winner_equality) = enforce_semantic_preservation_for_dispatch_result(
                pass_kind,
                input_ir,
                &mut document,
                dispatch_result,
                &mut semantic_preservation_telemetry,
                enforcement_context,
            );
            dispatch_result = enforced;
            if let Some(evaluation) = winner_equality {
                let strict_rollback_reasons = if strict_pass_ids.contains(pass_kind.id()) {
                    strict_rollback_reasons(pass_kind, &evaluation)
                } else {
                    Vec::new()
                };
                winner_equality_tier = Some(evaluation.tier.clone());
                if semantic_trust_recording.records() {
                    winner_equality_obligations.extend(evaluation.obligations.clone());
                }
                if !strict_rollback_reasons.is_empty() {
                    dispatch_result = apply_strict_winner_rollback(
                        pass_kind,
                        input_ir,
                        &mut document,
                        strict_rollback_reasons,
                        dispatch_result,
                        &mut strict_policy_summary,
                    );
                }
            }
        }
        if let (Some(pass_kind), Some(input_css), Some(census), Some(module_instance)) = (
            pass,
            module_export_preservation_input_css.as_deref(),
            runtime_policy.token_ownership_census,
            runtime_policy.token_ownership_module_instance,
        ) && !matches!(
            dispatch_result.decision,
            TransformDecisionDraftV0::Blocked { .. } | TransformDecisionDraftV0::Rejected { .. }
        ) {
            let candidate_css = dispatch_result
                .next_textual_css
                .as_deref()
                .unwrap_or_else(|| document.current_css());
            module_export_preservation_telemetry.certificate_construction_count += 1;
            let checked_preservation = checked_module_export_preservation_admission_v0(
                pass_kind,
                module_instance,
                census,
                input_css,
                candidate_css,
                dialect,
                (pass_kind == TransformPassKind::TreeShakeClass)
                    .then_some(module_reachable_class_names.as_deref())
                    .flatten(),
            );
            let admitted = if pass_kind == TransformPassKind::TreeShakeClass {
                checked_preservation.and_then(|preservation| {
                    require_dual_o1_tokens_v0(
                        checked_token_ownership_admission_v0(
                            census,
                            Some(module_instance),
                            pass_kind,
                        ),
                        Some(preservation),
                    )
                })
            } else {
                checked_preservation.map(|checked| checked.evidence)
            };
            match admitted {
                Ok(evidence) => {
                    module_export_preservation_telemetry.checked_token_count += 1;
                    module_export_preservation_telemetry.evidence.push(evidence);
                }
                Err(reason) => {
                    module_export_preservation_telemetry.rejected_certificate_count += 1;
                    document.replace_with_css(input_css.to_owned());
                    dispatch_result = TransformPassDispatchResultV0::rejected(
                        pass_id,
                        input_byte_len,
                        TransformRejectionReasonV0::ModuleExportPreservation {
                            pass: pass_kind,
                            reason,
                        },
                        "module export preservation certificate was rejected before commit",
                    );
                }
            }
        }
        if structural
            && !dispatch_result.document_ir_updated
            && let Some(original) = semantic_preservation_input_ir.take()
        {
            // On semantic or module rejection the original owner must survive.
            if !matches!(
                dispatch_result.decision,
                TransformDecisionDraftV0::NoChange { .. }
            ) {
                document.current_ir = original;
            }
        }
        // Issue only the keys of actual mutation spans. A collision must reject
        // this candidate before output, coordinates or module egress are committed.
        let provenance_input = textual_bridge
            .css
            .as_deref()
            .unwrap_or_else(|| document.current_css());
        if let Err(error) = checked_dispatch_provenance_mutation_spans(
            &mut dispatch_result,
            provenance_input,
            input_byte_len,
            document.current_byte_len(),
            &coordinate_map,
            stable_ir_nodes.as_slice(),
        ) {
            return refuse(ExecutionRefusal::NodeKey(error));
        }
        let preserved_output_signature = transform_content_signature(document.current_css());

        let TransformPassDispatchResultV0 {
            next_textual_css,
            document_ir_updated,
            decision: decision_draft,
            css_module_evaluation: dispatched_css_module_evaluation,
            css_import_inlines: dispatched_css_import_inlines,
            css_module_composes_exports: dispatched_css_module_composes_exports,
            design_token_routes: dispatched_design_token_routes,
            semantic_removals: dispatched_semantic_removals,
            provenance_mutation_spans,
        } = dispatch_result;
        let decision = decision_draft.finalize(
            input_content_signature,
            preserved_output_signature,
            discharge_evidence,
            semantic_trust_recording.decision_tier(pass, winner_equality_tier),
        );
        let outcome = decision.compatibility_outcome().clone();
        if let Some(evaluation) = dispatched_css_module_evaluation {
            css_module_evaluation = Some(evaluation);
        }
        if !dispatched_css_import_inlines.is_empty() {
            css_import_inlines = dispatched_css_import_inlines;
        }
        if !dispatched_css_module_composes_exports.is_empty() {
            css_module_composes_exports = dispatched_css_module_composes_exports;
        }
        if !dispatched_design_token_routes.is_empty() {
            design_token_routes = dispatched_design_token_routes;
        }
        semantic_removals.extend(dispatched_semantic_removals);
        if document_ir_updated {
            let output_byte_len = document.current_byte_len();
            let mutation_spans = match provenance_mutation_spans {
                Some(mutation_spans) => mutation_spans,
                None => {
                    vec![TransformProvenanceMutationSpanV0 {
                        source_span_start: 0,
                        source_span_end: input_byte_len,
                        generated_span_start: 0,
                        generated_span_end: output_byte_len,
                        node_key: None,
                    }]
                }
            };

            if should_maintain_document_lex_cache {
                let next_css = document.current_css().to_string();
                let pass_input_css = textual_bridge.materialize_current_css(&document);
                super::lex_cache::update_cached_lex_from_splice(
                    pass_input_css,
                    &next_css,
                    dialect,
                    mutation_spans.as_slice(),
                );
            }
            coordinate_map.apply_mutation_spans(mutation_spans.as_slice());
            outcome_mutation_spans.push(mutation_spans);
        } else {
            match next_textual_css {
                Some(next_css) => {
                    let mutation_spans = match provenance_mutation_spans {
                        Some(mutation_spans) => mutation_spans,
                        _ => {
                            let pass_input_css = textual_bridge.materialize_current_css(&document);
                            derive_transform_mutation_spans(pass_input_css, &next_css)
                        }
                    };

                    if should_maintain_document_lex_cache {
                        let pass_input_css = textual_bridge.materialize_current_css(&document);
                        super::lex_cache::update_cached_lex_from_splice(
                            pass_input_css,
                            &next_css,
                            dialect,
                            mutation_spans.as_slice(),
                        );
                    }
                    coordinate_map.apply_mutation_spans(mutation_spans.as_slice());
                    outcome_mutation_spans.push(mutation_spans);
                    document.replace_with_css(next_css);
                }
                None => {
                    outcome_mutation_spans.push(Vec::new());
                }
            }
        }
        decisions.push(decision);
        outcomes.push(outcome);
    }

    let executed_pass_ids = outcomes
        .iter()
        .filter(|outcome| outcome.status != TransformPassRuntimeStatus::PlannedOnly)
        .map(|outcome| outcome.pass_id)
        .collect::<Vec<_>>();
    let planned_only_pass_ids = outcomes
        .iter()
        .filter(|outcome| outcome.status == TransformPassRuntimeStatus::PlannedOnly)
        .map(|outcome| outcome.pass_id)
        .collect::<Vec<_>>();
    let mutation_count = outcomes
        .iter()
        .map(|outcome| outcome.mutation_count)
        .sum::<usize>();
    let provenance_preserved = outcomes.iter().all(|outcome| outcome.provenance_preserved);
    let provenance_derivation_forest =
        provenance_derivation_forest_from_outcomes(&outcomes, &outcome_mutation_spans);
    let cascade_proof_obligations = summarize_cascade_proof_obligations(cascade_proof_obligations);
    let discharge_ledger_telemetry =
        summarize_discharge_ledger_telemetry(&cascade_proof_obligations);
    let structural_ir_transaction_telemetry = structural_ir_transaction_telemetry_snapshot();
    let output_byte_len = document.current_byte_len();
    let output_css = document.output_css();
    let module_qualified_shake = module_qualified_symbols.map(|symbols| {
        let tree_shake_pass_ids = [
            TransformPassKind::TreeShakeClass.id(),
            TransformPassKind::TreeShakeKeyframes.id(),
            TransformPassKind::TreeShakeValue.id(),
            TransformPassKind::TreeShakeCustomProperty.id(),
        ];
        TransformModuleQualifiedShakeSummaryV0 {
            module_instance: symbols.module_instance().clone(),
            removed_count: semantic_removals
                .iter()
                .filter(|removal| tree_shake_pass_ids.contains(&removal.pass_id))
                .count(),
        }
    });

    TransformExecutionSummaryV0 {
        schema_version: "1",
        product: "omena-transform-passes.execution",
        input_byte_len: source.len(),
        output_byte_len,
        requested_pass_ids,
        ordered_pass_ids,
        executed_pass_ids,
        planned_only_pass_ids,
        mutation_count,
        provenance_preserved,
        output_css,
        css_module_evaluation,
        css_import_inlines,
        css_module_composes_exports,
        design_token_routes,
        semantic_removals,
        module_qualified_shake,
        cascade_proof_obligations,
        winner_equality_obligations,
        provenance_derivation_forest,
        structural_ir_transaction_telemetry,
        semantic_preservation_telemetry,
        discharge_ledger_telemetry,
        module_export_preservation_telemetry,
        strict_policy: strict_policy_summary,
        closed_world_admission: closed_world_admission_summary,
        decisions,
        outcomes,
        pass_plan,
    }
}

enum ExecutionRefusal {
    Planning(crate::TransformPassPlanningErrorV0),
    NodeKey(omena_transform_cst::StableNodeKeyCollisionErrorV0),
}

fn refused_transform_execution_summary(
    source: &str,
    requested: &[TransformPassKind],
    failure: ExecutionRefusal,
    strict_policy_profile_id: Option<&str>,
) -> TransformExecutionSummaryV0 {
    let requested_pass_ids = requested.iter().map(|pass| pass.id()).collect::<Vec<_>>();
    let detail = match &failure {
        ExecutionRefusal::Planning(crate::TransformPassPlanningErrorV0::InvalidRegistry {
            ..
        }) => "transform catalog entry is missing or the order violates a dependency",
        ExecutionRefusal::NodeKey(_) => "checked node key issuance failed before publication",
        ExecutionRefusal::Planning(
            crate::TransformPassPlanningErrorV0::UnorderedPassConflict { .. },
        ) => "refused by checked transform pass planner due to unordered pass conflict",
        ExecutionRefusal::Planning(crate::TransformPassPlanningErrorV0::DependencyCycle {
            ..
        }) => "refused by checked transform pass planner due to dependency cycle",
    };
    let mut strict_policy_summary = strict_policy_profile_id.map_or_else(
        TransformStrictPolicySummaryV0::default,
        TransformStrictPolicySummaryV0::for_profile,
    );
    let mut decisions = Vec::with_capacity(requested_pass_ids.len());
    let mut outcomes = Vec::with_capacity(requested_pass_ids.len());
    let mut outcome_mutation_spans = Vec::with_capacity(requested_pass_ids.len());
    for &pass_id in &requested_pass_ids {
        let outcome = no_change_outcome(pass_id, source.len(), source.len(), detail);
        if strict_policy_profile_id.is_some() {
            strict_policy_summary.record_refusal(
                pass_id,
                vec![TransformStrictPolicyReasonV0::EvidenceUnavailable],
            );
        }
        let reason = match &failure {
            ExecutionRefusal::NodeKey(error) => TransformBlockedReasonV0::NodeKeyIssuance {
                error: error.clone(),
            },
            ExecutionRefusal::Planning(error) => TransformBlockedReasonV0::Planning {
                error: error.clone(),
            },
        };
        let decision = TransformDecision::Blocked {
            reason,
            outcome: outcome.clone(),
        };
        decisions.push(decision);
        outcomes.push(outcome);
        outcome_mutation_spans.push(Vec::new());
    }
    let provenance_derivation_forest =
        provenance_derivation_forest_from_outcomes(&outcomes, &outcome_mutation_spans);
    let cascade_proof_obligations = summarize_cascade_proof_obligations(Vec::new());
    let discharge_ledger_telemetry =
        summarize_discharge_ledger_telemetry(&cascade_proof_obligations);
    let structural_ir_transaction_telemetry = structural_ir_transaction_telemetry_snapshot();
    let pass_plan = match &failure {
        ExecutionRefusal::Planning(reason) => super::planner::refused_pass_plan(requested, reason),
        ExecutionRefusal::NodeKey(_) => crate::TransformPassPlanV0 {
            schema_version: "0",
            product: "omena-transform-passes.plan",
            build_profile: transform_build_profile_from_passes(
                "refused-checked-transform-plan",
                &[],
            ),
            requested_pass_ids: requested_pass_ids.clone(),
            ordered_pass_ids: Vec::new(),
            satisfied_dag_edge_count: 0,
            violated_dag_edge_count: 0,
            all_requested_registered: true,
            conflicting_unordered_pass_pairs: Vec::new(),
        },
    };

    TransformExecutionSummaryV0 {
        schema_version: "1",
        product: "omena-transform-passes.execution",
        input_byte_len: source.len(),
        output_byte_len: source.len(),
        requested_pass_ids,
        ordered_pass_ids: Vec::new(),
        executed_pass_ids: Vec::new(),
        planned_only_pass_ids: Vec::new(),
        mutation_count: 0,
        provenance_preserved: true,
        output_css: source.to_string(),
        css_module_evaluation: None,
        css_import_inlines: Vec::new(),
        css_module_composes_exports: Vec::new(),
        design_token_routes: Vec::new(),
        semantic_removals: Vec::new(),
        module_qualified_shake: None,
        cascade_proof_obligations,
        winner_equality_obligations: Vec::new(),
        provenance_derivation_forest,
        structural_ir_transaction_telemetry,
        semantic_preservation_telemetry: TransformSemanticPreservationTelemetryV0::default(),
        discharge_ledger_telemetry,
        module_export_preservation_telemetry: TransformModuleExportPreservationTelemetryV0::default(
        ),
        strict_policy: strict_policy_summary,
        closed_world_admission: TransformClosedWorldAdmissionSummaryV0::default(),
        decisions,
        outcomes,
        pass_plan,
    }
}

fn closed_world_admission_module_instance<'a>(
    closed_world_bundle: Option<&'a ClosedWorldBundleV0>,
    module_qualified_symbols: Option<&'a ModuleQualifiedSymbolSetV0>,
) -> Option<&'a ModuleInstanceKeyV0> {
    module_qualified_symbols
        .map(ModuleQualifiedSymbolSetV0::module_instance)
        .or_else(|| {
            closed_world_bundle.and_then(|bundle| match bundle.linked_modules() {
                [module_instance] => Some(module_instance),
                _ => None,
            })
        })
}

fn pass_claims_module_export_preservation_v0(pass_kind: TransformPassKind) -> bool {
    matches!(
        pass_kind,
        TransformPassKind::SelectorMerging
            | TransformPassKind::HashCssModuleClassNames
            | TransformPassKind::ResolveCssModulesComposes
            | TransformPassKind::TreeShakeClass
    )
}

struct CheckedModuleExportPreservationAdmissionV0 {
    token: RewriteIssuanceTokenV0,
    evidence: TransformModuleExportPreservationEvidenceV0,
}

#[derive(Clone, Copy)]
enum ModuleExportObservationPhaseV0 {
    Before,
    After,
}

fn module_export_observations_from_emitted_css_v0(
    pass_kind: TransformPassKind,
    phase: ModuleExportObservationPhaseV0,
    module_instance: &ModuleInstanceKeyV0,
    census: &CssModuleTokenOwnershipCensusV0,
    css: &str,
    dialect: StyleDialect,
    required_authored_names: Option<&BTreeSet<String>>,
) -> Vec<ModuleExportObservationV0> {
    let parsed = parse_only(css, dialect);
    let observed_class_names = facts_from_cst(css, &parsed)
        .selectors
        .into_iter()
        .filter(|selector| selector.kind == ParsedSelectorFactKind::Class)
        .map(|selector| ClassNameV0::new(selector.name).decoded().to_owned())
        .collect::<BTreeSet<_>>();
    let prefer_emitted = pass_kind == TransformPassKind::HashCssModuleClassNames
        && matches!(phase, ModuleExportObservationPhaseV0::After);
    let mut observations = Vec::new();
    for ownership in &census.token_ownerships {
        if !ownership.module_instances.contains(module_instance) {
            continue;
        }
        let emitted = ClassNameV0::new(ownership.emitted_token.as_str())
            .decoded()
            .to_owned();
        for authored_name in &ownership.original_names {
            let authored = ClassNameV0::new(authored_name.as_str())
                .decoded()
                .to_owned();
            if required_authored_names.is_some_and(|required| !required.contains(&authored)) {
                continue;
            }
            let candidates = if prefer_emitted {
                [
                    (emitted.as_str(), ownership.emitted_token.as_str()),
                    (authored.as_str(), authored_name.as_str()),
                ]
            } else {
                [
                    (authored.as_str(), authored_name.as_str()),
                    (emitted.as_str(), ownership.emitted_token.as_str()),
                ]
            };
            let Some((_, observed_token)) = candidates
                .into_iter()
                .find(|(canonical, _)| observed_class_names.contains(*canonical))
            else {
                continue;
            };
            observations.push(ModuleExportObservationV0 {
                key: ModuleExportKeyV0 {
                    module_instance: module_instance.clone(),
                    canonical_class_name: authored,
                },
                emitted_token: observed_token.to_owned(),
            });
        }
    }
    observations.sort();
    observations
}

fn checked_module_export_preservation_admission_v0(
    pass_kind: TransformPassKind,
    module_instance: &ModuleInstanceKeyV0,
    census: &CssModuleTokenOwnershipCensusV0,
    before_css: &str,
    after_css: &str,
    dialect: StyleDialect,
    required_authored_names: Option<&[String]>,
) -> Result<CheckedModuleExportPreservationAdmissionV0, String> {
    let required_authored_names = required_authored_names.map(|names| {
        names
            .iter()
            .map(|name| ClassNameV0::new(name).decoded().to_owned())
            .collect::<BTreeSet<_>>()
    });
    let before_exports = module_export_observations_from_emitted_css_v0(
        pass_kind,
        ModuleExportObservationPhaseV0::Before,
        module_instance,
        census,
        before_css,
        dialect,
        required_authored_names.as_ref(),
    );
    let after_exports = module_export_observations_from_emitted_css_v0(
        pass_kind,
        ModuleExportObservationPhaseV0::After,
        module_instance,
        census,
        after_css,
        dialect,
        required_authored_names.as_ref(),
    );
    let after_by_key = after_exports
        .iter()
        .map(|observation| (&observation.key, observation))
        .collect::<std::collections::BTreeMap<_, _>>();
    let declared_rename_delta = if pass_kind == TransformPassKind::HashCssModuleClassNames {
        before_exports
            .iter()
            .filter_map(|before| {
                let after = after_by_key.get(&before.key)?;
                (before.emitted_token != after.emitted_token).then(|| ModuleExportRenameDeltaV0 {
                    key: before.key.clone(),
                    before_token: before.emitted_token.clone(),
                    after_token: after.emitted_token.clone(),
                })
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let certificate = ModuleExportPreservationCertV0::new(
        pass_kind.id(),
        before_exports,
        after_exports,
        declared_rename_delta,
    );
    let module_label = format!(
        "{}#{}",
        module_instance.module().as_str(),
        module_instance.configuration().as_str()
    );
    let before = RewriteTermV0::apply(
        "moduleExportPreservationRequested",
        vec![
            RewriteTermV0::atom(pass_kind.id()),
            RewriteTermV0::atom(module_label.clone()),
        ],
    );
    let after = RewriteTermV0::apply(
        "moduleExportPreservationGranted",
        vec![
            RewriteTermV0::atom(pass_kind.id()),
            RewriteTermV0::atom(module_label.clone()),
        ],
    );
    let catalog = module_export_preservation_rule_catalog_v0();
    let rule_id = module_export_preservation_rule_id_v0(pass_kind.id())
        .ok_or_else(|| format!("pass {} has no preservation catalog rule", pass_kind.id()))?;
    let before_premise_digest = certificate.before_premise_digest.clone();
    let after_premise_digest = certificate.after_premise_digest.clone();
    let envelope = RewriteCertificateEnvelopeV0 {
        schema_version: REWRITE_CERTIFICATE_SCHEMA_VERSION_V0.to_owned(),
        max_depth: 1,
        max_nodes: 1,
        certificate: RewriteCertificateV0::Rewrite {
            rule_id: rule_id.to_owned(),
            substitution: vec![
                RewriteSubstitutionEntryV0 {
                    variable: "module".to_owned(),
                    term: RewriteTermV0::atom(module_label),
                },
                RewriteSubstitutionEntryV0 {
                    variable: "pass".to_owned(),
                    term: RewriteTermV0::atom(pass_kind.id()),
                },
            ],
            side_condition: SideConditionCertV0::ModuleExportPreservation { certificate },
        },
    };
    let token = check_rewrite_certificate_v0(&before, &after, &catalog, &envelope)
        .map_err(|rejection| format!("{:?}", rejection.rejection))?;
    if !token.matches_endpoints_v0(&before, &after) || !token.matches_catalog_v0(&catalog) {
        return Err(
            "issued preservation token did not re-bind to trusted endpoints and catalog".to_owned(),
        );
    }
    let evidence = TransformModuleExportPreservationEvidenceV0 {
        pass_id: pass_kind.id(),
        module_instance: module_instance.clone(),
        before_premise_digest,
        after_premise_digest,
        catalog_schema_id: token.catalog_schema_id_v0(),
        catalog_content_digest: token.catalog_content_digest_hex_v0(),
        checked_rule_ids: token.checked_rule_ids_v0().to_vec(),
    };
    Ok(CheckedModuleExportPreservationAdmissionV0 { token, evidence })
}

fn require_dual_o1_tokens_v0(
    ownership_token: Option<RewriteIssuanceTokenV0>,
    preservation: Option<CheckedModuleExportPreservationAdmissionV0>,
) -> Result<TransformModuleExportPreservationEvidenceV0, String> {
    let _ownership_token = ownership_token
        .ok_or_else(|| "O1 admission lacks the checked token-ownership token".to_owned())?;
    let preservation = preservation.ok_or_else(|| {
        "O1 admission lacks the checked module-export-preservation token".to_owned()
    })?;
    let _preservation_token = preservation.token;
    Ok(preservation.evidence)
}

fn closed_world_admission_o1_reasons(
    census: Option<&CssModuleTokenOwnershipCensusV0>,
    module_instance: Option<&ModuleInstanceKeyV0>,
    pass_kind: TransformPassKind,
) -> Vec<TransformStrictPolicyReasonV0> {
    if pass_kind != TransformPassKind::TreeShakeClass {
        return Vec::new();
    }
    let Some(census) = census else {
        // The compatibility executor does not claim an emitted-token closure. Product bundle
        // emission supplies an explicit census (including an unavailable census on analysis
        // failure), so absence here is not silently converted into a complete empty observation.
        return Vec::new();
    };

    let collision_reasons = census
        .module_token_collisions
        .iter()
        .filter(|collision| {
            module_instance
                .is_none_or(|module_instance| collision.module_instances.contains(module_instance))
        })
        .map(
            |collision| TransformStrictPolicyReasonV0::OwnershipNotSeparable {
                token: collision.emitted_token.clone(),
                module_paths: collision.module_paths.clone(),
            },
        );
    let unattributed_reasons = census.unattributed_emitted_tokens.iter().map(|token| {
        TransformStrictPolicyReasonV0::OwnershipNotSeparable {
            token: token.clone(),
            module_paths: Vec::new(),
        }
    });
    let interface_mismatch_reasons = census
        .interface_mismatches
        .iter()
        .filter(|mismatch| {
            module_instance
                .is_none_or(|module_instance| &mismatch.module_instance == module_instance)
        })
        .map(
            |mismatch| TransformStrictPolicyReasonV0::ClosedWorldEvidenceIncomplete {
                missing: vec![format!(
                    "cssModuleInterfaceToken:{}",
                    mismatch.promised_token
                )],
            },
        );
    let mut reasons = collision_reasons
        .chain(unattributed_reasons)
        .chain(interface_mismatch_reasons)
        .collect::<Vec<_>>();
    if !census.complete && reasons.is_empty() {
        reasons.push(
            TransformStrictPolicyReasonV0::ClosedWorldEvidenceIncomplete {
                missing: if census.unavailable_reasons.is_empty() {
                    vec!["cssModuleTokenOwnershipCensus".to_string()]
                } else {
                    census.unavailable_reasons.clone()
                },
            },
        );
    }
    if reasons.is_empty()
        && checked_token_ownership_admission_v0(census, module_instance, pass_kind).is_none()
    {
        reasons.push(
            TransformStrictPolicyReasonV0::ClosedWorldEvidenceIncomplete {
                missing: vec![format!("proofKernelToken:{}", pass_kind.id())],
            },
        );
    }
    reasons
}

fn checked_token_ownership_admission_v0(
    census: &CssModuleTokenOwnershipCensusV0,
    module_instance: Option<&ModuleInstanceKeyV0>,
    pass_kind: TransformPassKind,
) -> Option<omena_cascade_proof::RewriteIssuanceTokenV0> {
    let module_label = module_instance.map_or_else(
        || "workspace".to_owned(),
        |module_instance| {
            format!(
                "{}#{}",
                module_instance.module().as_str(),
                module_instance.configuration().as_str()
            )
        },
    );
    let before = RewriteTermV0::apply(
        "closedWorldAdmissionRequested",
        vec![
            RewriteTermV0::atom(pass_kind.id()),
            RewriteTermV0::atom(module_label.clone()),
        ],
    );
    let after = RewriteTermV0::apply(
        "closedWorldAdmissionGranted",
        vec![
            RewriteTermV0::atom(pass_kind.id()),
            RewriteTermV0::atom(module_label.clone()),
        ],
    );
    let catalog = RewriteRuleCatalogV0 {
        schema_version: REWRITE_RULE_CATALOG_SCHEMA_VERSION_V0.to_owned(),
        operators: vec![
            RewriteOperatorV0 {
                operator: "closedWorldAdmissionRequested".to_owned(),
                arity: 2,
            },
            RewriteOperatorV0 {
                operator: "closedWorldAdmissionGranted".to_owned(),
                arity: 2,
            },
        ],
        rules: vec![RewriteRuleV0 {
            rule_id: "closed-world-token-ownership-admission-v0".to_owned(),
            before_pattern: RewritePatternV0::apply(
                "closedWorldAdmissionRequested",
                vec![
                    RewritePatternV0::variable("pass"),
                    RewritePatternV0::variable("module"),
                ],
            ),
            after_pattern: RewritePatternV0::apply(
                "closedWorldAdmissionGranted",
                vec![
                    RewritePatternV0::variable("pass"),
                    RewritePatternV0::variable("module"),
                ],
            ),
            side_condition_kind: RewriteSideConditionKindV0::TokenOwnershipSeparability,
        }],
    };
    let mut modeled_preimage_count = 0;
    let ownerships = census
        .token_ownerships
        .iter()
        .filter_map(|ownership| {
            let module_paths = if let Some(module_instance) = module_instance {
                ownership
                    .module_instances
                    .iter()
                    .zip(&ownership.module_paths)
                    .filter_map(|(candidate, path)| {
                        (candidate == module_instance).then_some(path.clone())
                    })
                    .collect::<Vec<_>>()
            } else {
                ownership.module_paths.clone()
            };
            if module_instance.is_some() && module_paths.is_empty() {
                return None;
            }
            modeled_preimage_count += ownership.original_names.len();
            Some(TokenOwnershipCertEntryV0 {
                emitted_token: ownership.emitted_token.clone(),
                module_paths,
            })
        })
        .collect::<Vec<_>>();
    let certificate = RewriteCertificateEnvelopeV0 {
        schema_version: REWRITE_CERTIFICATE_SCHEMA_VERSION_V0.to_owned(),
        max_depth: 1,
        max_nodes: 1,
        certificate: RewriteCertificateV0::Rewrite {
            rule_id: "closed-world-token-ownership-admission-v0".to_owned(),
            substitution: vec![
                RewriteSubstitutionEntryV0 {
                    variable: "module".to_owned(),
                    term: RewriteTermV0::atom(module_label),
                },
                RewriteSubstitutionEntryV0 {
                    variable: "pass".to_owned(),
                    term: RewriteTermV0::atom(pass_kind.id()),
                },
            ],
            side_condition: SideConditionCertV0::TokenOwnershipSeparability {
                certificate: TokenOwnershipSeparabilityCertV0 {
                    complete: census.complete && census.unavailable_reasons.is_empty(),
                    modeled_preimage_count,
                    emitted_token_count: ownerships.len()
                        + census.unattributed_emitted_tokens.len(),
                    ownerships,
                    unattributed_emitted_token_count: census.unattributed_emitted_tokens.len(),
                    interface_mismatch_count: census
                        .interface_mismatches
                        .iter()
                        .filter(|mismatch| {
                            module_instance.is_none_or(|module_instance| {
                                &mismatch.module_instance == module_instance
                            })
                        })
                        .count(),
                },
            },
        },
    };
    check_rewrite_certificate_v0(&before, &after, &catalog, &certificate)
        .ok()
        .filter(|token| {
            token.matches_endpoints_v0(&before, &after) && token.matches_catalog_v0(&catalog)
        })
}

struct ClosedWorldAdmissionO3V0<'a> {
    reasons: Vec<TransformStrictPolicyReasonV0>,
    module_instance: Option<&'a ModuleInstanceKeyV0>,
}

fn closed_world_admission_o3_reasons<'a>(
    bundle: &'a ClosedWorldBundleV0,
    module_qualified_symbols: Option<&'a ModuleQualifiedSymbolSetV0>,
) -> ClosedWorldAdmissionO3V0<'a> {
    // Structural entailment: planning and admission borrow the same immutable sealed bundle, so
    // recomputing its ownership digest here cannot detect drift. The transform execution planner
    // owns re-entry if planning and execution ever receive independently materialized evidence.
    // The digest accessor remains available for that boundary, but calling it twice inside this
    // function would still compare two projections of one object. There is no plan token,
    // snapshot, mutation epoch, or independently owned bundle between the two reads. Keeping such
    // a limb would therefore advertise temporal protection without observing a divergence. A
    // future split planner must cross that temporal boundary explicitly and carry the captured
    // value alongside the independently materialized bundle before admission can compare the two
    // witnesses.
    let module_instance =
        closed_world_admission_module_instance(Some(bundle), module_qualified_symbols);
    if module_instance.is_some_and(|module_instance| {
        !bundle
            .linked_modules()
            .iter()
            .any(|linked| linked == module_instance)
    }) {
        return ClosedWorldAdmissionO3V0 {
            reasons: Vec::new(),
            module_instance,
        };
    }
    let mut missing = Vec::new();
    let checked_modules = module_instance.map_or_else(
        || bundle.linked_modules(),
        |module_instance| std::slice::from_ref(module_instance),
    );
    if checked_modules.is_empty() {
        missing.push("moduleInstance".to_string());
    }
    if checked_modules.iter().any(|module_instance| {
        !bundle.interface_hashes().entries().iter().any(|entry| {
            &entry.module_instance == module_instance
                && matches!(
                    entry.availability,
                    ClosedWorldInterfaceHashAvailabilityV0::Known { .. }
                )
        })
    }) {
        missing.push("interfaceHash".to_string());
    }
    if checked_modules.iter().any(|module_instance| {
        bundle.module_reachability_evidence(module_instance)
            == ClosedWorldModuleReachabilityEvidenceV0::ModuleReachabilityInputAbsent
    }) {
        missing.push("moduleReachabilityInputAbsent".to_string());
    }
    if bundle
        .source_precision()
        .is_none_or(|precision| precision.unknown_source_count > 0)
    {
        missing.push("sourcePrecision".to_string());
    }
    let reasons = if missing.is_empty() {
        Vec::new()
    } else {
        vec![TransformStrictPolicyReasonV0::ClosedWorldEvidenceIncomplete { missing }]
    };
    ClosedWorldAdmissionO3V0 {
        reasons,
        module_instance,
    }
}

fn closed_world_admission_o2_reasons(
    bundle: &ClosedWorldBundleV0,
    module_qualified_symbols: Option<&ModuleQualifiedSymbolSetV0>,
    module_reachable_class_names: Option<&[String]>,
    pass_kind: TransformPassKind,
) -> Vec<TransformStrictPolicyReasonV0> {
    if pass_kind != TransformPassKind::TreeShakeClass {
        return Vec::new();
    }
    let module_instance =
        closed_world_admission_module_instance(Some(bundle), module_qualified_symbols);
    let target_modules = module_instance.map_or_else(
        || bundle.linked_modules(),
        |module_instance| std::slice::from_ref(module_instance),
    );
    let checked = module_reachable_class_names
        .unwrap_or_else(|| bundle.reachability().class_names())
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let inbound = bundle
        .composes_edges()
        .iter()
        .filter(|edge| target_modules.contains(&edge.to_module))
        .collect::<Vec<_>>();
    if inbound.iter().any(|edge| {
        bundle
            .composes_origin_symbol_is_reachable(&edge.from_module, edge.from_symbol.as_str())
            .is_none()
    }) {
        return vec![TransformStrictPolicyReasonV0::EvidenceUnavailable];
    }
    inbound
        .into_iter()
        .filter(|edge| {
            bundle.composes_origin_symbol_is_reachable(&edge.from_module, edge.from_symbol.as_str())
                == Some(true)
        })
        .filter(|edge| !checked.contains(edge.to_symbol.as_str()))
        .map(|edge| TransformStrictPolicyReasonV0::LivenessNotClosed {
            symbol: edge.to_symbol.clone(),
            from_module: edge.from_module.clone(),
            via_edge: "composes",
        })
        .collect()
}

fn summarize_discharge_ledger_telemetry(
    report: &crate::TransformCascadeProofObligationReportV0,
) -> TransformDischargeLedgerTelemetryV0 {
    let lookups = report
        .obligations
        .iter()
        .filter_map(|obligation| obligation.discharge_ledger_lookup.as_ref())
        .collect::<Vec<_>>();
    let lookup_count = lookups.len() as u64;
    let matched_lookup_count = lookups
        .iter()
        .filter(|lookup| lookup.status == DischargeLedgerLookupStatusV0::Matched)
        .count() as u64;
    let accepted_stamp_count = lookups
        .iter()
        .filter(|lookup| lookup.can_apply_family_stamp())
        .count() as u64;

    TransformDischargeLedgerTelemetryV0 {
        lookup_count,
        matched_lookup_count,
        accepted_stamp_count,
        blocked_lookup_count: lookup_count.saturating_sub(accepted_stamp_count),
    }
}

fn strict_plan_refusal_reasons(
    pass: TransformPassKind,
    context: &TransformExecutionContextV0,
) -> Vec<TransformStrictPolicyReasonV0> {
    let driven_axes = driven_transform_axes().into_iter().collect::<BTreeSet<_>>();
    let required_axes = strict_required_winner_axes(pass);
    let mut reasons = required_axes
        .iter()
        .filter(|axis| !driven_axes.contains(axis))
        .copied()
        .map(|axis| TransformStrictPolicyReasonV0::RequiredAxisUnavailable { axis })
        .collect::<Vec<_>>();
    if required_axes.contains(&TransformWinnerEqualityAxisV0::CascadeLevel)
        && context.cascade_environment.is_none()
    {
        reasons.push(TransformStrictPolicyReasonV0::CascadeEnvironmentUnavailable);
    }
    reasons
}

fn strict_rollback_reasons(
    pass: TransformPassKind,
    evaluation: &TransformWinnerEqualityEvaluationV0,
) -> Vec<TransformStrictPolicyReasonV0> {
    let required_axes = strict_required_winner_axes(pass)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut changed_axes = BTreeSet::new();
    let mut absences = Vec::new();
    for obligation in &evaluation.obligations {
        match &obligation.observation {
            TransformWinnerEqualityObservationV0::ObservedEqual { .. }
            | TransformWinnerEqualityObservationV0::ObservedGuardedEqual { .. } => {}
            TransformWinnerEqualityObservationV0::ObservedDifferent { axes, .. } => {
                changed_axes.extend(axes.iter().copied());
            }
            TransformWinnerEqualityObservationV0::Absent { reasons } => {
                for reason in reasons {
                    if required_axes.contains(&reason.axis) && !absences.contains(reason) {
                        absences.push(reason.clone());
                    }
                }
            }
        }
    }
    for reason in &evaluation.unresolved_reasons {
        if required_axes.contains(&reason.axis) && !absences.contains(reason) {
            absences.push(reason.clone());
        }
    }

    let mut reasons = Vec::new();
    if !changed_axes.is_empty() {
        reasons.push(TransformStrictPolicyReasonV0::WinnerChanged {
            axes: changed_axes.into_iter().collect(),
        });
    }
    if !absences.is_empty() {
        reasons.push(TransformStrictPolicyReasonV0::ObservationUnavailable { reasons: absences });
    }
    reasons
}

fn apply_strict_winner_rollback(
    pass: TransformPassKind,
    input_ir: &TransformIrV0,
    document: &mut TransformExecutionDocumentV0,
    reasons: Vec<TransformStrictPolicyReasonV0>,
    dispatch_result: TransformPassDispatchResultV0,
    summary: &mut TransformStrictPolicySummaryV0,
) -> TransformPassDispatchResultV0 {
    if reasons.is_empty() {
        return dispatch_result;
    }

    document.current_ir = input_ir.clone();
    summary.record_rollback(pass.id(), reasons.clone());
    TransformPassDispatchResultV0::rejected(
        pass.id(),
        input_ir.source_text().len(),
        TransformRejectionReasonV0::StrictVerification { reasons },
        "strict verification rolled back a winner-sensitive rewrite",
    )
}

#[derive(Clone, Copy)]
struct TransformSemanticPreservationEnforcementContextV0<'a> {
    closed_world_bundle: Option<&'a ClosedWorldBundleV0>,
    module_qualified_symbols: Option<&'a ModuleQualifiedSymbolSetV0>,
    module_reachable_class_names: Option<&'a [String]>,
    projection: &'a SemanticObservationProjectionV0,
    mutation_spans: &'a [TransformProvenanceMutationSpanV0],
    cascade_environment: Option<&'a crate::model::TransformCascadeEnvironmentV0>,
    observe_pending_textual_output: bool,
}

fn enforce_semantic_preservation_for_dispatch_result(
    pass: TransformPassKind,
    input_ir: &TransformIrV0,
    document: &mut TransformExecutionDocumentV0,
    dispatch_result: TransformPassDispatchResultV0,
    telemetry: &mut TransformSemanticPreservationTelemetryV0,
    context: TransformSemanticPreservationEnforcementContextV0<'_>,
) -> (
    TransformPassDispatchResultV0,
    Option<TransformWinnerEqualityEvaluationV0>,
) {
    let input_scope = SemanticObservationScopeV0::for_pass(
        pass,
        document.dialect,
        context.closed_world_bundle,
        context.module_qualified_symbols,
        context.module_reachable_class_names,
        context.projection,
    );
    let output_scope = input_scope.without_ignored_source_ranges();
    let pass_id = pass.id();
    let output_ir;
    let observed_output_ir = if context.observe_pending_textual_output
        && let Some(next_css) = dispatch_result.next_textual_css.as_deref()
    {
        output_ir = lower_transform_ir_from_source(
            next_css,
            document.dialect,
            "omena-transform-passes.winner-equality.output",
        );
        &output_ir
    } else if semantic_preservation_needs_fresh_output_ir(pass) {
        output_ir = lower_transform_ir_from_source(
            document.current_ir.source_text(),
            document.dialect,
            "omena-transform-passes.semantic-preservation.output",
        );
        &output_ir
    } else {
        &document.current_ir
    };
    let decision = compare_semantic_observation_for_pass_with_scopes(
        pass_id,
        input_ir,
        observed_output_ir,
        input_scope,
        output_scope,
    );
    telemetry.record(&decision);
    if decision.preserved {
        let winner_equality = (!context.mutation_spans.is_empty()).then(|| {
            evaluate_transform_winner_equality(
                pass,
                input_ir,
                observed_output_ir,
                context.mutation_spans,
                document.dialect,
                TransformWinnerEqualityContextV0 {
                    input_scope,
                    output_scope,
                    cascade_environment: context.cascade_environment,
                },
            )
        });
        return (dispatch_result, winner_equality);
    }

    document.current_ir = input_ir.clone();
    (
        TransformPassDispatchResultV0::rejected(
            pass_id,
            input_ir.source_text().len(),
            TransformRejectionReasonV0::SemanticPreservation,
            "semantic preservation check refused a structural rewrite",
        ),
        None,
    )
}

fn semantic_preservation_needs_fresh_output_ir(pass: TransformPassKind) -> bool {
    matches!(
        pass,
        TransformPassKind::NestingUnwrap
            | TransformPassKind::ScopeFlatten
            | TransformPassKind::LayerFlatten
    )
}

fn flatten_discharge_precondition_failure(
    pass: Option<TransformPassKind>,
    obligations: &[TransformCascadeProofObligationV0],
) -> Option<TransformBlockedReasonV0> {
    if !matches!(
        pass,
        Some(TransformPassKind::ScopeFlatten | TransformPassKind::LayerFlatten)
    ) {
        return None;
    }
    if obligations.is_empty() {
        return Some(TransformBlockedReasonV0::DischargeMissing {
            lookup_status: None,
            verdict: None,
        });
    }
    let failed_obligation = obligations
        .iter()
        .find(|obligation| !obligation.accepted || !has_matching_discharge_evidence(obligation));
    if let Some(obligation) = failed_obligation {
        return Some(TransformBlockedReasonV0::DischargeMissing {
            lookup_status: obligation
                .discharge_ledger_lookup
                .as_ref()
                .map(|lookup| lookup.status),
            verdict: obligation
                .discharge_ledger_lookup
                .as_ref()
                .and_then(|lookup| lookup.verdict),
        });
    }

    None
}

fn has_matching_discharge_evidence(obligation: &TransformCascadeProofObligationV0) -> bool {
    let Some(lookup) = obligation.discharge_ledger_lookup.as_ref() else {
        return false;
    };
    let Some(evidence) = obligation.discharge_evidence.as_ref() else {
        return false;
    };
    lookup.can_apply_family_stamp()
        && evidence.guarantee_family == GuaranteeFamilyV0::LedgerBackedObligationDischarge
        && evidence.ledger_cell_key == lookup.cell_key
        && lookup.boundedness_kind.as_deref() == Some(evidence.boundedness_kind.as_str())
}

fn flatten_discharge_evidence(
    pass: Option<TransformPassKind>,
    obligations: &[TransformCascadeProofObligationV0],
) -> Vec<TransformDischargeEvidenceV0> {
    if !matches!(
        pass,
        Some(TransformPassKind::ScopeFlatten | TransformPassKind::LayerFlatten)
    ) {
        return Vec::new();
    }
    obligations
        .iter()
        .filter_map(|obligation| obligation.discharge_evidence.clone())
        .collect()
}

fn transform_pass_may_consume_lex_cache(pass: TransformPassKind) -> bool {
    omena_transform_cst::transform_pass_class(pass) == TransformPassClassV0::TextLocal
}

fn next_document_lex_cache_consumer(
    ordered_pass_ids: &[&'static str],
    pass_index: usize,
) -> Option<TransformTextLocalExecutionModeV0> {
    ordered_pass_ids
        .iter()
        .skip(pass_index + 1)
        .filter_map(|pass_id| transform_pass_kind_from_id(pass_id))
        .filter(|kind| transform_pass_may_consume_lex_cache(*kind))
        .find_map(text_local_execution_mode_for_kind)
}

fn compose_ir_transaction_mutation_span_batches(
    input_byte_len: usize,
    output_byte_len: usize,
    span_batches: &[Vec<TransformProvenanceMutationSpanV0>],
) -> Option<Vec<TransformProvenanceMutationSpanV0>> {
    if span_batches.is_empty() {
        return None;
    }

    let mut coordinate_map = TransformSpanCoordinateMapV0::new(input_byte_len);
    let mut composed_spans = Vec::new();
    for batch in span_batches {
        if batch.is_empty() {
            return None;
        }
        remap_composed_generated_spans(composed_spans.as_mut_slice(), batch.as_slice())?;
        for span in batch {
            let (source_span_start, source_span_end) = coordinate_map
                .map_current_span_to_original(span.source_span_start, span.source_span_end)?;
            composed_spans.push(TransformProvenanceMutationSpanV0 {
                source_span_start,
                source_span_end,
                generated_span_start: span.generated_span_start,
                generated_span_end: span.generated_span_end,
                node_key: None,
            });
        }
        coordinate_map.apply_mutation_spans(batch.as_slice());
    }

    if composed_spans
        .iter()
        .all(|span| span.generated_span_end <= output_byte_len)
    {
        Some(composed_spans)
    } else {
        None
    }
}

fn remap_composed_generated_spans(
    composed_spans: &mut [TransformProvenanceMutationSpanV0],
    next_batch: &[TransformProvenanceMutationSpanV0],
) -> Option<()> {
    for span in composed_spans {
        span.generated_span_start =
            map_current_position_through_mutations(span.generated_span_start, next_batch)?;
        span.generated_span_end =
            map_current_position_through_mutations(span.generated_span_end, next_batch)?;
        if span.generated_span_start > span.generated_span_end {
            return None;
        }
    }
    Some(())
}

struct TransformModuleEvaluationMaterializedOutput {
    css: String,
    detail: &'static str,
}

fn materialize_transform_module_evaluation_output(
    input_css: &str,
    dialect: StyleDialect,
    context: &TransformExecutionContextV0,
    evaluation: &TransformModuleEvaluationV0,
    native_detail: &'static str,
    preserve_detail: &'static str,
) -> TransformModuleEvaluationMaterializedOutput {
    match evaluation.checked_product_output(input_css, dialect, context) {
        Some(css) => TransformModuleEvaluationMaterializedOutput {
            css,
            detail: native_detail,
        },
        None => TransformModuleEvaluationMaterializedOutput {
            css: input_css.to_owned(),
            detail: preserve_detail,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TransformSpanMapSegmentV0 {
    current_start: usize,
    current_end: usize,
    original_start: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TransformSpanCoordinateMapV0 {
    segments: Vec<TransformSpanMapSegmentV0>,
}

impl TransformSpanCoordinateMapV0 {
    fn new(source_len: usize) -> Self {
        Self {
            segments: vec![TransformSpanMapSegmentV0 {
                current_start: 0,
                current_end: source_len,
                original_start: 0,
            }],
        }
    }

    fn map_current_span_to_original(
        &self,
        current_start: usize,
        current_end: usize,
    ) -> Option<(usize, usize)> {
        let segment = self.segments.iter().find(|segment| {
            segment.current_start <= current_start && current_end <= segment.current_end
        })?;
        let original_start = segment.original_start + current_start - segment.current_start;
        let original_end = original_start + current_end.saturating_sub(current_start);
        Some((original_start, original_end))
    }

    fn apply_mutation_spans(&mut self, mutation_spans: &[TransformProvenanceMutationSpanV0]) {
        if mutation_spans.is_empty() {
            return;
        }

        let mut sorted_spans = mutation_spans.to_vec();
        sorted_spans.sort_by(|left, right| {
            left.source_span_start
                .cmp(&right.source_span_start)
                .then_with(|| left.source_span_end.cmp(&right.source_span_end))
        });

        let mut next_segments = Vec::new();
        for segment in &self.segments {
            let mut cursor = segment.current_start;
            for span in &sorted_spans {
                if span.source_span_end <= cursor {
                    continue;
                }
                if span.source_span_start >= segment.current_end {
                    break;
                }
                let unchanged_end = span.source_span_start.min(segment.current_end);
                self.push_mapped_piece(
                    segment,
                    cursor,
                    unchanged_end,
                    &sorted_spans,
                    &mut next_segments,
                );
                cursor = cursor.max(span.source_span_end.min(segment.current_end));
            }
            self.push_mapped_piece(
                segment,
                cursor,
                segment.current_end,
                &sorted_spans,
                &mut next_segments,
            );
        }
        self.segments = next_segments;
    }

    fn push_mapped_piece(
        &self,
        segment: &TransformSpanMapSegmentV0,
        current_start: usize,
        current_end: usize,
        mutation_spans: &[TransformProvenanceMutationSpanV0],
        next_segments: &mut Vec<TransformSpanMapSegmentV0>,
    ) {
        if current_start >= current_end {
            return;
        }
        let Some(next_start) =
            map_current_position_through_mutations(current_start, mutation_spans)
        else {
            return;
        };
        let Some(next_end) = map_current_position_through_mutations(current_end, mutation_spans)
        else {
            return;
        };
        if next_start >= next_end {
            return;
        }
        next_segments.push(TransformSpanMapSegmentV0 {
            current_start: next_start,
            current_end: next_end,
            original_start: segment.original_start + current_start - segment.current_start,
        });
    }
}

fn map_current_position_through_mutations(
    position: usize,
    mutation_spans: &[TransformProvenanceMutationSpanV0],
) -> Option<usize> {
    let mut delta = 0isize;
    for span in mutation_spans {
        if position < span.source_span_start {
            return apply_position_delta(position, delta);
        }
        if position <= span.source_span_end {
            return (position == span.source_span_start)
                .then(|| apply_position_delta(span.generated_span_start, 0))
                .flatten()
                .or_else(|| {
                    (position == span.source_span_end)
                        .then(|| apply_position_delta(span.generated_span_end, 0))
                        .flatten()
                });
        }
        delta = span.generated_span_end as isize - span.source_span_end as isize;
    }
    apply_position_delta(position, delta)
}

fn apply_position_delta(position: usize, delta: isize) -> Option<usize> {
    if delta >= 0 {
        position.checked_add(delta as usize)
    } else {
        position.checked_sub((-delta) as usize)
    }
}

/// Stamp each mutation span with the stable node key of the innermost original-source
/// node it maps back to. `node_key` is additive metadata in normal execution;
/// failed checked issuance rejects the candidate before publication. Coordinate absence
/// remains best-effort: a span in a later pass whose current coordinates straddle a prior-pass
/// mutation boundary matches no single surviving segment, so it maps to `None` and the key
/// is omitted rather than mis-attributed. The common case (a span fully inside one surviving
/// region) maps through the composed coordinate map to the correct original interval.
fn checked_dispatch_provenance_mutation_spans(
    result: &mut TransformPassDispatchResultV0,
    input_css: &str,
    input_byte_len: usize,
    current_output_byte_len: usize,
    coordinate_map: &TransformSpanCoordinateMapV0,
    stable_ir_nodes: &[StableTransformIrNodeV0],
) -> Result<(), omena_transform_cst::StableNodeKeyCollisionErrorV0> {
    let mut spans = if result.document_ir_updated {
        result.provenance_mutation_spans.take().unwrap_or_else(|| {
            vec![TransformProvenanceMutationSpanV0 {
                source_span_start: 0,
                source_span_end: input_byte_len,
                generated_span_start: 0,
                generated_span_end: current_output_byte_len,
                node_key: None,
            }]
        })
    } else if let Some(next_css) = result.next_textual_css.as_deref() {
        result
            .provenance_mutation_spans
            .take()
            .unwrap_or_else(|| derive_transform_mutation_spans(input_css, next_css))
    } else {
        return Ok(());
    };
    #[cfg(test)]
    if !spans.is_empty()
        && FAIL_STAMP_ON
            .try_with(|n| {
                let previous = n.get();
                n.set(previous.saturating_sub(1));
                previous == 1
            })
            .unwrap_or_default()
    {
        return Err(omena_transform_cst::StableNodeKeyCollisionErrorV0::IssuerUnavailable);
    }
    stamp_mutation_span_node_keys(spans.as_mut_slice(), coordinate_map, stable_ir_nodes)?;
    result.provenance_mutation_spans = Some(spans);
    Ok(())
}

fn stamp_mutation_span_node_keys(
    mutation_spans: &mut [TransformProvenanceMutationSpanV0],
    coordinate_map: &TransformSpanCoordinateMapV0,
    stable_ir_nodes: &[StableTransformIrNodeV0],
) -> Result<(), omena_transform_cst::StableNodeKeyCollisionErrorV0> {
    for span in mutation_spans {
        let Some((original_start, original_end)) = coordinate_map
            .map_current_span_to_original(span.source_span_start, span.source_span_end)
        else {
            continue;
        };
        span.node_key =
            innermost_stable_node_key_for_span(original_start, original_end, stable_ir_nodes)?;
    }
    Ok(())
}

fn innermost_stable_node_key_for_span(
    original_start: usize,
    original_end: usize,
    stable_ir_nodes: &[StableTransformIrNodeV0],
) -> Result<
    Option<omena_transform_cst::StableNodeKeyU64V0>,
    omena_transform_cst::StableNodeKeyCollisionErrorV0,
> {
    let Some(node) = stable_ir_nodes
        .iter()
        .filter(|node| {
            let overlap_start = node.source_span_start().max(original_start);
            let overlap_end = node.source_span_end().min(original_end);
            overlap_start < overlap_end
        })
        .min_by_key(|node| {
            let contains = node.source_span_start() <= original_start
                && original_end <= node.source_span_end();
            (
                usize::from(!contains),
                node.source_span_end()
                    .saturating_sub(node.source_span_start()),
            )
        })
    else {
        return Ok(None);
    };
    node.additive_node_key_u64()
}

#[cfg(test)]
thread_local! {
    static REJECT_AFTER_MUTATION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FAIL_STAMP_ON: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod dispatch_table_tests {
    use super::*;

    #[test]
    fn dispatch_boundary_noop_keeps_later_provenance() {
        let css = ".a { color: red; }\n.card { color: #ffffff; }";
        let alone = execute_transform_passes_on_source(css, &[TransformPassKind::ColorCompression]);
        let seq = execute_transform_passes_on_source(
            css,
            &[
                TransformPassKind::EmptyRuleRemoval,
                TransformPassKind::ColorCompression,
            ],
        );
        let spans = &alone.provenance_derivation_forest.nodes[0].mutation_spans;
        assert!(!spans.is_empty());
        assert_eq!(seq.output_css, alone.output_css);
        assert_eq!(seq.outcomes[0].mutation_count, 0);
        assert!(
            seq.provenance_derivation_forest.nodes[0]
                .mutation_spans
                .is_empty()
        );
        assert_eq!(
            &seq.provenance_derivation_forest.nodes[1].mutation_spans,
            spans
        );
        FAIL_STAMP_ON.set(1);
        let noop = execute_transform_passes_on_source(css, &[TransformPassKind::EmptyRuleRemoval]);
        assert_eq!(FAIL_STAMP_ON.replace(0), 1);
        assert_eq!(noop.output_css, css);
    }

    #[test]
    fn dispatch_boundary_rejects_whole_multistep_transaction() {
        let css = ".a { color: red; } .a { top: 0; } @SUPPORTS{ .b { top: 0; } } @SUPPORTS{ .c { left: 0; } }";
        let report = execute_transform_passes_on_source(css, &[TransformPassKind::RuleMerging]);
        assert_eq!(report.output_css, css);
        assert!(matches!(
            report.decisions[0],
            TransformDecision::Rejected { .. }
        ));
        assert!(
            report.provenance_derivation_forest.nodes[0]
                .mutation_spans
                .is_empty()
        );
    }

    #[test]
    fn dispatch_boundary_failure_restores_deleted_nodes_for_next_pass() {
        let css = ".dead {} .used {color:blue}";
        let run = |passes: &[TransformPassKind]| execute_transform_passes_on_source(css, passes);
        let alone = run(&[TransformPassKind::EmptyRuleRemoval]);
        assert_ne!(alone.output_css, css);
        REJECT_AFTER_MUTATION.set(true);
        let seq = run(&[
            TransformPassKind::EmptyRuleRemoval,
            TransformPassKind::WhitespaceStrip,
        ]);
        assert!(!REJECT_AFTER_MUTATION.replace(false));
        assert!(matches!(
            seq.decisions[0],
            TransformDecision::Rejected { .. }
        ));
        assert!(
            seq.provenance_derivation_forest.nodes[0]
                .mutation_spans
                .is_empty()
        );
        let fresh = run(&[TransformPassKind::WhitespaceStrip]);
        assert_eq!(seq.output_css, fresh.output_css);
        assert_eq!(seq.outcomes[1], fresh.outcomes[0]);
    }

    #[test]
    fn late_issuance_failure_discards_the_entire_requested_sequence() {
        let source = ".empty {} .kept { color: #ffffff; }";
        let passes = [
            TransformPassKind::EmptyRuleRemoval,
            TransformPassKind::ColorCompression,
            TransformPassKind::WhitespaceStrip,
        ];
        let run = || {
            execute_transform_passes_on_source_with_dialect_and_context(
                source,
                StyleDialect::Css,
                &passes,
                &TransformExecutionContextV0::default(),
            )
        };
        let control = run();
        assert!(
            control
                .outcomes
                .iter()
                .filter(|o| o.mutation_count > 0)
                .count()
                >= 2,
            "{:?}",
            control.outcomes
        );
        FAIL_STAMP_ON.set(2);
        let refused = run();
        assert_eq!(FAIL_STAMP_ON.replace(0), 0);
        assert_eq!(refused.output_css, source);
        assert_eq!(refused.mutation_count, 0);
        assert!(refused.semantic_removals.is_empty());
        assert!(refused.executed_pass_ids.is_empty());
        assert_eq!(refused.decisions.len(), passes.len());
        assert!(refused.decisions.iter().all(|d| matches!(
            d,
            TransformDecision::Blocked {
                reason: TransformBlockedReasonV0::NodeKeyIssuance { .. },
                ..
            }
        )));
        assert_eq!(control.output_css, run().output_css);
    }

    use crate::model::TransformCascadeEnvironmentV0;
    use omena_cascade_proof::DischargeLedgerVerdictV0;
    use omena_evidence_graph::EvidenceNodeKeyV0;
    use omena_parser::{ClosedWorldLinkedModuleV0, ConfigurationHashV0, ModuleInstanceKeyV0};
    use omena_transform_cst::{
        IrEditRegionV0, IrTransactionV0, TransformPassClassV0, default_transform_pass_descriptors,
    };

    fn mutation_span(
        source_span_start: usize,
        source_span_end: usize,
        generated_span_start: usize,
        generated_span_end: usize,
    ) -> TransformProvenanceMutationSpanV0 {
        TransformProvenanceMutationSpanV0 {
            source_span_start,
            source_span_end,
            generated_span_start,
            generated_span_end,
            node_key: None,
        }
    }

    #[test]
    fn destructive_o1_admission_requires_ownership_and_preservation_tokens() {
        let census = CssModuleTokenOwnershipCensusV0::new(
            "linkedOrder",
            0,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let ownership =
            checked_token_ownership_admission_v0(&census, None, TransformPassKind::TreeShakeClass);
        assert!(
            ownership.is_some(),
            "ownership control token was not issued"
        );

        let rejected = require_dual_o1_tokens_v0(ownership, None);
        assert_eq!(
            rejected,
            Err("O1 admission lacks the checked module-export-preservation token".to_owned())
        );
    }

    #[test]
    fn strict_winner_difference_restores_the_input_ir() {
        let input_source = ".a { color: red; }";
        let output_source = ".a { color: blue; }";
        let input_ir =
            lower_transform_ir_from_source(input_source, StyleDialect::Css, "strict-policy-input");
        let output_ir = lower_transform_ir_from_source(
            output_source,
            StyleDialect::Css,
            "strict-policy-output",
        );
        let environment = TransformCascadeEnvironmentV0::default();
        let evaluation = evaluate_transform_winner_equality(
            TransformPassKind::RuleMerging,
            &input_ir,
            &output_ir,
            &[mutation_span(0, input_source.len(), 0, output_source.len())],
            StyleDialect::Css,
            TransformWinnerEqualityContextV0 {
                input_scope: SemanticObservationScopeV0::default(),
                output_scope: SemanticObservationScopeV0::default(),
                cascade_environment: Some(&environment),
            },
        );
        let reasons = strict_rollback_reasons(TransformPassKind::RuleMerging, &evaluation);
        assert!(
            reasons.iter().any(|reason| matches!(
                reason,
                TransformStrictPolicyReasonV0::WinnerChanged { .. }
            ))
        );

        let mut document = TransformExecutionDocumentV0::new(output_source, StyleDialect::Css);
        let dispatch_result = TransformPassDispatchResultV0::textual_mutation(
            TransformPassKind::RuleMerging.id(),
            input_source.len(),
            output_source.to_string(),
            1,
            "test mutation",
        );
        let mut summary = TransformStrictPolicySummaryV0::for_profile("strict-verification");
        let dispatch_result = apply_strict_winner_rollback(
            TransformPassKind::RuleMerging,
            &input_ir,
            &mut document,
            reasons,
            dispatch_result,
            &mut summary,
        );

        assert_eq!(document.current_css(), input_source);
        assert_eq!(summary.rolled_back_count, 1);
        assert!(matches!(
            dispatch_result.decision,
            TransformDecisionDraftV0::Rejected {
                reason: TransformRejectionReasonV0::StrictVerification { .. },
                ..
            }
        ));
    }

    #[test]
    fn reachability_precision_preserves_witness_bound_exactness() -> Result<(), String> {
        let context = TransformExecutionContextV0::default();

        assert_eq!(
            classify_transform_reachability_precision(&context, true, Some(FactPrecision::Exact)),
            FactPrecision::Exact
        );
        assert_eq!(
            classify_transform_reachability_precision(
                &context,
                true,
                Some(FactPrecision::Heuristic),
            ),
            FactPrecision::Heuristic
        );
        assert_eq!(
            classify_transform_reachability_precision(&context, false, None),
            FactPrecision::Unknown
        );
        Ok(())
    }

    #[test]
    fn text_local_dispatch_handlers_match_pass_descriptors() {
        let mut descriptor_pass_ids = default_transform_pass_descriptors()
            .into_iter()
            .filter(|descriptor| descriptor.pass_class == TransformPassClassV0::TextLocal)
            .map(|descriptor| descriptor.id)
            .collect::<Vec<_>>();
        let mut handler_pass_ids = text_local_pass_handlers()
            .iter()
            .map(|handler| handler.kind.id())
            .collect::<Vec<_>>();

        descriptor_pass_ids.sort_unstable();
        handler_pass_ids.sort_unstable();

        assert_eq!(handler_pass_ids.len(), 20);
        assert_eq!(handler_pass_ids, descriptor_pass_ids);
    }

    #[test]
    fn discharge_decisions_block_stale_and_record_ledger_evidence() {
        let missing_lookup = omena_cascade_proof::DischargeLedgerLookupV0 {
            schema_version: "0",
            product: "omena-cascade-proof.discharge-ledger.lookup",
            cell_key: "missing-cell".to_string(),
            status: omena_cascade_proof::DischargeLedgerLookupStatusV0::Missing,
            obligation_family: None,
            cell_family: None,
            verdict: None,
            boundedness_kind: None,
            floor_reason: Some("ledger cell is absent"),
        };
        let accepted_without_stamp = TransformCascadeProofObligationV0 {
            pass_id: "scope-flatten",
            proof_product: "omena-cascade.scope-flatten-proof",
            accepted: true,
            blocked_reason: None,
            provenance_preserved: true,
            cascade_safe_witness: "scope flatten proof accepted".to_string(),
            source_span_start: Some(0),
            source_span_end: Some(1),
            checked_obligations: vec!["rootScopeOnly"],
            canonical_smt_input: None,
            discharge_ledger_lookup: Some(missing_lookup),
            discharge_evidence: None,
            proof_payload: serde_json::json!({ "accepted": true }),
        };
        assert_eq!(
            flatten_discharge_precondition_failure(
                Some(TransformPassKind::ScopeFlatten),
                std::slice::from_ref(&accepted_without_stamp),
            ),
            Some(TransformBlockedReasonV0::DischargeMissing {
                lookup_status: Some(DischargeLedgerLookupStatusV0::Missing),
                verdict: None,
            })
        );

        let mut accepted_with_stale_lookup = accepted_without_stamp.clone();
        accepted_with_stale_lookup.discharge_ledger_lookup =
            Some(omena_cascade_proof::DischargeLedgerLookupV0 {
                schema_version: "0",
                product: "omena-cascade-proof.discharge-ledger.lookup",
                cell_key: "stale-cell".to_string(),
                status: DischargeLedgerLookupStatusV0::Stale,
                obligation_family: None,
                cell_family: None,
                verdict: None,
                boundedness_kind: None,
                floor_reason: Some("ledger pins do not match the runtime"),
            });
        let stale_reason = flatten_discharge_precondition_failure(
            Some(TransformPassKind::ScopeFlatten),
            std::slice::from_ref(&accepted_with_stale_lookup),
        );
        assert_eq!(
            stale_reason,
            Some(TransformBlockedReasonV0::DischargeMissing {
                lookup_status: Some(DischargeLedgerLookupStatusV0::Stale),
                verdict: None,
            })
        );
        let stale_wire = serde_json::to_value(stale_reason);
        assert!(stale_wire.is_ok());
        let Ok(stale_wire) = stale_wire else {
            return;
        };
        assert_eq!(stale_wire["lookupStatus"], "stale");
        assert!(stale_wire.get("lookup_status").is_none());

        let fresh_lookup = omena_cascade_proof::DischargeLedgerLookupV0 {
            schema_version: "0",
            product: "omena-cascade-proof.discharge-ledger.lookup",
            cell_key: "fresh-cell".to_string(),
            status: omena_cascade_proof::DischargeLedgerLookupStatusV0::Matched,
            obligation_family: Some("ScopedMatching".to_string()),
            cell_family: Some("scope-flatten-candidate".to_string()),
            verdict: Some(omena_cascade_proof::DischargeLedgerVerdictV0::Accepted),
            boundedness_kind: Some("exact".to_string()),
            floor_reason: None,
        };
        let accepted_with_stamp = TransformCascadeProofObligationV0 {
            pass_id: "scope-flatten",
            proof_product: "omena-cascade.scope-flatten-proof",
            accepted: true,
            blocked_reason: None,
            provenance_preserved: true,
            cascade_safe_witness: "scope flatten proof accepted".to_string(),
            source_span_start: Some(0),
            source_span_end: Some(1),
            checked_obligations: vec!["rootScopeOnly"],
            canonical_smt_input: None,
            discharge_ledger_lookup: Some(fresh_lookup.clone()),
            discharge_evidence: Some(TransformDischargeEvidenceV0 {
                evidence_node_key: EvidenceNodeKeyV0::new(
                    "omena-cascade-proof.cascade-proof-record",
                    "fresh-obligation",
                ),
                guarantee_family: GuaranteeFamilyV0::LedgerBackedObligationDischarge,
                ledger_cell_key: "fresh-cell".to_string(),
                boundedness_kind: "exact".to_string(),
            }),
            proof_payload: serde_json::json!({ "accepted": true }),
        };
        let accepted_without_evidence = TransformCascadeProofObligationV0 {
            discharge_evidence: None,
            ..accepted_with_stamp.clone()
        };
        assert_eq!(
            flatten_discharge_precondition_failure(
                Some(TransformPassKind::ScopeFlatten),
                &[accepted_with_stamp.clone(), accepted_without_evidence],
            ),
            Some(TransformBlockedReasonV0::DischargeMissing {
                lookup_status: Some(DischargeLedgerLookupStatusV0::Matched),
                verdict: Some(DischargeLedgerVerdictV0::Accepted),
            })
        );

        let mut mismatched_evidence = accepted_with_stamp.clone();
        if let Some(evidence) = mismatched_evidence.discharge_evidence.as_mut() {
            evidence.ledger_cell_key = "different-cell".to_string();
        }
        assert_eq!(
            flatten_discharge_precondition_failure(
                Some(TransformPassKind::ScopeFlatten),
                std::slice::from_ref(&mismatched_evidence),
            ),
            Some(TransformBlockedReasonV0::DischargeMissing {
                lookup_status: Some(DischargeLedgerLookupStatusV0::Matched),
                verdict: Some(DischargeLedgerVerdictV0::Accepted),
            })
        );

        assert_eq!(
            flatten_discharge_precondition_failure(
                Some(TransformPassKind::ScopeFlatten),
                std::slice::from_ref(&accepted_with_stamp),
            ),
            None
        );
        assert_eq!(
            flatten_discharge_evidence(
                Some(TransformPassKind::ScopeFlatten),
                std::slice::from_ref(&accepted_with_stamp),
            )
            .len(),
            1
        );
        assert_eq!(
            flatten_discharge_precondition_failure(Some(TransformPassKind::NestingUnwrap), &[]),
            None
        );
        assert_eq!(
            flatten_discharge_precondition_failure(Some(TransformPassKind::LayerFlatten), &[]),
            Some(TransformBlockedReasonV0::DischargeMissing {
                lookup_status: None,
                verdict: None,
            })
        );

        let execution = execute_transform_passes_on_source(
            "@scope (:root) { .card { color: red; } }",
            &[TransformPassKind::ScopeFlatten],
        );
        let applied = execution
            .decisions
            .iter()
            .find(|decision| decision.compatibility_outcome().pass_id == "scope-flatten");
        assert!(matches!(
            applied,
            Some(TransformDecision::Applied {
                discharge_evidence,
                ..
            }) if discharge_evidence.len() == 1
                && discharge_evidence[0].guarantee_family
                    == GuaranteeFamilyV0::LedgerBackedObligationDischarge
                && discharge_evidence[0].ledger_cell_key.len() == 64
        ));
        let applied_wire = serde_json::to_value(applied);
        assert!(applied_wire.is_ok());
        let Ok(applied_wire) = applied_wire else {
            return;
        };
        assert_eq!(
            applied_wire["dischargeEvidence"][0]["boundednessKind"],
            "exact"
        );
        assert!(applied_wire.get("discharge_evidence").is_none());
    }

    #[test]
    fn runtime_dispatch_entries_cover_public_registry_entries() {
        let registry = default_transform_pass_registry();

        assert!(
            registry
                .entries
                .iter()
                .all(|entry| { runtime_pass_implementation_for_entry(entry).is_some() })
        );
        assert!(registry.entries.iter().all(|entry| {
            matches!(
                (
                    entry.dispatch_kind,
                    runtime_pass_implementation_for_entry(entry)
                ),
                (
                    TransformPassDispatchKindV0::TextLocalSliceRewrite,
                    Some(TransformRuntimePassImplementationV0::TextLocal(_))
                ) | (
                    TransformPassDispatchKindV0::StructuralIrTransaction,
                    Some(TransformRuntimePassImplementationV0::Structural(_))
                ) | (
                    TransformPassDispatchKindV0::ModuleEvaluationHandler,
                    Some(TransformRuntimePassImplementationV0::ModuleEvaluation(_))
                ) | (
                    TransformPassDispatchKindV0::EmissionBoundary,
                    Some(TransformRuntimePassImplementationV0::Emission(_))
                )
            )
        }));
    }

    #[test]
    fn text_local_dispatch_handlers_declare_ir_window_scopes() {
        let handlers = text_local_pass_handlers();

        assert_eq!(handlers.len(), 20);
        assert_eq!(
            handlers
                .iter()
                .filter(|handler| handler.window_scope
                    == TransformTextLocalWindowScopeV0::DocumentTokenStream)
                .count(),
            2
        );
        assert_eq!(
            handlers
                .iter()
                .filter(|handler| handler.window_scope == TransformTextLocalWindowScopeV0::Selector)
                .count(),
            1
        );
        assert_eq!(
            handlers
                .iter()
                .filter(|handler| handler.window_scope
                    == TransformTextLocalWindowScopeV0::DeclarationBlock)
                .count(),
            4
        );
        assert_eq!(
            handlers
                .iter()
                .filter(|handler| handler.window_scope
                    == TransformTextLocalWindowScopeV0::DeclarationValue)
                .count(),
            13
        );

        assert!(handlers.iter().any(|handler| {
            handler.kind == TransformPassKind::WhitespaceStrip
                && handler.window_scope == TransformTextLocalWindowScopeV0::DocumentTokenStream
        }));
        assert!(handlers.iter().any(|handler| {
            handler.kind == TransformPassKind::SelectorIsWhereCompression
                && handler.window_scope == TransformTextLocalWindowScopeV0::Selector
        }));
        assert!(handlers.iter().any(|handler| {
            handler.kind == TransformPassKind::ShorthandCombining
                && handler.window_scope == TransformTextLocalWindowScopeV0::DeclarationBlock
        }));
        assert!(handlers.iter().any(|handler| {
            handler.kind == TransformPassKind::CalcReduction
                && handler.window_scope == TransformTextLocalWindowScopeV0::DeclarationValue
        }));
    }

    #[test]
    fn text_local_dispatch_handlers_declare_execution_modes() {
        let handlers = text_local_pass_handlers();

        assert_eq!(handlers.len(), 20);
        assert_eq!(
            handlers
                .iter()
                .filter(|handler| handler.execution_mode
                    == TransformTextLocalExecutionModeV0::FullDocument)
                .count(),
            7
        );
        assert_eq!(
            handlers
                .iter()
                .filter(|handler| handler.execution_mode
                    == TransformTextLocalExecutionModeV0::WindowBatch)
                .count(),
            13
        );

        assert!(handlers.iter().any(|handler| {
            handler.kind == TransformPassKind::LightDarkLowering
                && handler.execution_mode == TransformTextLocalExecutionModeV0::FullDocument
        }));
        assert!(handlers.iter().any(|handler| {
            handler.kind == TransformPassKind::ValueResolution
                && handler.execution_mode == TransformTextLocalExecutionModeV0::FullDocument
        }));
        assert!(handlers.iter().any(|handler| {
            handler.kind == TransformPassKind::CalcReduction
                && handler.execution_mode == TransformTextLocalExecutionModeV0::WindowBatch
        }));
    }

    #[test]
    fn structural_dispatch_handlers_match_remaining_structural_descriptors() {
        let mut descriptor_pass_ids = default_transform_pass_descriptors()
            .into_iter()
            .filter(|descriptor| descriptor.pass_class == TransformPassClassV0::Structural)
            .map(|descriptor| descriptor.id)
            .collect::<Vec<_>>();
        let mut handler_pass_ids = structural_pass_handlers()
            .iter()
            .map(|handler| handler.kind.id())
            .collect::<Vec<_>>();

        descriptor_pass_ids.sort_unstable();
        handler_pass_ids.sort_unstable();

        assert_eq!(descriptor_pass_ids.len(), 21);
        assert_eq!(handler_pass_ids.len(), 21);
        assert_eq!(handler_pass_ids, descriptor_pass_ids);
    }

    #[test]
    fn structural_dispatch_input_carries_ir_not_raw_css() -> Result<(), String> {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join("runtime")
                .join("executor.rs"),
        )
        .map_err(|err| format!("executor source should be readable: {err:?}"))?;
        let input_anchor = source
            .find("struct TransformStructuralPassInputV0")
            .ok_or_else(|| "structural input should exist".to_string())?;
        let handler_anchor = source[input_anchor..]
            .find("fn structural_pass_handlers")
            .ok_or_else(|| "structural handler boundary should exist".to_string())?;
        let input_body = &source[input_anchor..input_anchor + handler_anchor];

        assert!(input_body.contains("current_ir: &'a mut TransformIrV0"));
        assert!(!input_body.contains("input_css:"));
        assert!(!input_body.contains("fn source_text(&self) -> &str"));
        assert!(input_body.contains("fn current_ir_mut(&mut self) -> &mut TransformIrV0"));
        Ok(())
    }

    #[test]
    fn text_local_dispatch_uses_ir_window_input() -> Result<(), String> {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join("runtime")
                .join("executor.rs"),
        )
        .map_err(|err| format!("executor source should be readable: {err:?}"))?;
        let runner_anchor = source
            .find("type TransformTextLocalRunnerV0")
            .ok_or_else(|| "text-local runner type should exist".to_string())?;
        let structural_runner_anchor = source[runner_anchor..]
            .find("type TransformStructuralRunnerV0")
            .ok_or_else(|| "structural runner type should delimit text-local input".to_string())?;
        let text_local_input_body =
            &source[runner_anchor..runner_anchor + structural_runner_anchor];

        assert!(text_local_input_body.contains("TransformTextLocalPassInputV0<'a>"));
        assert!(text_local_input_body.contains("TransformTextLocalPassOutputV0<'a>"));
        assert!(text_local_input_body.contains("TransformTextLocalIrWindowV0"));
        assert!(!text_local_input_body.contains("fn(&str, StyleDialect"));
        assert!(text_local_input_body.contains("fn rewrite_windows("));
        assert!(text_local_input_body.contains("fn rewrite_full_document("));

        let dispatch_anchor = source
            .find("fn dispatch_text_local_pass")
            .ok_or_else(|| "text-local dispatch should exist".to_string())?;
        let whitespace_anchor = source[dispatch_anchor..]
            .find("fn run_whitespace_strip_text_local")
            .ok_or_else(|| "first text-local runner should delimit dispatch".to_string())?;
        let dispatch_body = &source[dispatch_anchor..dispatch_anchor + whitespace_anchor];

        assert!(dispatch_body.contains("current_ir: &TransformIrV0"));
        assert!(dispatch_body.contains("TransformTextLocalPassInputV0::from_ir("));
        assert!(dispatch_body.contains("handler.window_scope"));
        assert!(dispatch_body.contains("handler.execution_mode"));
        assert!(!dispatch_body.contains("input_css: &str"));

        let loop_anchor = source
            .find("Some(TransformRuntimePassImplementationV0::TextLocal(handler))")
            .ok_or_else(|| "text-local executor dispatch branch should exist".to_string())?;
        let module_anchor = source[loop_anchor..]
            .find("Some(TransformRuntimePassImplementationV0::ModuleEvaluation(pass))")
            .ok_or_else(|| "module branch should delimit text-local branch".to_string())?;
        let loop_body = &source[loop_anchor..loop_anchor + module_anchor];

        assert!(loop_body.contains("dispatch_text_local_pass("));
        assert!(loop_body.contains("&document.current_ir"));
        assert!(!loop_body.contains("pass_input_css, dialect, context"));
        Ok(())
    }

    #[test]
    fn text_local_declaration_scopes_rewrite_multiple_ir_windows() {
        let source = ".a { color: RED; } .b { color: BLUE; }";
        let ir = lower_transform_ir_from_source(source, StyleDialect::Css, "window-batch-test");
        let context = TransformExecutionContextV0::default();
        let input = TransformTextLocalPassInputV0::from_ir(
            &ir,
            TransformTextLocalWindowScopeV0::DeclarationValue,
            TransformTextLocalExecutionModeV0::WindowBatch,
            StyleDialect::Css,
            &context,
        );

        assert_eq!(input.source_windows.len(), 2);

        let output = input.rewrite_text_local(|window_source, _dialect, _context| {
            (window_source.to_ascii_lowercase(), 1)
        });

        assert_eq!(output.input_byte_len(), source.len());
        assert_eq!(output.mutation_count, 2);
        assert_eq!(output.provenance_mutation_spans().len(), 2);
        assert_eq!(
            &source[output.provenance_mutation_spans()[0].source_span_start
                ..output.provenance_mutation_spans()[0].source_span_end],
            "RED"
        );
        assert_eq!(
            &output.rewritten_css[output.provenance_mutation_spans()[0].generated_span_start
                ..output.provenance_mutation_spans()[0].generated_span_end],
            "red"
        );
        assert_eq!(
            &source[output.provenance_mutation_spans()[1].source_span_start
                ..output.provenance_mutation_spans()[1].source_span_end],
            "BLUE"
        );
        assert_eq!(
            &output.rewritten_css[output.provenance_mutation_spans()[1].generated_span_start
                ..output.provenance_mutation_spans()[1].generated_span_end],
            "blue"
        );
        assert_eq!(
            output.into_document_css(),
            ".a { color: red; } .b { color: blue; }"
        );
    }

    #[test]
    fn structural_dispatch_handlers_commit_through_ir_mutation_only() -> Result<(), String> {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join("runtime")
                .join("executor.rs"),
        )
        .map_err(|err| format!("executor source should be readable: {err:?}"))?;
        let first_structural_handler = source
            .find("fn run_import_inline_structural")
            .ok_or_else(|| "first structural handler should exist".to_string())?;
        let executor_loop_anchor = source[first_structural_handler..]
            .find("fn execute_transform_passes_on_source_with_active_lex_cache")
            .ok_or_else(|| "executor loop should delimit structural handlers".to_string())?;
        let structural_handler_body =
            &source[first_structural_handler..first_structural_handler + executor_loop_anchor];
        let ir_mutation_count = structural_handler_body
            .matches("input.ir_mutation_result(")
            .count();

        assert_eq!(ir_mutation_count, structural_pass_handlers().len());
        assert!(
            !structural_handler_body.contains("TransformPassDispatchResultV0::textual_mutation(")
        );
        assert!(!structural_handler_body.contains("TransformPassDispatchResultV0::ir_mutation("));
        assert!(!structural_handler_body.contains("_rendered_css"));
        assert!(!structural_handler_body.contains("input.source_text("));
        Ok(())
    }

    #[test]
    fn structural_ir_mutations_do_not_relower_document_from_css() -> Result<(), String> {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join("runtime")
                .join("executor.rs"),
        )
        .map_err(|err| format!("executor source should be readable: {err:?}"))?;
        let ir_mutation_anchor = source
            .find("fn ir_mutation(")
            .ok_or_else(|| "IR mutation dispatch result constructor should exist".to_string())?;
        let planned_only_anchor = source[ir_mutation_anchor..]
            .find("fn from_mutation_outcome(")
            .ok_or_else(|| {
                "mutation decision constructor should delimit IR mutation".to_string()
            })?;
        let ir_mutation_body =
            &source[ir_mutation_anchor..ir_mutation_anchor + planned_only_anchor];

        assert!(ir_mutation_body.contains("result.document_ir_updated = true;"));

        let update_anchor = source
            .find("if document_ir_updated")
            .ok_or_else(|| "executor should branch structural IR updates".to_string())?;
        let outcomes_anchor = source[update_anchor..]
            .find("outcomes.push(outcome);")
            .ok_or_else(|| "outcome push should delimit document update".to_string())?;
        let update_body = &source[update_anchor..update_anchor + outcomes_anchor];
        let text_branch_anchor = update_body
            .find("match next_textual_css")
            .ok_or_else(|| "text-local/module output branch should exist".to_string())?;
        let relower_anchor = update_body
            .find("document.replace_with_css(next_css);")
            .ok_or_else(|| {
                "text-local/module document re-lowering path should exist".to_string()
            })?;
        let ir_branch_body = &update_body[..text_branch_anchor];

        assert!(relower_anchor > text_branch_anchor);
        assert!(!ir_branch_body.contains("document.replace_with_css(next_css);"));
        Ok(())
    }

    #[test]
    fn executor_loop_materializes_textual_bridge_lazily() -> Result<(), String> {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join("runtime")
                .join("executor.rs"),
        )
        .map_err(|err| format!("executor source should be readable: {err:?}"))?;
        let loop_anchor = source
            .find("for (pass_index, pass_id) in ordered_pass_ids.iter().enumerate()")
            .ok_or_else(|| "executor pass loop should exist".to_string())?;
        let outcomes_anchor = source[loop_anchor..]
            .find("outcomes.push(outcome);")
            .ok_or_else(|| "outcome push should delimit pass loop body".to_string())?;
        let loop_body = &source[loop_anchor..loop_anchor + outcomes_anchor];

        assert!(loop_body.contains("TransformTextualBridgeSnapshotV0::default()"));
        assert!(loop_body.contains("textual_bridge.materialize_current_css(&document);"));
        assert!(loop_body.contains("if should_maintain_document_lex_cache"));
        assert!(loop_body.contains("collect_cascade_proof_obligations_for_ir_pass_input("));
        assert!(loop_body.contains("dispatch_structural_pass("));
        assert!(loop_body.contains("Some(mutation_spans) => mutation_spans"));
        assert!(loop_body.contains("if document_ir_updated"));
        assert!(loop_body.contains("let output_byte_len = document.current_byte_len();"));
        assert!(loop_body.contains("let next_css = document.current_css().to_string();"));
        assert!(loop_body.contains("match next_textual_css"));
        assert!(loop_body.contains("derive_transform_mutation_spans(pass_input_css, &next_css)"));
        assert!(loop_body.contains("outcome_mutation_spans.push(Vec::new());"));
        Ok(())
    }

    #[test]
    fn structural_single_transaction_uses_ir_mutation_span_envelope() -> Result<(), String> {
        let source = ".button { color: red; }";
        let selector_end = source
            .find('{')
            .ok_or_else(|| "fixture should contain a block".to_string())?;
        let context = TransformExecutionContextV0 {
            class_name_rewrites: vec![crate::TransformClassNameRewriteV0 {
                original_name: "button".to_string(),
                rewritten_name: "_button_x".to_string(),
            }],
            ..TransformExecutionContextV0::default()
        };
        let execution = execute_transform_passes_on_source_with_dialect_and_context(
            source,
            StyleDialect::Css,
            &[TransformPassKind::HashCssModuleClassNames],
            &context,
        );
        let mutation_spans = &execution.provenance_derivation_forest.nodes[0].mutation_spans;

        assert_eq!(execution.output_css, "._button_x{ color: red; }");
        assert_eq!(mutation_spans.len(), 1);
        assert_eq!(mutation_spans[0].source_span_start, 0);
        assert_eq!(mutation_spans[0].source_span_end, selector_end);
        assert!(mutation_spans[0].source_span_end < source.len());
        Ok(())
    }

    #[test]
    fn structural_multi_transaction_batches_compose_mutation_span_coordinates() {
        let spans = compose_ir_transaction_mutation_span_batches(
            6,
            10,
            &[
                vec![mutation_span(1, 3, 1, 5)],
                vec![mutation_span(6, 7, 6, 9)],
            ],
        );

        assert_eq!(
            spans,
            Some(vec![mutation_span(1, 3, 1, 5), mutation_span(4, 5, 6, 9)])
        );
    }

    #[test]
    fn structural_multi_transaction_batches_fall_back_when_coordinates_do_not_project() {
        let spans = compose_ir_transaction_mutation_span_batches(
            6,
            8,
            &[
                vec![mutation_span(1, 3, 1, 5)],
                vec![mutation_span(4, 6, 4, 6)],
            ],
        );

        assert_eq!(spans, None);
    }

    #[test]
    fn structural_multi_transaction_pass_uses_composed_ir_mutation_spans() {
        let source = ".a { color: red; color: blue; }.dup { margin: 0; }.dup { margin: 0; }";
        let execution = execute_transform_passes_on_source_with_dialect_and_context(
            source,
            StyleDialect::Css,
            &[TransformPassKind::RuleDeduplication],
            &TransformExecutionContextV0::default(),
        );
        let mutation_spans = &execution.provenance_derivation_forest.nodes[0].mutation_spans;

        assert_eq!(
            execution
                .structural_ir_transaction_telemetry
                .transaction_commit_count,
            2
        );
        let ir_telemetry = execution.structural_ir_transaction_telemetry;
        assert_eq!(ir_telemetry.ir_transaction_commit_count, 2);
        assert_eq!(ir_telemetry.ir_materialization_count, 2);
        assert_eq!(ir_telemetry.ir_metadata_refresh_count, 4);
        assert_eq!(ir_telemetry.ir_mutation_count, 2);
        assert_eq!(
            ir_telemetry.ir_metadata_refresh_count,
            ir_telemetry.ir_transaction_commit_count + ir_telemetry.ir_materialization_count,
            "each metadata refresh must be attributed to one successful commit or materialization"
        );
        assert_eq!(
            ir_telemetry.ir_transaction_commit_count,
            execution
                .structural_ir_transaction_telemetry
                .transaction_commit_count,
            "this helper-only fixture pins the corollary without conflating the two commit domains"
        );
        assert_eq!(execution.mutation_count, 2);
        assert_eq!(mutation_spans.len(), 2);
        assert!(mutation_spans.iter().all(|span| {
            span.source_span_start <= span.source_span_end
                && span.generated_span_start <= span.generated_span_end
                && span.generated_span_end <= execution.output_css.len()
        }));
    }

    #[test]
    fn lex_cache_consumer_classification_stays_text_local() {
        for descriptor in default_transform_pass_descriptors() {
            assert_eq!(
                transform_pass_may_consume_lex_cache(descriptor.kind),
                descriptor.pass_class == TransformPassClassV0::TextLocal,
                "unexpected lex-cache consumer classification for {}",
                descriptor.id
            );
        }
    }

    #[test]
    fn structural_dispatch_results_never_return_textual_css() -> Result<(), String> {
        let source = r#"
@import "./tokens.css";
@layer theme { .card { color: red; } }
@scope (:root) { .scoped { color: red; } }
.dup { color: red; } .dup { color: red; }
.empty {}
@supports not (display: grid) { .supports-dead { color: red; } }
@media not all { .media-dead { color: red; } }
@container (max-width: -1px) { .container-dead { color: red; } }
@when supports(display: grid) { .grid { display: grid; } } @else { .fallback { display: block; } }
.button { composes: base utility; color: var(--pkg-brand); }
.base { color: blue; } .utility { color: green; }
.used { animation: spin 1s; --keep: green; color: var(--keep); }
.unused { color: red; --dead: red; }
@keyframes spin { to { opacity: 1; } }
@keyframes fade { to { opacity: 0; } }
@value keep: 1px; @value dead: 2px; :export { keepExport: keep; deadExport: dead; }
"#;
        let context = TransformExecutionContextV0 {
            import_inlines: vec![TransformImportInlineV0 {
                import_source: "./tokens.css".to_string(),
                replacement_css: ":root { --pkg-brand: #123456; }".to_string(),
            }],
            class_name_rewrites: vec![
                crate::TransformClassNameRewriteV0 {
                    original_name: "button".to_string(),
                    rewritten_name: "_button_hash".to_string(),
                },
                crate::TransformClassNameRewriteV0 {
                    original_name: "base".to_string(),
                    rewritten_name: "_base_hash".to_string(),
                },
                crate::TransformClassNameRewriteV0 {
                    original_name: "utility".to_string(),
                    rewritten_name: "_utility_hash".to_string(),
                },
            ],
            css_module_composes_resolutions: vec![TransformCssModuleComposesResolutionV0 {
                local_class_name: "button".to_string(),
                exported_class_names: vec!["base".to_string(), "utility".to_string()],
            }],
            design_token_routes: vec![TransformDesignTokenRouteV0 {
                token_name: omena_syntax::ident::AuthoredPropertyTextV0::new("--pkg-brand"),
                routed_value: "#123456".to_string(),
            }],
            ..TransformExecutionContextV0::default()
        };
        let bundle = structural_dispatch_fixture_bundle()?;

        for handler in structural_pass_handlers() {
            let mut ir = lower_transform_ir_from_source(
                source,
                StyleDialect::Css,
                "omena-transform-passes.structural-dispatch-fixture",
            );
            let input_byte_len = ir.source_text().len();
            let decision_policy = transform_structural_decision_policy(handler.kind)
                .ok_or_else(|| format!("missing decision policy for {}", handler.kind.id()))?;
            let result = (handler.run)(TransformStructuralPassInputV0 {
                pass_id: handler.kind.id(),
                kind: handler.kind,
                decision_policy,
                reachability_precision: FactPrecision::Conservative,
                current_ir: &mut ir,
                input_byte_len,
                dialect: StyleDialect::Css,
                context: &context,
                closed_world_bundle: Some(&bundle),
                module_qualified_symbols: None,
                module_reachable_class_names: None,
            });

            assert!(
                result.next_textual_css.is_none(),
                "structural handler {} must not return textual CSS",
                handler.kind.id()
            );
            if result.decision.compatibility_outcome().mutation_count > 0 {
                assert!(
                    result.document_ir_updated,
                    "structural handler {} reported a mutation without an IR update",
                    handler.kind.id()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn semantic_preservation_refuses_mismatching_structural_rewrite() {
        let input_css = ".card { color: red; }";
        let mut document = TransformExecutionDocumentV0::new(input_css, StyleDialect::Css);
        let input_ir = document.current_ir.clone();
        document.replace_with_css(".card { color: blue; }".to_string());
        let output_byte_len = document.current_byte_len();
        let mut telemetry = TransformSemanticPreservationTelemetryV0::default();
        let dispatch_result = TransformPassDispatchResultV0::ir_mutation(
            TransformPassKind::RuleDeduplication.id(),
            input_css.len(),
            output_byte_len,
            1,
            "test structural rewrite",
        );

        let enforcement_context = TransformSemanticPreservationEnforcementContextV0 {
            closed_world_bundle: None,
            module_qualified_symbols: None,
            module_reachable_class_names: None,
            projection: &SemanticObservationProjectionV0::default(),
            mutation_spans: &[TransformProvenanceMutationSpanV0 {
                source_span_start: 0,
                source_span_end: input_css.len(),
                generated_span_start: 0,
                generated_span_end: output_byte_len,
                node_key: None,
            }],
            cascade_environment: None,
            observe_pending_textual_output: false,
        };
        let (checked, winner_equality) = enforce_semantic_preservation_for_dispatch_result(
            TransformPassKind::RuleDeduplication,
            &input_ir,
            &mut document,
            dispatch_result,
            &mut telemetry,
            enforcement_context,
        );

        assert!(winner_equality.is_none());
        assert_eq!(document.current_css(), input_css);
        assert!(!checked.document_ir_updated);
        assert!(matches!(
            checked.decision,
            TransformDecisionDraftV0::Rejected {
                reason: TransformRejectionReasonV0::SemanticPreservation,
                ..
            }
        ));
        assert_eq!(
            checked.decision.compatibility_outcome().status,
            TransformPassRuntimeStatus::PlannedOnly
        );
        assert_eq!(checked.decision.compatibility_outcome().mutation_count, 0);
        assert_eq!(telemetry.observed_pass_count, 1);
        assert_eq!(telemetry.preserved_pass_count, 0);
        assert_eq!(telemetry.blocked_pass_count, 1);
    }

    #[test]
    fn semantic_trust_is_observational_to_applied_decisions() {
        let outcome = TransformPassExecutionOutcomeV0 {
            pass_id: "empty-rule-removal",
            status: TransformPassRuntimeStatus::Applied,
            input_byte_len: 12,
            output_byte_len: 0,
            mutation_count: 1,
            provenance_preserved: true,
            detail: "removed an empty rule",
        };
        let without_trust = TransformDecisionDraftV0::Applied {
            outcome: outcome.clone(),
        }
        .finalize("input".to_string(), "output".to_string(), Vec::new(), None);
        let with_trust = TransformDecisionDraftV0::Applied { outcome }.finalize(
            "input".to_string(),
            "output".to_string(),
            Vec::new(),
            Some(TransformSemanticGuaranteeTierV0::L0Observed),
        );

        assert_eq!(
            without_trust.compatibility_outcome(),
            with_trust.compatibility_outcome()
        );
        assert_eq!(
            without_trust.rollback_receipt(),
            with_trust.rollback_receipt()
        );
        assert!(without_trust.semantic_guarantee_tier().is_none());
        assert_eq!(
            with_trust.semantic_guarantee_tier(),
            Some(&TransformSemanticGuaranteeTierV0::L0Observed)
        );
    }

    #[test]
    fn rollback_receipts_distinguish_committed_rewrites_from_rejected_transactions()
    -> Result<(), String> {
        let source = ".card { color: red; } .card { color: red; }";
        let summary =
            execute_transform_passes_on_source(source, &[TransformPassKind::RuleDeduplication]);
        let applied_receipt = summary
            .decisions
            .first()
            .and_then(TransformDecision::rollback_receipt)
            .ok_or_else(|| "applied rewrite should carry a rollback receipt".to_string())?;
        assert_eq!(
            applied_receipt.restorable,
            RollbackScopeV0::CommittedIrrecoverable
        );
        assert_eq!(applied_receipt.attempted_mutation_count, Some(1));
        assert_eq!(
            applied_receipt.input_content_signature,
            transform_content_signature(source)
        );
        assert!(applied_receipt.output_preserved_content_signature.is_none());

        // A qualified variable is valid Sass. Use an incomplete member.
        let rejected_source = ".card { color: tokens.; }";
        let mut rejected_ir = lower_transform_ir_from_source(
            rejected_source,
            StyleDialect::Scss,
            "rollback-rejected-transaction",
        );
        let rule = rejected_ir
            .nodes()
            .iter()
            .find(|node| node.kind == IrNodeKindV0::StyleRule)
            .map(|node| node.node_id.clone())
            .ok_or_else(|| "rejection fixture should contain a style rule".to_string())?;
        let input_signature = transform_content_signature(rejected_ir.source_text());
        let region = IrEditRegionV0::full(rejected_ir.source_byte_len);
        let mut transaction =
            IrTransactionV0::new(&mut rejected_ir, "rollback-rejected-transaction", region);
        transaction
            .replace_node(&rule, ".card { color: blue; }")
            .map_err(|error| format!("{error:?}"))?;
        assert!(transaction.commit().is_err());
        assert_eq!(rejected_ir.source_text(), rejected_source);

        let rejected_decision = TransformDecisionDraftV0::Rejected {
            reason: TransformRejectionReasonV0::IrTransaction {
                pass: TransformPassKind::RuleDeduplication,
            },
            outcome: planned_only_outcome(
                TransformPassKind::RuleDeduplication.id(),
                rejected_source.len(),
                rejected_source.len(),
                "transaction preserved its input",
            ),
        }
        .finalize(
            input_signature,
            transform_content_signature(rejected_ir.source_text()),
            Vec::new(),
            None,
        );
        let rejected_receipt = rejected_decision
            .rollback_receipt()
            .ok_or_else(|| "rejected rewrite should carry a rollback receipt".to_string())?;
        assert!(rejected_receipt.preserves_rejected_input());
        assert_eq!(rejected_receipt.attempted_mutation_count, None);

        let mut perturbed_receipt = rejected_receipt.clone();
        perturbed_receipt.output_preserved_content_signature =
            Some(transform_content_signature(".card { color: blue; }"));
        assert!(!perturbed_receipt.preserves_rejected_input());

        let shadow =
            crate::runtime::structural_shadow::summarize_structural_ir_shadow_equivalence_v0();
        assert!(shadow.fixture_count > 0);
        assert!(shadow.all_fields_match);
        assert!(shadow.all_typed_path_fields_match);
        Ok(())
    }

    #[test]
    fn semantic_preservation_counts_executed_simple_structural_pass() {
        let execution = execute_transform_passes_on_source(
            ".dup { color: red; }.dup { color: red; }",
            &[TransformPassKind::RuleDeduplication],
        );

        assert_eq!(
            execution
                .semantic_preservation_telemetry
                .observed_pass_count,
            1
        );
        assert_eq!(
            execution
                .semantic_preservation_telemetry
                .preserved_pass_count,
            1
        );
        assert_eq!(
            execution.semantic_preservation_telemetry.blocked_pass_count,
            0
        );
    }

    fn structural_dispatch_fixture_bundle() -> Result<ClosedWorldBundleV0, String> {
        let instance = ModuleInstanceKeyV0::new(
            crate::fixture_module_id("omena-transform-passes.structural-dispatch-fixture"),
            ConfigurationHashV0::none(),
        );
        let module = ClosedWorldLinkedModuleV0::new(instance.clone())
            .with_class_name("used")
            .with_class_name("button")
            .with_class_name("base")
            .with_class_name("utility")
            .with_keyframe_name("spin")
            .with_value_name("keepExport")
            .with_custom_property_name(omena_syntax::ident::AuthoredPropertyTextV0::new(
                "keepExport",
            ));
        ClosedWorldBundleV0::try_from_linked_modules(vec![instance], vec![module])
            .map_err(|err| format!("structural dispatch fixture bundle should be valid: {err:?}"))
    }

    #[test]
    fn structural_only_execution_never_records_lex_cache_full_relex_fallback() {
        let structural_passes = default_transform_pass_descriptors()
            .into_iter()
            .filter(|descriptor| descriptor.pass_class == TransformPassClassV0::Structural)
            .map(|descriptor| descriptor.kind)
            .collect::<Vec<_>>();
        let source =
            ".dup { color: red; }.dup { color: red; }.empty { } @media screen { .media { } }";

        super::super::lex_cache::reset_transform_lex_cache_splice_telemetry();
        let execution = execute_transform_passes_on_source_with_dialect_and_context(
            source,
            StyleDialect::Css,
            structural_passes.as_slice(),
            &TransformExecutionContextV0::default(),
        );
        let telemetry = super::super::lex_cache::transform_lex_cache_splice_telemetry_snapshot();

        assert_eq!(structural_passes.len(), 21);
        assert!(execution.mutation_count > 0);
        assert!(
            execution
                .structural_ir_transaction_telemetry
                .transaction_commit_count
                > 0
        );
        assert_eq!(telemetry.full_relex_fallback_count, 0);
        assert_eq!(telemetry.window_derivation_fallback_count, 0);
        assert_eq!(telemetry.full_output_window_fallback_count, 0);
        assert_eq!(telemetry.token_offset_fallback_count, 0);
    }

    #[test]
    fn structural_execution_hashes_less_class_names_through_ir_transactions() {
        let context = TransformExecutionContextV0 {
            class_name_rewrites: vec![crate::TransformClassNameRewriteV0 {
                original_name: "button".to_string(),
                rewritten_name: "_button_x".to_string(),
            }],
            ..TransformExecutionContextV0::default()
        };
        let execution = execute_transform_passes_on_source_with_dialect_and_context(
            ".button { color: red; }",
            StyleDialect::Less,
            &[
                TransformPassKind::HashCssModuleClassNames,
                TransformPassKind::PrintCss,
            ],
            &context,
        );

        assert_eq!(execution.output_css, "._button_x{ color: red; }");
        assert!(
            execution
                .structural_ir_transaction_telemetry
                .transaction_commit_count
                > 0
        );
    }

    #[test]
    fn executor_loop_dispatches_without_pass_kind_match() -> Result<(), String> {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join("runtime")
                .join("executor.rs"),
        )
        .map_err(|err| format!("executor source should be readable: {err:?}"))?;
        let loop_anchor = source
            .find("let mut dispatch_result =")
            .ok_or_else(|| "executor should keep a dispatch result boundary".to_string())?;
        let loop_match_tail = &source[loop_anchor..];
        let destructure_anchor = loop_match_tail
            .find("let TransformPassDispatchResultV0")
            .ok_or_else(|| "executor should destructure the dispatch result".to_string())?;
        let loop_dispatch_body = &loop_match_tail[..destructure_anchor];

        assert!(loop_dispatch_body.contains("dispatch_text_local_pass"));
        assert!(loop_dispatch_body.contains("dispatch_module_evaluation_pass"));
        assert!(loop_dispatch_body.contains("dispatch_structural_pass"));
        assert!(loop_dispatch_body.contains("dispatch_emission_pass"));
        assert!(loop_dispatch_body.contains("TransformRuntimePassImplementationV0::Structural"));
        assert!(
            source.contains("runtime_pass_entry_for_kind(kind, pass_registry.entries.as_slice())")
        );
        assert!(!loop_dispatch_body.contains("ModuleEvaluationOrEgressHandler"));
        assert!(!loop_dispatch_body.contains("StructuralHandler"));
        assert!(!loop_dispatch_body.contains("match pass"));
        assert!(!loop_dispatch_body.contains("Some(TransformPassKind::"));
        Ok(())
    }
}

#[cfg(test)]
mod module_evaluation_materialization_tests {
    use super::*;
    use crate::model::TransformModuleEvaluationOracleV0;

    fn oracle_allowing_native_output() -> TransformModuleEvaluationOracleV0 {
        TransformModuleEvaluationOracleV0 {
            mode: "oracleOnly".to_string(),
            product_output_source: "legacyEvaluatedCss".to_string(),
            divergence_count: 0,
            all_legacy_declaration_values_preserved: true,
            ..TransformModuleEvaluationOracleV0::default()
        }
    }

    fn module_evaluation(
        evaluated_css: &str,
        native_edit_output: Option<&str>,
        oracle: Option<TransformModuleEvaluationOracleV0>,
    ) -> TransformModuleEvaluationV0 {
        TransformModuleEvaluationV0 {
            evaluator: "test".to_string(),
            product_output_source: Some("nativeEditOutput".to_string()),
            evaluated_css: evaluated_css.to_string(),
            native_edit_output: native_edit_output.map(str::to_string),
            native_replacements: Vec::new(),
            native_edits: Vec::new(),
            oracle,
        }
    }

    #[test]
    fn module_evaluation_cannot_be_issued_by_matching_wire_strings() {
        let input_css = ".input { color: red; }";
        let evaluation = module_evaluation(
            ".native { color: red; }",
            Some(".native { color: red; }"),
            Some(oracle_allowing_native_output()),
        );

        let output = materialize_transform_module_evaluation_output(
            input_css,
            StyleDialect::Scss,
            &TransformExecutionContextV0::default(),
            &evaluation,
            "native",
            "preserve",
        );

        assert_eq!(output.css, input_css);
        assert_eq!(output.detail, "preserve");
    }

    #[test]
    fn module_evaluation_preserves_input_when_oracle_backed_native_output_mismatches() {
        let input_css = ".input { color: red; }";
        let evaluation = module_evaluation(
            ".legacy { color: red; }",
            Some(".native { color: red; }"),
            Some(oracle_allowing_native_output()),
        );

        let output = materialize_transform_module_evaluation_output(
            input_css,
            StyleDialect::Scss,
            &TransformExecutionContextV0::default(),
            &evaluation,
            "native",
            "preserve",
        );

        assert_eq!(output.css, input_css);
        assert_eq!(output.detail, "preserve");
    }
}

#[cfg(test)]
mod coordinate_map_tests {
    use super::*;

    fn mutation_span(
        source_span_start: usize,
        source_span_end: usize,
        generated_span_start: usize,
        generated_span_end: usize,
    ) -> TransformProvenanceMutationSpanV0 {
        TransformProvenanceMutationSpanV0 {
            source_span_start,
            source_span_end,
            generated_span_start,
            generated_span_end,
            node_key: None,
        }
    }

    // After a length-changing pass, a span in the drifted (post-pass) coordinate space must
    // map back to the correct ORIGINAL-source interval. This is the multi-pass remap the
    // node_key coordinate caveat exists to solve; it is RED if `apply_mutation_spans` were
    // identity-only (it would return the un-remapped (5,7) instead of the original (3,5)).
    #[test]
    fn coordinate_map_remaps_post_mutation_span_to_original_after_one_pass() {
        // original "abcdef" (len 6); pass replaces current [1,3) ("bc") with 4 bytes -> generated [1,5).
        let mut map = TransformSpanCoordinateMapV0::new(6);
        map.apply_mutation_spans(&[mutation_span(1, 3, 1, 5)]);
        // post-pass output "a????def" (len 8); current [5,7) ("de") -> original [3,5) ("de").
        assert_eq!(map.map_current_span_to_original(5, 7), Some((3, 5)));
        // the surviving prefix still maps to itself.
        assert_eq!(map.map_current_span_to_original(0, 1), Some((0, 1)));
    }

    // The remap composes across two stacked mutating passes (the case with zero prior coverage).
    #[test]
    fn coordinate_map_composes_across_two_mutating_passes() {
        let mut map = TransformSpanCoordinateMapV0::new(6); // "abcdef"
        // pass 1: current [1,3) -> 4 bytes (generated [1,5)); output len 8.
        map.apply_mutation_spans(&[mutation_span(1, 3, 1, 5)]);
        // pass 2 (coords in pass-1 output space, len 8): current [6,7) -> 3 bytes (generated [6,9)); output len 10.
        map.apply_mutation_spans(&[mutation_span(6, 7, 6, 9)]);
        // pass-2 output current [9,10) is the trailing original "f" at original [5,6).
        assert_eq!(map.map_current_span_to_original(9, 10), Some((5, 6)));
        assert_eq!(map.map_current_span_to_original(0, 1), Some((0, 1)));
    }

    // node_key is best-effort: a post-mutation span straddling a prior mutation boundary
    // matches no single surviving segment and maps to None (omitted, never mis-attributed).
    #[test]
    fn coordinate_map_returns_none_for_post_mutation_straddling_span() {
        let mut map = TransformSpanCoordinateMapV0::new(6);
        map.apply_mutation_spans(&[mutation_span(1, 3, 1, 5)]);
        // current [0,7) straddles the surviving prefix [0,1) and the shifted suffix [5,8).
        assert_eq!(map.map_current_span_to_original(0, 7), None);
    }
}
