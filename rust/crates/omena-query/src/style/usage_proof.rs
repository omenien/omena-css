//! Capture at the binding / composition owners. This is an optional reader of
//! their decisions. Nothing here is a transform or publication capability.
use super::{CompositionUsage, OmenaQueryStyleFactEntry, canonical_class_key, diagnostics};
use crate::{
    OmenaQuerySourceDocumentInputV0 as Source, OmenaQuerySourceModuleAccessV0 as Access,
    OmenaSdkWorkspaceV0, OmenaWorkspaceSnapshotBindingV0 as Binding,
};
use omena_parser::{ModuleIdV0 as Module, ModuleInstanceKeyV0, ParserByteSpanV0 as Span};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
mod support;

const MAX_FACTS: usize = 256;
const MAX_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
struct Class {
    module: String,
    instance: String,
    key: String,
}
impl Class {
    fn new(module: &Module, name: &str) -> Self {
        // Only the CSS Modules class surface is admitted here. Configured
        // Sass instances need their own bindings before this can cover them.
        Self {
            module: module.as_str().to_owned(),
            instance: ModuleInstanceKeyV0::unconfigured(module.clone())
                .canonical_id()
                .to_owned(),
            key: canonical_class_key(name).as_str().to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
struct Location {
    path: String,
    span: Span,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Definition {
    class: Class,
    public_name: String,
    site: Location,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Lookup {
    importer: String,
    specifier: String,
    candidates: Vec<String>,
    selected: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
struct Site {
    site: Location,
    declaration_id: Option<String>,
    binding_span: Option<Span>,
    key_span: Span,
    specifier: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Premise {
    input: Option<Class>,
    conclusion: Class,
    occurrence: Site,
    multiplicity: u32,
    applied: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Component {
    members: Vec<Class>,
    seeds: Vec<usize>,
    steps: Vec<usize>,
    grounded: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Rule {
    // Each firing needs its occurrence AND (for a composition) its
    // predecessor. Distinct incoming firings are sufficient alternatives.
    any_of: Vec<usize>,
    class: Class,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Scope {
    binding: Binding,
    namespace: &'static str,
    environment: &'static str,
    content_digests: BTreeMap<String, String>,
    source_corpus_complete: bool,
    styles: Vec<String>,
    sources: Vec<String>,
    reads: Vec<Lookup>,
    excluded_type_imports: Vec<Location>,
    gaps: BTreeSet<&'static str>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Trace {
    scope: Scope,
    query: Class,
    public_name: String,
    runtime: &'static str,
    definitions: Vec<Definition>,
    premises: Vec<Premise>,
    rules: Vec<Rule>,
    components: Vec<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    minimum_witness: Option<Vec<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    witness: Option<Vec<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    negative_read: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Usage {
    Used,
    UnusedInScope,
    NoSuchExport,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClassUsageExplanation {
    product: &'static str,
    pub(crate) status: Usage,
    pub(crate) reason: &'static str,
    pub(crate) trace_status: &'static str,
    pub(crate) binding: Option<Binding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trace: Option<Trace>,
}
impl ClassUsageExplanation {
    fn unknown(reason: &'static str) -> Self {
        Self {
            product: "omena-query.class-usage.v1",
            status: Usage::Unknown,
            reason,
            trace_status: "unavailable",
            binding: None,
            trace: None,
        }
    }
    pub(crate) fn available(&self) -> bool {
        self.status != Usage::Unknown
    }
    pub(crate) fn origins(&self) -> impl Iterator<Item = (&str, Span)> {
        self.trace.iter().flat_map(|trace| {
            trace
                .definitions
                .iter()
                .filter(move |d| d.class == trace.query && d.public_name == trace.public_name)
                .map(|d| (d.site.path.as_str(), d.site.span))
        })
    }
}

#[derive(Default)]
struct Inputs {
    roots: Vec<(String, String, Site)>,
    edges: Vec<Premise>,
    active: BTreeSet<(Class, Class)>,
    definitions: Vec<Definition>,
    modules: BTreeMap<String, Module>,
}
pub(super) struct Capture {
    // Query membership and a confirmed direct read are semantic facts, not
    // presentation data. They must survive an exhausted trace budget.
    query: (String, String),
    present: bool,
    direct: bool,
    inputs: Inputs,
    invalid: BTreeMap<String, &'static str>,
    scope: Scope,
    reason: Option<&'static str>,
    limited: bool,
    remaining: usize,
}
impl Capture {
    fn invalidate(&mut self, path: &str, reason: &'static str) {
        self.invalid.entry(path.to_owned()).or_insert(reason);
        self.scope.gaps.insert(reason);
    }
    fn digest(&mut self, path: &str, source: &str) {
        use sha2::{Digest, Sha256};
        use std::fmt::Write;
        let mut hex = String::with_capacity(64);
        for byte in Sha256::digest(source.as_bytes()) {
            let _ = write!(&mut hex, "{byte:02x}");
        }
        if self.admit(path.len() + 64)
            && self
                .scope
                .content_digests
                .insert(path.to_owned(), hex)
                .is_some()
        {
            self.reason.get_or_insert("ambiguousInput");
        }
    }
    fn admit(&mut self, bytes: usize) -> bool {
        if self.limited || bytes > self.remaining {
            self.limited = true;
            return false;
        }
        self.remaining -= bytes;
        true
    }
    fn count(&mut self) -> bool {
        if self.inputs.edges.len()
            + self.inputs.roots.len()
            + self.inputs.definitions.len()
            + self.scope.reads.len()
            + self.scope.excluded_type_imports.len()
            >= MAX_FACTS
        {
            self.limited = true;
        }
        !self.limited
    }
    pub(super) fn revision(&self) -> u64 {
        self.scope.binding.snapshot_id().value
    }
    pub(super) fn resolution(
        &mut self,
        importer: String,
        specifier: String,
        candidates: Vec<String>,
        selected: Option<String>,
    ) {
        if selected.is_none() {
            self.scope.gaps.insert("unresolvedProvider");
        }
        if self.count()
            && self.admit(
                importer.len()
                    + specifier.len()
                    + candidates.iter().map(String::len).sum::<usize>()
                    + selected.as_ref().map_or(0, String::len),
            )
        {
            self.scope.reads.push(Lookup {
                importer,
                specifier,
                candidates,
                selected,
            });
        }
    }
    pub(super) fn access(&mut self, document: &Source, access: &Access, path: &str, key: &str) {
        let specifier = document
            .source_syntax_index
            .as_ref()
            .and_then(|i| i.module_reads.as_ref())
            .and_then(|r| {
                r.occurrences
                    .iter()
                    .flat_map(|o| &o.bindings)
                    .find(|b| b.local.declaration_id == access.declaration_id)
            })
            .map(|b| b.local.specifier.as_str());
        if specifier.is_none() {
            self.invalidate(&document.source_path, "unboundAccess");
            return;
        }
        if !access.reads.is_empty()
            && !self.invalid.contains_key(&document.source_path)
            && self.query.0 == path
            && self.query.1 == key
        {
            self.direct = true;
        }
        for &span in &access.reads {
            if !self.count()
                || !self.admit(
                    document.source_path.len()
                        + path.len()
                        + key.len()
                        + access.declaration_id.len()
                        + specifier.map_or(0, str::len),
                )
            {
                break;
            }
            self.inputs.roots.push((
                path.to_owned(),
                key.to_owned(),
                Site {
                    site: Location {
                        path: document.source_path.clone(),
                        span,
                    },
                    declaration_id: Some(access.declaration_id.clone()),
                    binding_span: Some(access.local_span),
                    key_span: access.key_span,
                    specifier: specifier.map(str::to_owned),
                },
            ));
        }
    }
    pub(super) fn source_site(&mut self, document: &Source, path: &str, key: &str, span: Span) {
        // A utility such as classnames/bind supplies a value site, not a
        // module symbol. Recover the unique runtime declaration from the same
        // admitted request, never from a textual match or another root.
        let Some(reads) = document
            .source_syntax_index
            .as_ref()
            .and_then(|i| i.module_reads.as_deref())
        else {
            self.invalidate(&document.source_path, "unboundAccess");
            return;
        };
        let mut matches = reads
            .occurrences
            .iter()
            .filter(|o| !o.type_only)
            .flat_map(|o| &o.bindings)
            // A named class token is not a table passed to classnames.bind.
            .filter(|b| {
                !b.namespace
                    && matches!(b.remote.as_deref(), None | Some("default" | "classExports"))
            })
            .filter(|b| {
                reads
                    .resources
                    .get(&b.local.specifier)
                    .is_some_and(|r| r.confirmed && r.target.as_deref() == Some(path))
            });
        let Some(binding) = matches.next().filter(|_| matches.next().is_none()) else {
            self.scope.gaps.insert("unboundAccess");
            return;
        };
        if !self.invalid.contains_key(&document.source_path)
            && self.query.0 == path
            && self.query.1 == key
        {
            self.direct = true;
        }
        if self.count()
            && self.admit(
                document.source_path.len()
                    + path.len()
                    + key.len()
                    + binding.local.specifier.len()
                    + binding.local.declaration_id.len(),
            )
        {
            self.inputs.roots.push((
                path.to_owned(),
                key.to_owned(),
                Site {
                    site: Location {
                        path: document.source_path.clone(),
                        span,
                    },
                    declaration_id: Some(binding.local.declaration_id.clone()),
                    binding_span: Some(binding.local_span),
                    key_span: span,
                    specifier: Some(binding.local.specifier.clone()),
                },
            ));
        }
    }
    pub(super) fn compose(
        &mut self,
        entry: &OmenaQueryStyleFactEntry,
        ordinal: usize,
        owner: (&Module, &str),
        target: (&Module, &str),
    ) {
        if !self.count() {
            return;
        }
        let Some(raw) = entry
            .document()
            .facts()
            .css_module_composes_edges
            .get(ordinal)
        else {
            self.reason = Some("unboundComposition");
            return;
        };
        if !self.admit(
            entry.style_path.len()
                + owner.0.as_str().len()
                + target.0.as_str().len()
                + owner.1.len()
                + target.1.len()
                + raw.import_source.as_ref().map_or(0, String::len),
        ) {
            return;
        }
        let span = Span {
            start: u32::from(raw.range.start()) as usize,
            end: u32::from(raw.range.end()) as usize,
        };
        self.inputs.edges.push(Premise {
            input: Some(Class::new(owner.0, owner.1)),
            conclusion: Class::new(target.0, target.1),
            occurrence: Site {
                site: Location {
                    path: entry.style_path.clone(),
                    span,
                },
                declaration_id: None,
                binding_span: None,
                key_span: span,
                specifier: raw.import_source.clone(),
            },
            applied: false,
            multiplicity: 1,
        });
    }
    pub(super) fn activate(&mut self, from: &Module, owner: &str, to: &Module, key: &str) {
        if self.inputs.active.len() >= MAX_FACTS {
            self.limited = true;
        }
        if !self.limited {
            self.inputs
                .active
                .insert((Class::new(from, owner), Class::new(to, key)));
        }
    }
    pub(super) fn bind_modules(
        &mut self,
        composition: &CompositionUsage,
        entries: &[OmenaQueryStyleFactEntry],
    ) {
        if !composition.incomplete.is_empty() {
            self.scope.gaps.insert("incompleteComposition");
        }
        for (module, path) in &composition.paths {
            self.inputs.modules.insert(path.clone(), module.clone());
            self.inputs
                .modules
                .insert(module.as_str().to_owned(), module.clone());
        }
        for entry in entries {
            let Some(module) = self.inputs.modules.get(&entry.style_path).cloned() else {
                self.invalidate(&entry.style_path, "unknownModule");
                continue;
            };
            // The JS projection can filter a syntactically valid class
            // (for example an escape decoding to ASCII whitespace).
            let Some(surface) = super::declaration_from_entry(entry) else {
                self.invalidate(&entry.style_path, "unknownSurface");
                continue;
            };
            for binding in surface.public_bindings() {
                if binding.kind != crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostExportKindV0::Class {continue;}
                let name = &binding.name;
                if binding.origins.is_empty() {
                    self.invalidate(&entry.style_path, "missingOrigin");
                }
                if composition
                    .graph
                    .has_ambiguous_public_spelling(&module, name)
                {
                    self.invalidate(&entry.style_path, "ambiguousBinding");
                }
                if entry.style_path == self.query.0 && name == &self.query.1 {
                    self.present = true;
                }
                for span in binding.origins {
                    if !self.count()
                        || !self
                            .admit(module.as_str().len() + entry.style_path.len() + 2 * name.len())
                    {
                        break;
                    }
                    self.inputs.definitions.push(Definition {
                        class: Class::new(&module, name),
                        public_name: name.clone(),
                        site: Location {
                            path: entry.style_path.clone(),
                            span: Span {
                                start: span.start_byte as usize,
                                end: span.end_byte as usize,
                            },
                        },
                    });
                }
            }
        }
    }
}

fn checked_scope(
    view: &crate::OmenaWorkspaceSnapshotReadViewV0<'_>,
    path: &str,
    name: &str,
) -> Capture {
    let inputs = view.inputs();
    let mut capture = Capture {
        query: (path.to_owned(), name.to_owned()),
        present: false,
        direct: false,
        inputs: Inputs::default(),
        invalid: BTreeMap::new(),
        remaining: MAX_BYTES,
        limited: false,
        reason: None,
        scope: Scope {
            binding: view.binding().clone(),
            namespace: "cssModules.class",
            environment: "unconfiguredCss.allBranches",
            content_digests: BTreeMap::new(),
            source_corpus_complete: inputs.source_corpus_complete,
            styles: Vec::new(),
            sources: Vec::new(),
            reads: Vec::new(),
            excluded_type_imports: Vec::new(),
            gaps: BTreeSet::new(),
        },
    };
    if inputs.style_sources.len() + inputs.source_documents.len() > MAX_FACTS {
        capture.limited = true;
    }
    let frozen = crate::SourceStyleViewV0::frozen(
        inputs.style_sources.iter().map(|s| s.style_path.as_str()),
        &inputs.resolution_inputs.disk_style_path_identities,
    );
    for s in inputs.style_sources {
        if capture.admit(s.style_path.len()) {
            capture.scope.styles.push(s.style_path.clone());
            capture.digest(&s.style_path, &s.style_source);
        }
        if !s.style_path.to_ascii_lowercase().ends_with(".module.css") {
            capture.invalidate(&s.style_path, "unsupportedModuleStage");
        }
    }
    for document in inputs.source_documents {
        if capture.admit(document.source_path.len()) {
            capture.scope.sources.push(document.source_path.clone());
            capture.digest(&document.source_path, &document.source_source);
        }
        let Some(index) = document.source_syntax_index.as_ref() else {
            capture.invalidate(&document.source_path, "missingSourceFacts");
            continue;
        };
        let Some(reads) = index.module_reads.as_ref() else {
            capture.invalidate(&document.source_path, "missingSourceReads");
            continue;
        };
        if !reads.complete
            || !reads.matches(&document.source_path, &document.source_source)
            || !reads.covers_source_index(&document.source_source, index)
            || !crate::source_reads_are_current(reads, inputs.resolution_inputs, &frozen)
        {
            capture.invalidate(&document.source_path, "incompleteSourceReads");
        }
        for request in &reads.occurrences {
            if request.type_only && capture.count() && capture.admit(document.source_path.len()) {
                capture.scope.excluded_type_imports.push(Location {
                    path: document.source_path.clone(),
                    span: request.byte_span,
                });
            }
        }
        for (specifier, read) in &reads.resources {
            if !read.confirmed {
                capture.scope.gaps.insert("unresolvedProvider");
            }
            if !capture.count() {
                continue;
            }
            capture.resolution(
                document.source_path.clone(),
                specifier.clone(),
                read.candidates.clone(),
                read.target.clone().filter(|_| read.confirmed),
            );
        }
    }
    capture
}

impl OmenaSdkWorkspaceV0 {
    /// Resolve editor positions to the actual public key. CSS canonical
    /// equivalence does not establish a JavaScript spelling.
    pub fn class_binding_at(
        &self,
        path: &str,
        position: omena_parser::ParserPositionV0,
    ) -> Option<String> {
        let style = self
            .resident_style_inputs()
            .iter()
            .find(|s| s.style_path == path)?;
        let document = self.document_for_input(path, &style.style_source, &[]);
        let offset = super::byte_offset_for_parser_position_with_line_index(
            &style.style_source,
            document.line_index(),
            position,
        )?;
        let bindings = document.declaration()?.public_bindings();
        let mut hits = bindings.into_iter().filter(|b| {
            b.kind
                == crate::sdk_workflow_contract_idl_generated::OmenaBundlerHostExportKindV0::Class
                && b.origins.iter().any(|s| {
                    let start = s.start_byte as usize;
                    (start <= offset && offset < (s.end_byte as usize))
                        || (offset.checked_add(1) == Some(start)
                            && style.style_source.as_bytes().get(offset) == Some(&b'.'))
                })
        });
        let first = hits.next()?;
        hits.next().is_none().then_some(first.name)
    }
}

pub(crate) fn explain_class_usage(
    workspace: &OmenaSdkWorkspaceV0,
    path: &str,
    name: &str,
    expected: Option<&Binding>,
) -> ClassUsageExplanation {
    let Ok(view) = workspace.snapshot_read_view() else {
        return ClassUsageExplanation::unknown("unboundOrStaleSnapshot");
    };
    if expected.is_some_and(|old| view.binding() != old) {
        return ClassUsageExplanation::unknown("staleSnapshot");
    }
    let inputs = view.inputs();
    if !inputs.style_sources.iter().any(|s| s.style_path == path) || name.is_empty() {
        return ClassUsageExplanation::unknown("unobservedModuleOrKey");
    }
    let mut capture = checked_scope(&view, path, name);
    let entries = inputs
        .style_sources
        .iter()
        .map(|s| {
            let document = workspace.document_for_input(&s.style_path, &s.style_source, &[]);
            if document.syntax_error_count() != 0 {
                capture.invalidate(&s.style_path, "invalidStylesheet");
            }
            document.entry().clone()
        })
        .collect::<Vec<_>>();
    let resolution = inputs.resolution_inputs;
    let available = entries.iter().map(|e| e.style_path.as_str()).collect();
    let index = crate::build_omena_resolver_style_module_confirmation_identity_index(
        &available,
        &resolution.disk_style_path_identities,
    );
    let shared = diagnostics::collect_observed_usage(
        &entries,
        inputs.source_documents,
        inputs.package_manifests,
        None,
        &resolution.bundler_path_mappings,
        &resolution.tsconfig_path_mappings,
        &resolution.disk_style_path_identities,
        Some(&index),
        inputs.source_corpus_complete,
        Some(&mut capture),
    );
    let (used, dynamic, unresolved) = shared
        .as_ref()
        .map_or((false, false, false), |s| s.observation(path, name));
    let mut response = capture.finish(path, name, used, dynamic, unresolved);
    if workspace.ensure_snapshot_binding(view.binding()).is_err() {
        return ClassUsageExplanation::unknown("staleSnapshot");
    }
    response.binding = Some(view.binding().clone());
    response
}

impl Capture {
    fn finish(
        mut self,
        path: &str,
        name: &str,
        used: bool,
        dynamic: bool,
        unresolved: bool,
    ) -> ClassUsageExplanation {
        if let Some(reason) = self.invalid.get(path) {
            return ClassUsageExplanation::unknown(reason);
        }
        let Some(module) = self.inputs.modules.get(path) else {
            return ClassUsageExplanation::unknown("unobservedModule");
        };
        let query = Class::new(module, name);
        let mut result = ClassUsageExplanation::unknown("unverifiedReachability");
        if dynamic {
            self.scope.gaps.insert("dynamicRead");
        }
        if unresolved {
            self.scope.gaps.insert("unresolvedProvider");
        }
        let present = self.present;
        if self.limited {
            if let Some(reason) = self.reason {
                return ClassUsageExplanation::unknown(reason);
            }
            result.trace_status = "truncated";
            result.reason = "traceBudget";
            if !present {
                result.status = Usage::NoSuchExport;
            } else if used && (self.direct || self.invalid.is_empty()) {
                result.status = Usage::Used;
            } else if !used && self.scope.gaps.is_empty() && self.scope.source_corpus_complete {
                result.status = Usage::UnusedInScope;
            }
            return result;
        }
        let mut facts = BTreeMap::new();
        for (p, k, occurrence) in self.inputs.roots {
            let Some(m) = self.inputs.modules.get(&p) else {
                self.reason.get_or_insert("unboundRead");
                continue;
            };
            if self.invalid.contains_key(&occurrence.site.path) || self.invalid.contains_key(&p) {
                continue;
            }
            let conclusion = Class::new(m, &k);
            *facts.entry((None, conclusion, occurrence)).or_insert(0u32) += 1;
        }
        for edge in self.inputs.edges {
            if self.invalid.contains_key(&edge.occurrence.site.path) {
                continue;
            }
            *facts
                .entry((edge.input, edge.conclusion, edge.occurrence))
                .or_insert(0u32) += 1;
        }
        let mut any = BTreeMap::<Class, Vec<usize>>::new();
        let mut premises = Vec::new();
        for ((input, conclusion, occurrence), multiplicity) in facts {
            let applied = input.as_ref().is_none_or(|a| {
                self.inputs
                    .active
                    .contains(&(a.clone(), conclusion.clone()))
            });
            any.entry(conclusion.clone())
                .or_default()
                .push(premises.len());
            premises.push(Premise {
                input,
                conclusion,
                occurrence,
                multiplicity,
                applied,
            });
        }
        if present && used && self.reason.is_none() {
            result.status = Usage::Used;
            result.reason = "observedRead";
        }
        #[cfg(feature = "test-support")]
        let start = std::time::Instant::now();
        let (components, witness) = support::summarize(&query, &premises);
        #[cfg(feature = "test-support")]
        SUPPORT_NS.set(start.elapsed().as_nanos());
        // Only advertise minimum support over the independently checked
        // family. SCCs and larger graphs retain a sufficient grounded path.
        // A canonical class is a graph key. Only an exact public property
        // can answer a binding lookup, including a negative one.
        let witness = witness.filter(|_| present);
        let (minimum_witness, witness) =
            if self.scope.gaps.is_empty() && components.is_empty() && premises.len() <= 12 {
                (witness, None)
            } else {
                (None, witness)
            };
        let mut negative_read = None;
        if let Some(reason) = self.reason {
            return ClassUsageExplanation::unknown(reason);
        } else if !present {
            result.status = Usage::NoSuchExport;
            result.reason = "absentFromClassTable";
            negative_read = Some("exportName");
        } else if !used {
            if let Some(gap) = self.scope.gaps.first() {
                result.reason = gap;
            } else if self.scope.source_corpus_complete {
                result.status = Usage::UnusedInScope;
                result.reason = "noReadInSourceSet";
                negative_read = Some("usageRoot");
            } else {
                result.reason = "openSourceSet";
            }
        }
        if present && (minimum_witness.is_some() || witness.is_some()) != used {
            return ClassUsageExplanation::unknown(
                self.scope
                    .gaps
                    .first()
                    .copied()
                    .unwrap_or("unverifiedDerivation"),
            );
        }
        let trace = Trace {
            scope: self.scope,
            query,
            public_name: name.to_owned(),
            runtime: if components.is_empty() {
                "notEvaluated"
            } else {
                "cyclicCompositionInScope"
            },
            definitions: self.inputs.definitions,
            premises,
            rules: any
                .into_iter()
                .map(|(class, any_of)| Rule { any_of, class })
                .collect(),
            components,
            minimum_witness,
            witness,
            negative_read,
        };
        if trace
            .components
            .iter()
            .any(|s| s.members.len() > 6 || s.steps.len() > 64)
            || !serde_json::to_vec(&trace).is_ok_and(|v| v.len() <= MAX_BYTES)
        {
            result.trace_status = "truncated";
            result.reason = "traceBudget";
        } else {
            result.trace_status = "available";
            result.trace = Some(trace);
        }
        result
    }
}

#[cfg(feature = "test-support")]
thread_local! {
    static SUPPORT_NS: std::cell::Cell<u128> = const {std::cell::Cell::new(0)};
}
#[cfg(feature = "test-support")]
pub fn take_usage_support_ns() -> u128 {
    SUPPORT_NS.replace(0)
}
