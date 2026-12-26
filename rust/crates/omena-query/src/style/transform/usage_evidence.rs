//! Admission for destructive class transforms. A semantic projection is useful
//! even with partial inputs. Only a bijection between declarations, observations
//! and projections *on the parsed module surface* can authorize pruning.
use super::*;
use crate::types::{AdmittedStyleInputs, normalize_omena_query_style_path};
use omena_query_core::OmenaQueryExpressionDomainSelectorProjectionV0;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(super) fn checked_class_surface(doc: &ResidentStyleV0) -> Option<BTreeSet<String>> {
    use crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostExportKindV0 as Kind;
    if doc.syntax_error_count() != 0 {
        return None;
    }
    let entry = doc.entry();
    if !entry.compositions_complete {
        return None;
    }
    let bindings = doc.declaration()?.public_bindings();
    let classes = bindings
        .into_iter()
        .filter(|b| b.kind == Kind::Class)
        .map(|b| b.name)
        .collect::<BTreeSet<_>>();
    // Never infer a deletable class from an unexported global, ICSS value,
    // ambiguous escape or a lost parser entry.
    if entry
        .facts
        .class_selector_names
        .iter()
        .any(|key| !classes.contains(key))
        || classes
            .iter()
            .any(|name| name.contains('\\') || name.chars().any(char::is_whitespace))
    {
        return None;
    }
    Some(classes)
}

pub(super) fn admit(
    input: &EngineInputV2,
    known: &[String],
    documents: &[Arc<ResidentStyleV0>],
    projections: &OmenaQueryExpressionDomainSelectorProjectionV0,
    precision: &BTreeMap<(&str, &str), AnalysisPrecisionV1>,
    selected: &BTreeMap<(String, String), Option<String>>,
) -> Option<AdmittedStyleInputs> {
    if input.version != "2"
        || !input.untransformed_bindings()
        || input.styles.len() != documents.len()
        || known.len() != documents.len()
        || input.type_facts.is_empty()
        || input.type_facts.len() != projections.projections.len()
        || precision.len() != input.type_facts.len()
    {
        return None;
    }
    let index = input.expression_index();
    if index.unresolved_count() != 0 {
        return None;
    }
    let mut evidence = AdmittedStyleInputs::default();
    if let Some(workspace) = &input.workspace {
        let root = evidence.owner(&workspace.root)?;
        if !(root.starts_with('/') || root.as_bytes().get(1..3) == Some(b":/")) {
            return None;
        }
        evidence.root = Some(root);
    }
    let mut surfaces = BTreeMap::new();
    for (style, doc) in input.styles.iter().zip(documents) {
        let path = &style.file_path;
        let owner = evidence.owner(path)?;
        if let Some(hint) = &style.document.file_path
            && evidence.owner(hint)? != owner
        {
            return None;
        }
        let keys = checked_class_surface(doc)?;
        // A class observation says nothing about the JS consumers of an
        // explicitly exported ICSS value. Keep it and its CSS dependencies.
        evidence
            .public_values
            .extend(doc.entry().facts.icss_export_names.iter().cloned());
        let mut declared = BTreeSet::new();
        for selector in &style.document.selectors {
            let name = selector.name.strip_prefix('.').unwrap_or(&selector.name);
            if name.is_empty()
                || selector.view_kind != "canonical"
                || selector
                    .canonical_name
                    .as_deref()
                    .is_some_and(|key| key.strip_prefix('.').unwrap_or(key) != name)
                || selector
                    .nested_safety
                    .as_deref()
                    .is_some_and(|s| !matches!(s, "safe" | "flat"))
            {
                return None;
            }
            declared.insert(name.to_owned());
        }
        if declared != keys {
            return None;
        }
        let spelling = normalize_omena_query_style_path(path);
        if evidence
            .inputs
            .insert(owner, (spelling.clone(), style.source.clone()?))
            .is_some()
        {
            return None;
        }
        surfaces.insert(spelling, keys);
    }
    // EngineInput carries no resolver attestation for aliases, extension
    // lookup, or host redirects. Require an exact relative request AND
    // agreement with the edge selected by the runtime resolver.
    for (style, doc) in input.styles.iter().zip(documents) {
        for edge in &doc.entry().facts.css_module_composes_edges {
            if edge.kind != "external" {
                continue;
            }
            let spec = edge.import_source.as_deref()?;
            if !(spec.starts_with("./") || spec.starts_with("../"))
                || spec.contains(['?', '#', '\\', '\0'])
            {
                return None;
            }
            let importer = evidence.owner(&style.file_path)?;
            let expected = if let Some((dir, _)) = importer.rsplit_once('/') {
                normalize_omena_query_style_path(&format!("{dir}/{spec}"))
            } else {
                normalize_omena_query_style_path(spec)
            };
            let (target, _) = evidence.inputs.get(&expected)?;
            if normalize_omena_query_style_path(
                selected
                    .get(&(style.file_path.clone(), spec.to_owned()))?
                    .as_deref()?,
            ) != *target
            {
                return None;
            }
        }
    }
    let mut owners = BTreeMap::new();
    for source in &input.sources {
        let owner = evidence.owner(&source.file_path)?;
        if let Some(hint) = &source.document.file_path
            && evidence.owner(hint)? != owner
        {
            return None;
        }
        if owners
            .insert(owner, &source.file_path)
            .is_some_and(|old| old != &source.file_path)
        {
            return None;
        }
        for expression in &source.document.class_expressions {
            let target = evidence.resolve(&expression.scss_module_path, known)?;
            if expression.range.start > expression.range.end {
                return None;
            }
            if let Some(imports) = source.document.style_imports.as_ref() {
                let binding_id = expression.root_binding_decl_id.as_ref()?;
                let mut bindings = imports
                    .iter()
                    .filter(|binding| &binding.binding_decl_id == binding_id);
                let binding = bindings.next()?;
                if bindings.next().is_some()
                    || evidence.resolve(&binding.resolved.absolute_path, known)? != target
                {
                    return None;
                }
                if let Some(path) = expression.access_path.as_deref()
                    && path.len() > 1
                    && (path.len() != 2 || path[0] != binding.local_name)
                {
                    return None;
                }
            } else if expression
                .access_path
                .as_ref()
                .is_some_and(|path| path.len() > 1)
            {
                return None;
            }
        }
    }
    for projection in &projections.projections {
        let key = (projection.file_path.as_str(), projection.node_id.as_str());
        let (expression, fact) = index.pair(key.0, key.1)?;
        let target = evidence.resolve(&expression.scss_module_path, known)?;
        let [projected] = projection.target_style_paths.as_slice() else {
            return None;
        };
        if evidence.resolve(projected, known)? != target {
            return None;
        }
        let classes = surfaces.get(target)?;
        if !style_path_is_css_module_path(target) {
            evidence
                .shared_classes
                .extend(projection.selector_names.iter().cloned());
        }
        let values = fact.facts.values.as_deref()?;
        if !matches!(fact.facts.kind.as_str(), "exact" | "finiteSet")
            || values.is_empty()
            || (fact.facts.kind == "exact" && values.len() != 1)
            || fact.control_flow_graph.is_some()
        {
            return None;
        }
        match expression.kind.as_str() {
            "styleAccess" | "literal" => {
                let name = expression.class_name.as_deref()?;
                if name.is_empty()
                    || values.len() != 1
                    || values[0] != name
                    || expression
                        .access_path
                        .as_deref()
                        .is_some_and(|path| path.last().map(String::as_str) != Some(name))
                {
                    return None;
                }
            }
            "symbolRef" if expression.class_name.is_none() && expression.access_path.is_none() => {}
            _ => return None,
        }
        // A reduced value can retain more names. Never let refinement erase
        // a binding explicitly observed in a finite domain.
        if values.iter().any(|v| {
            v.is_empty()
                || v.chars().any(char::is_whitespace)
                || (classes.contains(v) && !projection.selector_names.contains(v))
        }) {
            return None;
        }
        if !matches!(projection.value_kind, "exact" | "finiteSet")
            && !matches!(
                omena_query_core::fact_precision_from_precision_axes(precision.get(&key)?),
                FactPrecision::Conservative | FactPrecision::Exact
            )
        {
            return None;
        }
    }
    Some(evidence)
}
