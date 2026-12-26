use super::*;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use omena_query_transform_runner::{
    TransformClassNameRewriteV0, TransformCssModuleComposesResolutionV0,
};
use omena_syntax::ident::decode_css_identifier_escapes;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::{Path, PathBuf},
};

const CSS_MODULE_TOKEN_HASH_WIDTH_V0: usize = 6;

pub(in crate::style) fn module_instance_key_relative_to_root(
    module_instance: &omena_parser::ModuleInstanceKeyV0,
    workspace_root: &str,
) -> Result<omena_parser::ModuleInstanceKeyV0, String> {
    if workspace_root.trim().is_empty() {
        return Err(
            "CSS Modules token identity requires a non-empty caller workspace root".to_string(),
        );
    }
    let normalized_root = crate::types::normalize_omena_query_style_path(workspace_root);
    let normalized_root = if normalized_root.is_empty() {
        ".".to_string()
    } else {
        normalized_root
    };
    let normalized_module =
        crate::types::normalize_omena_query_style_path(module_instance.module().as_str());
    let module_is_absolute = normalized_module.starts_with('/')
        || normalized_module
            .as_bytes()
            .get(1)
            .is_some_and(|separator| *separator == b':');
    let relative_module = if module_is_absolute {
        let module_path = Path::new(&normalized_module);
        let relative = module_path
            .strip_prefix(Path::new(&normalized_root))
            .ok()
            .map(Path::to_path_buf)
            .or_else(|| {
                workspace_root_link_target(&normalized_root).and_then(|link_target| {
                    module_path
                        .strip_prefix(link_target)
                        .ok()
                        .map(Path::to_path_buf)
                })
            });
        let relative = if let Some(relative) = relative {
            relative
        } else {
            let canonical_root = canonicalize_path_allowing_missing_tail(&normalized_root)?;
            let canonical_module = canonicalize_path_allowing_missing_tail(&normalized_module)?;
            canonical_module
                .strip_prefix(&canonical_root)
                .map(Path::to_path_buf)
                .map_err(|_| {
                    format!(
                        "CSS Modules token identity module {normalized_module:?} is outside caller workspace root {normalized_root:?}"
                    )
                })?
        };
        crate::types::normalize_omena_query_style_path(relative.to_string_lossy().as_ref())
    } else {
        if normalized_module == ".." || normalized_module.starts_with("../") {
            return Err(format!(
                "CSS Modules token identity module {normalized_module:?} escapes caller workspace root {normalized_root:?}"
            ));
        }
        normalized_module
    };
    if relative_module.is_empty() {
        return Err(format!(
            "CSS Modules token identity module {:?} resolves to the caller workspace root",
            module_instance.module().as_str()
        ));
    }
    let canonical = omena_resolver::canonicalize_module_id_v0(relative_module.as_str());
    Ok(omena_parser::ModuleInstanceKeyV0::new(
        omena_parser::ModuleIdV0::try_parse_canonical(canonical.canonical_id())
            .map_err(|error| error.to_string())?,
        module_instance.configuration().clone(),
    ))
}

fn workspace_root_link_target(path: &str) -> Option<PathBuf> {
    let target = std::fs::read_link(path).ok()?;
    let target = if target.is_absolute() {
        target
    } else {
        Path::new(path).parent()?.join(target)
    };
    Some(PathBuf::from(
        crate::types::normalize_omena_query_style_path(target.to_string_lossy().as_ref()),
    ))
}

fn canonicalize_path_allowing_missing_tail(path: &str) -> Result<PathBuf, String> {
    let input = Path::new(path);
    let mut existing = input;
    let mut missing = Vec::<OsString>::new();
    while !existing.exists() {
        let name = existing.file_name().ok_or_else(|| {
            format!("CSS Modules token identity path {path:?} has no canonical filesystem root")
        })?;
        missing.push(name.to_os_string());
        existing = existing.parent().ok_or_else(|| {
            format!("CSS Modules token identity path {path:?} has no canonical parent")
        })?;
    }
    let mut canonical = std::fs::canonicalize(existing).map_err(|error| {
        format!("CSS Modules token identity could not canonicalize {path:?}: {error}")
    })?;
    for component in missing.iter().rev() {
        canonical.push(component);
    }
    Ok(canonical)
}

pub(in crate::style) fn derive_class_name_rewrites_for_transform_context(
    entry: &OmenaQueryStyleFactEntry,
) -> Vec<TransformClassNameRewriteV0> {
    let canonical_module = omena_resolver::canonicalize_module_id_v0(
        crate::types::normalize_omena_query_style_path(entry.style_path.as_str()).as_str(),
    );
    let module_instance = omena_parser::ModuleInstanceKeyV0::unconfigured(
        omena_parser::ModuleIdV0::from_resolved_canonical(canonical_module.canonical_id()),
    );
    derive_class_name_rewrites_for_module_instance(entry, &module_instance)
}

pub(in crate::style) fn derive_class_name_rewrites_for_module_instance(
    entry: &OmenaQueryStyleFactEntry,
    module_instance: &omena_parser::ModuleInstanceKeyV0,
) -> Vec<TransformClassNameRewriteV0> {
    if !style_path_is_css_module_path(entry.style_path.as_str()) {
        return Vec::new();
    }

    let mut unique_class_names: Vec<String> = Vec::new();
    for name in &entry.facts.class_selector_names {
        if !unique_class_names.contains(name) {
            unique_class_names.push(name.clone());
        }
    }

    unique_class_names
        .into_iter()
        .map(|name| TransformClassNameRewriteV0 {
            original_name: name.clone(),
            rewritten_name: stable_transform_context_class_rewrite(module_instance, &name),
        })
        .collect()
}

pub(super) fn derive_css_module_composes_resolutions_for_transform_context(
    entry: &OmenaQueryStyleFactEntry,
    composes_graph: &omena_semantic::SemanticGraphV0,
) -> Vec<TransformCssModuleComposesResolutionV0> {
    let mut resolutions = BTreeMap::<String, BTreeSet<String>>::new();

    for edge in &entry.facts.css_module_composes_edges {
        for owner in &edge.owner_selector_names {
            let exports = resolutions.entry(owner.clone()).or_default();
            exports.insert(owner.clone());
            for target in &edge.target_names {
                exports.insert(target.clone());
            }
            for target in css_module_composes_closure_for_context(
                composes_graph,
                entry.style_path.as_str(),
                owner,
            ) {
                exports.insert(target);
            }
        }
    }

    resolutions
        .into_iter()
        .map(
            |(local_class_name, exported_class_names)| TransformCssModuleComposesResolutionV0 {
                local_class_name,
                exported_class_names: exported_class_names.into_iter().collect(),
            },
        )
        .collect()
}

pub(in crate::style) fn style_path_is_css_module_path(style_path: &str) -> bool {
    let file_name = style_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(style_path)
        .to_ascii_lowercase();
    let Some((stem, extension)) = file_name.rsplit_once('.') else {
        return false;
    };
    matches!(extension, "css" | "scss" | "sass" | "less") && stem.ends_with(".module")
}

fn css_module_composes_closure_for_context(
    graph: &omena_semantic::SemanticGraphV0,
    style_path: &str,
    selector_name: &str,
) -> BTreeSet<String> {
    let root = usage_key(style_path, selector_name);
    graph
        .composed_exports(root)
        .into_iter()
        .map(|(_, name)| name.to_owned())
        .collect()
}

fn stable_transform_context_class_rewrite(
    module_instance: &omena_parser::ModuleInstanceKeyV0,
    name: &str,
) -> String {
    let canonical_name = decode_css_identifier_escapes(name);
    let sanitized = canonical_name
        .as_ref()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    let sanitized = if sanitized.is_empty() {
        "class"
    } else {
        sanitized.as_str()
    };
    let mut digest = Sha256::new();
    digest.update(module_instance.module().as_str().as_bytes());
    let configuration = module_instance.configuration().as_str();
    if configuration != omena_parser::ConfigurationHashV0::NONE {
        // 0xff cannot occur in UTF-8. Frame the configuration (including
        // embedded NULs) without changing unconfigured token bytes.
        digest.update([0xff]);
        digest.update((configuration.len() as u64).to_be_bytes());
        digest.update(configuration.as_bytes());
    }
    digest.update([0]);
    digest.update(name.as_bytes());
    let hash = URL_SAFE_NO_PAD.encode(digest.finalize());
    format!("_{}_{}", &hash[..CSS_MODULE_TOKEN_HASH_WIDTH_V0], sanitized)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs as unix_fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn caller_relative_projection_preserves_instance_config_and_default_tokens()
    -> Result<(), String> {
        use omena_parser::{ConfigurationHashV0, ModuleIdV0, ModuleInstanceKeyV0};
        let key = |path: &str, config: &str| {
            ModuleInstanceKeyV0::new(ModuleIdV0::new(path), ConfigurationHashV0::new(config))
        };
        let token = |k: &ModuleInstanceKeyV0| stable_transform_context_class_rewrite(k, "btn");
        let rel = key("src/a.module.css", "with:blue");
        let abs = key("/app/src/a.module.css", "with:blue");
        let projected = module_instance_key_relative_to_root(&abs, "/app")?;
        assert_eq!(projected, rel);
        assert_eq!(token(&projected), token(&rel));
        assert_ne!(token(&rel), token(&key("src/a.module.css", "with:red")));
        let default = ModuleInstanceKeyV0::unconfigured(rel.module().clone());
        let legacy = URL_SAFE_NO_PAD.encode(Sha256::digest(b"src/a.module.css\0btn"));
        assert_eq!(
            token(&default),
            format!("_{}_btn", &legacy[..CSS_MODULE_TOKEN_HASH_WIDTH_V0])
        );
        assert_ne!(token(&default), token(&rel));
        Ok(())
    }

    #[test]
    fn token_integrity_workspace_path_shape_matrix_is_explicit()
    -> Result<(), Box<dyn std::error::Error>> {
        struct PathShape {
            name: &'static str,
            root: PathBuf,
            module: PathBuf,
            expected: Result<&'static str, &'static str>,
        }

        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let fixture_root = std::env::temp_dir().join(format!(
            "omena-query-module-identity-matrix-{}-{unique}",
            std::process::id()
        ));
        let real_root = fixture_root.join("real-workspace");
        let symlink_root = fixture_root.join("workspace-link");
        let module_path = real_root.join("src/card.module.css");
        fs::create_dir_all(module_path.parent().ok_or("module parent is absent")?)?;
        fs::write(&module_path, ".card {}")?;
        unix_fs::symlink(&real_root, &symlink_root)?;

        let external_root = fixture_root.join("external");
        fs::create_dir_all(&external_root)?;
        let external_module = external_root.join("pkg.module.css");
        fs::write(&external_module, ".pkg {}")?;
        let external_link = real_root.join("linked-external");
        unix_fs::symlink(&external_root, &external_link)?;

        let canonical_alias_module = fixture_root.join("canonical-alias.module.css");
        unix_fs::symlink(&module_path, &canonical_alias_module)?;
        let double_path_alias = real_root.join("double-path.module.css");
        unix_fs::symlink(&module_path, &double_path_alias)?;

        let internal_directory = real_root.join("components");
        fs::create_dir_all(&internal_directory)?;
        let internal_module = internal_directory.join("button.module.css");
        fs::write(&internal_module, ".button {}")?;
        let internal_alias = real_root.join("components-alias");
        unix_fs::symlink(&internal_directory, &internal_alias)?;

        let private_root = fixture_root.join("private");
        let private_workspace = private_root.join("workspace");
        let private_module = private_workspace.join("src/macos.module.css");
        fs::create_dir_all(
            private_module
                .parent()
                .ok_or("private module parent is absent")?,
        )?;
        fs::write(&private_module, ".macos {}")?;
        let var_alias = fixture_root.join("var");
        unix_fs::symlink(&private_root, &var_alias)?;

        let canonical_real_root = fs::canonicalize(&real_root)?;
        let canonical_private_workspace = fs::canonicalize(&private_workspace)?;
        // Extend this table for new path shapes instead of adding one-off tests.
        let cases = [
            PathShape {
                name: "A symlink root",
                root: symlink_root,
                module: module_path.clone(),
                expected: Ok("src/card.module.css"),
            },
            PathShape {
                name: "B root-internal link to outside",
                root: real_root.clone(),
                module: external_link.join("pkg.module.css"),
                expected: Ok("linked-external/pkg.module.css"),
            },
            PathShape {
                name: "C canonical root with alias module",
                root: canonical_real_root,
                module: canonical_alias_module,
                expected: Ok("src/card.module.css"),
            },
            PathShape {
                name: "D1 same file through root-internal alias",
                root: real_root.clone(),
                module: double_path_alias.clone(),
                expected: Ok("double-path.module.css"),
            },
            PathShape {
                name: "D2 same file through real path",
                root: real_root.clone(),
                module: module_path.clone(),
                expected: Ok("src/card.module.css"),
            },
            PathShape {
                name: "F root-internal directory alias",
                root: real_root,
                module: internal_alias.join("button.module.css"),
                expected: Ok("components-alias/button.module.css"),
            },
            PathShape {
                name: "G canonical macOS root with var alias module",
                root: canonical_private_workspace,
                module: var_alias.join("workspace/src/macos.module.css"),
                expected: Ok("src/macos.module.css"),
            },
        ];

        assert_eq!(
            fs::canonicalize(&double_path_alias)?,
            fs::canonicalize(&module_path)?
        );

        let mut failures = Vec::<String>::new();
        let mut observed = BTreeMap::<&str, String>::new();
        for case in cases {
            let actual = module_instance_key_relative_to_root(
                &omena_parser::ModuleInstanceKeyV0::unconfigured(omena_parser::ModuleIdV0::new(
                    case.module.to_string_lossy(),
                )),
                case.root.to_string_lossy().as_ref(),
            )
            .map(|identity| identity.module().as_str().to_string());
            match (case.expected, actual) {
                (Ok(expected), Ok(actual)) if actual == expected => {
                    println!("{} => Ok({actual:?})", case.name);
                    observed.insert(case.name, actual);
                }
                (Err(expected), Err(actual)) if actual.contains(expected) => {
                    println!("{} => Err({actual:?})", case.name);
                }
                (expected, actual) => failures.push(format!(
                    "{}: expected {expected:?}, got {actual:?}",
                    case.name
                )),
            }
        }

        match (
            observed.get("D1 same file through root-internal alias"),
            observed.get("D2 same file through real path"),
        ) {
            (Some(d1), Some(d2)) if d1 != d2 => {
                let d1 = omena_parser::ModuleInstanceKeyV0::unconfigured(
                    omena_parser::ModuleIdV0::new(d1),
                );
                let d2 = omena_parser::ModuleInstanceKeyV0::unconfigured(
                    omena_parser::ModuleIdV0::new(d2),
                );
                let d1_token = stable_transform_context_class_rewrite(&d1, "card");
                let d2_token = stable_transform_context_class_rewrite(&d2, "card");
                println!("D1/D2 same-canonical-file tokens => {d1_token:?} / {d2_token:?}");
                if d1_token == d2_token {
                    failures
                        .push("D1/D2 distinct identities must produce distinct tokens".to_string());
                }
            }
            (Some(_), Some(_)) => {
                failures.push("D1/D2 must pin distinct caller-visible identities".to_string());
            }
            _ => {}
        }

        fs::remove_dir_all(&fixture_root).ok();
        assert!(
            failures.is_empty(),
            "workspace path-shape matrix failures:\n{}",
            failures.join("\n")
        );
        Ok(())
    }
}
