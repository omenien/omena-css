//! Parser-CST producer for the shared canonical selector authority.

use omena_syntax::{CanonicalSelectorAst, StyleDialect, SyntaxKind, SyntaxNode};

use crate::{ParsedCst, parse_only};

pub fn canonical_selector_asts_from_cst(cst: &ParsedCst) -> Vec<CanonicalSelectorAst> {
    cst.root()
        .descendants()
        .filter(|node| {
            matches!(
                node.kind(),
                SyntaxKind::SelectorList
                    | SyntaxKind::RelativeSelectorList
                    | SyntaxKind::BogusSelectorList
            ) && !node.ancestors().skip(1).any(|ancestor| {
                matches!(
                    ancestor.kind(),
                    SyntaxKind::SelectorList
                        | SyntaxKind::RelativeSelectorList
                        | SyntaxKind::BogusSelectorList
                )
            })
        })
        .filter_map(CanonicalSelectorAst::from_cst)
        .collect()
}

pub fn canonical_selector_ast_from_source(
    selector: &str,
    dialect: StyleDialect,
) -> Option<CanonicalSelectorAst> {
    let wrapper = format!("{selector}{{}} ");
    let parsed = parse_only(wrapper.as_str(), dialect);
    let root = parsed.syntax();
    let selector_list = first_top_level_selector_list(&root)?;
    CanonicalSelectorAst::from_cst(&selector_list)
}

pub fn expand_nested_selector_from_cst(
    parent_selector: &str,
    nested_selector: &str,
    dialect: StyleDialect,
) -> Option<String> {
    let parent = canonical_selector_ast_from_source(parent_selector, dialect)?;
    let nested = canonical_selector_ast_from_source(nested_selector, dialect)?;
    nested.expand_with_parent(&parent)
}

fn first_top_level_selector_list(root: &SyntaxNode) -> Option<SyntaxNode> {
    root.descendants()
        .find(|node| {
            matches!(
                node.kind(),
                SyntaxKind::SelectorList
                    | SyntaxKind::RelativeSelectorList
                    | SyntaxKind::BogusSelectorList
            ) && !node.ancestors().skip(1).any(|ancestor| {
                matches!(
                    ancestor.kind(),
                    SyntaxKind::SelectorList
                        | SyntaxKind::RelativeSelectorList
                        | SyntaxKind::BogusSelectorList
                )
            })
        })
        .cloned()
}

/// Whether the input supplies one complete, expanded selector branch. This is
/// a syntactic admission boundary for comparisons, not a browser support test.
/// In particular a recoverable CST and a relative selector are insufficient.
pub fn is_expanded_selector_branch(selector: &str) -> bool {
    if selector.is_empty() || selector.contains('\0') || selector.trim_ascii() != selector {
        return false;
    }
    // A bare class or type requires only an identifier. Escapes, a BOM,
    // pseudo-classes and combinators go through the full selector parser.
    let name = selector.strip_prefix('.').unwrap_or(selector);
    if selector == "*"
        || (!name.starts_with('\u{feff}') && omena_syntax::ident::is_safe_css_identifier(name))
    {
        return true;
    }
    parsed_expanded_selector_branch(selector)
}

fn parsed_expanded_selector_branch(selector: &str) -> bool {
    use SyntaxKind as K;
    let wrapper = format!("{selector}{{}}");
    let parsed = parse_only(&wrapper, StyleDialect::Css);
    if !parsed.errors().is_empty() {
        return false;
    }
    let root = parsed.syntax();
    let Some(list) = first_top_level_selector_list(&root) else {
        return false;
    };
    if list.kind() != K::SelectorList
        || list.children().count() != 1
        || !list.parent().is_some_and(|n| {
            matches!(
                n.kind(),
                K::Rule | K::CssModuleExportBlock | K::CssModuleImportBlock
            )
        })
        || u32::from(list.text_range().start()) != 0
        || usize::from(list.text_range().end()) != selector.len()
    {
        return false;
    }
    list.descendants_with_tokens().all(|item| {
        let kind = item.kind();
        if kind.is_bogus()
            || matches!(
                kind,
                K::NestingSelectorNode | K::Ampersand | K::NestingSelector
            )
        {
            return false;
        }
        item.into_node()
            .is_none_or(|node| expanded_part(node, selector))
    })
}

fn expanded_part(node: &SyntaxNode, source: &str) -> bool {
    use SyntaxKind as K;
    let children = || {
        node.children_with_tokens()
            .map(|child| child.kind())
            .filter(|k| !k.is_trivia())
    };
    let text = || {
        source
            .get(usize::from(node.text_range().start())..usize::from(node.text_range().end()))
            .unwrap_or_default()
    };
    match node.kind() {
        K::SelectorList | K::RelativeSelectorList => {
            let branch = if node.kind() == K::SelectorList {
                K::Selector
            } else {
                K::RelativeSelector
            };
            alternating(children(), branch, K::Comma)
        }
        K::ComplexSelector => {
            let mut sequence = children().peekable();
            if node
                .parent()
                .is_some_and(|n| n.kind() == K::RelativeSelector)
                && sequence.peek() == Some(&K::Combinator)
            {
                sequence.next();
            }
            alternating(sequence, K::CompoundSelector, K::Combinator)
        }
        K::CompoundSelector => {
            node.children().next().is_some()
                && children().enumerate().all(|(i, k)| match k {
                    K::TypeSelector | K::UniversalSelector => i == 0,
                    K::ClassSelector
                    | K::IdSelector
                    | K::PseudoClassSelector
                    | K::PseudoElementSelector
                    | K::AttributeSelector => true,
                    _ => false,
                })
        }
        K::IdSelector => text().strip_prefix('#').is_some_and(|id| {
            crate::lex::Tokenizer::new(id, &crate::BuiltinDialectExtension::new(StyleDialect::Css))
                .current_starts_ident_sequence()
        }),
        K::AttributeSelector => matches!(
            children().collect::<Vec<_>>().as_slice(),
            [K::LeftBracket, K::AttributeName, K::RightBracket]
                | [
                    K::LeftBracket,
                    K::AttributeName,
                    K::AttributeMatcher,
                    K::AttributeValue,
                    K::RightBracket
                ]
                | [
                    K::LeftBracket,
                    K::AttributeName,
                    K::AttributeMatcher,
                    K::AttributeValue,
                    K::AttributeModifier,
                    K::RightBracket
                ]
        ),
        K::AttributeValue => matches!(
            children().collect::<Vec<_>>().as_slice(),
            [K::String | K::Ident | K::CustomPropertyName]
        ),
        K::AttributeModifier => crate::matches_ignore_ascii_case(text().trim_ascii(), &["i", "s"]),
        K::PseudoClassSelector
        | K::PseudoElementSelector
        | K::CssModuleLocalBlock
        | K::CssModuleGlobalBlock => {
            !children().any(|k| k == K::LeftParen) || children().last() == Some(K::RightParen)
        }
        K::PseudoSelectorArgument => children().next().is_some(),
        _ => true,
    }
}

fn alternating(
    children: impl Iterator<Item = SyntaxKind>,
    item: SyntaxKind,
    separator: SyntaxKind,
) -> bool {
    let mut need_item = true;
    for child in children {
        if child != if need_item { item } else { separator } {
            return false;
        }
        need_item = !need_item;
    }
    !need_item
}

/// Native CSS nesting gives every occurrence of & the specificity of the
/// strongest parent branch. A complex parent must also remain one subject
/// when it occurs to the right of another combinator.
pub fn expand_native_nested_selector(parent: &str, nested: &str) -> Option<String> {
    let ast = canonical_selector_ast_from_source(parent, StyleDialect::Css)?;
    let child = canonical_selector_ast_from_source(nested, StyleDialect::Css)?;
    let first = ast.branches().first()?;
    let simple_parent = ast.branches().len() == 1 && first.combinators().is_empty();
    let equal_specificity = first.specificity().exact
        && ast
            .branches()
            .iter()
            .all(|branch| branch.specificity() == first.specificity());
    // The ordinary substitution remains exact when every child places the
    // parent once, at its left edge, and all parents have the same weight.
    let prefix = child
        .branches()
        .iter()
        .all(|branch| match branch.nesting_tokens() {
            [] => true,
            [token] => token.byte_range().start == branch.byte_range().start,
            _ => false,
        });
    if simple_parent || prefix && (ast.branches().len() == 1 || equal_specificity) {
        return child.expand_with_parent(&ast);
    }
    // Sass selector suffixes are supported by the legacy nesting pass. They
    // cannot be appended to a functional pseudo-class.
    let tokens = crate::lex(nested, StyleDialect::Css);
    if tokens.tokens().windows(2).any(|t| {
        matches!(
            t[0].kind,
            SyntaxKind::Ampersand | SyntaxKind::NestingSelector
        ) && matches!(
            t[1].kind,
            SyntaxKind::Ident | SyntaxKind::CustomPropertyName
        )
    }) {
        return expand_nested_selector_from_cst(parent, nested, StyleDialect::Scss);
    }
    if parent.contains("::") {
        return None;
    }
    let grouped = format!(":is({parent})");
    expand_nested_selector_from_cst(&grouped, nested, StyleDialect::Css)
}

#[cfg(test)]
mod expanded_selector_tests {
    use super::*;

    #[test]
    fn bare_identifiers_in_selector_positions_follow_the_full_parser() {
        for name in [
            "--foo",
            "--",
            "--123",
            "-x",
            "_",
            "ñ",
            "\u{a0}x",
            "z\u{3000}",
            "a\u{2003}b",
        ] {
            for selector in [name.to_owned(), format!(".{name}")] {
                assert!(parsed_expanded_selector_branch(&selector), "{selector:?}");
                assert!(is_expanded_selector_branch(&selector), "{selector:?}");
            }
        }
        for invalid in [". x", ".-", "-1a", "3d"] {
            assert!(!is_expanded_selector_branch(invalid), "{invalid:?}");
        }
    }
}
