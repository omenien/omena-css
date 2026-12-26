use oxc_ast::ast::{
    ArrayExpressionElement, ArrowFunctionExpression, AssignmentOperator, AssignmentTarget,
    BinaryOperator, BindingIdentifier, BindingPattern, CallExpression, Declaration, Expression,
    ForStatementInit, ForStatementLeft, FormalParameters, FunctionBody, IdentifierReference,
    LogicalExpression, ObjectPropertyKind, Program, SimpleAssignmentTarget, Statement,
    VariableDeclaration,
};
use oxc_ast_visit::Visit;
use oxc_semantic::{Scoping, SymbolId};
use oxc_span::{GetSpan, Span};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

use engine_input_producers::{
    StringTypeFactsV2, TypeFactControlFlowBlockV2, TypeFactControlFlowGraphV2,
};
use omena_abstract_value::{
    ClassBoundaryEffectV0, DomClassTokenizationV0, OrderedTokenWordV0,
    external_string_type_facts_from_abstract_class_value, prefix_suffix_class_value,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceControlFlowGraphCaptureV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub binding: SourceFlowBindingRefV0,
    pub variable_name: String,
    pub reference_byte_offset: usize,
    pub snapshot: SourceFlowBlockGraphSnapshotV0,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFlowBindingRefV0 {
    pub symbol_ordinal: usize,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFlowBlockGraphSnapshotV0 {
    pub entry_block_id: String,
    pub blocks: Vec<SourceFlowBlockSnapshotV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFlowBlockSnapshotV0 {
    pub id: String,
    pub kind: &'static str,
    pub transfer_kind: &'static str,
    pub successor_block_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding: Option<SourceFlowBindingRefV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_ordinal: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expression_kind: Option<&'static str>,
    pub boundary_effect: ClassBoundaryEffectV0,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordered_word: Option<OrderedTokenWordV0>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<StringTypeFactsV2>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceClassSiteExpressionValueV0 {
    pub facts: Option<StringTypeFactsV2>,
    pub boundary_effect: ClassBoundaryEffectV0,
    pub ordered_word: Option<OrderedTokenWordV0>,
}

mod graph;
mod lower;
use lower::{
    Observation, SourceFlowLoweringContext, build_flow_nodes_inner, collect_expression_effects,
};

#[derive(Clone)]
struct SwitchArm<'a> {
    test: Option<Vec<SourceFlowNode<'a>>>,
    body: Vec<SourceFlowNode<'a>>,
}

#[derive(Clone)]
enum SourceFlowNode<'a> {
    Assignment {
        binding: Option<SourceFlowBindingRefV0>,
        expression: Option<&'a Expression<'a>>,
    },
    CompoundAppend {
        binding: Option<SourceFlowBindingRefV0>,
        rhs: &'a Expression<'a>,
        prior: Span,
    },
    OpaqueEffect {
        binding: Option<SourceFlowBindingRefV0>,
        reason: &'static str,
    },
    Branch {
        then_nodes: Vec<SourceFlowNode<'a>>,
        else_nodes: Vec<SourceFlowNode<'a>>,
    },
    Try {
        try_nodes: Vec<SourceFlowNode<'a>>,
        catch_nodes: Option<Vec<SourceFlowNode<'a>>>,
        finally_nodes: Vec<SourceFlowNode<'a>>,
    },
    Label {
        target: usize,
        body: Vec<SourceFlowNode<'a>>,
    },
    Jump {
        target: usize,
        is_continue: bool,
    },
    Loop {
        labels: Vec<usize>,
        body_nodes: Vec<SourceFlowNode<'a>>,
        test: Vec<SourceFlowNode<'a>>,
        update: Vec<SourceFlowNode<'a>>,
        post_test: bool,
        close: Vec<SourceFlowNode<'a>>,
    },
    Observe,
    Read {
        binding: SourceFlowBindingRefV0,
        span: Span,
    },
    Switch(Vec<SwitchArm<'a>>),
    CallScope {
        slot: u32,
        body: Vec<SourceFlowNode<'a>>,
    },
    Recursive {
        slot: u32,
        facts: Option<StringTypeFactsV2>,
    },
    Continue,
    Break,
    Throw,
    Return(Option<&'a Expression<'a>>),
}

#[derive(Clone, Copy)]
enum LocalCalleeBody<'a> {
    Block(&'a FunctionBody<'a>),
    Arrow(&'a ArrowFunctionExpression<'a>),
}

const MAX_LOCAL_CALLEE_SUMMARY_DEPTH: usize = 8;
const DEFAULT_ROUNDS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFlowResolutionV0 {
    pub capture: SourceControlFlowGraphCaptureV0,
    pub facts: Option<StringTypeFactsV2>,
    pub top_cause: Option<&'static str>,
}

#[derive(Clone, Copy)]
pub(crate) struct Demand {
    pub(crate) rounds: usize,
    pub(crate) depth: usize,
    pub(crate) capture: bool,
}
impl Demand {
    const VALUE: Self = Self {
        rounds: DEFAULT_ROUNDS,
        depth: MAX_LOCAL_CALLEE_SUMMARY_DEPTH,
        capture: false,
    };
}

/// Resolve a value at the read without allocating a serialized block graph.
pub fn resolve_source_value_v0(
    path: &str,
    source: &str,
    language: Option<&str>,
    name: &str,
    at: usize,
) -> Option<(Option<StringTypeFactsV2>, Option<&'static str>)> {
    let value = crate::source_syntax::summarize_source_control_flow_graph_with_semantic(
        path,
        source,
        language,
        name,
        at,
        Demand::VALUE,
    )?;
    Some((value.facts, value.top_cause))
}

/// Resolve a symbol at its actual evaluation point. Resource bounds may only
/// reduce precision. A budget exhaustion never supplies a partial finite set.
pub fn resolve_source_flow_with_budget_v0(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    variable_name: &str,
    reference_byte_offset: usize,
    rounds: usize,
    depth: usize,
) -> Option<SourceFlowResolutionV0> {
    crate::source_syntax::summarize_source_control_flow_graph_with_semantic(
        source_path,
        source,
        source_language,
        variable_name,
        reference_byte_offset,
        Demand {
            rounds: rounds.min(DEFAULT_ROUNDS),
            depth: depth.min(MAX_LOCAL_CALLEE_SUMMARY_DEPTH),
            capture: true,
        },
    )
}

pub fn summarize_omena_bridge_source_control_flow_graph_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    variable_name: &str,
    reference_byte_offset: usize,
) -> Option<SourceControlFlowGraphCaptureV0> {
    resolve_source_flow_with_budget_v0(
        source_path,
        source,
        source_language,
        variable_name,
        reference_byte_offset,
        DEFAULT_ROUNDS,
        MAX_LOCAL_CALLEE_SUMMARY_DEPTH,
    )
    .filter(|r| !r.capture.snapshot.blocks.is_empty())
    .map(|r| r.capture)
}

/// Test-only inspection of the actual typed lowering and solver. No capture
/// cache or observer is installed on the production path.
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub fn inspect_source_lowering_v0(
    source: &str,
    name: &str,
    offset: usize,
    depth: usize,
) -> Option<serde_json::Value> {
    let allocator = oxc_allocator::Allocator::default();
    let parsed = oxc_parser::Parser::new(&allocator, source, oxc_span::SourceType::tsx()).parse();
    if parsed.fatal_error || !parsed.diagnostics.is_empty() {
        return None;
    }
    let semantic = oxc_semantic::SemanticBuilder::new()
        .build(&parsed.program)
        .semantic;
    let scoping = semantic.scoping();
    let binding = reference_binding_for_offset(&parsed.program, scoping, name, offset)?;
    let report = lower::Observer::default();
    let (ctx, nodes) = lower::lower_inner(
        &parsed.program,
        scoping,
        Observation::Identifier(offset),
        depth.min(MAX_LOCAL_CALLEE_SUMMARY_DEPTH),
        Some(&report),
    );
    let out = graph::solve(
        &ctx,
        &nodes,
        graph::Target::Binding(binding.symbol_ordinal),
        DEFAULT_ROUNDS,
    );
    Some(serde_json::json!({"binding":binding,"trace":report,"facts":out.facts,"cause":out.cause}))
}

pub(crate) fn summarize_source_control_flow_graph_from_program<'a>(
    program: &'a Program<'a>,
    scoping: &'a Scoping,
    variable_name: &str,
    reference_byte_offset: usize,
    demand: Demand,
) -> Option<SourceFlowResolutionV0> {
    if variable_name.contains('.') {
        return None;
    }

    let reference_binding =
        reference_binding_for_offset(program, scoping, variable_name, reference_byte_offset)?;

    let (ctx, nodes) = lower::lower(
        program,
        scoping,
        Observation::Identifier(reference_byte_offset),
        demand.depth,
    );
    let mut result = graph::solve(
        &ctx,
        &nodes,
        if demand.capture {
            graph::Target::Binding(reference_binding.symbol_ordinal)
        } else {
            graph::Target::Value(reference_binding.symbol_ordinal)
        },
        demand.rounds,
    );
    // A V2 wire graph represents a single observation. Preserve its target
    // through projection, even when the last write was to another symbol.
    if let Some(exit) = result.snapshot.blocks.last_mut() {
        exit.symbol_ordinal = Some(reference_binding.symbol_ordinal);
    }
    Some(SourceFlowResolutionV0 {
        capture: SourceControlFlowGraphCaptureV0 {
            schema_version: "0",
            product: "omena-bridge.source-control-flow-graph",
            variable_name: reference_binding.name.clone(),
            binding: reference_binding,
            reference_byte_offset,
            snapshot: result.snapshot,
        },
        facts: result.facts,
        top_cause: result.cause,
    })
}

/// This view is deliberately read-only. It cannot stand in for a complete
/// source census or redirect a string edit to the observed identifier.
pub(crate) fn read_class_keys<'a>(
    program: &'a Program<'a>,
    scoping: &'a Scoping,
    id: &IdentifierReference<'a>,
) -> Option<Vec<String>> {
    let ordinal = binding_ref_from_reference(scoping, id)?.symbol_ordinal;
    let (ctx, nodes) = lower::lower(
        program,
        scoping,
        Observation::Identifier(id.span.start as usize),
        MAX_LOCAL_CALLEE_SUMMARY_DEPTH,
    );
    let result = graph::solve(&ctx, &nodes, graph::Target::Usage(ordinal), DEFAULT_ROUNDS);
    finite_values_for_type_facts(result.facts.as_ref()?)
}

pub(crate) fn summarize_source_class_site_expression_value_from_program<'a>(
    program: &'a Program<'a>,
    scoping: &'a Scoping,
    expression: &'a Expression<'a>,
) -> SourceClassSiteExpressionValueV0 {
    let (ctx, nodes) = lower::lower(
        program,
        scoping,
        Observation::Expression(expression.span()),
        MAX_LOCAL_CALLEE_SUMMARY_DEPTH,
    );
    let facts = graph::solve(
        &ctx,
        &nodes,
        graph::Target::Expression(expression),
        DEFAULT_ROUNDS,
    )
    .facts;
    SourceClassSiteExpressionValueV0 {
        ordered_word: facts.as_ref().and_then(ordered_word_for_type_facts),
        boundary_effect: class_boundary_effect_for_expression(expression, &ctx),
        facts,
    }
}

pub(crate) fn summarize_source_class_site_literal_value(
    value: &str,
) -> SourceClassSiteExpressionValueV0 {
    let facts = exact_type_facts(value);
    SourceClassSiteExpressionValueV0 {
        ordered_word: ordered_word_for_type_facts(&facts),
        boundary_effect: ClassBoundaryEffectV0::UnknownBoundary,
        facts: Some(facts),
    }
}

pub fn summarize_omena_bridge_source_type_fact_control_flow_graph_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    variable_name: &str,
    reference_byte_offset: usize,
) -> Option<TypeFactControlFlowGraphV2> {
    summarize_omena_bridge_source_control_flow_graph_for_source_language(
        source_path,
        source,
        source_language,
        variable_name,
        reference_byte_offset,
    )
    .map(|capture| source_type_fact_control_flow_graph_from_snapshot(&capture.snapshot))
}

pub fn source_type_fact_control_flow_graph_from_snapshot(
    snapshot: &SourceFlowBlockGraphSnapshotV0,
) -> TypeFactControlFlowGraphV2 {
    TypeFactControlFlowGraphV2 {
        entry_block_id: snapshot.entry_block_id.clone(),
        blocks: snapshot
            .blocks
            .iter()
            .map(source_type_fact_control_flow_block_from_snapshot)
            .collect(),
    }
}

fn source_type_fact_control_flow_block_from_snapshot(
    block: &SourceFlowBlockSnapshotV0,
) -> TypeFactControlFlowBlockV2 {
    TypeFactControlFlowBlockV2 {
        id: block.id.clone(),
        kind: block.kind.to_string(),
        transfer_kind: block.transfer_kind.to_string(),
        successor_block_ids: block.successor_block_ids.clone(),
        symbol_ordinal: block.symbol_ordinal,
        variable_name: block.variable_name.clone(),
        expression_kind: block.expression_kind.map(str::to_string),
        boundary_effect: boundary_effect_wire_value(block.boundary_effect).to_string(),
        facts: block.facts.clone(),
    }
}

fn opaque_effects_for_for_left<'a>(
    left: &'a ForStatementLeft<'a>,
    ctx: &SourceFlowLoweringContext<'a>,
    active: &BTreeSet<usize>,
    depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    if let ForStatementLeft::VariableDeclaration(decl) = left {
        decl.declarations
            .iter()
            .flat_map(|d| {
                collect_opaque_binding_pattern_effects(
                    &d.id,
                    "forInOfIteration",
                    ctx,
                    active,
                    depth,
                )
            })
            .collect()
    } else {
        left.as_assignment_target()
            .map(|t| lower::indirect_assignment(t, ctx, "forInOfIteration"))
            .unwrap_or_default()
    }
}

fn assignment_nodes_for_statement<'a>(
    statement: &'a Statement<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    match statement {
        Statement::VariableDeclaration(declaration) => assignment_nodes_for_variable_declaration(
            declaration,
            lowering_ctx,
            active_callees,
            callee_depth,
        ),
        Statement::ExportDeclaration(export) => match &export.declaration {
            Declaration::VariableDeclaration(declaration) => {
                assignment_nodes_for_variable_declaration(
                    declaration,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                )
            }
            _ => Vec::new(),
        },
        Statement::ExpressionStatement(statement) => collect_expression_effects(
            &statement.expression,
            lowering_ctx,
            active_callees,
            callee_depth,
        ),
        Statement::BlockStatement(block) => {
            build_flow_nodes_inner(&block.body, lowering_ctx, active_callees, callee_depth)
        }
        _ => Vec::new(),
    }
}

fn assignment_nodes_for_variable_declaration<'a>(
    declaration: &'a VariableDeclaration<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut nodes = Vec::new();
    for declarator in &declaration.declarations {
        if let Some(init) = &declarator.init {
            nodes.extend(collect_expression_effects(
                init,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        if let Some(identifier) = binding_pattern_identifier(&declarator.id) {
            nodes.push(SourceFlowNode::Assignment {
                binding: binding_ref_from_binding_identifier(identifier),
                expression: declarator.init.as_ref(),
            });
        } else {
            let plain = declarator
                .init
                .as_ref()
                .is_some_and(|e| match transparent_expression(e) {
                    Expression::ArrayExpression(a) => !a
                        .elements
                        .iter()
                        .any(|v| matches!(v, ArrayExpressionElement::SpreadElement(_))),
                    Expression::ObjectExpression(o) => o.properties.iter().all(plain_data_property),
                    _ => false,
                });
            if !plain {
                nodes.extend(closure_mutated_opaque_effects(
                    lowering_ctx,
                    "destructuringReentry",
                ));
            }
            nodes.extend(collect_destructuring_binding_nodes(
                &declarator.id,
                declarator.init.as_ref(),
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
    }
    nodes
}

fn plain_data_property(prop: &ObjectPropertyKind<'_>) -> bool {
    matches!(prop,ObjectPropertyKind::ObjectProperty(p) if !p.key.is_computed() && p.key.literal_name().is_some_and(|key|key!="__proto__"))
}

fn collect_destructuring_binding_nodes<'a>(
    pattern: &'a BindingPattern<'a>,
    rhs: Option<&'a Expression<'a>>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut out = Vec::new();
    match pattern {
        BindingPattern::BindingIdentifier(identifier) => {
            out.push(SourceFlowNode::Assignment {
                binding: binding_ref_from_binding_identifier(identifier),
                expression: rhs,
            });
        }
        BindingPattern::ArrayPattern(array_pattern) => {
            let rhs_array = rhs.and_then(|expr| match transparent_expression(expr) {
                Expression::ArrayExpression(arr)
                    if arr
                        .elements
                        .iter()
                        .all(|el| !matches!(el, ArrayExpressionElement::SpreadElement(_))) =>
                {
                    Some(arr)
                }
                _ => None,
            });
            let mut rhs_iter = rhs_array.map(|arr| arr.elements.iter());
            for element in &array_pattern.elements {
                let element_rhs = rhs_iter
                    .as_mut()
                    .and_then(Iterator::next)
                    .and_then(|el| el.as_expression());
                let Some(element) = element.as_binding_pattern() else {
                    continue;
                };
                if element_rhs.is_some() {
                    out.extend(collect_destructuring_binding_nodes(
                        element,
                        element_rhs,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                } else {
                    out.extend(collect_opaque_binding_pattern_effects(
                        element,
                        "destructuringBinding",
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                }
            }
            if let Some(rest) = &array_pattern.rest {
                out.extend(collect_opaque_binding_pattern_effects(
                    &rest.argument,
                    "destructuringBinding",
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
        }
        BindingPattern::ObjectPattern(object_pattern) => {
            let rhs_object = rhs.and_then(|expr| match transparent_expression(expr) {
                Expression::ObjectExpression(obj)
                    if obj.properties.iter().all(plain_data_property) =>
                {
                    Some(obj)
                }
                _ => None,
            });
            for prop in &object_pattern.properties {
                if prop.key.is_computed()
                    && let Some(key) = prop.key.as_expression()
                {
                    out.extend(collect_expression_effects(
                        key,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                    out.extend(closure_mutated_opaque_effects(
                        lowering_ctx,
                        "computedKeyReentry",
                    ));
                }
                let prop_rhs = prop.key.literal_name().and_then(|name| {
                    rhs_object.and_then(|obj| {
                        obj.properties.iter().rev().find_map(|entry| {
                            if let ObjectPropertyKind::ObjectProperty(p) = entry
                                && p.key.literal_name().as_ref() == Some(&name)
                            {
                                Some(&p.value)
                            } else {
                                None
                            }
                        })
                    })
                });
                if prop_rhs.is_some() {
                    out.extend(collect_destructuring_binding_nodes(
                        &prop.value,
                        prop_rhs,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                } else {
                    out.extend(collect_opaque_binding_pattern_effects(
                        &prop.value,
                        "destructuringBinding",
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                }
            }
            if let Some(rest) = &object_pattern.rest {
                out.extend(collect_opaque_binding_pattern_effects(
                    &rest.argument,
                    "destructuringBinding",
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
        }
        BindingPattern::AssignmentPattern(pattern) => {
            let mut fallback = collect_expression_effects(
                &pattern.right,
                lowering_ctx,
                active_callees,
                callee_depth,
            );
            fallback.extend(collect_destructuring_binding_nodes(
                &pattern.left,
                Some(&pattern.right),
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            let present = collect_destructuring_binding_nodes(
                &pattern.left,
                rhs,
                lowering_ctx,
                active_callees,
                callee_depth,
            );
            if rhs.is_some_and(|expr| static_string_value(expr).is_some()) {
                out.extend(present);
            } else {
                out.push(SourceFlowNode::Branch {
                    then_nodes: present,
                    else_nodes: fallback,
                });
            }
        }
    }
    out
}

fn collect_opaque_binding_pattern_effects<'a>(
    pattern: &'a BindingPattern<'a>,
    reason: &'static str,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut out = Vec::new();
    match pattern {
        BindingPattern::BindingIdentifier(identifier) => {
            out.push(SourceFlowNode::OpaqueEffect {
                binding: binding_ref_from_binding_identifier(identifier),
                reason,
            });
        }
        BindingPattern::ArrayPattern(array_pattern) => {
            for element in array_pattern
                .elements
                .iter()
                .filter_map(|element| element.as_binding_pattern())
            {
                out.extend(collect_opaque_binding_pattern_effects(
                    element,
                    reason,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
            if let Some(rest) = &array_pattern.rest {
                out.extend(collect_opaque_binding_pattern_effects(
                    &rest.argument,
                    reason,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
        }
        BindingPattern::ObjectPattern(object_pattern) => {
            for prop in &object_pattern.properties {
                if prop.key.is_computed()
                    && let Some(key) = prop.key.as_expression()
                {
                    out.extend(collect_expression_effects(
                        key,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                    out.extend(closure_mutated_opaque_effects(
                        lowering_ctx,
                        "computedKeyReentry",
                    ));
                }
                out.extend(collect_opaque_binding_pattern_effects(
                    &prop.value,
                    reason,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
            if let Some(rest) = &object_pattern.rest {
                out.extend(collect_opaque_binding_pattern_effects(
                    &rest.argument,
                    reason,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
        }
        BindingPattern::AssignmentPattern(pattern) => {
            let effects = collect_expression_effects(
                &pattern.right,
                lowering_ctx,
                active_callees,
                callee_depth,
            );
            out.push(SourceFlowNode::Branch {
                then_nodes: effects,
                else_nodes: vec![],
            });
            out.extend(collect_opaque_binding_pattern_effects(
                &pattern.left,
                reason,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
    }
    out
}

fn expression_children<'a>(
    expression: &'a Expression<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut out = Vec::new();
    match expression {
        Expression::ParenthesizedExpression(expr) => {
            out.extend(collect_expression_effects(
                &expr.expression,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::TSAsExpression(expr) => {
            out.extend(collect_expression_effects(
                &expr.expression,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::TSSatisfiesExpression(expr) => {
            out.extend(collect_expression_effects(
                &expr.expression,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::TSTypeAssertion(expr) => {
            out.extend(collect_expression_effects(
                &expr.expression,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::TSNonNullExpression(expr) => {
            out.extend(collect_expression_effects(
                &expr.expression,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::TSInstantiationExpression(expr) => {
            out.extend(collect_expression_effects(
                &expr.expression,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::UpdateExpression(update) => {
            if let SimpleAssignmentTarget::AssignmentTargetIdentifier(identifier) = &update.argument
            {
                out.push(SourceFlowNode::OpaqueEffect {
                    binding: binding_ref_from_reference(lowering_ctx.scoping, identifier),
                    reason: "compoundOrUpdateAssignment",
                });
            }
        }
        Expression::LogicalExpression(logical) => {
            out.extend(collect_expression_effects(
                &logical.left,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            let right_effects = collect_expression_effects(
                &logical.right,
                lowering_ctx,
                active_callees,
                callee_depth,
            );
            if !right_effects.is_empty() {
                out.push(SourceFlowNode::Branch {
                    then_nodes: right_effects,
                    else_nodes: Vec::new(),
                });
            }
        }
        Expression::ConditionalExpression(conditional) => {
            out.extend(collect_expression_effects(
                &conditional.test,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            let then_nodes = collect_expression_effects(
                &conditional.consequent,
                lowering_ctx,
                active_callees,
                callee_depth,
            );
            let else_nodes = collect_expression_effects(
                &conditional.alternate,
                lowering_ctx,
                active_callees,
                callee_depth,
            );
            if !then_nodes.is_empty() || !else_nodes.is_empty() {
                out.push(SourceFlowNode::Branch {
                    then_nodes,
                    else_nodes,
                });
            }
        }
        Expression::SequenceExpression(sequence) => {
            for expr in &sequence.expressions {
                out.extend(collect_expression_effects(
                    expr,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
        }
        Expression::BinaryExpression(binary) => {
            out.extend(collect_expression_effects(
                &binary.left,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            out.extend(collect_expression_effects(
                &binary.right,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            if !matches!(
                binary.operator,
                BinaryOperator::StrictEquality | BinaryOperator::StrictInequality
            ) {
                out.extend(closure_mutated_opaque_effects(
                    lowering_ctx,
                    "coercionReentry",
                ));
            }
        }
        Expression::UnaryExpression(unary) => {
            out.extend(collect_expression_effects(
                &unary.argument,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            use oxc_ast::ast::UnaryOperator;
            if matches!(
                unary.operator,
                UnaryOperator::BitwiseNot
                    | UnaryOperator::UnaryNegation
                    | UnaryOperator::UnaryPlus
                    | UnaryOperator::Delete
            ) {
                out.extend(closure_mutated_opaque_effects(
                    lowering_ctx,
                    "coercionReentry",
                ));
            }
        }
        Expression::TemplateLiteral(template) => {
            for expr in &template.expressions {
                out.extend(collect_expression_effects(
                    expr,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
                out.extend(closure_mutated_opaque_effects(
                    lowering_ctx,
                    "coercionReentry",
                ));
            }
        }
        Expression::ArrayExpression(array) => {
            for element in &array.elements {
                match element {
                    ArrayExpressionElement::SpreadElement(spread) => {
                        out.extend(collect_expression_effects(
                            &spread.argument,
                            lowering_ctx,
                            active_callees,
                            callee_depth,
                        ));
                        out.extend(closure_mutated_opaque_effects(
                            lowering_ctx,
                            "spreadReentry",
                        ));
                    }
                    ArrayExpressionElement::Elision(_) => {}
                    _ => {
                        if let Some(expr) = element.as_expression() {
                            out.extend(collect_expression_effects(
                                expr,
                                lowering_ctx,
                                active_callees,
                                callee_depth,
                            ));
                        }
                    }
                }
            }
        }
        Expression::ObjectExpression(object) => {
            for prop in &object.properties {
                // Computed names run when the object is built. Method bodies run
                // only on invocation and are handled by the closure scan.
                if let Some(key) = prop.key().and_then(|key| key.as_expression()) {
                    out.extend(collect_expression_effects(
                        key,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                    out.extend(closure_mutated_opaque_effects(
                        lowering_ctx,
                        "computedKeyReentry",
                    ));
                }
                match prop {
                    ObjectPropertyKind::MethodProperty(_) => {}
                    ObjectPropertyKind::ObjectProperty(property) => {
                        out.extend(collect_expression_effects(
                            &property.value,
                            lowering_ctx,
                            active_callees,
                            callee_depth,
                        ));
                    }
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        out.extend(collect_expression_effects(
                            &spread.argument,
                            lowering_ctx,
                            active_callees,
                            callee_depth,
                        ));
                        out.extend(closure_mutated_opaque_effects(
                            lowering_ctx,
                            "spreadReentry",
                        ));
                    }
                }
            }
        }
        Expression::CallExpression(call) => {
            out.extend(collect_call_effects(
                call,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::NewExpression(new_expr) => {
            out.extend(collect_expression_effects(
                &new_expr.callee,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            for arg in &new_expr.arguments {
                if let Some(expr) = argument_expression(arg) {
                    out.extend(collect_expression_effects(
                        expr,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                }
                if matches!(arg, oxc_ast::ast::Argument::SpreadElement(_)) {
                    out.extend(closure_mutated_opaque_effects(
                        lowering_ctx,
                        "spreadReentry",
                    ));
                }
            }
            out.extend(closure_mutated_opaque_effects(
                lowering_ctx,
                "escapedClosureMutation",
            ));
        }
        Expression::AwaitExpression(await_expr) => {
            out.extend(collect_expression_effects(
                &await_expr.argument,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            out.extend(closure_mutated_opaque_effects(
                lowering_ctx,
                "asyncSuspensionReentry",
            ));
        }
        Expression::YieldExpression(yield_expr) => {
            if let Some(arg) = &yield_expr.argument {
                out.extend(collect_expression_effects(
                    arg,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
            out.extend(closure_mutated_opaque_effects(
                lowering_ctx,
                "asyncSuspensionReentry",
            ));
        }
        Expression::ImportExpression(import_expr) => {
            out.extend(collect_expression_effects(
                &import_expr.source,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            if let Some(options) = &import_expr.options {
                out.extend(collect_expression_effects(
                    options,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
            }
            // ToString(source) and Get(options, "with") can re-enter JS.
            out.extend(closure_mutated_opaque_effects(
                lowering_ctx,
                "dynamicImportReentry",
            ));
        }
        Expression::StaticMemberExpression(member) => {
            out.extend(collect_expression_effects(
                &member.object,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::ComputedMemberExpression(member) => {
            out.extend(collect_expression_effects(
                &member.object,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            out.extend(collect_expression_effects(
                &member.expression,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        _ => {}
    }
    out
}

fn collect_call_effects<'a>(
    call: &'a CallExpression<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut out =
        collect_expression_effects(&call.callee, lowering_ctx, active_callees, callee_depth);
    out.extend(invocation_effects(
        call,
        lowering_ctx,
        active_callees,
        callee_depth,
    ));
    out
}

// The callee precedes the optional short circuit. Arguments and invocation
// happen only on the non-null path.
fn invocation_effects<'a>(
    call: &'a CallExpression<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut out = vec![];
    for arg in &call.arguments {
        if let Some(expr) = argument_expression(arg) {
            out.extend(collect_expression_effects(
                expr,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        if matches!(arg, oxc_ast::ast::Argument::SpreadElement(_)) {
            out.extend(closure_mutated_opaque_effects(
                lowering_ctx,
                "spreadReentry",
            ));
        }
    }

    let callee_expr = transparent_expression(&call.callee);
    if let Expression::Identifier(callee_ident) = callee_expr {
        if callee_ident.name.as_str() == "eval" {
            out.push(SourceFlowNode::OpaqueEffect {
                binding: None,
                reason: "directEval",
            });
            return out;
        }
        if let Some(binding) = binding_ref_from_reference(lowering_ctx.scoping, callee_ident)
            && let Some(&(params, body)) = lowering_ctx.local_callees.get(&binding.symbol_ordinal)
        {
            let slot = call.span.end;
            let symbol = binding.symbol_ordinal;
            if active_callees.contains(&symbol)
                || callee_depth >= lowering_ctx.depth_limit
                || call
                    .arguments
                    .iter()
                    .any(|arg| arg.as_expression().is_none())
            {
                let facts = if active_callees.contains(&symbol) {
                    tail_return_closure(symbol, lowering_ctx)
                } else {
                    None
                };
                out.push(SourceFlowNode::Recursive { slot, facts });
                out.extend(closure_mutated_opaque_effects(
                    lowering_ctx,
                    "recursiveCalleeEffect",
                ));
                return out;
            }
            let mut active = active_callees.clone();
            active.insert(symbol);
            let mut nodes = Vec::new();
            for (i, p) in params.items.iter().enumerate() {
                nodes.push(SourceFlowNode::Assignment {
                    binding: binding_pattern_identifier(&p.pattern)
                        .and_then(binding_ref_from_binding_identifier),
                    expression: call.arguments.get(i).and_then(argument_expression),
                });
            }
            match body {
                LocalCalleeBody::Block(body) => nodes.extend(build_flow_nodes_inner(
                    &body.statements,
                    lowering_ctx,
                    &active,
                    callee_depth + 1,
                )),
                LocalCalleeBody::Arrow(arrow) => {
                    if let Some(expr) = arrow.body.as_expression() {
                        nodes.extend(collect_expression_effects(
                            expr,
                            lowering_ctx,
                            &active,
                            callee_depth + 1,
                        ));
                        nodes.push(SourceFlowNode::Return(Some(expr)));
                    } else if let Some(body) = arrow.body.as_function_body() {
                        nodes.extend(build_flow_nodes_inner(
                            &body.statements,
                            lowering_ctx,
                            &active,
                            callee_depth + 1,
                        ));
                    }
                }
            }
            out.push(SourceFlowNode::CallScope { slot, body: nodes });
            return out;
        }
    }

    if is_known_pure_array_join_call(call) {
        return out;
    }

    // External/unknown calls can only mutate local variables captured and mutated by a closure in scope.
    out.extend(closure_mutated_opaque_effects(
        lowering_ctx,
        "escapedClosureMutation",
    ));
    out
}

fn is_known_pure_array_join_call(call: &CallExpression<'_>) -> bool {
    let Expression::StaticMemberExpression(member) = transparent_expression(&call.callee) else {
        return false;
    };
    member.property.name.as_str() == "join"
        && matches!(
            transparent_expression(&member.object),
            Expression::ArrayExpression(_)
        )
}

fn closure_mutated_opaque_effects<'a>(
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    reason: &'static str,
) -> Vec<SourceFlowNode<'a>> {
    if lowering_ctx.escaped_eval {
        return vec![SourceFlowNode::OpaqueEffect {
            binding: None,
            reason: "escapedEval",
        }];
    }
    let mut out = Vec::with_capacity(lowering_ctx.closure_mutated_bindings.len());
    for binding in &lowering_ctx.closure_mutated_bindings {
        out.push(SourceFlowNode::OpaqueEffect {
            binding: Some(binding.clone()),
            reason,
        });
    }
    out
}

fn reference_binding_for_offset(
    program: &Program<'_>,
    scoping: &Scoping,
    variable_name: &str,
    reference_byte_offset: usize,
) -> Option<SourceFlowBindingRefV0> {
    let mut visitor = SourceReferenceBindingFinder {
        scoping,
        variable_name,
        reference_byte_offset,
        binding: None,
    };
    visitor.visit_program(program);
    visitor.binding
}

struct SourceReferenceBindingFinder<'a> {
    scoping: &'a Scoping,
    variable_name: &'a str,
    reference_byte_offset: usize,
    binding: Option<SourceFlowBindingRefV0>,
}

impl<'a, 'ast> Visit<'ast> for SourceReferenceBindingFinder<'a> {
    fn visit_identifier_reference(&mut self, identifier: &IdentifierReference<'ast>) {
        if self.binding.is_none()
            && identifier.name.as_str() == self.variable_name
            && span_contains(identifier.span, self.reference_byte_offset)
        {
            self.binding = binding_ref_from_reference(self.scoping, identifier);
        }
    }
}

fn binding_ref_from_reference(
    scoping: &Scoping,
    identifier: &IdentifierReference<'_>,
) -> Option<SourceFlowBindingRefV0> {
    identifier
        .reference_id
        .get()
        .and_then(|reference_id| scoping.get_reference(reference_id).symbol_id())
        .map(|symbol_id| binding_ref_from_symbol(symbol_id, identifier.name.as_str()))
}

fn binding_ref_from_binding_identifier(
    identifier: &BindingIdentifier<'_>,
) -> Option<SourceFlowBindingRefV0> {
    binding_identifier_symbol_id(identifier)
        .map(|symbol_id| binding_ref_from_symbol(symbol_id, identifier.name.as_str()))
}

fn binding_identifier_symbol_id(identifier: &BindingIdentifier<'_>) -> Option<SymbolId> {
    identifier.symbol_id.get()
}

fn binding_ref_from_symbol(symbol_id: SymbolId, name: &str) -> SourceFlowBindingRefV0 {
    SourceFlowBindingRefV0 {
        symbol_ordinal: symbol_id.index(),
        name: name.to_string(),
    }
}

fn binding_pattern_identifier<'a>(
    pattern: &'a BindingPattern<'a>,
) -> Option<&'a BindingIdentifier<'a>> {
    match pattern {
        BindingPattern::BindingIdentifier(identifier) => Some(identifier),
        _ => None,
    }
}

fn is_concat_expression(expression: &Expression<'_>, ctx: &SourceFlowLoweringContext<'_>) -> bool {
    match transparent_expression(expression) {
        Expression::BinaryExpression(expression) => expression.operator == BinaryOperator::Addition,
        Expression::TemplateLiteral(template) => !template.expressions.is_empty(),
        Expression::CallExpression(call) => {
            class_boundary_effect_for_call(call, ctx) != ClassBoundaryEffectV0::UnknownBoundary
        }
        _ => false,
    }
}

/// Source syntax, value queries and delimiter classification use the same
/// imported symbol. A param, local lookalike or type-only import is not it.
pub(crate) fn imported_class_helpers(program: &Program<'_>) -> BTreeSet<usize> {
    use oxc_ast::ast::{ImportDeclarationSpecifier as Spec, ModuleExportName};
    let mut out = BTreeSet::new();
    for stmt in &program.body {
        let Statement::ImportDeclaration(import) = stmt else {
            continue;
        };
        let Some(path @ ("clsx" | "classnames")) = import.source.value.as_str() else {
            continue;
        };
        if import.import_kind.is_type() {
            continue;
        }
        for spec in import.specifiers.iter().flatten() {
            let local = match spec {
                Spec::ImportDefaultSpecifier(d) => &d.local,
                Spec::ImportSpecifier(d)
                    if !d.import_kind.is_type()
                        && matches!(&d.imported,ModuleExportName::IdentifierName(id) if id.name.as_str()=="default" || (path=="clsx" && id.name.as_str()=="clsx")) =>
                {
                    &d.local
                }
                _ => continue,
            };
            if let Some(symbol) = binding_identifier_symbol_id(local) {
                out.insert(symbol.index());
            }
        }
    }
    out
}

fn class_boundary_effect_for_expression(
    expression: &Expression<'_>,
    ctx: &SourceFlowLoweringContext<'_>,
) -> ClassBoundaryEffectV0 {
    match transparent_expression(expression) {
        Expression::BinaryExpression(expression)
            if expression.operator == BinaryOperator::Addition =>
        {
            boundary_effect_for_binary_concat(&expression.left, &expression.right)
        }
        Expression::TemplateLiteral(template) if !template.expressions.is_empty() => {
            let mut saw_literal_delimiter = false;
            for (index, interpolation) in template.expressions.iter().enumerate() {
                let Some(left) = template
                    .quasis
                    .get(index)
                    .and_then(|quasi| quasi.value.cooked.as_ref())
                    .and_then(|value| value.as_str())
                else {
                    return ClassBoundaryEffectV0::UnknownBoundary;
                };
                let Some(right) = template
                    .quasis
                    .get(index + 1)
                    .and_then(|quasi| quasi.value.cooked.as_ref())
                    .and_then(|value| value.as_str())
                else {
                    return ClassBoundaryEffectV0::UnknownBoundary;
                };
                if left
                    .chars()
                    .next_back()
                    .is_some_and(omena_abstract_value::is_dom_class_ascii_whitespace_v0)
                    || right
                        .chars()
                        .next()
                        .is_some_and(omena_abstract_value::is_dom_class_ascii_whitespace_v0)
                {
                    return ClassBoundaryEffectV0::ConcatAtTokenBoundary;
                }
                saw_literal_delimiter |= !left.is_empty() || !right.is_empty();
                if class_boundary_effect_for_expression(interpolation, ctx)
                    == ClassBoundaryEffectV0::ConcatAtTokenBoundary
                {
                    return ClassBoundaryEffectV0::ConcatAtTokenBoundary;
                }
            }
            if saw_literal_delimiter {
                ClassBoundaryEffectV0::ConcatInsideToken
            } else {
                ClassBoundaryEffectV0::UnknownBoundary
            }
        }
        Expression::CallExpression(call) => class_boundary_effect_for_call(call, ctx),
        _ => ClassBoundaryEffectV0::UnknownBoundary,
    }
}

fn boundary_effect_for_binary_concat(
    left: &Expression<'_>,
    right: &Expression<'_>,
) -> ClassBoundaryEffectV0 {
    let left_edge = expression_literal_edge(left, LiteralEdgeSide::Trailing);
    let right_edge = expression_literal_edge(right, LiteralEdgeSide::Leading);
    if matches!(left_edge, LiteralEdgeV0::Whitespace)
        || matches!(right_edge, LiteralEdgeV0::Whitespace)
    {
        ClassBoundaryEffectV0::ConcatAtTokenBoundary
    } else if matches!(left_edge, LiteralEdgeV0::NonWhitespace)
        || matches!(right_edge, LiteralEdgeV0::NonWhitespace)
    {
        ClassBoundaryEffectV0::ConcatInsideToken
    } else {
        ClassBoundaryEffectV0::UnknownBoundary
    }
}

fn class_boundary_effect_for_call(
    call: &oxc_ast::ast::CallExpression<'_>,
    ctx: &SourceFlowLoweringContext<'_>,
) -> ClassBoundaryEffectV0 {
    if matches!(
        transparent_expression(&call.callee),
        Expression::Identifier(identifier)
            if binding_ref_from_reference(ctx.scoping,identifier).is_some_and(|b|ctx.class_helpers.contains(&b.symbol_ordinal))
    ) {
        return if call.arguments.len() >= 2 {
            ClassBoundaryEffectV0::ConcatAtTokenBoundary
        } else {
            ClassBoundaryEffectV0::UnknownBoundary
        };
    }
    let Expression::StaticMemberExpression(member) = transparent_expression(&call.callee) else {
        return ClassBoundaryEffectV0::UnknownBoundary;
    };
    if member.property.name.as_str() != "join" {
        return ClassBoundaryEffectV0::UnknownBoundary;
    }
    let Some(separator) = call
        .arguments
        .first()
        .and_then(argument_expression)
        .and_then(static_string_value)
    else {
        return ClassBoundaryEffectV0::UnknownBoundary;
    };
    if separator
        .chars()
        .any(omena_abstract_value::is_dom_class_ascii_whitespace_v0)
    {
        ClassBoundaryEffectV0::ConcatAtTokenBoundary
    } else {
        ClassBoundaryEffectV0::ConcatInsideToken
    }
}

#[derive(Clone, Copy)]
enum LiteralEdgeSide {
    Leading,
    Trailing,
}

#[derive(Clone, Copy)]
enum LiteralEdgeV0 {
    Empty,
    Whitespace,
    NonWhitespace,
    Unknown,
}

fn expression_literal_edge(expression: &Expression<'_>, side: LiteralEdgeSide) -> LiteralEdgeV0 {
    match transparent_expression(expression) {
        Expression::StringLiteral(literal) => literal
            .value
            .as_str()
            .map_or(LiteralEdgeV0::Unknown, |value| literal_edge(value, side)),
        Expression::TemplateLiteral(template) => {
            let value = match side {
                LiteralEdgeSide::Leading => template.quasis.first(),
                LiteralEdgeSide::Trailing => template.quasis.last(),
            }
            .and_then(|quasi| quasi.value.cooked.as_ref())
            .and_then(|value| value.as_str());
            value.map_or(LiteralEdgeV0::Unknown, |text| literal_edge(text, side))
        }
        Expression::BinaryExpression(binary) if binary.operator == BinaryOperator::Addition => {
            let primary = match side {
                LiteralEdgeSide::Leading => &binary.left,
                LiteralEdgeSide::Trailing => &binary.right,
            };
            let fallback = match side {
                LiteralEdgeSide::Leading => &binary.right,
                LiteralEdgeSide::Trailing => &binary.left,
            };
            match expression_literal_edge(primary, side) {
                LiteralEdgeV0::Empty => expression_literal_edge(fallback, side),
                edge => edge,
            }
        }
        _ => LiteralEdgeV0::Unknown,
    }
}

fn literal_edge(value: &str, side: LiteralEdgeSide) -> LiteralEdgeV0 {
    let character = match side {
        LiteralEdgeSide::Leading => value.chars().next(),
        LiteralEdgeSide::Trailing => value.chars().next_back(),
    };
    match character {
        None => LiteralEdgeV0::Empty,
        Some(character) if omena_abstract_value::is_dom_class_ascii_whitespace_v0(character) => {
            LiteralEdgeV0::Whitespace
        }
        Some(_) => LiteralEdgeV0::NonWhitespace,
    }
}

fn transparent_expression<'a>(expression: &'a Expression<'a>) -> &'a Expression<'a> {
    match expression {
        Expression::ParenthesizedExpression(expression) => {
            transparent_expression(&expression.expression)
        }
        Expression::TSAsExpression(expression) => transparent_expression(&expression.expression),
        Expression::TSSatisfiesExpression(expression) => {
            transparent_expression(&expression.expression)
        }
        Expression::TSTypeAssertion(expression) => transparent_expression(&expression.expression),
        Expression::TSNonNullExpression(expression) => {
            transparent_expression(&expression.expression)
        }
        Expression::TSInstantiationExpression(expression) => {
            transparent_expression(&expression.expression)
        }
        _ => expression,
    }
}

fn static_string_value<'a>(expression: &'a Expression<'a>) -> Option<&'a str> {
    match transparent_expression(expression) {
        Expression::StringLiteral(literal) => literal.value.as_str(),
        Expression::TemplateLiteral(template) if template.expressions.is_empty() => template
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked.as_ref())
            .and_then(|value| value.as_str()),
        _ => None,
    }
}

fn argument_expression<'a>(argument: &'a oxc_ast::ast::Argument<'a>) -> Option<&'a Expression<'a>> {
    match argument {
        oxc_ast::ast::Argument::SpreadElement(spread) => Some(&spread.argument),
        _ => argument.as_expression(),
    }
}

fn ordered_word_for_type_facts(facts: &StringTypeFactsV2) -> Option<OrderedTokenWordV0> {
    let mut values = facts.values.as_ref()?.iter();
    let first = values.next()?;
    let DomClassTokenizationV0::Known { word, .. } =
        omena_abstract_value::tokenize_dom_class_attribute_v0(Some(first))
    else {
        return None;
    };
    values
        .all(|value| {
            matches!(
                omena_abstract_value::tokenize_dom_class_attribute_v0(Some(value)),
                DomClassTokenizationV0::Known { word: candidate, .. } if candidate == word
            )
        })
        .then_some(word)
}

fn boundary_effect_wire_value(effect: ClassBoundaryEffectV0) -> &'static str {
    match effect {
        ClassBoundaryEffectV0::ConcatInsideToken => "concatInsideToken",
        ClassBoundaryEffectV0::ConcatAtTokenBoundary => "concatAtTokenBoundary",
        ClassBoundaryEffectV0::UnknownBoundary => "unknownBoundary",
    }
}

fn logical_expression_kind(expression: &LogicalExpression<'_>) -> Option<&'static str> {
    if expression.operator.is_and() {
        Some("logicalAnd")
    } else if expression.operator.is_or() {
        Some("logicalOr")
    } else if expression.operator.is_coalesce() {
        Some("nullishCoalesce")
    } else {
        None
    }
}

struct ExpressionFactContext<'context> {
    scoping: &'context Scoping,
    class_helpers: &'context BTreeSet<usize>,
    env: &'context graph::Env,
}

fn expression_type_facts_inner(
    expression: &Expression<'_>,
    context: &ExpressionFactContext<'_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Option<StringTypeFactsV2> {
    match expression {
        Expression::StringLiteral(literal) => literal.value.as_str().map(exact_type_facts),
        Expression::Identifier(identifier) => {
            let symbol_ordinal =
                binding_ref_from_reference(context.scoping, identifier)?.symbol_ordinal;
            context
                .env
                .value(symbol_ordinal, Some(identifier.span.start))
        }
        Expression::SequenceExpression(sequence) => expression_type_facts_inner(
            sequence.expressions.last()?,
            context,
            seen_functions,
            seen_bindings,
        ),
        Expression::AssignmentExpression(e) if e.operator == AssignmentOperator::Assign => {
            expression_type_facts_inner(&e.right, context, seen_functions, seen_bindings)
        }
        Expression::TemplateLiteral(template) => {
            let first = template.quasis.first()?.value.cooked.as_ref()?.as_str()?;
            let mut facts = Some(exact_type_facts(first));
            for (index, expression) in template.expressions.iter().enumerate() {
                facts = concatenate_type_facts(
                    facts,
                    expression_type_facts_inner(expression, context, seen_functions, seen_bindings),
                );
                let suffix = template
                    .quasis
                    .get(index + 1)?
                    .value
                    .cooked
                    .as_ref()?
                    .as_str()?;
                facts = concatenate_type_facts(facts, Some(exact_type_facts(suffix)));
            }
            facts
        }
        Expression::ParenthesizedExpression(expression) => expression_type_facts_inner(
            &expression.expression,
            context,
            seen_functions,
            seen_bindings,
        ),
        Expression::TSAsExpression(expression) => expression_type_facts_inner(
            &expression.expression,
            context,
            seen_functions,
            seen_bindings,
        ),
        Expression::TSSatisfiesExpression(expression) => expression_type_facts_inner(
            &expression.expression,
            context,
            seen_functions,
            seen_bindings,
        ),
        Expression::TSTypeAssertion(expression) => expression_type_facts_inner(
            &expression.expression,
            context,
            seen_functions,
            seen_bindings,
        ),
        Expression::TSNonNullExpression(expression) => expression_type_facts_inner(
            &expression.expression,
            context,
            seen_functions,
            seen_bindings,
        ),
        Expression::TSInstantiationExpression(expression) => expression_type_facts_inner(
            &expression.expression,
            context,
            seen_functions,
            seen_bindings,
        ),
        Expression::ConditionalExpression(expression) => merge_type_facts([
            expression_type_facts_inner(
                &expression.consequent,
                context,
                seen_functions,
                seen_bindings,
            ),
            expression_type_facts_inner(
                &expression.alternate,
                context,
                seen_functions,
                seen_bindings,
            ),
        ]),
        Expression::LogicalExpression(expression) => merge_type_facts([
            expression_type_facts_inner(&expression.left, context, seen_functions, seen_bindings),
            expression_type_facts_inner(&expression.right, context, seen_functions, seen_bindings),
        ]),
        Expression::BinaryExpression(expression)
            if expression.operator == BinaryOperator::Addition =>
        {
            concatenate_type_facts(
                expression_type_facts_inner(
                    &expression.left,
                    context,
                    seen_functions,
                    seen_bindings,
                ),
                expression_type_facts_inner(
                    &expression.right,
                    context,
                    seen_functions,
                    seen_bindings,
                ),
            )
        }
        Expression::CallExpression(call) => {
            if let Some(facts) =
                class_boundary_call_type_facts(call, context, seen_functions, seen_bindings)
            {
                return Some(facts);
            }

            context.env.call(call.span.end)
        }
        _ => None,
    }
}

fn class_boundary_call_type_facts(
    call: &oxc_ast::ast::CallExpression<'_>,
    context: &ExpressionFactContext<'_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Option<StringTypeFactsV2> {
    if matches!(
        transparent_expression(&call.callee),
        Expression::Identifier(identifier)
            if binding_ref_from_reference(context.scoping,identifier).is_some_and(|b|context.class_helpers.contains(&b.symbol_ordinal))
    ) {
        if call.arguments.iter().any(|a| a.as_expression().is_none()) {
            return None;
        }
        let facts = call
            .arguments
            .iter()
            .map(|argument| {
                argument_expression(argument).and_then(|expression| {
                    class_list_argument_type_facts(
                        expression,
                        context,
                        seen_functions,
                        seen_bindings,
                    )
                })
            })
            .collect::<Option<Vec<_>>>()?;
        // Class helpers discard falsy/empty arguments before inserting
        // delimiters. Array.prototype.join retains its empty elements.
        let mut combined = exact_type_facts("");
        for arg in facts {
            let prefix = finite_values_for_type_facts(&combined)?;
            let options = finite_values_for_type_facts(&arg)?;
            combined = finite_type_facts(prefix.iter().flat_map(|left| {
                options
                    .iter()
                    .map(move |right| match (left.is_empty(), right.is_empty()) {
                        (true, _) => right.clone(),
                        (_, true) => left.clone(),
                        _ => format!("{left} {right}"),
                    })
            }))?;
        }
        return Some(combined);
    }

    let Expression::StaticMemberExpression(member) = transparent_expression(&call.callee) else {
        return None;
    };
    if member.property.name.as_str() != "join" {
        return None;
    }
    let Expression::ArrayExpression(array) = transparent_expression(&member.object) else {
        return None;
    };
    let separator = match call.arguments.first() {
        Some(arg) => static_string_value(argument_expression(arg)?)?,
        None => ",",
    };
    let facts = array
        .elements
        .iter()
        .map(|element| {
            let expression = match element {
                oxc_ast::ast::ArrayExpressionElement::SpreadElement(_) => return None,
                oxc_ast::ast::ArrayExpressionElement::Elision(_) => return None,
                _ => element.as_expression()?,
            };
            expression_type_facts_inner(expression, context, seen_functions, seen_bindings)
        })
        .collect::<Option<Vec<_>>>()?;
    concatenate_type_fact_sequence(facts, separator)
}

fn class_list_argument_type_facts(
    expression: &Expression<'_>,
    context: &ExpressionFactContext<'_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Option<StringTypeFactsV2> {
    match transparent_expression(expression) {
        Expression::BooleanLiteral(_) | Expression::NullLiteral(_) => Some(exact_type_facts("")),
        Expression::Identifier(identifier)
            if identifier.name.as_str() == "undefined"
                && binding_ref_from_reference(context.scoping, identifier).is_none() =>
        {
            Some(exact_type_facts(""))
        }
        Expression::LogicalExpression(expression) if expression.operator.is_and() => {
            merge_type_facts([
                Some(exact_type_facts("")),
                class_list_argument_type_facts(
                    &expression.right,
                    context,
                    seen_functions,
                    seen_bindings,
                ),
            ])
        }
        Expression::ConditionalExpression(expression) => merge_type_facts([
            class_list_argument_type_facts(
                &expression.consequent,
                context,
                seen_functions,
                seen_bindings,
            ),
            class_list_argument_type_facts(
                &expression.alternate,
                context,
                seen_functions,
                seen_bindings,
            ),
        ]),
        expression => {
            expression_type_facts_inner(expression, context, seen_functions, seen_bindings)
        }
    }
}

fn concatenate_type_fact_sequence(
    facts: Vec<StringTypeFactsV2>,
    separator: &str,
) -> Option<StringTypeFactsV2> {
    let mut facts = facts.into_iter();
    let mut combined = Some(facts.next()?);
    for fact in facts {
        combined = concatenate_type_facts(combined, Some(exact_type_facts(separator)));
        combined = concatenate_type_facts(combined, Some(fact));
    }
    combined
}

// The least return set for a component of literal exits and direct tail
// calls is the union of its reachable literal exits. An open return, implicit
// fallthrough, growing expression, or unsupported body invalidates the proof.
fn tail_return_closure(
    root: usize,
    ctx: &SourceFlowLoweringContext<'_>,
) -> Option<StringTypeFactsV2> {
    fn summarize(
        stmts: &[Statement<'_>],
        scoping: &Scoping,
        exits: &mut BTreeSet<String>,
        edges: &mut Vec<usize>,
    ) -> Option<bool> {
        for stmt in stmts {
            match stmt {
                Statement::ReturnStatement(r) => {
                    match transparent_expression(r.argument.as_ref()?) {
                        Expression::StringLiteral(s) => {
                            exits.insert(s.value.as_str()?.to_owned());
                        }
                        Expression::CallExpression(c) => {
                            let Expression::Identifier(id) = transparent_expression(&c.callee)
                            else {
                                return None;
                            };
                            edges.push(binding_ref_from_reference(scoping, id)?.symbol_ordinal);
                        }
                        _ => return None,
                    }
                    return Some(true);
                }
                Statement::IfStatement(s) => {
                    let left =
                        summarize(std::slice::from_ref(&s.consequent), scoping, exits, edges)?;
                    let right = if let Some(alt) = &s.alternate {
                        summarize(std::slice::from_ref(alt), scoping, exits, edges)?
                    } else {
                        false
                    };
                    if left && right {
                        return Some(true);
                    }
                }
                Statement::BlockStatement(s) => {
                    if summarize(&s.body, scoping, exits, edges)? {
                        return Some(true);
                    }
                }
                Statement::ThrowStatement(_) => return Some(true),
                _ => return None,
            }
        }
        Some(false)
    }
    let mut work = vec![root];
    let mut seen = BTreeSet::new();
    let mut exits = BTreeSet::new();
    while let Some(id) = work.pop() {
        if !seen.insert(id) {
            continue;
        }
        if seen.len() > 32 {
            return None;
        }
        let (_, LocalCalleeBody::Block(body)) = ctx.local_callees.get(&id)? else {
            return None;
        };
        if !summarize(&body.statements, ctx.scoping, &mut exits, &mut work)? {
            return None;
        }
    }
    finite_type_facts(exits)
}

fn merge_type_facts(
    facts: impl IntoIterator<Item = Option<StringTypeFactsV2>>,
) -> Option<StringTypeFactsV2> {
    let mut values = BTreeSet::new();
    for fact in facts {
        let fact = fact?;
        for value in finite_values_for_type_facts(&fact)? {
            values.insert(value);
        }
    }
    finite_type_facts(values)
}

fn concatenate_type_facts(
    left: Option<StringTypeFactsV2>,
    right: Option<StringTypeFactsV2>,
) -> Option<StringTypeFactsV2> {
    if left.as_ref().and_then(single_finite_value).as_deref() == Some("") {
        return right;
    }
    if right.as_ref().and_then(single_finite_value).as_deref() == Some("") {
        return left;
    }
    match (left, right) {
        (Some(left), Some(right)) => {
            if let (Some(left_values), Some(right_values)) = (
                finite_values_for_type_facts(&left),
                finite_values_for_type_facts(&right),
            ) {
                return finite_type_facts(left_values.iter().flat_map(|left| {
                    right_values
                        .iter()
                        .map(move |right| format!("{left}{right}"))
                }));
            }
            if left.constraint_kind.as_deref() == Some("prefix")
                && let Some(suffix) = single_finite_value(&right)
            {
                return Some(prefix_suffix_type_facts(
                    left.prefix.as_deref().unwrap_or_default(),
                    suffix.as_str(),
                ));
            }
            if right.constraint_kind.as_deref() == Some("suffix")
                && let Some(prefix) = single_finite_value(&left)
            {
                return Some(prefix_suffix_type_facts(
                    prefix.as_str(),
                    right.suffix.as_deref().unwrap_or_default(),
                ));
            }
            None
        }
        (Some(left), None) => finite_values_for_type_facts(&left)
            .and_then(|values| longest_common_prefix(values.as_slice()))
            .map(|prefix| {
                constrained_type_facts("prefix", Some(prefix), None, "concatUnknownRight")
            }),
        (None, Some(right)) => finite_values_for_type_facts(&right)
            .and_then(|values| longest_common_suffix(values.as_slice()))
            .map(|suffix| {
                constrained_type_facts("suffix", None, Some(suffix), "concatUnknownLeft")
            }),
        (None, None) => None,
    }
}

fn exact_type_facts(value: &str) -> StringTypeFactsV2 {
    let mut facts = empty_type_facts("exact");
    facts.values = Some(vec![value.to_string()]);
    facts
}

fn finite_type_facts(values: impl IntoIterator<Item = String>) -> Option<StringTypeFactsV2> {
    let mut bounded = BTreeSet::new();
    for value in values {
        if value.len() > 128 {
            return None;
        }
        bounded.insert(value);
        if bounded.len() > 16 {
            return None;
        }
    }
    let values = bounded;
    if values.is_empty() {
        return None;
    }
    if values.len() == 1 {
        return values.iter().next().map(|value| exact_type_facts(value));
    }
    let mut facts = empty_type_facts("finiteSet");
    facts.values = Some(values.into_iter().collect());
    Some(facts)
}

fn prefix_suffix_type_facts(prefix: &str, suffix: &str) -> StringTypeFactsV2 {
    let mut facts = constrained_type_facts(
        "prefixSuffix",
        Some(prefix.to_string()),
        Some(suffix.to_string()),
        "concatKnownEdges",
    );
    let value = prefix_suffix_class_value(
        prefix,
        suffix,
        Some(prefix.len().saturating_add(suffix.len())),
        None,
    );
    facts.min_len = external_string_type_facts_from_abstract_class_value(&value).min_len;
    facts
}

fn constrained_type_facts(
    constraint_kind: &str,
    prefix: Option<String>,
    suffix: Option<String>,
    provenance: &str,
) -> StringTypeFactsV2 {
    let mut facts = empty_type_facts("constrained");
    facts.constraint_kind = Some(constraint_kind.to_string());
    facts.prefix = prefix;
    facts.suffix = suffix;
    facts.provenance = Some(provenance.to_string());
    facts
}

fn empty_type_facts(kind: &str) -> StringTypeFactsV2 {
    StringTypeFactsV2 {
        kind: kind.to_string(),
        values: None,
        constraint_kind: None,
        prefix: None,
        suffix: None,
        min_len: None,
        max_len: None,
        char_must: None,
        char_may: None,
        may_include_other_chars: None,
        provenance: None,
    }
}

fn finite_values_for_type_facts(facts: &StringTypeFactsV2) -> Option<Vec<String>> {
    match facts.kind.as_str() {
        "exact" | "finiteSet" => facts.values.clone(),
        _ => None,
    }
}

fn single_finite_value(facts: &StringTypeFactsV2) -> Option<String> {
    let values = finite_values_for_type_facts(facts)?;
    (values.len() == 1).then(|| values[0].clone())
}

fn longest_common_prefix(values: &[String]) -> Option<String> {
    let first = values.first()?;
    let mut prefix = first.clone();
    for value in values.iter().skip(1) {
        while !value.starts_with(prefix.as_str()) {
            prefix.pop()?;
        }
    }
    (!prefix.is_empty()).then_some(prefix)
}

fn longest_common_suffix(values: &[String]) -> Option<String> {
    let first = values.first()?;
    let mut suffix = first.clone();
    for value in values.iter().skip(1) {
        while !value.ends_with(suffix.as_str()) {
            let mut chars = suffix.chars();
            chars.next()?;
            suffix = chars.collect();
        }
    }
    (!suffix.is_empty()).then_some(suffix)
}

fn transfer_kind_for_block_kind(kind: &str) -> &'static str {
    match kind {
        "entry" => "entry",
        "assignment" => "assignFacts",
        "branch" | "logicalOperand" => "branch",
        "join" | "logicalJoin" => "join",
        "loopHeader" | "loopBody" | "loopExit" => "loop",
        "break" => "break",
        "continue" => "continue",
        "terminate" => "terminate",
        "logicalRhs" => "assignFacts",
        "exit" => "exit",
        _ => "exit",
    }
}

fn span_contains(span: Span, byte_offset: usize) -> bool {
    span_start(span) <= byte_offset && byte_offset < span_end(span)
}

fn span_start(span: Span) -> usize {
    span.start as usize
}

fn span_end(span: Span) -> usize {
    span.end as usize
}

#[cfg(test)]
mod tests {
    use super::{
        ClassBoundaryEffectV0, boundary_effect_wire_value, prefix_suffix_type_facts,
        source_type_fact_control_flow_graph_from_snapshot,
        summarize_omena_bridge_source_control_flow_graph_for_source_language,
    };

    #[test]
    fn oxc_destructuring_preserves_elisions_and_only_proves_static_keys() -> Result<(), String> {
        for (binding, expected) in [
            (r#"const [,size] = ["ignore", "right"];"#, Some("right")),
            (r#"const {"tone": size} = {tone: "right"};"#, Some("right")),
            (r#"const {tone: size} = {"tone": "right"};"#, Some("right")),
            (
                r#"const {tone: size} = {tone: "wrong", [key]: "override"};"#,
                None,
            ),
            (r#"const size = "\ud800";"#, None),
            (r#"const size = "\\ud800";"#, Some(r"\ud800")),
        ] {
            let source =
                format!("export function Card(key: string) {{ {binding} return cx(size); }}");
            let reference = source.rfind("size").ok_or("missing size")?;
            let graph = summarize_omena_bridge_source_control_flow_graph_for_source_language(
                "/fake/ws/src/Card.tsx",
                &source,
                Some("typescriptreact"),
                "size",
                reference,
            )
            .ok_or_else(|| format!("missing CFG for {binding}"))?;
            let blocks = graph
                .snapshot
                .blocks
                .iter()
                .filter(|b| b.variable_name.as_deref() == Some("size"))
                .collect::<Vec<_>>();
            assert!(!blocks.is_empty(), "missing size binding in {binding}");
            let exact = blocks
                .iter()
                .filter_map(|b| b.facts.as_ref())
                .filter(|f| f.kind == "exact")
                .flat_map(|f| f.values.iter().flatten().map(String::as_str))
                .collect::<Vec<_>>();
            assert_eq!(exact, expected.into_iter().collect::<Vec<_>>(), "{binding}");
        }
        Ok(())
    }

    #[test]
    fn captures_branchy_css_module_source_cfg_shape() -> Result<(), String> {
        let source = [
            "export function Card({ enabled }: { enabled: boolean }) {",
            "  let size = \"card\";",
            "  if (enabled) {",
            "    size = \"card--active\";",
            "  }",
            "  return <div className={size} />;",
            "}",
            "",
        ]
        .join("\n");
        let Some(reference) = source.rfind("size") else {
            return Err("fixture contains size reference".to_string());
        };
        let Some(graph) = summarize_omena_bridge_source_control_flow_graph_for_source_language(
            "/fake/ws/src/Card.tsx",
            source.as_str(),
            Some("typescriptreact"),
            "size",
            reference,
        ) else {
            return Err("fixture should produce CFG".to_string());
        };

        assert_eq!(graph.product, "omena-bridge.source-control-flow-graph");
        assert_eq!(graph.snapshot.entry_block_id, "entry");
        assert_eq!(
            graph
                .snapshot
                .blocks
                .iter()
                .map(|block| block.kind)
                .collect::<Vec<_>>(),
            vec![
                "entry",
                "assignment",
                "branch",
                "join",
                "assignment",
                "exit"
            ]
        );
        assert!(
            graph
                .snapshot
                .blocks
                .iter()
                .any(|block| block.variable_name.as_deref() == Some("size"))
        );
        let symbol_ordinals = graph
            .snapshot
            .blocks
            .iter()
            .filter(|block| block.variable_name.as_deref() == Some("size"))
            .map(|block| block.symbol_ordinal)
            .collect::<Vec<_>>();
        assert!(symbol_ordinals.iter().all(Option::is_some));
        assert!(symbol_ordinals.contains(&Some(graph.binding.symbol_ordinal)));
        let type_fact_graph = source_type_fact_control_flow_graph_from_snapshot(&graph.snapshot);
        assert_eq!(
            type_fact_graph.entry_block_id,
            graph.snapshot.entry_block_id
        );
        assert_eq!(
            type_fact_graph
                .blocks
                .iter()
                .map(|block| block.kind.as_str())
                .collect::<Vec<_>>(),
            graph
                .snapshot
                .blocks
                .iter()
                .map(|block| block.kind)
                .collect::<Vec<_>>()
        );
        assert!(type_fact_graph.blocks.iter().any(|block| {
            block.symbol_ordinal == Some(graph.binding.symbol_ordinal)
                && block.variable_name.as_deref() == Some("size")
        }));
        Ok(())
    }

    #[test]
    fn captures_assignment_value_facts_for_concatenated_source_cfg() -> Result<(), String> {
        let source = [
            "export function Card(variant: string) {",
            "  const size = \"btn-\" + variant + \"-chip\";",
            "  return cx(size);",
            "}",
            "",
        ]
        .join("\n");
        let Some(reference) = source.rfind("size") else {
            return Err("fixture contains size reference".to_string());
        };
        let Some(graph) = summarize_omena_bridge_source_control_flow_graph_for_source_language(
            "/fake/ws/src/Card.tsx",
            source.as_str(),
            Some("typescriptreact"),
            "size",
            reference,
        ) else {
            return Err("fixture should produce CFG".to_string());
        };

        let Some(block) = graph
            .snapshot
            .blocks
            .iter()
            .find(|block| block.variable_name.as_deref() == Some("size"))
        else {
            return Err("size assignment block should be present".to_string());
        };
        let Some(facts) = &block.facts else {
            return Err("size assignment should carry value facts".to_string());
        };
        assert_eq!(facts.kind, "constrained");
        assert_eq!(facts.constraint_kind.as_deref(), Some("prefixSuffix"));
        assert_eq!(facts.prefix.as_deref(), Some("btn-"));
        assert_eq!(facts.suffix.as_deref(), Some("-chip"));
        assert_eq!(facts.min_len, Some(9));

        let type_fact_graph = source_type_fact_control_flow_graph_from_snapshot(&graph.snapshot);
        assert!(type_fact_graph.blocks.iter().any(|block| {
            block.variable_name.as_deref() == Some("size")
                && block
                    .facts
                    .as_ref()
                    .is_some_and(|facts| facts.constraint_kind.as_deref() == Some("prefixSuffix"))
        }));
        Ok(())
    }

    #[test]
    fn delimiter_content_drives_boundary_effects_and_ordered_words() -> Result<(), String> {
        let source = [
            "import clsx from 'clsx';",
            "export function Card(flag: boolean) {",
            "  const token = flag ? \"large\" : \"small\";",
            "  const binary = \"btn-\" + token;",
            "  const template = `btn-${token}`;",
            "  const explicitBoundary = \"btn-\" + \" \" + token;",
            "  const joinedInside = [\"a\", \"b\"].join(\"\");",
            "  const joinedBoundary = [\"a\", \"b\"].join(\" \" );",
            "  const listed = clsx(\"a\", \"b\");",
            "  const guarded = clsx({ active: flag });",
            "  const opaque = left() + right();",
            "  return opaque;",
            "}",
            "",
        ]
        .join("\n");
        let reference = source
            .rfind("opaque")
            .ok_or_else(|| "fixture contains opaque reference".to_string())?;
        let graph = summarize_omena_bridge_source_control_flow_graph_for_source_language(
            "/fake/ws/src/Card.tsx",
            source.as_str(),
            Some("typescriptreact"),
            "opaque",
            reference,
        )
        .ok_or_else(|| "fixture should produce CFG".to_string())?;
        let block = |name: &str| {
            graph
                .snapshot
                .blocks
                .iter()
                .find(|block| block.variable_name.as_deref() == Some(name))
                .ok_or_else(|| format!("missing {name} assignment"))
        };

        let binary = block("binary")?;
        let template = block("template")?;
        assert_eq!(
            binary.boundary_effect,
            ClassBoundaryEffectV0::ConcatInsideToken
        );
        assert_eq!(template.boundary_effect, binary.boundary_effect);
        assert_eq!(template.facts, binary.facts);
        assert_eq!(
            binary.facts.as_ref().and_then(|facts| facts.values.clone()),
            Some(vec!["btn-large".to_string(), "btn-small".to_string()])
        );

        assert_eq!(
            block("explicitBoundary")?.boundary_effect,
            ClassBoundaryEffectV0::ConcatAtTokenBoundary
        );
        assert_eq!(
            block("joinedInside")?.boundary_effect,
            ClassBoundaryEffectV0::ConcatInsideToken
        );
        assert_eq!(
            block("joinedBoundary")?.boundary_effect,
            ClassBoundaryEffectV0::ConcatAtTokenBoundary
        );
        assert_eq!(
            block("listed")?.boundary_effect,
            ClassBoundaryEffectV0::ConcatAtTokenBoundary
        );
        assert_eq!(
            block("listed")?.ordered_word.as_ref().map(|word| word
                .tokens()
                .iter()
                .map(|token| token.as_str())
                .collect::<Vec<_>>()),
            Some(vec!["a", "b"])
        );
        assert_eq!(
            block("guarded")?.boundary_effect,
            ClassBoundaryEffectV0::UnknownBoundary
        );
        assert!(block("guarded")?.ordered_word.is_none());
        assert_eq!(
            block("opaque")?.boundary_effect,
            ClassBoundaryEffectV0::UnknownBoundary
        );
        assert!(block("opaque")?.ordered_word.is_none());
        Ok(())
    }

    #[test]
    fn class_boundary_transfer_table_names_each_delimiter_authority()
    -> Result<(), Box<dyn std::error::Error>> {
        let rows: serde_json::Value =
            serde_json::from_str(include_str!("../data/class-boundary-transfer-v0.json"))?;
        let rows = rows
            .as_array()
            .ok_or_else(|| std::io::Error::other("boundary transfer table must be an array"))?;
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|row| row["delimiterFact"].is_string()));
        assert_eq!(rows[0]["construct"], "binaryAddition");
        assert_eq!(rows[1]["construct"], "templateInterpolation");
        assert_eq!(rows[2]["construct"], "clsxOrClassnamesArguments");
        assert_eq!(rows[3]["construct"], "arrayJoin");
        assert_eq!(rows[4]["construct"], "objectMapEntry");
        assert_eq!(rows[5]["construct"], "opaqueOperands");

        let mut source = vec![
            "import clsx from 'clsx';".to_string(),
            "declare function left(): string;".to_string(),
            "declare function right(): string;".to_string(),
            "export function Probe(flag: boolean) {".to_string(),
        ];
        for (index, row) in rows.iter().enumerate() {
            let expression = row["probeExpression"]
                .as_str()
                .ok_or_else(|| std::io::Error::other("transfer row needs probeExpression"))?;
            source.push(format!("  const probe_{index} = {expression};"));
            if let (Some(control), Some(_)) = (
                row["controlExpression"].as_str(),
                row["controlBoundaryEffect"].as_str(),
            ) {
                source.push(format!("  const control_{index} = {control};"));
            }
        }
        source.push("  return probe_5;".to_string());
        source.push("}".to_string());
        let source = source.join("\n");
        let reference = source
            .rfind("probe_5")
            .ok_or_else(|| std::io::Error::other("transfer probe reference"))?;
        let graph = summarize_omena_bridge_source_control_flow_graph_for_source_language(
            "/fake/ws/src/BoundaryProbe.ts",
            source.as_str(),
            Some("typescript"),
            "probe_5",
            reference,
        )
        .ok_or_else(|| std::io::Error::other("transfer probes should produce CFG"))?;
        for (index, row) in rows.iter().enumerate() {
            let expected = row["expectedBoundaryEffect"]
                .as_str()
                .ok_or_else(|| std::io::Error::other("transfer row needs expected effect"))?;
            let probe = graph
                .snapshot
                .blocks
                .iter()
                .find(|block| block.variable_name.as_deref() == Some(&format!("probe_{index}")))
                .ok_or_else(|| std::io::Error::other("missing transfer probe block"))?;
            assert_eq!(boundary_effect_wire_value(probe.boundary_effect), expected);
            if let Some(expected_control) = row["controlBoundaryEffect"].as_str() {
                let control = graph
                    .snapshot
                    .blocks
                    .iter()
                    .find(|block| {
                        block.variable_name.as_deref() == Some(&format!("control_{index}"))
                    })
                    .ok_or_else(|| std::io::Error::other("missing transfer control block"))?;
                assert_eq!(
                    boundary_effect_wire_value(control.boundary_effect),
                    expected_control
                );
            }
        }
        Ok(())
    }

    #[test]
    fn source_cfg_prefix_suffix_fact_preserves_explicit_concat_utf16_length() {
        let facts = prefix_suffix_type_facts("카드-", "-활성");

        assert_eq!(facts.min_len, Some(6));
        assert_eq!(facts.prefix.as_deref(), Some("카드-"));
        assert_eq!(facts.suffix.as_deref(), Some("-활성"));
    }

    #[test]
    fn captures_same_file_helper_return_facts_for_source_cfg() -> Result<(), String> {
        let source = [
            "type Status = \"idle\" | \"busy\" | \"error\";",
            "function resolveStatusClass(status: Status): string {",
            "  switch (status) {",
            "    case \"idle\": return \"state-idle\";",
            "    case \"busy\": return \"state-busy\";",
            "    case \"error\": return \"state-error\";",
            "    default: return \"state-idle\";",
            "  }",
            "}",
            "export function Card(status: Status) {",
            "  const size = resolveStatusClass(status);",
            "  return cx(size);",
            "}",
            "",
        ]
        .join("\n");
        let Some(reference) = source.rfind("size") else {
            return Err("fixture contains size reference".to_string());
        };
        let Some(graph) = summarize_omena_bridge_source_control_flow_graph_for_source_language(
            "/fake/ws/src/Card.tsx",
            source.as_str(),
            Some("typescriptreact"),
            "size",
            reference,
        ) else {
            return Err("fixture should produce CFG".to_string());
        };

        let values = graph
            .snapshot
            .blocks
            .iter()
            .find(|block| block.variable_name.as_deref() == Some("size"))
            .and_then(|block| block.facts.as_ref())
            .and_then(|facts| facts.values.clone())
            .unwrap_or_default();
        assert_eq!(values, vec!["state-busy", "state-error", "state-idle"]);
        Ok(())
    }

    #[test]
    fn source_cfg_serializes_symbol_ordinals_without_raw_symbol_ids() -> Result<(), String> {
        let source = [
            "export function Card() {",
            "  const size = \"card\";",
            "  return cx(size);",
            "}",
            "",
        ]
        .join("\n");
        let Some(reference) = source.rfind("size") else {
            return Err("fixture contains size reference".to_string());
        };
        let Some(graph) = summarize_omena_bridge_source_control_flow_graph_for_source_language(
            "/fake/ws/src/Card.tsx",
            source.as_str(),
            Some("typescriptreact"),
            "size",
            reference,
        ) else {
            return Err("fixture should produce CFG".to_string());
        };

        let value = serde_json::to_value(&graph).map_err(|error| error.to_string())?;
        assert!(value.pointer("/binding/symbolOrdinal").is_some());
        assert!(value.pointer("/snapshot/blocks/1/symbolOrdinal").is_some());
        let serialized = serde_json::to_string(&value).map_err(|error| error.to_string())?;
        assert!(!serialized.contains("SymbolId"));
        Ok(())
    }
}
