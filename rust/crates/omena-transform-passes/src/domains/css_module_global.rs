use omena_parser::{CssModuleNestedScopeV0 as Scope, StyleDialect};
use omena_syntax::SyntaxKind;
use omena_transform_cst::{IrNodeKindV0, TransformIrV0};

use crate::helpers::{
    rules::{first_non_trivia_token_start, set_prelude_start},
    tokens::{matching_right_brace_index, token_end, token_start},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CssModuleScopeBlockKind {
    Local,
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CssModuleScopeBlock {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) body_start: usize,
    pub(crate) body_end: usize,
    scope: Scope,
}

impl CssModuleScopeBlock {
    pub(crate) fn is_wrapper(&self) -> bool {
        matches!(self.scope, Scope::GlobalWrapper | Scope::LocalWrapper)
    }
}

pub(crate) fn collect_css_module_scope_blocks(
    source: &str,
    tokens: &[omena_parser::LexedToken],
    dialect: StyleDialect,
) -> Vec<CssModuleScopeBlock> {
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    let mut prelude_starts = vec![0usize];
    let mut index = 0;

    while index < tokens.len() {
        match tokens[index].kind {
            SyntaxKind::LeftBrace => {
                let prelude_start = prelude_starts.get(depth).copied().unwrap_or(0);
                if let Some(close_index) = matching_right_brace_index(tokens, index)
                    && let Some(start) = first_non_trivia_token_start(tokens, prelude_start, index)
                {
                    let prelude = source[start..token_start(&tokens[index])].trim();
                    if let Some(scope) = Scope::from_prelude(prelude, dialect) {
                        blocks.push(CssModuleScopeBlock {
                            scope,
                            start,
                            end: token_end(&tokens[close_index]),
                            body_start: token_end(&tokens[index]),
                            body_end: token_start(&tokens[close_index]),
                        });
                    }
                }
                depth += 1;
                set_prelude_start(&mut prelude_starts, depth, index + 1);
            }
            SyntaxKind::RightBrace => {
                depth = depth.saturating_sub(1);
                set_prelude_start(&mut prelude_starts, depth, index + 1);
            }
            SyntaxKind::Semicolon => {
                set_prelude_start(&mut prelude_starts, depth, index + 1);
            }
            _ => {}
        }
        index += 1;
    }

    blocks
}

/// Project precisely the same scope policy from active IR nodes. At-rule
/// preludes can introduce a selector without being a style-rule node.
pub(crate) fn collect_css_module_scope_blocks_from_ir(
    ir: &TransformIrV0,
) -> Vec<CssModuleScopeBlock> {
    let dialect = crate::helpers::dialect_from_ir_label(ir.dialect).unwrap_or(StyleDialect::Css);
    let mut blocks = ir
        .nodes()
        .iter()
        .filter(|n| !n.deleted && matches!(n.kind, IrNodeKindV0::StyleRule | IrNodeKindV0::AtRule))
        .filter_map(|n| {
            let span = n.block_span.as_ref()?;
            let prelude = ir
                .source_text()
                .get(span.prelude_start..span.open_brace_start)?;
            let scope = Scope::from_prelude(prelude, dialect)?;
            Some(CssModuleScopeBlock {
                start: n.source_span_start,
                end: n.source_span_end,
                body_start: span.body_start,
                body_end: span.body_end,
                scope,
            })
        })
        .collect::<Vec<_>>();
    blocks.sort_by_key(|b| (b.start, b.end));
    blocks
}

pub(crate) fn css_module_scope_kind_for_range(
    start: usize,
    end: usize,
    blocks: &[CssModuleScopeBlock],
) -> Option<CssModuleScopeBlockKind> {
    // The parser takes the first explicit enclosing scope. A mixed
    // branch does not transfer global ownership to a local binding.
    blocks
        .iter()
        .filter(|block| start >= block.body_start && end <= block.body_end)
        .find_map(|block| match block.scope {
            Scope::GlobalWrapper | Scope::GlobalAtRule => Some(CssModuleScopeBlockKind::Global),
            Scope::LocalWrapper | Scope::LocalAtRule => Some(CssModuleScopeBlockKind::Local),
            Scope::MayBeGlobal => None,
        })
}

pub(crate) fn may_be_global(start: usize, end: usize, blocks: &[CssModuleScopeBlock]) -> bool {
    // A global expansion suffices to invalidate a local absence proof.
    blocks.iter().any(|block| {
        start >= block.body_start
            && end <= block.body_end
            && matches!(
                block.scope,
                Scope::MayBeGlobal | Scope::GlobalWrapper | Scope::GlobalAtRule
            )
    })
}
