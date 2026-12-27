use globset::GlobBuilder;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use super::{
    persona::persona_preset_source,
    report::OmenaConfigReport,
    schema::{OmenaConfig, OmenaTranslationValidationMode},
};

use omena_query::config_chain::{
    self, ResolutionInput, canonical_existing_path, merge_config_values,
};
#[derive(Debug, Clone)]
pub(super) struct ResolvedConfigDocument {
    pub(super) config: OmenaConfig,
    pub(super) reports: Vec<OmenaConfigReport>,
    pub(super) config_content_digest: String,
}

pub(super) fn resolve_config_document(
    config_path: &Path,
    target_path: &Path,
) -> Result<ResolvedConfigDocument, String> {
    resolve_config_document_with_env(config_path, target_path, &|name| std::env::var(name).ok())
}

fn resolve_config_document_with_env(
    config_path: &Path,
    target_path: &Path,
    env_lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<ResolvedConfigDocument, String> {
    let config_path = canonical_existing_path(config_path)?;
    let target_path = absolute_path(target_path)?;
    let mut inputs = Vec::new();
    let mut env_values = BTreeMap::new();
    let mut value = config_chain::resolve_config_chain(
        &config_path,
        config_chain::ConfigProjection::Full,
        &mut inputs,
        &mut env_values,
        env_lookup,
        &persona_preset_source,
        &mut |_| {},
    )?;

    apply_matching_overrides(&mut value, &config_path, &target_path)?;
    apply_editorconfig_defaults(&mut value, &target_path, &mut inputs)?;

    let (config, unknown_paths) = deserialize_config(&value, &config_path)?;
    let mut reports = unknown_paths
        .into_iter()
        .map(OmenaConfigReport::unknown)
        .collect::<Vec<_>>();
    append_not_yet_consumed_reports(&value, &config, &mut reports);
    reports.sort_by(|left, right| {
        (left.kind.as_str(), left.path.as_str()).cmp(&(right.kind.as_str(), right.path.as_str()))
    });

    let config_content_digest =
        digest_resolution(&config_path, &target_path, &value, &inputs, &env_values)?;
    Ok(ResolvedConfigDocument {
        config,
        reports,
        config_content_digest,
    })
}

fn apply_matching_overrides(
    value: &mut Value,
    config_path: &Path,
    target_path: &Path,
) -> Result<(), String> {
    let overrides = value
        .get("overrides")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let config_dir = config_path.parent().unwrap_or_else(|| Path::new("."));
    let relative_target = target_path.strip_prefix(config_dir).unwrap_or(target_path);

    for (index, override_value) in overrides.into_iter().enumerate() {
        let patterns = override_patterns(&override_value).ok_or_else(|| {
            format!("Omena config override {index} must declare pattern or patterns")
        })?;
        let mut matched = false;
        for pattern in &patterns {
            matched |= glob_matches(pattern, relative_target)?;
        }
        if !matched {
            continue;
        }
        let mut overlay = override_value;
        if let Some(object) = overlay.as_object_mut() {
            object.remove("pattern");
            object.remove("patterns");
        }
        merge_config_values(value, overlay);
    }
    Ok(())
}

fn override_patterns(value: &Value) -> Option<Vec<String>> {
    let patterns = value.get("patterns").or_else(|| value.get("pattern"))?;
    match patterns {
        Value::String(pattern) => Some(vec![pattern.clone()]),
        Value::Array(patterns) => patterns
            .iter()
            .map(|pattern| pattern.as_str().map(ToOwned::to_owned))
            .collect(),
        _ => None,
    }
}

fn glob_matches(pattern: &str, path: &Path) -> Result<bool, String> {
    let normalized = path.to_string_lossy().replace('\\', "/");
    let candidate = if pattern.contains('/') {
        normalized.as_str()
    } else {
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(normalized.as_str())
    };
    let glob = GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map_err(|error| format!("invalid Omena config glob `{pattern}`: {error}"))?;
    Ok(glob.compile_matcher().is_match(candidate))
}

fn apply_editorconfig_defaults(
    value: &mut Value,
    target_path: &Path,
    inputs: &mut Vec<ResolutionInput>,
) -> Result<(), String> {
    let mut files = Vec::new();
    let mut current = target_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    loop {
        let candidate = current.join(".editorconfig");
        if candidate.is_file() {
            let source = fs::read(&candidate)
                .map_err(|error| format!("failed to read {}: {error}", candidate.display()))?;
            let is_root = editorconfig_declares_root(&source);
            files.push((candidate, source));
            if is_root {
                break;
            }
        }
        if !current.pop() {
            break;
        }
    }
    files.reverse();

    let mut indent_width = None;
    let mut line_width = None;
    for (path, source) in files {
        let source_text = std::str::from_utf8(&source)
            .map_err(|error| format!("{} is not valid UTF-8: {error}", path.display()))?;
        let relative_target = target_path
            .strip_prefix(path.parent().unwrap_or_else(|| Path::new(".")))
            .unwrap_or(target_path);
        let values = parse_editorconfig_values(source_text, relative_target)?;
        if values.indent_width.is_some() {
            indent_width = values.indent_width;
        }
        if values.line_width.is_some() {
            line_width = values.line_width;
        }
        inputs.push(ResolutionInput {
            kind: "editorconfig",
            path,
            content: source,
        });
    }

    if indent_width.is_none() && line_width.is_none() {
        return Ok(());
    }

    let root = value
        .as_object_mut()
        .ok_or_else(|| "Omena config root must be a table".to_string())?;
    let format = root
        .entry("format".to_string())
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "Omena config format must be a table".to_string())?;
    if !format.contains_key("indentWidth")
        && let Some(width) = indent_width
    {
        format.insert("indentWidth".to_string(), Value::from(width));
    }
    if !format.contains_key("lineWidth")
        && let Some(width) = line_width
    {
        format.insert("lineWidth".to_string(), Value::from(width));
    }
    Ok(())
}

#[derive(Default)]
struct EditorConfigValues {
    indent_width: Option<u8>,
    line_width: Option<u16>,
}

fn parse_editorconfig_values(source: &str, target: &Path) -> Result<EditorConfigValues, String> {
    let mut values = EditorConfigValues::default();
    let mut active = false;
    for raw_line in source.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            active = glob_matches(section, target)?;
            continue;
        }
        if !active {
            continue;
        }
        let Some((key, raw_value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "indent_size" => {
                values.indent_width = raw_value.trim().parse::<u8>().ok();
            }
            "max_line_length" => {
                values.line_width = raw_value.trim().parse::<u16>().ok();
            }
            _ => {}
        }
    }
    Ok(values)
}

fn editorconfig_declares_root(source: &[u8]) -> bool {
    std::str::from_utf8(source).is_ok_and(|source| {
        source.lines().any(|line| {
            line.split_once('=').is_some_and(|(key, value)| {
                key.trim() == "root" && value.trim().eq_ignore_ascii_case("true")
            })
        })
    })
}

fn deserialize_config(
    value: &Value,
    config_path: &Path,
) -> Result<(OmenaConfig, Vec<String>), String> {
    let source = serde_json::to_string(value).map_err(|error| {
        format!(
            "failed to normalize Omena config {}: {error}",
            config_path.display()
        )
    })?;
    let mut deserializer = serde_json::Deserializer::from_str(&source);
    let mut unknown = BTreeSet::new();
    let config = serde_ignored::deserialize(&mut deserializer, |path| {
        unknown.insert(path.to_string());
    })
    .map_err(|error| {
        format!(
            "failed to decode Omena config {}: {error}",
            config_path.display()
        )
    })?;
    Ok((config, unknown.into_iter().collect()))
}

fn append_not_yet_consumed_reports(
    value: &Value,
    config: &OmenaConfig,
    reports: &mut Vec<OmenaConfigReport>,
) {
    if value.get("modules").is_some() {
        reports.push(OmenaConfigReport::not_yet_consumed(
            "modules",
            "the `modules` section is typed and retained but its product semantics are not wired yet",
        ));
    }
    if config.sass.sif.is_some() {
        reports.push(OmenaConfigReport::not_yet_consumed(
            "sass.sif",
            "the `[sass].oracle` setting selects the compile authority, but automatic SIF emission is not wired yet",
        ));
    }
    if !config.intelligence.tailwind.class_functions.is_empty() {
        reports.push(OmenaConfigReport::not_yet_consumed(
            "intelligence.tailwind.classFunctions",
            "custom class-function discovery is retained but utility config ingestion currently consumes static class attributes and known class utilities",
        ));
    }
    if config.verify.translation_validation == OmenaTranslationValidationMode::Staged {
        reports.push(OmenaConfigReport::not_yet_consumed(
            "verify.translationValidation",
            format!(
                "{} translation validation awaits an engine-owned observation-equality report arm",
                config.verify.translation_validation.as_str()
            ),
        ));
    }
    if config.ci.precision_regression.is_some() {
        reports.push(OmenaConfigReport::not_yet_consumed(
            "ci.precisionRegression",
            "the CI surface reports this policy as not yet available until a persisted workspace precision comparison is wired",
        ));
    }
    if config.ci.transform_rejection.is_some() {
        reports.push(OmenaConfigReport::not_yet_consumed(
            "ci.transformRejection",
            "the CI surface reports this policy as not yet available until a workspace transform-rejection aggregate is wired",
        ));
    }
}

fn digest_resolution(
    config_path: &Path,
    target_path: &Path,
    value: &Value,
    inputs: &[ResolutionInput],
    env_values: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let digest_root = config_path.parent().unwrap_or_else(|| Path::new("."));
    digest_part(
        &mut hasher,
        "selected-config-path",
        stable_digest_path(digest_root, config_path).as_bytes(),
    );
    digest_part(
        &mut hasher,
        "target-path",
        stable_digest_path(digest_root, target_path).as_bytes(),
    );
    for input in inputs {
        digest_part(
            &mut hasher,
            input.kind,
            stable_digest_path(digest_root, &input.path).as_bytes(),
        );
        digest_part(&mut hasher, "content", &input.content);
    }
    for (name, value) in env_values {
        digest_part(&mut hasher, "environment-name", name.as_bytes());
        digest_part(&mut hasher, "environment-value", value.as_bytes());
    }
    let normalized = serde_json::to_vec(value)
        .map_err(|error| format!("failed to serialize resolved Omena config: {error}"))?;
    digest_part(&mut hasher, "resolved-config", &normalized);
    let mut encoded = String::with_capacity(64);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in hasher.finalize() {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    Ok(encoded)
}

fn stable_digest_path(root: &Path, path: &Path) -> String {
    relative_path(root, path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let from_components = from.components().collect::<Vec<_>>();
    let to_components = to.components().collect::<Vec<_>>();
    let common = from_components
        .iter()
        .zip(&to_components)
        .take_while(|(left, right)| left == right)
        .count();
    let mut relative = PathBuf::new();
    for _ in &from_components[common..] {
        relative.push("..");
    }
    for component in &to_components[common..] {
        relative.push(component.as_os_str());
    }
    if relative.as_os_str().is_empty() {
        relative.push(".");
    }
    relative
}

fn digest_part(hasher: &mut Sha256, label: &str, bytes: &[u8]) {
    hasher.update((label.len() as u64).to_le_bytes());
    hasher.update(label.as_bytes());
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn absolute_path(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .map_err(|error| format!("failed to read current directory: {error}"))?
    };
    if absolute.exists() {
        fs::canonicalize(&absolute)
            .map_err(|error| format!("failed to resolve {}: {error}", absolute.display()))
    } else {
        Ok(absolute)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::persona::PERSONA_PRESET_IDS;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn committed_persona_presets_load_through_config_authority() -> Result<(), String> {
        let persona_manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../persona-presets.json"))
                .map_err(|error| error.to_string())?;
        let manifest_presets = persona_manifest
            .get("presets")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| "persona manifest must contain a preset array".to_string())?;
        let root = temp_dir("persona-presets");
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let target = root.join("app.module.scss");
        fs::write(&target, ".app {}\n").map_err(|error| error.to_string())?;
        let inject_unknown =
            std::env::var("OMENA_PERSONA_PRESET_TEST_INJECT_UNKNOWN_CONFIG").as_deref() == Ok("1");
        let mut digests = BTreeSet::new();

        for (index, id) in PERSONA_PRESET_IDS.iter().enumerate() {
            let config_path = root.join("omena.toml");
            let injected = if inject_unknown && index == 0 {
                "\n[lint]\nprofileTypo = true\n"
            } else {
                ""
            };
            fs::write(
                &config_path,
                format!("extends = \"omena:{id}\"\n{injected}"),
            )
            .map_err(|error| error.to_string())?;
            let resolved = resolve_config_document(&config_path, &target)?;
            assert!(
                resolved.config.sass.load_paths.is_none(),
                "a preset adding load paths must also be available to editor resolution"
            );
            assert!(
                resolved
                    .reports
                    .iter()
                    .all(|report| report.kind.as_str() != "unknownKey"),
                "persona preset {id} introduced an unknown config key: {:?}",
                resolved.reports
            );
            let manifest_preset = manifest_presets
                .iter()
                .find(|preset| preset.get("id").and_then(serde_json::Value::as_str) == Some(id))
                .ok_or_else(|| format!("persona manifest is missing {id}"))?;
            let declared_gaps = manifest_preset
                .get("configGaps")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| format!("persona preset {id} must declare config gaps"))?
                .iter()
                .filter_map(|gap| gap.get("path").and_then(serde_json::Value::as_str))
                .collect::<BTreeSet<_>>();
            let observed_gaps = resolved
                .reports
                .iter()
                .filter(|report| report.kind.as_str() == "notYetConsumed")
                .map(|report| report.path.as_str())
                .collect::<BTreeSet<_>>();
            assert_eq!(
                observed_gaps, declared_gaps,
                "persona preset {id} must disclose every loader-observed config gap"
            );
            assert_eq!(
                resolved.config.extends,
                [PathBuf::from(format!("omena:{id}"))]
            );
            assert!(digests.insert(resolved.config_content_digest));
        }

        assert_eq!(digests.len(), PERSONA_PRESET_IDS.len());
        cleanup(&root);
        Ok(())
    }

    #[test]
    fn unknown_persona_preset_fails_closed() -> Result<(), String> {
        let root = temp_dir("unknown-persona-preset");
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let target = root.join("a.css");
        fs::write(&target, ".a {}\n").map_err(|error| error.to_string())?;
        fs::write(
            root.join("omena.toml"),
            "extends = \"omena:not-registered\"\n",
        )
        .map_err(|error| error.to_string())?;
        let error = match resolve_config_document(&root.join("omena.toml"), &target) {
            Ok(_) => return Err("unknown persona presets must fail closed".to_string()),
            Err(error) => error,
        };
        assert!(error.contains("unknown Omena persona preset `not-registered`"));
        cleanup(&root);
        Ok(())
    }

    #[test]
    fn extends_overrides_editorconfig_and_environment_affect_resolution() -> Result<(), String> {
        let root = temp_dir("resolution");
        let source_dir = root.join("src");
        fs::create_dir_all(&source_dir).map_err(|error| error.to_string())?;
        fs::write(
            root.join("base.toml"),
            "[format]\nlineWidth = 80\n[build]\noutput = \"base.css\"\n",
        )
        .map_err(|error| error.to_string())?;
        fs::write(
            root.join("omena.toml"),
            "extends = \"./base.toml\"\n[format]\nmode = \"stable\"\n[build]\noutput = \"${OUT_DIR}/app.css\"\n[[overrides]]\npattern = \"*.scss\"\n[overrides.format]\nlineWidth = 120\n",
        )
        .map_err(|error| error.to_string())?;
        fs::write(
            root.join(".editorconfig"),
            "root = true\n[*]\nindent_size = 4\nmax_line_length = 90\n",
        )
        .map_err(|error| error.to_string())?;
        let target = source_dir.join("app.scss");
        fs::write(&target, ".a {}\n").map_err(|error| error.to_string())?;

        let loaded =
            resolve_config_document_with_env(&root.join("omena.toml"), &target, &|name| {
                (name == "OUT_DIR").then(|| "dist".to_string())
            })?;
        assert_eq!(loaded.config.format.mode.as_deref(), Some("stable"));
        assert_eq!(loaded.config.format.line_width, Some(120));
        assert_eq!(loaded.config.format.indent_width, Some(4));
        assert_eq!(
            loaded.config.build.output,
            Some(PathBuf::from("dist/app.css"))
        );
        assert_eq!(loaded.config_content_digest.len(), 64);
        cleanup(&root);
        Ok(())
    }

    #[test]
    fn extends_cycle_and_undefined_environment_fail_closed() -> Result<(), String> {
        let root = temp_dir("fail-closed");
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let target = root.join("a.css");
        fs::write(&target, ".a {}\n").map_err(|error| error.to_string())?;
        fs::write(root.join("a.toml"), "extends = \"b.toml\"\n")
            .map_err(|error| error.to_string())?;
        fs::write(root.join("b.toml"), "extends = \"a.toml\"\n")
            .map_err(|error| error.to_string())?;
        let cycle = resolve_config_document_with_env(&root.join("a.toml"), &target, &|_| None);
        assert!(cycle.is_err_and(|error| error.contains("extends cycle")));

        fs::write(
            root.join("omena.toml"),
            "[build]\noutput = \"${MISSING}/app.css\"\n",
        )
        .map_err(|error| error.to_string())?;
        let missing =
            resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| None);
        assert!(
            missing.is_err_and(|error| error.contains("MISSING") && error.contains("not defined"))
        );

        fs::write(
            root.join("omena.toml"),
            "extends = \"https://example.invalid/base.toml\"\n",
        )
        .map_err(|error| error.to_string())?;
        let remote = resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| None);
        assert!(remote.is_err_and(|error| error.contains("remote Omena config extends")));
        cleanup(&root);
        Ok(())
    }

    #[test]
    fn unknown_and_unconsumed_fields_are_reported() -> Result<(), String> {
        let root = temp_dir("reports");
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let target = root.join("a.css");
        fs::write(&target, ".a {}\n").map_err(|error| error.to_string())?;
        fs::write(
            root.join("omena.toml"),
            "[lint]\nprofile = \"recommended\"\nprofileTypo = true\n[verify]\ntranslationValidation = \"staged\"\n",
        )
        .map_err(|error| error.to_string())?;
        let loaded =
            resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| None)?;
        assert!(loaded.reports.iter().any(|report| {
            report.kind.as_str() == "unknownKey" && report.path.contains("profileTypo")
        }));
        assert!(
            !loaded.reports.iter().any(|report| {
                report.kind.as_str() == "notYetConsumed" && report.path == "lint"
            })
        );
        assert!(loaded.reports.iter().any(|report| {
            report.kind.as_str() == "notYetConsumed"
                && report.path == "verify.translationValidation"
        }));
        assert!(
            !loaded.reports.iter().any(|report| {
                report.kind.as_str() == "notYetConsumed" && report.path == "format"
            })
        );
        cleanup(&root);
        Ok(())
    }

    #[test]
    fn complete_product_schema_is_typed_without_unknown_fields() -> Result<(), String> {
        let root = temp_dir("complete-schema");
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let target = root.join("a.css");
        fs::write(&target, ".a {}\n").map_err(|error| error.to_string())?;
        fs::write(
            root.join("omena.toml"),
            r#"
[workspace]
roots = ["packages/*"]
[workspace.session]
enabled = true
idleTimeoutMs = 60000
requestDeadlineMs = 5000
maxResponseBytes = 1048576
[style]
languages = ["css", "scss", "sass", "less"]
sourceLanguages = ["typescriptreact", "vue", "svelte", "astro"]
[lint]
profile = "recommended"
stylelintCompat = true
[format]
mode = "stable"
lineWidth = 100
[minify]
profile = "semantic"
target = "last 2 versions"
[modules]
typedDefinitions = true
hashStrategy = "stable"
include = ["src/**/*.module.css", "src/**/*.module.scss"]
declarationDir = "generated/types"
interfaceFile = "generated/modules.json"
[sass]
oracle = "dart-sass"
sif = true
[intelligence.tailwind]
enabled = true
classFunctions = ["clsx", "cva", "tw"]
configPath = "config/tailwind.workspace.ts"
[verify]
evidence = "required"
translationValidation = "staged"
externalCorpus = "advisory"
[ci]
precisionRegression = "warn"
transformRejection = "error"
"#,
        )
        .map_err(|error| error.to_string())?;

        let loaded =
            resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| None)?;
        assert_eq!(loaded.config.workspace.roots, ["packages/*"]);
        assert_eq!(loaded.config.workspace.session.enabled, Some(true));
        assert_eq!(
            loaded.config.workspace.session.idle_timeout_ms,
            Some(60_000)
        );
        assert_eq!(
            loaded.config.workspace.session.request_deadline_ms,
            Some(5_000)
        );
        assert_eq!(
            loaded.config.workspace.session.max_response_bytes,
            Some(1_048_576)
        );
        assert_eq!(loaded.config.style.languages.len(), 4);
        assert_eq!(loaded.config.lint.profile.as_deref(), Some("recommended"));
        assert_eq!(loaded.config.format.line_width, Some(100));
        assert_eq!(loaded.config.minify.profile.as_deref(), Some("semantic"));
        assert_eq!(loaded.config.modules.typed_definitions, Some(true));
        assert_eq!(loaded.config.modules.include.len(), 2);
        assert_eq!(
            loaded.config.modules.declaration_dir.as_deref(),
            Some(std::path::Path::new("generated/types"))
        );
        assert_eq!(
            loaded.config.modules.interface_file.as_deref(),
            Some(std::path::Path::new("generated/modules.json"))
        );
        assert_eq!(loaded.config.sass.oracle.as_deref(), Some("dart-sass"));
        assert!(loaded.reports.iter().any(|report| {
            report.kind.as_str() == "notYetConsumed" && report.path == "sass.sif"
        }));
        assert!(
            !loaded.reports.iter().any(|report| {
                report.kind.as_str() == "notYetConsumed" && report.path == "sass"
            })
        );
        assert_eq!(loaded.config.intelligence.tailwind.class_functions.len(), 3);
        assert_eq!(
            loaded.config.intelligence.tailwind.config_path.as_deref(),
            Some(std::path::Path::new("config/tailwind.workspace.ts"))
        );
        assert_eq!(
            loaded.config.ci.transform_rejection.as_deref(),
            Some("error")
        );
        assert!(
            !loaded
                .reports
                .iter()
                .any(|report| report.kind.as_str() == "unknownKey")
        );
        cleanup(&root);
        Ok(())
    }

    #[test]
    fn digest_changes_with_every_resolution_input_class() -> Result<(), String> {
        let root = temp_dir("digest-inputs");
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let target = root.join("a.css");
        fs::write(&target, ".a {}\n").map_err(|error| error.to_string())?;
        fs::write(root.join("base.toml"), "[format]\nlineWidth = 80\n")
            .map_err(|error| error.to_string())?;
        fs::write(
            root.join("omena.toml"),
            "extends = \"base.toml\"\n[build]\noutput = \"${OUT_DIR}/a.css\"\n",
        )
        .map_err(|error| error.to_string())?;
        fs::write(root.join(".editorconfig"), "[*]\nindent_size = 2\n")
            .map_err(|error| error.to_string())?;

        let first = resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| {
            Some("dist-a".to_string())
        })?;
        let env_changed =
            resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| {
                Some("dist-b".to_string())
            })?;
        assert_ne!(
            first.config_content_digest,
            env_changed.config_content_digest
        );

        fs::write(root.join("base.toml"), "[format]\nlineWidth = 81\n")
            .map_err(|error| error.to_string())?;
        let extends_changed =
            resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| {
                Some("dist-a".to_string())
            })?;
        assert_ne!(
            first.config_content_digest,
            extends_changed.config_content_digest
        );

        fs::write(root.join(".editorconfig"), "[*]\nindent_size = 4\n")
            .map_err(|error| error.to_string())?;
        let editorconfig_changed =
            resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| {
                Some("dist-a".to_string())
            })?;
        assert_ne!(
            extends_changed.config_content_digest,
            editorconfig_changed.config_content_digest
        );
        cleanup(&root);
        Ok(())
    }

    #[test]
    fn digest_is_stable_across_checkout_locations() -> Result<(), String> {
        let parent = temp_dir("relocatable-digest");
        let first_root = parent.join("checkout-a");
        let second_root = parent.join("checkout-b");
        for root in [&first_root, &second_root] {
            fs::create_dir_all(root.join("src")).map_err(|error| error.to_string())?;
            fs::write(root.join("base.toml"), "[format]\nlineWidth = 100\n")
                .map_err(|error| error.to_string())?;
            fs::write(
                root.join("omena.toml"),
                "extends = \"base.toml\"\n[build]\noutput = \"dist/app.css\"\n",
            )
            .map_err(|error| error.to_string())?;
            fs::write(root.join("src/app.css"), ".a {}\n").map_err(|error| error.to_string())?;
        }
        let first = resolve_config_document_with_env(
            &first_root.join("omena.toml"),
            &first_root.join("src/app.css"),
            &|_| None,
        )?;
        let second = resolve_config_document_with_env(
            &second_root.join("omena.toml"),
            &second_root.join("src/app.css"),
            &|_| None,
        )?;
        assert_eq!(first.config_content_digest, second.config_content_digest);
        cleanup(&parent);
        Ok(())
    }

    #[test]
    fn invalid_override_glob_fails_closed() -> Result<(), String> {
        let root = temp_dir("invalid-glob");
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let target = root.join("a.css");
        fs::write(&target, ".a {}\n").map_err(|error| error.to_string())?;
        fs::write(
            root.join("omena.toml"),
            "[[overrides]]\npattern = \"[\"\n[overrides.format]\nlineWidth = 100\n",
        )
        .map_err(|error| error.to_string())?;
        let result = resolve_config_document_with_env(&root.join("omena.toml"), &target, &|_| None);
        assert!(result.is_err_and(|error| error.contains("invalid Omena config glob")));
        cleanup(&root);
        Ok(())
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        std::env::temp_dir().join(format!("omena-config-{label}-{nonce}"))
    }

    fn cleanup(path: &Path) {
        let _ = fs::remove_dir_all(path);
    }
}
