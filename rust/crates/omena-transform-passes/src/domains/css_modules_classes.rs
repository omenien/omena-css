use std::collections::{BTreeMap, BTreeSet, VecDeque};

use omena_parser::StyleDialect;
use omena_syntax::{
    SyntaxKind, css_keyword,
    ident::{CanonicalPropertyKeyV0, PropertyNameV0},
};
use omena_transform_cst::{IrNodeIdV0, IrNodeKindV0, IrNodeV0, TransformIrV0};

use crate::runtime::lex_cache::lex_cached as lex;

use crate::domains::{
    css_module_global::{
        CssModuleScopeBlock, CssModuleScopeBlockKind, collect_css_module_scope_blocks,
        css_module_scope_kind_for_range,
    },
    reachability::{normalize_reachable_class_name, selector_list_class_tree_shake_plan},
};
use crate::helpers::{
    ascii::starts_with_ascii_case_insensitive,
    blocks::at_rule_prelude_end_index,
    collections::push_unique_string,
    declarations::collect_simple_declarations_in_block,
    dialect_from_ir_label,
    identifiers::{css_identifier_names_match, css_identifier_text_is_plain},
    ir_transaction::{
        TransformIrReplacementKindV0, TransformIrSourceReplacementErrorV0,
        TransformIrSourceReplacementV0, delete_ir_nodes_in_ir, edit_ir_nodes_in_ir,
    },
    rules::{SimpleRuleSlice, collect_declaration_ordinary_rule_slices},
    selectors::css_class_selector_name_end,
    source_rewrite::{remove_source_ranges, replace_source_ranges},
    tokens::{matching_right_brace_index, token_end, token_start},
    values::matching_function_end,
};
use crate::model::{
    TransformClassNameRewriteV0, TransformCssModuleComposesResolutionV0,
    TransformSemanticRemovalCandidate,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct LocalCssModuleComposesEdge {
    owner_class_name: String,
    local_target_class_names: Vec<String>,
    exported_class_names: Vec<String>,
}

pub(crate) fn tree_shake_css_class_rules_with_lexer(
    source: &str,
    dialect: StyleDialect,
    reachable_class_names: &[String],
) -> (String, Vec<TransformSemanticRemovalCandidate>) {
    let (replacements, removals) =
        collect_tree_shake_css_class_rule_replacements(source, dialect, reachable_class_names);
    let ranges = replacements
        .iter()
        .map(|replacement| {
            (
                replacement.source_span_start,
                replacement.source_span_end,
                replacement.replacement.clone(),
            )
        })
        .collect::<Vec<_>>();
    let (output, _) = replace_source_ranges(source, &ranges);
    (output, removals)
}

pub(crate) fn tree_shake_css_class_rules_with_ir_transaction_on_ir(
    ir: &mut TransformIrV0,
    dialect: StyleDialect,
    reachable_class_names: &[String],
) -> Result<Vec<TransformSemanticRemovalCandidate>, TransformIrSourceReplacementErrorV0> {
    let (replacements, removals) =
        collect_tree_shake_css_class_rule_replacements_from_ir(ir, reachable_class_names, dialect);
    let replacements = non_overlapping_class_rule_replacements(replacements);
    let (rule_deletions, selector_replacements): (Vec<_>, Vec<_>) =
        replacements.into_iter().partition(|replacement| {
            replacement.kind == TransformIrReplacementKindV0::StyleRule
                && replacement.replacement.is_empty()
        });
    let rule_deletion_node_ids = style_rule_deletion_node_ids(ir, rule_deletions.as_slice())?;
    edit_ir_nodes_in_ir(
        ir,
        "tree-shake-class",
        &selector_replacements,
        &rule_deletion_node_ids,
    )?;
    Ok(removals)
}

fn collect_tree_shake_css_class_rule_replacements(
    source: &str,
    dialect: StyleDialect,
    reachable_class_names: &[String],
) -> (
    Vec<TransformIrSourceReplacementV0>,
    Vec<TransformSemanticRemovalCandidate>,
) {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let rules = collect_declaration_ordinary_rule_slices(source, tokens);
    let scope_blocks = collect_css_module_scope_blocks(source, tokens);
    let mut removals = Vec::new();
    let mut replacements = Vec::new();

    for rule in &rules {
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        let Some(plan) =
            selector_list_class_tree_shake_plan(&rule.selector, reachable_class_names, dialect)
        else {
            continue;
        };
        removals.push(TransformSemanticRemovalCandidate {
            symbol_kind: "class",
            name: plan.removed_local_class_names.join(","),
            source_span_start: rule.start,
            source_span_end: rule.end,
            reason: "selector owner classes were absent from the closed-style-world reachable class set",
        });
        if let Some(reachable_selector) = plan.reachable_selector {
            replacements.push(TransformIrSourceReplacementV0 {
                source_span_start: rule.start,
                source_span_end: rule.block_start,
                replacement: format!("{reachable_selector} "),
                kind: TransformIrReplacementKindV0::Selector,
            });
        } else {
            replacements.push(TransformIrSourceReplacementV0 {
                source_span_start: rule.start,
                source_span_end: rule.end,
                replacement: String::new(),
                kind: TransformIrReplacementKindV0::StyleRule,
            });
        }
    }

    (replacements, removals)
}

fn collect_tree_shake_css_class_rule_replacements_from_ir(
    ir: &TransformIrV0,
    reachable_class_names: &[String],
    dialect: StyleDialect,
) -> (
    Vec<TransformIrSourceReplacementV0>,
    Vec<TransformSemanticRemovalCandidate>,
) {
    let rules = collect_declaration_ordinary_rule_slices_from_ir(ir);
    let scope_blocks = collect_css_module_scope_blocks_from_ir(ir);
    let mut removals = Vec::new();
    let mut replacements = Vec::new();

    for rule in &rules {
        // Removing a whole rule may detach author comments. Removing one
        // resolved declaration never requires removing those comments.
        if rule_prelude_contains_comment_before_selector(ir.source_text(), rule.start)
            || source_text_contains_comment(&rule.block)
        {
            continue;
        }
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        let Some(plan) =
            selector_list_class_tree_shake_plan(&rule.selector, reachable_class_names, dialect)
        else {
            continue;
        };
        removals.push(TransformSemanticRemovalCandidate {
            symbol_kind: "class",
            name: plan.removed_local_class_names.join(","),
            source_span_start: rule.start,
            source_span_end: rule.end,
            reason: "selector owner classes were absent from the closed-style-world reachable class set",
        });
        if let Some(reachable_selector) = plan.reachable_selector {
            replacements.push(TransformIrSourceReplacementV0 {
                source_span_start: rule.start,
                source_span_end: rule.block_start,
                replacement: format!("{reachable_selector} "),
                kind: TransformIrReplacementKindV0::Selector,
            });
        } else {
            replacements.push(TransformIrSourceReplacementV0 {
                source_span_start: rule.start,
                source_span_end: rule.end,
                replacement: String::new(),
                kind: TransformIrReplacementKindV0::StyleRule,
            });
        }
    }

    (replacements, removals)
}

fn collect_css_module_scope_blocks_from_ir(ir: &TransformIrV0) -> Vec<CssModuleScopeBlock> {
    let mut blocks = ir
        .nodes()
        .iter()
        .filter(|node| !node.deleted && node.kind == IrNodeKindV0::StyleRule)
        .filter_map(|node| css_module_scope_block_from_ir(ir, node))
        .collect::<Vec<_>>();
    blocks.sort_by_key(|block| (block.start, block.end));
    blocks
}

fn css_module_scope_block_from_ir(
    ir: &TransformIrV0,
    node: &IrNodeV0,
) -> Option<CssModuleScopeBlock> {
    let selector = style_rule_selector_from_ir(ir, node)?;
    let kind = match omena_parser::css_module_scope_header(
        selector,
        dialect_from_ir_label(ir.dialect)?,
    )? {
        "local" => CssModuleScopeBlockKind::Local,
        "global" => CssModuleScopeBlockKind::Global,
        _ => return None,
    };
    let (body_start, body_end) = style_rule_body_bounds_from_ir(ir.source_text(), node)?;
    Some(CssModuleScopeBlock {
        start: node.source_span_start,
        end: node.source_span_end,
        body_start,
        body_end,
        kind,
    })
}

fn collect_declaration_ordinary_rule_slices_from_ir(ir: &TransformIrV0) -> Vec<SimpleRuleSlice> {
    let mut rules = ir
        .nodes()
        .iter()
        .filter(|node| !node.deleted && node.kind == IrNodeKindV0::StyleRule)
        .filter_map(|node| declaration_ordinary_rule_slice_from_ir(ir, node))
        .collect::<Vec<_>>();
    rules.sort_by_key(|rule| (rule.start, rule.end));
    rules
}

fn declaration_ordinary_rule_slice_from_ir(
    ir: &TransformIrV0,
    node: &IrNodeV0,
) -> Option<SimpleRuleSlice> {
    if node.children.iter().any(|child_id| {
        ir.nodes().get(child_id.index()).is_some_and(|child| {
            !child.deleted && matches!(child.kind, IrNodeKindV0::StyleRule | IrNodeKindV0::AtRule)
        })
    }) {
        return None;
    }
    let source = ir.source_text();
    let selector = style_rule_selector_from_ir(ir, node)?.trim().to_string();
    let (body_start, body_end) = style_rule_body_bounds_from_ir(source, node)?;
    let block = source.get(body_start..body_end)?.trim().to_string();
    if selector.is_empty() || block.is_empty() {
        return None;
    }
    let (context_start, context_end) = style_rule_context_from_ir(ir, node);
    Some(SimpleRuleSlice {
        selector,
        block,
        start: node.source_span_start,
        end: node.source_span_end,
        block_start: body_start.saturating_sub(1),
        block_end: body_end,
        context_start,
        context_end,
    })
}

fn style_rule_context_from_ir(ir: &TransformIrV0, node: &IrNodeV0) -> (usize, usize) {
    let Some(parent_id) = node.parent.as_ref() else {
        return (0, ir.source_text().len());
    };
    let Some(parent) = ir.nodes().get(parent_id.index()) else {
        return (0, ir.source_text().len());
    };
    let Some((body_start, body_end)) = style_rule_body_bounds_from_ir(ir.source_text(), parent)
    else {
        return (0, ir.source_text().len());
    };
    (body_start.saturating_sub(1), body_end.saturating_add(1))
}

fn style_rule_selector_from_ir<'source>(
    ir: &'source TransformIrV0,
    node: &IrNodeV0,
) -> Option<&'source str> {
    let source = ir.source_text();
    let rule_source = source.get(node.source_span_start..node.source_span_end)?;
    let open = if let Some(span) = node
        .block_span
        .filter(|s| s.rule_end == node.source_span_end)
    {
        span.open_brace_start.checked_sub(node.source_span_start)?
    } else {
        rule_source.find('{')?
    };
    source
        .get(node.source_span_start..node.source_span_start + open)
        .map(str::trim)
}

fn style_rule_body_bounds_from_ir(source: &str, node: &IrNodeV0) -> Option<(usize, usize)> {
    if let Some(block) = node
        .block_span
        .filter(|s| s.rule_end == node.source_span_end)
    {
        return Some((block.body_start, block.body_end));
    }
    let rule_source = source.get(node.source_span_start..node.source_span_end)?;
    let open = rule_source.find('{')?;
    let close = rule_source.rfind('}')?;
    if open >= close {
        return None;
    }
    Some((
        node.source_span_start.checked_add(open + 1)?,
        node.source_span_start.checked_add(close)?,
    ))
}

fn rule_prelude_contains_comment_before_selector(source: &str, selector_start: usize) -> bool {
    let prelude_start = source
        .get(..selector_start)
        .and_then(|prefix| prefix.rfind([';', '{', '}']))
        .map_or(0, |index| index + 1);
    source
        .get(prelude_start..selector_start)
        .is_some_and(source_text_contains_comment)
}

fn source_text_contains_comment(source: &str) -> bool {
    source.as_bytes().windows(2).any(|bytes| bytes == b"/*")
}

struct CssModuleDeclarationIrViewV0 {
    property_key: CanonicalPropertyKeyV0,
    value: String,
    start: usize,
    end: usize,
}

fn collect_simple_declarations_from_ir(
    ir: &TransformIrV0,
    rule: &SimpleRuleSlice,
) -> Vec<CssModuleDeclarationIrViewV0> {
    let mut declarations = ir
        .nodes()
        .iter()
        .filter(|node| {
            !node.deleted
                && node.kind == IrNodeKindV0::Declaration
                && node.source_span_start >= rule.block_start
                && node.source_span_end <= rule.block_end
        })
        .filter_map(|node| simple_declaration_from_ir(ir, node))
        .collect::<Vec<_>>();
    declarations.sort_by_key(|declaration| declaration.start);
    declarations
}

fn simple_declaration_from_ir(
    ir: &TransformIrV0,
    node: &IrNodeV0,
) -> Option<CssModuleDeclarationIrViewV0> {
    let source = ir
        .source_text()
        .get(node.source_span_start..node.source_span_end)?
        .trim()
        .trim_end_matches(';')
        .trim();
    if source.is_empty() || source_text_contains_comment(source) {
        return None;
    }
    let colon = source.find(':')?;
    let property = source.get(..colon)?.trim();
    let value = source.get(colon + 1..)?.trim();
    if property.is_empty() {
        return None;
    }
    Some(CssModuleDeclarationIrViewV0 {
        property_key: PropertyNameV0::from_authored(property).canonical_key(),
        value: value.to_string(),
        start: node.source_span_start,
        end: node.source_span_end,
    })
}

fn non_overlapping_class_rule_replacements(
    mut replacements: Vec<TransformIrSourceReplacementV0>,
) -> Vec<TransformIrSourceReplacementV0> {
    replacements.sort_by_key(|replacement| replacement.source_span_start);
    let mut retained = Vec::new();
    let mut cursor = 0usize;

    for replacement in replacements {
        if replacement.source_span_start >= cursor {
            cursor = replacement.source_span_end;
            retained.push(replacement);
        }
    }

    retained
}

fn style_rule_deletion_node_ids(
    ir: &TransformIrV0,
    replacements: &[TransformIrSourceReplacementV0],
) -> Result<Vec<IrNodeIdV0>, TransformIrSourceReplacementErrorV0> {
    replacements
        .iter()
        .map(|replacement| style_rule_deletion_node_id(ir, replacement))
        .collect()
}

fn style_rule_deletion_node_id(
    ir: &TransformIrV0,
    replacement: &TransformIrSourceReplacementV0,
) -> Result<IrNodeIdV0, TransformIrSourceReplacementErrorV0> {
    ir.nodes()
        .iter()
        .find(|node| {
            !node.deleted
                && node.kind == IrNodeKindV0::StyleRule
                && node.source_span_start == replacement.source_span_start
                && node.source_span_end == replacement.source_span_end
        })
        .map(|node| node.node_id.clone())
        .ok_or_else(|| TransformIrSourceReplacementErrorV0::MissingNode {
            source_span_start: replacement.source_span_start,
            source_span_end: replacement.source_span_end,
            kind: TransformIrReplacementKindV0::StyleRule,
            candidate_spans: ir
                .nodes()
                .iter()
                .filter(|node| !node.deleted && node.kind == IrNodeKindV0::StyleRule)
                .map(|node| (node.source_span_start, node.source_span_end))
                .collect(),
        })
}

pub(crate) fn strip_resolved_css_module_composes_with_lexer(
    source: &str,
    dialect: StyleDialect,
    resolutions: &[TransformCssModuleComposesResolutionV0],
) -> (String, usize) {
    let replacements =
        collect_resolved_css_module_composes_replacements(source, dialect, resolutions);
    let ranges = replacements
        .iter()
        .map(|replacement| (replacement.source_span_start, replacement.source_span_end))
        .collect::<Vec<_>>();
    remove_source_ranges(source, &ranges)
}

pub(crate) fn strip_resolved_css_module_composes_with_ir_transaction_on_ir(
    ir: &mut TransformIrV0,
    _dialect: StyleDialect,
    resolutions: &[TransformCssModuleComposesResolutionV0],
) -> Result<usize, TransformIrSourceReplacementErrorV0> {
    let replacements = collect_resolved_css_module_composes_replacements_from_ir(ir, resolutions);
    let node_ids = composable_declaration_node_ids(ir, replacements.as_slice())?;
    delete_ir_nodes_in_ir(ir, "composes-resolution", node_ids.as_slice())
}

fn collect_resolved_css_module_composes_replacements(
    source: &str,
    dialect: StyleDialect,
    resolutions: &[TransformCssModuleComposesResolutionV0],
) -> Vec<TransformIrSourceReplacementV0> {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let rules = collect_declaration_ordinary_rule_slices(source, tokens);
    let scope_blocks = collect_css_module_scope_blocks(source, tokens);
    let mut replacements = Vec::new();

    for rule in &rules {
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        let Some(class_names) =
            omena_parser::css_module_composition_owners(&rule.selector, dialect)
        else {
            continue;
        };
        if !class_names
            .iter()
            .all(|class_name| css_module_composes_resolution_exists(class_name, resolutions))
        {
            continue;
        }
        let Some(block_start_index) = tokens.iter().position(|token| {
            token.kind == SyntaxKind::LeftBrace && token_start(token) == rule.block_start
        }) else {
            continue;
        };
        let Some(block_end_index) = matching_right_brace_index(tokens, block_start_index) else {
            continue;
        };
        for declaration in
            collect_simple_declarations_in_block(tokens, block_start_index, block_end_index)
        {
            if css_keyword(declaration.property_key.as_str()).equals("composes") {
                replacements.push(TransformIrSourceReplacementV0 {
                    source_span_start: declaration.start,
                    source_span_end: declaration.end,
                    replacement: String::new(),
                    kind: TransformIrReplacementKindV0::CssModuleComposesTarget,
                });
            }
        }
    }

    replacements
}

fn collect_resolved_css_module_composes_replacements_from_ir(
    ir: &TransformIrV0,
    resolutions: &[TransformCssModuleComposesResolutionV0],
) -> Vec<TransformIrSourceReplacementV0> {
    let rules = collect_declaration_ordinary_rule_slices_from_ir(ir);
    let scope_blocks = collect_css_module_scope_blocks_from_ir(ir);
    let mut replacements = Vec::new();

    for rule in &rules {
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        let Some(class_names) = dialect_from_ir_label(ir.dialect).and_then(|dialect| {
            omena_parser::css_module_composition_owners(&rule.selector, dialect)
        }) else {
            continue;
        };
        if !class_names
            .iter()
            .all(|class_name| css_module_composes_resolution_exists(class_name, resolutions))
        {
            continue;
        }
        for declaration in collect_simple_declarations_from_ir(ir, rule) {
            if css_keyword(declaration.property_key.as_str()).equals("composes") {
                replacements.push(TransformIrSourceReplacementV0 {
                    source_span_start: declaration.start,
                    source_span_end: declaration.end,
                    replacement: String::new(),
                    kind: TransformIrReplacementKindV0::CssModuleComposesTarget,
                });
            }
        }
    }

    replacements
}

fn composable_declaration_node_ids(
    ir: &TransformIrV0,
    replacements: &[TransformIrSourceReplacementV0],
) -> Result<Vec<IrNodeIdV0>, TransformIrSourceReplacementErrorV0> {
    replacements
        .iter()
        .map(|replacement| composable_declaration_node_id(ir, replacement))
        .collect()
}

fn composable_declaration_node_id(
    ir: &TransformIrV0,
    replacement: &TransformIrSourceReplacementV0,
) -> Result<IrNodeIdV0, TransformIrSourceReplacementErrorV0> {
    ir.nodes()
        .iter()
        .find(|node| {
            !node.deleted
                && node.kind == IrNodeKindV0::Declaration
                && node.source_span_start == replacement.source_span_start
                && node.source_span_end == replacement.source_span_end
        })
        .map(|node| node.node_id.clone())
        .ok_or_else(|| TransformIrSourceReplacementErrorV0::MissingNode {
            source_span_start: replacement.source_span_start,
            source_span_end: replacement.source_span_end,
            kind: TransformIrReplacementKindV0::CssModuleComposesTarget,
            candidate_spans: ir
                .nodes()
                .iter()
                .filter(|node| !node.deleted && node.kind == IrNodeKindV0::Declaration)
                .map(|node| (node.source_span_start, node.source_span_end))
                .collect(),
        })
}

pub(crate) fn rewrite_css_module_class_names_with_lexer(
    source: &str,
    dialect: StyleDialect,
    rewrites: &[TransformClassNameRewriteV0],
) -> (String, usize) {
    let replacements =
        collect_css_module_class_name_rewrite_replacements(source, dialect, rewrites);
    let ranges = replacements
        .iter()
        .map(|replacement| {
            (
                replacement.source_span_start,
                replacement.source_span_end,
                replacement.replacement.clone(),
            )
        })
        .collect::<Vec<_>>();
    replace_source_ranges(source, &ranges)
}

pub(crate) fn rewrite_css_module_class_names_with_ir_transaction_on_ir(
    ir: &mut TransformIrV0,
    dialect: StyleDialect,
    rewrites: &[TransformClassNameRewriteV0],
    emit_module_css: bool,
) -> Result<usize, TransformIrSourceReplacementErrorV0> {
    let replacements =
        collect_css_module_class_name_rewrite_replacements_from_ir(ir, dialect, rewrites);
    // Metadata has a distinct owner, even when its text matches another
    // rule. Keep the parser's node identity until the joint commit.
    let metadata = if emit_module_css {
        ir.nodes()
            .iter()
            .filter(|node| {
                !node.deleted
                    && node.kind == IrNodeKindV0::StyleRule
                    && node.parent.is_none()
                    && style_rule_selector_from_ir(ir, node).is_some_and(|s| {
                        s.eq_ignore_ascii_case(":export")
                            || (s
                                .get(..8)
                                .is_some_and(|start| start.eq_ignore_ascii_case(":import("))
                                && s.ends_with(')'))
                    })
            })
            .map(|node| node.node_id.clone())
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let replacements = css_module_class_name_rewrite_node_replacements(replacements.as_slice())?;
    edit_ir_nodes_in_ir(ir, "css-modules-class-hashing", &replacements, &metadata)
}

fn css_module_class_name_rewrite_node_replacements(
    replacements: &[TransformIrSourceReplacementV0],
) -> Result<Vec<TransformIrSourceReplacementV0>, TransformIrSourceReplacementErrorV0> {
    replacements
        .iter()
        .map(|replacement| {
            let kind = match replacement.kind {
                TransformIrReplacementKindV0::StyleRule | TransformIrReplacementKindV0::AtRule => {
                    replacement.kind
                }
                TransformIrReplacementKindV0::CssModuleComposesTarget => {
                    TransformIrReplacementKindV0::Declaration
                }
                _ => {
                    return Err(TransformIrSourceReplacementErrorV0::MissingNode {
                        source_span_start: replacement.source_span_start,
                        source_span_end: replacement.source_span_end,
                        kind: replacement.kind,
                        candidate_spans: Vec::new(),
                    });
                }
            };
            Ok(TransformIrSourceReplacementV0 {
                source_span_start: replacement.source_span_start,
                source_span_end: replacement.source_span_end,
                replacement: replacement.replacement.clone(),
                kind,
            })
        })
        .collect()
}

fn collect_css_module_class_name_rewrite_replacements(
    source: &str,
    dialect: StyleDialect,
    rewrites: &[TransformClassNameRewriteV0],
) -> Vec<TransformIrSourceReplacementV0> {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let rules = collect_declaration_ordinary_rule_slices(source, tokens);
    let scope_blocks = collect_css_module_scope_blocks(source, tokens);
    let mut replacements = Vec::new();

    for block in &scope_blocks {
        replacements.push(TransformIrSourceReplacementV0 {
            source_span_start: block.start,
            source_span_end: block.body_start,
            replacement: String::new(),
            kind: TransformIrReplacementKindV0::StyleRule,
        });
        replacements.push(TransformIrSourceReplacementV0 {
            source_span_start: block.body_end,
            source_span_end: block.end,
            replacement: String::new(),
            kind: TransformIrReplacementKindV0::StyleRule,
        });
    }

    let mut index = 0;
    while index < tokens.len() {
        if tokens[index].kind == SyntaxKind::AtKeyword
            && (css_keyword(&tokens[index].text).equals("@scope")
                || css_keyword(&tokens[index].text).equals("@supports"))
            && let Some(prelude_end_index) = at_rule_prelude_end_index(tokens, index + 1)
        {
            let prelude_start = token_end(&tokens[index]);
            let prelude_end = token_start(&tokens[prelude_end_index]);
            let prelude = &source[prelude_start..prelude_end];
            let rewritten_prelude = if css_keyword(&tokens[index].text).equals("@scope") {
                rewrite_class_selectors_in_selector(dialect, prelude, rewrites)
            } else {
                rewrite_supports_selector_functions(dialect, prelude, rewrites)
            };
            if css_module_scope_kind_for_range(prelude_start, prelude_end, &scope_blocks)
                != Some(CssModuleScopeBlockKind::Global)
                && let Some(rewritten_prelude) = rewritten_prelude
            {
                replacements.push(TransformIrSourceReplacementV0 {
                    source_span_start: prelude_start,
                    source_span_end: prelude_end,
                    replacement: rewritten_prelude,
                    kind: TransformIrReplacementKindV0::AtRule,
                });
            }
            index = prelude_end_index;
            continue;
        }
        index += 1;
    }

    for rule in &rules {
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        if dialect == StyleDialect::Less && less_rule_selector_is_mixin_definition(&rule.selector) {
            continue;
        }
        let Some(rewritten_selector) =
            rewrite_class_selectors_in_selector(dialect, &rule.selector, rewrites)
        else {
            continue;
        };
        replacements.push(TransformIrSourceReplacementV0 {
            source_span_start: rule.start,
            source_span_end: rule.block_start,
            replacement: rewritten_selector,
            kind: TransformIrReplacementKindV0::StyleRule,
        });
    }

    let mut index = 0;
    while index < tokens.len() {
        if tokens[index].kind == SyntaxKind::LeftBrace
            && let Some(close_index) = matching_right_brace_index(tokens, index)
        {
            if css_module_scope_kind_for_range(
                token_start(&tokens[index]),
                token_end(&tokens[close_index]),
                &scope_blocks,
            ) == Some(CssModuleScopeBlockKind::Global)
            {
                index = close_index + 1;
                continue;
            }
            for declaration in collect_simple_declarations_in_block(tokens, index, close_index) {
                if !css_keyword(declaration.property_key.as_str()).equals("composes") {
                    continue;
                }
                let Some(rewritten_value) =
                    rewrite_local_composes_value(&declaration.value, rewrites)
                else {
                    continue;
                };
                replacements.push(TransformIrSourceReplacementV0 {
                    source_span_start: declaration.start,
                    source_span_end: declaration.end,
                    replacement: format!("composes: {rewritten_value};"),
                    kind: TransformIrReplacementKindV0::CssModuleComposesTarget,
                });
            }
            index = close_index + 1;
            continue;
        }
        index += 1;
    }

    replacements
}

fn collect_css_module_class_name_rewrite_replacements_from_ir(
    ir: &TransformIrV0,
    dialect: StyleDialect,
    rewrites: &[TransformClassNameRewriteV0],
) -> Vec<TransformIrSourceReplacementV0> {
    let rules = collect_css_module_class_hashing_rule_slices_from_ir(ir);
    let scope_blocks = collect_css_module_scope_blocks_from_ir(ir);
    let mut replacements = Vec::new();

    for block in &scope_blocks {
        replacements.push(TransformIrSourceReplacementV0 {
            source_span_start: block.start,
            source_span_end: block.body_start,
            replacement: String::new(),
            kind: TransformIrReplacementKindV0::StyleRule,
        });
        replacements.push(TransformIrSourceReplacementV0 {
            source_span_start: block.body_end,
            source_span_end: block.end,
            replacement: String::new(),
            kind: TransformIrReplacementKindV0::StyleRule,
        });
    }

    for at_rule in collect_css_module_class_hashing_at_rule_preludes_from_ir(ir) {
        if css_module_scope_kind_for_range(
            at_rule.prelude_start,
            at_rule.prelude_end,
            &scope_blocks,
        ) == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        let rewritten_prelude = if css_keyword(at_rule.keyword).equals("@scope") {
            rewrite_class_selectors_in_selector(dialect, at_rule.prelude, rewrites)
        } else {
            rewrite_supports_selector_functions(dialect, at_rule.prelude, rewrites)
        };
        if let Some(rewritten_prelude) = rewritten_prelude {
            replacements.push(TransformIrSourceReplacementV0 {
                source_span_start: at_rule.prelude_start,
                source_span_end: at_rule.prelude_end,
                replacement: rewritten_prelude,
                kind: TransformIrReplacementKindV0::AtRule,
            });
        }
    }

    for rule in &rules {
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        if dialect == StyleDialect::Less && less_rule_selector_is_mixin_definition(&rule.selector) {
            continue;
        }
        let Some(rewritten_selector) =
            rewrite_class_selectors_in_selector(dialect, &rule.selector, rewrites)
        else {
            continue;
        };
        replacements.push(TransformIrSourceReplacementV0 {
            source_span_start: rule.start,
            source_span_end: rule.block_start,
            replacement: rewritten_selector,
            kind: TransformIrReplacementKindV0::StyleRule,
        });
    }

    for rule in &rules {
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        for declaration in collect_composes_declarations_from_ir_rule(ir, rule) {
            if !css_keyword(declaration.property_key.as_str()).equals("composes") {
                continue;
            }
            let Some(rewritten_value) = rewrite_local_composes_value(&declaration.value, rewrites)
            else {
                continue;
            };
            replacements.push(TransformIrSourceReplacementV0 {
                source_span_start: declaration.start,
                source_span_end: declaration.end,
                replacement: format!("composes: {rewritten_value};"),
                kind: TransformIrReplacementKindV0::StyleRule,
            });
        }
    }

    replacements
}

fn collect_composes_declarations_from_ir_rule(
    ir: &TransformIrV0,
    rule: &SimpleRuleSlice,
) -> Vec<CssModuleDeclarationIrViewV0> {
    let Some(body_start) = rule.block_start.checked_add(1) else {
        return Vec::new();
    };
    let Some(body) = ir.source_text().get(body_start..rule.block_end) else {
        return Vec::new();
    };
    if source_text_contains_comment(body) || body.contains(['{', '}']) {
        return Vec::new();
    }

    let mut declarations = Vec::new();
    let mut segment_start = 0usize;
    for segment_end in body
        .match_indices(';')
        .map(|(index, semicolon)| index + semicolon.len())
    {
        if let Some(declaration) =
            composes_declaration_from_body_segment(body, body_start, segment_start, segment_end)
        {
            declarations.push(declaration);
        }
        segment_start = segment_end;
    }
    if segment_start < body.len()
        && let Some(declaration) =
            composes_declaration_from_body_segment(body, body_start, segment_start, body.len())
    {
        declarations.push(declaration);
    }
    declarations
}

fn composes_declaration_from_body_segment(
    body: &str,
    body_start: usize,
    segment_start: usize,
    segment_end: usize,
) -> Option<CssModuleDeclarationIrViewV0> {
    let segment = body.get(segment_start..segment_end)?;
    let leading_trim = segment.len().saturating_sub(segment.trim_start().len());
    let trailing_trim = segment.trim_end().len();
    let declaration_start = segment_start.checked_add(leading_trim)?;
    let declaration_end = segment_start.checked_add(trailing_trim)?;
    let declaration = body.get(declaration_start..declaration_end)?;
    let declaration_without_semicolon = declaration.trim_end_matches(';').trim_end();
    let colon = declaration_without_semicolon.find(':')?;
    let property = declaration_without_semicolon.get(..colon)?.trim();
    let property_key = PropertyNameV0::from_authored(property).canonical_key();
    if !css_keyword(property).equals("composes") {
        return None;
    }
    let value = declaration_without_semicolon.get(colon + 1..)?.trim();
    if value.is_empty() {
        return None;
    }
    Some(CssModuleDeclarationIrViewV0 {
        property_key,
        value: value.to_string(),
        start: body_start.checked_add(declaration_start)?,
        end: body_start.checked_add(declaration_end)?,
    })
}

fn collect_css_module_class_hashing_rule_slices_from_ir(
    ir: &TransformIrV0,
) -> Vec<SimpleRuleSlice> {
    let mut rules = ir
        .nodes()
        .iter()
        .filter(|node| !node.deleted && node.kind == IrNodeKindV0::StyleRule)
        .filter_map(|node| css_module_class_hashing_rule_slice_from_ir(ir, node))
        .collect::<Vec<_>>();
    rules.sort_by_key(|rule| (rule.start, rule.end));
    rules
}

fn css_module_class_hashing_rule_slice_from_ir(
    ir: &TransformIrV0,
    node: &IrNodeV0,
) -> Option<SimpleRuleSlice> {
    let source = ir.source_text();
    // Only the selector is rewritten. Nested rules, comments, empty rules
    // and braces inside a string or URL do not change its eligibility.
    let (body_start, body_end) = style_rule_body_bounds_from_ir(source, node)?;
    let selector = source
        .get(node.source_span_start..body_start.checked_sub(1)?)?
        .trim()
        .to_string();
    if selector.is_empty() || matches!(selector.to_ascii_lowercase().as_str(), ":local" | ":global")
    {
        return None;
    }
    let block = source.get(body_start..body_end)?.trim().to_string();
    let (context_start, context_end) = style_rule_context_from_ir(ir, node);
    Some(SimpleRuleSlice {
        selector,
        block,
        start: node.source_span_start,
        end: node.source_span_end,
        block_start: body_start.saturating_sub(1),
        block_end: body_end,
        context_start,
        context_end,
    })
}

struct CssModuleAtRulePreludeIrViewV0<'source> {
    keyword: &'source str,
    prelude: &'source str,
    prelude_start: usize,
    prelude_end: usize,
}

fn collect_css_module_class_hashing_at_rule_preludes_from_ir(
    ir: &TransformIrV0,
) -> Vec<CssModuleAtRulePreludeIrViewV0<'_>> {
    let mut at_rules = ir
        .nodes()
        .iter()
        .filter(|node| !node.deleted && node.kind == IrNodeKindV0::AtRule)
        .filter_map(|node| css_module_class_hashing_at_rule_prelude_from_ir(ir, node))
        .collect::<Vec<_>>();
    at_rules.sort_by_key(|at_rule| (at_rule.prelude_start, at_rule.prelude_end));
    at_rules
}

fn css_module_class_hashing_at_rule_prelude_from_ir<'source>(
    ir: &'source TransformIrV0,
    node: &IrNodeV0,
) -> Option<CssModuleAtRulePreludeIrViewV0<'source>> {
    let source = ir.source_text();
    let node_source = source.get(node.source_span_start..node.source_span_end)?;
    let trimmed_offset = node_source
        .len()
        .saturating_sub(node_source.trim_start().len());
    let keyword_start = node.source_span_start.checked_add(trimmed_offset)?;
    let keyword = if source
        .get(keyword_start..keyword_start.checked_add("@scope".len())?)?
        .eq_ignore_ascii_case("@scope")
    {
        "@scope"
    } else if source
        .get(keyword_start..keyword_start.checked_add("@supports".len())?)?
        .eq_ignore_ascii_case("@supports")
    {
        "@supports"
    } else {
        return None;
    };
    let prelude_start = keyword_start.checked_add(keyword.len())?;
    let block_start = at_rule_block_start_from_source(source, prelude_start, node.source_span_end)?;
    let prelude = source.get(prelude_start..block_start)?;
    Some(CssModuleAtRulePreludeIrViewV0 {
        keyword,
        prelude,
        prelude_start,
        prelude_end: block_start,
    })
}

fn at_rule_block_start_from_source(source: &str, start: usize, end: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = start;
    let mut quote = None;
    let mut escaped = false;
    let mut in_comment = false;

    while index < end {
        let byte = *bytes.get(index)?;
        if in_comment {
            if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                in_comment = false;
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        if let Some(quote_byte) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == quote_byte {
                quote = None;
            }
            index += 1;
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            in_comment = true;
            index += 2;
            continue;
        }
        if byte == b'\'' || byte == b'"' {
            quote = Some(byte);
            index += 1;
            continue;
        }
        if byte == b'{' {
            return Some(index);
        }
        index += 1;
    }

    None
}

pub(crate) fn local_css_module_composes_resolutions_with_lexer(
    source: &str,
    dialect: StyleDialect,
) -> Vec<TransformCssModuleComposesResolutionV0> {
    let edges = collect_local_css_module_composes_edges(source, dialect);
    local_css_module_composes_resolutions_from_edges(edges.as_slice())
}

pub(crate) fn local_css_module_composes_resolutions_from_ir(
    ir: &TransformIrV0,
) -> Vec<TransformCssModuleComposesResolutionV0> {
    let edges = collect_local_css_module_composes_edges_from_ir(ir);
    local_css_module_composes_resolutions_from_edges(edges.as_slice())
}

fn local_css_module_composes_resolutions_from_edges(
    edges: &[LocalCssModuleComposesEdge],
) -> Vec<TransformCssModuleComposesResolutionV0> {
    let graph = edges
        .iter()
        .map(|edge| (edge.owner_class_name.clone(), edge.clone()))
        .collect::<BTreeMap<_, _>>();
    let mut resolutions = Vec::new();

    for owner_class_name in graph.keys() {
        let mut exported_class_names = Vec::<String>::new();
        let mut visited_class_names = BTreeSet::<String>::new();
        let mut queue = VecDeque::from([owner_class_name.clone()]);
        while let Some(class_name) = queue.pop_front() {
            if !visited_class_names.insert(class_name.clone()) {
                continue;
            }
            push_unique_string(&mut exported_class_names, class_name.clone());
            let Some(edge) = graph.get(&class_name) else {
                continue;
            };
            for exported_class_name in &edge.exported_class_names {
                push_unique_string(&mut exported_class_names, exported_class_name.clone());
            }
            for target_class_name in &edge.local_target_class_names {
                queue.push_back(target_class_name.clone());
            }
        }
        if exported_class_names.len() <= 1 {
            continue;
        }
        resolutions.push(TransformCssModuleComposesResolutionV0 {
            local_class_name: owner_class_name.clone(),
            exported_class_names,
        });
    }

    resolutions
}

fn css_module_composes_resolution_exists(
    class_name: &str,
    resolutions: &[TransformCssModuleComposesResolutionV0],
) -> bool {
    resolutions.iter().any(|resolution| {
        !resolution.exported_class_names.is_empty()
            && normalize_reachable_class_name(&resolution.local_class_name)
                .is_some_and(|resolved_name| css_identifier_names_match(resolved_name, class_name))
            && resolution
                .exported_class_names
                .iter()
                .all(|name| normalize_reachable_class_name(name).is_some())
    })
}

fn less_rule_selector_is_mixin_definition(selector: &str) -> bool {
    let selector = selector.trim();
    let Some(prefix) = selector.chars().next() else {
        return false;
    };
    if !matches!(prefix, '.' | '#') {
        return false;
    }

    let name_start = prefix.len_utf8();
    let name_end = css_class_selector_name_end(selector, name_start);
    if name_end == name_start {
        return false;
    }

    let after_name = selector[name_end..].trim_start();
    let open_paren_index = name_end + selector[name_end..].len() - after_name.len();
    if !after_name.starts_with('(') {
        return false;
    }

    let Some(function_end) = matching_function_end(selector, open_paren_index) else {
        return false;
    };
    let suffix = selector[function_end..].trim();
    suffix.is_empty()
        || suffix
            .get(.."when".len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("when"))
}

fn rewrite_class_selectors_in_selector(
    dialect: StyleDialect,
    selector: &str,
    rewrites: &[TransformClassNameRewriteV0],
) -> Option<String> {
    use omena_parser::CssModuleSelectorSiteV0;
    let mut output = String::new();
    let mut cursor = 0;
    for site in omena_parser::css_module_selector_sites(selector, dialect) {
        let (span, replacement) = match site {
            CssModuleSelectorSiteV0::ScopeMarker(range) => (range, ""),
            CssModuleSelectorSiteV0::LocalClass(range) => {
                let Some(name) = rewritten_class_name_for(&selector[range.clone()], rewrites)
                else {
                    continue;
                };
                (range, name)
            }
        };
        output.push_str(&selector[cursor..span.start]);
        output.push_str(replacement);
        cursor = span.end;
    }
    if cursor == 0 {
        return None;
    }
    output.push_str(&selector[cursor..]);
    Some(output)
}

fn rewrite_supports_selector_functions(
    dialect: StyleDialect,
    prelude: &str,
    rewrites: &[TransformClassNameRewriteV0],
) -> Option<String> {
    let mut output = String::with_capacity(prelude.len());
    let mut index = 0usize;
    let mut changed = false;
    let mut quote: Option<char> = None;

    while index < prelude.len() {
        let ch = prelude[index..].chars().next()?;

        if let Some(quote_ch) = quote {
            output.push(ch);
            index += ch.len_utf8();
            if ch == '\\' {
                if let Some(escaped) = prelude[index..].chars().next() {
                    output.push(escaped);
                    index += escaped.len_utf8();
                }
            } else if ch == quote_ch {
                quote = None;
            }
            continue;
        }

        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            output.push(ch);
            index += ch.len_utf8();
            continue;
        }

        if starts_with_css_function_name(prelude, index, "selector") {
            let open_paren_index = index + "selector".len();
            let function_end = matching_function_end(prelude, open_paren_index)?;
            let inner_start = open_paren_index + 1;
            let inner_end = function_end.saturating_sub(1);
            output.push_str(&prelude[index..inner_start]);
            let inner = &prelude[inner_start..inner_end];
            if let Some(rewritten_inner) =
                rewrite_class_selectors_in_selector(dialect, inner, rewrites)
            {
                output.push_str(&rewritten_inner);
                changed = true;
            } else {
                output.push_str(inner);
            }
            output.push(')');
            index = function_end;
            continue;
        }

        output.push(ch);
        index += ch.len_utf8();
    }

    changed.then_some(output)
}

fn starts_with_css_function_name(text: &str, index: usize, name: &str) -> bool {
    if index > 0
        && let Some(previous) = text[..index].chars().next_back()
        && css_function_name_codepoint(previous)
    {
        return false;
    }
    let Some(candidate) = text.get(index..index + name.len()) else {
        return false;
    };
    candidate.eq_ignore_ascii_case(name) && text[index + name.len()..].starts_with('(')
}

fn css_function_name_codepoint(ch: char) -> bool {
    omena_syntax::ident::is_ascii_word_continue(ch)
}

fn rewrite_local_composes_value(
    value: &str,
    rewrites: &[TransformClassNameRewriteV0],
) -> Option<String> {
    if value
        .split_whitespace()
        .any(|part| part.eq_ignore_ascii_case("from") || part.eq_ignore_ascii_case("global"))
        || value.contains(',')
    {
        return None;
    }
    let mut changed = false;
    let mut parts = Vec::new();
    for part in value.split_whitespace() {
        if parse_global_composes_part(part).is_some() {
            parts.push(part.to_string());
            continue;
        }
        if !css_identifier_text_is_plain(part) && !part.contains('\\') {
            return None;
        }
        if let Some(rewritten_name) = rewritten_class_name_for(part, rewrites) {
            changed = true;
            parts.push(rewritten_name.to_string());
        } else {
            parts.push(part.to_string());
        }
    }
    changed.then(|| parts.join(" "))
}

fn parse_global_composes_part(part: &str) -> Option<&str> {
    const GLOBAL_PREFIX: &str = "global(";
    if !starts_with_ascii_case_insensitive(part, GLOBAL_PREFIX) {
        return None;
    }
    let end = matching_function_end(part, GLOBAL_PREFIX.len() - 1)?;
    if end != part.len() {
        return None;
    }
    let inner = part[GLOBAL_PREFIX.len()..end.saturating_sub(1)].trim();
    let class_name = normalize_reachable_class_name(inner)?;
    css_identifier_text_is_plain(class_name).then_some(class_name)
}

fn local_composes_target_names(value: &str) -> Vec<String> {
    local_composes_names(value, false)
}

fn local_composes_export_names(value: &str) -> Vec<String> {
    local_composes_names(value, true)
}

fn local_composes_names(value: &str, include_global_function_names: bool) -> Vec<String> {
    if value.contains(',') {
        return Vec::new();
    }
    let parts = value.split_whitespace().collect::<Vec<_>>();
    if parts
        .iter()
        .any(|part| part.eq_ignore_ascii_case("from") || part.eq_ignore_ascii_case("global"))
    {
        return Vec::new();
    }

    let mut names = Vec::new();
    for part in parts {
        if let Some(global_name) = parse_global_composes_part(part) {
            if include_global_function_names {
                push_unique_string(&mut names, global_name.to_string());
            }
            continue;
        }
        if !css_identifier_text_is_plain(part) && !part.contains('\\') {
            return Vec::new();
        }
        push_unique_string(&mut names, part.to_string());
    }
    names
}

fn collect_local_css_module_composes_edges(
    source: &str,
    dialect: StyleDialect,
) -> Vec<LocalCssModuleComposesEdge> {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let rules = collect_declaration_ordinary_rule_slices(source, tokens);
    let scope_blocks = collect_css_module_scope_blocks(source, tokens);
    let mut edges = Vec::new();

    for rule in &rules {
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        let Some(owner_class_names) =
            omena_parser::css_module_composition_owners(&rule.selector, dialect)
        else {
            continue;
        };
        let Some(block_start_index) = tokens.iter().position(|token| {
            token.kind == SyntaxKind::LeftBrace && token_start(token) == rule.block_start
        }) else {
            continue;
        };
        let Some(block_end_index) = matching_right_brace_index(tokens, block_start_index) else {
            continue;
        };
        for declaration in
            collect_simple_declarations_in_block(tokens, block_start_index, block_end_index)
        {
            if !css_keyword(declaration.property_key.as_str()).equals("composes") {
                continue;
            }
            let local_target_class_names = local_composes_target_names(&declaration.value);
            let exported_target_class_names = local_composes_export_names(&declaration.value);
            if local_target_class_names.is_empty() && exported_target_class_names.is_empty() {
                continue;
            }
            for owner_class_name in &owner_class_names {
                let mut exported_class_names = vec![owner_class_name.clone()];
                for target_class_name in &exported_target_class_names {
                    push_unique_string(&mut exported_class_names, target_class_name.clone());
                }
                edges.push(LocalCssModuleComposesEdge {
                    owner_class_name: owner_class_name.clone(),
                    local_target_class_names: local_target_class_names.clone(),
                    exported_class_names,
                });
            }
        }
    }

    edges
}

fn collect_local_css_module_composes_edges_from_ir(
    ir: &TransformIrV0,
) -> Vec<LocalCssModuleComposesEdge> {
    let rules = collect_declaration_ordinary_rule_slices_from_ir(ir);
    let scope_blocks = collect_css_module_scope_blocks_from_ir(ir);
    let mut edges = Vec::new();

    for rule in &rules {
        if css_module_scope_kind_for_range(rule.start, rule.end, &scope_blocks)
            == Some(CssModuleScopeBlockKind::Global)
        {
            continue;
        }
        let Some(owner_class_names) = dialect_from_ir_label(ir.dialect).and_then(|dialect| {
            omena_parser::css_module_composition_owners(&rule.selector, dialect)
        }) else {
            continue;
        };
        for declaration in collect_simple_declarations_from_ir(ir, rule) {
            if !css_keyword(declaration.property_key.as_str()).equals("composes") {
                continue;
            }
            let local_target_class_names = local_composes_target_names(&declaration.value);
            let exported_target_class_names = local_composes_export_names(&declaration.value);
            if local_target_class_names.is_empty() && exported_target_class_names.is_empty() {
                continue;
            }
            for owner_class_name in &owner_class_names {
                let mut exported_class_names = vec![owner_class_name.clone()];
                for target_class_name in &exported_target_class_names {
                    push_unique_string(&mut exported_class_names, target_class_name.clone());
                }
                edges.push(LocalCssModuleComposesEdge {
                    owner_class_name: owner_class_name.clone(),
                    local_target_class_names: local_target_class_names.clone(),
                    exported_class_names,
                });
            }
        }
    }

    edges
}

fn rewritten_class_name_for<'a>(
    class_name: &str,
    rewrites: &'a [TransformClassNameRewriteV0],
) -> Option<&'a str> {
    rewrites
        .iter()
        .find_map(|rewrite| {
            let original_name = normalize_reachable_class_name(&rewrite.original_name)?;
            let rewritten_name = normalize_reachable_class_name(&rewrite.rewritten_name)?;
            (original_name == class_name).then_some(rewritten_name)
        })
        .or_else(|| {
            rewrites.iter().find_map(|rewrite| {
                let original_name = normalize_reachable_class_name(&rewrite.original_name)?;
                let rewritten_name = normalize_reachable_class_name(&rewrite.rewritten_name)?;
                css_identifier_names_match(original_name, class_name).then_some(rewritten_name)
            })
        })
}

#[cfg(test)]
mod module_transactions {
    use super::*;
    use omena_transform_cst::{lower_transform_ir_from_source, print_transform_ir_css};

    #[test]
    fn removing_the_owner_of_a_planned_edit_aborts_the_whole_batch() -> Result<(), String> {
        let css = ".a{color:red}.b{color:blue}";
        let mut ir = lower_transform_ir_from_source(css, StyleDialect::Css, "overlap");
        let epoch = ir.ir_epoch();
        let before = print_transform_ir_css(&ir).map_err(|e| format!("{e:?}"))?;
        let ids = ir
            .nodes()
            .iter()
            .filter(|node| node.kind == IrNodeKindV0::StyleRule)
            .map(|node| node.node_id.clone())
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 2);
        let replacements = collect_css_module_class_name_rewrite_replacements_from_ir(
            &ir,
            StyleDialect::Css,
            &[TransformClassNameRewriteV0 {
                original_name: "a".into(),
                rewritten_name: "_a".into(),
            }],
        );
        assert_eq!(replacements.len(), 1);
        let result = edit_ir_nodes_in_ir(&mut ir, "class-hash", &replacements, &ids);
        assert!(
            matches!(
                result,
                Err(TransformIrSourceReplacementErrorV0::IncompatibleNodeSpan { .. })
            ),
            "{result:?}"
        );
        assert_eq!(ir.ir_epoch(), epoch);
        assert_eq!(
            print_transform_ir_css(&ir).map_err(|e| format!("{e:?}"))?,
            before
        );
        Ok(())
    }

    #[test]
    fn metadata_and_selector_edits_commit_once() -> Result<(), String> {
        let source = ":export { brand: blue; } .a {color:red} :export { other: black; }";
        let mut ir = lower_transform_ir_from_source(source, StyleDialect::Css, "class-hash");
        let epoch = ir.ir_epoch();
        let rewrites = [TransformClassNameRewriteV0 {
            original_name: "a".into(),
            rewritten_name: "_a".into(),
        }];
        let changed = rewrite_css_module_class_names_with_ir_transaction_on_ir(
            &mut ir,
            StyleDialect::Css,
            &rewrites,
            true,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(ir.ir_epoch(), epoch + 1);
        assert_eq!(changed, 3);
        let css = print_transform_ir_css(&ir).map_err(|e| format!("{e:?}"))?;
        assert!(
            css.contains("._a") && css.contains("red") && !css.contains(":export"),
            "{css}"
        );
        Ok(())
    }
}
