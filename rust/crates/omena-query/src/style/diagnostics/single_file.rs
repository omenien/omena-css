use super::shared::*;

pub(super) struct FileFacts<'a> {
    pub uri: &'a str,
    pub resident: super::super::ResidentStyleV0,
}
impl<'a> FileFacts<'a> {
    pub(super) fn new(uri: &'a str, source: &str) -> Self {
        Self {
            uri,
            resident: super::super::ResidentStyleV0::new(
                uri,
                source,
                omena_parser_dialect_for_style_path(uri),
            ),
        }
    }
}

pub fn summarize_omena_query_missing_custom_property_diagnostics(
    style_uri: &str,
    source: &str,
    candidates: &[OmenaQueryStyleHoverCandidateV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    custom_properties(&FileFacts::new(style_uri, source), candidates)
}

pub(super) fn custom_properties(
    input: &FileFacts<'_>,
    candidates: &[OmenaQueryStyleHoverCandidateV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let source = input.resident.document.text();
    let style_uri = input.uri;
    let declaration_names = candidates
        .iter()
        .filter(|candidate| candidate.kind == "customPropertyDeclaration")
        .filter_map(|candidate| candidate.property_key.clone())
        .collect::<BTreeSet<_>>();
    if declaration_names.is_empty() {
        return Vec::new();
    }

    // `var(--x, fallback)` references cannot be "missing" in any observable way — the
    // fallback guarantees a value — so suppress the lint per-reference. The fallback fact
    // range and the candidate range both derive from the same parser byte span via
    // `parser_range_for_byte_span`, so matching on the rendered range scopes the suppression
    // to the exact `var()` argument (a nested fallback-less `var(--b)` in
    // `var(--a, var(--b))` stays a live candidate).
    let facts = input.resident.document.facts();
    let fallback_ranges = facts
        .variables
        .iter()
        .filter(|fact| {
            fact.kind == ParsedVariableFactKind::CustomPropertyReference && fact.has_fallback
        })
        .filter_map(|fact| {
            let byte_span = ParserByteSpanV0 {
                start: u32::from(fact.range.start()) as usize,
                end: u32::from(fact.range.end()) as usize,
            };
            Some((
                fact.name.as_custom_property()?.to_custom_key(),
                parser_range_for_byte_span_with_line_index(
                    source,
                    input.resident.line_index(),
                    byte_span,
                ),
            ))
        })
        .collect::<BTreeSet<_>>();

    let insertion_range = end_of_source_range_with_line_index(source, input.resident.line_index());
    candidates
        .iter()
        .filter_map(|candidate| {
            if candidate.kind != "customPropertyReference" {
                return None;
            }
            let property_key = candidate.property_key.as_ref()?;
            if declaration_names.contains(property_key)
                || fallback_ranges.contains(&(property_key.clone(), candidate.range))
            {
                return None;
            }
            let mut authored_name = String::new();
            let _ = omena_syntax::ident::render_authored(&candidate.name, &mut authored_name);
            Some(OmenaQueryStyleDiagnosticV0 {
                code: "missingCustomProperty",
                severity: "warning",
                provenance: omena_query_evidence_graph_provenance![
                    "omena-parser.custom-property-facts",
                    "omena-query.style-diagnostics",
                ],
                range: candidate.range,
                message: format!(
                    "CSS custom property '{authored_name}' not found in indexed style tokens."
                ),
                tags: Vec::new(),
                create_custom_property: Some(OmenaQueryCreateCustomPropertyActionV0 {
                    uri: style_uri.to_string(),
                    range: insertion_range,
                    new_text: format!("\n\n:root {{\n  {authored_name}: ;\n}}\n"),
                    property_name: candidate.name.clone(),
                    property_key: property_key.clone(),
                }),
                cascade_narrowing: None,
                cascade_confidence: None,
                polynomial_provenance: None,
                cross_file_scc: None,
            })
        })
        .collect()
}

pub fn summarize_omena_query_cascade_aware_style_diagnostics(
    style_uri: &str,
    source: &str,
    candidates: &[OmenaQueryStyleHoverCandidateV0],
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    summarize_omena_query_cascade_aware_style_diagnostics_with_deep_analysis(
        style_uri, source, candidates, false,
    )
}

/// Cascade-aware diagnostics with an explicit opt-in deep-analysis switch. With
/// `deep_analysis == false` (the default surface) only the product cascade gate
/// diagnostics are emitted; `deep_analysis == true` additionally surfaces the
/// multiscale-complexity-heuristic / categorical theory hints, deduplicated against `circularVar`.
pub fn summarize_omena_query_cascade_aware_style_diagnostics_with_deep_analysis(
    style_uri: &str,
    source: &str,
    candidates: &[OmenaQueryStyleHoverCandidateV0],
    deep_analysis: bool,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    let resident = super::super::ResidentStyleV0::new(
        style_uri,
        source,
        omena_parser_dialect_for_style_path(style_uri),
    );
    let local = super::super::module_values::DiagnosticValues::for_file(&resident);
    super::super::cascade_checker::cascade_checker_diagnostics(
        style_uri,
        source,
        deep_analysis,
        candidates,
        local.get(style_uri),
    )
}

pub fn summarize_omena_query_missing_keyframes_diagnostics(
    style_uri: &str,
    source: &str,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    keyframes(&FileFacts::new(style_uri, source), None)
}

pub(super) fn keyframes(
    input: &FileFacts<'_>,
    mut repairs: Option<&mut super::repairs::Sites>,
) -> Vec<OmenaQueryStyleDiagnosticV0> {
    use omena_parser::KeyframeDefinitionV0 as Definition;
    let source = input.resident.document.text();
    input
        .resident
        .document
        .facts()
        .animations
        .iter()
        .filter(|a| a.kind == ParsedAnimationFactKind::AnimationNameReference)
        .filter_map(|a| {
            let (code, severity, message) =
                match input.resident.document.keyframe_definition(&a.name) {
                    Definition::Defined(_) => return None,
                    Definition::Absent => (
                        "missingKeyframes",
                        "warning",
                        format!("@keyframes '{}' not found in this file.", a.name),
                    ),
                    Definition::Possible { reason, range } => {
                        let origin = parser_position_for_byte_offset_with_line_index(
                            source,
                            input.resident.line_index(),
                            usize::from(range.start()),
                        );
                        (
                            "unverifiedKeyframes",
                            "information",
                            format!(
                                "Cannot verify @keyframes '{}' because of {reason} at {}:{}.",
                                a.name,
                                origin.line + 1,
                                origin.character + 1
                            ),
                        )
                    }
                };
            let diagnostic = OmenaQueryStyleDiagnosticV0 {
                code,
                severity,
                message,
                provenance: omena_query_evidence_graph_provenance![
                    "omena-parser.animation-facts",
                    "omena-query.style-diagnostics",
                ],
                range: parser_range_for_byte_span_with_line_index(
                    source,
                    input.resident.line_index(),
                    ParserByteSpanV0 {
                        start: usize::from(a.range.start()),
                        end: usize::from(a.range.end()),
                    },
                ),
                tags: Vec::new(),
                create_custom_property: None,
                cascade_narrowing: None,
                cascade_confidence: None,
                polynomial_provenance: None,
                cross_file_scc: None,
            };
            if code == "missingKeyframes"
                && let Some(sites) = &mut repairs
            {
                sites.keyframes(&diagnostic, input.uri, &a.name);
            }
            Some(diagnostic)
        })
        .collect()
}
