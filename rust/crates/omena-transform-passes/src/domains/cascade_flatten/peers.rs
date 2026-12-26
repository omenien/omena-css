//! Negative evidence from other loaded stylesheets. In particular an earlier
//! @layer statement participates even if it contains no declarations.
//! Sibling evidence can only narrow local admission. Never issue it on the wire.
use super::{SelectorMatchVerdict, selector_co_match_verdict};
use omena_parser::{ParsedStyleDocumentV0, ProductSyntaxIndexV0, StyleDialect};
use omena_syntax::{SyntaxKind, ident::CanonicalPropertyKeyV0};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CascadePeerSetV0(Arc<[Sheet]>);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CascadePeersV0 {
    all: CascadePeerSetV0,
    owner: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sheet {
    declarations: Vec<(CanonicalPropertyKeyV0, Vec<String>)>,
    orders_layers: bool,
    incomplete: bool,
}
impl Sheet {
    fn from_document(doc: &ParsedStyleDocumentV0) -> Self {
        let input = doc.text();
        let parsed = doc.parsed();
        let mut incomplete = doc.dialect() != StyleDialect::Css || !parsed.errors().is_empty();
        let mut orders_layers = false;
        for token in parsed
            .syntax()
            .descendants_with_tokens()
            .filter_map(|node| node.into_token())
        {
            if token.kind() != SyntaxKind::AtKeyword {
                continue;
            }
            let name =
                omena_syntax::ident::decode_css_identifier_escapes(&input[token.text_range()])
                    .to_ascii_lowercase();
            match name.as_str() {
                "@layer" => orders_layers = true,
                "@import" => {
                    // Only a plain quoted request is inert for layer ordering.
                    // The terminator must be a token, never a byte inside a URL.
                    let parent = token.parent();
                    let mut parts = parent
                        .descendants_with_tokens()
                        .filter_map(|n| n.into_token())
                        .filter(|t| !t.kind().is_trivia())
                        .map(|t| t.kind());
                    if !matches!(
                        (parts.next(), parts.next(), parts.next(), parts.next()),
                        (
                            Some(SyntaxKind::AtKeyword),
                            Some(SyntaxKind::String),
                            Some(SyntaxKind::Semicolon) | None,
                            None
                        )
                    ) {
                        orders_layers = true;
                    }
                }
                "@scope" | "@media" | "@supports" | "@container" | "@starting-style" => {}
                _ => incomplete = true,
            }
        }
        let declarations = ProductSyntaxIndexV0::declarations_from_parse(input, parsed)
            .into_iter()
            .map(|d| {
                let members = match d.selector_contexts.as_slice() {
                    [selector] if !selector.reset_to_root => selector.selector_members.clone(),
                    _ => Vec::new(),
                };
                (d.property_key, members)
            })
            .collect();
        Self {
            declarations,
            orders_layers,
            incomplete,
        }
    }
}
impl CascadePeerSetV0 {
    pub fn from_documents<'a>(sheets: impl IntoIterator<Item = &'a ParsedStyleDocumentV0>) -> Self {
        Self(sheets.into_iter().map(Sheet::from_document).collect())
    }
    pub fn for_index(&self, index: usize) -> CascadePeersV0 {
        CascadePeersV0 {
            all: self.clone(),
            owner: index,
        }
    }
}
impl CascadePeersV0 {
    fn others(&self) -> impl Iterator<Item = &Sheet> {
        self.all
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (i != self.owner).then_some(s))
    }
    pub(super) fn check(&self, layered: bool) -> Result<(), &'static str> {
        if self.owner >= self.all.0.len() || self.others().any(|s| s.incomplete) {
            return Err("incomplete sibling cascade inventory");
        }
        if layered && self.others().any(|s| s.orders_layers) {
            return Err("another stylesheet can establish layer order");
        }
        Ok(())
    }
    pub(super) fn competes(&self, property: &CanonicalPropertyKeyV0, selectors: &[String]) -> bool {
        self.others().any(|sheet| {
            sheet.declarations.iter().any(|(k, members)| {
                super::coverage::properties_may_overlap(property, k)
                    && (members.is_empty()
                        || members.iter().any(|m| {
                            selectors.iter().any(|s| {
                                selector_co_match_verdict(s, m) != SelectorMatchVerdict::No
                            })
                        }))
            })
        })
    }
}
