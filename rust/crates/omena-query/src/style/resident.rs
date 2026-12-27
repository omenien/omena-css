//! Demand-driven projections of one exact revision of a style document.
//! Retain immutable facts, not a thread-local parser or a workspace handle.
use super::*;
use std::sync::OnceLock;

// Fact entries can outlive their resident owner. Keep the lazy coordinates
// with the parsed revision, without a back edge to the entry or the session.
#[derive(Debug)]
pub(crate) struct ResidentDocument {
    document: omena_parser::ParsedStyleDocumentV0,
    line_index: OnceLock<OmenaLineIndexV0>,
}

impl std::ops::Deref for ResidentDocument {
    type Target = omena_parser::ParsedStyleDocumentV0;
    fn deref(&self) -> &Self::Target {
        &self.document
    }
}

impl ResidentDocument {
    pub(super) fn line_index(&self) -> &OmenaLineIndexV0 {
        self.line_index
            .get_or_init(|| omena_query_line_index(self.document.text()))
    }
}

#[derive(Debug)]
pub(crate) struct ResidentStyleV0 {
    path: String,
    pub(crate) document: std::panic::AssertUnwindSafe<std::sync::Arc<ResidentDocument>>,
    plan: OnceLock<crate::OmenaBundlerHostInputPlanV0>,
    summary: OnceLock<OmenaQueryStyleDocumentSummaryV0>,
    hover: OnceLock<OmenaQueryStyleHoverCandidatesV0>,
    sass_ranges: OnceLock<std::sync::Arc<OmenaSassBindingRangesV0>>,
    entry: OnceLock<OmenaQueryStyleFactEntry>,
    check: OnceLock<OmenaQueryConsumerCheckSummaryV0>,
}

impl ResidentStyleV0 {
    pub(crate) fn new(path: &str, source: &str, dialect: OmenaParserStyleDialect) -> Self {
        Self {
            path: path.into(),
            document: std::panic::AssertUnwindSafe(std::sync::Arc::new(ResidentDocument {
                document: if transform::style_path_is_css_module_path(path) {
                    omena_parser::ParsedStyleDocumentV0::for_css_module(source, dialect)
                } else {
                    omena_parser::ParsedStyleDocumentV0::new(source, dialect)
                },
                line_index: OnceLock::new(),
            })),
            plan: OnceLock::new(),
            summary: OnceLock::new(),
            hover: OnceLock::new(),
            sass_ranges: OnceLock::new(),
            entry: OnceLock::new(),
            check: OnceLock::new(),
        }
    }

    pub(crate) fn matches(&self, source: &str, dialect: OmenaParserStyleDialect) -> bool {
        self.document.dialect() == dialect && self.document.text() == source
    }
    pub(crate) fn syntax_error_count(&self) -> usize {
        self.document.parsed().errors().len()
    }
    pub(crate) fn len(&self) -> usize {
        self.document.text().len()
    }

    pub(crate) fn summary(&self) -> &OmenaQueryStyleDocumentSummaryV0 {
        self.summary
            .get_or_init(|| parser_facade::document_summary(self.document.facts()))
    }

    pub(crate) fn line_index(&self) -> &OmenaLineIndexV0 {
        self.document.line_index()
    }

    pub(crate) fn hover(&self) -> &OmenaQueryStyleHoverCandidatesV0 {
        self.hover.get_or_init(|| {
            hover_candidates_with_line_index(
                self.document.text(),
                self.document.facts(),
                self.line_index(),
            )
        })
    }

    fn sass_ranges(&self) -> std::sync::Arc<OmenaSassBindingRangesV0> {
        self.sass_ranges
            .get_or_init(|| {
                let facts = self.document.facts();
                let mut result = OmenaSassBindingRangesV0 {
                    sources: sass::sass_module_sources(self.document.text(), facts),
                    dependencies: sass::dependency_sites(
                        self.document.text(),
                        self.document.dialect(),
                        facts,
                        self.document.sass_bindings(),
                        self.line_index(),
                    ),
                    configured_sources: facts
                        .sass_module_edges
                        .iter()
                        .filter(|edge| {
                            edge.is_top_level
                                && edge.configured
                                && edge.kind != omena_parser::ParsedSassModuleEdgeFactKind::Import
                        })
                        .map(|edge| edge.source.clone())
                        .collect(),
                    forwards: facts
                        .sass_module_edges
                        .iter()
                        .filter(|e| {
                            e.is_top_level
                                && e.kind == omena_parser::ParsedSassModuleEdgeFactKind::Forward
                        })
                        .cloned()
                        .collect(),
                    sites: BTreeMap::new(),
                    module_origins: BTreeSet::new(),
                    parameters: BTreeSet::new(),
                    keyword_labels: self.document.sass_bindings().keyword_labels().clone(),
                    literals: BTreeMap::new(),
                    public: BTreeMap::new(),
                    deferred: BTreeSet::new(),
                };
                let bindings = self.document.sass_bindings();
                let symbols = &self.document.facts().sass_symbols;
                let range = |order: usize| {
                    let span = symbols[order].range;
                    parser_range_for_byte_span_with_line_index(
                        self.document.text(),
                        self.line_index(),
                        ParserByteSpanV0 {
                            start: usize::from(span.start()),
                            end: usize::from(span.end()),
                        },
                    )
                };
                let variables = facts
                    .variables
                    .iter()
                    .filter(|fact| {
                        fact.kind == omena_parser::ParsedVariableFactKind::ScssDeclaration
                    })
                    .map(|fact| {
                        (
                            (fact.range.start(), fact.range.end()),
                            fact.value_repr.as_deref(),
                        )
                    })
                    .collect::<BTreeMap<_, _>>();
                for (order, symbol) in symbols.iter().enumerate() {
                    let occurrence = range(order);
                    if bindings.possible_capture_for_read(order) {
                        result.deferred.insert(occurrence);
                    }
                    let declaration = bindings.declaration_for_read(order).unwrap_or(order);
                    let origin = bindings.binding_origin(declaration).map(range);
                    let site = crate::types::SassBindingSite {
                        family: symbol.symbol_kind,
                        spelling: symbol.name.clone(),
                        origin,
                    };
                    let admitted = result
                        .sites
                        .entry(occurrence)
                        .and_modify(|previous| {
                            if previous.as_ref() != Some(&site) {
                                *previous = None;
                            }
                        })
                        .or_insert(Some(site));
                    if admitted.is_none() {
                        result.deferred.insert(occurrence);
                        continue;
                    }
                    let Some(definition) = origin else { continue };
                    if bindings.is_module_declaration(order) {
                        result.module_origins.insert(definition);
                    }
                    if bindings.is_parameter(order) {
                        result.parameters.insert(definition);
                    }
                    if symbol.kind == omena_parser::ParsedSassSymbolFactKind::VariableDeclaration {
                        // The variable token includes the '$', the declaration
                        // name range used by rename deliberately excludes it.
                        let value = u32::from(symbol.range.start())
                            .checked_sub(1)
                            .and_then(|start| variables.get(&(start.into(), symbol.range.end())))
                            .copied()
                            .flatten();
                        result
                            .literals
                            .entry(definition)
                            .and_modify(|existing| *existing = None)
                            .or_insert_with(|| value.map(str::to_owned));
                    }
                    if bindings.is_module_declaration(order)
                        && let Some(name) = canonical_public_sass_member_name(&symbol.name)
                    {
                        result.public.insert((symbol.symbol_kind, name), definition);
                    }
                }
                std::sync::Arc::new(result)
            })
            .clone()
    }

    pub(crate) fn definitions(&self) -> Vec<OmenaQueryStyleSelectorDefinitionV0> {
        selector_definitions_from_hover(&self.path, self.hover())
    }

    pub(crate) fn declaration(&self) -> Option<OmenaQueryCssModuleInterfaceV0> {
        declaration_from_entry(self.entry())
    }

    /// Ordered requests for which a host may supply local input. The
    /// occurrence graph, not this discovery view, owns frequency and order.
    pub(crate) fn stylesheet_imports(&self) -> impl Iterator<Item = &str> {
        self.document
            .facts()
            .sass_module_edges
            .iter()
            .filter(|edge| {
                self.document.dialect() == OmenaParserStyleDialect::Css
                    && edge.is_top_level
                    && edge.kind == omena_parser::ParsedSassModuleEdgeFactKind::Import
            })
            .map(|edge| edge.source.as_str())
            .filter(|name| {
                !name.is_empty()
                    && !name.starts_with(['/', '#'])
                    && !name
                        .split('/')
                        .next()
                        .is_some_and(|part| part.contains(':'))
            })
    }

    pub(crate) fn input_plan(&self) -> &crate::OmenaBundlerHostInputPlanV0 {
        self.plan.get_or_init(|| {
            let facts = self.document.facts();
            let value_imports = facts
                .icss_import_edges
                .iter()
                .map(|edge| (edge.range.start(), edge.import_source.clone()))
                .chain(
                    facts
                        .css_module_value_import_edges
                        .iter()
                        .map(|edge| (edge.range.start(), edge.import_source.clone())),
                )
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .map(|(_, path)| path)
                .collect::<Vec<_>>();
            let (dialect, passes, composition_imports) = if let Some((passes, imports)) =
                self.css_input_plan()
            {
                ("css", passes, imports)
            } else {
                let summary =
                    omena_query_transform_runner::summarize_omena_transform_bundle_from_document(
                        &self.path,
                        &self.document,
                    );
                (
                    summary.dialect,
                    summary.planned_pass_ids,
                    summary
                        .bundle_edges
                        .into_iter()
                        .filter(|edge| {
                            edge.kind == crate::TransformBundleEdgeKind::CssModuleComposesExternal
                        })
                        .filter_map(|edge| edge.import_source)
                        .collect(),
                )
            };

            // Preserve each parser occurrence, including repeated imports. Multiple
            // names in one ICSS clause can share a range and a resolution.
            let mut requests = Vec::new();
            let mut record = |kind: &str, specifier: &str, start: u32, end: u32| {
                requests.push(crate::OmenaBundlerHostDependencyV0 {
                    kind: kind.to_owned(),
                    specifier: specifier.to_owned(),
                    ordinal: 0,
                    start_byte: start.into(),
                    end_byte: end.into(),
                });
            };
            for edge in &facts.css_module_composes_edges {
                if let Some(source) = &edge.import_source {
                    record(
                        "composes",
                        source,
                        edge.range.start().into(),
                        edge.range.end().into(),
                    );
                }
            }
            for edge in &facts.icss_import_edges {
                record(
                    "icss",
                    &edge.import_source,
                    edge.range.start().into(),
                    edge.range.end().into(),
                );
            }
            for edge in &facts.css_module_value_import_edges {
                record(
                    "value",
                    &edge.import_source,
                    edge.range.start().into(),
                    edge.range.end().into(),
                );
            }
            let imports = self
                .stylesheet_imports()
                .collect::<std::collections::BTreeSet<_>>();
            for edge in &facts.sass_module_edges {
                if edge.is_top_level
                    && edge.kind == omena_parser::ParsedSassModuleEdgeFactKind::Import
                    && imports.contains(edge.source.as_str())
                {
                    record(
                        "stylesheet",
                        &edge.source,
                        edge.range.start().into(),
                        edge.range.end().into(),
                    );
                }
            }
            requests.sort_by_key(|r| (r.start_byte, r.end_byte));
            requests.dedup();
            for (ordinal, request) in requests.iter_mut().enumerate() {
                request.ordinal = ordinal as u64;
            }
            crate::OmenaBundlerHostInputPlanV0 {
                requests: Some(requests),
                dialect: dialect.into(),
                planned_pass_ids: passes.into_iter().map(String::from).collect(),
                composition_imports,
                value_imports: Some(value_imports),
                stylesheet_imports: Some(self.stylesheet_imports().map(str::to_string).collect()),
            }
        })
    }

    pub(crate) fn css_input_plan(&self) -> Option<(Vec<&'static str>, Vec<String>)> {
        if self.document.dialect() != OmenaParserStyleDialect::Css {
            return None;
        }
        omena_query_transform_runner::plan_omena_css_input_from_facts(
            &self.path,
            self.document.facts(),
        )
    }

    pub(super) fn entry(&self) -> &OmenaQueryStyleFactEntry {
        self.entry.get_or_init(|| {
            #[cfg(test)]
            style_facts_collect_probe::record();
            let icss = omena_parser::collect_icss_export_values_from_cst(
                self.document.text(),
                self.document.parsed(),
            )
            .into_iter()
            .collect();
            collect_omena_query_style_fact_entry_from_raw(
                &self.path,
                self.document.text(),
                self.document.dialect(),
                self.document.facts().clone(),
                icss,
                if self.document.facts().css_module_value_count == 0 {
                    Vec::new()
                } else {
                    omena_parser::collect_css_module_value_literals_from_cst(
                        self.document.text(),
                        self.document.parsed(),
                    )
                },
                OmenaQueryStyleParserMaterializationV0(std::panic::AssertUnwindSafe(
                    std::sync::Arc::clone(&self.document),
                )),
            )
        })
    }

    pub(crate) fn check(&self) -> &OmenaQueryConsumerCheckSummaryV0 {
        self.check.get_or_init(|| {
            let parsed = self.document.parsed();
            transform::consumer_check_from_facts(
                &self.path,
                parsed.dialect(),
                parsed.token_count(),
                parsed.errors().len(),
                &self.entry().facts,
                self.entry().semantic_runtime_index.as_ref(),
            )
        })
    }
}

impl crate::OmenaWorkspaceEngineV0 {
    /// Read scope-resolved Sass locations from the resident CST. Only hosts
    /// doing Sass navigation need this view. The wire hover shape is unchanged.
    pub fn sass_binding_ranges(
        &self,
        path: &str,
        text: &str,
    ) -> std::sync::Arc<OmenaSassBindingRangesV0> {
        self.document(
            0,
            path,
            crate::workspace_engine::fnv64_source_content(text),
            text,
            omena_parser_dialect_for_style_path(path),
        )
        .sass_ranges()
    }

    /// Borrow only external composition requests from the resident parse.
    /// Hosts own membership and resolution. Reading an edge never loads its target.
    pub fn composition_imports(&self, path: &str, text: &str) -> Vec<String> {
        let doc = self.document(
            0,
            path,
            crate::workspace_engine::fnv64_source_content(text),
            text,
            omena_parser_dialect_for_style_path(path),
        );
        doc.document
            .facts()
            .css_module_composes_edges
            .iter()
            .filter_map(|edge| edge.import_source.clone())
            .collect()
    }

    /// Borrow both document projections from the same parse, computing
    /// hover candidates only if this consumer will actually use the index.
    pub fn with_style_views<R>(
        &self,
        path: &str,
        text: &str,
        include_hover: bool,
        read: impl FnOnce(
            &OmenaQueryStyleDocumentSummaryV0,
            Option<&OmenaQueryStyleHoverCandidatesV0>,
        ) -> R,
    ) -> R {
        let doc = self.document(
            0,
            path,
            crate::workspace_engine::fnv64_source_content(text),
            text,
            omena_parser_dialect_for_style_path(path),
        );
        read(doc.summary(), include_hover.then(|| doc.hover()))
    }
}
