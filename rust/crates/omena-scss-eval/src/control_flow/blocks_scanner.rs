use super::{
    blocks::control_flow_block_from_site, model::OmenaScssEvalControlFlowBlockV0,
    scanner_tokens::control_flow_header_span,
};
use omena_parser::LexedToken;
use omena_transform_cst::LexedNodeKeyCatalogV0;
pub(super) fn control_flow_blocks_from_token_scanner_oracle(
    catalog: &LexedNodeKeyCatalogV0<'_>,
) -> Result<Vec<OmenaScssEvalControlFlowBlockV0>, omena_transform_cst::StableNodeKeyCollisionErrorV0>
{
    catalog
        .control_flow_sites()
        .iter()
        .map(control_flow_block_from_site)
        .collect()
}

pub(super) fn control_flow_header_text(
    source: &str,
    tokens: &[LexedToken],
    token_index: usize,
) -> String {
    source
        .get(control_flow_header_span(tokens, token_index))
        .unwrap_or("")
        .trim()
        .to_string()
}
