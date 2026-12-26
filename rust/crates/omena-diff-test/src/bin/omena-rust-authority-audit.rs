//! Native Rust (`syn`) static authority verifier (`g149` / `g152` / `g154`).
//!
//! Replaces extending the 29K LOC TypeScript symbolic interpreter (which suffered
//! V8 heap OOM) with a fast, exact, AST-backed Rust verifier that resolves
//! `use ... as ...` aliases and UFCS paths across `rust/crates/*/src/**` in <1s.

#[path = "authority/identity.rs"]
mod identity;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ExprCall, ExprPath, Item, ItemMod, UseTree};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthorityViolationV0 {
    rule: &'static str,
    file: String,
    detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct RustAuthorityAuditReportV0 {
    schema_version: &'static str,
    product: &'static str,
    audited_file_count: usize,
    identity_spine_violation_count: usize,
    identity_carriers: Vec<identity::IdentityRow>,
    aliased_write_violation_count: usize,
    precision_authority_violation_count: usize,
    passed: bool,
    violations: Vec<AuthorityViolationV0>,
}

const SEALED_MODULE_ID_CRATES: &[&str] = &[
    "omena-transform-cst",
    "omena-transform-passes",
    "omena-cascade-proof",
    "omena-diff-test",
    "omena-testkit",
    "omena-bridge",
    "omena-napi",
    "omena-bundler",
    "omena-query",
    "omena-semantic",
    "omena-cli",
    "omena-lsp-server",
];

const SEALED_PRECISION_HOST_CRATES: &[&str] = &["omena-cli", "omena-lsp-server"];

const FORBIDDEN_DUPLICATE_FILE_URI_FNS: &[&str] = &[
    "percent_decode_uri_path",
    "percent_encode_uri_path",
    "strip_windows_verbatim_prefix",
    "normalize_windows_drive_letter",
    "normalize_windows_drive_slash_path",
];

const SEALED_WRITE_FREE_CLI_FILES: &[&str] = &[
    "rust/crates/omena-cli/src/publication_scope.rs",
    "rust/crates/omena-cli/src/bundle.rs",
];

fn has_cfg_test_attr(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("cfg") {
            return false;
        }
        let Ok(meta) = attr.meta.require_list() else {
            return false;
        };
        let tokens = meta.tokens.to_string().replace(' ', "");
        tokens == "test" || tokens.starts_with("all(test,")
    })
}

fn collect_use_aliases(tree: &UseTree, prefix: &str, out: &mut BTreeMap<String, String>) {
    match tree {
        UseTree::Path(path) => {
            let next = if prefix.is_empty() {
                path.ident.to_string()
            } else {
                format!("{prefix}::{}", path.ident)
            };
            collect_use_aliases(&path.tree, &next, out);
        }
        UseTree::Name(name) => {
            let local = name.ident.to_string();
            let full = if prefix.is_empty() {
                local.clone()
            } else {
                format!("{prefix}::{local}")
            };
            out.insert(local, full);
        }
        UseTree::Rename(rename) => {
            let local = rename.rename.to_string();
            let full = if prefix.is_empty() {
                rename.ident.to_string()
            } else {
                format!("{prefix}::{}", rename.ident)
            };
            out.insert(local, full);
        }
        UseTree::Group(group) => {
            for item in &group.items {
                collect_use_aliases(item, prefix, out);
            }
        }
        UseTree::Glob(_) => {}
    }
}

fn path_to_segments(path: &syn::Path) -> Vec<String> {
    path.segments
        .iter()
        .map(|seg| seg.ident.to_string())
        .collect()
}

fn resolve_aliased_path(segments: &[String], aliases: &BTreeMap<String, String>) -> String {
    if segments.is_empty() {
        return String::new();
    }
    if let Some(target) = aliases.get(segments[0].as_str()) {
        if segments.len() == 1 {
            return target.clone();
        }
        return format!("{target}::{}", segments[1..].join("::"));
    }
    segments.join("::")
}

struct FileAuthorityVisitor<'a> {
    file_label: &'a str,
    check_module_id_new: bool,
    check_aliased_fs_writes: bool,
    check_precision_exact: bool,
    aliases: BTreeMap<String, String>,
    violations: Vec<AuthorityViolationV0>,
}

impl<'a> FileAuthorityVisitor<'a> {
    fn new(
        file_label: &'a str,
        check_module_id_new: bool,
        check_aliased_fs_writes: bool,
        check_precision_exact: bool,
    ) -> Self {
        Self {
            file_label,
            check_module_id_new,
            check_aliased_fs_writes,
            check_precision_exact,
            aliases: BTreeMap::new(),
            violations: Vec::new(),
        }
    }

    fn inspect_call_path(&mut self, expr_path: &ExprPath) {
        let segments = path_to_segments(&expr_path.path);
        let resolved = resolve_aliased_path(&segments, &self.aliases);

        if self.check_module_id_new
            && [
                "new",
                "try_new",
                "from_resolved_canonical",
                "try_parse_canonical",
                "from",
            ]
            .iter()
            .any(|method| {
                let path = format!("ModuleIdV0::{method}");
                resolved == path || resolved.ends_with(&format!("::{path}"))
            })
        {
            let Self {
                file_label,
                violations,
                ..
            } = self;
            violations.push(AuthorityViolationV0 {
                rule: "g141.sealed-module-id-new",
                file: (*file_label).to_string(),
                detail: format!(
                    "non-test call to `{resolved}` (must use resolver-confirmed identity)"
                ),
            });
        }

        // A recomputed digest checks portability, never snapshot membership.
        // Catch typed decodes in consumer code as well as aliases of the
        // previous path-only shortcut. Decoder tests live behind cfg(test).
        if self.check_module_id_new {
            let decoder = resolved.rsplit("::").next().is_some_and(|s| {
                matches!(
                    s,
                    "from_value" | "from_str" | "from_slice" | "from_reader" | "deserialize"
                )
            });
            let raw = resolved.ends_with("resolve_snapshot_module_id_v0");
            let typed = expr_path.path.segments.iter().any(|segment| {
                let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
                    return false;
                };
                args.args.iter().any(|argument| {
                    let syn::GenericArgument::Type(syn::Type::Path(ty)) = argument else {
                        return false;
                    };
                    let name = resolve_aliased_path(&path_to_segments(&ty.path), &self.aliases);
                    name.rsplit("::").next() == Some("ModuleIdV0")
                })
            });
            if raw || (decoder && (typed || resolved.ends_with("ModuleIdV0::deserialize"))) {
                self.violations.push(AuthorityViolationV0 {
                    rule: "g141.identity-issuance",
                    file: self.file_label.to_string(),
                    detail: format!("unbound identity projection in {resolved}"),
                });
            }
        }
        if self.check_aliased_fs_writes {
            let forbidden_fs_targets = [
                "fs::write",
                "fs::rename",
                "fs::copy",
                "fs::remove_file",
                "fs::remove_dir",
                "fs::remove_dir_all",
                "fs::File::create",
                "fs::File::create_new",
                "fs::OpenOptions::new",
                "File::create",
                "File::create_new",
                "OpenOptions::new",
            ];
            if forbidden_fs_targets
                .iter()
                .any(|suffix| resolved == *suffix || resolved.ends_with(&format!("::{suffix}")))
            {
                let Self {
                    file_label,
                    violations,
                    ..
                } = self;
                violations.push(AuthorityViolationV0 {
                    rule: "g152.aliased-fs-write-escape",
                    file: (*file_label).to_string(),
                    detail: format!(
                        "direct or aliased filesystem mutation `{resolved}` outside workspace_edit_transaction"
                    ),
                });
            }
        }
    }
}

impl<'ast> Visit<'ast> for FileAuthorityVisitor<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        let attrs: &[Attribute] = match item {
            Item::Const(i) => &i.attrs,
            Item::Enum(i) => &i.attrs,
            Item::ExternCrate(i) => &i.attrs,
            Item::Fn(i) => &i.attrs,
            Item::ForeignMod(i) => &i.attrs,
            Item::Impl(i) => &i.attrs,
            Item::Macro(i) => &i.attrs,
            Item::Mod(i) => &i.attrs,
            Item::Static(i) => &i.attrs,
            Item::Struct(i) => &i.attrs,
            Item::Trait(i) => &i.attrs,
            Item::TraitAlias(i) => &i.attrs,
            Item::Type(i) => &i.attrs,
            Item::Union(i) => &i.attrs,
            Item::Use(i) => &i.attrs,
            _ => &[],
        };
        if has_cfg_test_attr(attrs) {
            return;
        }
        if let Item::Use(item_use) = item {
            let Self { aliases, .. } = self;
            collect_use_aliases(&item_use.tree, "", aliases);
        }
        if let Item::Fn(item_fn) = item {
            let fn_name = item_fn.sig.ident.to_string();
            if self.file_label != "rust/crates/omena-resolver/src/file_uri.rs"
                && FORBIDDEN_DUPLICATE_FILE_URI_FNS.contains(&fn_name.as_str())
            {
                let Self {
                    file_label,
                    violations,
                    ..
                } = self;
                violations.push(AuthorityViolationV0 {
                    rule: "file-uri.single-authority",
                    file: (*file_label).to_string(),
                    detail: format!(
                        "duplicate file URI helper `{fn_name}` outside omena_resolver::file_uri"
                    ),
                });
            }
        }
        visit::visit_item(self, item);
    }

    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        if has_cfg_test_attr(&module.attrs) {
            return;
        }
        let mut saved = self.aliases.clone();
        visit::visit_item_mod(self, module);
        let Self { aliases, .. } = self;
        std::mem::swap(aliases, &mut saved);
    }

    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Expr::Path(expr_path) = call.func.as_ref() {
            self.inspect_call_path(expr_path);
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_path(&mut self, expr_path: &'ast ExprPath) {
        if self.check_precision_exact {
            let segments = path_to_segments(&expr_path.path);
            let resolved = resolve_aliased_path(&segments, &self.aliases);
            if resolved == "FactPrecision::Exact" || resolved.ends_with("::FactPrecision::Exact") {
                let Self {
                    file_label,
                    violations,
                    ..
                } = self;
                violations.push(AuthorityViolationV0 {
                    rule: "g154.host-fabricated-exact-precision",
                    file: (*file_label).to_string(),
                    detail: format!(
                        "host crate references `{resolved}` directly instead of consuming precision-engine verdict"
                    ),
                });
            }
        }
        visit::visit_expr_path(self, expr_path);
    }
}

fn audit_rust_source(
    file_label: &str,
    source: &str,
    check_module_id_new: bool,
    check_aliased_fs_writes: bool,
    check_precision_exact: bool,
) -> Result<Vec<AuthorityViolationV0>, String> {
    let parsed =
        syn::parse_file(source).map_err(|err| format!("failed to parse {file_label}: {err}"))?;
    let mut visitor = FileAuthorityVisitor::new(
        file_label,
        check_module_id_new,
        check_aliased_fs_writes,
        check_precision_exact,
    );
    visitor.visit_file(&parsed);
    Ok(visitor.violations)
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("failed to read directory {}: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("failed to read dir entry: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            let dir_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if dir_name == "tests" {
                continue;
            }
            collect_rs_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if file_name == "tests.rs" || file_name.ends_with("_tests.rs") {
                continue;
            }
            out.push(path);
        }
    }
    Ok(())
}

fn audit_workspace(repo_root: &Path) -> Result<RustAuthorityAuditReportV0, String> {
    let crates_dir = repo_root.join("rust/crates");
    let sealed_id_set: BTreeSet<&str> = SEALED_MODULE_ID_CRATES.iter().copied().collect();
    let sealed_precision_set: BTreeSet<&str> =
        SEALED_PRECISION_HOST_CRATES.iter().copied().collect();
    let sealed_write_set: BTreeSet<&str> = SEALED_WRITE_FREE_CLI_FILES.iter().copied().collect();

    let mut audited_file_count = 0usize;
    let mut violations = Vec::new();

    let entries = fs::read_dir(&crates_dir)
        .map_err(|err| format!("failed to read {}: {err}", crates_dir.display()))?;
    let mut crate_dirs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| format!("failed to read crate entry: {err}"))?;
        if entry.path().is_dir() {
            crate_dirs.push(entry.path());
        }
    }
    crate_dirs.sort();

    for crate_dir in crate_dirs {
        let Some(crate_name) = crate_dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let src_dir = crate_dir.join("src");
        if !src_dir.is_dir() {
            continue;
        }
        let mut rs_files = Vec::new();
        collect_rs_files(&src_dir, &mut rs_files)?;
        rs_files.sort();

        for rs_file in rs_files {
            let rel = rs_file
                .strip_prefix(repo_root)
                .unwrap_or(rs_file.as_path())
                .to_string_lossy()
                .replace('\\', "/");
            let check_module_id_new = sealed_id_set.contains(crate_name);
            let check_aliased_fs_writes = sealed_write_set.contains(rel.as_str());
            let check_precision_exact = sealed_precision_set.contains(crate_name);
            if !check_module_id_new && !check_aliased_fs_writes && !check_precision_exact {
                continue;
            }
            let source = fs::read_to_string(&rs_file)
                .map_err(|err| format!("failed to read {rel}: {err}"))?;
            audited_file_count += 1;
            let file_violations = audit_rust_source(
                rel.as_str(),
                source.as_str(),
                check_module_id_new,
                check_aliased_fs_writes,
                check_precision_exact,
            )?;
            violations.extend(file_violations);
        }
    }

    let identity_carriers = identity::audit(repo_root, &mut violations)?;
    let identity_spine_violation_count = violations
        .iter()
        .filter(|v| v.rule.starts_with("g141."))
        .count();
    let aliased_write_violation_count = violations
        .iter()
        .filter(|v| v.rule == "g152.aliased-fs-write-escape")
        .count();
    let precision_authority_violation_count = violations
        .iter()
        .filter(|v| v.rule == "g154.host-fabricated-exact-precision")
        .count();
    let passed = violations.is_empty();

    Ok(RustAuthorityAuditReportV0 {
        schema_version: "0",
        product: "omena-diff-test.rust-authority-audit",
        audited_file_count,
        identity_spine_violation_count,
        identity_carriers,
        aliased_write_violation_count,
        precision_authority_violation_count,
        passed,
        violations,
    })
}

fn find_repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn main() {
    let repo_root = find_repo_root();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.iter().any(|arg| arg == "--flow-623") {
        let report = omena_diff_test::identifier_flow::solve_workspace_identifier_flow(
            &repo_root,
            Some((
                "omena-transform-passes",
                "execute_transform_passes_on_source_with_active_lex_cache",
            )),
        );
        match serde_json::to_string_pretty(&report) {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("failed to serialize 623-closure flow report: {err}");
                std::process::exit(1);
            }
        }
        if !report.converged {
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|arg| arg == "--flow-workspace") {
        let report =
            omena_diff_test::identifier_flow::solve_workspace_identifier_flow(&repo_root, None);
        match serde_json::to_string_pretty(&report) {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("failed to serialize workspace flow report: {err}");
                std::process::exit(1);
            }
        }
        if !report.converged {
            std::process::exit(1);
        }
        return;
    }
    match audit_workspace(&repo_root) {
        Ok(report) => {
            match serde_json::to_string_pretty(&report) {
                Ok(json) => println!("{json}"),
                Err(err) => {
                    eprintln!("failed to serialize audit report: {err}");
                    std::process::exit(1);
                }
            }
            if !report.passed {
                std::process::exit(1);
            }
        }
        Err(err) => {
            eprintln!("rust authority audit failed: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_aliased_module_id_new_and_ignores_cfg_test_items() -> Result<(), String> {
        let src = r#"
use omena_parser::ModuleIdV0 as RawId;

pub fn bad() {
    let _ = RawId::new("a.css");
}

#[cfg(test)]
mod unit_tests {
    use omena_parser::ModuleIdV0;
    #[test]
    fn allowed_in_test() {
        let _ = ModuleIdV0::new("b.css");
    }
}
"#;
        let violations = audit_rust_source("synthetic.rs", src, true, false, false)?;
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].rule, "g141.sealed-module-id-new");
        Ok(())
    }

    #[test]
    fn rejects_path_only_reissuance_and_unbound_decoders() -> Result<(), String> {
        let src = r#"
use omena_parser::ModuleIdV0 as Carrier;
use omena_resolver::resolve_snapshot_module_id_v0 as issue;
#[cfg(not(test))]
fn bad(){
    let _=issue(path, &BTreeSet::from([path]));
    let _=serde_json::from_value::<Carrier>(wire);
    let _=Carrier::deserialize(input);
}
#[cfg(test)]
fn good(){let _=serde_json::from_str::<Carrier>(fixture);}"#;
        let issues = audit_rust_source("synthetic.rs", src, true, false, false)?;
        assert_eq!(issues.len(), 3);
        assert!(issues.iter().all(|v| v.rule == "g141.identity-issuance"));
        Ok(())
    }
    #[test]
    fn catches_aliased_fs_write_bypass() -> Result<(), String> {
        let src = r#"
use std::fs::write as sneaky_write;
use std::fs as my_fs;

pub fn escape() {
    let _ = sneaky_write("a.css", b"x");
    let _ = my_fs::rename("a.css", "b.css");
}
"#;
        let violations = audit_rust_source("synthetic_cli.rs", src, false, true, false)?;
        assert_eq!(violations.len(), 2);
        assert!(
            violations
                .iter()
                .all(|v| v.rule == "g152.aliased-fs-write-escape")
        );
        Ok(())
    }

    #[test]
    fn catches_aliased_host_fabricated_exact_precision() -> Result<(), String> {
        let src = r#"
use omena_query_core::FactPrecision as Precision;

pub fn fabricate() -> Precision {
    Precision::Exact
}
"#;
        let violations = audit_rust_source("synthetic_host.rs", src, false, false, true)?;
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].rule, "g154.host-fabricated-exact-precision");
        Ok(())
    }

    #[test]
    fn catches_duplicate_file_uri_helper_outside_resolver() -> Result<(), String> {
        let src = r#"
fn percent_decode_uri_path(raw: &str) -> Option<String> {
    Some(raw.to_string())
}
"#;
        let violations = audit_rust_source(
            "rust/crates/omena-query/src/fake.rs",
            src,
            false,
            false,
            false,
        )?;
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].rule, "file-uri.single-authority");
        Ok(())
    }

    #[test]
    fn live_workspace_passes_rust_native_authority_audit() -> Result<(), String> {
        let repo_root = find_repo_root();
        let report = audit_workspace(&repo_root)?;
        assert!(
            report.audited_file_count >= 50,
            "expected >= 50 audited files, got {}",
            report.audited_file_count
        );
        assert!(
            report.passed,
            "expected zero violations across workspace, got: {:#?}",
            report.violations
        );
        Ok(())
    }
}
