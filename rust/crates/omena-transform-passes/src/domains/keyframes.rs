use omena_parser::{StyleDialect, static_animation_reads, static_keyframes_name};
use omena_syntax::{SyntaxKind, ident::decode_css_identifier_escapes};
use omena_transform_cst::{IrNodeIdV0, IrNodeKindV0, IrNodeV0, TransformIrV0};

use crate::runtime::lex_cache::lex_cached as lex;

use crate::{
    domains::{
        css_module_global::{CssModuleScopeBlock, CssModuleScopeBlockKind},
        reachability::{
            rule_matches_reachable_class_context, rule_slice_matches_reachable_class_context,
        },
    },
    helpers::{
        collections::push_unique_string,
        identifiers::css_identifier_names_match,
        ir_transaction::{
            TransformIrReplacementKindV0, TransformIrSourceReplacementErrorV0,
            TransformIrSourceReplacementV0, delete_ir_nodes_in_ir,
        },
        rules::collect_declaration_ordinary_rule_slices,
        source_rewrite::remove_source_ranges,
        tokens::{matching_right_brace_index, skip_whitespace_tokens, token_end, token_start},
    },
    model::TransformSemanticRemovalCandidate,
};

use super::css_module_global::{collect_css_module_scope_blocks, css_module_scope_kind_for_range};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyframesRuleSlice {
    pub(crate) name: String,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

pub(crate) fn tree_shake_css_keyframes_with_lexer(
    source: &str,
    dialect: StyleDialect,
    reachable_keyframe_names: &[String],
    reachable_class_names: &[String],
) -> (String, Vec<TransformSemanticRemovalCandidate>) {
    let removals = collect_tree_shake_css_keyframe_removals(
        source,
        dialect,
        reachable_keyframe_names,
        reachable_class_names,
    );
    let replacements = keyframe_removal_replacements(removals.as_slice());
    let ranges = replacements
        .iter()
        .map(|replacement| (replacement.source_span_start, replacement.source_span_end))
        .collect::<Vec<_>>();
    let (output, _) = remove_source_ranges(source, &ranges);
    (output, removals)
}

pub(crate) fn tree_shake_css_keyframes_with_ir_transaction_on_ir(
    ir: &mut TransformIrV0,
    _dialect: StyleDialect,
    reachable_keyframe_names: &[String],
    reachable_class_names: &[String],
) -> Result<Vec<TransformSemanticRemovalCandidate>, TransformIrSourceReplacementErrorV0> {
    let removals = collect_tree_shake_css_keyframe_removals_from_ir(
        ir,
        reachable_keyframe_names,
        reachable_class_names,
    );
    let node_ids = keyframe_removal_node_ids(ir, removals.as_slice())?;
    delete_ir_nodes_in_ir(ir, "tree-shake-keyframes", node_ids.as_slice())?;
    Ok(removals)
}

fn collect_tree_shake_css_keyframe_removals(
    source: &str,
    dialect: StyleDialect,
    reachable_keyframe_names: &[String],
    reachable_class_names: &[String],
) -> Vec<TransformSemanticRemovalCandidate> {
    let lexed = lex(source, dialect);
    let tokens = lexed.tokens();
    let keyframes = collect_keyframes_rules(tokens);
    if keyframes.is_empty() {
        return Vec::new();
    }

    let Some(mut referenced_names) =
        collect_referenced_keyframe_names(source, tokens, reachable_class_names)
    else {
        return Vec::new();
    };
    for name in reachable_keyframe_names {
        push_unique_string(&mut referenced_names, name.clone());
    }

    keyframes
        .iter()
        .filter(|keyframe| !keyframe_name_is_reachable(&keyframe.name, &referenced_names))
        .map(|keyframe| TransformSemanticRemovalCandidate {
            symbol_kind: "keyframes",
            name: keyframe.name.clone(),
            source_span_start: keyframe.start,
            source_span_end: keyframe.end,
            reason: "keyframes name was absent from animation references and the closed-style-world reachable keyframe set",
        })
        .collect::<Vec<_>>()
}

pub(crate) fn collect_tree_shake_css_keyframe_removals_from_ir(
    ir: &TransformIrV0,
    reachable_keyframe_names: &[String],
    reachable_class_names: &[String],
) -> Vec<TransformSemanticRemovalCandidate> {
    let keyframes = collect_keyframes_rules_from_ir(ir);
    if keyframes.is_empty() {
        return Vec::new();
    }

    let Some(mut referenced_names) =
        collect_referenced_keyframe_names_from_ir(ir, reachable_class_names)
    else {
        return Vec::new();
    };
    for name in reachable_keyframe_names {
        push_unique_string(&mut referenced_names, name.clone());
    }

    keyframes
        .iter()
        .filter(|keyframe| !keyframe_name_is_reachable(&keyframe.name, &referenced_names))
        .map(|keyframe| TransformSemanticRemovalCandidate {
            symbol_kind: "keyframes",
            name: keyframe.name.clone(),
            source_span_start: keyframe.start,
            source_span_end: keyframe.end,
            reason: "keyframes name was absent from animation references and the closed-style-world reachable keyframe set",
        })
        .collect::<Vec<_>>()
}

fn keyframe_removal_replacements(
    removals: &[TransformSemanticRemovalCandidate],
) -> Vec<TransformIrSourceReplacementV0> {
    removals
        .iter()
        .map(|removal| TransformIrSourceReplacementV0 {
            source_span_start: removal.source_span_start,
            source_span_end: removal.source_span_end,
            replacement: String::new(),
            kind: TransformIrReplacementKindV0::AtRule,
        })
        .collect::<Vec<_>>()
}

fn keyframe_removal_node_ids(
    ir: &TransformIrV0,
    removals: &[TransformSemanticRemovalCandidate],
) -> Result<Vec<IrNodeIdV0>, TransformIrSourceReplacementErrorV0> {
    removals
        .iter()
        .map(|removal| keyframe_removal_node_id(ir, removal))
        .collect()
}

fn keyframe_removal_node_id(
    ir: &TransformIrV0,
    removal: &TransformSemanticRemovalCandidate,
) -> Result<IrNodeIdV0, TransformIrSourceReplacementErrorV0> {
    ir.nodes()
        .iter()
        .find(|node| {
            !node.deleted
                && node.kind == IrNodeKindV0::AtRule
                && node.source_span_start == removal.source_span_start
                && node.source_span_end == removal.source_span_end
        })
        .map(|node| node.node_id.clone())
        .ok_or_else(|| TransformIrSourceReplacementErrorV0::MissingNode {
            source_span_start: removal.source_span_start,
            source_span_end: removal.source_span_end,
            kind: TransformIrReplacementKindV0::AtRule,
            candidate_spans: ir
                .nodes()
                .iter()
                .filter(|node| !node.deleted && node.kind == IrNodeKindV0::AtRule)
                .map(|node| (node.source_span_start, node.source_span_end))
                .collect(),
        })
}

pub(crate) fn collect_keyframes_rules(
    tokens: &[omena_parser::LexedToken],
) -> Vec<KeyframesRuleSlice> {
    let mut rules = Vec::new();
    let mut index = 0;

    while index < tokens.len() {
        if tokens[index].kind == SyntaxKind::AtKeyword
            && is_keyframes_at_keyword(&tokens[index].text)
            && let Some((rule, next_index)) = parse_keyframes_rule(tokens, index)
        {
            rules.push(rule);
            index = next_index;
            continue;
        }
        index += 1;
    }

    rules
}

pub(crate) fn collect_keyframes_rules_from_ir(ir: &TransformIrV0) -> Vec<KeyframesRuleSlice> {
    let mut rules = ir
        .nodes()
        .iter()
        .filter(|node| !node.deleted && node.kind == IrNodeKindV0::AtRule)
        .filter_map(|node| keyframes_rule_from_ir(ir, node))
        .collect::<Vec<_>>();
    rules.sort_by_key(|rule| (rule.start, rule.end));
    rules
}

fn keyframes_rule_from_ir(ir: &TransformIrV0, node: &IrNodeV0) -> Option<KeyframesRuleSlice> {
    let source = ir.source_text();
    let node_source = source.get(node.source_span_start..node.source_span_end)?;
    let leading_offset = node_source
        .len()
        .saturating_sub(node_source.trim_start().len());
    let at_keyword_start = node.source_span_start.checked_add(leading_offset)?;
    let at_rule_source = source.get(at_keyword_start..node.source_span_end)?;
    let keyword_len = at_rule_source
        .find(|ch: char| ch.is_whitespace() || matches!(ch, '{' | '(' | ';'))
        .unwrap_or(at_rule_source.len());
    let keyword_end = at_keyword_start.checked_add(keyword_len)?;
    if !is_keyframes_at_keyword(source.get(at_keyword_start..keyword_end)?) {
        return None;
    }
    let block_start = find_keyframes_block_start(source, keyword_end, node.source_span_end)?;
    let name = static_keyframes_name(source.get(keyword_end..block_start)?)?;
    Some(KeyframesRuleSlice {
        name,
        start: at_keyword_start,
        end: node.source_span_end,
    })
}

fn find_keyframes_block_start(source: &str, start: usize, end: usize) -> Option<usize> {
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
        if byte == b';' {
            return None;
        }
        index += 1;
    }
    None
}

pub(crate) fn is_keyframes_at_keyword(text: &str) -> bool {
    matches!(
        text.to_ascii_lowercase().as_str(),
        "@keyframes" | "@-webkit-keyframes"
    )
}

fn parse_keyframes_rule(
    tokens: &[omena_parser::LexedToken],
    at_keyframes_index: usize,
) -> Option<(KeyframesRuleSlice, usize)> {
    let name_index = skip_whitespace_tokens(tokens, at_keyframes_index + 1, tokens.len());
    let name_token = tokens.get(name_index)?;
    let name = static_keyframes_name(&name_token.text)?;
    let mut index = name_index + 1;
    while index < tokens.len() {
        match tokens[index].kind {
            SyntaxKind::Semicolon => return None,
            SyntaxKind::LeftBrace => {
                let close_index = matching_right_brace_index(tokens, index)?;
                return Some((
                    KeyframesRuleSlice {
                        name,
                        start: token_start(&tokens[at_keyframes_index]),
                        end: token_end(&tokens[close_index]),
                    },
                    close_index + 1,
                ));
            }
            _ => index += 1,
        }
    }

    None
}

/// Lexer shadow. A missing ordinary-rule slice (comments, nesting, or an
/// incomplete selector) cannot establish that the declaration is dead.
pub(crate) fn collect_referenced_keyframe_names(
    source: &str,
    tokens: &[omena_parser::LexedToken],
    reachable_class_names: &[String],
) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let scope_blocks = collect_css_module_scope_blocks(source, tokens);
    let dead = collect_declaration_ordinary_rule_slices(source, tokens)
        .into_iter()
        .filter(|rule| {
            !rule_slice_matches_reachable_class_context(rule, &scope_blocks, reachable_class_names)
        })
        .map(|r| r.block_start..r.block_end)
        .collect::<Vec<_>>();
    for (index, property) in tokens.iter().enumerate() {
        if property.kind != SyntaxKind::Ident || !may_read_animation(&property.text) {
            continue;
        }
        let Some((colon, _)) = tokens
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(_, t)| !t.kind.is_trivia())
            .filter(|(_, t)| t.kind == SyntaxKind::Colon)
        else {
            continue;
        };
        let start = token_start(property);
        if dead.iter().any(|r| r.contains(&start)) {
            continue;
        }
        let end = tokens[colon + 1..]
            .iter()
            .find(|t| matches!(t.kind, SyntaxKind::RightBrace | SyntaxKind::Semicolon))
            .map_or(source.len(), token_start);
        for name in static_animation_reads(source.get(start..end)?)? {
            push_unique_string(&mut names, name);
        }
    }
    Some(names)
}

// This is a negative fast path only. Escapes and comments go to the parser.
fn may_read_animation(source: &str) -> bool {
    source
        .as_bytes()
        .windows(9)
        .any(|w| w.eq_ignore_ascii_case(b"animation"))
        || source.contains('\\')
}

pub(crate) fn collect_referenced_keyframe_names_from_ir(
    ir: &TransformIrV0,
    reachable_class_names: &[String],
) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let scope_blocks = collect_css_module_scope_blocks_from_ir(ir);
    for declaration in ir
        .nodes()
        .iter()
        .filter(|n| !n.deleted && n.kind == IrNodeKindV0::Declaration)
    {
        let source = ir
            .source_text()
            .get(declaration.source_span_start..declaration.source_span_end)?;
        if !may_read_animation(source) {
            continue;
        }
        let Some(reads) = static_animation_reads(source) else {
            if !is_unreachable_declaration(ir, declaration, &scope_blocks, reachable_class_names) {
                return None;
            }
            continue;
        };
        if !reads.is_empty()
            && !is_unreachable_declaration(ir, declaration, &scope_blocks, reachable_class_names)
        {
            for name in reads {
                push_unique_string(&mut names, name);
            }
        }
    }
    Some(names)
}

fn is_unreachable_declaration(
    ir: &TransformIrV0,
    node: &IrNodeV0,
    scopes: &[CssModuleScopeBlock],
    reachable: &[String],
) -> bool {
    if reachable.is_empty()
        || css_module_scope_kind_for_range(node.source_span_start, node.source_span_end, scopes)
            == Some(CssModuleScopeBlockKind::Global)
    {
        return false;
    }
    let mut parent = node.parent.as_ref();
    while let Some(owner) = parent.and_then(|id| ir.nodes().get(id.index())) {
        if owner.kind == IrNodeKindV0::StyleRule {
            return style_rule_selector_from_ir(ir, owner).is_some_and(|selector| {
                !rule_matches_reachable_class_context(selector, reachable)
            });
        }
        parent = owner.parent.as_ref();
    }
    false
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
    let kind = if selector.eq_ignore_ascii_case(":local") {
        CssModuleScopeBlockKind::Local
    } else if selector.eq_ignore_ascii_case(":global") {
        CssModuleScopeBlockKind::Global
    } else {
        return None;
    };
    let span = node.block_span.as_ref()?;
    let (body_start, body_end) = (span.body_start, span.body_end);
    Some(CssModuleScopeBlock {
        start: node.source_span_start,
        end: node.source_span_end,
        body_start,
        body_end,
        kind,
    })
}

fn style_rule_selector_from_ir<'source>(
    ir: &'source TransformIrV0,
    node: &IrNodeV0,
) -> Option<&'source str> {
    let source = ir.source_text();
    let span = node.block_span.as_ref()?;
    source
        .get(span.prelude_start..span.open_brace_start)
        .map(|s| s.trim_matches(|c: char| c.is_ascii_whitespace()))
}

pub(crate) fn keyframe_name_is_reachable(name: &str, reachable_keyframe_names: &[String]) -> bool {
    reachable_keyframe_names.iter().any(|reachable| {
        reachable == name
            || decode_css_identifier_escapes(reachable) == name
            || css_identifier_names_match(reachable, name)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_newline_escapes_as_static_animation_names() {
        assert_eq!(omena_parser::static_keyframes_name("a\\\nb"), None);
    }
}
