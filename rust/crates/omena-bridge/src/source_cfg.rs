use oxc_ast::ast::{
    ArrayExpressionElement, ArrowFunctionExpression, AssignmentOperator, AssignmentTarget,
    AssignmentTargetMaybeDefault, BinaryOperator, BindingIdentifier, BindingPattern,
    CallExpression, Declaration, ExportDefaultDeclarationKind, Expression, ForStatementInit,
    ForStatementLeft, FormalParameters, FunctionBody, IdentifierReference, IfStatement,
    LabeledStatement, LogicalExpression, ObjectPropertyKind, Program, SimpleAssignmentTarget,
    Statement, SwitchCase, SwitchStatement, TryStatement, VariableDeclaration,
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

#[derive(Clone)]
enum SourceFlowNode<'a> {
    Assignment {
        binding: Option<SourceFlowBindingRefV0>,
        expression: Option<&'a Expression<'a>>,
    },
    CompoundAppend {
        binding: Option<SourceFlowBindingRefV0>,
        rhs: &'a Expression<'a>,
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
        reference_in_catch: bool,
        reference_in_finally: bool,
    },
    Loop {
        body_nodes: Vec<SourceFlowNode<'a>>,
    },
    Continue,
    Break,
    Throw,
    Terminate,
}

#[derive(Clone, Copy)]
enum LocalCalleeBody<'a> {
    Block(&'a FunctionBody<'a>),
    Arrow(&'a ArrowFunctionExpression<'a>),
}

struct SourceFlowLoweringContext<'a> {
    scoping: &'a Scoping,
    local_callees: BTreeMap<usize, (&'a FormalParameters<'a>, LocalCalleeBody<'a>)>,
    closure_mutated_bindings: Vec<SourceFlowBindingRefV0>,
}

const MAX_LOCAL_CALLEE_SUMMARY_DEPTH: usize = 4;

type SourceFlowBlockMetadataV0 = (
    Option<SourceFlowBindingRefV0>,
    Option<&'static str>,
    Option<StringTypeFactsV2>,
    ClassBoundaryEffectV0,
);

pub fn summarize_omena_bridge_source_control_flow_graph_for_source_language(
    source_path: &str,
    source: &str,
    source_language: Option<&str>,
    variable_name: &str,
    reference_byte_offset: usize,
) -> Option<SourceControlFlowGraphCaptureV0> {
    crate::source_syntax::summarize_source_control_flow_graph_with_semantic(
        source_path,
        source,
        source_language,
        variable_name,
        reference_byte_offset,
    )
}

pub(crate) fn summarize_source_control_flow_graph_from_program<'a>(
    program: &'a Program<'a>,
    scoping: &'a Scoping,
    variable_name: &str,
    reference_byte_offset: usize,
) -> Option<SourceControlFlowGraphCaptureV0> {
    if variable_name.contains('.') {
        return None;
    }

    let reference_binding =
        reference_binding_for_offset(program, scoping, variable_name, reference_byte_offset)?;

    let container = statement_container_for_reference(&program.body, reference_byte_offset);
    let lowering_ctx = build_lowering_context(&program.body, container, scoping);
    let nodes = build_flow_nodes(container, &lowering_ctx, reference_byte_offset);
    Some(SourceControlFlowGraphCaptureV0 {
        schema_version: "0",
        product: "omena-bridge.source-control-flow-graph",
        variable_name: reference_binding.name.clone(),
        binding: reference_binding,
        reference_byte_offset,
        snapshot: SourceFlowBlockGraphSnapshotBuilder::new(&program.body, scoping)
            .build(nodes.as_slice()),
    })
}

pub(crate) fn summarize_source_class_site_expression_value_from_program<'a>(
    program: &'a Program<'a>,
    scoping: &'a Scoping,
    expression: &'a Expression<'a>,
) -> SourceClassSiteExpressionValueV0 {
    let reference_byte_offset = expression.span().start as usize;
    let container = statement_container_for_reference(&program.body, reference_byte_offset);
    let lowering_ctx = build_lowering_context(&program.body, container, scoping);
    let nodes = build_flow_nodes(container, &lowering_ctx, reference_byte_offset);
    let snapshot =
        SourceFlowBlockGraphSnapshotBuilder::new(&program.body, scoping).build(nodes.as_slice());
    let facts = expression_type_facts(expression, &program.body, scoping, &snapshot.blocks);
    SourceClassSiteExpressionValueV0 {
        ordered_word: facts.as_ref().and_then(ordered_word_for_type_facts),
        boundary_effect: class_boundary_effect_for_expression(expression),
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

fn statement_container_for_reference<'a>(
    statements: &'a oxc_allocator::Vec<'a, Statement<'a>>,
    reference_byte_offset: usize,
) -> &'a oxc_allocator::Vec<'a, Statement<'a>> {
    find_function_body_statements_containing_reference(statements, reference_byte_offset)
        .unwrap_or(statements)
}

fn find_function_body_statements_containing_reference<'a>(
    statements: &'a oxc_allocator::Vec<'a, Statement<'a>>,
    reference_byte_offset: usize,
) -> Option<&'a oxc_allocator::Vec<'a, Statement<'a>>> {
    for statement in statements {
        if let Some(body) = function_body_for_statement(statement)
            && span_contains(body.span, reference_byte_offset)
        {
            return find_function_body_statements_containing_reference(
                &body.statements,
                reference_byte_offset,
            )
            .or(Some(&body.statements));
        }
    }
    None
}

fn function_body_for_statement<'a>(statement: &'a Statement<'a>) -> Option<&'a FunctionBody<'a>> {
    match statement {
        Statement::FunctionDeclaration(function) => function.body.as_deref(),
        Statement::ExportDeclaration(export) => {
            if let Declaration::FunctionDeclaration(function) = &export.declaration {
                function.body.as_deref()
            } else {
                None
            }
        }
        Statement::ExportDefaultDeclaration(export) => {
            if let ExportDefaultDeclarationKind::FunctionDeclaration(function) = &export.declaration
            {
                function.body.as_deref()
            } else {
                None
            }
        }
        _ => None,
    }
}

fn build_lowering_context<'a>(
    root_statements: &'a oxc_allocator::Vec<'a, Statement<'a>>,
    container: &'a oxc_allocator::Vec<'a, Statement<'a>>,
    scoping: &'a Scoping,
) -> SourceFlowLoweringContext<'a> {
    let mut local_callees = collect_local_callees(root_statements);
    local_callees.extend(collect_local_callees(container));
    let closure_mutated_bindings = scan_closure_mutated_bindings(container, scoping, false)
        .into_values()
        .collect();

    SourceFlowLoweringContext {
        scoping,
        local_callees,
        closure_mutated_bindings,
    }
}

fn collect_local_callees<'a>(
    statements: &'a [Statement<'a>],
) -> BTreeMap<usize, (&'a FormalParameters<'a>, LocalCalleeBody<'a>)> {
    let mut out = BTreeMap::new();
    for statement in statements {
        match statement {
            Statement::FunctionDeclaration(function) => {
                if let (Some(id), Some(body)) = (&function.id, function.body.as_deref())
                    && let Some(symbol_id) = binding_identifier_symbol_id(id)
                {
                    out.insert(
                        symbol_id.index(),
                        (function.params.as_ref(), LocalCalleeBody::Block(body)),
                    );
                }
            }
            Statement::ExportDeclaration(export) => {
                if let Declaration::FunctionDeclaration(function) = &export.declaration
                    && let (Some(id), Some(body)) = (&function.id, function.body.as_deref())
                    && let Some(symbol_id) = binding_identifier_symbol_id(id)
                {
                    out.insert(
                        symbol_id.index(),
                        (function.params.as_ref(), LocalCalleeBody::Block(body)),
                    );
                } else if let Declaration::VariableDeclaration(declaration) = &export.declaration {
                    out.extend(collect_variable_declaration_callees(declaration));
                }
            }
            Statement::VariableDeclaration(declaration) => {
                out.extend(collect_variable_declaration_callees(declaration));
            }
            Statement::BlockStatement(block) => {
                out.extend(collect_local_callees(&block.body));
            }
            _ => {}
        }
    }
    out
}

fn collect_variable_declaration_callees<'a>(
    declaration: &'a VariableDeclaration<'a>,
) -> BTreeMap<usize, (&'a FormalParameters<'a>, LocalCalleeBody<'a>)> {
    let mut out = BTreeMap::new();
    for declarator in &declaration.declarations {
        let Some(identifier) = binding_pattern_identifier(&declarator.id) else {
            continue;
        };
        let Some(symbol_id) = binding_identifier_symbol_id(identifier) else {
            continue;
        };
        let Some(init) = declarator.init.as_ref().map(transparent_expression) else {
            continue;
        };
        match init {
            Expression::ArrowFunctionExpression(arrow) => {
                out.insert(
                    symbol_id.index(),
                    (arrow.params.as_ref(), LocalCalleeBody::Arrow(arrow)),
                );
            }
            Expression::FunctionExpression(function) => {
                if let Some(body) = function.body.as_deref() {
                    out.insert(
                        symbol_id.index(),
                        (function.params.as_ref(), LocalCalleeBody::Block(body)),
                    );
                }
            }
            _ => {}
        }
    }
    out
}

fn scan_closure_mutated_bindings(
    statements: &[Statement<'_>],
    scoping: &Scoping,
    inside_nested_function: bool,
) -> BTreeMap<usize, SourceFlowBindingRefV0> {
    let mut out = BTreeMap::new();
    for statement in statements {
        out.extend(scan_closure_mutated_in_statement(
            statement,
            scoping,
            inside_nested_function,
        ));
    }
    out
}

fn scan_closure_mutated_in_statement(
    statement: &Statement<'_>,
    scoping: &Scoping,
    inside_nested_function: bool,
) -> BTreeMap<usize, SourceFlowBindingRefV0> {
    let mut out = BTreeMap::new();
    match statement {
        Statement::BlockStatement(block) => {
            out.extend(scan_closure_mutated_bindings(
                &block.body,
                scoping,
                inside_nested_function,
            ));
        }
        Statement::FunctionDeclaration(function) => {
            if let Some(body) = function.body.as_deref() {
                out.extend(scan_closure_mutated_bindings(
                    &body.statements,
                    scoping,
                    true,
                ));
            }
        }
        Statement::ExportDeclaration(export) => match &export.declaration {
            Declaration::FunctionDeclaration(function) => {
                if let Some(body) = function.body.as_deref() {
                    out.extend(scan_closure_mutated_bindings(
                        &body.statements,
                        scoping,
                        true,
                    ));
                }
            }
            Declaration::VariableDeclaration(declaration) => {
                for declarator in &declaration.declarations {
                    if let Some(init) = &declarator.init {
                        out.extend(scan_closure_mutated_in_expression(
                            init,
                            scoping,
                            inside_nested_function,
                        ));
                    }
                }
            }
            _ => {}
        },
        Statement::VariableDeclaration(declaration) => {
            for declarator in &declaration.declarations {
                if let Some(init) = &declarator.init {
                    out.extend(scan_closure_mutated_in_expression(
                        init,
                        scoping,
                        inside_nested_function,
                    ));
                }
            }
        }
        Statement::ExpressionStatement(expr_stmt) => {
            out.extend(scan_closure_mutated_in_expression(
                &expr_stmt.expression,
                scoping,
                inside_nested_function,
            ));
        }
        Statement::IfStatement(if_stmt) => {
            out.extend(scan_closure_mutated_in_expression(
                &if_stmt.test,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_statement(
                &if_stmt.consequent,
                scoping,
                inside_nested_function,
            ));
            if let Some(alt) = &if_stmt.alternate {
                out.extend(scan_closure_mutated_in_statement(
                    alt,
                    scoping,
                    inside_nested_function,
                ));
            }
        }
        Statement::WhileStatement(while_stmt) => {
            out.extend(scan_closure_mutated_in_expression(
                &while_stmt.test,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_statement(
                &while_stmt.body,
                scoping,
                inside_nested_function,
            ));
        }
        Statement::DoWhileStatement(do_stmt) => {
            out.extend(scan_closure_mutated_in_statement(
                &do_stmt.body,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_expression(
                &do_stmt.test,
                scoping,
                inside_nested_function,
            ));
        }
        Statement::ForStatement(for_stmt) => {
            if let Some(init) = &for_stmt.init {
                match init {
                    ForStatementInit::VariableDeclaration(declaration) => {
                        for declarator in &declaration.declarations {
                            if let Some(expr) = &declarator.init {
                                out.extend(scan_closure_mutated_in_expression(
                                    expr,
                                    scoping,
                                    inside_nested_function,
                                ));
                            }
                        }
                    }
                    _ => {
                        if let Some(expr) = init.as_expression() {
                            out.extend(scan_closure_mutated_in_expression(
                                expr,
                                scoping,
                                inside_nested_function,
                            ));
                        }
                    }
                }
            }
            if let Some(test) = &for_stmt.test {
                out.extend(scan_closure_mutated_in_expression(
                    test,
                    scoping,
                    inside_nested_function,
                ));
            }
            if let Some(update) = &for_stmt.update {
                out.extend(scan_closure_mutated_in_expression(
                    update,
                    scoping,
                    inside_nested_function,
                ));
            }
            out.extend(scan_closure_mutated_in_statement(
                &for_stmt.body,
                scoping,
                inside_nested_function,
            ));
        }
        Statement::ForInStatement(for_in) => {
            out.extend(scan_closure_mutated_in_expression(
                &for_in.right,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_statement(
                &for_in.body,
                scoping,
                inside_nested_function,
            ));
        }
        Statement::ForOfStatement(for_of) => {
            out.extend(scan_closure_mutated_in_expression(
                &for_of.right,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_statement(
                &for_of.body,
                scoping,
                inside_nested_function,
            ));
        }
        Statement::SwitchStatement(switch_stmt) => {
            out.extend(scan_closure_mutated_in_expression(
                &switch_stmt.discriminant,
                scoping,
                inside_nested_function,
            ));
            for case in &switch_stmt.cases {
                if let Some(test) = &case.test {
                    out.extend(scan_closure_mutated_in_expression(
                        test,
                        scoping,
                        inside_nested_function,
                    ));
                }
                out.extend(scan_closure_mutated_bindings(
                    &case.consequent,
                    scoping,
                    inside_nested_function,
                ));
            }
        }
        Statement::TryStatement(try_stmt) => {
            out.extend(scan_closure_mutated_bindings(
                &try_stmt.block.body,
                scoping,
                inside_nested_function,
            ));
            if let Some(handler) = &try_stmt.handler {
                out.extend(scan_closure_mutated_bindings(
                    &handler.body.body,
                    scoping,
                    inside_nested_function,
                ));
            }
            if let Some(finalizer) = &try_stmt.finalizer {
                out.extend(scan_closure_mutated_bindings(
                    &finalizer.body,
                    scoping,
                    inside_nested_function,
                ));
            }
        }
        Statement::ReturnStatement(ret) => {
            if let Some(arg) = &ret.argument {
                out.extend(scan_closure_mutated_in_expression(
                    arg,
                    scoping,
                    inside_nested_function,
                ));
            }
        }
        Statement::ThrowStatement(throw_stmt) => {
            out.extend(scan_closure_mutated_in_expression(
                &throw_stmt.argument,
                scoping,
                inside_nested_function,
            ));
        }
        Statement::LabeledStatement(labeled) => {
            out.extend(scan_closure_mutated_in_statement(
                &labeled.body,
                scoping,
                inside_nested_function,
            ));
        }
        _ => {}
    }
    out
}

fn scan_closure_mutated_in_expression(
    expression: &Expression<'_>,
    scoping: &Scoping,
    inside_nested_function: bool,
) -> BTreeMap<usize, SourceFlowBindingRefV0> {
    let mut out = BTreeMap::new();
    match expression {
        Expression::ArrowFunctionExpression(arrow) => {
            if let Some(expr) = arrow.body.as_expression() {
                out.extend(scan_closure_mutated_in_expression(expr, scoping, true));
            } else if let Some(body) = arrow.body.as_function_body() {
                out.extend(scan_closure_mutated_bindings(
                    &body.statements,
                    scoping,
                    true,
                ));
            }
        }
        Expression::FunctionExpression(function) => {
            if let Some(body) = function.body.as_deref() {
                out.extend(scan_closure_mutated_bindings(
                    &body.statements,
                    scoping,
                    true,
                ));
            }
        }
        Expression::AssignmentExpression(assignment) => {
            if inside_nested_function {
                for node in collect_assignment_target_opaque_only(&assignment.left, scoping, "") {
                    if let SourceFlowNode::OpaqueEffect {
                        binding: Some(binding),
                        ..
                    } = node
                    {
                        out.insert(binding.symbol_ordinal, binding);
                    }
                }
            }
            out.extend(scan_closure_mutated_in_expression(
                &assignment.right,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::UpdateExpression(update) => {
            if inside_nested_function
                && let SimpleAssignmentTarget::AssignmentTargetIdentifier(identifier) =
                    &update.argument
                && let Some(binding) = binding_ref_from_reference(scoping, identifier)
            {
                out.insert(binding.symbol_ordinal, binding);
            }
        }
        Expression::ParenthesizedExpression(expr) => {
            out.extend(scan_closure_mutated_in_expression(
                &expr.expression,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::TSAsExpression(expr) => {
            out.extend(scan_closure_mutated_in_expression(
                &expr.expression,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::TSSatisfiesExpression(expr) => {
            out.extend(scan_closure_mutated_in_expression(
                &expr.expression,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::TSTypeAssertion(expr) => {
            out.extend(scan_closure_mutated_in_expression(
                &expr.expression,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::TSNonNullExpression(expr) => {
            out.extend(scan_closure_mutated_in_expression(
                &expr.expression,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::TSInstantiationExpression(expr) => {
            out.extend(scan_closure_mutated_in_expression(
                &expr.expression,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::CallExpression(call) => {
            out.extend(scan_closure_mutated_in_expression(
                &call.callee,
                scoping,
                inside_nested_function,
            ));
            for arg in &call.arguments {
                if let Some(expr) = argument_expression(arg) {
                    out.extend(scan_closure_mutated_in_expression(
                        expr,
                        scoping,
                        inside_nested_function,
                    ));
                }
            }
        }
        Expression::NewExpression(new_expr) => {
            out.extend(scan_closure_mutated_in_expression(
                &new_expr.callee,
                scoping,
                inside_nested_function,
            ));
            for arg in &new_expr.arguments {
                if let Some(expr) = argument_expression(arg) {
                    out.extend(scan_closure_mutated_in_expression(
                        expr,
                        scoping,
                        inside_nested_function,
                    ));
                }
            }
        }
        Expression::LogicalExpression(logical) => {
            out.extend(scan_closure_mutated_in_expression(
                &logical.left,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_expression(
                &logical.right,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::ConditionalExpression(conditional) => {
            out.extend(scan_closure_mutated_in_expression(
                &conditional.test,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_expression(
                &conditional.consequent,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_expression(
                &conditional.alternate,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::SequenceExpression(seq) => {
            for expr in &seq.expressions {
                out.extend(scan_closure_mutated_in_expression(
                    expr,
                    scoping,
                    inside_nested_function,
                ));
            }
        }
        Expression::BinaryExpression(bin) => {
            out.extend(scan_closure_mutated_in_expression(
                &bin.left,
                scoping,
                inside_nested_function,
            ));
            out.extend(scan_closure_mutated_in_expression(
                &bin.right,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::UnaryExpression(unary) => {
            out.extend(scan_closure_mutated_in_expression(
                &unary.argument,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::AwaitExpression(await_expr) => {
            out.extend(scan_closure_mutated_in_expression(
                &await_expr.argument,
                scoping,
                inside_nested_function,
            ));
        }
        Expression::YieldExpression(yield_expr) => {
            if let Some(arg) = &yield_expr.argument {
                out.extend(scan_closure_mutated_in_expression(
                    arg,
                    scoping,
                    inside_nested_function,
                ));
            }
        }
        Expression::ArrayExpression(arr) => {
            for el in &arr.elements {
                match el {
                    ArrayExpressionElement::SpreadElement(spread) => {
                        out.extend(scan_closure_mutated_in_expression(
                            &spread.argument,
                            scoping,
                            inside_nested_function,
                        ));
                    }
                    ArrayExpressionElement::Elision(_) => {}
                    _ => {
                        if let Some(expr) = el.as_expression() {
                            out.extend(scan_closure_mutated_in_expression(
                                expr,
                                scoping,
                                inside_nested_function,
                            ));
                        }
                    }
                }
            }
        }
        Expression::ObjectExpression(obj) => {
            for prop in &obj.properties {
                if let Some(key) = prop.key().and_then(|key| key.as_expression()) {
                    out.extend(scan_closure_mutated_in_expression(
                        key,
                        scoping,
                        inside_nested_function,
                    ));
                }
                match prop {
                    ObjectPropertyKind::MethodProperty(method) => {
                        if let Some(body) = method.value.body.as_deref() {
                            out.extend(scan_closure_mutated_bindings(
                                &body.statements,
                                scoping,
                                true,
                            ));
                        }
                    }
                    ObjectPropertyKind::ObjectProperty(property) => {
                        out.extend(scan_closure_mutated_in_expression(
                            &property.value,
                            scoping,
                            inside_nested_function,
                        ));
                    }
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        out.extend(scan_closure_mutated_in_expression(
                            &spread.argument,
                            scoping,
                            inside_nested_function,
                        ));
                    }
                }
            }
        }
        Expression::TemplateLiteral(template) => {
            for expr in &template.expressions {
                out.extend(scan_closure_mutated_in_expression(
                    expr,
                    scoping,
                    inside_nested_function,
                ));
            }
        }
        _ => {}
    }
    out
}

fn build_flow_nodes<'a>(
    statements: &'a [Statement<'a>],
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    reference_byte_offset: usize,
) -> Vec<SourceFlowNode<'a>> {
    let active_callees = BTreeSet::new();
    build_flow_nodes_inner(
        statements,
        lowering_ctx,
        reference_byte_offset,
        &active_callees,
        0,
    )
}

fn build_flow_nodes_inner<'a>(
    statements: &'a [Statement<'a>],
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    reference_byte_offset: usize,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut nodes = Vec::new();

    for statement in statements {
        if span_start(statement.span()) >= reference_byte_offset {
            break;
        }
        if matches!(statement, Statement::FunctionDeclaration(_)) {
            continue;
        }

        match statement {
            Statement::BlockStatement(block) => {
                nodes.extend(build_flow_nodes_inner(
                    &block.body,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                ));
                if span_contains(block.span, reference_byte_offset) {
                    break;
                }
            }
            Statement::IfStatement(if_statement) => {
                if span_contains(if_statement.test.span(), reference_byte_offset) {
                    break;
                }
                nodes.extend(collect_expression_effects(
                    &if_statement.test,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
                let reference_location =
                    locate_reference_in_if(if_statement, reference_byte_offset);
                nodes.push(SourceFlowNode::Branch {
                    then_nodes: build_flow_nodes_for_statement(
                        &if_statement.consequent,
                        lowering_ctx,
                        branch_reference_offset(reference_location, "then", reference_byte_offset),
                        active_callees,
                        callee_depth,
                    ),
                    else_nodes: if_statement
                        .alternate
                        .as_ref()
                        .map(|alternate| {
                            build_flow_nodes_for_statement(
                                alternate,
                                lowering_ctx,
                                branch_reference_offset(
                                    reference_location,
                                    "else",
                                    reference_byte_offset,
                                ),
                                active_callees,
                                callee_depth,
                            )
                        })
                        .unwrap_or_default(),
                });
                if reference_location != "after" {
                    break;
                }
            }
            Statement::WhileStatement(while_statement) => {
                let mut body_nodes = Vec::new();
                if !span_contains(while_statement.test.span(), reference_byte_offset) {
                    body_nodes.extend(collect_expression_effects(
                        &while_statement.test,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                }
                body_nodes.extend(build_loop_body_nodes(
                    &while_statement.body,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                ));
                nodes.push(SourceFlowNode::Loop { body_nodes });
                if span_contains(while_statement.span, reference_byte_offset) {
                    break;
                }
            }
            Statement::ForStatement(for_statement) => {
                if let Some(init) = &for_statement.init {
                    if span_contains(init.span(), reference_byte_offset) {
                        break;
                    }
                    match init {
                        ForStatementInit::VariableDeclaration(declaration) => {
                            nodes.extend(assignment_nodes_for_variable_declaration(
                                declaration,
                                lowering_ctx,
                                active_callees,
                                callee_depth,
                            ));
                        }
                        _ => {
                            if let Some(expr) = init.as_expression() {
                                nodes.extend(collect_expression_effects(
                                    expr,
                                    lowering_ctx,
                                    active_callees,
                                    callee_depth,
                                ));
                            }
                        }
                    }
                }
                let mut body_nodes = Vec::new();
                if let Some(test) = &for_statement.test
                    && !span_contains(test.span(), reference_byte_offset)
                {
                    body_nodes.extend(collect_expression_effects(
                        test,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                }
                body_nodes.extend(build_loop_body_nodes(
                    &for_statement.body,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                ));
                if let Some(update) = &for_statement.update
                    && !span_contains(update.span(), reference_byte_offset)
                {
                    body_nodes.extend(collect_expression_effects(
                        update,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                }
                nodes.push(SourceFlowNode::Loop { body_nodes });
                if span_contains(for_statement.span, reference_byte_offset) {
                    break;
                }
            }
            Statement::DoWhileStatement(do_statement) => {
                let mut body_nodes = build_loop_body_nodes(
                    &do_statement.body,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                );
                if !span_contains(do_statement.test.span(), reference_byte_offset) {
                    body_nodes.extend(collect_expression_effects(
                        &do_statement.test,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                }
                if !span_contains(do_statement.body.span(), reference_byte_offset) {
                    // `do { ... } while (...)` executes its body at least once before exit.
                    nodes.extend(build_flow_nodes_for_statement(
                        &do_statement.body,
                        lowering_ctx,
                        usize::MAX,
                        active_callees,
                        callee_depth,
                    ));
                }
                nodes.push(SourceFlowNode::Loop { body_nodes });
                if span_contains(do_statement.span, reference_byte_offset) {
                    break;
                }
            }
            Statement::ForInStatement(for_in) => {
                if span_contains(for_in.right.span(), reference_byte_offset) {
                    break;
                }
                nodes.extend(collect_expression_effects(
                    &for_in.right,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
                let mut body_nodes =
                    opaque_effects_for_for_left(&for_in.left, lowering_ctx.scoping);
                body_nodes.extend(build_loop_body_nodes(
                    &for_in.body,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                ));
                nodes.push(SourceFlowNode::Loop { body_nodes });
                if span_contains(for_in.span, reference_byte_offset) {
                    break;
                }
            }
            Statement::ForOfStatement(for_of) => {
                if span_contains(for_of.right.span(), reference_byte_offset) {
                    break;
                }
                nodes.extend(collect_expression_effects(
                    &for_of.right,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
                let mut body_nodes =
                    opaque_effects_for_for_left(&for_of.left, lowering_ctx.scoping);
                body_nodes.extend(build_loop_body_nodes(
                    &for_of.body,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                ));
                nodes.push(SourceFlowNode::Loop { body_nodes });
                if span_contains(for_of.span, reference_byte_offset) {
                    break;
                }
            }
            Statement::SwitchStatement(switch_statement) => {
                nodes.extend(build_flow_nodes_for_switch(
                    switch_statement,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                ));
                if span_contains(switch_statement.span, reference_byte_offset) {
                    break;
                }
            }
            Statement::TryStatement(try_statement) => {
                nodes.extend(build_flow_nodes_for_try(
                    try_statement,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                ));
                if span_contains(try_statement.span, reference_byte_offset) {
                    break;
                }
            }
            Statement::LabeledStatement(labeled) => {
                nodes.extend(build_flow_nodes_for_labeled(
                    labeled,
                    lowering_ctx,
                    reference_byte_offset,
                    active_callees,
                    callee_depth,
                ));
                if span_contains(labeled.body.span(), reference_byte_offset) {
                    break;
                }
            }
            _ if span_contains(statement.span(), reference_byte_offset) => break,
            Statement::ContinueStatement(_) => {
                nodes.push(SourceFlowNode::Continue);
                break;
            }
            Statement::BreakStatement(_) => {
                nodes.push(SourceFlowNode::Break);
                break;
            }
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    nodes.extend(collect_expression_effects(
                        arg,
                        lowering_ctx,
                        active_callees,
                        callee_depth,
                    ));
                }
                nodes.push(SourceFlowNode::Terminate);
                break;
            }
            Statement::ThrowStatement(throw_stmt) => {
                nodes.extend(collect_expression_effects(
                    &throw_stmt.argument,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
                nodes.push(SourceFlowNode::Throw);
                break;
            }
            _ => nodes.extend(assignment_nodes_for_statement(
                statement,
                lowering_ctx,
                active_callees,
                callee_depth,
            )),
        }
    }

    nodes
}

fn build_flow_nodes_for_switch<'a>(
    switch_statement: &'a SwitchStatement<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    reference_byte_offset: usize,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    if span_contains(switch_statement.discriminant.span(), reference_byte_offset) {
        return Vec::new();
    }
    let mut nodes = collect_expression_effects(
        &switch_statement.discriminant,
        lowering_ctx,
        active_callees,
        callee_depth,
    );
    let has_default = switch_statement
        .cases
        .iter()
        .any(|case| case.test.is_none());
    let mut case_branches = Vec::new();
    for case in &switch_statement.cases {
        let stop_offset = if span_contains(case.span, reference_byte_offset) {
            reference_byte_offset
        } else {
            usize::MAX
        };
        let mut branch = Vec::new();
        if let Some(test) = &case.test
            && !span_contains(test.span(), reference_byte_offset)
        {
            branch.extend(collect_expression_effects(
                test,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        branch.extend(build_flow_nodes_inner(
            &case.consequent,
            lowering_ctx,
            stop_offset,
            active_callees,
            callee_depth,
        ));
        // Strip switch-local `Break` so control rejoins after the switch rather than breaking an outer loop.
        branch.retain(|node| !matches!(node, SourceFlowNode::Break));
        case_branches.push(branch);
    }
    nodes.extend(fold_multiway_branches(case_branches, !has_default));
    nodes
}

fn fold_multiway_branches<'a>(
    mut branches: Vec<Vec<SourceFlowNode<'a>>>,
    include_empty_fallthrough: bool,
) -> Vec<SourceFlowNode<'a>> {
    branches.reverse();
    let mut acc: Option<Vec<SourceFlowNode<'a>>> = include_empty_fallthrough.then(Vec::new);
    for branch in branches {
        acc = Some(match acc {
            None => branch,
            Some(else_nodes) => vec![SourceFlowNode::Branch {
                then_nodes: branch,
                else_nodes,
            }],
        });
    }
    acc.unwrap_or_default()
}

fn build_flow_nodes_for_try<'a>(
    try_statement: &'a TryStatement<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    reference_byte_offset: usize,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    let mut nodes = Vec::new();
    if span_contains(try_statement.block.span, reference_byte_offset) {
        nodes.extend(build_flow_nodes_inner(
            &try_statement.block.body,
            lowering_ctx,
            reference_byte_offset,
            active_callees,
            callee_depth,
        ));
        return nodes;
    }

    let try_nodes = build_flow_nodes_inner(
        &try_statement.block.body,
        lowering_ctx,
        usize::MAX,
        active_callees,
        callee_depth,
    );

    let reference_in_catch = try_statement
        .handler
        .as_ref()
        .is_some_and(|handler| span_contains(handler.span, reference_byte_offset));
    let reference_in_finally = try_statement
        .finalizer
        .as_ref()
        .is_some_and(|finalizer| span_contains(finalizer.span, reference_byte_offset));

    let catch_nodes = try_statement.handler.as_ref().map(|handler| {
        let mut catch_nodes = Vec::new();
        if let Some(param) = &handler.param {
            catch_nodes.extend(collect_opaque_binding_pattern_effects(
                &param.pattern,
                "catchParameter",
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        let catch_stop = if span_contains(handler.body.span, reference_byte_offset) {
            reference_byte_offset
        } else {
            usize::MAX
        };
        catch_nodes.extend(build_flow_nodes_inner(
            &handler.body.body,
            lowering_ctx,
            catch_stop,
            active_callees,
            callee_depth,
        ));
        catch_nodes
    });

    let finally_nodes = if reference_in_catch {
        Vec::new()
    } else if let Some(finalizer) = &try_statement.finalizer {
        let finally_stop = if span_contains(finalizer.span, reference_byte_offset) {
            reference_byte_offset
        } else {
            usize::MAX
        };
        build_flow_nodes_inner(
            &finalizer.body,
            lowering_ctx,
            finally_stop,
            active_callees,
            callee_depth,
        )
    } else {
        Vec::new()
    };

    let (try_nodes, catch_nodes) = if reference_in_finally {
        (
            strip_trailing_terminates(try_nodes),
            catch_nodes.map(strip_trailing_terminates),
        )
    } else {
        (try_nodes, catch_nodes)
    };

    nodes.push(SourceFlowNode::Try {
        try_nodes,
        catch_nodes,
        finally_nodes,
        reference_in_catch,
        reference_in_finally,
    });
    nodes
}

fn strip_trailing_terminates<'a>(nodes: Vec<SourceFlowNode<'a>>) -> Vec<SourceFlowNode<'a>> {
    let mut cleaned = Vec::with_capacity(nodes.len());
    for node in nodes {
        cleaned.push(match node {
            SourceFlowNode::Branch {
                then_nodes,
                else_nodes,
            } => SourceFlowNode::Branch {
                then_nodes: strip_trailing_terminates(then_nodes),
                else_nodes: strip_trailing_terminates(else_nodes),
            },
            SourceFlowNode::Try {
                try_nodes,
                catch_nodes,
                finally_nodes,
                reference_in_catch,
                reference_in_finally,
            } => SourceFlowNode::Try {
                try_nodes: strip_trailing_terminates(try_nodes),
                catch_nodes: catch_nodes.map(strip_trailing_terminates),
                finally_nodes: strip_trailing_terminates(finally_nodes),
                reference_in_catch,
                reference_in_finally,
            },
            other => other,
        });
    }
    while matches!(
        cleaned.as_slice(),
        [.., SourceFlowNode::Terminate | SourceFlowNode::Throw]
    ) {
        cleaned.truncate(cleaned.len() - 1);
    }
    cleaned
}

fn opaque_effects_for_for_left<'a>(
    left: &'a ForStatementLeft<'a>,
    scoping: &Scoping,
) -> Vec<SourceFlowNode<'a>> {
    let mut nodes = Vec::new();
    match left {
        ForStatementLeft::VariableDeclaration(declaration) => {
            for declarator in &declaration.declarations {
                nodes.extend(collect_binding_pattern_opaque_only(
                    &declarator.id,
                    "forInOfIteration",
                ));
            }
        }
        _ => {
            if let Some(target) = left.as_assignment_target() {
                nodes.extend(collect_assignment_target_opaque_only(
                    target,
                    scoping,
                    "forInOfIteration",
                ));
            }
        }
    }
    nodes
}

fn build_flow_nodes_for_statement<'a>(
    statement: &'a Statement<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    reference_byte_offset: usize,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    match statement {
        Statement::BlockStatement(block) => build_flow_nodes_inner(
            &block.body,
            lowering_ctx,
            reference_byte_offset,
            active_callees,
            callee_depth,
        ),
        _ => build_flow_nodes_inner(
            std::slice::from_ref(statement),
            lowering_ctx,
            reference_byte_offset,
            active_callees,
            callee_depth,
        ),
    }
}

fn build_loop_body_nodes<'a>(
    body: &'a Statement<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    reference_byte_offset: usize,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    if span_contains(body.span(), reference_byte_offset) {
        build_flow_nodes_for_statement(
            body,
            lowering_ctx,
            reference_byte_offset,
            active_callees,
            callee_depth,
        )
    } else {
        build_flow_nodes_for_statement(body, lowering_ctx, usize::MAX, active_callees, callee_depth)
    }
}

fn build_flow_nodes_for_labeled<'a>(
    labeled: &'a LabeledStatement<'a>,
    lowering_ctx: &SourceFlowLoweringContext<'a>,
    reference_byte_offset: usize,
    active_callees: &BTreeSet<usize>,
    callee_depth: usize,
) -> Vec<SourceFlowNode<'a>> {
    build_flow_nodes_for_statement(
        &labeled.body,
        lowering_ctx,
        reference_byte_offset,
        active_callees,
        callee_depth,
    )
}

fn locate_reference_in_if(
    statement: &IfStatement<'_>,
    reference_byte_offset: usize,
) -> &'static str {
    if span_contains(statement.consequent.span(), reference_byte_offset) {
        return "then";
    }
    if statement
        .alternate
        .as_ref()
        .is_some_and(|alternate| span_contains(alternate.span(), reference_byte_offset))
    {
        return "else";
    }
    "after"
}

fn branch_reference_offset(
    reference_location: &'static str,
    branch: &'static str,
    reference_byte_offset: usize,
) -> usize {
    if reference_location == branch {
        reference_byte_offset
    } else {
        usize::MAX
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
        Statement::BlockStatement(block) => build_flow_nodes_inner(
            &block.body,
            lowering_ctx,
            usize::MAX,
            active_callees,
            callee_depth,
        ),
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
                    if obj
                        .properties
                        .iter()
                        .all(|prop| matches!(prop, ObjectPropertyKind::ObjectProperty(property) if !property.key.is_computed())) =>
                {
                    Some(obj)
                }
                _ => None,
            });
            for prop in &object_pattern.properties {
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
        BindingPattern::AssignmentPattern(assignment_pattern) => {
            out.extend(collect_expression_effects(
                &assignment_pattern.right,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            if let Some(rhs_expr) = rhs {
                let then_nodes = collect_destructuring_binding_nodes(
                    &assignment_pattern.left,
                    Some(rhs_expr),
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                );
                let else_nodes = collect_destructuring_binding_nodes(
                    &assignment_pattern.left,
                    Some(&assignment_pattern.right),
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                );
                out.push(SourceFlowNode::Branch {
                    then_nodes,
                    else_nodes,
                });
            } else {
                out.extend(collect_opaque_binding_pattern_effects(
                    &assignment_pattern.left,
                    "destructuringBinding",
                    lowering_ctx,
                    active_callees,
                    callee_depth,
                ));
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
        BindingPattern::AssignmentPattern(assignment_pattern) => {
            out.extend(collect_expression_effects(
                &assignment_pattern.right,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            out.extend(collect_opaque_binding_pattern_effects(
                &assignment_pattern.left,
                reason,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
    }
    out
}

fn collect_binding_pattern_opaque_only<'a>(
    pattern: &'a BindingPattern<'a>,
    reason: &'static str,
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
                out.extend(collect_binding_pattern_opaque_only(element, reason));
            }
            if let Some(rest) = &array_pattern.rest {
                out.extend(collect_binding_pattern_opaque_only(&rest.argument, reason));
            }
        }
        BindingPattern::ObjectPattern(object_pattern) => {
            for prop in &object_pattern.properties {
                out.extend(collect_binding_pattern_opaque_only(&prop.value, reason));
            }
            if let Some(rest) = &object_pattern.rest {
                out.extend(collect_binding_pattern_opaque_only(&rest.argument, reason));
            }
        }
        BindingPattern::AssignmentPattern(assignment_pattern) => {
            out.extend(collect_binding_pattern_opaque_only(
                &assignment_pattern.left,
                reason,
            ));
        }
    }
    out
}

fn collect_assignment_target_opaque_only<'a>(
    target: &'a AssignmentTarget<'a>,
    scoping: &Scoping,
    reason: &'static str,
) -> Vec<SourceFlowNode<'a>> {
    let mut out = Vec::new();
    match target {
        AssignmentTarget::AssignmentTargetIdentifier(identifier) => {
            out.push(SourceFlowNode::OpaqueEffect {
                binding: binding_ref_from_reference(scoping, identifier),
                reason,
            });
        }
        AssignmentTarget::ArrayAssignmentTarget(array) => {
            for element in array
                .elements
                .iter()
                .filter_map(|element| element.as_assignment_target_maybe_default())
            {
                match element {
                    AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_default) => {
                        out.extend(collect_assignment_target_opaque_only(
                            &with_default.binding,
                            scoping,
                            reason,
                        ));
                    }
                    _ => {
                        if let Some(inner) = element.as_assignment_target() {
                            out.extend(collect_assignment_target_opaque_only(
                                inner, scoping, reason,
                            ));
                        }
                    }
                }
            }
            if let Some(rest) = &array.rest {
                out.extend(collect_assignment_target_opaque_only(
                    &rest.target,
                    scoping,
                    reason,
                ));
            }
        }
        AssignmentTarget::ObjectAssignmentTarget(object) => {
            for prop in &object.properties {
                match prop {
                    oxc_ast::ast::AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(
                        ident_prop,
                    ) => {
                        out.push(SourceFlowNode::OpaqueEffect {
                            binding: binding_ref_from_reference(scoping, &ident_prop.binding),
                            reason,
                        });
                    }
                    oxc_ast::ast::AssignmentTargetProperty::AssignmentTargetPropertyProperty(
                        nested,
                    ) => match &nested.binding {
                        AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_default) => {
                            out.extend(collect_assignment_target_opaque_only(
                                &with_default.binding,
                                scoping,
                                reason,
                            ));
                        }
                        _ => {
                            if let Some(inner) = nested.binding.as_assignment_target() {
                                out.extend(collect_assignment_target_opaque_only(
                                    inner, scoping, reason,
                                ));
                            }
                        }
                    },
                }
            }
            if let Some(rest) = &object.rest {
                out.extend(collect_assignment_target_opaque_only(
                    &rest.target,
                    scoping,
                    reason,
                ));
            }
        }
        _ => {}
    }
    out
}

fn collect_expression_effects<'a>(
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
        Expression::AssignmentExpression(assignment) => {
            out.extend(collect_expression_effects(
                &assignment.right,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
            match &assignment.left {
                AssignmentTarget::AssignmentTargetIdentifier(identifier) => {
                    let binding = binding_ref_from_reference(lowering_ctx.scoping, identifier);
                    match assignment.operator {
                        AssignmentOperator::Assign => {
                            out.push(SourceFlowNode::Assignment {
                                binding,
                                expression: Some(&assignment.right),
                            });
                        }
                        AssignmentOperator::Addition => {
                            out.push(SourceFlowNode::CompoundAppend {
                                binding,
                                rhs: &assignment.right,
                            });
                        }
                        AssignmentOperator::LogicalOr
                        | AssignmentOperator::LogicalAnd
                        | AssignmentOperator::LogicalNullish => {
                            out.push(SourceFlowNode::Branch {
                                then_nodes: vec![SourceFlowNode::Assignment {
                                    binding,
                                    expression: Some(&assignment.right),
                                }],
                                else_nodes: Vec::new(),
                            });
                        }
                        _ => {
                            out.push(SourceFlowNode::OpaqueEffect {
                                binding,
                                reason: "compoundOrUpdateAssignment",
                            });
                        }
                    }
                }
                AssignmentTarget::ArrayAssignmentTarget(_)
                | AssignmentTarget::ObjectAssignmentTarget(_) => {
                    out.extend(collect_assignment_target_opaque_only(
                        &assignment.left,
                        lowering_ctx.scoping,
                        "destructuringAssignment",
                    ));
                }
                _ => {
                    if let Some(member) = assignment.left.as_simple_assignment_target() {
                        match member {
                            SimpleAssignmentTarget::ComputedMemberExpression(computed) => {
                                out.extend(collect_expression_effects(
                                    &computed.object,
                                    lowering_ctx,
                                    active_callees,
                                    callee_depth,
                                ));
                                out.extend(collect_expression_effects(
                                    &computed.expression,
                                    lowering_ctx,
                                    active_callees,
                                    callee_depth,
                                ));
                            }
                            SimpleAssignmentTarget::StaticMemberExpression(member) => {
                                out.extend(collect_expression_effects(
                                    &member.object,
                                    lowering_ctx,
                                    active_callees,
                                    callee_depth,
                                ));
                            }
                            _ => {}
                        }
                    }
                }
            }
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
        }
        Expression::UnaryExpression(unary) => {
            out.extend(collect_expression_effects(
                &unary.argument,
                lowering_ctx,
                active_callees,
                callee_depth,
            ));
        }
        Expression::TemplateLiteral(template) => {
            for expr in &template.expressions {
                out.extend(collect_expression_effects(
                    expr,
                    lowering_ctx,
                    active_callees,
                    callee_depth,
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
        Expression::ChainExpression(chain) => {
            if let oxc_ast::ast::ChainElement::CallExpression(call) = &chain.expression {
                let call_nodes =
                    collect_call_effects(call, lowering_ctx, active_callees, callee_depth);
                if !call_nodes.is_empty() {
                    out.push(SourceFlowNode::Branch {
                        then_nodes: call_nodes,
                        else_nodes: Vec::new(),
                    });
                }
            }
        }
        Expression::ImportExpression(import_expr) => {
            out.extend(collect_expression_effects(
                &import_expr.source,
                lowering_ctx,
                active_callees,
                callee_depth,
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
    for arg in &call.arguments {
        if let Some(expr) = argument_expression(arg) {
            out.extend(collect_expression_effects(
                expr,
                lowering_ctx,
                active_callees,
                callee_depth,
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
        if matches!(
            callee_ident.name.as_str(),
            "clsx" | "classnames" | "classNames"
        ) {
            return out;
        }
        if let Some(binding) = binding_ref_from_reference(lowering_ctx.scoping, callee_ident) {
            let mut matched_body = None;
            for (&id, (_, body)) in &lowering_ctx.local_callees {
                if id == binding.symbol_ordinal {
                    matched_body = Some(*body);
                    break;
                }
            }
            if let Some(callee_body) = matched_body {
                if callee_depth >= MAX_LOCAL_CALLEE_SUMMARY_DEPTH
                    || active_callees.contains(&binding.symbol_ordinal)
                {
                    out.extend(closure_mutated_opaque_effects(
                        lowering_ctx,
                        "recursiveCalleeEffect",
                    ));
                    return out;
                }
                let mut next_active = active_callees.clone();
                next_active.insert(binding.symbol_ordinal);
                let callee_nodes = match callee_body {
                    LocalCalleeBody::Block(body) => build_flow_nodes_inner(
                        &body.statements,
                        lowering_ctx,
                        usize::MAX,
                        &next_active,
                        callee_depth + 1,
                    ),
                    LocalCalleeBody::Arrow(arrow) => {
                        if let Some(expr) = arrow.body.as_expression() {
                            collect_expression_effects(
                                expr,
                                lowering_ctx,
                                &next_active,
                                callee_depth + 1,
                            )
                        } else if let Some(body) = arrow.body.as_function_body() {
                            build_flow_nodes_inner(
                                &body.statements,
                                lowering_ctx,
                                usize::MAX,
                                &next_active,
                                callee_depth + 1,
                            )
                        } else {
                            Vec::new()
                        }
                    }
                };
                // Strip callee-local `Terminate` (return) so caller execution continues after the call.
                out.extend(strip_trailing_terminates(callee_nodes));
                return out;
            }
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

struct SourceFlowBlockGraphSnapshotBuilder<'a> {
    blocks: Vec<SourceFlowBlockSnapshotV0>,
    counters: BTreeMap<&'static str, usize>,
    root_statements: &'a oxc_allocator::Vec<'a, Statement<'a>>,
    scoping: &'a Scoping,
}

impl<'a> SourceFlowBlockGraphSnapshotBuilder<'a> {
    fn new(
        root_statements: &'a oxc_allocator::Vec<'a, Statement<'a>>,
        scoping: &'a Scoping,
    ) -> Self {
        Self {
            blocks: Vec::new(),
            counters: BTreeMap::new(),
            root_statements,
            scoping,
        }
    }

    fn build(mut self, nodes: &[SourceFlowNode<'_>]) -> SourceFlowBlockGraphSnapshotV0 {
        let entry_block_id = self.add_block("entry", Some("entry"), None, None);
        let tails = self.append_nodes(nodes, vec![entry_block_id], None, None, None);
        let exit_block_id = self.add_block("exit", Some("exit"), None, None);
        self.connect(tails.as_slice(), exit_block_id.as_str());
        SourceFlowBlockGraphSnapshotV0 {
            entry_block_id: "entry".to_string(),
            blocks: self.blocks,
        }
    }

    fn append_nodes(
        &mut self,
        nodes: &[SourceFlowNode<'_>],
        incoming_block_ids: Vec<String>,
        break_target_block_id: Option<&str>,
        continue_target_block_id: Option<&str>,
        throw_target_block_id: Option<&str>,
    ) -> Vec<String> {
        let mut tails = incoming_block_ids;
        for node in nodes {
            if tails.is_empty() {
                return Vec::new();
            }
            tails = self.append_node(
                node,
                tails,
                break_target_block_id,
                continue_target_block_id,
                throw_target_block_id,
            );
            if let Some(throw_target) = throw_target_block_id
                && !tails.is_empty()
            {
                self.connect(tails.as_slice(), throw_target);
            }
        }
        tails
    }

    fn append_node(
        &mut self,
        node: &SourceFlowNode<'_>,
        incoming_block_ids: Vec<String>,
        break_target_block_id: Option<&str>,
        continue_target_block_id: Option<&str>,
        throw_target_block_id: Option<&str>,
    ) -> Vec<String> {
        match node {
            SourceFlowNode::Assignment {
                binding,
                expression,
            } => self.append_assignment(binding.as_ref(), *expression, incoming_block_ids),
            SourceFlowNode::CompoundAppend { binding, rhs } => {
                self.append_compound_append(binding.as_ref(), rhs, incoming_block_ids)
            }
            SourceFlowNode::OpaqueEffect { binding, reason } => {
                self.append_opaque_effect(binding.as_ref(), reason, incoming_block_ids)
            }
            SourceFlowNode::Branch {
                then_nodes,
                else_nodes,
            } => self.append_branch(
                then_nodes,
                else_nodes,
                incoming_block_ids,
                break_target_block_id,
                continue_target_block_id,
                throw_target_block_id,
            ),
            SourceFlowNode::Try {
                try_nodes,
                catch_nodes,
                finally_nodes,
                reference_in_catch,
                reference_in_finally,
            } => self.append_try(
                try_nodes,
                catch_nodes.as_deref(),
                finally_nodes,
                *reference_in_catch,
                *reference_in_finally,
                incoming_block_ids,
                break_target_block_id,
                continue_target_block_id,
                throw_target_block_id,
            ),
            SourceFlowNode::Loop { body_nodes } => {
                self.append_loop(body_nodes, incoming_block_ids, throw_target_block_id)
            }
            SourceFlowNode::Continue => {
                let continue_block_id = self.add_block("continue", None, None, None);
                self.connect(incoming_block_ids.as_slice(), continue_block_id.as_str());
                if let Some(target) = continue_target_block_id {
                    self.connect(std::slice::from_ref(&continue_block_id), target);
                }
                Vec::new()
            }
            SourceFlowNode::Break => {
                let break_block_id = self.add_block("break", None, None, None);
                self.connect(incoming_block_ids.as_slice(), break_block_id.as_str());
                if let Some(target) = break_target_block_id {
                    self.connect(std::slice::from_ref(&break_block_id), target);
                }
                Vec::new()
            }
            SourceFlowNode::Throw => {
                if let Some(target) = throw_target_block_id {
                    self.connect(incoming_block_ids.as_slice(), target);
                } else {
                    let terminate_block_id = self.add_block("terminate", None, None, None);
                    self.connect(incoming_block_ids.as_slice(), terminate_block_id.as_str());
                }
                Vec::new()
            }
            SourceFlowNode::Terminate => {
                let terminate_block_id = self.add_block("terminate", None, None, None);
                self.connect(incoming_block_ids.as_slice(), terminate_block_id.as_str());
                Vec::new()
            }
        }
    }

    fn append_compound_append(
        &mut self,
        binding: Option<&SourceFlowBindingRefV0>,
        rhs: &Expression<'_>,
        incoming_block_ids: Vec<String>,
    ) -> Vec<String> {
        let boundary_effect = match expression_literal_edge(rhs, LiteralEdgeSide::Leading) {
            LiteralEdgeV0::Whitespace => ClassBoundaryEffectV0::ConcatAtTokenBoundary,
            LiteralEdgeV0::NonWhitespace => ClassBoundaryEffectV0::ConcatInsideToken,
            LiteralEdgeV0::Empty | LiteralEdgeV0::Unknown => ClassBoundaryEffectV0::UnknownBoundary,
        };
        let facts = expression_type_facts(rhs, self.root_statements, self.scoping, &self.blocks);
        let block_id = self.add_block(
            "assignment",
            None,
            Some("compoundAppendFacts"),
            Some((binding.cloned(), None, facts, boundary_effect)),
        );
        self.connect(incoming_block_ids.as_slice(), block_id.as_str());
        vec![block_id]
    }

    fn append_opaque_effect(
        &mut self,
        binding: Option<&SourceFlowBindingRefV0>,
        reason: &'static str,
        incoming_block_ids: Vec<String>,
    ) -> Vec<String> {
        let block_id = self.add_block(
            "assignment",
            None,
            Some("opaqueEffect"),
            Some((
                binding.cloned(),
                Some(reason),
                None,
                ClassBoundaryEffectV0::UnknownBoundary,
            )),
        );
        self.connect(incoming_block_ids.as_slice(), block_id.as_str());
        vec![block_id]
    }

    fn append_assignment(
        &mut self,
        binding: Option<&SourceFlowBindingRefV0>,
        expression: Option<&Expression<'_>>,
        incoming_block_ids: Vec<String>,
    ) -> Vec<String> {
        let boundary_effect = expression
            .map(class_boundary_effect_for_expression)
            .unwrap_or_default();
        let transfer_kind = if expression.is_some_and(is_concat_expression) {
            "concatFacts"
        } else {
            "assignFacts"
        };
        let facts = expression.and_then(|expression| {
            expression_type_facts(expression, self.root_statements, self.scoping, &self.blocks)
        });
        let assignment_block_id = self.add_block(
            "assignment",
            None,
            Some(transfer_kind),
            Some((binding.cloned(), None, facts, boundary_effect)),
        );
        self.connect(incoming_block_ids.as_slice(), assignment_block_id.as_str());

        if let Some(Expression::LogicalExpression(expression)) = expression {
            return self.append_short_circuit_expression(expression, vec![assignment_block_id]);
        }

        vec![assignment_block_id]
    }

    fn append_short_circuit_expression(
        &mut self,
        expression: &LogicalExpression<'_>,
        incoming_block_ids: Vec<String>,
    ) -> Vec<String> {
        let expression_kind = logical_expression_kind(expression);
        let operand_block_id = self.add_block(
            "logicalOperand",
            None,
            None,
            Some((
                None,
                expression_kind,
                None,
                ClassBoundaryEffectV0::UnknownBoundary,
            )),
        );
        let rhs_block_id = self.add_block(
            "logicalRhs",
            None,
            None,
            Some((
                None,
                expression_kind,
                None,
                ClassBoundaryEffectV0::UnknownBoundary,
            )),
        );
        let join_block_id = self.add_block(
            "logicalJoin",
            None,
            None,
            Some((
                None,
                expression_kind,
                None,
                ClassBoundaryEffectV0::UnknownBoundary,
            )),
        );
        self.connect(incoming_block_ids.as_slice(), operand_block_id.as_str());
        self.connect(
            std::slice::from_ref(&operand_block_id),
            join_block_id.as_str(),
        );
        self.connect(
            std::slice::from_ref(&operand_block_id),
            rhs_block_id.as_str(),
        );
        self.connect(std::slice::from_ref(&rhs_block_id), join_block_id.as_str());
        vec![join_block_id]
    }

    fn append_branch(
        &mut self,
        then_nodes: &[SourceFlowNode<'_>],
        else_nodes: &[SourceFlowNode<'_>],
        incoming_block_ids: Vec<String>,
        break_target_block_id: Option<&str>,
        continue_target_block_id: Option<&str>,
        throw_target_block_id: Option<&str>,
    ) -> Vec<String> {
        let branch_block_id = self.add_block("branch", None, None, None);
        let join_block_id = self.add_block("join", None, None, None);
        self.connect(incoming_block_ids.as_slice(), branch_block_id.as_str());
        let then_tails = self.append_nodes(
            then_nodes,
            vec![branch_block_id.clone()],
            break_target_block_id,
            continue_target_block_id,
            throw_target_block_id,
        );
        let else_tails = if else_nodes.is_empty() {
            vec![branch_block_id]
        } else {
            self.append_nodes(
                else_nodes,
                vec![branch_block_id],
                break_target_block_id,
                continue_target_block_id,
                throw_target_block_id,
            )
        };
        self.connect(then_tails.as_slice(), join_block_id.as_str());
        self.connect(else_tails.as_slice(), join_block_id.as_str());
        vec![join_block_id]
    }

    #[allow(clippy::too_many_arguments)]
    fn append_try(
        &mut self,
        try_nodes: &[SourceFlowNode<'_>],
        catch_nodes: Option<&[SourceFlowNode<'_>]>,
        finally_nodes: &[SourceFlowNode<'_>],
        reference_in_catch: bool,
        reference_in_finally: bool,
        incoming_block_ids: Vec<String>,
        break_target_block_id: Option<&str>,
        continue_target_block_id: Option<&str>,
        outer_throw_target_block_id: Option<&str>,
    ) -> Vec<String> {
        if let Some(catch_nodes) = catch_nodes {
            // Every pre-statement and post-statement state inside `try` can throw into `catch`.
            let catch_entry_block_id = self.add_block("join", None, None, None);
            self.connect(incoming_block_ids.as_slice(), catch_entry_block_id.as_str());
            let try_tails = self.append_nodes(
                try_nodes,
                incoming_block_ids,
                break_target_block_id,
                continue_target_block_id,
                Some(catch_entry_block_id.as_str()),
            );
            let abrupt_after_catch = if !finally_nodes.is_empty()
                && (reference_in_finally || outer_throw_target_block_id.is_some())
            {
                let abrupt_id = self.add_block("join", None, None, None);
                self.connect(
                    std::slice::from_ref(&catch_entry_block_id),
                    abrupt_id.as_str(),
                );
                Some(abrupt_id)
            } else {
                None
            };
            let catch_throw_target = abrupt_after_catch
                .as_deref()
                .or(outer_throw_target_block_id);
            let catch_tails = self.append_nodes(
                catch_nodes,
                vec![catch_entry_block_id],
                break_target_block_id,
                continue_target_block_id,
                catch_throw_target,
            );
            if reference_in_catch {
                return catch_tails;
            }
            let join_block_id = self.add_block("join", None, None, None);
            self.connect(try_tails.as_slice(), join_block_id.as_str());
            self.connect(catch_tails.as_slice(), join_block_id.as_str());
            if finally_nodes.is_empty() {
                return vec![join_block_id];
            }
            if reference_in_finally {
                if let Some(abrupt_target) = abrupt_after_catch.as_ref() {
                    self.connect(std::slice::from_ref(abrupt_target), join_block_id.as_str());
                }
                return self.append_nodes(
                    finally_nodes,
                    vec![join_block_id],
                    break_target_block_id,
                    continue_target_block_id,
                    outer_throw_target_block_id,
                );
            }
            if let (Some(abrupt_target), Some(outer_target)) =
                (abrupt_after_catch, outer_throw_target_block_id)
            {
                let abrupt_after_finally = self.append_nodes(
                    finally_nodes,
                    vec![abrupt_target],
                    break_target_block_id,
                    continue_target_block_id,
                    Some(outer_target),
                );
                self.connect(abrupt_after_finally.as_slice(), outer_target);
            }
            return self.append_nodes(
                finally_nodes,
                vec![join_block_id],
                break_target_block_id,
                continue_target_block_id,
                outer_throw_target_block_id,
            );
        }

        // `try { ... } finally { ... }` without `catch`: exceptions propagate after running `finally`.
        if finally_nodes.is_empty() {
            return self.append_nodes(
                try_nodes,
                incoming_block_ids,
                break_target_block_id,
                continue_target_block_id,
                outer_throw_target_block_id,
            );
        }
        let abrupt_entry_block_id = self.add_block("join", None, None, None);
        self.connect(
            incoming_block_ids.as_slice(),
            abrupt_entry_block_id.as_str(),
        );
        let try_tails = self.append_nodes(
            try_nodes,
            incoming_block_ids,
            break_target_block_id,
            continue_target_block_id,
            Some(abrupt_entry_block_id.as_str()),
        );
        if reference_in_finally {
            let finally_entry_block_id = self.add_block("join", None, None, None);
            self.connect(try_tails.as_slice(), finally_entry_block_id.as_str());
            self.connect(
                std::slice::from_ref(&abrupt_entry_block_id),
                finally_entry_block_id.as_str(),
            );
            return self.append_nodes(
                finally_nodes,
                vec![finally_entry_block_id],
                break_target_block_id,
                continue_target_block_id,
                outer_throw_target_block_id,
            );
        }
        if let Some(outer_target) = outer_throw_target_block_id {
            let abrupt_after_finally = self.append_nodes(
                finally_nodes,
                vec![abrupt_entry_block_id],
                break_target_block_id,
                continue_target_block_id,
                Some(outer_target),
            );
            self.connect(abrupt_after_finally.as_slice(), outer_target);
        }
        self.append_nodes(
            finally_nodes,
            try_tails,
            break_target_block_id,
            continue_target_block_id,
            outer_throw_target_block_id,
        )
    }

    fn append_loop(
        &mut self,
        body_nodes: &[SourceFlowNode<'_>],
        incoming_block_ids: Vec<String>,
        throw_target_block_id: Option<&str>,
    ) -> Vec<String> {
        let loop_index = self.next_index("loop");
        let header_block_id = format!("loop:{loop_index}:header");
        let body_block_id = format!("loop:{loop_index}:body");
        let exit_block_id = format!("loop:{loop_index}:exit");
        self.add_block("loopHeader", Some(header_block_id.as_str()), None, None);
        self.add_block("loopBody", Some(body_block_id.as_str()), None, None);
        self.add_block("loopExit", Some(exit_block_id.as_str()), None, None);
        self.connect(incoming_block_ids.as_slice(), header_block_id.as_str());
        self.connect(
            std::slice::from_ref(&header_block_id),
            body_block_id.as_str(),
        );
        self.connect(
            std::slice::from_ref(&header_block_id),
            exit_block_id.as_str(),
        );
        let body_tails = self.append_nodes(
            body_nodes,
            vec![body_block_id],
            Some(exit_block_id.as_str()),
            Some(header_block_id.as_str()),
            throw_target_block_id,
        );
        self.connect(body_tails.as_slice(), header_block_id.as_str());
        vec![exit_block_id]
    }

    fn add_block(
        &mut self,
        kind: &'static str,
        explicit_id: Option<&str>,
        transfer_kind: Option<&'static str>,
        metadata: Option<SourceFlowBlockMetadataV0>,
    ) -> String {
        let id = explicit_id
            .map(str::to_string)
            .unwrap_or_else(|| format!("{kind}:{}", self.next_index(kind)));
        let (binding, expression_kind, facts, boundary_effect) = metadata.unwrap_or_default();
        let ordered_word = facts.as_ref().and_then(ordered_word_for_type_facts);
        self.blocks.push(SourceFlowBlockSnapshotV0 {
            id: id.clone(),
            kind,
            transfer_kind: transfer_kind.unwrap_or_else(|| transfer_kind_for_block_kind(kind)),
            successor_block_ids: Vec::new(),
            symbol_ordinal: binding.as_ref().map(|binding| binding.symbol_ordinal),
            variable_name: binding.as_ref().map(|binding| binding.name.clone()),
            binding,
            expression_kind,
            boundary_effect,
            ordered_word,
            facts,
        });
        id
    }

    fn connect(&mut self, from_block_ids: &[String], to_block_id: &str) {
        for from_block_id in from_block_ids {
            if let Some(block) = self
                .blocks
                .iter_mut()
                .find(|candidate| candidate.id == *from_block_id)
                && !block
                    .successor_block_ids
                    .iter()
                    .any(|candidate| candidate == to_block_id)
            {
                block.successor_block_ids.push(to_block_id.to_string());
            }
        }
    }

    fn next_index(&mut self, kind: &'static str) -> usize {
        let next = self.counters.get(kind).copied().unwrap_or_default();
        self.counters.insert(kind, next + 1);
        next
    }
}

fn is_concat_expression(expression: &Expression<'_>) -> bool {
    match transparent_expression(expression) {
        Expression::BinaryExpression(expression) => expression.operator == BinaryOperator::Addition,
        Expression::TemplateLiteral(template) => !template.expressions.is_empty(),
        Expression::CallExpression(call) => {
            class_boundary_effect_for_call(call) != ClassBoundaryEffectV0::UnknownBoundary
        }
        _ => false,
    }
}

fn class_boundary_effect_for_expression(expression: &Expression<'_>) -> ClassBoundaryEffectV0 {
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
                if class_boundary_effect_for_expression(interpolation)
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
        Expression::CallExpression(call) => class_boundary_effect_for_call(call),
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
) -> ClassBoundaryEffectV0 {
    if matches!(
        transparent_expression(&call.callee),
        Expression::Identifier(identifier)
            if matches!(identifier.name.as_str(), "clsx" | "classnames" | "classNames")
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

struct ExpressionFactContext<'ast, 'context> {
    root_statements: &'context oxc_allocator::Vec<'ast, Statement<'ast>>,
    scoping: &'context Scoping,
    binding_facts: &'context BTreeMap<usize, Vec<StringTypeFactsV2>>,
}

fn expression_type_facts<'ast>(
    expression: &Expression<'ast>,
    root_statements: &oxc_allocator::Vec<'ast, Statement<'ast>>,
    scoping: &Scoping,
    prior_blocks: &[SourceFlowBlockSnapshotV0],
) -> Option<StringTypeFactsV2> {
    let mut binding_facts = BTreeMap::<usize, Vec<StringTypeFactsV2>>::new();
    let mut killed_bindings = BTreeSet::<usize>::new();
    for block in prior_blocks {
        match block.transfer_kind {
            "opaqueEffect" => {
                if let Some(symbol_ordinal) = block.symbol_ordinal {
                    binding_facts.retain(|&id, _| id != symbol_ordinal);
                    killed_bindings.insert(symbol_ordinal);
                } else {
                    binding_facts.clear();
                    killed_bindings.clear();
                }
            }
            "compoundAppendFacts" => {
                if let Some(symbol_ordinal) = block.symbol_ordinal {
                    let Some(rhs_facts) = block.facts.clone() else {
                        binding_facts.retain(|&id, _| id != symbol_ordinal);
                        killed_bindings.insert(symbol_ordinal);
                        continue;
                    };
                    if killed_bindings.contains(&symbol_ordinal) {
                        continue;
                    }
                    let mut existing_opt = None;
                    for (&id, facts) in &binding_facts {
                        if id == symbol_ordinal {
                            existing_opt = Some(facts.clone());
                            break;
                        }
                    }
                    let Some(existing) = existing_opt else {
                        killed_bindings.insert(symbol_ordinal);
                        continue;
                    };
                    let mut appended = Vec::with_capacity(existing.len());
                    let mut ok = true;
                    for prior in existing {
                        if let Some(concat) =
                            concatenate_type_facts(Some(prior), Some(rhs_facts.clone()))
                        {
                            appended.push(concat);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok && !appended.is_empty() {
                        binding_facts.insert(symbol_ordinal, appended);
                    } else {
                        binding_facts.retain(|&id, _| id != symbol_ordinal);
                        killed_bindings.insert(symbol_ordinal);
                    }
                }
            }
            "assignFacts" | "concatFacts" => {
                if let Some(symbol_ordinal) = block.symbol_ordinal {
                    if let Some(facts) = block.facts.clone() {
                        killed_bindings.retain(|&id| id != symbol_ordinal);
                        binding_facts.entry(symbol_ordinal).or_default().push(facts);
                    } else {
                        binding_facts.retain(|&id, _| id != symbol_ordinal);
                        killed_bindings.insert(symbol_ordinal);
                    }
                }
            }
            _ => {}
        }
    }
    let context = ExpressionFactContext {
        root_statements,
        scoping,
        binding_facts: &binding_facts,
    };
    expression_type_facts_inner(
        expression,
        &context,
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )
}

fn expression_type_facts_inner(
    expression: &Expression<'_>,
    context: &ExpressionFactContext<'_, '_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Option<StringTypeFactsV2> {
    match expression {
        Expression::StringLiteral(literal) => literal.value.as_str().map(exact_type_facts),
        Expression::Identifier(identifier) => {
            let symbol_ordinal =
                binding_ref_from_reference(context.scoping, identifier)?.symbol_ordinal;
            if !seen_bindings.insert(symbol_ordinal) {
                return None;
            }
            let facts = merge_type_facts(
                context
                    .binding_facts
                    .get(&symbol_ordinal)?
                    .iter()
                    .cloned()
                    .map(Some),
            );
            seen_bindings.remove(&symbol_ordinal);
            facts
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
        Expression::LogicalExpression(expression) => {
            if expression.operator.is_and() {
                return merge_type_facts([
                    Some(exact_type_facts("")),
                    expression_type_facts_inner(
                        &expression.right,
                        context,
                        seen_functions,
                        seen_bindings,
                    ),
                ]);
            }
            merge_type_facts([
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
            ])
        }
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
            let Expression::Identifier(callee) = transparent_expression(&call.callee) else {
                return None;
            };
            function_return_type_facts(
                callee.name.as_str(),
                call,
                context,
                seen_functions,
                seen_bindings,
            )
        }
        _ => None,
    }
}

fn class_boundary_call_type_facts(
    call: &oxc_ast::ast::CallExpression<'_>,
    context: &ExpressionFactContext<'_, '_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Option<StringTypeFactsV2> {
    if matches!(
        transparent_expression(&call.callee),
        Expression::Identifier(identifier)
            if matches!(identifier.name.as_str(), "clsx" | "classnames" | "classNames")
    ) {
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
        return concatenate_type_fact_sequence(facts, " ");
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
    let separator = call
        .arguments
        .first()
        .and_then(argument_expression)
        .and_then(static_string_value)
        .unwrap_or(",");
    let facts = array
        .elements
        .iter()
        .map(|element| {
            let expression = match element {
                oxc_ast::ast::ArrayExpressionElement::SpreadElement(spread) => &spread.argument,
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
    context: &ExpressionFactContext<'_, '_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Option<StringTypeFactsV2> {
    match transparent_expression(expression) {
        Expression::BooleanLiteral(_) | Expression::NullLiteral(_) => Some(exact_type_facts("")),
        Expression::Identifier(identifier) if identifier.name.as_str() == "undefined" => {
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

fn function_return_type_facts(
    function_name: &str,
    call: &CallExpression<'_>,
    context: &ExpressionFactContext<'_, '_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Option<StringTypeFactsV2> {
    if !seen_functions.insert(function_name.to_string()) {
        return None;
    }
    let (params, callee_body) =
        find_named_callee_in_statements(context.root_statements, function_name)?;
    let mut callee_binding_facts = context.binding_facts.clone();
    let mut arg_iter = call.arguments.iter();
    for param in &params.items {
        let arg_expr = arg_iter.next().and_then(argument_expression);
        let Some(param_ident) = binding_pattern_identifier(&param.pattern) else {
            continue;
        };
        let Some(param_symbol) = binding_identifier_symbol_id(param_ident) else {
            continue;
        };
        let arg_facts = arg_expr.and_then(|expr| {
            expression_type_facts_inner(expr, context, seen_functions, seen_bindings)
        });
        if let Some(facts) = arg_facts {
            callee_binding_facts.insert(param_symbol.index(), vec![facts]);
        } else {
            callee_binding_facts.retain(|&id, _| id != param_symbol.index());
        }
    }
    let callee_context = ExpressionFactContext {
        root_statements: context.root_statements,
        scoping: context.scoping,
        binding_facts: &callee_binding_facts,
    };
    let facts = match callee_body {
        LocalCalleeBody::Block(body) => merge_type_facts(
            body.statements
                .iter()
                .flat_map(|statement| {
                    return_type_facts_for_statement(
                        statement,
                        &callee_context,
                        seen_functions,
                        seen_bindings,
                    )
                })
                .map(Some),
        ),
        LocalCalleeBody::Arrow(arrow) => {
            if let Some(expr) = arrow.body.as_expression() {
                expression_type_facts_inner(expr, &callee_context, seen_functions, seen_bindings)
            } else if let Some(body) = arrow.body.as_function_body() {
                merge_type_facts(
                    body.statements
                        .iter()
                        .flat_map(|statement| {
                            return_type_facts_for_statement(
                                statement,
                                &callee_context,
                                seen_functions,
                                seen_bindings,
                            )
                        })
                        .map(Some),
                )
            } else {
                None
            }
        }
    };
    seen_functions.remove(function_name);
    facts
}

fn find_named_callee_in_statements<'a>(
    statements: &'a [Statement<'a>],
    function_name: &str,
) -> Option<(&'a FormalParameters<'a>, LocalCalleeBody<'a>)> {
    for statement in statements {
        if let Some(found) = named_callee_for_statement(statement, function_name) {
            return Some(found);
        }
        // Also search nested functions inside top-level component functions.
        if let Some(body) = function_body_for_statement(statement)
            && let Some(found) = find_named_callee_in_statements(&body.statements, function_name)
        {
            return Some(found);
        }
    }
    None
}

fn named_callee_for_statement<'a>(
    statement: &'a Statement<'a>,
    function_name: &str,
) -> Option<(&'a FormalParameters<'a>, LocalCalleeBody<'a>)> {
    match statement {
        Statement::FunctionDeclaration(function) => {
            let identifier = function.id.as_ref()?;
            if identifier.name.as_str() != function_name {
                return None;
            }
            function
                .body
                .as_deref()
                .map(|body| (function.params.as_ref(), LocalCalleeBody::Block(body)))
        }
        Statement::ExportDeclaration(export) => match &export.declaration {
            Declaration::FunctionDeclaration(function) => {
                let identifier = function.id.as_ref()?;
                if identifier.name.as_str() != function_name {
                    return None;
                }
                function
                    .body
                    .as_deref()
                    .map(|body| (function.params.as_ref(), LocalCalleeBody::Block(body)))
            }
            Declaration::VariableDeclaration(declaration) => {
                named_callee_in_var_decl(declaration, function_name)
            }
            _ => None,
        },
        Statement::VariableDeclaration(declaration) => {
            named_callee_in_var_decl(declaration, function_name)
        }
        _ => None,
    }
}

fn named_callee_in_var_decl<'a>(
    declaration: &'a VariableDeclaration<'a>,
    function_name: &str,
) -> Option<(&'a FormalParameters<'a>, LocalCalleeBody<'a>)> {
    for declarator in &declaration.declarations {
        let Some(identifier) = binding_pattern_identifier(&declarator.id) else {
            continue;
        };
        if identifier.name.as_str() != function_name {
            continue;
        }
        let Some(init) = declarator.init.as_ref().map(transparent_expression) else {
            continue;
        };
        match init {
            Expression::ArrowFunctionExpression(arrow) => {
                return Some((&arrow.params, LocalCalleeBody::Arrow(arrow)));
            }
            Expression::FunctionExpression(function) => {
                if let Some(body) = function.body.as_deref() {
                    return Some((&function.params, LocalCalleeBody::Block(body)));
                }
            }
            _ => {}
        }
    }
    None
}

fn return_type_facts_for_statement(
    statement: &Statement<'_>,
    context: &ExpressionFactContext<'_, '_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Vec<StringTypeFactsV2> {
    match statement {
        Statement::ReturnStatement(statement) => statement
            .argument
            .as_ref()
            .and_then(|expression| {
                expression_type_facts_inner(expression, context, seen_functions, seen_bindings)
            })
            .into_iter()
            .collect(),
        Statement::BlockStatement(block) => block
            .body
            .iter()
            .flat_map(|statement| {
                return_type_facts_for_statement(statement, context, seen_functions, seen_bindings)
            })
            .collect(),
        Statement::IfStatement(statement) => {
            let mut facts = return_type_facts_for_statement(
                &statement.consequent,
                context,
                seen_functions,
                seen_bindings,
            );
            if let Some(alternate) = &statement.alternate {
                facts.extend(return_type_facts_for_statement(
                    alternate,
                    context,
                    seen_functions,
                    seen_bindings,
                ));
            }
            facts
        }
        Statement::SwitchStatement(statement) => statement
            .cases
            .iter()
            .flat_map(|case| {
                return_type_facts_for_switch_case(case, context, seen_functions, seen_bindings)
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn return_type_facts_for_switch_case(
    case: &SwitchCase<'_>,
    context: &ExpressionFactContext<'_, '_>,
    seen_functions: &mut BTreeSet<String>,
    seen_bindings: &mut BTreeSet<usize>,
) -> Vec<StringTypeFactsV2> {
    case.consequent
        .iter()
        .flat_map(|statement| {
            return_type_facts_for_statement(statement, context, seen_functions, seen_bindings)
        })
        .collect()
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
    let values = values.into_iter().collect::<BTreeSet<_>>();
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
            "declare function clsx(...values: unknown[]): string;".to_string(),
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
