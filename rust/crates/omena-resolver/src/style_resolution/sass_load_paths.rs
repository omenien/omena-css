//! Sass URLs resolve in ordered roots. Files in one priority group are
//! simultaneous peers: even an exact hit depends on its missing siblings.
//! Both resident and live callers supply membership, never a second winner.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum SassDirectiveV0 {
    Module,
    LegacyImport,
}

#[derive(Debug)]
pub struct SassResolutionV0 {
    pub resolution: OmenaResolverStyleModuleResolutionV0,
    pub ambiguous: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SassResolverV0<'a> {
    pub manifests: &'a [OmenaResolverStylePackageManifestV0],
    pub bundler: &'a [OmenaResolverBundlerPathAliasMappingV0],
    pub tsconfig: &'a [OmenaResolverTsconfigPathMappingV0],
    /// None retains the legacy unique, path-shaped workspace match.
    /// Some(&[]) explicitly requests no fallback load paths.
    pub load_paths: Option<&'a [String]>,
}

/// A single Sass probe can be owned by multiple logical buffers. An
/// exact URI is authoritative. A canonical alias is only a candidate until
/// the set of open documents establishes one owner.
enum ProbeHit {
    Document(String),
    ConflictingOwners(Vec<String>),
}

#[derive(Debug)]
pub(super) struct LiveStyleOwners {
    generation: u64,
    paths: BTreeMap<String, Vec<String>>,
}

impl LiveStyleOwners {
    fn collect<'a>(
        available: impl Iterator<Item = &'a str>,
        identity: impl Fn(&str) -> String,
    ) -> Self {
        let generation = omena_resolver_style_identity_generation();
        let mut paths = BTreeMap::<String, Vec<String>>::new();
        // A graph may supply a file URI and its native spelling for one
        // document. Distinguish separate logical paths, not encodings.
        for path in available {
            let logical = SourceStyleViewV0::path(path);
            let owners = paths.entry(identity(&logical)).or_default();
            if let Some(existing) = owners
                .iter_mut()
                .find(|item| SourceStyleViewV0::path(item) == logical)
            {
                if path == logical {
                    *existing = logical;
                }
            } else {
                owners.push(path.to_owned());
            }
        }
        Self { generation, paths }
    }

    fn lookup(&self, canonical: &str) -> Option<ProbeHit> {
        let owners = self.paths.get(canonical)?;
        match owners.as_slice() {
            [] => None,
            [only] => Some(ProbeHit::Document(only.clone())),
            _ => Some(ProbeHit::ConflictingOwners(owners.clone())),
        }
    }
}

fn live_canonical_path(path: &str) -> Option<String> {
    fs_canonicalize_omena_resolver_style_identity_path(Path::new(path))
        .ok()
        .map(normalize_style_path)
}

impl SourceStyleViewV0 {
    fn sass_candidate(&self, path: &str) -> Option<ProbeHit> {
        if self.owns_candidate(path) {
            return Some(ProbeHit::Document(
                self.disk_target(path).unwrap_or(path).to_owned(),
            ));
        }
        if self.is_frozen()
            || !is_omena_resolver_indexable_style_module_path(path)
            || !Path::new(path).is_file()
        {
            return None;
        }
        // This is a live admission, including on SDK receivers without a
        // watcher. A fresh existence check followed by a cached identity
        // can authenticate the previous target of a retargeted symlink.
        let canonical = live_canonical_path(path)?;
        if !self.present.is_empty() {
            let collect = || {
                LiveStyleOwners::collect(self.present.iter().map(String::as_str), |owner| {
                    live_canonical_path(owner).unwrap_or_else(|| owner.to_owned())
                })
            };
            let cached = self.live_owners.get_or_init(collect);
            let owner = if cached.generation == omena_resolver_style_identity_generation() {
                cached.lookup(&canonical)
            } else {
                // A reused host view can outlive a retargeted link.
                collect().lookup(&canonical)
            };
            if owner.is_some() {
                return owner;
            }
        }
        Some(ProbeHit::Document(canonical))
    }
}

impl SassResolverV0<'_> {
    pub fn resolve_in_view(
        self,
        importer: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        view: &SourceStyleViewV0,
    ) -> SassResolutionV0 {
        self.resolve_selected_candidate(importer, specifier, directive, view)
            .0
    }

    /// Return the unique lexical probe together with its selected document.
    /// A canonical target outside a linked directory cannot identify the
    /// winning search root. Failed and ambiguous groups have no winner.
    pub fn resolve_selected_candidate(
        self,
        importer: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        view: &SourceStyleViewV0,
    ) -> (SassResolutionV0, Option<String>) {
        // A live view's present set is the overlay set. It is not evidence
        // that an unrelated disk candidate does not exist in the workspace.
        let inventory = view
            .present
            .iter()
            .filter(|_| view.is_frozen())
            .map(String::as_str);
        self.select_in_view(importer, specifier, directive, view, inventory)
    }

    /// Only advanced when the old unconfigured suffix tier is reached.
    /// The owner supplies the same complete inventory as the diagnostic
    /// graph. Earlier exact probes still observe overlays and live disk.
    pub fn resolve_with_inventory<'a>(
        self,
        importer: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        view: &SourceStyleViewV0,
        inventory: impl Iterator<Item = &'a str>,
    ) -> SassResolutionV0 {
        self.select_in_view(importer, specifier, directive, view, inventory)
            .0
    }

    fn select_in_view<'a>(
        self,
        importer: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        view: &SourceStyleViewV0,
        inventory: impl Iterator<Item = &'a str>,
    ) -> (SassResolutionV0, Option<String>) {
        self.resolve(
            importer,
            specifier,
            directive,
            |path| view.sass_candidate(path),
            || inventory,
        )
    }

    pub fn resolve_in_graph(
        self,
        importer: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        available: &BTreeSet<&str>,
        index: Option<&OmenaResolverStyleModuleConfirmationIdentityIndexV0>,
    ) -> SassResolutionV0 {
        // Borrow the caller's index. In particular, never rebuild it for each
        // absent partial, extension or directory candidate.
        let owned = std::cell::OnceCell::new();
        let owners = std::cell::OnceCell::new();
        let (mut result, _) = self.resolve(
            importer,
            specifier,
            directive,
            |path| {
                if available.contains(path) {
                    return Some(ProbeHit::Document(path.to_owned()));
                }
                if available.is_empty() {
                    return None;
                }
                let index = index.unwrap_or_else(|| {
                    owned.get_or_init(|| {
                        build_omena_resolver_style_module_confirmation_identity_index(
                            available,
                            &[],
                        )
                    })
                });
                let key = canonicalize_omena_resolver_style_identity_path(path);
                let hit = index.available_by_identity.get(&key)?;
                if !available.contains(hit.as_str())
                    || canonicalize_omena_resolver_style_identity_path(hit) != key
                {
                    return None;
                }
                if index.available_by_identity.len() == available.len() {
                    return Some(ProbeHit::Document(hit.clone()));
                }
                // The flattened V0 index is a candidate finder. Do not let
                // insertion order grant one of several aliases ownership.
                owners
                    .get_or_init(|| {
                        LiveStyleOwners::collect(
                            available.iter().copied(),
                            canonicalize_omena_resolver_style_identity_path,
                        )
                    })
                    .lookup(&key)
            },
            || available.iter().copied(),
        );
        let r = &mut result.resolution;
        r.symlink_chain = summarize_omena_resolver_symlink_chain_for_style_resolution(
            &r.candidates,
            r.resolved_style_path.as_deref(),
        );
        result
    }

    fn resolve<'a, I: Iterator<Item = &'a str>>(
        self,
        importer: &str,
        specifier: &str,
        directive: SassDirectiveV0,
        lookup: impl Fn(&str) -> Option<ProbeHit>,
        inventory: impl FnOnce() -> I,
    ) -> (SassResolutionV0, Option<String>) {
        let native = crate::file_uri::file_uri_to_path(importer);
        let from = native.as_ref().and_then(|p| p.to_str()).unwrap_or(importer);
        let mut probes = Probes {
            lookup,
            directive,
            reads: Vec::new(),
            seen: BTreeSet::new(),
            winner: None,
            kind: "unresolved",
            ambiguous: Vec::new(),
        };
        let source = normalize_omena_resolver_style_module_source_for_routing(specifier);
        if is_external_style_module_source(source) {
            probes.kind = "externalIgnored";
        } else if !source.is_empty() {
            let decoded = percent_decode_style_path(source);
            if !self.route(&mut probes, from, source) && decoded != source {
                self.route(&mut probes, from, &decoded);
            }
            if !probes.done()
                && self.load_paths.is_none()
                && is_load_path_shaped_style_specifier(source)
            {
                // Old workspaces did not declare an order. Accept only a
                // unique in-graph suffix, never a lexical sort winner.
                let mut suffixes = Vec::new();
                push_style_path_candidate(&mut suffixes, PathBuf::from(source));
                push_partial_style_path_candidate(&mut suffixes, Path::new(source));
                let matches = inventory()
                    .map(SourceStyleViewV0::path)
                    .filter(|file| suffixes.iter().any(|s| Path::new(file).ends_with(s)))
                    .collect::<BTreeSet<_>>();
                probes.group(matches, "loadPathStyleModule");
            }
        }
        let (candidate, winner) = probes.winner.unzip();
        let mut resolution = describe_style_resolution(
            from,
            specifier,
            self.bundler,
            self.tsconfig,
            &[],
            probes.reads,
            winner,
        );
        resolution.resolution_kind = probes.kind;
        (
            SassResolutionV0 {
                resolution,
                ambiguous: probes.ambiguous,
            },
            candidate,
        )
    }

    fn route(
        self,
        p: &mut Probes<impl Fn(&str) -> Option<ProbeHit>>,
        from: &str,
        source: &str,
    ) -> bool {
        for (bases, kind) in [
            (
                bundler_style_module_base_candidates(source, self.bundler),
                "bundlerPathStyleModule",
            ),
            (
                tsconfig_style_module_base_candidates(source, self.tsconfig),
                "tsconfigPathStyleModule",
            ),
        ] {
            for base in bases {
                if p.base(&base, kind, source.ends_with('/')) {
                    return true;
                }
            }
        }
        if is_package_import_style_source(source) {
            if let ImportSelection::Style(bases) =
                select_package_import(from, source, self.manifests)
            {
                for base in bases {
                    if p.base(&base, "packageStyleModule", false) {
                        return true;
                    }
                }
            }
            return false;
        }
        if !source.starts_with("pkg:") {
            let base = Path::new(from)
                .parent()
                .unwrap_or(Path::new(""))
                .join(source);
            if p.base(&base, "relativeStyleModule", source.ends_with('/')) {
                return true;
            }
            if !Path::new(source).is_absolute() {
                for root in self.load_paths.unwrap_or_default() {
                    let root = crate::file_uri::file_uri_to_path(root)
                        .unwrap_or_else(|| PathBuf::from(root));
                    if !root.is_absolute() {
                        p.kind = "invalidSassLoadPath";
                        return true;
                    }
                    if p.base(
                        &root.join(source),
                        "loadPathStyleModule",
                        source.ends_with('/'),
                    ) {
                        return true;
                    }
                }
            }
        }
        if let PackageStyleCandidateResolution::Candidates(bases) =
            package_manifest_style_module_base_candidates(from, source, self.manifests)
        {
            for base in bases
                .into_iter()
                .chain(package_style_module_base_candidates(from, source))
            {
                if p.base(&base, "packageStyleModule", false) {
                    return true;
                }
            }
        }
        false
    }
}

struct Probes<F> {
    lookup: F,
    directive: SassDirectiveV0,
    reads: Vec<String>,
    seen: BTreeSet<String>,
    winner: Option<(String, String)>,
    kind: &'static str,
    ambiguous: Vec<String>,
}
impl<F: Fn(&str) -> Option<ProbeHit>> Probes<F> {
    fn done(&self) -> bool {
        self.kind != "unresolved"
    }
    fn group(&mut self, paths: impl IntoIterator<Item = String>, kind: &'static str) -> bool {
        let mut matches = Vec::new();
        for path in paths {
            if !self.seen.insert(path.clone()) {
                continue;
            }
            self.reads.push(path.clone());
            match (self.lookup)(&path) {
                None => {}
                Some(ProbeHit::Document(found)) => {
                    matches.push((path, found));
                }
                Some(ProbeHit::ConflictingOwners(owners)) => {
                    self.reads.extend(owners.iter().cloned());
                    self.ambiguous.extend(owners);
                }
            }
        }
        if !self.ambiguous.is_empty() {
            self.ambiguous
                .extend(matches.into_iter().map(|(path, _)| path));
            self.ambiguous.sort();
            self.ambiguous.dedup();
            self.kind = "ambiguousSassModule";
            return true;
        }
        match matches.len() {
            0 => return false,
            1 => {
                self.winner = matches.pop();
                self.kind = kind;
            }
            _ => {
                self.kind = "ambiguousSassModule";
                self.ambiguous = matches.into_iter().map(|(path, _)| path).collect();
            }
        }
        true
    }

    fn base(&mut self, base: &Path, kind: &'static str, directory: bool) -> bool {
        let ext = base.extension().and_then(|s| s.to_str());
        if !directory && matches!(ext, Some("scss" | "sass" | "css")) {
            let Some(file) = base.file_stem().and_then(|s| s.to_str()) else {
                return false;
            };
            let Some(ext) = ext else {
                return false;
            };
            let stem = base.with_file_name(file);
            return self.variants(&stem, &[ext], kind);
        }
        (!directory && self.file(base, kind)) || self.file(&base.join("index"), kind)
    }

    fn file(&mut self, base: &Path, kind: &'static str) -> bool {
        for phase in self.phases() {
            if self.extensions(base, phase, &["sass", "scss"], kind)
                || self.extensions(base, phase, &["css"], kind)
            {
                return true;
            }
        }
        false
    }

    fn phases(&self) -> &'static [&'static str] {
        match self.directive {
            SassDirectiveV0::LegacyImport => &[".import", ""],
            SassDirectiveV0::Module => &[""],
        }
    }

    fn variants(&mut self, base: &Path, extensions: &[&str], kind: &'static str) -> bool {
        self.phases()
            .iter()
            .any(|phase| self.extensions(base, phase, extensions, kind))
    }

    fn extensions(
        &mut self,
        base: &Path,
        phase: &str,
        extensions: &[&str],
        kind: &'static str,
    ) -> bool {
        let Some(stem) = base.file_name().and_then(|s| s.to_str()) else {
            return false;
        };
        let files = extensions.iter().flat_map(|ext| {
            ["", "_"].map(|partial| {
                normalize_style_path(base.with_file_name(format!("{partial}{stem}{phase}.{ext}")))
            })
        });
        self.group(files, kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sass_roots_select_by_tier_and_record_every_peer_before_returning() {
        let files = [
            "/ws/a/_tokens.scss",
            "/ws/a/tokens.css",
            "/ws/a/_tokens.import.sass",
            "/ws/b/tokens.sass",
            "/ws/a/index/_index.scss",
            "/ws/src/Theme.module.scss",
        ];
        let available = files.into_iter().collect();
        let index = build_omena_resolver_style_module_confirmation_identity_index(&available, &[]);
        let a = "/ws/a".to_string();
        let b = "/ws/b".to_string();
        for (source, roots, kind, expected) in [
            (
                "tokens",
                vec![a.clone(), b.clone()],
                SassDirectiveV0::Module,
                Some(files[0]),
            ),
            (
                "tokens",
                vec![a.clone(), b.clone()],
                SassDirectiveV0::LegacyImport,
                Some(files[2]),
            ),
            (
                "tokens",
                vec![b.clone(), a.clone()],
                SassDirectiveV0::Module,
                Some(files[3]),
            ),
            ("tokens", vec![], SassDirectiveV0::Module, None),
            ("./Theme", vec![], SassDirectiveV0::Module, None),
            (
                "./Theme.module",
                vec![],
                SassDirectiveV0::Module,
                Some(files[5]),
            ),
            (
                "index/",
                vec![a.clone()],
                SassDirectiveV0::Module,
                Some(files[4]),
            ),
            (
                "tokens.css",
                vec![a.clone()],
                SassDirectiveV0::Module,
                Some(files[1]),
            ),
        ] {
            let resolver = SassResolverV0 {
                load_paths: Some(&roots),
                ..Default::default()
            };
            let at = "/ws/src/main.scss";
            let disk = SourceStyleViewV0::frozen(files, &[]);
            let route = resolver.resolve_in_view(at, source, kind, &disk);
            let graph = resolver.resolve_in_graph(at, source, kind, &available, Some(&index));
            assert_eq!(
                route.resolution.resolved_style_path.as_deref(),
                expected,
                "{source} {roots:?} {kind:?}"
            );
            assert_eq!(
                graph.resolution.resolved_style_path,
                route.resolution.resolved_style_path
            );
            assert_eq!(graph.resolution.candidates, route.resolution.candidates);
            if expected == Some(files[0]) {
                for path in [
                    "/ws/src/tokens.scss",
                    "/ws/a/tokens.sass",
                    "/ws/a/_tokens.scss",
                ] {
                    assert!(route.resolution.candidates.iter().any(|s| s == path));
                }
                assert!(
                    !route
                        .resolution
                        .candidates
                        .iter()
                        .any(|s| s.starts_with("/ws/b/"))
                );
            }
        }
        let roots = [a, b];
        let resolver = SassResolverV0 {
            load_paths: Some(&roots),
            ..Default::default()
        };
        let select = |file| {
            resolver.resolve_in_view(
                "/ws/src/main.scss",
                "tokens",
                SassDirectiveV0::Module,
                &SourceStyleViewV0::frozen(files.into_iter().chain([file]), &[]),
            )
        };
        let collision = select("/ws/a/tokens.sass");
        assert_eq!(collision.resolution.resolved_style_path, None);
        assert_eq!(collision.ambiguous, ["/ws/a/tokens.sass", files[0]]);
        assert_eq!(
            select("/ws/src/tokens.css")
                .resolution
                .resolved_style_path
                .as_deref(),
            Some("/ws/src/tokens.css")
        );
    }
}
