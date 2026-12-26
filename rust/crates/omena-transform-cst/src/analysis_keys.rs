//! Source-owned issuance of analysis keys. Keys retain their role/kind/span wire
//! and compare within an analysis of one source; they do not identify modules.
use crate::{
    StableNodeKeyCollisionErrorV0, StableNodeKeySeedV0, StableNodeKeyU64V0,
    scanner_navigation::{
        control_flow_header_span, matching_block_end_token_index, matching_right_paren_token_index,
        next_block_start_token_index, next_non_trivia_token_index,
    },
};
use omena_parser::{
    LexResult, LexedToken, ParseResult, ParsedSassSymbolFact, ParsedSassSymbolFactKind,
    StyleDialect, facts_from_cst, lex, parse,
};
use omena_syntax::{SyntaxKind, SyntaxNode};
use std::ops::Range;

/// Parses one source and issues keys only for sites discovered in that parse.
pub struct ParsedNodeKeyCatalogV0<'source> {
    source: &'source str,
    parsed: ParseResult,
}
impl<'source> ParsedNodeKeyCatalogV0<'source> {
    pub fn parse(source: &'source str, dialect: StyleDialect) -> Self {
        Self {
            source,
            parsed: parse(source, dialect),
        }
    }
    pub fn source(&self) -> &'source str {
        self.source
    }
    pub fn dialect(&self) -> StyleDialect {
        self.parsed.dialect()
    }
    pub fn parsed(&self) -> &ParseResult {
        &self.parsed
    }
    pub fn control_flow_sites(&self) -> Vec<ControlFlowNodeKeySiteV0<'_>> {
        self.parsed
            .syntax()
            .descendants()
            .filter_map(|node| {
                control_site_from_cst(self.source, node, self.dialect())
                    .or_else(|| native_if_site_from_cst(self.source, node, self.dialect()))
            })
            .collect()
    }
    pub fn sass_symbol_sites(&self) -> Vec<SassSymbolNodeKeySiteV0<'_>> {
        if !matches!(self.dialect(), StyleDialect::Scss | StyleDialect::Sass) {
            return Vec::new();
        }
        let syntax = self.parsed.syntax();
        facts_from_cst(self.source, &self.parsed)
            .sass_symbols
            .into_iter()
            .filter_map(|symbol| {
                let (kind, symbol_kind, role) = sass_symbol_candidate_shape(&symbol)?;
                let node_key = analysis_key(
                    "scss-call-return",
                    kind,
                    symbol.range.start().into(),
                    symbol.range.end().into(),
                );
                Some(SassSymbolNodeKeySiteV0 {
                    source: self.source,
                    syntax: syntax.clone(),
                    symbol,
                    node_key,
                    kind,
                    symbol_kind,
                    role,
                })
            })
            .collect()
    }
    pub fn return_sites(&self) -> Vec<ParsedReturnNodeKeySiteV0<'_>> {
        if !matches!(self.dialect(), StyleDialect::Scss | StyleDialect::Sass) {
            return Vec::new();
        }
        let syntax = self.parsed.syntax();
        syntax
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::ScssReturnRule)
            .filter_map(|node| {
                let token = node
                    .descendants_with_tokens()
                    .filter_map(|element| element.into_token())
                    .find(|token| token.kind() == SyntaxKind::AtKeyword)?;
                let span =
                    usize::from(token.text_range().start())..usize::from(token.text_range().end());
                Some(ParsedReturnNodeKeySiteV0 {
                    source: self.source,
                    syntax: syntax.clone(),
                    node: node.clone(),
                    node_key: analysis_key(
                        "scss-call-return",
                        "functionReturn",
                        span.start,
                        span.end,
                    ),
                    span,
                })
            })
            .collect()
    }
}

/// Lexes one source and issues scanner sites from that exact token stream.
pub struct LexedNodeKeyCatalogV0<'source> {
    source: &'source str,
    lexed: LexResult,
}
impl<'source> LexedNodeKeyCatalogV0<'source> {
    pub fn lex(source: &'source str, dialect: StyleDialect) -> Self {
        Self {
            source,
            lexed: lex(source, dialect),
        }
    }
    pub fn source(&self) -> &'source str {
        self.source
    }
    pub fn dialect(&self) -> StyleDialect {
        self.lexed.dialect()
    }
    pub fn lexed(&self) -> &LexResult {
        &self.lexed
    }
    pub fn control_flow_sites(&self) -> Vec<ControlFlowNodeKeySiteV0<'_>> {
        self.lexed
            .tokens()
            .iter()
            .enumerate()
            .filter_map(|(index, token)| {
                control_site_from_scanner(
                    self.source,
                    self.lexed.tokens(),
                    index,
                    token,
                    self.dialect(),
                )
                .or_else(|| {
                    native_if_site_from_scanner(
                        self.source,
                        self.lexed.tokens(),
                        index,
                        token,
                        self.dialect(),
                    )
                })
            })
            .collect()
    }
    pub fn return_sites(&self) -> Vec<ScannedReturnNodeKeySiteV0<'_>> {
        if !matches!(self.dialect(), StyleDialect::Scss | StyleDialect::Sass) {
            return Vec::new();
        }
        self.lexed
            .tokens()
            .iter()
            .enumerate()
            .filter(|(_, token)| {
                token.kind == SyntaxKind::AtKeyword && token.text.eq_ignore_ascii_case("@return")
            })
            .map(|(token_index, token)| {
                let span = usize::from(token.range.start())..usize::from(token.range.end());
                ScannedReturnNodeKeySiteV0 {
                    source: self.source,
                    lexed: &self.lexed,
                    token_index,
                    node_key: analysis_key(
                        "scss-call-return",
                        "functionReturn",
                        span.start,
                        span.end,
                    ),
                    span,
                }
            })
            .collect()
    }
}

/// A read-only control site bound to the source that issued its key.
pub struct ControlFlowNodeKeySiteV0<'source> {
    source: &'source str,
    node_key: Result<StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0>,
    kind: &'static str,
    syntax_kind: SyntaxKind,
    at_rule_name: String,
    span: Range<usize>,
    header_span: Range<usize>,
}
impl<'source> ControlFlowNodeKeySiteV0<'source> {
    pub fn source(&self) -> &'source str {
        self.source
    }
    pub fn node_key(&self) -> Result<&StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0> {
        self.node_key.as_ref().map_err(Clone::clone)
    }
    pub fn kind(&self) -> &'static str {
        self.kind
    }
    pub fn syntax_kind(&self) -> SyntaxKind {
        self.syntax_kind
    }
    pub fn at_rule_name(&self) -> &str {
        &self.at_rule_name
    }
    pub fn source_span(&self) -> Range<usize> {
        self.span.clone()
    }
    pub fn header_span(&self) -> Range<usize> {
        self.header_span.clone()
    }
}

/// An authentic Sass fact and key from the catalog's own parse.
pub struct SassSymbolNodeKeySiteV0<'source> {
    source: &'source str,
    syntax: SyntaxNode,
    symbol: ParsedSassSymbolFact,
    node_key: Result<StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0>,
    kind: &'static str,
    symbol_kind: &'static str,
    role: &'static str,
}
impl<'source> SassSymbolNodeKeySiteV0<'source> {
    pub fn source(&self) -> &'source str {
        self.source
    }
    pub fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
    pub fn symbol(&self) -> &ParsedSassSymbolFact {
        &self.symbol
    }
    pub fn node_key(&self) -> Result<&StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0> {
        self.node_key.as_ref().map_err(Clone::clone)
    }
    pub fn kind(&self) -> &'static str {
        self.kind
    }
    pub fn symbol_kind(&self) -> &'static str {
        self.symbol_kind
    }
    pub fn role(&self) -> &'static str {
        self.role
    }
}

/// A return node and its original keyword-only key span.
pub struct ParsedReturnNodeKeySiteV0<'source> {
    source: &'source str,
    syntax: SyntaxNode,
    node: SyntaxNode,
    node_key: Result<StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0>,
    span: Range<usize>,
}
impl<'source> ParsedReturnNodeKeySiteV0<'source> {
    pub fn source(&self) -> &'source str {
        self.source
    }
    pub fn syntax(&self) -> &SyntaxNode {
        &self.syntax
    }
    pub fn node(&self) -> &SyntaxNode {
        &self.node
    }
    pub fn node_key(&self) -> Result<&StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0> {
        self.node_key.as_ref().map_err(Clone::clone)
    }
    pub fn source_span(&self) -> Range<usize> {
        self.span.clone()
    }
}

/// A return token in the catalog's own lexed source.
pub struct ScannedReturnNodeKeySiteV0<'source> {
    source: &'source str,
    lexed: &'source LexResult,
    token_index: usize,
    node_key: Result<StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0>,
    span: Range<usize>,
}
impl<'source> ScannedReturnNodeKeySiteV0<'source> {
    pub fn source(&self) -> &'source str {
        self.source
    }
    pub fn lexed(&self) -> &LexResult {
        self.lexed
    }
    pub fn token_index(&self) -> usize {
        self.token_index
    }
    pub fn node_key(&self) -> Result<&StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0> {
        self.node_key.as_ref().map_err(Clone::clone)
    }
    pub fn source_span(&self) -> Range<usize> {
        self.span.clone()
    }
}

/// Fixed synthetic propagation-depth corpus, unrelated to parser occurrences.
pub const SCSS_CONTROL_FLOW_DEPTH_WITNESS_NODE_COUNT_V0: usize = 40;
/// Issues the complete fixed corpus; callers cannot choose arbitrary key text or indices.
pub fn scss_control_flow_depth_witness_node_keys_v0() -> Result<
    [StableNodeKeyU64V0; SCSS_CONTROL_FLOW_DEPTH_WITNESS_NODE_COUNT_V0],
    StableNodeKeyCollisionErrorV0,
> {
    let keys = (0..SCSS_CONTROL_FLOW_DEPTH_WITNESS_NODE_COUNT_V0)
        .map(|index| {
            analysis_key(
                "scss-control-propagation-depth-witness",
                "loop",
                index,
                index + 1,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    keys.try_into()
        .map_err(|_| StableNodeKeyCollisionErrorV0::IssuerUnavailable)
}
fn analysis_key(
    prefix: &str,
    kind: &str,
    start: usize,
    end: usize,
) -> Result<StableNodeKeyU64V0, StableNodeKeyCollisionErrorV0> {
    StableNodeKeySeedV0::new(format!("{prefix}:{kind}@{start}..{end}"), 0).materialize_u64()
}
fn cst_control_flow_kind_matches_dialect(kind: SyntaxKind, dialect: StyleDialect) -> bool {
    matches!(
        (dialect, kind),
        (
            StyleDialect::Css,
            SyntaxKind::WhenRule | SyntaxKind::ElseRule | SyntaxKind::IfRule
        ) | (
            StyleDialect::Scss | StyleDialect::Sass,
            SyntaxKind::ScssControlIf
                | SyntaxKind::ScssControlElse
                | SyntaxKind::ScssControlFor
                | SyntaxKind::ScssControlEach
                | SyntaxKind::ScssControlWhile
        )
    )
}

fn cst_at_keyword_name_and_span(node: &SyntaxNode) -> Option<(String, usize, usize)> {
    for token in node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
    {
        if token.kind() != SyntaxKind::AtKeyword {
            continue;
        }
        let name = syntax_token_text(token)?;
        let source_span_start = u32::from(token.text_range().start()) as usize;
        let header_start = u32::from(token.text_range().end()) as usize;
        return Some((name, source_span_start, header_start));
    }
    None
}

fn syntax_token_text(token: &omena_syntax::SyntaxToken) -> Option<String> {
    if let Some(resolver) = token.resolver() {
        Some(token.resolve_text(&**resolver).to_string())
    } else {
        token.static_text().map(str::to_string)
    }
}

fn scss_control_block_kind(kind: SyntaxKind) -> Option<&'static str> {
    match kind {
        SyntaxKind::ScssControlIf | SyntaxKind::WhenRule | SyntaxKind::IfRule => Some("branchIf"),
        SyntaxKind::ScssControlElse | SyntaxKind::ElseRule => Some("branchElse"),
        SyntaxKind::ScssControlFor | SyntaxKind::ScssControlEach | SyntaxKind::ScssControlWhile => {
            Some("loop")
        }
        _ => None,
    }
}

fn scss_control_node_kind_from_name(name: &str, dialect: StyleDialect) -> Option<SyntaxKind> {
    match (dialect, name.to_ascii_lowercase().as_str()) {
        (StyleDialect::Css, "@when") => Some(SyntaxKind::WhenRule),
        (StyleDialect::Css, "@else") => Some(SyntaxKind::ElseRule),
        (StyleDialect::Css, "@if") => Some(SyntaxKind::IfRule),
        (StyleDialect::Scss | StyleDialect::Sass, "@if") => Some(SyntaxKind::ScssControlIf),
        (StyleDialect::Scss | StyleDialect::Sass, "@else") => Some(SyntaxKind::ScssControlElse),
        (StyleDialect::Scss | StyleDialect::Sass, "@for") => Some(SyntaxKind::ScssControlFor),
        (StyleDialect::Scss | StyleDialect::Sass, "@each") => Some(SyntaxKind::ScssControlEach),
        (StyleDialect::Scss | StyleDialect::Sass, "@while") => Some(SyntaxKind::ScssControlWhile),
        _ => None,
    }
}

fn control_flow_body_span_end_scanner_oracle(
    tokens: &[LexedToken],
    token_index: usize,
) -> Option<usize> {
    let block_start_index = next_block_start_token_index(tokens, token_index + 1)?;
    let block_end_index = matching_block_end_token_index(tokens, block_start_index)?;
    tokens
        .get(block_end_index)
        .map(|token| token.range.end().into())
}

fn sass_symbol_candidate_shape(
    symbol: &ParsedSassSymbolFact,
) -> Option<(&'static str, &'static str, &'static str)> {
    match symbol.kind {
        ParsedSassSymbolFactKind::MixinDeclaration => {
            Some(("mixinDeclaration", "mixin", "declaration"))
        }
        ParsedSassSymbolFactKind::MixinInclude => Some(("mixinInclude", "mixin", "call")),
        ParsedSassSymbolFactKind::FunctionDeclaration => {
            Some(("functionDeclaration", "function", "declaration"))
        }
        ParsedSassSymbolFactKind::FunctionCall => Some(("functionCall", "function", "call")),
        ParsedSassSymbolFactKind::VariableDeclaration
        | ParsedSassSymbolFactKind::VariableReference => None,
    }
}

fn control_site_from_cst<'source>(
    source: &'source str,
    node: &SyntaxNode,
    dialect: StyleDialect,
) -> Option<ControlFlowNodeKeySiteV0<'source>> {
    if !cst_control_flow_kind_matches_dialect(node.kind(), dialect) {
        return None;
    }
    let kind = scss_control_block_kind(node.kind())?;
    let (at_rule_name, source_span_start, header_start) = cst_at_keyword_name_and_span(node)?;
    let source_span_end = u32::from(node.text_range().end()) as usize;
    let header_span = cst_control_flow_header_span(node, header_start);
    Some(ControlFlowNodeKeySiteV0 {
        source,
        syntax_kind: node.kind(),
        node_key: analysis_key("scss-control", kind, source_span_start, source_span_end),
        kind,
        at_rule_name,
        header_span,
        span: source_span_start..source_span_end,
    })
}

fn cst_control_flow_header_span(node: &SyntaxNode, header_start: usize) -> Range<usize> {
    let header_end = node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .find(|token| {
            matches!(
                token.kind(),
                SyntaxKind::LeftBrace
                    | SyntaxKind::Semicolon
                    | SyntaxKind::SassIndent
                    | SyntaxKind::SassOptionalSemicolon
            )
        })
        .map(|token| u32::from(token.text_range().start()) as usize)
        .unwrap_or_else(|| u32::from(node.text_range().end()) as usize);
    header_start..header_end
}

fn native_if_site_from_cst<'source>(
    source: &'source str,
    node: &SyntaxNode,
    dialect: StyleDialect,
) -> Option<ControlFlowNodeKeySiteV0<'source>> {
    if dialect != StyleDialect::Css
        || !matches!(
            node.kind(),
            SyntaxKind::FunctionCall | SyntaxKind::IfFunction
        )
    {
        return None;
    }
    let tokens = node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia())
        .collect::<Vec<_>>();
    let [function_name, left_paren, ..] = tokens.as_slice() else {
        return None;
    };
    let source_span_start = u32::from(function_name.text_range().start()) as usize;
    let function_name_end = u32::from(function_name.text_range().end()) as usize;
    let function_name_text = source.get(source_span_start..function_name_end)?;
    if function_name.kind() != SyntaxKind::Ident
        || !function_name_text.eq_ignore_ascii_case("if")
        || left_paren.kind() != SyntaxKind::LeftParen
        || function_name.parent() != node
    {
        return None;
    }
    let right_paren = tokens
        .iter()
        .rev()
        .find(|token| token.kind() == SyntaxKind::RightParen)?;
    let source_span_end = u32::from(right_paren.text_range().end()) as usize;
    let header_start = u32::from(left_paren.text_range().end()) as usize;
    let header_end = u32::from(right_paren.text_range().start()) as usize;
    Some(ControlFlowNodeKeySiteV0 {
        source,
        syntax_kind: node.kind(),
        node_key: analysis_key(
            "css-value-control",
            "branchIf",
            source_span_start,
            source_span_end,
        ),
        kind: "branchIf",
        at_rule_name: "if()".to_string(),
        header_span: header_start..header_end,
        span: source_span_start..source_span_end,
    })
}

fn control_site_from_scanner<'source>(
    source: &'source str,
    tokens: &[LexedToken],
    token_index: usize,
    token: &LexedToken,
    dialect: StyleDialect,
) -> Option<ControlFlowNodeKeySiteV0<'source>> {
    if token.kind != SyntaxKind::AtKeyword {
        return None;
    }
    let node_kind = scss_control_node_kind_from_name(token.text.as_str(), dialect)?;
    let kind = scss_control_block_kind(node_kind)?;
    let source_span_start = token.range.start().into();
    let source_span_end = control_flow_body_span_end_scanner_oracle(tokens, token_index)
        .unwrap_or_else(|| token.range.end().into());
    let header_span = control_flow_header_span(tokens, token_index);
    Some(ControlFlowNodeKeySiteV0 {
        source,
        syntax_kind: node_kind,
        node_key: analysis_key("scss-control", kind, source_span_start, source_span_end),
        kind,
        at_rule_name: token.text.to_string(),
        header_span,
        span: source_span_start..source_span_end,
    })
}

fn native_if_site_from_scanner<'source>(
    source: &'source str,
    tokens: &[LexedToken],
    token_index: usize,
    token: &LexedToken,
    dialect: StyleDialect,
) -> Option<ControlFlowNodeKeySiteV0<'source>> {
    if dialect != StyleDialect::Css
        || token.kind != SyntaxKind::Ident
        || !token.text.eq_ignore_ascii_case("if")
    {
        return None;
    }
    let left_paren_index = next_non_trivia_token_index(tokens, token_index + 1)?;
    if tokens.get(left_paren_index)?.kind != SyntaxKind::LeftParen {
        return None;
    }
    let right_paren_index = matching_right_paren_token_index(tokens, left_paren_index)?;
    let source_span_start = token.range.start().into();
    let source_span_end = tokens.get(right_paren_index)?.range.end().into();
    let header_start: usize = tokens.get(left_paren_index)?.range.end().into();
    let header_end: usize = tokens.get(right_paren_index)?.range.start().into();
    Some(ControlFlowNodeKeySiteV0 {
        source,
        syntax_kind: SyntaxKind::IfFunction,
        node_key: analysis_key(
            "css-value-control",
            "branchIf",
            source_span_start,
            source_span_end,
        ),
        kind: "branchIf",
        at_rule_name: "if()".to_string(),
        header_span: header_start..header_end,
        span: source_span_start..source_span_end,
    })
}

#[cfg(test)]
mod tests {
    use super::{ParsedNodeKeyCatalogV0, native_if_site_from_cst};
    use omena_parser::{StyleDialect, parse};
    use omena_syntax::SyntaxKind;

    #[test]
    fn analysis_catalog_checked_issuer_reports_collision_instead_of_aliasing_sites() {
        let issuer = std::sync::Arc::new(crate::StableNodeKeyIssuerV0::default());
        crate::with_stable_node_key_issuer_for_test(issuer, Some(7), || {
            let catalog = ParsedNodeKeyCatalogV0::parse(
                "@if true { x: 1; } @if false { y: 2; }",
                StyleDialect::Scss,
            );
            let sites = catalog.control_flow_sites();
            assert_eq!(sites.len(), 2);
            assert!(sites[0].node_key().is_ok());
            assert!(matches!(
                sites[1].node_key(),
                Err(crate::StableNodeKeyCollisionErrorV0::Collision { .. })
            ));
        });
    }

    #[test]
    #[expect(
        clippy::unwrap_used,
        reason = "known parser fixture must contain this function"
    )]
    fn analysis_catalog_generic_own_token_kernel_fixture_is_not_a_parser_route() {
        // Deliberately mismatched, private kernel fixture: the real parser puts
        // every case-insensitive `if` in IfFunction. This generic `zz` node tests
        // the retained generic-own-token branch, not public catalog authenticity.
        let parsed = parse(".a { x: zz(red); }", StyleDialect::Css);
        let syntax = parsed.syntax();
        let generic = syntax
            .descendants()
            .find(|node| node.kind() == SyntaxKind::FunctionCall)
            .unwrap();
        let site =
            native_if_site_from_cst(".a { x: IF(red); }", generic, StyleDialect::Css).unwrap();
        assert_eq!(
            site.node_key().unwrap().provenance_text(),
            "css-value-control:branchIf@8..15"
        );
        assert_eq!(site.syntax_kind(), SyntaxKind::FunctionCall);
        assert!(
            native_if_site_from_cst(".a { x: zz(red); }", generic, StyleDialect::Css).is_none()
        );
        let actual = ParsedNodeKeyCatalogV0::parse(".a { x: IF(red); }", StyleDialect::Css);
        let actual_sites = actual.control_flow_sites();
        assert_eq!(actual_sites.len(), 1);
        assert_eq!(actual_sites[0].syntax_kind(), SyntaxKind::IfFunction);
    }
}
