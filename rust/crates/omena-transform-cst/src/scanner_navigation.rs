//! Token navigation shared by source-owned analysis and scanner metadata.
use omena_parser::LexedToken;
use omena_syntax::SyntaxKind;

fn paired_end(
    tokens: &[LexedToken],
    left: usize,
    open: SyntaxKind,
    close: SyntaxKind,
) -> Option<usize> {
    if tokens.get(left)?.kind != open {
        return None;
    }
    let mut depth = 1usize;
    for (index, token) in tokens.iter().enumerate().skip(left + 1) {
        if token.kind == open {
            depth += 1;
        } else if token.kind == close {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

pub fn matching_right_paren_token_index(
    tokens: &[LexedToken],
    left_paren_index: usize,
) -> Option<usize> {
    paired_end(
        tokens,
        left_paren_index,
        SyntaxKind::LeftParen,
        SyntaxKind::RightParen,
    )
}

pub fn braced_block_end(tokens: &[LexedToken], left_brace_index: usize) -> Option<usize> {
    paired_end(
        tokens,
        left_brace_index,
        SyntaxKind::LeftBrace,
        SyntaxKind::RightBrace,
    )
}

pub fn matching_block_end_token_index(
    tokens: &[LexedToken],
    block_start_index: usize,
) -> Option<usize> {
    match tokens.get(block_start_index)?.kind {
        SyntaxKind::LeftBrace => braced_block_end(tokens, block_start_index),
        SyntaxKind::SassIndent => paired_end(
            tokens,
            block_start_index,
            SyntaxKind::SassIndent,
            SyntaxKind::SassDedent,
        ),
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
