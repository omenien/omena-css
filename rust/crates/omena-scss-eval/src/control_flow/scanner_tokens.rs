use omena_parser::LexedToken;
use omena_syntax::SyntaxKind;
pub(super) use omena_transform_cst::{
    control_flow_header_span, is_trivia_token, matching_block_end_token_index,
    matching_right_paren_token_index, next_block_start_token_index, next_non_trivia_token_index,
};

pub(super) fn tokens_between_are_trivia(tokens: &[LexedToken], start: usize, end: usize) -> bool {
    start <= end
        && end <= tokens.len()
        && tokens[start..end]
            .iter()
            .all(|token| is_trivia_token(token.kind))
}

pub(super) fn token_range_start(token: &LexedToken) -> usize {
    token.range.start().into()
}

pub(super) fn token_range_end(token: &LexedToken) -> usize {
    token.range.end().into()
}

pub(super) fn declaration_end_token_index(
    tokens: &[LexedToken],
    mut index: usize,
) -> Option<usize> {
    let mut paren_depth = 0usize;
    while index < tokens.len() {
        match tokens[index].kind {
            SyntaxKind::LeftParen => paren_depth += 1,
            SyntaxKind::RightParen => paren_depth = paren_depth.checked_sub(1)?,
            SyntaxKind::Semicolon | SyntaxKind::SassOptionalSemicolon | SyntaxKind::SassIndent
                if paren_depth == 0 =>
            {
                return Some(index);
            }
            _ => {}
        }
        index += 1;
    }
    None
}
