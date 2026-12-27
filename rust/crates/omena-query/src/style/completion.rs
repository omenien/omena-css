use std::collections::BTreeSet;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum StyleCompletionIdentityKey {
    Selector(CanonicalClassKeyV0),
    CustomProperty(CanonicalCustomPropertyNameV0),
}

pub fn summarize_omena_query_style_completion_at_position(
    style_uri: &str,
    source: &str,
    position: ParserPositionV0,
    candidates: &[OmenaQueryStyleHoverCandidateV0],
) -> OmenaQueryCompletionAtPositionV0 {
    let (context_kind, prefix) =
        style_completion_context_at_position(source, position).unwrap_or(("styleDocument", None));
    let mut ranked_items = candidates
        .iter()
        .filter_map(|candidate| {
            let (identity_key, label, detail, item_kind) = match candidate.kind {
                "selector" if context_kind == "styleDocument" => {
                    let mut authored_name = String::new();
                    let _ =
                        omena_syntax::ident::render_authored(&candidate.name, &mut authored_name);
                    (
                        StyleCompletionIdentityKey::Selector(canonical_class_key(&authored_name)),
                        format!(".{authored_name}"),
                        "CSS Module selector",
                        "cssModuleSelector",
                    )
                }
                "customPropertyDeclaration" => {
                    let mut label = String::new();
                    let _ = omena_syntax::ident::render_authored(&candidate.name, &mut label);
                    (
                        StyleCompletionIdentityKey::CustomProperty(candidate.name.to_custom_key()),
                        label,
                        "CSS custom property",
                        "cssCustomProperty",
                    )
                }
                _ => return None,
            };
            if prefix
                .as_deref()
                .is_some_and(|prefix| !label.starts_with(prefix))
            {
                return None;
            }
            let (sort_text, ranking_source) =
                style_completion_ranking(context_kind, position, candidate, label.as_str());
            let documentation = style_completion_documentation(source, context_kind, candidate);
            Some((
                identity_key,
                OmenaQueryCompletionItemV0 {
                    insert_text: label.clone(),
                    label,
                    sort_text,
                    detail,
                    documentation,
                    item_kind,
                    ranking_source,
                    source: "omenaQueryCompletionAtPosition",
                },
            ))
        })
        .collect::<Vec<_>>();
    ranked_items.sort_by_key(|(identity_key, item)| (item.sort_text.clone(), identity_key.clone()));
    let mut emitted_labels = BTreeSet::new();
    let items = ranked_items
        .into_iter()
        .filter(|(identity_key, _)| emitted_labels.insert(identity_key.clone()))
        .map(|(_, item)| item)
        .collect::<Vec<_>>();

    OmenaQueryCompletionAtPositionV0 {
        schema_version: "0",
        product: "omena-query.completion-at",
        file_uri: style_uri.to_string(),
        file_kind: "style",
        query_position: position,
        context_kind,
        prefix,
        is_incomplete: false,
        item_count: items.len(),
        items,
        ready_surfaces: vec!["styleCompletionAt"],
    }
}

#[allow(clippy::too_many_arguments)]
pub fn summarize_omena_query_style_completion_for_workspace_file_with_resolution_inputs(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    position: ParserPositionV0,
) -> OmenaQueryCompletionAtPositionV0 {
    let substrate = collect_omena_query_style_cascade_narrowing_substrate_with_external_sifs(
        style_sources,
        package_manifests,
        external_sifs,
        resolution_inputs,
    );
    summarize_omena_query_style_completion_for_workspace_file_with_substrate(
        target_style_path,
        style_sources,
        package_manifests,
        external_sifs,
        resolution_inputs,
        &substrate,
        position,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn summarize_omena_query_style_completion_for_workspace_file_with_substrate(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    external_sifs: &[OmenaQueryExternalSifInputV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    substrate: &OmenaQueryStyleCascadeNarrowingSubstrateV0,
    position: ParserPositionV0,
) -> OmenaQueryCompletionAtPositionV0 {
    let Some(target) = style_sources
        .iter()
        .find(|source| source.style_path == target_style_path)
    else {
        return summarize_omena_query_style_completion_at_position(
            target_style_path,
            "",
            position,
            &[],
        );
    };
    let Some(entry) = substrate.entries.iter().find(|entry| {
        entry.style_path == target_style_path && entry.facts.style_source == target.style_source
    }) else {
        let mut result = summarize_omena_query_style_completion_at_position(
            target_style_path,
            &target.style_source,
            position,
            &[],
        );
        result.is_incomplete = true;
        return result;
    };
    let doc = entry.facts.document();
    let candidates =
        hover_candidates_with_line_index(doc.text(), doc.facts(), &entry.line_index).candidates;
    let mut completion = summarize_omena_query_style_completion_at_position(
        target.style_path.as_str(),
        target.style_source.as_str(),
        position,
        candidates.as_slice(),
    );
    if completion.context_kind == "styleDocument"
        && matches!(
            doc.dialect(),
            OmenaParserStyleDialect::Scss | OmenaParserStyleDialect::Sass
        )
        && let Some(offset) =
            byte_offset_for_parser_position_with_line_index(doc.text(), &entry.line_index, position)
        && let Some(prefix) = sass_function_value_prefix(doc, offset)
    {
        completion.context_kind = "sassFunctionReference";
        completion.prefix = Some(prefix);
        completion.items.clear();
        completion.item_count = 0;
    }
    let visible_symbols = substrate.visible_sass_symbol_keys_for_workspace_file(
        target_style_path,
        position,
        package_manifests,
        external_sifs,
        resolution_inputs,
    );
    extend_style_completion_with_visible_sass_symbols(&mut completion, &visible_symbols);
    completion
}

pub fn summarize_omena_query_source_completion_at_position(
    source_uri: &str,
    position: ParserPositionV0,
    candidates: &[OmenaQueryCompletionCandidateV0],
    target_style_uri: Option<&str>,
    value_prefix: Option<&str>,
    preferred_selector_names: &[String],
) -> OmenaQueryCompletionAtPositionV0 {
    let preferred_selectors = preferred_selector_names
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let mut emitted_labels = BTreeSet::new();
    let mut items = candidates
        .iter()
        .filter(|candidate| candidate.kind == "selector")
        .filter(|candidate| {
            target_style_uri.is_none_or(|target_uri| candidate.file_uri == target_uri)
        })
        .filter(|candidate| value_prefix.is_none_or(|prefix| candidate.name.starts_with(prefix)))
        .filter_map(|candidate| {
            if !emitted_labels.insert(candidate.name.clone()) {
                return None;
            }
            let (sort_text, ranking_source) = source_completion_ranking(
                candidate,
                target_style_uri,
                value_prefix,
                preferred_selectors.contains(candidate.name.as_str()),
            );
            Some(OmenaQueryCompletionItemV0 {
                label: candidate.name.clone(),
                insert_text: candidate.name.clone(),
                sort_text,
                detail: "CSS Module selector",
                documentation: candidate.documentation.clone(),
                item_kind: "cssModuleSelector",
                ranking_source,
                source: "omenaQueryCompletionAtPosition",
            })
        })
        .collect::<Vec<_>>();
    items.sort_by_key(|item| (item.sort_text.clone(), item.label.clone()));

    OmenaQueryCompletionAtPositionV0 {
        schema_version: "0",
        product: "omena-query.completion-at",
        file_uri: source_uri.to_string(),
        file_kind: "source",
        query_position: position,
        context_kind: if target_style_uri.is_some() {
            if preferred_selectors.is_empty() {
                "sourceCssModuleTarget"
            } else {
                "sourceCssModuleValueDomainTarget"
            }
        } else {
            "sourceClassToken"
        },
        prefix: value_prefix.map(ToString::to_string),
        is_incomplete: false,
        item_count: items.len(),
        items,
        ready_surfaces: if preferred_selectors.is_empty() {
            vec!["sourceCompletionAt", "bridgeAwareSelectorCompletion"]
        } else {
            vec![
                "sourceCompletionAt",
                "bridgeAwareSelectorCompletion",
                "valueDomainAwareSelectorCompletion",
            ]
        },
    }
}

fn style_completion_ranking(
    context_kind: &str,
    position: ParserPositionV0,
    candidate: &OmenaQueryStyleHoverCandidateV0,
    label: &str,
) -> (String, &'static str) {
    if context_kind == "styleCustomPropertyReference"
        && candidate.kind == "customPropertyDeclaration"
    {
        let query_key = completion_position_order_key(position);
        let candidate_key = completion_position_order_key(candidate.range.start);
        let (group, distance) = if candidate_key <= query_key {
            (0usize, query_key.saturating_sub(candidate_key))
        } else {
            (1usize, candidate_key.saturating_sub(query_key))
        };
        return (
            format!("{group:02}-{distance:012}-{label}"),
            "sameFileSourceOrderCascade",
        );
    }

    (format!("50-{label}"), "label")
}

// Limit unqualified function suggestions to the identifier at the
// cursor in a parsed value. Strings, custom properties and selectors
// cannot become callable prefixes because of punctuation in a line.
fn sass_function_value_prefix(
    doc: &omena_parser::ParsedStyleDocumentV0,
    offset: usize,
) -> Option<String> {
    use omena_syntax::SyntaxKind as K;
    let root = doc.parsed().syntax();
    let node = root.descendants().find(|node| {
        node.kind() == K::IdentifierValue
            && usize::from(node.text_range().start()) < offset
            && offset <= usize::from(node.text_range().end())
    })?;
    if !node.ancestors().any(|n| n.kind() == K::Value) {
        return None;
    }
    let start = usize::from(node.text_range().start());
    let prefix = doc.text().get(start..offset)?;
    (!prefix.starts_with("--") && !doc.text().get(..start)?.ends_with('.'))
        .then(|| prefix.to_owned())
}

fn extend_style_completion_with_visible_sass_symbols(
    completion: &mut OmenaQueryCompletionAtPositionV0,
    visible_symbols: &BTreeSet<diagnostics::SassSymbolKey>,
) {
    let mut emitted_labels = completion
        .items
        .iter()
        .map(|item| item.label.clone())
        .collect::<BTreeSet<_>>();
    let mut sass_items = visible_symbols
        .iter()
        .filter_map(|key| {
            style_sass_symbol_completion_item(
                completion.context_kind,
                completion.prefix.as_deref(),
                key,
            )
        })
        .filter(|item| emitted_labels.insert(item.label.clone()))
        .collect::<Vec<_>>();
    sass_items.sort_by_key(|item| (item.sort_text.clone(), item.label.clone()));
    if !sass_items.is_empty()
        && !completion
            .ready_surfaces
            .contains(&"crossFileSassSymbolCompletion")
    {
        completion
            .ready_surfaces
            .push("crossFileSassSymbolCompletion");
    }
    completion.items.extend(sass_items);
    completion
        .items
        .sort_by_key(|item| (item.sort_text.clone(), item.label.clone()));
    completion.item_count = completion.items.len();
}

fn style_sass_symbol_completion_item(
    context_kind: &str,
    prefix: Option<&str>,
    key: &diagnostics::SassSymbolKey,
) -> Option<OmenaQueryCompletionItemV0> {
    let (symbol_kind, namespace, name) = key;
    if !sass_completion_context_allows_symbol(context_kind, symbol_kind, namespace.as_deref()) {
        return None;
    }
    let mut label = render_sass_completion_label(symbol_kind, namespace.as_deref(), name.as_str())?;
    if let Some(prefix) = prefix {
        let (member, typed) = if let Some(ns) = namespace.as_deref() {
            let (typed_ns, typed) = prefix.split_once('.')?;
            if ns != typed_ns {
                return None;
            }
            (label.split_once('.')?.1, typed)
        } else {
            (label.as_str(), prefix)
        };
        if !omena_semantic::fold_sass_symbol_name(member)
            .starts_with(&omena_semantic::fold_sass_symbol_name(typed))
        {
            return None;
        }
        if !label.starts_with(prefix)
            && let Some(suffix) = label.get(prefix.len()..)
        {
            label = format!("{prefix}{suffix}");
        }
    }
    let (detail, item_kind) = match *symbol_kind {
        "variable" => ("Sass variable", "sassVariable"),
        "mixin" => ("Sass mixin", "sassMixin"),
        "function" => ("Sass function", "sassFunction"),
        _ => ("Sass symbol", "sassSymbol"),
    };
    Some(OmenaQueryCompletionItemV0 {
        label: label.clone(),
        insert_text: label.clone(),
        sort_text: format!("30-{}-{label}", *symbol_kind),
        detail,
        documentation: None,
        item_kind,
        ranking_source: "visibleSassModuleGraph",
        source: "omenaQueryVisibleSassSymbols",
    })
}

fn sass_completion_context_allows_symbol(
    context_kind: &str,
    symbol_kind: &str,
    namespace: Option<&str>,
) -> bool {
    match context_kind {
        "sassVariableReference" => symbol_kind == "variable",
        "sassMixinReference" => symbol_kind == "mixin",
        "sassMemberReference" => {
            namespace.is_some() && matches!(symbol_kind, "variable" | "function")
        }
        "sassFunctionReference" => namespace.is_none() && symbol_kind == "function",
        _ => false,
    }
}

fn render_sass_completion_label(
    symbol_kind: &str,
    namespace: Option<&str>,
    name: &str,
) -> Option<String> {
    let symbol_name = match symbol_kind {
        "variable" => format!("${name}"),
        "mixin" | "function" | "symbol" => name.to_string(),
        _ => return None,
    };
    Some(match namespace {
        Some(namespace) => format!("{namespace}.{symbol_name}"),
        None => symbol_name,
    })
}

fn style_completion_documentation(
    source: &str,
    context_kind: &str,
    candidate: &OmenaQueryStyleHoverCandidateV0,
) -> Option<String> {
    if context_kind != "styleDocument" || candidate.kind != "selector" {
        return None;
    }
    let mut candidate_name = String::new();
    let _ = omena_syntax::ident::render_authored(&candidate.name, &mut candidate_name);

    summarize_omena_query_style_completion_candidate_documentation(
        source,
        candidate.kind,
        candidate_name.as_str(),
        candidate.range.start,
    )
}

pub fn summarize_omena_query_style_completion_candidate_documentation(
    source: &str,
    candidate_kind: &str,
    candidate_name: &str,
    candidate_position: ParserPositionV0,
) -> Option<String> {
    if candidate_kind != "selector" {
        return None;
    }
    let render_parts = summarize_omena_query_style_hover_render_parts(
        source,
        candidate_kind,
        candidate_name,
        candidate_position,
    );
    render_property_value_narrowings_markdown(&render_parts.property_value_narrowings)
}

#[allow(clippy::too_many_arguments)]
pub fn summarize_omena_query_style_completion_candidate_documentation_for_workspace_file(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    candidate_kind: &str,
    candidate_name: &str,
    candidate_position: ParserPositionV0,
) -> Option<String> {
    if candidate_kind != "selector" {
        return None;
    }
    let render_parts = summarize_omena_query_style_hover_render_parts_for_workspace_file(
        target_style_path,
        style_sources,
        package_manifests,
        resolution_inputs,
        candidate_kind,
        candidate_name,
        candidate_position,
    )?;
    render_property_value_narrowings_markdown(&render_parts.property_value_narrowings)
}

/// Substrate-backed variant of
/// `summarize_omena_query_style_completion_candidate_documentation_for_workspace_file`
/// (rfcs#63 E-ii): the per-candidate documentation reuses the precollected narrowing
/// substrate instead of re-collecting the whole corpus per completion item.
pub fn summarize_omena_query_style_completion_candidate_documentation_for_workspace_file_with_substrate(
    target_style_path: &str,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    substrate: &OmenaQueryStyleCascadeNarrowingSubstrateV0,
    candidate_kind: &str,
    candidate_name: &str,
    candidate_position: ParserPositionV0,
) -> Option<String> {
    if candidate_kind != "selector" {
        return None;
    }
    let render_parts =
        summarize_omena_query_style_hover_render_parts_for_workspace_file_with_substrate(
            target_style_path,
            style_sources,
            substrate,
            candidate_kind,
            candidate_name,
            candidate_position,
        )?;
    render_property_value_narrowings_markdown(&render_parts.property_value_narrowings)
}

fn render_property_value_narrowings_markdown(
    narrowings: &[AbstractPropertyValueNarrowingV0],
) -> Option<String> {
    if narrowings.is_empty() {
        return None;
    }

    let lines = narrowings
        .iter()
        .take(6)
        .map(|narrowing| {
            let mut line = String::from("- `");
            let _ = omena_syntax::ident::render_authored(&narrowing.property_name, &mut line);
            line.push_str("`: ");
            line.push_str(render_property_value_narrowing_value(narrowing).as_str());
            line.push_str(render_property_value_narrowing_context(narrowing).as_str());
            line
        })
        .collect::<Vec<_>>()
        .join("\n");
    Some(format!("Cascade narrowed values:\n{lines}"))
}

fn render_property_value_narrowing_value(narrowing: &AbstractPropertyValueNarrowingV0) -> String {
    if let Some(display_value) = narrowing.display_value.as_deref() {
        return format!("`{display_value}`");
    }
    if !narrowing.display_values.is_empty() {
        return narrowing
            .display_values
            .iter()
            .map(|value| format!("`{value}`"))
            .collect::<Vec<_>>()
            .join(" | ");
    }
    render_abstract_property_value(&narrowing.value)
}

fn render_abstract_property_value(value: &AbstractPropertyValueV0) -> String {
    match value {
        AbstractPropertyValueV0::Bottom { .. } => "`<bottom>`".to_string(),
        AbstractPropertyValueV0::Exact { value, .. } => format!("`{value}`"),
        AbstractPropertyValueV0::FiniteSet { values, .. } => values
            .iter()
            .map(|value| format!("`{value}`"))
            .collect::<Vec<_>>()
            .join(" | "),
        AbstractPropertyValueV0::CustomPropertyReference {
            custom_property_name,
            ..
        } => {
            let mut rendered = String::from("`var(");
            let _ = omena_syntax::ident::render_authored(custom_property_name, &mut rendered);
            rendered.push_str(")`");
            rendered
        }
        AbstractPropertyValueV0::Top { .. } => "`<top>`".to_string(),
    }
}

fn render_property_value_narrowing_context(narrowing: &AbstractPropertyValueNarrowingV0) -> String {
    let mut context = Vec::new();
    if !narrowing.requested_condition_context.is_empty() {
        context.push(narrowing.requested_condition_context.join(" / "));
    }
    if let Some(layer_name) = narrowing.requested_layer_name.as_deref() {
        context.push(format!("@layer {layer_name}"));
    } else if narrowing.requested_layer_scope == "exactLayer" {
        context.push("unlayered".to_string());
    }

    if context.is_empty() {
        String::new()
    } else {
        format!(" ({})", context.join(", "))
    }
}

fn source_completion_ranking(
    candidate: &OmenaQueryCompletionCandidateV0,
    target_style_uri: Option<&str>,
    value_prefix: Option<&str>,
    preferred_by_value_domain: bool,
) -> (String, &'static str) {
    if preferred_by_value_domain {
        return (
            format!("00-00-{}", candidate.name),
            "valueDomainSelectorProjection",
        );
    }

    let target_rank =
        usize::from(target_style_uri.is_none_or(|target| candidate.file_uri != target));
    let prefix_rank = usize::from(value_prefix.is_none());
    (
        format!("10-{target_rank:02}-{prefix_rank:02}-{}", candidate.name),
        if target_style_uri.is_some() || value_prefix.is_some() {
            "targetAndPrefixNarrowing"
        } else {
            "label"
        },
    )
}

fn completion_position_order_key(position: ParserPositionV0) -> usize {
    position
        .line
        .saturating_mul(1_000_000)
        .saturating_add(position.character)
}

pub fn summarize_omena_query_style_completion_for_workspace_file(
    target_style_path: &str,
    style_source: &str,
    position: ParserPositionV0,
) -> OmenaQueryCompletionAtPositionV0 {
    let candidates = summarize_omena_query_style_hover_candidates(target_style_path, style_source)
        .map(|summary| summary.candidates)
        .unwrap_or_default();
    summarize_omena_query_style_completion_at_position(
        target_style_path,
        style_source,
        position,
        candidates.as_slice(),
    )
}

pub fn summarize_omena_query_source_completion_for_workspace_file(
    source_path: &str,
    position: ParserPositionV0,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    target_style_uri: Option<&str>,
    value_prefix: Option<&str>,
    preferred_selector_names: &[String],
) -> OmenaQueryCompletionAtPositionV0 {
    let resolution_inputs = OmenaQueryStyleResolutionInputsV0::default();
    let candidates =
        collect_omena_query_completion_candidates(style_sources, &[], &resolution_inputs);
    summarize_omena_query_source_completion_at_position(
        source_path,
        position,
        candidates.as_slice(),
        target_style_uri,
        value_prefix,
        preferred_selector_names,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn summarize_omena_query_source_completion_for_workspace_file_with_resolution_inputs(
    source_path: &str,
    position: ParserPositionV0,
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
    target_style_uri: Option<&str>,
    value_prefix: Option<&str>,
    preferred_selector_names: &[String],
) -> OmenaQueryCompletionAtPositionV0 {
    let candidates = collect_omena_query_completion_candidates(
        style_sources,
        package_manifests,
        resolution_inputs,
    );
    summarize_omena_query_source_completion_at_position(
        source_path,
        position,
        candidates.as_slice(),
        target_style_uri,
        value_prefix,
        preferred_selector_names,
    )
}

fn collect_omena_query_completion_candidates(
    style_sources: &[OmenaQueryStyleSourceInputV0],
    package_manifests: &[OmenaQueryStylePackageManifestV0],
    resolution_inputs: &OmenaQueryStyleResolutionInputsV0,
) -> Vec<OmenaQueryCompletionCandidateV0> {
    let mut candidates = Vec::new();
    for source in style_sources {
        let Some(summary) = summarize_omena_query_style_hover_candidates(
            source.style_path.as_str(),
            source.style_source.as_str(),
        ) else {
            continue;
        };
        candidates.extend(summary.candidates.into_iter().filter_map(|candidate| {
            if candidate.kind != "selector" {
                return None;
            }
            let mut candidate_name = String::new();
            let _ = omena_syntax::ident::render_authored(&candidate.name, &mut candidate_name);
            let documentation =
                summarize_omena_query_style_completion_candidate_documentation_for_workspace_file(
                    source.style_path.as_str(),
                    style_sources,
                    package_manifests,
                    resolution_inputs,
                    candidate.kind,
                    candidate_name.as_str(),
                    candidate.range.start,
                )
                .or_else(|| {
                    summarize_omena_query_style_completion_candidate_documentation(
                        source.style_source.as_str(),
                        candidate.kind,
                        candidate_name.as_str(),
                        candidate.range.start,
                    )
                });
            Some(OmenaQueryCompletionCandidateV0 {
                file_uri: source.style_path.clone(),
                name: candidate_name,
                kind: "selector",
                range: candidate.range,
                source: "omenaQueryStyleHoverCandidates",
                documentation,
            })
        }));
    }
    candidates.sort_by_key(|candidate| {
        (
            candidate.file_uri.clone(),
            candidate.range.start.line,
            candidate.range.start.character,
            candidate.name.clone(),
        )
    });
    candidates.dedup_by(|left, right| {
        left.file_uri == right.file_uri && left.name == right.name && left.range == right.range
    });
    candidates
}
