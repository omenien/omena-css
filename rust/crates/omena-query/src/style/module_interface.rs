use super::OmenaQueryStyleFactEntry;
use crate::sdk_workflow_contract_idl_generated::{
    OmenaBundlerHostBindingV0 as Binding, OmenaBundlerHostDeclarationSpanV0 as DeclarationSpan,
    OmenaBundlerHostDiagnosticSourceAnchorV0 as Origin, OmenaBundlerHostExportKindV0 as Kind,
};
use crate::{
    OmenaCrossFileSummaryViewReportV0, OmenaQueryCssModulesExportUsageReportV0,
    OmenaQueryModuleIdV0,
};
use omena_syntax::ident::{CanonicalClassKeyV0, ClassNameV0};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type EmittedClassNameIndexV0 = BTreeMap<(String, String), String>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModulesInterfaceBundleV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub module_count: usize,
    pub class_export_count: usize,
    pub icss_export_count: usize,
    pub modules: Vec<OmenaQueryCssModuleInterfaceV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleInterfaceV0 {
    #[serde(serialize_with = "OmenaQueryModuleIdV0::serialize_path")]
    pub module_id: OmenaQueryModuleIdV0,
    pub style_path: String,
    pub class_exports: Vec<OmenaQueryCssModuleClassExportV0>,
    pub icss_exports: Vec<OmenaQueryCssModuleIcssExportV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleClassReferenceV0 {
    /// An unscoped token is still attributed to its declaring module.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global: Option<bool>,
    #[serde(serialize_with = "OmenaQueryModuleIdV0::serialize_path")]
    pub module_id: OmenaQueryModuleIdV0,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleExportSourceSpanV0 {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleClassExportV0 {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_export: Option<String>,
    pub resolved_classes: Vec<OmenaQueryCssModuleClassReferenceV0>,
    pub emitted_classes: Vec<String>,
    pub source_spans: Vec<OmenaQueryCssModuleExportSourceSpanV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleIcssExportV0 {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_export: Option<String>,
    pub source_spans: Vec<OmenaQueryCssModuleExportSourceSpanV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModulesInterfaceSummaryViewV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub module_count: usize,
    pub export_count: usize,
    pub icss_export_count: usize,
    pub unused_export_count: usize,
    pub skipped_export_count: usize,
    pub cross_file_summary_ready: bool,
    pub interface_summary_ready: bool,
}

type ClassRef = OmenaQueryCssModuleClassReferenceV0;
type ClassKey = (OmenaQueryModuleIdV0, CanonicalClassKeyV0);

/// Resolve direct dependencies in the current project once per specifier.
/// The ordered traversal supplies the composition closure for requested
/// exports only. Import occurrences remain the emission owner's responsibility.
#[derive(Default)]
pub(super) struct CompositionOrder {
    members: BTreeMap<String, OmenaQueryModuleIdV0>,
    uncertain_paths: BTreeSet<String>,
    selected: BTreeMap<(String, String), Option<String>>,
    targets: BTreeMap<ClassKey, Vec<ClassRef>>,
    failures: BTreeMap<OmenaQueryModuleIdV0, String>,
}

/// Edges must account for every original occurrence, including repeated
/// declarations with the same target. The parser keeps unresolved syntax
/// even when it cannot attach an edge to a local binding.
pub(super) fn composition_occurrences_bound(facts: &omena_parser::ParsedStyleFacts) -> bool {
    use omena_parser::ParsedCssModuleComposesFactKind as ComposesKind;
    if facts.css_module_composes.is_empty() {
        return true;
    }
    let mut coverage = BTreeMap::<_, Vec<_>>::new();
    for edge in &facts.css_module_composes_edges {
        if edge.owner_selector_names.is_empty() {
            return false;
        }
        for name in &edge.target_names {
            coverage
                .entry((ComposesKind::Target, name.as_str()))
                .or_default()
                .push((edge.range.start(), edge.range.end()))
        }
        if let Some(source) = &edge.import_source {
            coverage
                .entry((ComposesKind::ImportSource, source.as_str()))
                .or_default()
                .push((edge.range.start(), edge.range.end()))
        }
    }
    // Mixed global() and local lists can have nested ranges.
    for ranges in coverage.values_mut() {
        ranges.sort_unstable();
        let mut furthest = Default::default();
        for (_, end) in ranges {
            furthest = std::cmp::max(furthest, *end);
            *end = furthest;
        }
    }
    facts.css_module_composes.iter().all(|fact| {
        coverage
            .get(&(fact.kind, fact.name.as_str()))
            .is_some_and(|ranges| {
                let end = ranges.partition_point(|r| r.0 <= fact.range.start());
                end > 0 && ranges[end - 1].1 >= fact.range.end()
            })
    })
}

impl CompositionOrder {
    pub(super) fn new(
        projections: &[&OmenaQueryStyleFactEntry],
        manifests: &[super::OmenaQueryStylePackageManifestV0],
        resolve: impl Fn(&str, &str) -> Option<String>,
    ) -> Self {
        Self::new_observing(projections, manifests, resolve, None)
    }
    pub(super) fn new_observing(
        projections: &[&OmenaQueryStyleFactEntry],
        manifests: &[super::OmenaQueryStylePackageManifestV0],
        mut resolve: impl FnMut(&str, &str) -> Option<String>,
        mut capture: Option<&mut super::usage_proof::Capture>,
    ) -> Self {
        let mut graph = Self::default();
        let manifests = super::semantic_package_manifests_for_query(manifests);
        let mut canonical = BTreeMap::new();
        for entry in projections {
            let path = &entry.style_path;
            let Some(module) = entry.module_id.as_ref().and_then(|id| {
                omena_resolver::SnapshotModuleV0::from_admitted(id)
                    .resolve(&manifests)
                    .ok()
            }) else {
                graph.uncertain_paths.insert(path.clone());
                continue;
            };
            if let Some(previous) = canonical.insert(module.as_str().to_owned(), path.as_str()) {
                graph.uncertain_paths.insert(previous.to_owned());
                graph.uncertain_paths.insert(path.clone());
                graph.failures.insert(
                    module.clone(),
                    format!("Ambiguous composition module {}", module.as_str()),
                );
            }
            graph.members.insert(path.clone(), module);
        }
        let module_ids = &graph.members;
        let mut resolutions = BTreeMap::new();
        let mut declared = BTreeMap::new();
        for p in projections {
            let Some(module) = module_ids.get(&p.style_path).cloned() else {
                graph.uncertain_paths.insert(p.style_path.clone());
                continue;
            };
            for name in &p.facts.class_selector_names {
                declared
                    .entry((module.clone(), super::canonical_class_key(name)))
                    .or_insert_with(BTreeSet::new)
                    .insert(name.as_str());
            }
        }
        for p in projections {
            let Some(module) = module_ids.get(&p.style_path).cloned() else {
                continue;
            };
            if !p.compositions_complete {
                graph.failures.insert(
                    module.clone(),
                    format!("Unbound composition in {}", p.style_path),
                );
                for source in &p.facts.css_module_composes_import_sources {
                    if let Some(path) = resolutions
                        .entry((p.style_path.as_str(), source.as_str()))
                        .or_insert_with(|| resolve(&p.style_path, source))
                    {
                        graph.uncertain_paths.insert(path.clone());
                    }
                }
            }
            for (ordinal, edge) in p.facts.css_module_composes_edges.iter().enumerate() {
                if edge.owner_selector_names.is_empty()
                    || edge.target_names.is_empty()
                    || edge.owner_selector_names.iter().any(|owner| {
                        !declared.contains_key(&(module.clone(), super::canonical_class_key(owner)))
                    })
                {
                    graph.failures.insert(
                        module.clone(),
                        format!("Missing composition binding in {}", p.style_path),
                    );
                    continue;
                }
                let global = edge.kind == "global";
                let target = if edge.kind == "external" {
                    let source = edge.import_source.as_deref().unwrap_or_default();
                    let Some(target) = resolutions
                        .entry((p.style_path.as_str(), source))
                        .or_insert_with(|| resolve(&p.style_path, source))
                        .as_deref()
                    else {
                        graph.failures.insert(
                            module.clone(),
                            format!("{} cannot resolve composed module {source:?}", p.style_path),
                        );
                        continue;
                    };
                    let Some(id) = module_ids
                        .get(target)
                        .or_else(|| {
                            canonical
                                .get(&omena_parser::canonicalize_module_id_str_v0(target))
                                .and_then(|path| module_ids.get(*path))
                        })
                        .filter(|id| !graph.uncertain_paths.contains(id.source_path()))
                        .cloned()
                    else {
                        graph.failures.insert(
                            module.clone(),
                            format!("Invalid composition target in {}", p.style_path),
                        );
                        continue;
                    };
                    id
                } else {
                    module.clone()
                };
                for name in &edge.target_names {
                    let key = super::canonical_class_key(name);
                    let spelling = if global {
                        name.as_str()
                    } else if let Some(names) = declared.get(&(target.clone(), key)) {
                        if names.contains(name.as_str()) {
                            name.as_str()
                        } else if names.len() == 1 {
                            names.first().copied().unwrap_or_default()
                        } else {
                            graph.failures.insert(
                                module.clone(),
                                format!("Ambiguous composed class {name:?} in {}", target.as_str()),
                            );
                            continue;
                        }
                    } else {
                        graph.failures.insert(
                            module.clone(),
                            format!("Missing composed class {name:?} in {}", target.as_str()),
                        );
                        continue;
                    };
                    for owner in &edge.owner_selector_names {
                        if !global && let Some(trace) = capture.as_deref_mut() {
                            trace.compose(p, ordinal, (&module, owner), (&target, spelling));
                        }
                        graph
                            .targets
                            .entry((module.clone(), super::canonical_class_key(owner)))
                            .or_default()
                            .push(ClassRef {
                                module_id: target.clone(),
                                name: spelling.to_string(),
                                global: global.then_some(true),
                            });
                    }
                }
            }
        }
        graph.selected = resolutions
            .into_iter()
            .map(|((from, spec), path)| ((from.to_owned(), spec.to_owned()), path))
            .collect();
        graph
    }

    /// Forget occurrence order only after module resolution and target
    /// spelling selection. Diagnostics and pruning must follow the exact
    /// edges that produce the runtime token sequence.
    pub(super) fn into_usage(
        self,
        snapshot_id: u64,
        entries: &[OmenaQueryStyleFactEntry],
    ) -> super::CompositionUsage {
        let mut graph = omena_semantic::SemanticGraphV0::new(snapshot_id);
        let mut incomplete = self.uncertain_paths;
        let mut paths = BTreeMap::new();
        incomplete.extend(self.failures.into_keys().map(|m| m.as_str().to_owned()));
        for entry in entries {
            let Some(module) = self.members.get(&entry.style_path).cloned() else {
                incomplete.insert(entry.style_path.clone());
                continue;
            };
            if let Some(previous) = paths.insert(module.clone(), entry.style_path.clone()) {
                incomplete.insert(previous);
                incomplete.insert(entry.style_path.clone());
            }
            graph.intern_module(module.clone());
            for raw in &entry.facts.class_selector_names {
                graph.intern_class_symbol(module.clone(), raw);
            }
        }
        for ((module, key), targets) in self.targets {
            let Some(owner) = graph.class_id(&module, &key) else {
                incomplete.insert(module.as_str().to_owned());
                continue;
            };
            for target in targets {
                if target.global == Some(true) {
                    continue;
                }
                let Some(child) =
                    graph.class_id(&target.module_id, &super::canonical_class_key(&target.name))
                else {
                    incomplete.insert(module.as_str().to_owned());
                    incomplete.insert(target.module_id.as_str().to_owned());
                    continue;
                };
                if graph.compose_class(owner, child, &target.name).is_err() {
                    incomplete.insert(module.as_str().to_owned());
                }
            }
        }
        super::CompositionUsage {
            graph,
            paths,
            selected: self.selected,
            incomplete,
        }
    }

    fn expand(&self, owner: ClassRef) -> (Vec<ClassRef>, Option<String>) {
        // Explicit enter/leave frames bound stack usage on long chains. An
        // already-completed diamond is not a back edge on the active path.
        enum Step<'a> {
            Enter(&'a ClassRef),
            Leave(ClassKey),
        }
        let mut pending = vec![Step::Enter(&owner)];
        let mut active = BTreeSet::new();
        let mut complete = BTreeSet::new();
        let mut globals = BTreeSet::new();
        let mut refs = Vec::new();
        let mut failure = None;
        while let Some(step) = pending.pop() {
            let current = match step {
                Step::Enter(current) => current,
                Step::Leave(key) => {
                    active.remove(&key);
                    complete.insert(key);
                    continue;
                }
            };
            let key = canonical_class_reference_key(current);
            if current.global == Some(true) {
                if globals.insert(key.1) {
                    refs.push(current.clone());
                }
                continue;
            }
            if complete.contains(&key) {
                continue;
            }
            if !active.insert(key.clone()) {
                failure.get_or_insert_with(|| {
                    format!(
                        "Composition cycle at {}#{}",
                        current.module_id.as_str(),
                        current.name
                    )
                });
                continue;
            }
            if let Some(error) = self.failures.get(&current.module_id) {
                failure.get_or_insert_with(|| error.clone());
            }
            refs.push(current.clone());
            let targets = self.targets.get(&key);
            pending.push(Step::Leave(key));
            if let Some(targets) = targets {
                pending.extend(targets.iter().rev().map(Step::Enter));
            }
        }
        (refs, failure)
    }
}

pub(super) fn summarize_css_modules_interface_bundle_from_projections(
    projections: &[&OmenaQueryStyleFactEntry],
    manifests: &[super::OmenaQueryStylePackageManifestV0],
    resolve: impl Fn(&str, &str) -> Option<String>,
    emitted_class_names: &EmittedClassNameIndexV0,
    target: Option<&str>,
    values: &super::ModuleValues,
) -> (
    OmenaQueryCssModulesInterfaceBundleV0,
    BTreeMap<String, String>,
) {
    let order = CompositionOrder::new(projections, manifests, resolve);
    let mut failures = BTreeMap::new();
    let modules = projections
        .iter()
        .filter(|entry| target.is_none_or(|path| entry.style_path == path))
        .filter_map(|entry| {
            if !order.members.contains_key(&entry.style_path)
                || order.uncertain_paths.contains(&entry.style_path)
            {
                failures.insert(entry.style_path.clone(), "Invalid module identity".into());
                return None;
            }
            module_interface_from_projection(
                entry,
                Some((&order, &mut failures, values)),
                emitted_class_names,
            )
        })
        .collect::<Vec<_>>();
    let class_export_count = modules
        .iter()
        .map(|module| module.class_exports.len())
        .sum();
    let icss_export_count = modules.iter().map(|module| module.icss_exports.len()).sum();

    (
        OmenaQueryCssModulesInterfaceBundleV0 {
            schema_version: "0",
            product: "omena-query.css-modules-interface-bundle",
            module_count: modules.len(),
            class_export_count,
            icss_export_count,
            modules,
        },
        failures,
    )
}

pub(super) fn module_interface_from_projection(
    projection: &OmenaQueryStyleFactEntry,
    mut runtime: Option<(
        &CompositionOrder,
        &mut BTreeMap<String, String>,
        &super::ModuleValues,
    )>,
    emitted_class_names: &EmittedClassNameIndexV0,
) -> Option<OmenaQueryCssModuleInterfaceV0> {
    let module_id = if let Some((order, ..)) = runtime.as_ref() {
        order.members.get(&projection.style_path)?.clone()
    } else {
        projection.module_id.clone()?
    };
    let class_exports = projection
        .facts
        .class_selector_names
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|name| {
            let owner = ClassRef {
                module_id: module_id.clone(),
                name: name.clone(),
                global: None,
            };
            let resolved_classes = if let Some((order, failures, _)) = runtime.as_mut() {
                let (classes, failure) = order.expand(owner);
                if let Some(error) = failure {
                    failures
                        .entry(projection.style_path.clone())
                        .or_insert(error);
                }
                classes
            } else {
                vec![owner]
            };
            let emitted_classes = resolved_classes
                .iter()
                .filter_map(|class| {
                    if class.global == Some(true) {
                        return Some(ClassNameV0::new(&class.name).decoded().to_string());
                    }
                    emitted_class_names
                        .get(&(class.module_id.as_str().to_string(), class.name.clone()))
                        .cloned()
                })
                .collect();
            OmenaQueryCssModuleClassExportV0 {
                named_export: ecmascript_named_export(&name),
                source_spans: projection
                    .class_export_source_spans
                    .get(name.as_str())
                    .cloned()
                    .unwrap_or_default(),
                name,
                resolved_classes,
                emitted_classes,
            }
        })
        .collect::<Vec<_>>();

    // Declarations depend only on keys and origins. Runtime reads come
    // from the very same table consumed by the transform workspace.
    let table = runtime
        .as_ref()
        .and_then(|(_, _, values)| values.exports.get(&projection.style_path));
    let icss_exports = projection
        .facts
        .icss_export_names
        .iter()
        .chain(projection.facts.css_module_value_definition_names.iter())
        .map(|name| {
            let value = table
                .and_then(|table| table.get(name))
                .or_else(|| projection.icss_export_values.get(name));
            (name.clone(), value.cloned().unwrap_or_default())
        })
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .map(|(name, value)| OmenaQueryCssModuleIcssExportV0 {
            named_export: ecmascript_named_export(&name),
            source_spans: projection
                .icss_export_source_spans
                .get(name.as_str())
                .cloned()
                .unwrap_or_default(),
            name,
            value,
        })
        .collect();

    Some(OmenaQueryCssModuleInterfaceV0 {
        module_id,
        style_path: projection.style_path.clone(),
        class_exports,
        icss_exports,
    })
}

fn canonical_class_reference_key(
    reference: &OmenaQueryCssModuleClassReferenceV0,
) -> (OmenaQueryModuleIdV0, CanonicalClassKeyV0) {
    (
        reference.module_id.clone(),
        ClassNameV0::new(&reference.name).canonical_key(),
    )
}

pub fn render_omena_query_css_module_typescript_declaration(
    module: &OmenaQueryCssModuleInterfaceV0,
) -> String {
    module.declaration_view().text
}

pub(crate) struct DeclarationView {
    pub(crate) text: String,
    pub(crate) bindings: Vec<Binding>,
    pub(crate) spans: Vec<DeclarationSpan>,
}

impl OmenaQueryCssModuleInterfaceV0 {
    /// A declaration and the JS binding policy are views of the same public
    /// surface. Neither consults emitted values, use sites, or transform passes.
    pub(super) fn public_bindings(&self) -> Vec<Binding> {
        let mut entries = BTreeMap::new();
        for export in &self.class_exports {
            if ClassNameV0::new(&export.name)
                .decoded()
                .chars()
                .any(|c| c.is_ascii_whitespace())
            {
                continue;
            }
            entries.insert(
                (Kind::Class, export.name.as_str()),
                (&export.named_export, &export.source_spans),
            );
        }
        for export in &self.icss_exports {
            entries.insert(
                (Kind::Value, export.name.as_str()),
                (&export.named_export, &export.source_spans),
            );
        }
        let mut counts = BTreeMap::new();
        for (_, name) in entries.keys() {
            *counts
                .entry(ClassNameV0::new(*name).canonical_key())
                .or_insert(0usize) += 1;
        }
        entries
            .into_iter()
            .map(|((kind, name), (candidate, origins))| {
                let class = ClassNameV0::new(name);
                let canonical_name = class.decoded().to_string();
                let rejection = if counts[&class.canonical_key()] != 1 {
                    Some("ambiguousName")
                } else if matches!(name, "classExports" | "valueExports") {
                    Some("namespaceBinding")
                } else if ECMASCRIPT_RESERVED_WORDS.contains(&name) {
                    Some("reservedWord")
                } else if candidate.is_none() {
                    Some("unsupportedIdentifier")
                } else {
                    None
                };
                Binding {
                    kind,
                    name: name.to_owned(),
                    canonical_name,
                    named_export: if rejection.is_some() {
                        None
                    } else {
                        candidate.clone()
                    },
                    named_rejection: rejection.map(str::to_owned),
                    origins: origins
                        .iter()
                        .map(|span| Origin {
                            style_path: self.style_path.clone(),
                            kind,
                            start_byte: span.start as u64,
                            end_byte: span.end as u64,
                        })
                        .collect(),
                }
            })
            .collect::<Vec<_>>()
    }

    pub(crate) fn declaration_view(&self) -> DeclarationView {
        let bindings = self.public_bindings();
        let mut text = String::from(
            "// Emitted CSS Modules tokens and ICSS values occupy distinct export namespaces.\n",
        );
        let mut spans = Vec::new();
        let mut named = BTreeMap::new();
        for (kind, namespace) in [(Kind::Class, "classExports"), (Kind::Value, "valueExports")] {
            text.push_str("export declare const ");
            text.push_str(namespace);
            text.push_str(": {\n");
            for (index, binding) in bindings.iter().enumerate().filter(|(_, b)| b.kind == kind) {
                if let Some(name) = &binding.named_export {
                    named.insert(name, index);
                }
                // A TypeScript definition covers its whole identifier. Use a
                // bare property for a legal binding so the complete location
                // maps verbatim. Quotes around non-identifiers are synthetic.
                text.push_str("  readonly ");
                let padding = usize::from(binding.named_export.is_none());
                let start = text.len() + padding;
                if padding == 0 {
                    text.push_str(&binding.name);
                } else {
                    let quoted =
                        serde_json::to_string(&binding.name).unwrap_or_else(|_| "\"\"".to_owned());
                    text.push_str(&quoted);
                }
                spans.push(DeclarationSpan {
                    source: None,
                    binding_index: index as u64,
                    start_byte: start as u64,
                    end_byte: (text.len() - padding) as u64,
                });
                text.push_str(": string;\n");
            }
            text.push_str("};\n");
        }
        text.push_str("export default classExports;\n");
        for (name, index) in named {
            text.push_str("export declare const ");
            let start = text.len();
            text.push_str(name);
            spans.push(DeclarationSpan {
                source: None,
                binding_index: index as u64,
                start_byte: start as u64,
                end_byte: text.len() as u64,
            });
            text.push_str(": string;\n");
        }
        DeclarationView {
            text,
            bindings,
            spans,
        }
    }
}

pub(super) fn ecmascript_named_export(name: &str) -> Option<String> {
    let mut chars = name.chars();
    let first = chars.next()?;
    if !(first == '_' || first == '$' || unicode_id_start::is_id_start(first))
        || !chars.all(|ch| {
            matches!(ch, '$' | '_' | '\u{200C}' | '\u{200D}')
                || unicode_id_start::is_id_continue(ch)
        })
        || ECMASCRIPT_RESERVED_WORDS.contains(&name)
    {
        return None;
    }
    Some(name.to_string())
}

const ECMASCRIPT_RESERVED_WORDS: &[&str] = &[
    "arguments",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

pub fn render_omena_query_css_modules_interface_json(
    bundle: &OmenaQueryCssModulesInterfaceBundleV0,
) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(bundle).map(|mut output| {
        output.push('\n');
        output
    })
}

pub fn summarize_omena_query_css_modules_interface_summary_view(
    cross_file_summary_view: &OmenaCrossFileSummaryViewReportV0,
    bundle: &OmenaQueryCssModulesInterfaceBundleV0,
    usage: &OmenaQueryCssModulesExportUsageReportV0,
) -> OmenaQueryCssModulesInterfaceSummaryViewV0 {
    let export_count_matches = bundle.class_export_count == usage.export_count;
    OmenaQueryCssModulesInterfaceSummaryViewV0 {
        schema_version: "0",
        product: "omena-query.css-modules-interface-summary-view",
        module_count: bundle.module_count,
        export_count: bundle.class_export_count,
        icss_export_count: bundle.icss_export_count,
        unused_export_count: usage.unused_export_count,
        skipped_export_count: usage.skipped_export_count,
        cross_file_summary_ready: cross_file_summary_view.summary_view_ready,
        interface_summary_ready: cross_file_summary_view.summary_view_ready
            && export_count_matches
            && usage.unresolved_import_edge_count == 0
            && usage.skipped_export_count == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OmenaQueryStylePackageManifestV0, OmenaQueryStyleSourceInputV0};

    #[test]
    fn composition_projects_admitted_spelling_and_package_through_usage_and_emission()
    -> Result<(), String> {
        let manifests = [OmenaQueryStylePackageManifestV0 {
            package_json_path: "src/package.json".into(),
            package_json_source: r#"{"name":"theme"}"#.into(),
        }];
        for raw in [
            "./src/base.module.css",
            r"src\base.module.css",
            "src/base.module.css",
        ] {
            let base = super::super::collect_style_entry_with_dialect(
                raw,
                ".base {}",
                omena_parser::StyleDialect::Css,
            );
            let app = super::super::collect_style_entry_with_dialect(
                "src/app.module.css",
                r#".app { composes: base from "./base.module.css"; }"#,
                omena_parser::StyleDialect::Css,
            );
            let entries = [base, app];
            let refs = entries.iter().collect::<Vec<_>>();
            let select = |_: &str, _: &str| Some("src/base.module.css".to_string());
            let order = CompositionOrder::new(&refs, &manifests, select);
            let base_id = order.members.get(raw).ok_or("missing base")?;
            let wire = serde_json::to_value(base_id).map_err(|e| e.to_string())?;
            assert_eq!(wire["packageName"], "theme");
            let root = ClassRef {
                module_id: order.members["src/app.module.css"].clone(),
                name: "app".into(),
                global: None,
            };
            let (emission, error) = order.expand(root);
            assert_eq!(error, None);
            assert_eq!(emission.len(), 2);
            assert_eq!(&emission[1].module_id, base_id);
            let usage = order.into_usage(1, &entries);
            let mut used = BTreeMap::from([(
                "src/app.module.css".into(),
                BTreeSet::from(["app".to_string()]),
            )]);
            usage.propagate(&mut used);
            assert!(used.get(raw).is_some_and(|s| s.contains("base")));
            let extra = super::super::collect_style_entry_with_dialect(
                "src/./base.module.css",
                ".other {}",
                omena_parser::StyleDialect::Css,
            );
            let duplicate = CompositionOrder::new(&[refs[0], refs[1], &extra], &manifests, select);
            assert!(duplicate.uncertain_paths.contains(raw));
            assert!(
                duplicate
                    .failures
                    .contains_key(&duplicate.members["src/app.module.css"])
            );
        }
        Ok(())
    }

    #[test]
    fn css_modules_interface_resolves_composes_and_preserves_icss_values() -> Result<(), String> {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/base.module.css".to_string(),
                style_source: ".base {}".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/middle.module.css".to_string(),
                style_source:
                    ".middle { composes: base from \"./base.module.css\"; }".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/button.module.css".to_string(),
                style_source:
                    ":export { tone: #0af; } .button { composes: middle from \"./middle.module.css\"; }"
                        .to_string(),
            },
        ];

        let bundle = super::super::summarize_omena_query_css_modules_interface_bundle(
            &sources,
            &Vec::<OmenaQueryStylePackageManifestV0>::new(),
        );

        assert_eq!(bundle.module_count, 3);
        let button = bundle
            .modules
            .iter()
            .find(|module| module.style_path.ends_with("button.module.css"))
            .ok_or_else(|| "missing button interface".to_string())?;
        assert_eq!(button.icss_exports[0].name, "tone");
        assert_eq!(button.icss_exports[0].value, "#0af");
        assert_eq!(button.class_exports[0].name, "button");
        assert_eq!(button.class_exports[0].resolved_classes.len(), 3);
        assert!(
            button.class_exports[0]
                .resolved_classes
                .iter()
                .any(|class| {
                    class.module_id.as_str().ends_with("base.module.css") && class.name == "base"
                })
        );
        assert!(
            button.class_exports[0]
                .resolved_classes
                .iter()
                .any(|class| {
                    class.module_id.as_str().ends_with("middle.module.css")
                        && class.name == "middle"
                })
        );
        let declaration = render_omena_query_css_module_typescript_declaration(button);
        assert!(declaration.contains("readonly button: string;"));
        assert!(declaration.contains("readonly tone: string;"));
        Ok(())
    }

    #[test]
    fn css_modules_interface_collapses_decode_equivalent_composes_in_owner_first_order() {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/base.module.css".to_string(),
                style_source: r".a\62 c {} .abc {}".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/button.module.css".to_string(),
                style_source: r#".button { composes: a\62 c abc from "./base.module.css"; }"#
                    .to_string(),
            },
        ];

        let bundle = super::super::summarize_omena_query_css_modules_interface_bundle(
            sources.as_slice(),
            &[],
        );
        let button = bundle
            .modules
            .iter()
            .find(|module| module.style_path.ends_with("button.module.css"))
            .and_then(|module| module.class_exports.first());

        assert!(button.is_some());
        if let Some(button) = button {
            assert_eq!(button.resolved_classes.len(), 2);
            assert_eq!(button.resolved_classes[0].name, "button");
            assert_eq!(
                ClassNameV0::new(&button.resolved_classes[1].name)
                    .canonical_key()
                    .as_str(),
                "abc"
            );
        }
    }

    #[test]
    fn css_modules_interface_declaration_and_json_are_byte_deterministic() -> Result<(), String> {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/zeta.module.css".to_string(),
                style_source: ".zeta {} .alpha {} :export { tone: rgb(1, 2, 3); }".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/alpha.module.css".to_string(),
                style_source: ".root {}".to_string(),
            },
        ];
        let mut reversed_sources = sources.clone();
        reversed_sources.reverse();
        let bundle =
            super::super::summarize_omena_query_css_modules_interface_bundle(&sources, &[]);
        let reversed_bundle = super::super::summarize_omena_query_css_modules_interface_bundle(
            &reversed_sources,
            &[],
        );

        let first_declaration =
            render_omena_query_css_module_typescript_declaration(&bundle.modules[1]);
        let second_declaration =
            render_omena_query_css_module_typescript_declaration(&reversed_bundle.modules[1]);
        assert_eq!(first_declaration, second_declaration);
        assert!(first_declaration.starts_with(
            "// Emitted CSS Modules tokens and ICSS values occupy distinct export namespaces.\n"
        ));
        assert!(first_declaration.contains("export declare const classExports:"));
        assert!(first_declaration.contains("export declare const valueExports:"));
        assert!(first_declaration.contains("export default classExports;"));
        assert!(first_declaration.contains("export declare const alpha: string;"));
        let mut token_changed_module = bundle.modules[1].clone();
        for export in &mut token_changed_module.class_exports {
            export.emitted_classes = vec!["opaque-token-change".to_string()];
        }
        assert_eq!(
            first_declaration,
            render_omena_query_css_module_typescript_declaration(&token_changed_module),
            "the declaration header and public keys must not depend on opaque emitted tokens"
        );
        let alpha_offset = first_declaration
            .find("alpha")
            .ok_or_else(|| "missing alpha declaration".to_string())?;
        let zeta_offset = first_declaration
            .find("zeta")
            .ok_or_else(|| "missing zeta declaration".to_string())?;
        assert!(alpha_offset < zeta_offset);

        let first_json = render_omena_query_css_modules_interface_json(&bundle)
            .map_err(|error| error.to_string())?;
        let second_json = render_omena_query_css_modules_interface_json(&reversed_bundle)
            .map_err(|error| error.to_string())?;
        assert_eq!(first_json, second_json);
        Ok(())
    }

    #[test]
    fn css_modules_interface_summary_is_a_view_over_existing_outputs() {
        let sources = vec![OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/card.module.css".to_string(),
            style_source: ".used {} .ghost {}".to_string(),
        }];
        let source_documents = vec![crate::OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/card.tsx".to_string(),
            source_source: r#"import styles from "./card.module.css";
export const Card = () => <div className={styles.used} />;"#
                .to_string(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        }];
        let bundle =
            super::super::summarize_omena_query_css_modules_interface_bundle(&sources, &[]);
        let usage = crate::summarize_omena_query_css_modules_export_usage(
            &sources,
            &source_documents,
            &[],
            None,
        );
        let summary = crate::summarize_omena_query_workspace_cross_file_summary(
            &sources,
            &source_documents,
            &[],
        );
        let cross_file_view = crate::summarize_cross_file_summary_view_v0(&summary);

        let view = summarize_omena_query_css_modules_interface_summary_view(
            &cross_file_view,
            &bundle,
            &usage,
        );

        assert_eq!(view.module_count, bundle.module_count);
        assert_eq!(view.export_count, bundle.class_export_count);
        assert_eq!(view.unused_export_count, usage.unused_export_count);
        assert!(view.interface_summary_ready);
    }
}
