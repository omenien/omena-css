//! Optional e-graph rewrite boundary for Omena CSS transforms.
//!
//! Selector, shorthand, and computed-value rewrites are the current e-graph candidates.
//! This crate keeps their proof requirements explicit without forcing an
//! e-graph dependency into the core transform path.

use std::fmt::Write as _;

use egg::{
    Analysis, Applier, EGraph, Extractor, Id, Pattern, PatternAst, RecExpr, Rewrite, Runner, Subst,
    Symbol, Var, define_language, rewrite as egg_rewrite,
};
use omena_cascade_proof::{
    REWRITE_CERTIFICATE_SCHEMA_VERSION_V0, RewriteCertificateEnvelopeV0, RewriteCertificateV0,
    RewriteIssuanceTokenV0, RewriteSubstitutionEntryV0, RewriteTermV0, SideConditionCertV0,
    check_rewrite_certificate_v0, selector_rewrite_rule_catalog_v0,
};
use omena_evidence_graph::ObligationFamilyIdV0;
use omena_parser::StyleDialect;
use omena_transform_cst::TransformPassKind;
use omena_transform_passes::{
    TransformPassPlanV0, checked_transform_plan_report,
    collect_stale_vendor_prefix_removal_proof_candidates_from_source,
};
use serde::Serialize;

mod mdl_cost;
pub use mdl_cost::*;
#[cfg(feature = "transform-catalog-saturation")]
mod transform_catalog_analysis;
#[cfg(feature = "transform-catalog-saturation")]
pub use transform_catalog_analysis::*;

define_language! {
    enum CssRewriteLanguage {
        Num(i64),
        Symbol(Symbol),
        "+" = Add([Id; 2]),
        "-" = Sub([Id; 2]),
        "*" = Mul([Id; 2]),
        "/" = Div([Id; 2]),
        "calc" = Calc(Id),
        "unit" = Unit([Id; 2]),
        "is" = Is(Id),
        "where" = Where(Id),
        "list" = List([Id; 2]),
        "decl" = Declaration([Id; 3]),
        "stale-prefix-decl" = StalePrefixDeclaration([Id; 4]),
        "box1" = Box1(Id),
        "box2" = Box2([Id; 2]),
        "box3" = Box3([Id; 3]),
        "box4" = Box4([Id; 4]),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EggRewriteProofV0 {
    pub specificity_preserved: bool,
    #[serde(skip_serializing)]
    obligation_family: ObligationFamilyIdV0,
    pub computed_value_preserved: bool,
    pub provenance_preserved: bool,
    pub cascade_safe_witness: String,
}

impl EggRewriteProofV0 {
    pub fn new(
        specificity_preserved: bool,
        obligation_family: ObligationFamilyIdV0,
        provenance_preserved: bool,
        cascade_safe_witness: impl Into<String>,
    ) -> Self {
        Self {
            specificity_preserved,
            obligation_family,
            computed_value_preserved: obligation_family.preserves_computed_value(),
            provenance_preserved,
            cascade_safe_witness: cascade_safe_witness.into(),
        }
    }

    pub const fn obligation_family(&self) -> ObligationFamilyIdV0 {
        self.obligation_family
    }
}

/// Evidence disposition for one caller-owned e-graph admission claim.
///
/// An issued token is bound to exact rewrite endpoints. A gap remains legal
/// only as an explicit owner/re-entry declaration; it is never represented by
/// a favourable Boolean.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EggRewriteClaimEvidenceV0 {
    IndependentlyChecked {
        token: RewriteIssuanceTokenV0,
    },
    /// The checker derived the rewrite endpoints from a trusted catalog, but
    /// the catalog rule carried no side-condition certificate for this claim.
    DerivabilityOnly {
        token: RewriteIssuanceTokenV0,
    },
    NotIndependentlyChecked {
        owner: String,
        reentry_condition: String,
    },
}

impl EggRewriteClaimEvidenceV0 {
    pub fn independently_checked(token: RewriteIssuanceTokenV0) -> Self {
        Self::IndependentlyChecked { token }
    }

    pub fn derivability_only(token: RewriteIssuanceTokenV0) -> Self {
        Self::DerivabilityOnly { token }
    }

    pub fn not_independently_checked(
        owner: impl Into<String>,
        reentry_condition: impl Into<String>,
    ) -> Self {
        Self::NotIndependentlyChecked {
            owner: owner.into(),
            reentry_condition: reentry_condition.into(),
        }
    }

    fn issued_token(&self) -> Option<&RewriteIssuanceTokenV0> {
        match self {
            Self::IndependentlyChecked { token } | Self::DerivabilityOnly { token } => Some(token),
            Self::NotIndependentlyChecked { .. } => None,
        }
    }

    fn is_well_formed(&self) -> bool {
        match self {
            Self::IndependentlyChecked { .. } | Self::DerivabilityOnly { .. } => true,
            Self::NotIndependentlyChecked {
                owner,
                reentry_condition,
            } => !owner.trim().is_empty() && !reentry_condition.trim().is_empty(),
        }
    }
}

/// Additive typed replacement for the legacy Boolean proof carrier.
///
/// Computed-value preservation remains the existing obligation-family lookup;
/// it is intentionally not represented as a fourth evidence claim.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CheckedEggRewriteProofV0 {
    pub specificity: EggRewriteClaimEvidenceV0,
    obligation_family: ObligationFamilyIdV0,
    pub provenance: EggRewriteClaimEvidenceV0,
    pub cascade_safety: EggRewriteClaimEvidenceV0,
}

impl CheckedEggRewriteProofV0 {
    pub fn new(
        specificity: EggRewriteClaimEvidenceV0,
        obligation_family: ObligationFamilyIdV0,
        provenance: EggRewriteClaimEvidenceV0,
        cascade_safety: EggRewriteClaimEvidenceV0,
    ) -> Self {
        Self {
            specificity,
            obligation_family,
            provenance,
            cascade_safety,
        }
    }

    pub const fn obligation_family(&self) -> ObligationFamilyIdV0 {
        self.obligation_family
    }

    pub const fn computed_value_preserved(&self) -> bool {
        self.obligation_family.preserves_computed_value()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EggRewriteCandidateV0 {
    pub pass_id: &'static str,
    pub before: String,
    pub after: String,
    pub proof: EggRewriteProofV0,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CheckedEggRewriteCandidateV0 {
    pub pass_id: &'static str,
    pub before: String,
    pub after: String,
    pub proof: CheckedEggRewriteProofV0,
}

impl CheckedEggRewriteCandidateV0 {
    pub fn new(
        pass_id: &'static str,
        before: impl Into<String>,
        after: impl Into<String>,
        proof: CheckedEggRewriteProofV0,
    ) -> Self {
        Self {
            pass_id,
            before: before.into(),
            after: after.into(),
            proof,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EggRewriteDecisionV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub pass_id: &'static str,
    pub accepted: bool,
    pub blocked_reason: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EggRewriteExecutionV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub pass_id: &'static str,
    pub accepted: bool,
    pub blocked_reason: Option<&'static str>,
    pub before: String,
    pub after: String,
    pub expected_after: String,
    pub after_matches_candidate: bool,
    pub engine: &'static str,
    pub iteration_limit: usize,
    pub iteration_count: usize,
    pub eclass_count: usize,
    pub enode_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mdl_bits: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mdl_residual_bits: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mdl_unit: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EggRewriteSourceWitnessV0 {
    pub pass_id: &'static str,
    pub source_kind: &'static str,
    pub byte_offset: usize,
    pub css_before: String,
    pub css_after: String,
    pub execution: EggRewriteExecutionV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformEggBoundarySummaryV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub managed_pass_ids: Vec<&'static str>,
    pub optional_engine: &'static str,
    pub proof_obligations: Vec<&'static str>,
    pub planner_surface: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformEggPlanV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub requested_pass_ids: Vec<&'static str>,
    pub planned_pass_ids: Vec<&'static str>,
    pub pass_plan: TransformPassPlanV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextualEqSatScaffoldV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub claim_level: &'static str,
    pub scaffold_kind: &'static str,
    pub execution_view: &'static str,
    pub current_engine: &'static str,
    pub egg_engine_ready: bool,
    pub egglog_binding_ready: bool,
    pub external_datalog_host_ready: bool,
    pub three_view_fusion_ready: bool,
    pub theorem_claimed: bool,
    pub public_safety_claim_ready: bool,
    pub modal_witness_product: &'static str,
    pub modal_bridge_claim_level: &'static str,
    pub paper_substrate_claim_level: &'static str,
    pub managed_pass_ids: Vec<&'static str>,
    pub substrate_products: Vec<&'static str>,
    pub supported_claims: Vec<&'static str>,
    pub deferred_claims: Vec<&'static str>,
}

#[derive(Debug, Clone, Copy)]
enum CalcFoldOperator {
    Add,
    Sub,
}

#[derive(Debug, Clone)]
struct ConstFoldSameUnitApplier {
    left_var: Var,
    right_var: Var,
    unit_var: Option<Var>,
    operator: CalcFoldOperator,
}

impl ConstFoldSameUnitApplier {
    fn new(operator: CalcFoldOperator, unit_var: Option<Var>) -> Option<Self> {
        Some(Self {
            left_var: "?a".parse().ok()?,
            right_var: "?b".parse().ok()?,
            unit_var,
            operator,
        })
    }
}

impl<N> Applier<CssRewriteLanguage, N> for ConstFoldSameUnitApplier
where
    N: Analysis<CssRewriteLanguage>,
{
    fn apply_one(
        &self,
        egraph: &mut EGraph<CssRewriteLanguage, N>,
        eclass: Id,
        subst: &Subst,
        _searcher_ast: Option<&PatternAst<CssRewriteLanguage>>,
        _rule_name: Symbol,
    ) -> Vec<Id> {
        let Some(left) = numeric_value_from_eclass(egraph, subst[self.left_var]) else {
            return Vec::new();
        };
        let Some(right) = numeric_value_from_eclass(egraph, subst[self.right_var]) else {
            return Vec::new();
        };
        let value = match self.operator {
            CalcFoldOperator::Add => left + right,
            CalcFoldOperator::Sub => left - right,
        };
        let value_id = egraph.add(CssRewriteLanguage::Num(value));
        let result_id = if let Some(unit_var) = self.unit_var {
            egraph.add(CssRewriteLanguage::Unit([value_id, subst[unit_var]]))
        } else {
            value_id
        };
        egraph.union(eclass, result_id);
        vec![eclass]
    }

    fn vars(&self) -> Vec<Var> {
        let mut vars = vec![self.left_var, self.right_var];
        if let Some(unit_var) = self.unit_var {
            vars.push(unit_var);
        }
        vars
    }
}

pub fn summarize_omena_transform_egg_boundary() -> TransformEggBoundarySummaryV0 {
    TransformEggBoundarySummaryV0 {
        schema_version: "0",
        product: "omena-transform-egg.boundary",
        managed_pass_ids: managed_egg_passes().iter().map(|pass| pass.id()).collect(),
        optional_engine: "egg-compatible equality saturation engine",
        proof_obligations: vec![
            "selector rewrites preserve specificity",
            "calc rewrites preserve computed value",
            "shorthand rewrites preserve computed value",
            "stale-prefix removals preserve an exact unprefixed declaration peer",
            "all rewrites preserve provenance",
            "all accepted rewrites carry a cascade-safe witness",
        ],
        planner_surface: "omena-transform-passes.plan",
    }
}

pub fn plan_egg_rewrite_passes(include_selector: bool, include_calc: bool) -> TransformEggPlanV0 {
    let mut requested_passes = Vec::new();
    if include_selector {
        requested_passes.push(TransformPassKind::SelectorIsWhereCompression);
    }
    if include_calc {
        requested_passes.push(TransformPassKind::CalcReduction);
    }
    let pass_plan = checked_transform_plan_report(&requested_passes);

    TransformEggPlanV0 {
        schema_version: "0",
        product: "omena-transform-egg.plan",
        requested_pass_ids: requested_passes.iter().map(|pass| pass.id()).collect(),
        planned_pass_ids: pass_plan.ordered_pass_ids.clone(),
        pass_plan,
    }
}

pub fn plan_egg_rewrite_passes_for_source(source: &str) -> TransformEggPlanV0 {
    plan_egg_rewrite_passes(
        source.contains(":is(") || source.contains(":where("),
        source.contains("calc("),
    )
}

pub fn summarize_contextual_eqsat_scaffold_v0() -> ContextualEqSatScaffoldV0 {
    let boundary = summarize_omena_transform_egg_boundary();

    ContextualEqSatScaffoldV0 {
        schema_version: "0",
        product: "omena-transform-egg.contextual-eqsat-scaffold",
        claim_level: "m6ScaffoldOnlyNoEgglogBinding",
        scaffold_kind: "contextualEqualitySaturationExecutionView",
        execution_view: "m6BridgeNodeExecutionView",
        current_engine: "egg",
        egg_engine_ready: true,
        egglog_binding_ready: false,
        external_datalog_host_ready: false,
        three_view_fusion_ready: false,
        theorem_claimed: false,
        public_safety_claim_ready: false,
        modal_witness_product: "omena-cascade.modal-check-witness",
        modal_bridge_claim_level: "dependencyDeclaredOnly",
        paper_substrate_claim_level: "draftScaffoldOnly",
        managed_pass_ids: boundary.managed_pass_ids,
        substrate_products: vec![
            "omena-transform-egg.boundary",
            "omena-transform-egg.plan",
            "omena-transform-egg.execution",
            "omena-cascade.modal-check-witness",
        ],
        supported_claims: vec![
            "optional egg equality-saturation rewrite boundary",
            "selector, calc, and shorthand rewrite proof obligations",
            "contextual equality-saturation scaffold for M6 positioning",
            "modal witness dependency declaration for #66/#73 paper substrate",
        ],
        deferred_claims: vec![
            "egglog Rust binding",
            "external Datalog host execution",
            "full three-view fusion",
            "Contextual EqSat theorem",
            "production research-tier execution view",
        ],
    }
}

pub fn decide_egg_rewrite(candidate: EggRewriteCandidateV0) -> EggRewriteDecisionV0 {
    // E7 measured every one of these seven blocking predicates constant-true
    // on production witness paths. They remain here as the legacy contract and
    // as a record of what callers claimed. Production selector safety actually
    // comes from `selector_witness_candidate`'s syntax filter; the checked path
    // below additionally requires an endpoint-bound kernel token.
    let blocked_reason = if !is_managed_egg_pass_id(candidate.pass_id) {
        Some("pass is not managed by omena-transform-egg")
    } else if candidate.proof.cascade_safe_witness.is_empty() {
        Some("missing cascade-safe witness")
    } else if !candidate.proof.provenance_preserved {
        Some("rewrite does not preserve provenance")
    } else if candidate.pass_id == TransformPassKind::SelectorIsWhereCompression.id()
        && !candidate.proof.specificity_preserved
    {
        Some("selector rewrite does not preserve specificity")
    } else if candidate.pass_id == TransformPassKind::CalcReduction.id()
        && !candidate.proof.computed_value_preserved
    {
        Some("calc rewrite does not preserve computed value")
    } else if candidate.pass_id == TransformPassKind::ShorthandCombining.id()
        && !candidate.proof.computed_value_preserved
    {
        Some("shorthand rewrite does not preserve computed value")
    } else if candidate.pass_id == TransformPassKind::StalePrefixRemoval.id()
        && !candidate.proof.computed_value_preserved
    {
        Some("stale-prefix removal does not preserve computed value")
    } else {
        None
    };

    EggRewriteDecisionV0 {
        schema_version: "0",
        product: "omena-transform-egg.decision",
        pass_id: candidate.pass_id,
        accepted: blocked_reason.is_none(),
        blocked_reason,
    }
}

pub fn decide_checked_egg_rewrite(
    candidate: &CheckedEggRewriteCandidateV0,
) -> EggRewriteDecisionV0 {
    let endpoint_terms = selector_kernel_terms_v0(&candidate.before, &candidate.after);
    let trusted_selector_catalog = selector_rewrite_rule_catalog_v0();
    let evidence = [
        &candidate.proof.specificity,
        &candidate.proof.provenance,
        &candidate.proof.cascade_safety,
    ];
    let blocked_reason = if !is_managed_egg_pass_id(candidate.pass_id) {
        Some("pass is not managed by omena-transform-egg")
    } else if evidence.iter().any(|claim| !claim.is_well_formed()) {
        Some("independent-check gap is missing an owner or re-entry condition")
    } else if candidate.pass_id == TransformPassKind::SelectorIsWhereCompression.id()
        && candidate.proof.specificity.issued_token().is_none()
    {
        Some("selector rewrite requires a checker-issued derivability token for specificity")
    } else if candidate.pass_id == TransformPassKind::SelectorIsWhereCompression.id()
        && candidate.proof.cascade_safety.issued_token().is_none()
    {
        Some("selector rewrite requires a checker-issued derivability token for cascade safety")
    } else if candidate.pass_id == TransformPassKind::SelectorIsWhereCompression.id()
        && evidence
            .iter()
            .filter_map(|claim| claim.issued_token())
            .any(|token| !token.matches_catalog_v0(&trusted_selector_catalog))
    {
        Some("rewrite certificate token does not match the trusted rule catalog")
    } else if evidence
        .iter()
        .filter_map(|claim| claim.issued_token())
        .any(|token| {
            endpoint_terms
                .as_ref()
                .is_none_or(|(before, after)| !token.matches_endpoints_v0(before, after))
        })
    {
        Some("rewrite certificate token does not match candidate endpoints")
    } else if candidate.pass_id == TransformPassKind::CalcReduction.id()
        && !candidate.proof.computed_value_preserved()
    {
        Some("calc rewrite does not preserve computed value")
    } else if candidate.pass_id == TransformPassKind::ShorthandCombining.id()
        && !candidate.proof.computed_value_preserved()
    {
        Some("shorthand rewrite does not preserve computed value")
    } else if candidate.pass_id == TransformPassKind::StalePrefixRemoval.id()
        && !candidate.proof.computed_value_preserved()
    {
        Some("stale-prefix removal does not preserve computed value")
    } else {
        None
    };

    EggRewriteDecisionV0 {
        schema_version: "0",
        product: "omena-transform-egg.decision",
        pass_id: candidate.pass_id,
        accepted: blocked_reason.is_none(),
        blocked_reason,
    }
}

pub fn execute_egg_rewrite(candidate: EggRewriteCandidateV0) -> EggRewriteExecutionV0 {
    let decision = decide_egg_rewrite(candidate.clone());
    execute_egg_rewrite_after_decision(
        candidate.pass_id,
        candidate.before,
        candidate.after,
        decision,
    )
}

pub fn execute_checked_egg_rewrite(
    candidate: CheckedEggRewriteCandidateV0,
) -> EggRewriteExecutionV0 {
    let decision = decide_checked_egg_rewrite(&candidate);
    execute_egg_rewrite_after_decision(
        candidate.pass_id,
        candidate.before,
        candidate.after,
        decision,
    )
}

fn execute_egg_rewrite_after_decision(
    pass_id: &'static str,
    before: String,
    expected_after: String,
    decision: EggRewriteDecisionV0,
) -> EggRewriteExecutionV0 {
    if !decision.accepted {
        return blocked_execution_parts(pass_id, before, expected_after, decision.blocked_reason);
    }

    let expression = match before.parse::<RecExpr<CssRewriteLanguage>>() {
        Ok(expression) => expression,
        Err(_) => {
            return blocked_execution_parts(
                pass_id,
                before,
                expected_after,
                Some("rewrite expression could not parse"),
            );
        }
    };
    let Some(rules) = rewrite_rules_for_pass::<()>(pass_id) else {
        return blocked_execution_parts(
            pass_id,
            before,
            expected_after,
            Some("pass is not managed by omena-transform-egg"),
        );
    };

    let iteration_limit = 8;
    let runner = Runner::default()
        .with_expr(&expression)
        .with_iter_limit(iteration_limit)
        .run(rules.as_slice());
    let root = runner.roots[0];
    let extractor = Extractor::new(&runner.egraph, MdlExtractionCostV0::default_ast_size());
    let (_, extracted) = extractor.find_best(root);
    let after = extracted.to_string();
    let after_matches_candidate = after == expected_after;

    EggRewriteExecutionV0 {
        schema_version: "0",
        product: "omena-transform-egg.execution",
        pass_id,
        accepted: after_matches_candidate,
        blocked_reason: (!after_matches_candidate)
            .then_some("egg extraction did not match candidate output"),
        before,
        after,
        expected_after,
        after_matches_candidate,
        engine: "egg",
        iteration_limit,
        iteration_count: runner.iterations.len(),
        eclass_count: runner.egraph.number_of_classes(),
        enode_count: runner.egraph.total_size(),
        mdl_bits: None,
        mdl_residual_bits: None,
        mdl_unit: None,
    }
}

pub fn execute_egg_rewrite_witnesses_for_css_source(
    source: &str,
    dialect: StyleDialect,
    transformed_source: &str,
    planned_pass_ids: &[&'static str],
) -> Vec<EggRewriteSourceWitnessV0> {
    let mut witnesses = Vec::new();
    if planned_pass_ids.contains(&TransformPassKind::SelectorIsWhereCompression.id()) {
        witnesses.extend(selector_rewrite_witnesses(source, transformed_source));
    }
    if planned_pass_ids.contains(&TransformPassKind::CalcReduction.id()) {
        witnesses.extend(calc_rewrite_witnesses(source, transformed_source));
    }
    if planned_pass_ids.contains(&TransformPassKind::StalePrefixRemoval.id()) {
        witnesses.extend(stale_prefix_removal_witnesses(
            source,
            dialect,
            transformed_source,
        ));
    }
    witnesses
}

fn managed_egg_passes() -> [TransformPassKind; 4] {
    [
        TransformPassKind::SelectorIsWhereCompression,
        TransformPassKind::CalcReduction,
        TransformPassKind::ShorthandCombining,
        TransformPassKind::StalePrefixRemoval,
    ]
}

fn is_managed_egg_pass_id(pass_id: &str) -> bool {
    managed_egg_passes().iter().any(|pass| pass.id() == pass_id)
}

fn numeric_value_from_eclass<N>(egraph: &EGraph<CssRewriteLanguage, N>, id: Id) -> Option<i64>
where
    N: Analysis<CssRewriteLanguage>,
{
    egraph[id].nodes.iter().find_map(|node| match node {
        CssRewriteLanguage::Num(value) => Some(*value),
        _ => None,
    })
}

fn selector_rewrite_witnesses(
    source: &str,
    transformed_source: &str,
) -> Vec<EggRewriteSourceWitnessV0> {
    let mut witnesses = Vec::new();
    for (prefix, source_kind) in [(":is(", "selectorIs"), (":where(", "selectorWhere")] {
        let mut cursor = 0usize;
        while let Some(relative_start) = source[cursor..].find(prefix) {
            let start = cursor + relative_start;
            let inner_start = start + prefix.len();
            let Some(relative_end) = source[inner_start..].find(')') else {
                break;
            };
            let end = inner_start + relative_end;
            let inner = source[inner_start..end].trim();
            let css_before = source[start..=end].to_string();
            let pseudo_name = prefix.trim_start_matches(':').trim_end_matches('(');
            if let Some((source_kind, css_after, before, after, _legacy_witness)) =
                selector_witness_candidate(pseudo_name, source_kind, inner)
                && transformed_source.contains(&css_after)
                && !transformed_source.contains(&css_before)
                && let Some(token) = selector_rewrite_issuance_token_v0(&before, &after)
            {
                let execution = execute_checked_egg_rewrite(CheckedEggRewriteCandidateV0 {
                    pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
                    before,
                    after,
                    proof: CheckedEggRewriteProofV0::new(
                        EggRewriteClaimEvidenceV0::derivability_only(token.clone()),
                        ObligationFamilyIdV0::CascadeSafetyFloor,
                        declared_provenance_gap_v0(),
                        EggRewriteClaimEvidenceV0::derivability_only(token),
                    ),
                });
                witnesses.push(EggRewriteSourceWitnessV0 {
                    pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
                    source_kind,
                    byte_offset: start,
                    css_before,
                    css_after,
                    execution,
                });
            }
            cursor = end + 1;
        }
    }
    witnesses
}

fn calc_rewrite_witnesses(
    source: &str,
    transformed_source: &str,
) -> Vec<EggRewriteSourceWitnessV0> {
    let mut witnesses = Vec::new();
    let mut cursor = 0usize;
    while let Some(relative_start) = source[cursor..].find("calc(") {
        let start = cursor + relative_start;
        let inner_start = start + "calc(".len();
        let Some(relative_end) = source[inner_start..].find(')') else {
            break;
        };
        let end = inner_start + relative_end;
        let inner = source[inner_start..end].trim();
        let css_before = source[start..=end].to_string();
        if let Some(candidate) = calc_rewrite_candidate(inner)
            && transformed_source.contains(candidate.css_after.as_str())
            && !transformed_source.contains(&css_before)
        {
            let execution = execute_checked_egg_rewrite(CheckedEggRewriteCandidateV0 {
                pass_id: TransformPassKind::CalcReduction.id(),
                before: format!("(calc {})", candidate.before),
                after: candidate.after,
                proof: CheckedEggRewriteProofV0::new(
                    declared_specificity_gap_v0(),
                    ObligationFamilyIdV0::ComputedValuePreservation,
                    declared_provenance_gap_v0(),
                    declared_cascade_safety_gap_v0(candidate.witness),
                ),
            });
            witnesses.push(EggRewriteSourceWitnessV0 {
                pass_id: TransformPassKind::CalcReduction.id(),
                source_kind: candidate.source_kind,
                byte_offset: start,
                css_before,
                css_after: candidate.css_after,
                execution,
            });
        }
        cursor = end + 1;
    }
    witnesses
}

fn stale_prefix_removal_witnesses(
    source: &str,
    dialect: StyleDialect,
    transformed_source: &str,
) -> Vec<EggRewriteSourceWitnessV0> {
    collect_stale_vendor_prefix_removal_proof_candidates_from_source(source, dialect)
        .into_iter()
        .filter_map(|candidate| {
            let css_before =
                source[candidate.source_span_start..candidate.source_span_end].to_string();
            if transformed_source.contains(&css_before) {
                return None;
            }
            let css_after = source
                [candidate.unprefixed_peer_span_start..candidate.unprefixed_peer_span_end]
                .to_string();
            if !transformed_source.contains(&css_after) {
                return None;
            }

            let prefixed_property =
                egg_safe_symbol(candidate.prefixed_property.to_standard_key().as_str());
            let unprefixed_property = egg_safe_symbol(candidate.unprefixed_property);
            let value = egg_safe_symbol(candidate.value.as_str());
            let importance = if candidate.important {
                "important"
            } else {
                "normal"
            };
            let mut cascade_safety_gap = String::new();
            let _ = candidate
                .prefixed_property
                .write_into(&mut cascade_safety_gap);
            let _ = write!(
                &mut cascade_safety_gap,
                " has exact unprefixed declaration peer {} with the same value and importance",
                candidate.unprefixed_property
            );
            let execution = execute_checked_egg_rewrite(CheckedEggRewriteCandidateV0 {
                pass_id: TransformPassKind::StalePrefixRemoval.id(),
                before: format!(
                    "(stale-prefix-decl {prefixed_property} {unprefixed_property} {value} {importance})"
                ),
                after: format!("(decl {unprefixed_property} {value} {importance})"),
                proof: CheckedEggRewriteProofV0::new(
                    declared_specificity_gap_v0(),
                    ObligationFamilyIdV0::ComputedValuePreservation,
                    declared_provenance_gap_v0(),
                    declared_cascade_safety_gap_v0(cascade_safety_gap),
                ),
            });
            Some(EggRewriteSourceWitnessV0 {
                pass_id: TransformPassKind::StalePrefixRemoval.id(),
                source_kind: "stalePrefixExactPeer",
                byte_offset: candidate.source_span_start,
                css_before,
                css_after,
                execution,
            })
        })
        .collect()
}

fn declared_specificity_gap_v0() -> EggRewriteClaimEvidenceV0 {
    EggRewriteClaimEvidenceV0::not_independently_checked(
        "omena-transform-egg maintainers",
        "supply an endpoint-bound specificity certificate before requiring this claim for non-selector rewrites",
    )
}

fn declared_provenance_gap_v0() -> EggRewriteClaimEvidenceV0 {
    EggRewriteClaimEvidenceV0::not_independently_checked(
        "omena-transform-egg maintainers",
        "supply SourceMapTraceCertV0 from emitted segments before treating provenance as independently checked",
    )
}

fn declared_cascade_safety_gap_v0(producer_claim: impl Into<String>) -> EggRewriteClaimEvidenceV0 {
    EggRewriteClaimEvidenceV0::not_independently_checked(
        "omena-transform-egg maintainers",
        format!(
            "replace producer claim {:?} with a matching S1 certificate before tightening cascade-safety admission",
            producer_claim.into()
        ),
    )
}

fn selector_rewrite_issuance_token_v0(before: &str, after: &str) -> Option<RewriteIssuanceTokenV0> {
    let (before_term, after_term) = selector_kernel_terms_v0(before, after)?;
    let certificate = selector_rewrite_certificate_v0(&before_term, &after_term)?;
    check_rewrite_certificate_v0(
        &before_term,
        &after_term,
        &selector_rewrite_rule_catalog_v0(),
        &certificate,
    )
    .ok()
}

fn selector_rewrite_certificate_v0(
    before: &RewriteTermV0,
    after: &RewriteTermV0,
) -> Option<RewriteCertificateEnvelopeV0> {
    let rewrite = match (before, after) {
        (RewriteTermV0::Apply { operator, operands }, after)
            if operator == "selectorIs" && operands.as_slice() == [after.clone()] =>
        {
            selector_rule_application_v0("selector-is-single-v0", after)
        }
        (RewriteTermV0::Apply { operator, operands }, after) if operator == "selectorIs" => {
            let [
                RewriteTermV0::Apply {
                    operator: list_operator,
                    operands: list_operands,
                },
            ] = operands.as_slice()
            else {
                return None;
            };
            let [left, right] = list_operands.as_slice() else {
                return None;
            };
            if list_operator != "selectorList2" || left != right || left != after {
                return None;
            }
            RewriteCertificateV0::Trans {
                left: Box::new(RewriteCertificateV0::Cong {
                    operator: "selectorIs".to_owned(),
                    certificates: vec![selector_rule_application_v0(
                        "selector-list-deduplicate-v0",
                        left,
                    )],
                }),
                right: Box::new(selector_rule_application_v0("selector-is-single-v0", left)),
            }
        }
        (
            RewriteTermV0::Apply {
                operator: before_operator,
                operands: before_operands,
            },
            RewriteTermV0::Apply {
                operator: after_operator,
                operands: after_operands,
            },
        ) if before_operator == "selectorWhere" && after_operator == "selectorWhere" => {
            let [
                RewriteTermV0::Apply {
                    operator: list_operator,
                    operands: list_operands,
                },
            ] = before_operands.as_slice()
            else {
                return None;
            };
            let [left, right] = list_operands.as_slice() else {
                return None;
            };
            let [after_operand] = after_operands.as_slice() else {
                return None;
            };
            if list_operator != "selectorList2" || left != right || left != after_operand {
                return None;
            }
            RewriteCertificateV0::Cong {
                operator: "selectorWhere".to_owned(),
                certificates: vec![selector_rule_application_v0(
                    "selector-list-deduplicate-v0",
                    left,
                )],
            }
        }
        _ => return None,
    };
    Some(RewriteCertificateEnvelopeV0 {
        schema_version: REWRITE_CERTIFICATE_SCHEMA_VERSION_V0.to_owned(),
        max_depth: 8,
        max_nodes: 16,
        certificate: rewrite,
    })
}

fn selector_rule_application_v0(rule_id: &str, term: &RewriteTermV0) -> RewriteCertificateV0 {
    RewriteCertificateV0::Rewrite {
        rule_id: rule_id.to_owned(),
        substitution: vec![RewriteSubstitutionEntryV0 {
            variable: "x".to_owned(),
            term: term.clone(),
        }],
        side_condition: SideConditionCertV0::NoSideCondition,
    }
}

fn selector_kernel_terms_v0(before: &str, after: &str) -> Option<(RewriteTermV0, RewriteTermV0)> {
    Some((
        selector_kernel_term_v0(before)?,
        selector_kernel_term_v0(after)?,
    ))
}

fn selector_kernel_term_v0(source: &str) -> Option<RewriteTermV0> {
    let expression = source.parse::<RecExpr<CssRewriteLanguage>>().ok()?;
    let root = Id::from(expression.as_ref().len().checked_sub(1)?);
    selector_kernel_term_at_v0(&expression, root)
}

fn selector_kernel_term_at_v0(
    expression: &RecExpr<CssRewriteLanguage>,
    id: Id,
) -> Option<RewriteTermV0> {
    match &expression[id] {
        CssRewriteLanguage::Symbol(symbol) => Some(RewriteTermV0::atom(symbol.to_string())),
        CssRewriteLanguage::Is(child) => Some(RewriteTermV0::apply(
            "selectorIs",
            vec![selector_kernel_term_at_v0(expression, *child)?],
        )),
        CssRewriteLanguage::Where(child) => Some(RewriteTermV0::apply(
            "selectorWhere",
            vec![selector_kernel_term_at_v0(expression, *child)?],
        )),
        CssRewriteLanguage::List(children) => Some(RewriteTermV0::apply(
            "selectorList2",
            vec![
                selector_kernel_term_at_v0(expression, children[0])?,
                selector_kernel_term_at_v0(expression, children[1])?,
            ],
        )),
        _ => None,
    }
}

fn selector_witness_candidate(
    pseudo_name: &str,
    source_kind: &'static str,
    inner: &str,
) -> Option<(&'static str, String, String, String, String)> {
    if pseudo_name == "is"
        && let Some((symbol, css_ident)) = selector_single_argument_parts(inner)
    {
        return Some((
            source_kind,
            format!(".{css_ident}"),
            format!("(is {symbol})"),
            symbol,
            "actual CSS selectorIs single-argument rewrite".to_string(),
        ));
    }

    let args = split_simple_selector_arguments(inner)?;
    let [left, right] = args.as_slice() else {
        return None;
    };
    if left != right {
        return None;
    }
    let (symbol, css_ident) = selector_single_argument_parts(left)?;
    match pseudo_name {
        "is" => Some((
            "selectorIsDedup",
            format!(".{css_ident}"),
            format!("(is (list {symbol} {symbol}))"),
            symbol,
            "actual CSS selectorIs duplicate-argument rewrite".to_string(),
        )),
        "where" => Some((
            "selectorWhereDedup",
            format!(":where(.{css_ident})"),
            format!("(where (list {symbol} {symbol}))"),
            format!("(where {symbol})"),
            "actual CSS selectorWhere duplicate-argument rewrite".to_string(),
        )),
        _ => None,
    }
}

fn egg_safe_symbol(value: &str) -> String {
    let mut symbol = String::with_capacity(value.len().max(1));
    for byte in value.bytes() {
        let character = byte as char;
        if character.is_ascii_alphanumeric() {
            symbol.push(character.to_ascii_lowercase());
        } else {
            let _ = write!(&mut symbol, "_{byte:02x}");
        }
    }
    if symbol.is_empty() {
        "empty".to_string()
    } else if symbol
        .as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_digit())
    {
        format!("v_{symbol}")
    } else {
        symbol
    }
}

fn split_simple_selector_arguments(inner: &str) -> Option<Vec<String>> {
    let args = inner
        .split(',')
        .map(str::trim)
        .map(str::to_string)
        .collect::<Vec<_>>();
    (!args.is_empty() && args.iter().all(|arg| !arg.is_empty())).then_some(args)
}

fn selector_single_argument_parts(inner: &str) -> Option<(String, String)> {
    let class_name = inner.trim().strip_prefix('.')?;
    if class_name.is_empty()
        || !class_name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
    {
        return None;
    }
    Some((symbol_for_css_ident(class_name), class_name.to_string()))
}

fn symbol_for_css_ident(value: &str) -> String {
    value.replace('-', "_")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CalcRewriteCandidate {
    before: String,
    after: String,
    css_after: String,
    source_kind: &'static str,
    witness: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CalcNumericValue {
    value: i64,
    unit: String,
}

fn calc_rewrite_candidate(inner: &str) -> Option<CalcRewriteCandidate> {
    let parts = inner.split_whitespace().collect::<Vec<_>>();
    let [left, operator, right] = parts.as_slice() else {
        return None;
    };
    let left_value = parse_calc_numeric_value(left)?;
    let right_value = parse_calc_numeric_value(right)?;
    if left_value.unit != right_value.unit {
        return None;
    }
    let term_left = calc_numeric_term(&left_value);
    let term_right = calc_numeric_term(&right_value);
    match *operator {
        "+" => Some(calc_fold_candidate(
            format!("(+ {term_left} {term_right})"),
            left_value.value + right_value.value,
            &left_value.unit,
            "calcSameUnitAdd",
            "actual CSS calc same-unit addition rewrite",
        )),
        "-" => Some(calc_fold_candidate(
            format!("(- {term_left} {term_right})"),
            left_value.value - right_value.value,
            &left_value.unit,
            "calcSameUnitSub",
            "actual CSS calc same-unit subtraction rewrite",
        )),
        "*" if right_value.value == 1 && right_value.unit.is_empty() => {
            Some(calc_passthrough_candidate(
                format!("(* {term_left} 1)"),
                &left_value,
                "calcIdentity",
                "actual CSS calc multiplicative identity rewrite",
            ))
        }
        "*" if left_value.value == 1 && left_value.unit.is_empty() => {
            Some(calc_passthrough_candidate(
                format!("(* 1 {term_right})"),
                &right_value,
                "calcIdentity",
                "actual CSS calc multiplicative identity rewrite",
            ))
        }
        "*" if right_value.value == 0 && right_value.unit.is_empty() => Some(calc_fold_candidate(
            format!("(* {term_left} 0)"),
            0,
            "",
            "calcZero",
            "actual CSS calc safe zero multiplication rewrite",
        )),
        "*" if left_value.value == 0 && left_value.unit.is_empty() => Some(calc_fold_candidate(
            format!("(* 0 {term_right})"),
            0,
            "",
            "calcZero",
            "actual CSS calc safe zero multiplication rewrite",
        )),
        "/" if right_value.value == 1 && right_value.unit.is_empty() => {
            Some(calc_passthrough_candidate(
                format!("(/ {term_left} 1)"),
                &left_value,
                "calcIdentity",
                "actual CSS calc division identity rewrite",
            ))
        }
        _ => None,
    }
}

fn parse_calc_numeric_value(text: &str) -> Option<CalcNumericValue> {
    let split = text
        .char_indices()
        .find_map(|(index, ch)| (!matches!(ch, '-' | '+') && !ch.is_ascii_digit()).then_some(index))
        .unwrap_or(text.len());
    let (value, unit) = text.split_at(split);
    let value = value.parse::<i64>().ok()?;
    unit.chars()
        .all(|ch| ch.is_ascii_alphabetic() || ch == '%')
        .then_some(CalcNumericValue {
            value,
            unit: unit.to_string(),
        })
}

fn calc_numeric_term(value: &CalcNumericValue) -> String {
    if value.unit.is_empty() {
        value.value.to_string()
    } else {
        format!("(unit {} {})", value.value, value.unit)
    }
}

fn calc_fold_candidate(
    before: String,
    value: i64,
    unit: &str,
    source_kind: &'static str,
    witness: &'static str,
) -> CalcRewriteCandidate {
    let result = CalcNumericValue {
        value,
        unit: unit.to_string(),
    };
    CalcRewriteCandidate {
        before,
        after: calc_numeric_term(&result),
        css_after: format!("{}{}", result.value, result.unit),
        source_kind,
        witness: witness.to_string(),
    }
}

fn calc_passthrough_candidate(
    before: String,
    value: &CalcNumericValue,
    source_kind: &'static str,
    witness: &'static str,
) -> CalcRewriteCandidate {
    CalcRewriteCandidate {
        before,
        after: calc_numeric_term(value),
        css_after: format!("{}{}", value.value, value.unit),
        source_kind,
        witness: witness.to_string(),
    }
}

fn rewrite_pattern(text: &str) -> Option<Pattern<CssRewriteLanguage>> {
    text.parse().ok()
}

pub(crate) fn calc_const_fold_rule<N>(
    name: &'static str,
    search: &'static str,
    operator: CalcFoldOperator,
    unit_var: Option<Var>,
) -> Option<Rewrite<CssRewriteLanguage, N>>
where
    N: Analysis<CssRewriteLanguage>,
{
    Rewrite::new(
        name,
        rewrite_pattern(search)?,
        ConstFoldSameUnitApplier::new(operator, unit_var)?,
    )
    .ok()
}

fn egg_var(name: &str) -> Option<Var> {
    name.parse().ok()
}

pub(crate) fn rewrite_rules_for_pass<N>(
    pass_id: &'static str,
) -> Option<Vec<Rewrite<CssRewriteLanguage, N>>>
where
    N: Analysis<CssRewriteLanguage>,
{
    if pass_id == TransformPassKind::SelectorIsWhereCompression.id() {
        return Some(vec![
            egg_rewrite!("single-is-selector"; "(is ?a)" => "?a"),
            egg_rewrite!("nested-is-selector"; "(is (is ?a))" => "?a"),
            egg_rewrite!("duplicate-is-selector"; "(is (list ?a ?a))" => "?a"),
            egg_rewrite!("duplicate-where-selector"; "(where (list ?a ?a))" => "(where ?a)"),
        ]);
    }
    if pass_id == TransformPassKind::CalcReduction.id() {
        let mut rules = vec![
            egg_rewrite!("unwrap-calc"; "(calc ?a)" => "?a"),
            egg_rewrite!("add-zero-right"; "(+ ?a 0)" => "?a"),
            egg_rewrite!("add-zero-left"; "(+ 0 ?a)" => "?a"),
            egg_rewrite!("sub-zero-right"; "(- ?a 0)" => "?a"),
            egg_rewrite!("self-sub"; "(- ?a ?a)" => "0"),
            egg_rewrite!("mul-one-right"; "(* ?a 1)" => "?a"),
            egg_rewrite!("mul-one-left"; "(* 1 ?a)" => "?a"),
            egg_rewrite!("mul-zero-right"; "(* ?a 0)" => "0"),
            egg_rewrite!("mul-zero-left"; "(* 0 ?a)" => "0"),
            egg_rewrite!("div-one-right"; "(/ ?a 1)" => "?a"),
        ];
        if let Some(rule) = calc_const_fold_rule(
            "constfold-add-number",
            "(+ ?a ?b)",
            CalcFoldOperator::Add,
            None,
        ) {
            rules.push(rule);
        }
        if let Some(unit_var) = egg_var("?u")
            && let Some(rule) = calc_const_fold_rule(
                "constfold-add-same-unit",
                "(+ (unit ?a ?u) (unit ?b ?u))",
                CalcFoldOperator::Add,
                Some(unit_var),
            )
        {
            rules.push(rule);
        }
        if let Some(rule) = calc_const_fold_rule(
            "constfold-sub-number",
            "(- ?a ?b)",
            CalcFoldOperator::Sub,
            None,
        ) {
            rules.push(rule);
        }
        if let Some(unit_var) = egg_var("?u")
            && let Some(rule) = calc_const_fold_rule(
                "constfold-sub-same-unit",
                "(- (unit ?a ?u) (unit ?b ?u))",
                CalcFoldOperator::Sub,
                Some(unit_var),
            )
        {
            rules.push(rule);
        }
        return Some(rules);
    }
    if pass_id == TransformPassKind::ShorthandCombining.id() {
        return Some(vec![
            egg_rewrite!("box4-all-equal"; "(box4 ?a ?a ?a ?a)" => "(box1 ?a)"),
            egg_rewrite!("box4-vertical-horizontal"; "(box4 ?a ?b ?a ?b)" => "(box2 ?a ?b)"),
            egg_rewrite!("box4-horizontal-pair"; "(box4 ?a ?b ?c ?b)" => "(box3 ?a ?b ?c)"),
        ]);
    }
    if pass_id == TransformPassKind::StalePrefixRemoval.id() {
        return Some(vec![
            egg_rewrite!("stale-prefix-exact-peer"; "(stale-prefix-decl ?p ?u ?v ?i)" => "(decl ?u ?v ?i)"),
        ]);
    }
    None
}

#[cfg(feature = "transform-catalog-saturation")]
fn blocked_execution(
    candidate: EggRewriteCandidateV0,
    blocked_reason: Option<&'static str>,
) -> EggRewriteExecutionV0 {
    blocked_execution_parts(
        candidate.pass_id,
        candidate.before,
        candidate.after,
        blocked_reason,
    )
}

fn blocked_execution_parts(
    pass_id: &'static str,
    before: String,
    expected_after: String,
    blocked_reason: Option<&'static str>,
) -> EggRewriteExecutionV0 {
    EggRewriteExecutionV0 {
        schema_version: "0",
        product: "omena-transform-egg.execution",
        pass_id,
        accepted: false,
        blocked_reason,
        before: before.clone(),
        after: before,
        expected_after,
        after_matches_candidate: false,
        engine: "egg",
        iteration_limit: 0,
        iteration_count: 0,
        eclass_count: 0,
        enode_count: 0,
        mdl_bits: None,
        mdl_residual_bits: None,
        mdl_unit: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omena_evidence_graph::ObligationFamilyIdV0;
    use omena_parser::StyleDialect;
    use omena_transform_cst::TransformPassKind;

    #[test]
    fn exposes_selector_calc_and_shorthand_optional_egg_boundary() {
        let boundary = summarize_omena_transform_egg_boundary();

        assert_eq!(boundary.product, "omena-transform-egg.boundary");
        assert_eq!(
            boundary.managed_pass_ids,
            vec![
                "selector-is-where-compression",
                "calc-reduction",
                "shorthand-combining",
                "stale-prefix-removal"
            ]
        );
        assert_eq!(boundary.proof_obligations.len(), 6);
    }

    #[test]
    fn mdl_extraction_default_preserves_ast_size() {
        let summary = summarize_mdl_extraction_mode();

        assert_eq!(summary.schema_version, "0");
        assert_eq!(summary.product, "omena-transform-egg.mdl-extraction");
        assert!(summary.default_preserves_ast_size);
        assert_eq!(summary.layer_marker, "mdl-bits");
        assert_eq!(summary.unit, "bit");
        assert_eq!(summary.feature_gate, "mdl");
    }

    #[test]
    fn plans_requested_egg_passes_through_transform_pass_planner() {
        let plan = plan_egg_rewrite_passes(true, true);

        assert_eq!(
            plan.planned_pass_ids,
            vec!["selector-is-where-compression", "calc-reduction"]
        );
        assert_eq!(plan.pass_plan.violated_dag_edge_count, 0);
    }

    #[test]
    fn plans_egg_passes_from_css_source() {
        let plan = plan_egg_rewrite_passes_for_source(".a:is(.ready) { width: calc(7 + 0); }");

        assert_eq!(
            plan.planned_pass_ids,
            vec!["selector-is-where-compression", "calc-reduction"]
        );
        assert_eq!(plan.pass_plan.violated_dag_edge_count, 0);
    }

    #[test]
    fn contextual_eqsat_scaffold_stays_no_egglog_binding() {
        let scaffold = summarize_contextual_eqsat_scaffold_v0();

        assert_eq!(scaffold.schema_version, "0");
        assert_eq!(
            scaffold.product,
            "omena-transform-egg.contextual-eqsat-scaffold"
        );
        assert_eq!(scaffold.claim_level, "m6ScaffoldOnlyNoEgglogBinding");
        assert_eq!(scaffold.current_engine, "egg");
        assert!(scaffold.egg_engine_ready);
        assert!(!scaffold.egglog_binding_ready);
        assert!(!scaffold.external_datalog_host_ready);
        assert!(!scaffold.three_view_fusion_ready);
        assert!(!scaffold.theorem_claimed);
        assert!(!scaffold.public_safety_claim_ready);
        assert_eq!(
            scaffold.modal_witness_product,
            "omena-cascade.modal-check-witness"
        );
        assert_eq!(scaffold.modal_bridge_claim_level, "dependencyDeclaredOnly");
        assert_eq!(scaffold.paper_substrate_claim_level, "draftScaffoldOnly");
        assert_eq!(
            scaffold.managed_pass_ids,
            vec![
                "selector-is-where-compression",
                "calc-reduction",
                "shorthand-combining",
                "stale-prefix-removal"
            ]
        );
        assert!(
            scaffold
                .supported_claims
                .contains(&"contextual equality-saturation scaffold for M6 positioning")
        );
        assert!(scaffold.deferred_claims.contains(&"egglog Rust binding"));
        assert!(scaffold.deferred_claims.contains(&"full three-view fusion"));
    }

    #[test]
    fn accepts_selector_rewrite_only_with_specificity_and_provenance_witnesses() {
        let decision = decide_egg_rewrite(EggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: ":is(.a, .b)".to_string(),
            after: ".a,.b".to_string(),
            proof: EggRewriteProofV0::new(
                true,
                ObligationFamilyIdV0::CascadeSafetyFloor,
                true,
                "specificity tuple preserved",
            ),
        });

        assert!(decision.accepted);
        assert_eq!(decision.blocked_reason, None);
    }

    #[test]
    fn rejects_calc_rewrite_without_computed_value_witness() {
        let decision = decide_egg_rewrite(EggRewriteCandidateV0 {
            pass_id: TransformPassKind::CalcReduction.id(),
            before: "calc(1rem + 2px)".to_string(),
            after: "1rem".to_string(),
            proof: EggRewriteProofV0::new(
                false,
                ObligationFamilyIdV0::CascadeSafetyFloor,
                true,
                "candidate generated",
            ),
        });

        assert!(!decision.accepted);
        assert_eq!(
            decision.blocked_reason,
            Some("calc rewrite does not preserve computed value")
        );
    }

    #[test]
    fn rejects_shorthand_rewrite_without_computed_value_witness() {
        let decision = decide_egg_rewrite(EggRewriteCandidateV0 {
            pass_id: TransformPassKind::ShorthandCombining.id(),
            before: "(box4 0 0 0 0)".to_string(),
            after: "(box1 0)".to_string(),
            proof: EggRewriteProofV0::new(
                false,
                ObligationFamilyIdV0::CascadeSafetyFloor,
                true,
                "candidate generated",
            ),
        });

        assert!(!decision.accepted);
        assert_eq!(
            decision.blocked_reason,
            Some("shorthand rewrite does not preserve computed value")
        );
    }

    #[test]
    fn egg_rewrite_family_derivation_preserves_legacy_json_contract()
    -> Result<(), serde_json::Error> {
        for (family, expected_preserved, witness) in [
            (
                ObligationFamilyIdV0::CascadeSafetyFloor,
                false,
                "candidate generated",
            ),
            (
                ObligationFamilyIdV0::ComputedValuePreservation,
                true,
                "computed value preserved",
            ),
        ] {
            let proof = EggRewriteProofV0::new(true, family, false, witness);
            let json = serde_json::to_value(&proof)?;

            assert_eq!(
                json,
                serde_json::json!({
                    "specificityPreserved": true,
                    "computedValuePreserved": expected_preserved,
                    "provenancePreserved": false,
                    "cascadeSafeWitness": witness,
                })
            );
            assert!(json.get("obligationFamily").is_none());
            assert_eq!(proof.obligation_family(), family);
        }

        Ok(())
    }

    #[test]
    fn checked_selector_certificate_preserves_execution_bytes() -> Result<(), serde_json::Error> {
        let before = "(is (list ready ready))";
        let after = "ready";
        let token = selector_rewrite_issuance_token_v0(before, after);
        assert!(token.is_some(), "fixture certificate must issue a token");
        let Some(token) = token else {
            return Ok(());
        };
        let checked = execute_checked_egg_rewrite(CheckedEggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: before.to_owned(),
            after: after.to_owned(),
            proof: CheckedEggRewriteProofV0::new(
                EggRewriteClaimEvidenceV0::derivability_only(token.clone()),
                ObligationFamilyIdV0::CascadeSafetyFloor,
                declared_provenance_gap_v0(),
                EggRewriteClaimEvidenceV0::derivability_only(token),
            ),
        });
        let legacy = execute_egg_rewrite(EggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: before.to_owned(),
            after: after.to_owned(),
            proof: EggRewriteProofV0::new(
                true,
                ObligationFamilyIdV0::CascadeSafetyFloor,
                true,
                "duplicate :is() argument keeps specificity",
            ),
        });

        assert!(checked.accepted);
        assert_eq!(serde_json::to_vec(&checked)?, serde_json::to_vec(&legacy)?);
        Ok(())
    }

    #[test]
    fn checked_selector_rejects_token_for_different_endpoints() {
        let token = selector_rewrite_issuance_token_v0("(is ready)", "ready");
        assert!(token.is_some(), "fixture certificate must issue a token");
        let Some(token) = token else {
            return;
        };
        let decision = decide_checked_egg_rewrite(&CheckedEggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: "(is other)".to_owned(),
            after: "other".to_owned(),
            proof: CheckedEggRewriteProofV0::new(
                EggRewriteClaimEvidenceV0::derivability_only(token.clone()),
                ObligationFamilyIdV0::CascadeSafetyFloor,
                declared_provenance_gap_v0(),
                EggRewriteClaimEvidenceV0::derivability_only(token),
            ),
        });

        assert!(!decision.accepted);
        assert_eq!(
            decision.blocked_reason,
            Some("rewrite certificate token does not match candidate endpoints")
        );
    }

    #[test]
    fn checked_selector_rejects_token_issued_by_spoofed_catalog() {
        let before = RewriteTermV0::apply("selectorIs", vec![RewriteTermV0::atom("ready")]);
        let after = RewriteTermV0::atom("ready");
        let spoofed_catalog = omena_cascade_proof::RewriteRuleCatalogV0 {
            schema_version: omena_cascade_proof::REWRITE_RULE_CATALOG_SCHEMA_VERSION_V0.to_owned(),
            operators: vec![omena_cascade_proof::RewriteOperatorV0 {
                operator: "selectorIs".to_owned(),
                arity: 1,
            }],
            rules: vec![omena_cascade_proof::RewriteRuleV0 {
                rule_id: "selector-is-single-v0".to_owned(),
                before_pattern: omena_cascade_proof::RewritePatternV0::variable("anything"),
                after_pattern: omena_cascade_proof::RewritePatternV0::variable("whatever"),
                side_condition_kind:
                    omena_cascade_proof::RewriteSideConditionKindV0::NoSideCondition,
            }],
        };
        let certificate = RewriteCertificateEnvelopeV0 {
            schema_version: REWRITE_CERTIFICATE_SCHEMA_VERSION_V0.to_owned(),
            max_depth: 1,
            max_nodes: 1,
            certificate: RewriteCertificateV0::Rewrite {
                rule_id: "selector-is-single-v0".to_owned(),
                substitution: vec![
                    RewriteSubstitutionEntryV0 {
                        variable: "anything".to_owned(),
                        term: before,
                    },
                    RewriteSubstitutionEntryV0 {
                        variable: "whatever".to_owned(),
                        term: after,
                    },
                ],
                side_condition: SideConditionCertV0::NoSideCondition,
            },
        };
        let token = check_rewrite_certificate_v0(
            &RewriteTermV0::apply("selectorIs", vec![RewriteTermV0::atom("ready")]),
            &RewriteTermV0::atom("ready"),
            &spoofed_catalog,
            &certificate,
        );
        assert!(
            token.is_ok(),
            "spoof fixture must reach the consumer: {token:?}"
        );
        let Ok(token) = token else {
            return;
        };

        let decision = decide_checked_egg_rewrite(&CheckedEggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: "(is ready)".to_owned(),
            after: "ready".to_owned(),
            proof: CheckedEggRewriteProofV0::new(
                EggRewriteClaimEvidenceV0::independently_checked(token.clone()),
                ObligationFamilyIdV0::CascadeSafetyFloor,
                declared_provenance_gap_v0(),
                EggRewriteClaimEvidenceV0::independently_checked(token),
            ),
        });

        assert!(
            !decision.accepted,
            "spoofed catalog token reached admission"
        );
        assert_eq!(
            decision.blocked_reason,
            Some("rewrite certificate token does not match the trusted rule catalog")
        );
    }

    #[test]
    fn favourable_legacy_booleans_cannot_replace_checked_selector_token() {
        let decision = decide_checked_egg_rewrite(&CheckedEggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: "(is ready)".to_owned(),
            after: "ready".to_owned(),
            proof: CheckedEggRewriteProofV0::new(
                declared_specificity_gap_v0(),
                ObligationFamilyIdV0::CascadeSafetyFloor,
                declared_provenance_gap_v0(),
                declared_cascade_safety_gap_v0(
                    "legacy caller would have supplied true/true/non-empty",
                ),
            ),
        });

        assert!(!decision.accepted);
        assert_eq!(
            decision.blocked_reason,
            Some("selector rewrite requires a checker-issued derivability token for specificity")
        );
    }

    #[test]
    fn executes_selector_rewrite_through_egg_engine() {
        let execution = execute_egg_rewrite(EggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: "(is buttonPrimary)".to_string(),
            after: "buttonPrimary".to_string(),
            proof: EggRewriteProofV0::new(
                true,
                ObligationFamilyIdV0::CascadeSafetyFloor,
                true,
                "single :is() argument keeps specificity",
            ),
        });

        assert!(execution.accepted);
        assert_eq!(execution.product, "omena-transform-egg.execution");
        assert_eq!(execution.engine, "egg");
        assert_eq!(execution.after, "buttonPrimary");
        assert_eq!(execution.iteration_limit, 8);
        assert!(execution.iteration_count > 0);
        assert!(execution.eclass_count > 0);
        assert!(execution.enode_count > 0);
    }

    #[test]
    fn executes_selector_dedup_rewrites_through_egg_engine() {
        let is_execution = execute_egg_rewrite(EggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: "(is (list ready ready))".to_string(),
            after: "ready".to_string(),
            proof: EggRewriteProofV0::new(
                true,
                ObligationFamilyIdV0::CascadeSafetyFloor,
                true,
                "duplicate :is() argument keeps specificity",
            ),
        });
        let where_execution = execute_egg_rewrite(EggRewriteCandidateV0 {
            pass_id: TransformPassKind::SelectorIsWhereCompression.id(),
            before: "(where (list ready ready))".to_string(),
            after: "(where ready)".to_string(),
            proof: EggRewriteProofV0::new(
                true,
                ObligationFamilyIdV0::CascadeSafetyFloor,
                true,
                "duplicate :where() argument keeps zero specificity",
            ),
        });

        assert!(is_execution.accepted);
        assert_eq!(is_execution.after, "ready");
        assert!(where_execution.accepted);
        assert_eq!(where_execution.after, "(where ready)");
    }

    #[test]
    fn executes_calc_rewrite_through_egg_engine() {
        let execution = execute_egg_rewrite(EggRewriteCandidateV0 {
            pass_id: TransformPassKind::CalcReduction.id(),
            before: "(calc (+ width 0))".to_string(),
            after: "width".to_string(),
            proof: EggRewriteProofV0::new(
                false,
                ObligationFamilyIdV0::ComputedValuePreservation,
                true,
                "additive identity preserves computed value",
            ),
        });

        assert!(execution.accepted);
        assert_eq!(execution.after, "width");
        assert!(execution.after_matches_candidate);
    }

    #[test]
    fn executes_extended_calc_identity_rewrites_through_egg_engine() {
        for (before, after) in [
            ("(calc (- width 0))", "width"),
            ("(calc (/ width 1))", "width"),
            ("(calc (* width 0))", "0"),
            ("(calc (- width width))", "0"),
        ] {
            let execution = execute_egg_rewrite(EggRewriteCandidateV0 {
                pass_id: TransformPassKind::CalcReduction.id(),
                before: before.to_string(),
                after: after.to_string(),
                proof: EggRewriteProofV0::new(
                    false,
                    ObligationFamilyIdV0::ComputedValuePreservation,
                    true,
                    "calc algebra identity preserves computed value",
                ),
            });

            assert!(execution.accepted, "{before} -> {after}");
            assert_eq!(execution.after, after);
        }
    }

    #[test]
    fn executes_same_unit_calc_const_folding_through_egg_engine() {
        for (before, after) in [
            ("(calc (+ (unit 1 px) (unit 2 px)))", "(unit 3 px)"),
            ("(calc (- (unit 10 rem) (unit 2 rem)))", "(unit 8 rem)"),
            ("(calc (+ 1 2))", "3"),
        ] {
            let execution = execute_egg_rewrite(EggRewriteCandidateV0 {
                pass_id: TransformPassKind::CalcReduction.id(),
                before: before.to_string(),
                after: after.to_string(),
                proof: EggRewriteProofV0::new(
                    false,
                    ObligationFamilyIdV0::ComputedValuePreservation,
                    true,
                    "same-unit calc arithmetic preserves computed value",
                ),
            });

            assert!(execution.accepted, "{before} -> {after}");
            assert_eq!(execution.after, after);
        }
    }

    #[test]
    fn executes_box_shorthand_rewrites_through_egg_engine() {
        for (before, after) in [
            ("(box4 0 0 0 0)", "(box1 0)"),
            ("(box4 1 2 1 2)", "(box2 1 2)"),
            ("(box4 1 2 3 2)", "(box3 1 2 3)"),
        ] {
            let execution = execute_egg_rewrite(EggRewriteCandidateV0 {
                pass_id: TransformPassKind::ShorthandCombining.id(),
                before: before.to_string(),
                after: after.to_string(),
                proof: EggRewriteProofV0::new(
                    false,
                    ObligationFamilyIdV0::ComputedValuePreservation,
                    true,
                    "box shorthand expansion preserves computed value",
                ),
            });

            assert!(execution.accepted, "{before} -> {after}");
            assert_eq!(execution.after, after);
        }
    }

    #[test]
    fn exposes_shorthand_rewrite_rules_for_managed_pass() {
        let rules = rewrite_rules_for_pass::<()>(TransformPassKind::ShorthandCombining.id());

        assert!(rules.is_some_and(|rules| rules.len() == 3));
    }

    #[test]
    fn executes_css_source_witnesses_through_egg_engine() {
        let source = ".a:is(.ready) { width: calc(1px + 2px); } .b:is(.x, .x) { color: red; } .c:where(.y, .y) { color: blue; }";
        let transformed =
            ".a.ready { width: 3px; } .b.x { color: red; } .c:where(.y) { color: blue; }";
        let plan = plan_egg_rewrite_passes_for_source(source);
        let witnesses = execute_egg_rewrite_witnesses_for_css_source(
            source,
            StyleDialect::Css,
            transformed,
            &plan.planned_pass_ids,
        );

        assert_eq!(witnesses.len(), 4);
        assert!(witnesses.iter().all(|witness| witness.execution.accepted));
        assert!(
            witnesses
                .iter()
                .any(|witness| witness.pass_id == "selector-is-where-compression")
        );
        assert!(
            witnesses
                .iter()
                .any(|witness| witness.pass_id == "calc-reduction")
        );
        assert!(witnesses.iter().any(|witness| {
            witness.source_kind == "selectorIsDedup" && witness.css_after == ".x"
        }));
        assert!(witnesses.iter().any(|witness| {
            witness.source_kind == "selectorWhereDedup" && witness.css_after == ":where(.y)"
        }));
        assert!(witnesses.iter().any(|witness| {
            witness.source_kind == "calcSameUnitAdd"
                && witness.css_after == "3px"
                && witness.execution.after == "(unit 3 px)"
        }));
    }

    #[test]
    fn executes_stale_prefix_removal_source_witness_through_egg_engine() {
        let source = ".a { -webkit-user-select: none; user-select: none; }";
        let transformed = ".a {  user-select: none; }";
        let witnesses = execute_egg_rewrite_witnesses_for_css_source(
            source,
            StyleDialect::Css,
            transformed,
            &[TransformPassKind::StalePrefixRemoval.id()],
        );

        assert_eq!(witnesses.len(), 1);
        let witness = &witnesses[0];
        assert_eq!(witness.pass_id, "stale-prefix-removal");
        assert_eq!(witness.source_kind, "stalePrefixExactPeer");
        assert_eq!(witness.css_before, "-webkit-user-select: none;");
        assert_eq!(witness.css_after, "user-select: none;");
        assert!(witness.execution.accepted);
        assert_eq!(witness.execution.engine, "egg");
        assert_eq!(witness.execution.after, witness.execution.expected_after);
    }

    #[test]
    fn mdl_default_ast_size_matches_100_fixture_differential_corpus() {
        let selector_cases = (0..50).map(|index| {
            (
                TransformPassKind::SelectorIsWhereCompression.id(),
                format!("(is token{index})"),
                format!("token{index}"),
                true,
                false,
                "single :is() argument keeps specificity",
            )
        });
        let calc_cases = (0..50).map(|index| {
            let left = index + 1;
            let right = 50 - index;
            (
                TransformPassKind::CalcReduction.id(),
                format!("(calc (+ (unit {left} px) (unit {right} px)))"),
                format!("(unit {} px)", left + right),
                false,
                true,
                "same-unit calc arithmetic preserves computed value",
            )
        });
        let cases = selector_cases.chain(calc_cases).collect::<Vec<_>>();

        assert_eq!(cases.len(), 100);
        for (
            pass_id,
            before,
            expected_after,
            specificity_preserved,
            computed_value_preserved,
            witness,
        ) in cases
        {
            let execution = execute_egg_rewrite(EggRewriteCandidateV0 {
                pass_id,
                before: before.clone(),
                after: expected_after.clone(),
                proof: EggRewriteProofV0::new(
                    specificity_preserved,
                    ObligationFamilyIdV0::from_computed_value_preservation(
                        computed_value_preserved,
                    ),
                    true,
                    witness,
                ),
            });

            assert!(execution.accepted, "{before} -> {expected_after}");
            assert_eq!(execution.after, expected_after);
            assert!(execution.after_matches_candidate);
            assert_eq!(execution.mdl_bits, None);
            assert_eq!(execution.mdl_unit, None);
        }
    }
}
