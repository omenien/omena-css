//! Token navigation shared by source-owned analysis and scanner metadata.
use omena_parser::LexedToken;
use omena_syntax::SyntaxKind;

pub fn matching_right_paren_token_index(
    tokens: &[LexedToken],
    left_paren_index: usize,
) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(left_paren_index) {
        match token.kind {
            SyntaxKind::LeftParen => depth += 1,
            SyntaxKind::RightParen => {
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

pub fn matching_right_brace_token_index(
    tokens: &[LexedToken],
    left_brace_index: usize,
) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(left_brace_index) {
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

pub fn matching_block_end_token_index(
    tokens: &[LexedToken],
    block_start_index: usize,
) -> Option<usize> {
    match tokens.get(block_start_index)?.kind {
        SyntaxKind::LeftBrace => matching_right_brace_token_index(tokens, block_start_index),
        SyntaxKind::SassIndent => matching_sass_dedent_token_index(tokens, block_start_index),
        _ => None,
    }
}

pub fn next_block_start_token_index(tokens: &[LexedToken], mut index: usize) -> Option<usize> {
    while index < tokens.len() {
        match tokens[index].kind {
            SyntaxKind::LeftBrace | SyntaxKind::SassIndent => return Some(index),
            SyntaxKind::Semicolon | SyntaxKind::SassOptionalSemicolon => return None,
            _ => index += 1,
        }
    }
    None
}

fn matching_sass_dedent_token_index(
    tokens: &[LexedToken],
    sass_indent_index: usize,
) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(sass_indent_index) {
        match token.kind {
            SyntaxKind::SassIndent => depth += 1,
            SyntaxKind::SassDedent => {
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

pub fn next_non_trivia_token_index(tokens: &[LexedToken], mut index: usize) -> Option<usize> {
    while tokens
        .get(index)
        .is_some_and(|token| is_trivia_token(token.kind))
    {
        index += 1;
    }
    (index < tokens.len()).then_some(index)
}

pub const fn is_trivia_token(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace
            | SyntaxKind::LineComment
            | SyntaxKind::BlockComment
            | SyntaxKind::ScssSilentComment
            | SyntaxKind::SassIndentedNewline
    )
}

/// Returns the existing scanner header bounds; it does not issue a node key.
pub fn control_flow_header_span(
    tokens: &[LexedToken],
    token_index: usize,
) -> std::ops::Range<usize> {
    let Some(token) = tokens.get(token_index) else {
        return 0..0;
    };
    let header_start = token.range.end().into();
    let header_end = tokens
        .iter()
        .skip(token_index + 1)
        .find(|candidate| {
            matches!(
                candidate.kind,
                SyntaxKind::LeftBrace
                    | SyntaxKind::Semicolon
                    | SyntaxKind::SassIndent
                    | SyntaxKind::SassOptionalSemicolon
            )
        })
        .map(|candidate| candidate.range.start().into())
        .unwrap_or(header_start);
    header_start..header_end
}
