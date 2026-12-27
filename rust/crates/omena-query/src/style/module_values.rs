//! Bind @value and ICSS in the same resolution environment as composition.
//! A reference is either local to the module or an explicit import of a
//! public value. ICSS imports are private unless re-exported. Processing only
//! ready dependencies avoids call-stack recursion and partial cycle results.
use super::OmenaQueryStyleFactEntry as Entry;
use omena_parser::css_module_value_reference_tokens_v0;
use omena_query_transform_runner::TransformCssModuleValueResolutionV0 as Resolution;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const VALUE_BYTE_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Default, Debug)]
pub(crate) struct ModuleValues {
    pub(super) exports: BTreeMap<String, BTreeMap<String, String>>,
    pub(crate) failures: BTreeMap<String, String>,
    replacements: BTreeMap<String, Vec<Resolution>>,
    imports: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Binding {
    Local,
    Export,
}

type Key = (String, Binding, String);

enum Rhs {
    Unresolved,
    Literal(String),
    Remote(String, String),
}

struct Node {
    text: String,
    refs: Vec<(std::ops::Range<usize>, Key)>,
}

impl ModuleValues {
    pub(super) fn replacements(&self, path: &str, all: bool) -> Vec<Resolution> {
        self.replacements
            .get(path)
            .into_iter()
            .flatten()
            .filter(|r| {
                all || self
                    .imports
                    .get(path)
                    .is_some_and(|imports| imports.contains(&r.local_name))
            })
            .cloned()
            .collect()
    }

    pub(super) fn resolve<'a>(
        entries: impl IntoIterator<Item = &'a Entry>,
        resolve: impl Fn(&str, &str) -> Option<String>,
    ) -> Self {
        let mut values = Self::solve(entries, resolve, None);
        // Publication is atomic at module granularity.
        for path in values.failures.keys() {
            values.replacements.remove(path);
            values.exports.remove(path);
        }
        values
    }

    fn solve<'a>(
        entries: impl IntoIterator<Item = &'a Entry>,
        resolve: impl Fn(&str, &str) -> Option<String>,
        mut diagnostics: Option<&mut DiagnosticValues>,
    ) -> Self {
        let mut values = Self::default();
        let mut nodes = BTreeMap::<Key, Node>::new();
        let mut resolutions = BTreeMap::new();
        let mut canonicalize = BTreeSet::new();
        for entry in entries {
            let path = &entry.style_path;
            let facts = &entry.facts;
            if entry.module_literals.is_empty()
                && facts.icss_export_names.is_empty()
                && facts.icss_import_sources.is_empty()
                && facts.css_module_value_import_edges.is_empty()
                && facts.css_module_value_definition_names.is_empty()
            {
                continue;
            }
            let mut local = BTreeMap::new();
            let mut public = BTreeMap::new();
            let mut error = None;
            for (name, text) in &entry.module_literals {
                if text.is_empty()
                    || local
                        .insert(name.clone(), Rhs::Literal(text.clone()))
                        .is_some()
                {
                    error = Some(format!("Invalid or duplicate @value {name:?}"));
                }
            }
            for edge in &facts.css_module_value_import_edges {
                canonicalize.insert((path.clone(), Binding::Local, edge.local_name.clone()));
            }
            let imports = facts
                .css_module_value_import_edges
                .iter()
                .map(|e| (&e.local_name, &e.remote_name, &e.import_source))
                .chain(
                    facts
                        .icss_import_edges
                        .iter()
                        .map(|e| (&e.local_name, &e.remote_name, &e.import_source)),
                );
            for (name, remote, specifier) in imports {
                let target = resolutions
                    .entry((path, specifier))
                    .or_insert_with(|| resolve(path, specifier));
                // Keep binding identity separate from rendered failure text.
                // Even an unresolved import shadows an ordinary CSS identifier.
                let rhs = target.as_ref().map_or(Rhs::Unresolved, |target| {
                    Rhs::Remote(target.clone(), remote.clone())
                });
                if target.is_none() && diagnostics.is_none() {
                    error = Some(format!("Cannot resolve {specifier:?} for value {name:?}"));
                }
                if local.insert(name.clone(), rhs).is_some() {
                    error = Some(format!("Ambiguous imported value {name:?}"));
                }
                if diagnostics.is_none() {
                    values
                        .imports
                        .entry(path.clone())
                        .or_default()
                        .insert(name.clone());
                }
            }
            for name in &facts.css_module_value_definition_names {
                public.insert(
                    name.clone(),
                    Node {
                        text: String::new(),
                        refs: vec![(0..0, (path.clone(), Binding::Local, name.clone()))],
                    },
                );
            }
            let literal = |text: &str| {
                let mut refs = Vec::new();
                let lexed = omena_parser::lex(text, omena_parser::StyleDialect::Css);
                for token in css_module_value_reference_tokens_v0(lexed.tokens()) {
                    if !local.contains_key(&token.text) {
                        continue;
                    }
                    refs.push((
                        usize::from(token.range.start())..usize::from(token.range.end()),
                        (path.clone(), Binding::Local, token.text.clone()),
                    ));
                }
                Node {
                    text: text.to_owned(),
                    refs,
                }
            };
            for name in &facts.icss_export_names {
                if entry
                    .icss_export_source_spans
                    .get(name)
                    .is_some_and(|origins| origins.len() != 1)
                {
                    error = Some(format!("Ambiguous value export {name:?}"));
                }
                let Some(text) = entry.icss_export_values.get(name) else {
                    error = Some(format!("Missing ICSS export value {name:?}"));
                    continue;
                };
                if public.insert(name.clone(), literal(text)).is_some() {
                    error = Some(format!("Conflicting ICSS and @value exports for {name:?}"));
                }
            }
            for (name, rhs) in &local {
                let node = match rhs {
                    Rhs::Unresolved => continue,
                    Rhs::Literal(text) => literal(text),
                    Rhs::Remote(target, remote) => Node {
                        text: String::new(),
                        refs: vec![(0..0, (target.clone(), Binding::Export, remote.clone()))],
                    },
                };
                nodes.insert((path.clone(), Binding::Local, name.clone()), node);
            }
            for (name, node) in public {
                nodes.insert((path.clone(), Binding::Export, name), node);
            }
            if let Some(error) = error {
                values
                    .failures
                    .insert(path.clone(), format!("{path}: {error}"));
            }
        }

        let mut waiting = BTreeMap::<Key, Vec<Key>>::new();
        let mut remaining = BTreeMap::new();
        let mut queue = VecDeque::new();
        for (key, node) in &nodes {
            remaining.insert(key.clone(), node.refs.len());
            if node.refs.is_empty() {
                queue.push_back(key.clone());
            }
            for (_, dependency) in &node.refs {
                waiting
                    .entry(dependency.clone())
                    .or_default()
                    .push(key.clone());
            }
        }
        let mut done = BTreeMap::<Key, String>::new();
        let mut sizes = BTreeMap::<String, usize>::new();
        while let Some(key) = queue.pop_front() {
            let (path, kind, name) = &key;
            if values.failures.contains_key(path) {
                continue;
            }
            let node = &nodes[&key];
            let text = &node.text;
            // Bound expansion even for an acyclic doubling chain. Fail the
            // affected module without evicting unrelated diagnostics.
            let size = sizes.entry(path.clone()).or_default();
            let length = node.refs.iter().fold(text.len(), |n, (span, dep)| {
                n.saturating_sub(span.len()).saturating_add(done[dep].len())
            });
            *size = size.saturating_add(length);
            if *size > VALUE_BYTE_LIMIT {
                values.failures.insert(
                    path.clone(),
                    format!("Expanded module values exceed 16 MiB in {path}"),
                );
                continue;
            }
            let mut output = String::with_capacity(length);
            let mut cursor = 0;
            for (span, dep) in &node.refs {
                output.push_str(&text[cursor..span.start]);
                output.push_str(&done[dep]);
                cursor = span.end;
            }
            output.push_str(&text[cursor..]);
            if *kind == Binding::Local {
                if canonicalize.contains(&key)
                    && let Some(value) = omena_query_core::canonicalize_css_value(&output)
                {
                    output = value.serialized;
                }
                if let Some(tables) = diagnostics.as_mut() {
                    if let Some(binding) = tables.0.get_mut(path).and_then(|t| t.0.get_mut(name)) {
                        *binding = Some(output.clone());
                    }
                } else {
                    values
                        .replacements
                        .entry(path.clone())
                        .or_default()
                        .push(Resolution {
                            local_name: name.clone(),
                            resolved_value: output.clone(),
                        });
                }
            } else if diagnostics.is_none() {
                values
                    .exports
                    .entry(path.clone())
                    .or_default()
                    .insert(name.clone(), output.clone());
            }
            if let Some(readers) = waiting.remove(&key) {
                for reader in readers {
                    if let Some(count) = remaining.get_mut(&reader) {
                        *count -= 1;
                        if *count == 0 {
                            queue.push_back(reader);
                        }
                    }
                }
            }
            done.insert(key, output);
        }
        for (key, node) in &nodes {
            if !done.contains_key(key) {
                let (path, _, name) = key;
                let reason = if let Some((_, (source, _, remote))) =
                    node.refs.iter().find(|(_, dep)| !nodes.contains_key(dep))
                {
                    format!("Missing value {remote:?} in {source}")
                } else {
                    format!("Cyclic or unresolved value {name:?}")
                };
                values
                    .failures
                    .entry(path.clone())
                    .or_insert_with(|| format!("{path}: {reason}"));
            }
        }
        for table in values.replacements.values_mut() {
            table.sort_by(|a, b| a.local_name.cmp(&b.local_name));
        }
        values
    }
}

/// A missing binding is different from an ordinary identifier in CSS. Only
/// the first makes an affected value undecidable. Keep document-relative
/// coordinates on the authored declaration even when expansion changes size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DiagnosticValues(BTreeMap<String, DeclarationBindings>);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DeclarationBindings(BTreeMap<String, Option<String>>);

impl DiagnosticValues {
    pub(super) fn for_file(resident: &super::ResidentStyleV0) -> Self {
        let facts = resident.document.facts();
        if facts.css_module_value_count == 0 && facts.icss_import_edges.is_empty() {
            return Self::default();
        }
        Self::resolve(std::slice::from_ref(resident.entry()), |_, _| None)
    }
    pub(super) fn resolve(
        entries: &[Entry],
        resolve: impl Fn(&str, &str) -> Option<String>,
    ) -> Self {
        let mut result = Self::default();
        for entry in entries {
            let facts = &entry.facts;
            let names = facts
                .css_module_value_definition_names
                .iter()
                .chain(
                    facts
                        .css_module_value_import_edges
                        .iter()
                        .map(|e| &e.local_name),
                )
                .chain(facts.icss_import_edges.iter().map(|e| &e.local_name));
            for name in names {
                result
                    .0
                    .entry(entry.style_path.clone())
                    .or_default()
                    .0
                    .insert(name.clone(), None);
            }
        }
        if !result.0.is_empty() {
            ModuleValues::solve(entries, resolve, Some(&mut result));
        }
        result
    }
    #[cfg(feature = "salsa-memo")]
    pub(super) fn from_edges(
        entries: &[Entry],
        edges: &[crate::OmenaQueryCssModulesImportEdgeResolutionV0],
    ) -> Self {
        let mut targets = BTreeMap::new();
        for edge in edges
            .iter()
            .filter(|e| matches!(e.import_kind, "value" | "icss"))
        {
            let target = edge.resolved_style_path.as_deref();
            targets
                .entry((edge.from_style_path.as_str(), edge.source.as_str()))
                .and_modify(|old| {
                    if *old != target {
                        *old = None;
                    }
                })
                .or_insert(target);
        }
        Self::resolve(entries, |from, source| {
            targets
                .get(&(from, source))
                .copied()
                .flatten()
                .map(str::to_owned)
        })
    }
    pub(super) fn get(&self, path: &str) -> Option<&DeclarationBindings> {
        self.0.get(path)
    }
}

impl DeclarationBindings {
    /// None signals an unresolved read. Borrow unmodified text, allocate
    /// only on the first resolved identifier that needs substitution.
    pub(super) fn evaluate<'a>(
        &self,
        text: &'a str,
        dialect: omena_parser::StyleDialect,
    ) -> Option<std::borrow::Cow<'a, str>> {
        let lexed = omena_parser::lex(text, dialect);
        if lexed.contains_sass_module_read() {
            return None;
        }
        let mut rendered = String::new();
        let mut cursor = 0;
        let mut length = text.len();
        for token in css_module_value_reference_tokens_v0(lexed.tokens()) {
            let Some(value) = self.0.get(&token.text) else {
                continue;
            };
            let value = value.as_deref()?;
            let start = usize::from(token.range.start());
            let end = usize::from(token.range.end());
            length = length
                .saturating_sub(end - start)
                .saturating_add(value.len());
            if length > VALUE_BYTE_LIMIT {
                return None;
            }
            rendered.push_str(text.get(cursor..start)?);
            rendered.push_str(value);
            cursor = end;
        }
        if cursor == 0 {
            return Some(std::borrow::Cow::Borrowed(text));
        }
        rendered.push_str(text.get(cursor..)?);
        Some(std::borrow::Cow::Owned(rendered))
    }
}
