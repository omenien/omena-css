//! Local Omena configuration inheritance. Hosts choose their preset and
//! environment policy. The CLI additionally owns overrides, editorconfig,
//! schema validation and the digest of the observed input bytes.
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub const PERSONA_PRESET_IDS: &[&str] = &[
    "workspace-maintenance",
    "design-system-governance",
    "build-integration",
    "migration-safety",
    "assurance-gates",
    "semantic-research",
];

#[derive(Clone, Copy)]
pub enum ConfigProjection {
    Full,
    SassLoadPaths,
}

pub const CONFIG_CANDIDATES: &[&str] = &["omena.toml", "omena.config.toml", "omena.config.json"];

const CONFIG_SECTION_NAMES: &[&str] = &[
    "workspace",
    "style",
    "lint",
    "format",
    "minify",
    "modules",
    "sass",
    "intelligence",
    "verify",
    "ci",
    "build",
];

#[derive(Debug)]
pub struct ResolutionInput {
    pub kind: &'static str,
    pub path: PathBuf,
    pub content: Vec<u8>,
}

pub fn resolve_config_chain(
    path: &Path,
    projection: ConfigProjection,
    inputs: &mut Vec<ResolutionInput>,
    env_values: &mut BTreeMap<String, String>,
    env_lookup: &dyn Fn(&str) -> Option<String>,
    preset: &dyn Fn(&str) -> Option<&'static str>,
    observe: &mut dyn FnMut(&Path),
) -> Result<Value, String> {
    Chain {
        projection,
        bytes: 0,
        inputs,
        env_values,
        env_lookup,
        preset,
        observe,
        stack: Vec::new(),
    }
    .resolve(path)
}

struct Chain<'a> {
    projection: ConfigProjection,
    bytes: u64,
    inputs: &'a mut Vec<ResolutionInput>,
    env_values: &'a mut BTreeMap<String, String>,
    env_lookup: &'a dyn Fn(&str) -> Option<String>,
    preset: &'a dyn Fn(&str) -> Option<&'static str>,
    observe: &'a mut dyn FnMut(&Path),
    stack: Vec<PathBuf>,
}

impl Chain<'_> {
    fn resolve(&mut self, config_path: &Path) -> Result<Value, String> {
        (self.observe)(config_path);
        if self.stack.len() >= 128 || self.inputs.len() >= 1024 {
            return Err(format!(
                "Omena config inheritance limit reached at {}",
                config_path.display()
            ));
        }
        let config_path = canonical_existing_path(config_path)?;
        (self.observe)(&config_path);
        if let Some(index) = self.stack.iter().position(|path| path == &config_path) {
            let mut cycle = self.stack[index..].to_vec();
            cycle.push(config_path);
            return Err(format!(
                "Omena config extends cycle: {}",
                cycle
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" -> ")
            ));
        }

        self.stack.push(config_path.clone());
        // A watched file can be a special device or point at an unbounded
        // stream. Never open a non-regular input as an inherited config.
        const LIMIT: u64 = 16 * 1024 * 1024;
        let metadata = fs::metadata(&config_path).map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > LIMIT - self.bytes {
            return Err(format!(
                "invalid or oversized Omena config {}",
                config_path.display()
            ));
        }
        let mut source = Vec::new();
        fs::File::open(&config_path)
            .and_then(|file| file.take(LIMIT - self.bytes + 1).read_to_end(&mut source))
            .map_err(|error| {
                format!(
                    "failed to read Omena config {}: {error}",
                    config_path.display()
                )
            })?;
        self.bytes += source.len() as u64;
        if self.bytes > LIMIT {
            return Err("Omena config inheritance byte limit reached".into());
        }
        let mut current = parse_config_input(&config_path, "config", source, self.inputs)?;
        normalize_legacy_build_document(&config_path, &mut current);
        if matches!(self.projection, ConfigProjection::SassLoadPaths) {
            // Only inspect inputs required for workspace-level resolution.
            // An unrelated build output can use CLI-only interpolation.
            let object = current
                .as_object_mut()
                .ok_or("expected Omena config object")?;
            object.retain(|field, _| matches!(field.as_str(), "sass" | "extends"));
            if let Some(sass) = object.get_mut("sass") {
                sass.as_object_mut()
                    .ok_or("expected Sass options")?
                    .retain(|field, _| field == "loadPaths");
            }
        }
        interpolate_environment(&mut current, self.env_lookup, self.env_values)?;

        let extends = extract_extends_paths(&current, &config_path)?;
        let mut merged = Value::Object(Map::new());
        for extends_path in extends {
            if self.inputs.len() >= 1024 {
                return Err("Omena config inheritance input limit reached".into());
            }
            if let Some(id) = extends_path
                .to_str()
                .and_then(|path| path.strip_prefix("omena:"))
            {
                let source = (self.preset)(id)
                    .ok_or_else(|| format!("unknown Omena persona preset `{id}`"))?;
                let virtual_path = PathBuf::from(format!("persona-presets/{id}.toml"));
                let base = parse_config_input(
                    &virtual_path,
                    "persona-preset",
                    source.as_bytes().to_vec(),
                    self.inputs,
                )?;
                merge_config_values(&mut merged, base);
                continue;
            }
            if extends_path
                .to_str()
                .is_some_and(|path| path.starts_with("http://") || path.starts_with("https://"))
            {
                return Err(format!(
                    "remote Omena config extends are not supported: {}",
                    extends_path.display()
                ));
            }
            let base_path = if extends_path.is_absolute() {
                extends_path
            } else {
                config_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(extends_path)
            };
            let base = self.resolve(&base_path)?;
            merge_config_values(&mut merged, base);
        }
        merge_config_values(&mut merged, current);
        self.stack.pop();
        Ok(merged)
    }
}

fn parse_config_input(
    config_path: &Path,
    kind: &'static str,
    source: Vec<u8>,
    inputs: &mut Vec<ResolutionInput>,
) -> Result<Value, String> {
    inputs.push(ResolutionInput {
        kind,
        path: config_path.to_path_buf(),
        content: source.clone(),
    });
    let source_text = std::str::from_utf8(&source).map_err(|error| {
        format!(
            "Omena config {} is not valid UTF-8: {error}",
            config_path.display()
        )
    })?;
    parse_config_document(config_path, source_text)
}

fn parse_config_document(config_path: &Path, source: &str) -> Result<Value, String> {
    match config_path
        .extension()
        .and_then(|extension| extension.to_str())
    {
        Some("toml") => {
            let value = toml::from_str::<toml::Value>(source).map_err(|error| {
                format!(
                    "failed to parse Omena TOML config {}: {error}",
                    config_path.display()
                )
            })?;
            serde_json::to_value(value).map_err(|error| {
                format!(
                    "failed to normalize Omena TOML config {}: {error}",
                    config_path.display()
                )
            })
        }
        Some("json") => serde_json::from_str(source).map_err(|error| {
            format!(
                "failed to parse Omena JSON config {}: {error}",
                config_path.display()
            )
        }),
        _ => Err(format!(
            "unsupported Omena config extension for {}",
            config_path.display()
        )),
    }
}

fn normalize_legacy_build_document(config_path: &Path, value: &mut Value) {
    if config_path.file_name().and_then(|name| name.to_str()) == Some("omena.toml") {
        return;
    }
    let Some(object) = value.as_object() else {
        return;
    };
    if object.iter().any(|(key, value)| {
        matches!(key.as_str(), "extends" | "overrides")
            || (CONFIG_SECTION_NAMES.contains(&key.as_str()) && value.is_object())
    }) {
        return;
    }
    let legacy = std::mem::replace(value, Value::Object(Map::new()));
    let mut root = Map::new();
    root.insert("build".to_string(), legacy);
    *value = Value::Object(root);
}

fn extract_extends_paths(value: &Value, config_path: &Path) -> Result<Vec<PathBuf>, String> {
    let Some(extends) = value.get("extends") else {
        return Ok(Vec::new());
    };
    match extends {
        Value::String(path) => Ok(vec![PathBuf::from(path)]),
        Value::Array(paths) => paths
            .iter()
            .map(|path| {
                path.as_str().map(PathBuf::from).ok_or_else(|| {
                    format!(
                        "Omena config {} extends entries must be strings",
                        config_path.display()
                    )
                })
            })
            .collect(),
        _ => Err(format!(
            "Omena config {} extends must be a string or string array",
            config_path.display()
        )),
    }
}

pub fn merge_config_values(target: &mut Value, incoming: Value) {
    match (target, incoming) {
        (Value::Object(target), Value::Object(incoming)) => {
            for (key, value) in incoming {
                match target.get_mut(&key) {
                    Some(existing) => merge_config_values(existing, value),
                    None => {
                        target.insert(key, value);
                    }
                }
            }
        }
        (target, incoming) => *target = incoming,
    }
}

fn interpolate_environment(
    value: &mut Value,
    env_lookup: &dyn Fn(&str) -> Option<String>,
    env_values: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    interpolate_value(value, "", env_lookup, env_values)
}

fn interpolate_value(
    value: &mut Value,
    path: &str,
    env_lookup: &dyn Fn(&str) -> Option<String>,
    env_values: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                let child = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                interpolate_value(value, &child, env_lookup, env_values)?;
            }
        }
        Value::Array(values) => {
            for value in values {
                interpolate_value(value, &format!("{path}[]"), env_lookup, env_values)?;
            }
        }
        Value::String(source) => {
            if let Some(rendered) = interpolate_string(source, path, env_lookup, env_values)? {
                *source = rendered;
            }
        }
        _ => {}
    }
    Ok(())
}

fn environment_path_allowed(path: &str) -> bool {
    let path = path.strip_prefix("overrides[].").unwrap_or(path);
    matches!(
        path,
        "extends"
            | "extends[]"
            | "workspace.roots[]"
            | "overrides[].pattern"
            | "overrides[].patterns[]"
            | "build.output"
            | "build.sources[]"
            | "build.packageManifests[]"
            | "build.bundleEntries[]"
            | "build.splitOutDir"
            | "build.contextJson"
            | "build.engineInputJson"
    )
}

fn interpolate_string(
    source: &str,
    path: &str,
    env_lookup: &dyn Fn(&str) -> Option<String>,
    env_values: &mut BTreeMap<String, String>,
) -> Result<Option<String>, String> {
    let mut remainder = source;
    let mut output = None;
    while let Some((prefix, after)) = remainder.split_once("${") {
        if !environment_path_allowed(path) {
            return Err(format!(
                "environment interpolation is not allowed for Omena config key `{path}`"
            ));
        }
        let buffer = output.get_or_insert_with(|| String::with_capacity(source.len()));
        buffer.push_str(prefix);
        let (name, tail) = after
            .split_once('}')
            .ok_or_else(|| format!("unterminated environment reference in `{source}`"))?;
        if name.is_empty()
            || !name
                .chars()
                .all(|character| character == '_' || character.is_ascii_alphanumeric())
        {
            return Err(format!("invalid environment variable name `{name}`"));
        }
        let resolved = env_lookup(name)
            .ok_or_else(|| format!("environment variable `{name}` is not defined"))?;
        env_values.insert(name.to_string(), resolved.clone());
        buffer.push_str(&resolved);
        remainder = tail;
    }
    if let Some(buffer) = output.as_mut() {
        buffer.push_str(remainder);
    }
    Ok(output)
}

pub fn canonical_existing_path(path: &Path) -> Result<PathBuf, String> {
    fs::canonicalize(path).map_err(|error| format!("failed to resolve {}: {error}", path.display()))
}
