//! Parser facts for CSS Modules `:export`, `:import`, `@value`, and `composes`.
//!
//! This module stays syntax-only: it records local edges and references so
//! query/resolution layers can perform cross-file interpretation later.

use cstree::text::TextRange;
use omena_syntax::{SyntaxKind, css_keyword};
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    SelectorBranch, Token, css_module_block_scope_marker_in_header, matches_ignore_ascii_case,
    next_non_trivia_token_index_until, previous_non_trivia_token_index, skip_trivia_tokens,
    top_level_token_kind_index, top_level_token_text_index,
};

use super::{StyleFactNodeEvent, StyleFactSink};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCssModuleValueFact {
    pub kind: ParsedCssModuleValueFactKind,
    pub name: String,
    pub range: TextRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParsedCssModuleValueFactKind {
    Definition,
    Reference,
    ImportSource,
}

/// Sass and Less silent comments end at a line break, not at the next
/// semicolon. They do not survive compilation into a CSS value. Preserve
/// strings, URLs, authored CSS comments, and boundaries between tokens.
pub(super) fn module_rhs(tokens: &[Token<'_>]) -> String {
    let mut text = String::new();
    for token in tokens {
        if matches!(
            token.kind,
            SyntaxKind::ScssSilentComment | SyntaxKind::LineComment
        ) {
            if !text.ends_with(char::is_whitespace) {
                text.push(' ');
            }
        } else {
            text.push_str(token.text);
        }
    }
    text.trim().to_owned()
}

/// Local @value right-hand sides, with the same syntactic ownership as
/// Definition facts. A path alias used by an import is not a public value.
pub fn collect_css_module_value_literals_from_cst(
    text: &str,
    parsed: &crate::ParseResult,
) -> Vec<(String, String)> {
    let sink = StyleFactSink::from_cst(text, parsed);
    let mut result = Vec::new();
    for node in css_module_value_statement_nodes(&sink) {
        let tokens = sink.node_tokens(node);
        let Some(at) = tokens
            .iter()
            .position(|t| t.kind == SyntaxKind::AtKeyword && css_keyword(t.text).equals("@value"))
        else {
            continue;
        };
        let start = skip_trivia_tokens(tokens, at + 1, tokens.len());
        let end = css_module_value_statement_end(tokens, start);
        let Some(colon) = top_level_token_kind_index(tokens, start, end, SyntaxKind::Colon) else {
            continue;
        };
        if start >= colon
            || !css_module_value_name_token_can_define(tokens[start])
            || skip_trivia_tokens(tokens, start + 1, colon) != colon
            || css_module_value_path_alias_from_tokens(tokens, start, colon, end).is_some()
        {
            continue;
        }
        result.push((
            tokens[start].text.to_owned(),
            module_rhs(&tokens[colon + 1..end]),
        ));
    }
    result
}

pub(crate) fn collect_css_module_value_facts_from_sink(
    sink: &StyleFactSink<'_>,
) -> Vec<ParsedCssModuleValueFact> {
    let mut values = Vec::new();
    let mut seen = BTreeSet::new();
    let value_path_aliases = collect_css_module_value_path_aliases_from_sink(sink);
    for node in css_module_value_statement_nodes(sink) {
        collect_css_module_value_statement_facts(
            sink.node_tokens(node),
            &value_path_aliases,
            &mut values,
            &mut seen,
        );
    }
    let local_value_names = values
        .iter()
        .filter(|value| value.kind == ParsedCssModuleValueFactKind::Definition)
        .map(|value| value.name.clone())
        .collect::<BTreeSet<_>>();
    for node in css_module_value_reference_declaration_nodes(sink) {
        collect_css_module_value_declaration_reference_facts_from_declaration_tokens(
            sink.node_tokens(node),
            &local_value_names,
            &mut values,
            &mut seen,
        );
    }
    values
}

fn collect_css_module_value_statement_facts(
    tokens: &[Token<'_>],
    value_path_aliases: &BTreeMap<String, String>,
    values: &mut Vec<ParsedCssModuleValueFact>,
    seen: &mut BTreeSet<(ParsedCssModuleValueFactKind, String, u32, u32)>,
) {
    let Some(index) = tokens.iter().position(|token| {
        token.kind == SyntaxKind::AtKeyword && matches_ignore_ascii_case(token.text, &["@value"])
    }) else {
        return;
    };

    let start = skip_trivia_tokens(tokens, index + 1, tokens.len());
    let end = css_module_value_statement_end(tokens, start);
    let colon_index = top_level_token_kind_index(tokens, start, end, SyntaxKind::Colon);
    let from_index = top_level_token_text_index(tokens, start, end, "from");

    if let Some(from_index) = from_index
        && match colon_index {
            Some(colon_index) => from_index < colon_index,
            None => true,
        }
    {
        collect_css_module_value_import_facts(
            tokens,
            start,
            from_index,
            end,
            value_path_aliases,
            values,
            seen,
        );
        return;
    }

    if let Some(colon_index) = colon_index {
        if css_module_value_path_alias_from_tokens(tokens, start, colon_index, end).is_some() {
            return;
        }
        collect_css_module_value_definition_facts(tokens, start, colon_index, values, seen);
        collect_css_module_value_reference_facts(tokens, colon_index + 1, end, values, seen);
    } else {
        collect_css_module_value_definition_facts(tokens, start, end, values, seen);
    }
}

fn collect_css_module_value_path_aliases_from_sink(
    sink: &StyleFactSink<'_>,
) -> BTreeMap<String, String> {
    let mut aliases = BTreeMap::new();
    for node in css_module_value_statement_nodes(sink) {
        collect_css_module_value_path_aliases_from_statement_tokens(
            sink.node_tokens(node),
            &mut aliases,
        );
    }
    aliases
}

fn collect_css_module_value_path_aliases_from_statement_tokens(
    tokens: &[Token<'_>],
    aliases: &mut BTreeMap<String, String>,
) {
    let Some(index) = tokens.iter().position(|token| {
        token.kind == SyntaxKind::AtKeyword && matches_ignore_ascii_case(token.text, &["@value"])
    }) else {
        return;
    };

    let start = skip_trivia_tokens(tokens, index + 1, tokens.len());
    let end = css_module_value_statement_end(tokens, start);
    let Some(colon_index) = top_level_token_kind_index(tokens, start, end, SyntaxKind::Colon)
    else {
        return;
    };
    if top_level_token_text_index(tokens, start, end, "from").is_some() {
        return;
    }
    if let Some((name, target)) =
        css_module_value_path_alias_from_tokens(tokens, start, colon_index, end)
    {
        aliases.insert(name, target);
    }
}

fn css_module_value_path_alias_from_tokens(
    tokens: &[Token<'_>],
    start: usize,
    colon_index: usize,
    end: usize,
) -> Option<(String, String)> {
    let name_index = next_non_trivia_token_index_until(tokens, start, colon_index)?;
    let name_token = tokens[name_index];
    if !css_module_value_name_token_can_define(name_token) {
        return None;
    }
    let source_index = next_non_trivia_token_index_until(tokens, colon_index + 1, end)?;
    let source_token = tokens[source_index];
    if !matches!(source_token.kind, SyntaxKind::String | SyntaxKind::Url) {
        return None;
    }
    let source = css_module_value_source_name(source_token);
    css_module_value_source_looks_like_style_request(&source)
        .then(|| (name_token.text.to_string(), source))
}

pub(crate) fn css_module_value_statement_end(tokens: &[Token<'_>], start: usize) -> usize {
    let mut index = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while index < tokens.len() {
        match tokens[index].kind {
            SyntaxKind::LeftParen => paren_depth += 1,
            SyntaxKind::RightParen => paren_depth = paren_depth.saturating_sub(1),
            SyntaxKind::LeftBracket => bracket_depth += 1,
            SyntaxKind::RightBracket => bracket_depth = bracket_depth.saturating_sub(1),
            SyntaxKind::Semicolon
            | SyntaxKind::SassOptionalSemicolon
            | SyntaxKind::LeftBrace
            | SyntaxKind::RightBrace
            | SyntaxKind::SassIndent
            | SyntaxKind::SassDedent
                if paren_depth == 0 && bracket_depth == 0 =>
            {
                return index;
            }
            _ => {}
        }
        index += 1;
    }
    index
}

fn collect_css_module_value_import_facts(
    tokens: &[Token<'_>],
    start: usize,
    from_index: usize,
    end: usize,
    value_path_aliases: &BTreeMap<String, String>,
    values: &mut Vec<ParsedCssModuleValueFact>,
    seen: &mut BTreeSet<(ParsedCssModuleValueFactKind, String, u32, u32)>,
) {
    collect_css_module_value_import_names(tokens, start, from_index, values, seen);
    if let Some((source_name, source_range)) =
        css_module_value_import_edge_source(tokens, from_index + 1, end, value_path_aliases)
    {
        push_css_module_value_fact(
            values,
            seen,
            ParsedCssModuleValueFactKind::ImportSource,
            source_name,
            source_range,
        );
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCssModuleValueImportEdgeFact {
    pub remote_name: String,
    pub local_name: String,
    pub import_source: String,
    pub local_range: TextRange,
    pub remote_range: TextRange,
    pub range: TextRange,
}

pub(crate) fn collect_css_module_value_import_edge_facts_from_sink(
    sink: &StyleFactSink<'_>,
) -> Vec<ParsedCssModuleValueImportEdgeFact> {
    let mut edges = Vec::new();
    let value_path_aliases = collect_css_module_value_path_aliases_from_sink(sink);
    for node in css_module_value_statement_nodes(sink) {
        collect_css_module_value_import_edge_statement_facts(
            sink.node_tokens(node),
            &value_path_aliases,
            &mut edges,
        );
    }
    edges
}

fn collect_css_module_value_import_edge_statement_facts(
    tokens: &[Token<'_>],
    value_path_aliases: &BTreeMap<String, String>,
    edges: &mut Vec<ParsedCssModuleValueImportEdgeFact>,
) {
    let Some(index) = tokens.iter().position(|token| {
        token.kind == SyntaxKind::AtKeyword && matches_ignore_ascii_case(token.text, &["@value"])
    }) else {
        return;
    };

    let start = skip_trivia_tokens(tokens, index + 1, tokens.len());
    let end = css_module_value_statement_end(tokens, start);
    let colon_index = top_level_token_kind_index(tokens, start, end, SyntaxKind::Colon);
    let from_index = top_level_token_text_index(tokens, start, end, "from");
    let Some(from_index) = from_index else {
        return;
    };
    if colon_index.is_some_and(|colon_index| from_index > colon_index) {
        return;
    }
    let Some((import_source, _source_range)) =
        css_module_value_import_edge_source(tokens, from_index + 1, end, value_path_aliases)
    else {
        return;
    };

    collect_css_module_value_import_edges(tokens, start, from_index, import_source, edges);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCssModuleValueDefinitionEdgeFact {
    pub definition_name: String,
    pub reference_names: Vec<String>,
    pub range: TextRange,
}

pub(crate) fn collect_css_module_value_definition_edge_facts_from_sink(
    sink: &StyleFactSink<'_>,
) -> Vec<ParsedCssModuleValueDefinitionEdgeFact> {
    let mut edges = Vec::new();
    for node in css_module_value_statement_nodes(sink) {
        collect_css_module_value_definition_edge_statement_facts(
            sink.node_tokens(node),
            &mut edges,
        );
    }
    edges
}

fn collect_css_module_value_definition_edge_statement_facts(
    tokens: &[Token<'_>],
    edges: &mut Vec<ParsedCssModuleValueDefinitionEdgeFact>,
) {
    let Some(index) = tokens.iter().position(|token| {
        token.kind == SyntaxKind::AtKeyword && matches_ignore_ascii_case(token.text, &["@value"])
    }) else {
        return;
    };

    let start = skip_trivia_tokens(tokens, index + 1, tokens.len());
    let end = css_module_value_statement_end(tokens, start);
    let colon_index = top_level_token_kind_index(tokens, start, end, SyntaxKind::Colon);
    let from_index = top_level_token_text_index(tokens, start, end, "from");
    let Some(colon_index) = colon_index else {
        return;
    };
    if from_index.is_some_and(|from_index| from_index < colon_index) {
        return;
    }

    let definition_names = collect_css_module_value_definition_edge_names(
        tokens,
        start,
        colon_index,
        |tokens, index| css_module_value_name_token_can_define(tokens[index]),
    );
    let reference_names = collect_css_module_value_definition_edge_names(
        tokens,
        colon_index + 1,
        end,
        css_module_value_reference_token_can_be_name,
    );
    if reference_names.is_empty() {
        return;
    }
    let range_end = end
        .checked_sub(1)
        .and_then(|end| tokens.get(end))
        .map(|token| token.range.end())
        .unwrap_or_else(|| tokens[index].range.end());

    for definition_name in definition_names {
        edges.push(ParsedCssModuleValueDefinitionEdgeFact {
            definition_name,
            reference_names: reference_names.clone(),
            range: TextRange::new(tokens[index].range.start(), range_end),
        });
    }
}

pub(crate) fn collect_css_module_value_definition_edge_names(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    predicate: impl Fn(&[Token<'_>], usize) -> bool,
) -> Vec<String> {
    let mut names = Vec::new();
    let mut index = start;
    while index < end {
        if predicate(tokens, index) && !names.iter().any(|name| name == tokens[index].text) {
            names.push(tokens[index].text.to_string());
        }
        index += 1;
    }
    names
}

fn css_module_value_statement_nodes<'sink>(
    sink: &'sink StyleFactSink<'_>,
) -> impl Iterator<Item = &'sink StyleFactNodeEvent> {
    sink.nodes().filter(|node| {
        matches!(
            node.kind,
            SyntaxKind::CssModuleExportBlock
                | SyntaxKind::CssModuleImportBlock
                | SyntaxKind::BogusCssModuleBlock
        )
    })
}

fn css_module_value_reference_declaration_nodes<'sink>(
    sink: &'sink StyleFactSink<'_>,
) -> impl Iterator<Item = &'sink StyleFactNodeEvent> {
    sink.nodes().filter(|node| {
        matches!(
            node.kind,
            SyntaxKind::Declaration | SyntaxKind::CssModuleComposesDeclaration
        )
    })
}

fn css_module_composes_declaration_nodes<'sink>(
    sink: &'sink StyleFactSink<'_>,
) -> impl Iterator<Item = &'sink StyleFactNodeEvent> {
    sink.nodes()
        .filter(|node| node.kind == SyntaxKind::CssModuleComposesDeclaration)
}

fn css_module_value_import_edge_source(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    value_path_aliases: &BTreeMap<String, String>,
) -> Option<(String, TextRange)> {
    let source_index = next_non_trivia_token_index_until(tokens, start, end)?;
    let token = tokens[source_index];
    if matches!(token.kind, SyntaxKind::String | SyntaxKind::Url) {
        return Some((css_module_value_source_name(token), token.range));
    }
    if css_module_value_name_token_can_define(token) {
        return css_module_value_source_alias_target(token.text, token.range, value_path_aliases);
    }
    None
}

fn css_module_value_source_alias_target(
    name: &str,
    range: TextRange,
    value_path_aliases: &BTreeMap<String, String>,
) -> Option<(String, TextRange)> {
    value_path_aliases
        .get(name)
        .map(|source| (source.clone(), range))
}

fn collect_css_module_value_import_edges(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    import_source: String,
    edges: &mut Vec<ParsedCssModuleValueImportEdgeFact>,
) {
    let mut index = start;
    while index < end {
        let token = tokens[index];
        if !css_module_value_name_token_can_define(token) {
            index += 1;
            continue;
        }
        if previous_non_trivia_token_index(tokens, index, start)
            .is_some_and(|previous| css_keyword(tokens[previous].text).equals("as"))
        {
            index += 1;
            continue;
        }
        let remote_name = token.text.to_string();
        let mut local_name = remote_name.clone();
        let mut local_range = token.range;
        if let Some(as_index) = next_non_trivia_token_index_until(tokens, index + 1, end)
            && css_keyword(tokens[as_index].text).equals("as")
            && let Some(local_index) = next_non_trivia_token_index_until(tokens, as_index + 1, end)
            && css_module_value_name_token_can_define(tokens[local_index])
        {
            local_name = tokens[local_index].text.to_string();
            local_range = tokens[local_index].range;
            index = local_index + 1;
        } else {
            index += 1;
        }
        edges.push(ParsedCssModuleValueImportEdgeFact {
            remote_name,
            local_name,
            import_source: import_source.clone(),
            local_range,
            remote_range: token.range,
            range: token.range,
        });
    }
}

fn collect_css_module_value_import_names(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    values: &mut Vec<ParsedCssModuleValueFact>,
    seen: &mut BTreeSet<(ParsedCssModuleValueFactKind, String, u32, u32)>,
) {
    let mut index = start;
    while index < end {
        let token = tokens[index];
        if css_module_value_name_token_can_define(token) {
            let previous = previous_non_trivia_token_index(tokens, index, start);
            let next = next_non_trivia_token_index_until(tokens, index + 1, end);
            let kind = if previous
                .is_some_and(|previous| css_keyword(tokens[previous].text).equals("as"))
            {
                Some(ParsedCssModuleValueFactKind::Definition)
            } else if next.is_some_and(|next| css_keyword(tokens[next].text).equals("as")) {
                Some(ParsedCssModuleValueFactKind::Reference)
            } else {
                Some(ParsedCssModuleValueFactKind::Definition)
            };
            if let Some(kind) = kind {
                push_css_module_value_fact(values, seen, kind, token.text.to_string(), token.range);
            }
        }
        index += 1;
    }
}

fn collect_css_module_value_definition_facts(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    values: &mut Vec<ParsedCssModuleValueFact>,
    seen: &mut BTreeSet<(ParsedCssModuleValueFactKind, String, u32, u32)>,
) {
    let mut index = start;
    while index < end {
        let token = tokens[index];
        if css_module_value_name_token_can_define(token) {
            push_css_module_value_fact(
                values,
                seen,
                ParsedCssModuleValueFactKind::Definition,
                token.text.to_string(),
                token.range,
            );
        }
        index += 1;
    }
}

fn collect_css_module_value_reference_facts(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    values: &mut Vec<ParsedCssModuleValueFact>,
    seen: &mut BTreeSet<(ParsedCssModuleValueFactKind, String, u32, u32)>,
) {
    let mut index = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while index < end {
        match tokens[index].kind {
            SyntaxKind::LeftParen => paren_depth += 1,
            SyntaxKind::RightParen => paren_depth = paren_depth.saturating_sub(1),
            SyntaxKind::LeftBracket => bracket_depth += 1,
            SyntaxKind::RightBracket => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        if paren_depth == 0
            && bracket_depth == 0
            && css_module_value_reference_token_can_be_name(tokens, index)
        {
            push_css_module_value_fact(
                values,
                seen,
                ParsedCssModuleValueFactKind::Reference,
                tokens[index].text.to_string(),
                tokens[index].range,
            );
        }
        index += 1;
    }
}

fn collect_css_module_value_declaration_reference_facts_from_declaration_tokens(
    tokens: &[Token<'_>],
    local_value_names: &BTreeSet<String>,
    values: &mut Vec<ParsedCssModuleValueFact>,
    seen: &mut BTreeSet<(ParsedCssModuleValueFactKind, String, u32, u32)>,
) {
    if local_value_names.is_empty() {
        return;
    }
    if let Some(colon_index) = declaration_colon_index(tokens, 0, tokens.len()) {
        collect_known_css_module_value_reference_facts(
            tokens,
            colon_index + 1,
            tokens.len(),
            local_value_names,
            values,
            seen,
        );
    }
}

pub(crate) fn declaration_colon_index(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Option<usize> {
    let colon_index = top_level_token_kind_index(tokens, start, end, SyntaxKind::Colon)?;
    let property_index = previous_non_trivia_token_index(tokens, colon_index, start)?;
    if !matches!(
        tokens[property_index].kind,
        SyntaxKind::Ident
            | SyntaxKind::CustomPropertyName
            | SyntaxKind::ScssVariable
            | SyntaxKind::LessVariable
            | SyntaxKind::LessPropertyVariableToken
    ) {
        return None;
    }
    let value_index = next_non_trivia_token_index_until(tokens, colon_index + 1, end)?;
    if matches!(
        tokens[value_index].kind,
        SyntaxKind::LeftBrace | SyntaxKind::LeftParen | SyntaxKind::LeftBracket
    ) {
        return None;
    }
    Some(colon_index)
}

fn collect_known_css_module_value_reference_facts(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    local_value_names: &BTreeSet<String>,
    values: &mut Vec<ParsedCssModuleValueFact>,
    seen: &mut BTreeSet<(ParsedCssModuleValueFactKind, String, u32, u32)>,
) {
    let mut index = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while index < end {
        match tokens[index].kind {
            SyntaxKind::LeftParen => paren_depth += 1,
            SyntaxKind::RightParen => paren_depth = paren_depth.saturating_sub(1),
            SyntaxKind::LeftBracket => bracket_depth += 1,
            SyntaxKind::RightBracket => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        if paren_depth == 0
            && bracket_depth == 0
            && css_module_value_reference_token_can_be_name(tokens, index)
            && local_value_names.contains(tokens[index].text)
        {
            push_css_module_value_fact(
                values,
                seen,
                ParsedCssModuleValueFactKind::Reference,
                tokens[index].text.to_string(),
                tokens[index].range,
            );
        }
        index += 1;
    }
}

fn push_css_module_value_fact(
    values: &mut Vec<ParsedCssModuleValueFact>,
    seen: &mut BTreeSet<(ParsedCssModuleValueFactKind, String, u32, u32)>,
    kind: ParsedCssModuleValueFactKind,
    name: String,
    range: TextRange,
) {
    if seen.insert((
        kind,
        name.clone(),
        u32::from(range.start()),
        u32::from(range.end()),
    )) {
        values.push(ParsedCssModuleValueFact { kind, name, range });
    }
}

fn css_module_value_name_token_can_define(token: Token<'_>) -> bool {
    matches!(
        token.kind,
        SyntaxKind::Ident | SyntaxKind::CustomPropertyName
    ) && !css_keyword(token.text).equals("as")
        && !css_keyword(token.text).equals("from")
}

pub(crate) fn css_module_value_reference_token_can_be_name(
    tokens: &[Token<'_>],
    index: usize,
) -> bool {
    let token = tokens[index];
    if !matches!(
        token.kind,
        SyntaxKind::Ident | SyntaxKind::CustomPropertyName
    ) {
        return false;
    }
    if let Some(next_index) = next_non_trivia_token_index_until(tokens, index + 1, tokens.len())
        && tokens[next_index].kind == SyntaxKind::LeftParen
    {
        return false;
    }
    !css_module_value_literal_ident_is_not_reference(token.text)
}

fn css_module_value_literal_ident_is_not_reference(name: &str) -> bool {
    matches_ignore_ascii_case(
        name,
        &[
            "initial",
            "inherit",
            "unset",
            "revert",
            "revert-layer",
            "none",
            "auto",
            "normal",
            "transparent",
            "currentcolor",
            "black",
            "white",
            "red",
            "green",
            "blue",
            "yellow",
            "magenta",
            "cyan",
            "solid",
            "dashed",
            "block",
            "inline",
            "flex",
            "grid",
        ],
    )
}

pub(crate) fn css_module_value_source_name(token: Token<'_>) -> String {
    token
        .text
        .trim_matches(|character| character == '"' || character == '\'')
        .to_string()
}

fn css_module_value_source_looks_like_style_request(source: &str) -> bool {
    let lower = source.to_ascii_lowercase();
    (lower.starts_with('/') || lower.starts_with("./") || lower.starts_with("../"))
        && (lower.ends_with(".css")
            || lower.ends_with(".scss")
            || lower.ends_with(".sass")
            || lower.ends_with(".less"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCssModuleComposesFact {
    pub kind: ParsedCssModuleComposesFactKind,
    pub name: String,
    pub range: TextRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParsedCssModuleComposesFactKind {
    Target,
    ImportSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCssModuleComposesEdgeFact {
    pub kind: ParsedCssModuleComposesEdgeKind,
    pub owner_selector_names: Vec<String>,
    pub target_names: Vec<String>,
    pub import_source: Option<String>,
    pub range: TextRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParsedCssModuleComposesEdgeKind {
    Local,
    Global,
    External,
}

pub(crate) fn collect_css_module_composes_facts_from_sink(
    sink: &StyleFactSink<'_>,
) -> Vec<ParsedCssModuleComposesFact> {
    let mut composes = Vec::new();
    let mut seen = BTreeSet::new();
    for node in css_module_composes_declaration_nodes(sink) {
        collect_css_module_composes_statement_facts(
            sink.node_tokens(node),
            &mut composes,
            &mut seen,
        );
    }
    composes
}

fn collect_css_module_composes_statement_facts(
    tokens: &[Token<'_>],
    composes: &mut Vec<ParsedCssModuleComposesFact>,
    seen: &mut BTreeSet<(ParsedCssModuleComposesFactKind, String, u32, u32)>,
) {
    let Some(index) = tokens.iter().position(|token| {
        token.kind == SyntaxKind::Ident && matches_ignore_ascii_case(token.text, &["composes"])
    }) else {
        return;
    };
    let Some(colon_index) = next_non_trivia_token_index_until(tokens, index + 1, tokens.len())
    else {
        return;
    };
    if tokens[colon_index].kind != SyntaxKind::Colon {
        return;
    }

    let start = colon_index + 1;
    let end = css_module_value_statement_end(tokens, start);
    let from_index = top_level_token_text_index(tokens, start, end, "from");
    let target_end = from_index.unwrap_or(end);
    collect_css_module_composes_targets(tokens, start, target_end, composes, seen);
    if let Some(from_index) = from_index {
        collect_css_module_composes_import_source(tokens, from_index + 1, end, composes, seen);
    }
}

pub(crate) fn collect_css_module_composes_edge_facts_from_sink(
    sink: &StyleFactSink<'_>,
) -> Vec<ParsedCssModuleComposesEdgeFact> {
    let mut edges = Vec::new();
    for declaration in sink
        .nodes()
        .filter(|node| node.kind == SyntaxKind::CssModuleComposesDeclaration)
    {
        let owner_branches = css_module_composes_owner_branches_from_sink(sink, declaration);
        if owner_branches.is_empty() {
            continue;
        }
        let tokens = sink.node_tokens(declaration);
        collect_immediate_css_module_composes_edge_facts(
            tokens,
            0,
            tokens.len(),
            &owner_branches,
            &mut edges,
        );
    }
    edges
}

fn css_module_composes_owner_branches_from_sink(
    sink: &StyleFactSink<'_>,
    declaration: &StyleFactNodeEvent,
) -> Vec<SelectorBranch> {
    let mut branches = Vec::new();
    let mut css_module_scope = None;
    let mut ancestors = sink.ancestors_inclusive(declaration);
    ancestors.reverse();
    for ancestor in ancestors {
        match ancestor.kind {
            SyntaxKind::Rule | SyntaxKind::NestRule => {
                let tokens = sink.node_tokens(ancestor);
                let Some(open) = first_block_open_token_index(tokens) else {
                    continue;
                };
                let header_start = if ancestor.kind == SyntaxKind::NestRule {
                    tokens
                        .iter()
                        .position(|token| token.kind == SyntaxKind::AtKeyword)
                        .map_or(0, |index| index + 1)
                } else {
                    0
                };
                let effective_scope = css_module_scope.or_else(|| {
                    css_module_block_scope_marker_in_header(tokens, header_start, open)
                });
                if effective_scope == Some("global") {
                    branches.clear();
                } else {
                    branches =
                        super::selectors::composition_owners(tokens, header_start, open, &branches);
                }
                css_module_scope = effective_scope;
            }
            SyntaxKind::CssModuleGlobalBlock => {
                branches.clear();
                css_module_scope = Some("global");
            }
            SyntaxKind::CssModuleLocalBlock if css_module_scope.is_none() => {
                css_module_scope = Some("local");
            }
            _ => {}
        }
    }
    if css_module_scope == Some("global") {
        Vec::new()
    } else {
        branches
    }
}

fn first_block_open_token_index(tokens: &[Token<'_>]) -> Option<usize> {
    tokens
        .iter()
        .position(|token| matches!(token.kind, SyntaxKind::LeftBrace | SyntaxKind::SassIndent))
}

fn collect_immediate_css_module_composes_edge_facts(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    owner_branches: &[SelectorBranch],
    edges: &mut Vec<ParsedCssModuleComposesEdgeFact>,
) {
    let owner_selector_names = sorted_selector_branch_names(owner_branches);
    let mut index = start;
    let mut block_depth = 0usize;
    while index < end {
        match tokens[index].kind {
            SyntaxKind::LeftBrace | SyntaxKind::SassIndent => {
                block_depth += 1;
                index += 1;
                continue;
            }
            SyntaxKind::RightBrace | SyntaxKind::SassDedent => {
                block_depth = block_depth.saturating_sub(1);
                index += 1;
                continue;
            }
            _ => {}
        }
        if block_depth > 0
            || tokens[index].kind != SyntaxKind::Ident
            || !matches_ignore_ascii_case(tokens[index].text, &["composes"])
        {
            index += 1;
            continue;
        }
        let Some(colon_index) = next_non_trivia_token_index_until(tokens, index + 1, end) else {
            index += 1;
            continue;
        };
        if tokens[colon_index].kind != SyntaxKind::Colon {
            index += 1;
            continue;
        }

        let value_start = colon_index + 1;
        let value_end = css_module_value_statement_end(tokens, value_start).min(end);
        let from_index = top_level_token_text_index(tokens, value_start, value_end, "from");
        let target_end = from_index.unwrap_or(value_end);
        let (kind, import_source) = from_index
            .and_then(|from_index| {
                css_module_composes_import_edge_source(tokens, from_index + 1, value_end)
            })
            .map(|source| {
                if source == "global" {
                    (ParsedCssModuleComposesEdgeKind::Global, Some(source))
                } else {
                    (ParsedCssModuleComposesEdgeKind::External, Some(source))
                }
            })
            .unwrap_or((ParsedCssModuleComposesEdgeKind::Local, None));
        let range_end = value_end
            .checked_sub(1)
            .and_then(|end| tokens.get(end))
            .map(|token| token.range.end())
            .unwrap_or_else(|| tokens[index].range.end());

        // Keep adjacent targets of the same kind in authored order. A
        // global() target never takes the source or scope of its neighbours.
        let mut targets = Vec::new();
        let mut cursor = value_start;
        while cursor < target_end {
            if let Some((open, close)) =
                css_module_global_composes_function_range(tokens, cursor, target_end)
            {
                if !targets.is_empty() {
                    edges.push(ParsedCssModuleComposesEdgeFact {
                        kind,
                        owner_selector_names: owner_selector_names.clone(),
                        target_names: std::mem::take(&mut targets),
                        import_source: import_source.clone(),
                        range: TextRange::new(tokens[index].range.start(), range_end),
                    });
                }
                let mut globals = Vec::new();
                collect_css_module_composes_target_names_into(
                    tokens,
                    open + 1,
                    close,
                    &mut globals,
                );
                if !globals.is_empty() {
                    edges.push(ParsedCssModuleComposesEdgeFact {
                        kind: ParsedCssModuleComposesEdgeKind::Global,
                        owner_selector_names: owner_selector_names.clone(),
                        target_names: globals,
                        import_source: None,
                        range: TextRange::new(
                            tokens[cursor].range.start(),
                            tokens[close].range.end(),
                        ),
                    });
                }
                cursor = close + 1;
            } else {
                push_css_module_composes_target_name(tokens[cursor], &mut targets);
                cursor += 1;
            }
        }
        if !targets.is_empty() {
            edges.push(ParsedCssModuleComposesEdgeFact {
                kind,
                owner_selector_names: owner_selector_names.clone(),
                target_names: targets,
                import_source,
                range: TextRange::new(tokens[index].range.start(), range_end),
            });
        }
        index = value_end;
    }
}

fn sorted_selector_branch_names(branches: &[SelectorBranch]) -> Vec<String> {
    branches
        .iter()
        .map(|branch| branch.name.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn css_module_composes_import_edge_source(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
) -> Option<String> {
    let source_index = next_non_trivia_token_index_until(tokens, start, end)?;
    let token = tokens[source_index];
    matches!(
        token.kind,
        SyntaxKind::String | SyntaxKind::Url | SyntaxKind::Ident
    )
    .then(|| css_module_value_source_name(token))
}

fn collect_css_module_composes_targets(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    composes: &mut Vec<ParsedCssModuleComposesFact>,
    seen: &mut BTreeSet<(ParsedCssModuleComposesFactKind, String, u32, u32)>,
) {
    let mut index = start;
    while index < end {
        if let Some((open_index, close_index)) =
            css_module_global_composes_function_range(tokens, index, end)
        {
            collect_css_module_composes_target_facts_into(
                tokens,
                open_index + 1,
                close_index,
                composes,
                seen,
            );
            index = close_index + 1;
            continue;
        }
        push_css_module_composes_target_fact(tokens[index], composes, seen);
        index += 1;
    }
}

fn collect_css_module_composes_target_names_into(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    names: &mut Vec<String>,
) {
    let mut index = start;
    while index < end {
        push_css_module_composes_target_name(tokens[index], names);
        index += 1;
    }
}

fn push_css_module_composes_target_name(token: Token<'_>, names: &mut Vec<String>) {
    if matches!(
        token.kind,
        SyntaxKind::Ident | SyntaxKind::CustomPropertyName
    ) && !matches_ignore_ascii_case(token.text, &["from"])
        && !names.iter().any(|name| name == token.text)
    {
        names.push(token.text.to_string());
    }
}

fn collect_css_module_composes_target_facts_into(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    composes: &mut Vec<ParsedCssModuleComposesFact>,
    seen: &mut BTreeSet<(ParsedCssModuleComposesFactKind, String, u32, u32)>,
) {
    let mut index = start;
    while index < end {
        push_css_module_composes_target_fact(tokens[index], composes, seen);
        index += 1;
    }
}

fn push_css_module_composes_target_fact(
    token: Token<'_>,
    composes: &mut Vec<ParsedCssModuleComposesFact>,
    seen: &mut BTreeSet<(ParsedCssModuleComposesFactKind, String, u32, u32)>,
) {
    if matches!(
        token.kind,
        SyntaxKind::Ident | SyntaxKind::CustomPropertyName
    ) && !matches_ignore_ascii_case(token.text, &["from"])
    {
        push_css_module_composes_fact(
            composes,
            seen,
            ParsedCssModuleComposesFactKind::Target,
            token.text.to_string(),
            token.range,
        );
    }
}

fn css_module_global_composes_function_range(
    tokens: &[Token<'_>],
    index: usize,
    end: usize,
) -> Option<(usize, usize)> {
    if tokens.get(index)?.kind != SyntaxKind::Ident
        || !matches_ignore_ascii_case(tokens[index].text, &["global"])
    {
        return None;
    }
    let open_index = next_non_trivia_token_index_until(tokens, index + 1, end)?;
    if tokens[open_index].kind != SyntaxKind::LeftParen {
        return None;
    }
    let mut depth = 0usize;
    for (close_index, token) in tokens.iter().enumerate().take(end).skip(open_index) {
        match token.kind {
            SyntaxKind::LeftParen => depth += 1,
            SyntaxKind::RightParen => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some((open_index, close_index));
                }
            }
            _ => {}
        }
    }
    None
}

fn collect_css_module_composes_import_source(
    tokens: &[Token<'_>],
    start: usize,
    end: usize,
    composes: &mut Vec<ParsedCssModuleComposesFact>,
    seen: &mut BTreeSet<(ParsedCssModuleComposesFactKind, String, u32, u32)>,
) {
    if let Some(source_index) = next_non_trivia_token_index_until(tokens, start, end) {
        let token = tokens[source_index];
        if matches!(
            token.kind,
            SyntaxKind::String | SyntaxKind::Url | SyntaxKind::Ident
        ) {
            push_css_module_composes_fact(
                composes,
                seen,
                ParsedCssModuleComposesFactKind::ImportSource,
                css_module_value_source_name(token),
                token.range,
            );
        }
    }
}

fn push_css_module_composes_fact(
    composes: &mut Vec<ParsedCssModuleComposesFact>,
    seen: &mut BTreeSet<(ParsedCssModuleComposesFactKind, String, u32, u32)>,
    kind: ParsedCssModuleComposesFactKind,
    name: String,
    range: TextRange,
) {
    if seen.insert((
        kind,
        name.clone(),
        u32::from(range.start()),
        u32::from(range.end()),
    )) {
        composes.push(ParsedCssModuleComposesFact { kind, name, range });
    }
}
