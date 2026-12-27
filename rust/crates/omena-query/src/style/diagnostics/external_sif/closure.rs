//! One selected, importer-scoped graph for boundary diagnostics, visible
//! members and editor value lookups. A verified artifact authenticates a
//! statement about its inputs. It does not supply a missing input.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{
    ResolvedExternalSif, apply_sass_forward_prefix, find_sif_dependency,
    sif_forward_visibility_allows,
};
use crate::style::canonical_public_sass_member_name;
use crate::{OmenaExternalSassMemberV0, OmenaQueryExternalSifInputV0};

type Key = (&'static str, String);
// The initiating document is fixed for this walk. Keep physical parent
// and artifact distinct, including for the same exported canonical URL.
type Instance<'a> = (&'a str, &'a str);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Limitation {
    Missing,
    Configuration,
    LegacyImport,
    Ambiguous,
    Cycle,
    Depth,
    Stale,
}

impl Limitation {
    pub(super) fn reason(self) -> &'static str {
        match self {
            Self::Missing => "the selected dependency is absent or has no unique admission",
            Self::Configuration => {
                "the static interface does not evaluate Sass module configuration"
            }
            Self::LegacyImport => "legacy import evaluation is outside this static interface",
            Self::Ambiguous => "different declarations claim the same exported member",
            Self::Cycle => "the selected Sass module graph has a cycle",
            Self::Depth => "the selected Sass module graph exceeds the traversal limit",
            Self::Stale => "an interface, dependency or recorded fingerprint has changed",
        }
    }
}

#[derive(Default)]
pub(super) struct Surface {
    // Keep one entry for an ambiguous name, but never pick either value.
    pub(super) members: BTreeMap<Key, Option<Arc<OmenaExternalSassMemberV0>>>,
    pub(super) limitation: Option<Limitation>,
}

impl Surface {
    fn limit(&mut self, reason: Limitation) {
        self.limitation = self.limitation.max(Some(reason));
    }

    fn publish(
        &mut self,
        key: Key,
        origin: Option<Arc<OmenaExternalSassMemberV0>>,
        forwarded: bool,
    ) {
        use std::collections::btree_map::Entry;
        match self.members.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(origin);
            }
            Entry::Occupied(mut slot) => {
                // Only diamond paths to the same declaration may coalesce.
                if forwarded
                    && slot
                        .get()
                        .as_ref()
                        .zip(origin.as_ref())
                        .is_some_and(|(left, right)| Arc::ptr_eq(left, right))
                {
                    return;
                }
                slot.insert(None);
                self.limit(Limitation::Ambiguous);
            }
        }
    }

    fn local(
        &mut self,
        resolved: ResolvedExternalSif<'_>,
        family: &'static str,
        raw: &str,
        value: Option<&str>,
    ) {
        let raw = raw.strip_prefix('%').unwrap_or(raw);
        let Some(name) = canonical_public_sass_member_name(raw) else {
            return;
        };
        let member = OmenaExternalSassMemberV0 {
            canonical_url: resolved.sif.canonical_url.clone(),
            interface_hash: resolved.sif.fingerprints.interface_hash.as_str().to_owned(),
            family,
            name: name.clone(),
            value_repr: value.map(str::to_owned),
        };
        self.publish((family, name), Some(Arc::new(member)), false);
    }
}

#[derive(Default)]
struct Walk<'a> {
    active: BTreeSet<Instance<'a>>,
    ready: BTreeMap<Instance<'a>, Arc<Surface>>,
}

pub(super) fn selected<'a>(
    root: ResolvedExternalSif<'a>,
    inputs: &'a [OmenaQueryExternalSifInputV0],
) -> Arc<Surface> {
    Walk::default().visit(root, inputs)
}

impl<'a> Walk<'a> {
    fn visit(
        &mut self,
        resolved: ResolvedExternalSif<'a>,
        inputs: &'a [OmenaQueryExternalSifInputV0],
    ) -> Arc<Surface> {
        let sif = &resolved.input.sif;
        let instance = resolved
            .admission
            .map(|e| (e.resolved_style_url.as_str(), e.sif_artifact_hash.as_str()))
            .unwrap_or((sif.canonical_url.as_str(), ""));
        if let Some(done) = self.ready.get(&instance) {
            return Arc::clone(done);
        }
        let mut out = Surface::default();
        if self.active.len() >= 128 {
            out.limit(Limitation::Depth);
            return Arc::new(out);
        }
        if !self.active.insert(instance) {
            out.limit(Limitation::Cycle);
            return Arc::new(out);
        }
        let fingerprints = &sif.fingerprints;
        if sif.sif_version != omena_sif::OMENA_SIF_VERSION_V1
            || fingerprints.hash_algorithm != omena_sif::OMENA_SIF_HASH_ALGORITHM_V1
            || !omena_sif::compute_omena_sif_interface_hash_v1(
                &sif.generator.toolchain_id,
                &sif.exports,
            )
            .is_ok_and(|actual| actual == fingerprints.interface_hash)
            || !omena_sif::compute_omena_sif_transitive_hash_v1(
                &fingerprints.interface_hash,
                &sif.dependencies,
            )
            .is_ok_and(|actual| actual == fingerprints.transitive_hash)
        {
            out.limit(Limitation::Stale);
        }
        for v in &sif.exports.variables {
            out.local(resolved, "variable", &v.name, v.value_repr.as_deref());
        }
        for m in &sif.exports.mixins {
            out.local(resolved, "mixin", &m.name, None);
        }
        for f in &sif.exports.functions {
            out.local(resolved, "function", &f.name, None);
        }
        for p in &sif.exports.placeholders {
            out.local(resolved, "placeholder", &p.name, None);
        }
        // A dependency can be simultaneously recorded, loaded and forwarded.
        // Inspect its selected edge only once, then apply each occurrence's
        // own prefix and typed show/hide filter to the shared child surface.
        let mut loads = BTreeMap::new();
        for dep in &sif.dependencies {
            if let Some(Some(old)) = loads.insert(
                (dep.canonical_url.as_str(), crate::SassDirectiveV0::Module),
                Some(&dep.interface_hash),
            ) && old != &dep.interface_hash
            {
                out.limit(Limitation::Stale);
            }
        }
        for req in &sif.source_requirements {
            loads
                .entry((
                    req.specifier.as_str(),
                    crate::source::sif_directive(req.kind),
                ))
                .or_insert(None);
            if req.configured {
                out.limit(Limitation::Configuration);
            }
            if req.kind == omena_sif::OmenaSifSourceRequirementKindV1::Import {
                out.limit(Limitation::LegacyImport);
            }
        }
        for forward in &sif.exports.forwards {
            loads
                .entry((
                    forward.canonical_url.as_str(),
                    crate::SassDirectiveV0::Module,
                ))
                .or_insert(None);
        }
        for ((specifier, directive), expected) in loads {
            let child = if specifier.starts_with("sass:") {
                // Built-ins have an interface but no workspace file/rename origin.
                let Some(module) = super::super::sass_builtins::sass_builtin_module_name(specifier)
                else {
                    out.limit(Limitation::Missing);
                    continue;
                };
                if directive != crate::SassDirectiveV0::Module || expected.is_some() {
                    out.limit(Limitation::Stale);
                    continue;
                }
                let mut surface = Surface::default();
                surface.members.extend(
                    super::super::sass_builtins::builtin_sass_symbol_exports(module)
                        .into_iter()
                        .map(|key| (key, None)),
                );
                Arc::new(surface)
            } else {
                let Some(child) = find_sif_dependency(resolved, specifier, directive, inputs)
                else {
                    out.limit(Limitation::Missing);
                    continue;
                };
                if expected.is_some_and(|hash| hash != &child.sif.fingerprints.interface_hash) {
                    out.limit(Limitation::Stale);
                }
                self.visit(child, inputs)
            };
            if let Some(reason) = child.limitation {
                out.limit(reason);
            }
            for forward in sif.exports.forwards.iter().filter(|f| {
                directive == crate::SassDirectiveV0::Module && f.canonical_url == specifier
            }) {
                for ((family, name), member) in &child.members {
                    if !sif_forward_visibility_allows(forward, family, name) {
                        continue;
                    }
                    let exposed = apply_sass_forward_prefix(forward.prefix.as_deref(), name);
                    // The leaf has already enforced declaration privacy.
                    let key = omena_semantic::fold_sass_symbol_name(&exposed);
                    out.publish((family, key), member.clone(), true);
                }
            }
        }
        self.active.remove(&instance);
        let ready = Arc::new(out);
        self.ready.insert(instance, Arc::clone(&ready));
        ready
    }
}
