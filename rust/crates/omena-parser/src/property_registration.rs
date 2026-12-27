//! One token inventory for @property consumers. Registration validity and
//! conditional activation are separate questions from descriptor syntax.
use crate::{LexedToken, ParserByteSpanV0};
use omena_syntax::{
    SyntaxKind,
    ident::{
        AuthoredPropertyTextV0, PropertyNameKindV0, PropertyNameV0, decode_css_identifier_escapes,
    },
};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct ParsedCustomRegistrationV0 {
    pub name: AuthoredPropertyTextV0,
    pub syntax: Option<String>,
    pub inherits: Option<String>,
    pub initial_value: Option<String>,
    pub nested: bool,
    pub span: ParserByteSpanV0,
}

pub fn collect_custom_property_registrations_v0(
    tokens: &[LexedToken],
) -> Vec<ParsedCustomRegistrationV0> {
    let mut depth = 0usize;
    let mut registrations = Vec::new();
    let mut index = 0usize;
    while index < tokens.len() {
        if tokens[index].kind == SyntaxKind::AtKeyword
            && crate::matches_ignore_ascii_case(
                &decode_css_identifier_escapes(&tokens[index].text),
                &["@property"],
            )
            && let Some((registration, next_index)) = parse_registration(tokens, index, depth != 0)
        {
            registrations.push(registration);
            index = next_index;
            continue;
        }
        match tokens[index].kind {
            SyntaxKind::LeftBrace => depth += 1,
            SyntaxKind::RightBrace => depth = depth.saturating_sub(1),
            _ => {}
        }
        index += 1;
    }
    registrations
}

fn parse_registration(
    tokens: &[LexedToken],
    at_property_index: usize,
    nested: bool,
) -> Option<(ParsedCustomRegistrationV0, usize)> {
    let name_index = skip_trivia(tokens, at_property_index + 1, tokens.len());
    let name = registration_name(tokens.get(name_index)?.text.as_str())?;
    let block_start_index = find_registration_block_start(tokens, name_index + 1)?;
    let block_end_index = matching_registration_block_end(tokens, block_start_index)?;
    let declarations = collect_descriptors(tokens, block_start_index, block_end_index);

    Some((
        ParsedCustomRegistrationV0 {
            name,
            nested,
            span: ParserByteSpanV0 {
                start: token_start(tokens, at_property_index),
                end: token_end(tokens, block_end_index),
            },
            syntax: declarations.get("syntax").cloned(),
            inherits: declarations.get("inherits").cloned(),
            initial_value: declarations.get("initial-value").cloned(),
        },
        block_end_index + 1,
    ))
}

fn collect_descriptors(
    tokens: &[LexedToken],
    block_start_index: usize,
    block_end_index: usize,
) -> BTreeMap<String, String> {
    let mut declarations = BTreeMap::new();
    let mut index = block_start_index + 1;
    while index < block_end_index {
        index = skip_trivia(tokens, index, block_end_index);
        while index < block_end_index && registration_statement_ends(tokens[index].kind) {
            index = skip_trivia(tokens, index + 1, block_end_index);
        }
        if index >= block_end_index {
            break;
        }
        let property_index = index;
        let Some(colon_index) = find_registration_colon(tokens, property_index, block_end_index)
        else {
            break;
        };
        let property = if skip_trivia(tokens, property_index + 1, colon_index) == colon_index {
            let descriptor = decode_css_identifier_escapes(&tokens[property_index].text);
            ["syntax", "inherits", "initial-value"]
                .into_iter()
                .find(|key| crate::matches_ignore_ascii_case(&descriptor, &[*key]))
                .unwrap_or_default()
                .to_owned()
        } else {
            String::new()
        };
        let value_start_index = skip_trivia(tokens, colon_index + 1, block_end_index);
        let value_end_index =
            find_registration_statement_end(tokens, value_start_index, block_end_index);
        if value_start_index < value_end_index {
            let value_tokens = &tokens[value_start_index..value_end_index];
            if !property.is_empty() && terminal_priority_token_index_v0(value_tokens).is_none() {
                let text = value_tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<String>();
                declarations.insert(property, text.trim().to_string());
            }
        }
        index = value_end_index.saturating_add(1);
    }
    declarations
}

fn skip_trivia(tokens: &[LexedToken], mut index: usize, end: usize) -> usize {
    while index < end && tokens[index].kind.is_trivia() {
        index += 1;
    }
    index
}

fn registration_name(text: &str) -> Option<AuthoredPropertyTextV0> {
    let property = PropertyNameV0::from_authored(text);
    (property.kind() == PropertyNameKindV0::Custom && property.canonical_name().len() > 2)
        .then(|| property.authored_text())
}

fn find_registration_block_start(tokens: &[LexedToken], index: usize) -> Option<usize> {
    let start = skip_trivia(tokens, index, tokens.len());
    (tokens.get(start)?.kind == SyntaxKind::LeftBrace).then_some(start)
}

fn matching_registration_block_end(
    tokens: &[LexedToken],
    block_start_index: usize,
) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(block_start_index) {
        match token.kind {
            SyntaxKind::LeftBrace => depth += 1,
            SyntaxKind::RightBrace => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_registration_colon(tokens: &[LexedToken], start: usize, end: usize) -> Option<usize> {
    for (index, token) in tokens.iter().enumerate().take(end).skip(start) {
        match token.kind {
            SyntaxKind::Colon => return Some(index),
            SyntaxKind::RightBrace => return None,
            kind if registration_statement_ends(kind) => return None,
            _ => {}
        }
    }
    None
}

fn find_registration_statement_end(tokens: &[LexedToken], start: usize, end: usize) -> usize {
    tokens
        .iter()
        .enumerate()
        .take(end)
        .skip(start)
        .find_map(|(index, token)| {
            (registration_statement_ends(token.kind) || token.kind == SyntaxKind::RightBrace)
                .then_some(index)
        })
        .unwrap_or(end)
}

fn registration_statement_ends(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Semicolon | SyntaxKind::SassOptionalSemicolon
    )
}

/// Index of a terminal priority annotation in a declaration's token slice.
/// Operate on the original tokens so consumers can preserve its exact trivia.
pub fn terminal_priority_token_index_v0(tokens: &[LexedToken]) -> Option<usize> {
    let mut tail = tokens
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, t)| !t.kind.is_trivia());
    let (at, last) = tail.next()?;
    if last.kind == SyntaxKind::Important {
        return Some(at);
    }
    if matches!(last.kind, SyntaxKind::Ident | SyntaxKind::KeywordImportant)
        && crate::matches_ignore_ascii_case(
            &decode_css_identifier_escapes(&last.text),
            &["important"],
        )
        && let Some((at, bang)) = tail.next()
        && bang.text == "!"
    {
        return Some(at);
    }
    None
}

fn token_start(tokens: &[LexedToken], index: usize) -> usize {
    u32::from(tokens[index].range.start()) as usize
}

fn token_end(tokens: &[LexedToken], index: usize) -> usize {
    u32::from(tokens[index].range.end()) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_terminal_priority_tokens_discard_registration_descriptors() {
        for (value, priority) in [
            ("red !IMPORTANT", true),
            ("red ! /* c */ ImPorTaNt /**/", true),
            (r"red !\69mportant", true),
            ("red ! impor tant", false),
            ("'!important'", false),
            ("red /** !important */", false),
        ] {
            let tokens = crate::lex(value, crate::StyleDialect::Css);
            assert_eq!(
                terminal_priority_token_index_v0(tokens.tokens()).is_some(),
                priority,
                "{value}"
            );
        }
    }
}
