//! Sass changes the *effective* ancestors of a subtree without changing the
//! lexical scope of parent selectors or its source coordinates.
use crate::{ParserByteSpanV0, lex::Token, split_selector_groups};
use omena_syntax::{SyntaxKind as K, SyntaxNode, css_keyword};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SassAtRootV0 {
    pub header: ParserByteSpanV0,
    pub selector_members: Vec<String>,
    pub unresolved: bool,
    retain_only: bool,
    kinds: Vec<String>,
}

impl SassAtRootV0 {
    pub fn from_node(source: &str, node: &SyntaxNode) -> Option<Self> {
        if node.kind() != K::ScssAtRootRule {
            return None;
        }
        let tokens = node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .take_while(|t| {
                !matches!(
                    t.kind(),
                    K::LeftBrace | K::SassIndent | K::SassIndentedNewline
                )
            })
            .map(|t| {
                let range = t.text_range();
                Token {
                    kind: t.kind(),
                    text: &source[usize::from(range.start())..usize::from(range.end())],
                    range,
                }
            })
            .collect::<Vec<_>>();
        Self::from_tokens(&tokens)
    }

    pub fn retains(&self, kind: &str) -> bool {
        // Unknown filters are not evidence that a context can be removed.
        self.unresolved
            || self.retain_only
                == self
                    .kinds
                    .iter()
                    .any(|name| css_keyword(name).equals("all") || css_keyword(name).equals(kind))
    }

    pub(crate) fn from_tokens(tokens: &[Token<'_>]) -> Option<Self> {
        let mut significant = tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.kind.is_trivia());
        let (_, at) = significant.next()?;
        if !css_keyword(at.text).equals("@at-root") {
            return None;
        }
        let mut result = Self {
            header: ParserByteSpanV0 {
                start: usize::from(at.range.start()),
                end: usize::from(tokens.last()?.range.end()),
            },
            selector_members: Vec::new(),
            unresolved: false,
            retain_only: false,
            kinds: vec![String::from("rule")],
        };
        let Some((start, first)) = significant.next() else {
            return Some(result);
        };
        if first.kind == K::LeftParen {
            let args = significant.map(|(_, t)| t).collect::<Vec<_>>();
            if let [mode, colon, kinds @ .., close] = args.as_slice()
                && mode.kind == K::Ident
                && colon.kind == K::Colon
                && close.kind == K::RightParen
                && (css_keyword(mode.text).equals("with")
                    || css_keyword(mode.text).equals("without"))
                && !kinds.is_empty()
                && kinds.iter().all(|t| t.kind == K::Ident)
            {
                result.retain_only = css_keyword(mode.text).equals("with");
                result.kinds = kinds.iter().map(|t| t.text.to_owned()).collect();
            } else {
                result.unresolved = true;
            }
        } else {
            for (lo, hi) in split_selector_groups(tokens, start, tokens.len()) {
                let group = &tokens[lo..hi];
                let text = group.iter().map(|t| t.text).collect::<String>();
                if text.trim().is_empty()
                    || group
                        .iter()
                        .any(|t| matches!(t.kind, K::ScssInterpolationStart | K::ScssVariable))
                {
                    result.unresolved = true;
                }
                result.selector_members.push(text.trim().to_string());
            }
        }
        Some(result)
    }
}
