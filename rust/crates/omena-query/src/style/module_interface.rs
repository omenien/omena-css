use super::{OmenaQueryCssModulesCrossFileResolutionV0, OmenaQueryModuleInterfaceProjectionV0};
use crate::{
    OmenaCrossFileSummaryViewReportV0, OmenaQueryCssModulesExportUsageReportV0,
    OmenaQueryModuleIdV0,
};
use omena_syntax::ident::{CanonicalClassKeyV0, ClassNameV0};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type EmittedClassNameIndexV0 = BTreeMap<(String, String), String>;
pub(super) type ExportSourceSpanIndexV0 =
    BTreeMap<String, BTreeMap<String, Vec<OmenaQueryCssModuleExportSourceSpanV0>>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModulesInterfaceBundleV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub module_count: usize,
    pub class_export_count: usize,
    pub icss_export_count: usize,
    pub modules: Vec<OmenaQueryCssModuleInterfaceV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleInterfaceV0 {
    pub module_id: OmenaQueryModuleIdV0,
    pub style_path: String,
    pub class_exports: Vec<OmenaQueryCssModuleClassExportV0>,
    pub icss_exports: Vec<OmenaQueryCssModuleIcssExportV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleClassReferenceV0 {
    pub module_id: OmenaQueryModuleIdV0,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleExportSourceSpanV0 {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleClassExportV0 {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_export: Option<String>,
    pub resolved_classes: Vec<OmenaQueryCssModuleClassReferenceV0>,
    pub emitted_classes: Vec<String>,
    pub source_spans: Vec<OmenaQueryCssModuleExportSourceSpanV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModuleIcssExportV0 {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_export: Option<String>,
    pub source_spans: Vec<OmenaQueryCssModuleExportSourceSpanV0>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmenaQueryCssModulesInterfaceSummaryViewV0 {
    pub schema_version: &'static str,
    pub product: &'static str,
    pub module_count: usize,
    pub export_count: usize,
    pub icss_export_count: usize,
    pub unused_export_count: usize,
    pub skipped_export_count: usize,
    pub cross_file_summary_ready: bool,
    pub interface_summary_ready: bool,
}

pub(super) fn summarize_css_modules_interface_bundle_from_projections(
    projections: &[OmenaQueryModuleInterfaceProjectionV0],
    resolution: &OmenaQueryCssModulesCrossFileResolutionV0,
    icss_export_values_by_path: &BTreeMap<String, BTreeMap<String, String>>,
    class_export_source_spans_by_path: &ExportSourceSpanIndexV0,
    icss_export_source_spans_by_path: &ExportSourceSpanIndexV0,
    emitted_class_names: &EmittedClassNameIndexV0,
) -> OmenaQueryCssModulesInterfaceBundleV0 {
    let mut projections = projections.iter().collect::<Vec<_>>();
    projections.sort_by(|left, right| left.style_path.cmp(&right.style_path));

    let modules = projections
        .into_iter()
        .map(|projection| {
            module_interface_from_projection(
                projection,
                resolution,
                icss_export_values_by_path.get(projection.style_path.as_str()),
                class_export_source_spans_by_path.get(projection.style_path.as_str()),
                icss_export_source_spans_by_path.get(projection.style_path.as_str()),
                emitted_class_names,
            )
        })
        .collect::<Vec<_>>();
    let class_export_count = modules
        .iter()
        .map(|module| module.class_exports.len())
        .sum();
    let icss_export_count = modules.iter().map(|module| module.icss_exports.len()).sum();

    OmenaQueryCssModulesInterfaceBundleV0 {
        schema_version: "0",
        product: "omena-query.css-modules-interface-bundle",
        module_count: modules.len(),
        class_export_count,
        icss_export_count,
        modules,
    }
}

fn module_interface_from_projection(
    projection: &OmenaQueryModuleInterfaceProjectionV0,
    resolution: &OmenaQueryCssModulesCrossFileResolutionV0,
    icss_export_values: Option<&BTreeMap<String, String>>,
    class_export_source_spans: Option<
        &BTreeMap<String, Vec<OmenaQueryCssModuleExportSourceSpanV0>>,
    >,
    icss_export_source_spans: Option<&BTreeMap<String, Vec<OmenaQueryCssModuleExportSourceSpanV0>>>,
    emitted_class_names: &EmittedClassNameIndexV0,
) -> OmenaQueryCssModuleInterfaceV0 {
    let canonical_self = omena_resolver::canonicalize_module_id_v0(projection.style_path.as_str());
    let module_id = OmenaQueryModuleIdV0::from_resolved_canonical(canonical_self.canonical_id());
    let class_exports = projection
        .css_modules_style_facts
        .class_selector_names
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|name| {
            let owner = OmenaQueryCssModuleClassReferenceV0 {
                module_id: module_id.clone(),
                name: name.clone(),
            };
            let owner_key = canonical_class_reference_key(&owner);
            let mut resolved_classes = BTreeMap::from([(owner_key.clone(), owner)]);
            for edge in resolution.composes_closure_edges.iter().filter(|edge| {
                edge.from_style_path == projection.style_path
                    && ClassNameV0::new(&edge.owner_selector_name).same_as(&ClassNameV0::new(&name))
            }) {
                let canonical_target =
                    omena_resolver::canonicalize_module_id_v0(edge.target_style_path.as_str());
                let reference = OmenaQueryCssModuleClassReferenceV0 {
                    module_id: OmenaQueryModuleIdV0::from_resolved_canonical(
                        canonical_target.canonical_id(),
                    ),
                    name: edge.target_selector_name.clone(),
                };
                resolved_classes
                    .entry(canonical_class_reference_key(&reference))
                    .or_insert(reference);
            }
            let mut resolved_classes = resolved_classes.into_values().collect::<Vec<_>>();
            resolved_classes.sort_by_key(|class| {
                let key = canonical_class_reference_key(class);
                (key != owner_key, key)
            });
            let emitted_classes = resolved_classes
                .iter()
                .filter_map(|class| {
                    emitted_class_names
                        .get(&(class.module_id.as_str().to_string(), class.name.clone()))
                        .or_else(|| {
                            emitted_class_names.iter().find_map(
                                |((module_id, raw_name), emitted_name)| {
                                    (module_id == class.module_id.as_str()
                                        && ClassNameV0::new(raw_name)
                                            .same_as(&ClassNameV0::new(&class.name)))
                                    .then_some(emitted_name)
                                },
                            )
                        })
                        .cloned()
                })
                .collect();
            OmenaQueryCssModuleClassExportV0 {
                named_export: ecmascript_named_export(&name),
                source_spans: class_export_source_spans
                    .and_then(|spans| spans.get(name.as_str()))
                    .cloned()
                    .unwrap_or_default(),
                name,
                resolved_classes,
                emitted_classes,
            }
        })
        .collect::<Vec<_>>();

    let icss_exports = projection
        .css_modules_style_facts
        .icss_export_names
        .iter()
        .filter_map(|export_name| {
            icss_export_values
                .and_then(|values| values.get(export_name.as_str()))
                .map(|value| (export_name.clone(), value.clone()))
        })
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .map(|(name, value)| OmenaQueryCssModuleIcssExportV0 {
            named_export: ecmascript_named_export(&name),
            source_spans: icss_export_source_spans
                .and_then(|spans| spans.get(name.as_str()))
                .cloned()
                .unwrap_or_default(),
            name,
            value,
        })
        .collect();

    OmenaQueryCssModuleInterfaceV0 {
        module_id,
        style_path: projection.style_path.clone(),
        class_exports,
        icss_exports,
    }
}

fn canonical_class_reference_key(
    reference: &OmenaQueryCssModuleClassReferenceV0,
) -> (OmenaQueryModuleIdV0, CanonicalClassKeyV0) {
    (
        reference.module_id.clone(),
        ClassNameV0::new(&reference.name).canonical_key(),
    )
}

pub fn render_omena_query_css_module_typescript_declaration(
    module: &OmenaQueryCssModuleInterfaceV0,
) -> String {
    let mut output = String::from(
        "// Emitted CSS Modules tokens and ICSS values occupy distinct export namespaces.\n\
         export declare const classExports: {\n",
    );
    let class_export_names = module
        .class_exports
        .iter()
        .map(|export| export.name.as_str())
        .collect::<BTreeSet<_>>();
    for export_name in class_export_names {
        let name = serde_json::to_string(export_name).unwrap_or_else(|_| "\"\"".to_string());
        output.push_str("  readonly ");
        output.push_str(name.as_str());
        output.push_str(": string;\n");
    }
    output.push_str("};\nexport declare const valueExports: {\n");
    for export_name in module
        .icss_exports
        .iter()
        .map(|export| export.name.as_str())
        .collect::<BTreeSet<_>>()
    {
        let name = serde_json::to_string(export_name).unwrap_or_else(|_| "\"\"".to_string());
        output.push_str("  readonly ");
        output.push_str(name.as_str());
        output.push_str(": string;\n");
    }
    output.push_str("};\ndeclare const styles: typeof classExports;\nexport default styles;\n");
    let mut named_export_counts = BTreeMap::<&str, usize>::new();
    for named_export in module
        .class_exports
        .iter()
        .filter_map(|export| export.named_export.as_deref())
        .chain(
            module
                .icss_exports
                .iter()
                .filter_map(|export| export.named_export.as_deref()),
        )
    {
        *named_export_counts.entry(named_export).or_default() += 1;
    }
    for (named_export, count) in named_export_counts {
        if count != 1 || matches!(named_export, "classExports" | "valueExports") {
            continue;
        }
        output.push_str("export const ");
        output.push_str(named_export);
        output.push_str(": string;\n");
    }
    output
}

fn ecmascript_named_export(name: &str) -> Option<String> {
    let mut chars = name.chars();
    let first = chars.next()?;
    if !(first == '_' || first == '$' || first.is_ascii_alphabetic())
        || !chars.all(|ch| ch == '_' || ch == '$' || ch.is_ascii_alphanumeric())
        || ECMASCRIPT_RESERVED_WORDS.contains(&name)
    {
        return None;
    }
    Some(name.to_string())
}

const ECMASCRIPT_RESERVED_WORDS: &[&str] = &[
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

pub fn render_omena_query_css_modules_interface_json(
    bundle: &OmenaQueryCssModulesInterfaceBundleV0,
) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(bundle).map(|mut output| {
        output.push('\n');
        output
    })
}

pub fn summarize_omena_query_css_modules_interface_summary_view(
    cross_file_summary_view: &OmenaCrossFileSummaryViewReportV0,
    bundle: &OmenaQueryCssModulesInterfaceBundleV0,
    usage: &OmenaQueryCssModulesExportUsageReportV0,
) -> OmenaQueryCssModulesInterfaceSummaryViewV0 {
    let export_count_matches = bundle.class_export_count == usage.export_count;
    OmenaQueryCssModulesInterfaceSummaryViewV0 {
        schema_version: "0",
        product: "omena-query.css-modules-interface-summary-view",
        module_count: bundle.module_count,
        export_count: bundle.class_export_count,
        icss_export_count: bundle.icss_export_count,
        unused_export_count: usage.unused_export_count,
        skipped_export_count: usage.skipped_export_count,
        cross_file_summary_ready: cross_file_summary_view.summary_view_ready,
        interface_summary_ready: cross_file_summary_view.summary_view_ready
            && export_count_matches
            && usage.unresolved_import_edge_count == 0
            && usage.skipped_export_count == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OmenaQueryStylePackageManifestV0, OmenaQueryStyleSourceInputV0};

    #[test]
    fn css_modules_interface_resolves_composes_and_preserves_icss_values() -> Result<(), String> {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/base.module.css".to_string(),
                style_source: ".base {}".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/middle.module.css".to_string(),
                style_source:
                    ".middle { composes: base from \"./base.module.css\"; }".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/button.module.css".to_string(),
                style_source:
                    ":export { tone: #0af; } .button { composes: middle from \"./middle.module.css\"; }"
                        .to_string(),
            },
        ];

        let bundle = super::super::summarize_omena_query_css_modules_interface_bundle(
            &sources,
            &Vec::<OmenaQueryStylePackageManifestV0>::new(),
        );

        assert_eq!(bundle.module_count, 3);
        let button = bundle
            .modules
            .iter()
            .find(|module| module.style_path.ends_with("button.module.css"))
            .ok_or_else(|| "missing button interface".to_string())?;
        assert_eq!(button.icss_exports[0].name, "tone");
        assert_eq!(button.icss_exports[0].value, "#0af");
        assert_eq!(button.class_exports[0].name, "button");
        assert_eq!(button.class_exports[0].resolved_classes.len(), 3);
        assert!(
            button.class_exports[0]
                .resolved_classes
                .iter()
                .any(|class| {
                    class.module_id.as_str().ends_with("base.module.css") && class.name == "base"
                })
        );
        assert!(
            button.class_exports[0]
                .resolved_classes
                .iter()
                .any(|class| {
                    class.module_id.as_str().ends_with("middle.module.css")
                        && class.name == "middle"
                })
        );
        let declaration = render_omena_query_css_module_typescript_declaration(button);
        assert!(declaration.contains("readonly \"button\": string;"));
        assert!(declaration.contains("readonly \"tone\": string;"));
        Ok(())
    }

    #[test]
    fn css_modules_interface_collapses_decode_equivalent_composes_in_owner_first_order() {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/base.module.css".to_string(),
                style_source: r".a\62 c {} .abc {}".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/button.module.css".to_string(),
                style_source: r#".button { composes: a\62 c abc from "./base.module.css"; }"#
                    .to_string(),
            },
        ];

        let bundle = super::super::summarize_omena_query_css_modules_interface_bundle(
            sources.as_slice(),
            &[],
        );
        let button = bundle
            .modules
            .iter()
            .find(|module| module.style_path.ends_with("button.module.css"))
            .and_then(|module| module.class_exports.first());

        assert!(button.is_some());
        if let Some(button) = button {
            assert_eq!(button.resolved_classes.len(), 2);
            assert_eq!(button.resolved_classes[0].name, "button");
            assert_eq!(
                ClassNameV0::new(&button.resolved_classes[1].name)
                    .canonical_key()
                    .as_str(),
                "abc"
            );
        }
    }

    #[test]
    fn css_modules_interface_declaration_and_json_are_byte_deterministic() -> Result<(), String> {
        let sources = vec![
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/zeta.module.css".to_string(),
                style_source: ".zeta {} .alpha {} :export { tone: rgb(1, 2, 3); }".to_string(),
            },
            OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace/alpha.module.css".to_string(),
                style_source: ".root {}".to_string(),
            },
        ];
        let mut reversed_sources = sources.clone();
        reversed_sources.reverse();
        let bundle =
            super::super::summarize_omena_query_css_modules_interface_bundle(&sources, &[]);
        let reversed_bundle = super::super::summarize_omena_query_css_modules_interface_bundle(
            &reversed_sources,
            &[],
        );

        let first_declaration =
            render_omena_query_css_module_typescript_declaration(&bundle.modules[1]);
        let second_declaration =
            render_omena_query_css_module_typescript_declaration(&reversed_bundle.modules[1]);
        assert_eq!(first_declaration, second_declaration);
        assert!(first_declaration.starts_with(
            "// Emitted CSS Modules tokens and ICSS values occupy distinct export namespaces.\n"
        ));
        assert!(first_declaration.contains("export declare const classExports:"));
        assert!(first_declaration.contains("export declare const valueExports:"));
        assert!(first_declaration.contains("declare const styles: typeof classExports;"));
        let mut token_changed_module = bundle.modules[1].clone();
        for export in &mut token_changed_module.class_exports {
            export.emitted_classes = vec!["opaque-token-change".to_string()];
        }
        assert_eq!(
            first_declaration,
            render_omena_query_css_module_typescript_declaration(&token_changed_module),
            "the declaration header and public keys must not depend on opaque emitted tokens"
        );
        let alpha_offset = first_declaration
            .find("alpha")
            .ok_or_else(|| "missing alpha declaration".to_string())?;
        let zeta_offset = first_declaration
            .find("zeta")
            .ok_or_else(|| "missing zeta declaration".to_string())?;
        assert!(alpha_offset < zeta_offset);

        let first_json = render_omena_query_css_modules_interface_json(&bundle)
            .map_err(|error| error.to_string())?;
        let second_json = render_omena_query_css_modules_interface_json(&reversed_bundle)
            .map_err(|error| error.to_string())?;
        assert_eq!(first_json, second_json);
        Ok(())
    }

    #[test]
    fn css_modules_interface_summary_is_a_view_over_existing_outputs() {
        let sources = vec![OmenaQueryStyleSourceInputV0 {
            style_path: "/workspace/card.module.css".to_string(),
            style_source: ".used {} .ghost {}".to_string(),
        }];
        let source_documents = vec![crate::OmenaQuerySourceDocumentInputV0 {
            source_path: "/workspace/card.tsx".to_string(),
            source_source: r#"import styles from "./card.module.css";
export const Card = () => <div className={styles.used} />;"#
                .to_string(),
            source_syntax_index: None,
            has_unresolved_style_import: false,
        }];
        let bundle =
            super::super::summarize_omena_query_css_modules_interface_bundle(&sources, &[]);
        let usage = crate::summarize_omena_query_css_modules_export_usage(
            &sources,
            &source_documents,
            &[],
            None,
        );
        let summary = crate::summarize_omena_query_workspace_cross_file_summary(
            &sources,
            &source_documents,
            &[],
        );
        let cross_file_view = crate::summarize_cross_file_summary_view_v0(&summary);

        let view = summarize_omena_query_css_modules_interface_summary_view(
            &cross_file_view,
            &bundle,
            &usage,
        );

        assert_eq!(view.module_count, bundle.module_count);
        assert_eq!(view.export_count, bundle.class_export_count);
        assert_eq!(view.unused_export_count, usage.unused_export_count);
        assert!(view.interface_summary_ready);
    }
}
