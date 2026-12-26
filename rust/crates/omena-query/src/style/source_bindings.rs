//! Join the local symbol's property path to the exact public surface of its
//! resolved CSS module. Never infer a class solely from an imported spelling.
use super::*;
use crate::sdk_workflow_contract_idl_generated::{
    OmenaBundlerHostBindingV0 as Binding, OmenaBundlerHostExportKindV0 as Kind,
};
use crate::{
    OmenaQuerySourceModuleAccessV0 as Access, OmenaQuerySourceModuleNamespaceV0 as Namespace,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Table {
    bindings: Vec<Binding>,
}

pub(super) enum Target<'a> {
    Class(&'a str),
    Value,
    Missing,
    Dynamic,
}

impl Table {
    pub(super) fn from_entry(entry: &OmenaQueryStyleFactEntry) -> Self {
        let mut bindings = declaration_from_entry(entry)
            .map(|m| m.public_bindings())
            .unwrap_or_default();
        for binding in &mut bindings {
            binding.origins = Vec::new()
        }
        Self { bindings }
    }
    pub(super) fn from_source(path: &str, text: &str) -> Self {
        let style = ResidentStyleV0::new(path, text, input_dialect(path, &[]));
        Self::from_entry(style.entry())
    }
    pub(super) fn contains_class(&self, key: &str) -> bool {
        self.bindings
            .iter()
            .any(|b| b.kind == Kind::Class && b.name == key)
    }
    pub(super) fn resolve(&self, access: &Access) -> Target<'_> {
        resolve_binding(&self.bindings, access)
    }
}

pub(super) fn resolve_binding<'a>(bindings: &'a [Binding], access: &Access) -> Target<'a> {
    let Some(key) = access.name.as_deref() else {
        return Target::Dynamic;
    };
    let binding = bindings.iter().find(|b| match access.namespace {
        Namespace::Class => b.kind == Kind::Class && b.name == key,
        Namespace::Value => b.kind == Kind::Value && b.name == key,
        Namespace::Named => b.named_export.as_deref() == Some(key),
    });
    match binding {
        Some(b) if b.kind == Kind::Class => Target::Class(&b.name),
        Some(_) => Target::Value,
        None => Target::Missing,
    }
}

/// Select just the class references. A renamed import's local identifier is
/// useful for navigation but must not be replaced by a CSS rename.
pub fn project_omena_query_module_references(
    index: &OmenaQuerySourceSyntaxIndexV0,
    styles: &[OmenaQueryStyleSourceInputV0],
) -> Vec<OmenaQuerySourceSelectorReferenceFactV0> {
    projected_references(index, styles, None, |_, _| {})
}

pub(super) fn projected_references(
    index: &OmenaQuerySourceSyntaxIndexV0,
    styles: &[OmenaQueryStyleSourceInputV0],
    modules: Option<&[OmenaQueryModuleInterfaceProjectionV0]>,
    mut missing: impl FnMut(&Access, &str),
) -> Vec<OmenaQuerySourceSelectorReferenceFactV0> {
    let mut refs = Vec::new();
    let mut from_sources = BTreeMap::new();
    for a in &index.module_accesses {
        // Missing keys remain in the access index for diagnostics and
        // completion. They cannot be incoming edges of a different, decoded
        // CSS declaration, even if its canonical spelling looks identical.
        let name = {
            if a.namespace == Namespace::Value {
                continue;
            }
            let uri = &a.target_style_uri;
            let table = if let Some(modules) = modules {
                modules
                    .iter()
                    .find(|m| super::source_refs::file_uri_equivalent(uri, &m.style_path))
                    .map(|m| &m.public_bindings)
            } else {
                from_sources
                    .entry(uri)
                    .or_insert_with(|| {
                        let style = styles.iter().find(|s| {
                            super::source_refs::file_uri_equivalent(uri, &s.style_path)
                        })?;
                        Some(Table::from_source(&style.style_path, &style.style_source))
                    })
                    .as_ref()
            };
            match table.map(|t| t.resolve(a)) {
                Some(Target::Class(name)) => name,
                Some(Target::Missing) | None if a.namespace == Namespace::Class => {
                    if let Some(name) = a.name.as_deref() {
                        missing(a, name);
                    }
                    continue;
                }
                _ => continue,
            }
        };
        for span in std::iter::once(a.key_span).chain(a.reads.iter().copied()) {
            refs.push(OmenaQuerySourceSelectorReferenceFactV0 {
                syntax: if span == a.key_span {
                    a.syntax
                } else {
                    Default::default()
                },
                byte_span: span,
                selector_name: Some(name.to_owned()),
                match_kind: OmenaQuerySourceSelectorReferenceMatchKindV0::Exact,
                target_style_uri: Some(a.target_style_uri.clone()),
                surface: OmenaQuerySourceSelectorReferenceSurfaceV0::OmenaQuerySourceSyntaxIndex,
            });
        }
    }
    canonicalize_omena_query_source_selector_references(&mut refs);
    refs
}

pub(super) fn visit(
    index: &OmenaQuerySourceSyntaxIndexV0,
    styles: &[OmenaQueryStyleSourceInputV0],
    mut f: impl FnMut(&Access, Target<'_>),
) {
    let mut tables = BTreeMap::new();
    for a in &index.module_accesses {
        let uri = &a.target_style_uri;
        let table = tables.entry(uri).or_insert_with(|| {
            let s = styles
                .iter()
                .find(|s| super::source_refs::file_uri_equivalent(uri, &s.style_path))?;
            Some(Table::from_source(&s.style_path, &s.style_source))
        });
        if let Some(table) = table {
            f(a, table.resolve(a));
        }
    }
}
