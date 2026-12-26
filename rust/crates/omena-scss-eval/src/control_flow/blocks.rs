use super::model::OmenaScssEvalControlFlowBlockV0;
use omena_syntax::SyntaxKind;
use omena_transform_cst::{ControlFlowNodeKeySiteV0, ParsedNodeKeyCatalogV0};

pub(super) fn control_flow_blocks_from_cst(
    catalog: &ParsedNodeKeyCatalogV0<'_>,
) -> Result<Vec<OmenaScssEvalControlFlowBlockV0>, omena_transform_cst::StableNodeKeyCollisionErrorV0>
{
    catalog
        .control_flow_sites()
        .iter()
        .map(control_flow_block_from_site)
        .collect()
}

pub(super) fn control_flow_block_from_site(
    site: &ControlFlowNodeKeySiteV0<'_>,
) -> Result<OmenaScssEvalControlFlowBlockV0, omena_transform_cst::StableNodeKeyCollisionErrorV0> {
    let header_text = site
        .source()
        .get(site.header_span())
        .unwrap_or("")
        .trim()
        .to_string();
    let native_if = site.at_rule_name() == "if()";
    Ok(OmenaScssEvalControlFlowBlockV0 {
        node_key: site.node_key()?.clone(),
        kind: site.kind(),
        at_rule_name: site.at_rule_name().to_string(),
        successor_count: if native_if {
            2
        } else {
            scss_control_block_successor_count(site.syntax_kind(), &header_text)
        },
        has_back_edge: scss_control_block_has_back_edge(site.syntax_kind()),
        header_text,
        source_span_start: site.source_span().start,
        source_span_end: site.source_span().end,
    })
}

pub(super) const fn scss_control_block_has_back_edge(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ScssControlFor | SyntaxKind::ScssControlEach | SyntaxKind::ScssControlWhile
    )
}

pub(super) fn scss_control_block_successor_count(kind: SyntaxKind, header: &str) -> usize {
    match kind {
        SyntaxKind::ScssControlIf | SyntaxKind::WhenRule | SyntaxKind::IfRule => 2,
        SyntaxKind::ScssControlElse if scss_else_if_header_condition(header).is_some() => 2,
        SyntaxKind::ScssControlElse | SyntaxKind::ElseRule => 1,
        SyntaxKind::ScssControlFor | SyntaxKind::ScssControlEach | SyntaxKind::ScssControlWhile => {
            2
        }
        _ => 0,
    }
}

pub(super) fn scss_else_if_header_condition(header: &str) -> Option<&str> {
    let trimmed = header.trim();
    let prefix = trimmed.get(..2)?;
    let rest = trimmed.get(2..)?;
    if !prefix.eq_ignore_ascii_case("if") || !rest.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    Some(rest.trim()).filter(|condition| !condition.is_empty())
}
