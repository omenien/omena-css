use crate::sdk_workflow_contract_idl_generated::{
    OmenaBundlerHostClassEmissionV0, OmenaBundlerHostClassTokenV0,
    OmenaBundlerHostModuleProjectionV0, OmenaBundlerHostViewV0,
};
use crate::{
    OmenaBundlerHostCapabilitiesV0, OmenaBundlerHostComposesEdgeV0,
    OmenaBundlerHostDiagnosticSourceAnchorV0, OmenaBundlerHostDiagnosticV0,
    OmenaBundlerHostExportKindV0, OmenaBundlerHostNamedExportV0,
    OmenaBundlerHostProjectModuleRequestV0, OmenaBundlerHostResolveModuleResponseV0,
};
use omena_syntax::ident::ClassNameV0;
use std::collections::{BTreeMap, BTreeSet};

pub const OMENA_BUNDLER_HOST_PROTOCOL_VERSION_V0: &str = "0";
const CSS_MODULE_CLASS_NAME_WHITESPACE_DIAGNOSTIC_V0: &str = "unsupportedClassNameWhitespace";

pub fn current_omena_bundler_host_capabilities_v0() -> OmenaBundlerHostCapabilitiesV0 {
    OmenaBundlerHostCapabilitiesV0 {
        protocol_version: OMENA_BUNDLER_HOST_PROTOCOL_VERSION_V0.to_string(),
        capabilities: vec![
            "semanticClassExports".to_string(),
            "typedExportNamespaces".to_string(),
            "namedExports".to_string(),
            "composesEdges".to_string(),
            "moduleProjection".to_string(),
            "localDeclaration".to_string(),
            "bundleWorkspaceRoot".to_string(),
            "emitModuleCss".to_string(),
            "preprocessedCss".to_string(),
            "inputPlan".to_string(),
            "residentModule".to_string(),
            "moduleBuild".to_string(),
            "moduleBuildLegacy".to_string(),
            "moduleValueImports".to_string(),
            "stylesheetImports".to_string(),
            "sourceRequests".to_string(),
            "moduleInputs".to_string(),
        ],
    }
}

/// Extract only the occurrences whose request identity would be lost by
/// treating a specifier as a path. Span endpoints refer to the original
/// importer bytes, not a cooked string or a normalized path.
pub fn project_omena_bundler_host_source_requests_v0(
    input: crate::OmenaBundlerHostSourceRequestInputV0,
) -> crate::OmenaBundlerHostSourceRequestsV0 {
    use crate::OmenaQuerySourceModuleRequestKindV0 as Request;
    use crate::sdk_workflow_contract_idl_generated::{
        OmenaBundlerHostResourceKindV0 as Kind, OmenaBundlerHostSourceOccurrenceV0,
    };
    let requests = crate::summarize_omena_query_source_module_requests(
        &input.source_path,
        &input.source,
        None,
    );
    let occurrences = requests
        .occurrences
        .into_iter()
        .filter_map(|request| {
            if request.type_only
                || (request.attributes_byte_span.is_none() && request.phase.is_none())
            {
                return None;
            }
            // A computed template with a known style suffix can be refused
            // locally. It must never be passed to the resolver as a path.
            let resource = request.resource().or(request.template_tail.as_deref())?;
            if !crate::source::source_specifier_is_style_module(resource) {
                return None;
            }
            let kind = match request.kind {
                Request::Stylesheet => Kind::Stylesheet,
                Request::Text => Kind::Text,
                Request::Bytes => Kind::Bytes,
                Request::UnsupportedPhase => Kind::UnsupportedPhase,
                Request::UnknownAttributes => Kind::UnknownAttributes,
                Request::UnknownQualifier => Kind::UnknownQualifier,
                Request::DynamicOptions => Kind::DynamicOptions,
                Request::NonLiteral => Kind::NonLiteral,
                Request::Ordinary | Request::Raw | Request::Url | Request::Inline => return None,
            };
            let span = request.specifier_byte_span;
            Some(OmenaBundlerHostSourceOccurrenceV0 {
                kind,
                specifier: request.specifier.unwrap_or_default(),
                dynamic: request.form == crate::OmenaQuerySourceModuleRequestFormV0::Dynamic,
                start_byte: span.start as u64,
                end_byte: span.end as u64,
                source_end_byte: request.source_expression_end as u64,
                attributes_end_byte: request.attributes_byte_span.map_or(span.end + 1, |s| s.end)
                    as u64,
            })
        })
        .collect();
    crate::OmenaBundlerHostSourceRequestsV0 {
        protocol_version: OMENA_BUNDLER_HOST_PROTOCOL_VERSION_V0.to_owned(),
        complete: requests.complete,
        occurrences,
    }
}

/// Compatibility boundary for clients constructing an unversioned V0 literal.
pub fn resolve_omena_bundler_host_module_v0(
    request: crate::OmenaBundlerHostResolveModuleRequestV0,
) -> OmenaBundlerHostResolveModuleResponseV0 {
    project_omena_bundler_host_module_v0(OmenaBundlerHostProjectModuleRequestV0 {
        view: None,
        preprocessed_css_paths: None,
        snapshot_id: request.snapshot_id,
        workspace_root: request.workspace_root,
        style_path: request.style_path,
        style_sources: request.style_sources,
        package_manifests: request.package_manifests,
    })
}

pub fn project_omena_bundler_host_module_v0(
    request: OmenaBundlerHostProjectModuleRequestV0,
) -> OmenaBundlerHostResolveModuleResponseV0 {
    project_with_workspace(&request, None, None, None)
}

pub(crate) fn project_with_workspace(
    request: &OmenaBundlerHostProjectModuleRequestV0,
    workspace: Option<&crate::OmenaSdkWorkspaceV0>,
    selected: Option<&crate::sdk_workspace::ModuleTargets>,
    runtime_values: Option<&mut crate::style::ModuleValues>,
) -> OmenaBundlerHostResolveModuleResponseV0 {
    let empty = || OmenaBundlerHostResolveModuleResponseV0 {
        snapshot_id: request.snapshot_id,
        protocol_version: OMENA_BUNDLER_HOST_PROTOCOL_VERSION_V0.to_string(),
        module_id: request.style_path.clone(),
        class_exports: BTreeMap::new(),
        value_exports: BTreeMap::new(),
        named_exports: Vec::new(),
        input_plan: None,
        module_projection: None,
        typescript_declaration: String::new(),
        composes_edges: Vec::new(),
        diagnostics: Vec::new(),
        ready: false,
    };
    let unavailable = |code: &str, message: String| OmenaBundlerHostResolveModuleResponseV0 {
        diagnostics: vec![OmenaBundlerHostDiagnosticV0 {
            code: code.to_owned(),
            message,
            source_anchors: Vec::new(),
        }],
        ..empty()
    };
    let mut targets = request
        .style_sources
        .iter()
        .filter(|input| input.style_path == request.style_path);
    let Some(target) = targets.next() else {
        return unavailable(
            "moduleNotFound",
            format!(
                "CSS Module '{}' is not present in the bundler host snapshot.",
                request.style_path
            ),
        );
    };
    if targets.next().is_some() {
        return unavailable(
            "ambiguousModuleInput",
            format!("Duplicate CSS Module input for '{}'.", request.style_path),
        );
    }
    let staged = request
        .preprocessed_css_paths
        .as_deref()
        .unwrap_or_default();
    if let Err(message) = crate::style::validate_preprocessed_inputs(&request.style_sources, staged)
    {
        return unavailable("invalidInputStage", message);
    }
    let document = || {
        workspace.map_or_else(
            || {
                std::sync::Arc::new(crate::style::ResidentStyleV0::new(
                    &target.style_path,
                    &target.style_source,
                    crate::style::input_dialect(&target.style_path, staged),
                ))
            },
            |w| w.document_for_input(&target.style_path, &target.style_source, staged),
        )
    };
    if request.view == Some(OmenaBundlerHostViewV0::Plan) {
        let input = document();
        // Local imports permit the host to fetch dependencies. They confer no
        // authority to emit the module or to assume its closure is complete.
        return OmenaBundlerHostResolveModuleResponseV0 {
            input_plan: Some(input.input_plan().clone()),
            ..empty()
        };
    }
    if request.view == Some(OmenaBundlerHostViewV0::Runtime) {
        let errors = document().syntax_error_count();
        if errors > 0 {
            return unavailable(
                "invalidModuleSyntax",
                format!("{} has {errors} syntax error(s)", target.style_path),
            );
        }
    }
    let standalone = runtime_values.is_none();
    let declaration_only = request.view == Some(OmenaBundlerHostViewV0::Declaration);
    let module = if declaration_only {
        if !target.style_path.ends_with(".module.css") {
            return unavailable(
                "unsupportedDeclarationInput",
                "Local declarations require .module.css input.".into(),
            );
        }
        let Some(module) = document().declaration() else {
            return unavailable(
                "invalidModuleIdentity",
                "Missing or invalid module identity".into(),
            );
        };
        module
    } else {
        let (bundle, failures, values) = match crate::style::projected_css_modules(
            request.workspace_root.as_str(),
            request.style_sources.as_slice(),
            request.package_manifests.as_slice(),
            staged,
            workspace,
            selected,
            Some(&request.style_path),
        ) {
            Ok(bundle) => bundle,
            Err(message) => return unavailable("invalidModuleIdentityRoot", message),
        };
        if request.view == Some(OmenaBundlerHostViewV0::Runtime)
            && let Some(message) = failures.get(&request.style_path)
        {
            return unavailable("unresolvedComposition", message.clone());
        }
        if request.view == Some(OmenaBundlerHostViewV0::Runtime)
            && let Some(message) = values.failures.get(&request.style_path)
        {
            return unavailable("unresolvedModuleValue", message.clone());
        }
        if let Some(table) = runtime_values {
            *table = values;
        }
        let Some(module) = bundle
            .modules
            .into_iter()
            .find(|module| module.style_path == request.style_path)
        else {
            return unavailable("moduleNotFound", request.style_path.clone());
        };
        module
    };

    let mut class_exports = BTreeMap::new();
    let mut value_exports = BTreeMap::new();
    let mut named_exports = Vec::new();
    let mut composes_edges = Vec::new();
    let mut diagnostics = Vec::new();
    let mut has_blocking_diagnostic = false;
    let mut declaration = module.declaration_view();
    // Only this owner has both texts and every origin. Never infer an edit
    // range from the spelling in a generated declaration alone.
    for span in &mut declaration.spans {
        let binding = &declaration.bindings[span.binding_index as usize];
        let [source] = binding.origins.as_slice() else {
            continue;
        };
        if binding.name == binding.canonical_name
            && binding.named_rejection.as_deref() != Some("ambiguousName")
            && source.style_path == target.style_path
            && source.kind == binding.kind
            && target
                .style_source
                .get(source.start_byte as usize..source.end_byte as usize)
                == Some(binding.name.as_str())
            && declaration
                .text
                .get(span.start_byte as usize..span.end_byte as usize)
                == Some(binding.name.as_str())
        {
            span.source = Some(source.clone());
        }
    }
    let mut emissions = Vec::with_capacity(module.class_exports.len());

    let mut spellings_by_identity = BTreeMap::new();
    for export in &module.class_exports {
        spellings_by_identity
            .entry(ClassNameV0::new(&export.name).canonical_key())
            .or_insert_with(BTreeSet::new)
            .insert(export.name.clone());
    }
    for spellings in spellings_by_identity
        .into_values()
        .filter(|spellings| spellings.len() > 1)
    {
        diagnostics.push(OmenaBundlerHostDiagnosticV0 {
            code: "decodeEquivalentClassNames".to_string(),
            message: format!(
                "CSS Module class spellings {} decode to one identifier but retain distinct raw-spelling emitted names.",
                spellings
                    .iter()
                    .map(|name| format!("'{name}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            source_anchors: Vec::new(),
        });
    }

    let mut class_exports_by_identity = BTreeMap::new();
    for export in &module.class_exports {
        class_exports_by_identity
            .entry(ClassNameV0::new(&export.name).canonical_key())
            .or_insert_with(Vec::new)
            .push(export);
    }
    let mut value_exports_by_identity = BTreeMap::new();
    for export in &module.icss_exports {
        value_exports_by_identity
            .entry(ClassNameV0::new(&export.name).canonical_key())
            .or_insert_with(Vec::new)
            .push(export);
    }
    for collision_identity in class_exports_by_identity
        .keys()
        .filter(|identity| value_exports_by_identity.contains_key(*identity))
    {
        let class_exports = &class_exports_by_identity[collision_identity];
        let value_exports = &value_exports_by_identity[collision_identity];
        let collision_name = ClassNameV0::new(&class_exports[0].name)
            .decoded()
            .to_string();
        let mut source_anchors = Vec::new();
        for export in class_exports {
            source_anchors.extend(export.source_spans.iter().map(|span| {
                OmenaBundlerHostDiagnosticSourceAnchorV0 {
                    style_path: module.style_path.clone(),
                    kind: OmenaBundlerHostExportKindV0::Class,
                    start_byte: span.start as u64,
                    end_byte: span.end as u64,
                }
            }));
        }
        for export in value_exports {
            source_anchors.extend(export.source_spans.iter().map(|span| {
                OmenaBundlerHostDiagnosticSourceAnchorV0 {
                    style_path: module.style_path.clone(),
                    kind: OmenaBundlerHostExportKindV0::Value,
                    start_byte: span.start as u64,
                    end_byte: span.end as u64,
                }
            }));
        }
        source_anchors.sort_by_key(|anchor| {
            (
                anchor.style_path.clone(),
                anchor.start_byte,
                anchor.end_byte,
                anchor.kind,
            )
        });
        diagnostics.push(OmenaBundlerHostDiagnosticV0 {
            code: "exportNamespaceCollision".to_string(),
            message: format!(
                "CSS Module '{}' exports '{}' as both a class and an ICSS value; the typed families remain separate and no flat named export can represent both.",
                module.style_path, collision_name
            ),
            source_anchors,
        });
    }

    for export in module.class_exports {
        let decoded_name = ClassNameV0::new(&export.name);
        if decoded_name
            .decoded()
            .chars()
            .any(|ch| ch.is_ascii_whitespace())
        {
            has_blocking_diagnostic = true;
            diagnostics.push(OmenaBundlerHostDiagnosticV0 {
                code: CSS_MODULE_CLASS_NAME_WHITESPACE_DIAGNOSTIC_V0.to_string(),
                message: format!(
                    "CSS Module '{}' exports class name '{}' which decodes to ASCII whitespace and cannot be represented as one DOM class token.",
                    module.style_path, export.name
                ),
                source_anchors: export
                    .source_spans
                    .iter()
                    .map(|span| OmenaBundlerHostDiagnosticSourceAnchorV0 {
                        style_path: module.style_path.clone(),
                        kind: OmenaBundlerHostExportKindV0::Class,
                        start_byte: span.start as u64,
                        end_byte: span.end as u64,
                    })
                    .collect(),
            });
            continue;
        }
        if declaration_only {
            continue;
        }
        if export.emitted_classes.len() != export.resolved_classes.len()
            || export.resolved_classes.first().is_none_or(|local| {
                local.module_id != module.module_id || local.name != export.name
            })
        {
            has_blocking_diagnostic = true;
            diagnostics.push(OmenaBundlerHostDiagnosticV0 {
                code: "unresolvedEmittedClass".to_string(),
                message: format!(
                    "CSS Module export '{}' could not resolve every emitted class name.",
                    export.name
                ),
                source_anchors: export
                    .source_spans
                    .iter()
                    .map(|span| OmenaBundlerHostDiagnosticSourceAnchorV0 {
                        style_path: module.style_path.clone(),
                        kind: OmenaBundlerHostExportKindV0::Class,
                        start_byte: span.start as u64,
                        end_byte: span.end as u64,
                    })
                    .collect(),
            });
            continue;
        }
        let mut tokens = export
            .resolved_classes
            .iter()
            .zip(&export.emitted_classes)
            .map(|(class, token)| OmenaBundlerHostClassTokenV0 {
                global: class.global,
                module_id: class.module_id.as_str().to_string(),
                class_name: class.name.clone(),
                token: token.clone(),
            });
        if let Some(local) = tokens.next() {
            emissions.push(OmenaBundlerHostClassEmissionV0 {
                exported_name: export.name.clone(),
                local,
                composed: tokens.collect(),
            });
        }
        let value = export.emitted_classes.join(" ");
        class_exports.insert(export.name.clone(), value.clone());
        if let Some(named_export) = export.named_export {
            named_exports.push(OmenaBundlerHostNamedExportV0 {
                exported_name: named_export,
                kind: OmenaBundlerHostExportKindV0::Class,
                value,
            });
        }
        composes_edges.extend(
            export
                .resolved_classes
                .into_iter()
                .skip(1)
                .filter(|class| class.global != Some(true))
                .map(|class| OmenaBundlerHostComposesEdgeV0 {
                    exported_name: export.name.clone(),
                    module_id: class.module_id.as_str().to_string(),
                    class_name: class.name,
                }),
        );
    }

    for export in module
        .icss_exports
        .into_iter()
        .filter(|_| !declaration_only)
    {
        value_exports.insert(export.name.clone(), export.value.clone());
        if let Some(named_export) = export.named_export {
            named_exports.push(OmenaBundlerHostNamedExportV0 {
                exported_name: named_export,
                kind: OmenaBundlerHostExportKindV0::Value,
                value: export.value,
            });
        }
    }
    if standalone
        && !declaration_only
        && !has_blocking_diagnostic
        && let Err(message) = crate::style::verify_projected_tokens(
            &request.style_path,
            &emissions,
            &request.style_sources,
            staged,
            &request.workspace_root,
            workspace,
        )
    {
        return unavailable("invalidTokenOwnership", message);
    }
    named_exports.sort_by(|left, right| {
        (&left.exported_name, left.kind).cmp(&(&right.exported_name, right.kind))
    });

    OmenaBundlerHostResolveModuleResponseV0 {
        snapshot_id: request.snapshot_id,
        protocol_version: OMENA_BUNDLER_HOST_PROTOCOL_VERSION_V0.to_string(),
        module_id: module.module_id.as_str().to_string(),
        class_exports,
        value_exports,
        named_exports,
        typescript_declaration: declaration.text,
        input_plan: None,
        module_projection: request
            .view
            .clone()
            .map(|view| OmenaBundlerHostModuleProjectionV0 {
                view,
                bindings: declaration.bindings,
                declaration_spans: declaration.spans,
                emissions,
            }),
        composes_edges,
        // A declaration view never authorizes a runtime build, even for old clients.
        ready: !declaration_only && !has_blocking_diagnostic,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        IncrementalRevisionV0, OmenaQueryStylePackageManifestV0, OmenaQueryStyleSourceInputV0,
    };

    fn request(
        style_path: &str,
        style_sources: Vec<OmenaQueryStyleSourceInputV0>,
    ) -> OmenaBundlerHostProjectModuleRequestV0 {
        OmenaBundlerHostProjectModuleRequestV0 {
            preprocessed_css_paths: None,
            view: Some(OmenaBundlerHostViewV0::Runtime),
            snapshot_id: crate::OmenaWorkspaceSnapshotIdV0::from_revision(IncrementalRevisionV0 {
                value: 7,
            }),
            workspace_root: if style_path.starts_with('/') {
                "/"
            } else {
                "."
            }
            .to_string(),
            style_path: style_path.to_string(),
            style_sources,
            package_manifests: Vec::<OmenaQueryStylePackageManifestV0>::new(),
        }
    }

    #[test]
    fn attribute_projection_uses_utf8_literal_and_expression_offsets() {
        let source = r#"/* 😀 */ import((`./x.module.css` as const),{with:{type:"text"}});import(`./${name}.module.css`,{with:{type:"css"}});import(`./${name}.js`,{with:{type:"json"}});"#;
        let result = super::project_omena_bundler_host_source_requests_v0(
            crate::OmenaBundlerHostSourceRequestInputV0 {
                source_path: "/view.ts".to_owned(),
                source: source.to_owned(),
            },
        );
        assert!(result.complete);
        assert_eq!(result.occurrences.len(), 2);
        let item = &result.occurrences[0];
        assert_eq!(
            &source[item.start_byte as usize..item.end_byte as usize],
            "./x.module.css"
        );
        assert_eq!(
            &source[item.source_end_byte as usize..item.attributes_end_byte as usize],
            r#",{with:{type:"text"}}"#
        );
        assert!(result.occurrences[1].specifier.is_empty());
    }

    #[test]
    fn legacy_request_literal_retains_the_wire_shape_and_no_opt_in_views()
    -> Result<(), Box<dyn std::error::Error>> {
        let path = "/ui/book.module.css";
        let req = crate::OmenaBundlerHostResolveModuleRequestV0 {
            snapshot_id: crate::OmenaWorkspaceSnapshotIdV0::from_revision(IncrementalRevisionV0 {
                value: 9,
            }),
            workspace_root: "/ui".into(),
            style_path: path.into(),
            style_sources: vec![OmenaQueryStyleSourceInputV0 {
                style_path: path.into(),
                style_source: ".book{}".into(),
            }],
            package_manifests: vec![],
        };
        let wire = serde_json::to_value(&req)?;
        let projected = project_omena_bundler_host_module_v0(serde_json::from_value(wire)?);
        let old = resolve_omena_bundler_host_module_v0(req);
        assert!(old.ready && old.module_projection.is_none() && old.input_plan.is_none());
        assert_eq!(old, projected);
        Ok(())
    }

    #[test]
    fn a_css_plan_retains_the_host_path_and_cannot_authorize_emission()
    -> Result<(), Box<dyn std::error::Error>> {
        let path = "/ui/card.module.scss";
        let mut req=request(path, vec![OmenaQueryStyleSourceInputV0 {
            style_path:path.into(),
            style_source:r#".카드{composes: item from "./base.module.css"; color:red} .café{color:blue} .foo-bar{color:green} .Ᲊ{display:inline}"#.into(),
        }]);
        req.view = Some(OmenaBundlerHostViewV0::Plan);
        let scss = project_omena_bundler_host_module_v0(req.clone())
            .input_plan
            .ok_or("source plan")?;
        assert_eq!(scss.dialect, "scss");
        req.preprocessed_css_paths = Some(vec![path.into()]);
        let result = project_omena_bundler_host_module_v0(req.clone());
        assert!(
            !result.ready && result.module_projection.is_none() && result.diagnostics.is_empty()
        );
        assert_eq!(result.module_id, path);
        let plan = result.input_plan.ok_or("local CSS plan")?;
        assert_eq!(plan.dialect, "css");
        assert_eq!(plan.composition_imports, ["./base.module.css"]);
        assert!(
            plan.planned_pass_ids
                .iter()
                .all(|pass| !pass.ends_with("module-evaluate"))
        );
        req.view = Some(OmenaBundlerHostViewV0::Runtime);
        req.style_sources.push(OmenaQueryStyleSourceInputV0 {
            style_path: "/ui/base.module.css".into(),
            style_source: ".item{display:block}".into(),
        });
        let result = project_omena_bundler_host_module_v0(req.clone());
        assert!(result.ready, "{:?}", result.diagnostics);
        let bindings = result.module_projection.ok_or("runtime")?.bindings;
        for name in ["카드", "café"] {
            assert!(
                bindings
                    .iter()
                    .any(|item| item.named_export.as_deref() == Some(name))
            );
        }
        assert!(
            bindings
                .iter()
                .any(|item| item.name == "foo-bar" && item.named_export.is_none())
        );
        // U+1C89 first became an identifier start in Unicode 16.
        assert!(
            bindings
                .iter()
                .any(|item| item.name == "\u{1c89}" && item.named_export.is_none())
        );
        for invalid in [vec![path.into(), path.into()], vec!["/missing.scss".into()]] {
            req.preprocessed_css_paths = Some(invalid);
            let result = project_omena_bundler_host_module_v0(req.clone());
            assert!(!result.ready && result.input_plan.is_none());
            assert_eq!(result.diagnostics[0].code, "invalidInputStage");
        }
        Ok(())
    }

    fn named_export_value<'response>(
        response: &'response OmenaBundlerHostResolveModuleResponseV0,
        exported_name: &str,
        kind: OmenaBundlerHostExportKindV0,
    ) -> Option<&'response str> {
        response
            .named_exports
            .iter()
            .find(|entry| entry.exported_name == exported_name && entry.kind == kind)
            .map(|entry| entry.value.as_str())
    }

    #[test]
    fn runtime_keeps_composition_order_and_scope_while_declarations_stay_local()
    -> Result<(), String> {
        let file = "/src/button.module.css";
        let mut input=request(file,vec![
            OmenaQueryStyleSourceInputV0{style_path:file.into(),style_source:r#".button{composes: z global(reset) a z;composes: theme from global;} .z{composes:b;} .b{} .a{} .reset{}"#.into()},
            OmenaQueryStyleSourceInputV0{style_path:"/src/unrelated.module.css".into(), style_source:".bad{composes:absent;}".into()},
        ]);
        let result = project_omena_bundler_host_module_v0(input.clone());
        assert!(result.ready, "{:?}", result.diagnostics);
        let projection = result.module_projection.ok_or("no projection")?;
        let button = projection
            .emissions
            .iter()
            .find(|x| x.exported_name == "button")
            .ok_or("button")?;
        assert_eq!(
            button
                .composed
                .iter()
                .map(|r| r.class_name.as_str())
                .collect::<Vec<_>>(),
            ["z", "b", "reset", "a", "theme"]
        );
        assert_eq!(button.composed[2].global, Some(true));
        assert_eq!(button.composed[2].token, "reset");
        assert_eq!(button.composed[4].token, "theme");
        for fragment in [
            "missing",
            "button",
            "nope from './missing.module.css'",
            "z absent from './button.module.css'",
        ] {
            input.style_sources[0].style_source =
                format!(".button{{composes: {fragment};}} .z{{}}");
            input.view = Some(OmenaBundlerHostViewV0::Runtime);
            let blocked = project_omena_bundler_host_module_v0(input.clone());
            assert!(!blocked.ready, "{fragment}");
            assert_eq!(blocked.diagnostics[0].code, "unresolvedComposition");
            input.view = Some(OmenaBundlerHostViewV0::Declaration);
            let local = project_omena_bundler_host_module_v0(input.clone());
            assert!(
                local
                    .typescript_declaration
                    .contains("readonly button: string;")
            );
            assert!(!local.ready && local.class_exports.is_empty());
        }
        Ok(())
    }

    #[test]
    fn caller_workspace_root_makes_module_tokens_relocation_stable() {
        let source = ".card { color: red; }";
        let mut first = request(
            "/workspace-a/src/card.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace-a/src/card.module.css".to_string(),
                style_source: source.to_string(),
            }],
        );
        first.workspace_root = "/workspace-a".to_string();
        let mut second = request(
            "/workspace-b/src/card.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/workspace-b/src/card.module.css".to_string(),
                style_source: source.to_string(),
            }],
        );
        second.workspace_root = "/workspace-b".to_string();

        let first = project_omena_bundler_host_module_v0(first);
        let second = project_omena_bundler_host_module_v0(second);
        assert!(first.ready, "{:?}", first.diagnostics);
        assert!(second.ready, "{:?}", second.diagnostics);
        assert_eq!(first.class_exports, second.class_exports);
    }

    #[test]
    fn caller_workspace_root_rejects_out_of_root_module_identity() {
        let mut outside = request(
            "/outside/card.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/outside/card.module.css".to_string(),
                style_source: ".card { color: red; }".to_string(),
            }],
        );
        outside.workspace_root = "/workspace".to_string();

        let response = project_omena_bundler_host_module_v0(outside);
        assert!(!response.ready);
        assert_eq!(response.diagnostics.len(), 1);
        assert_eq!(response.diagnostics[0].code, "invalidModuleIdentityRoot");
    }

    #[test]
    fn resolves_scoped_classes_named_exports_and_composes_from_one_interface_view()
    -> Result<(), String> {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/button.module.css",
            vec![
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/src/base.module.css".to_string(),
                    style_source: ".base { color: red; }".to_string(),
                },
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/src/button.module.css".to_string(),
                    style_source: ".button { composes: base from './base.module.css'; }"
                        .to_string(),
                },
            ],
        ));

        assert!(response.ready, "{:?}", response.diagnostics);
        let emitted = response
            .class_exports
            .get("button")
            .ok_or_else(|| "the local export must remain public".to_string())?
            .split_ascii_whitespace()
            .collect::<Vec<_>>();
        assert_eq!(emitted.len(), 2);
        assert!(emitted[0].ends_with("_button"), "{emitted:?}");
        assert!(emitted[1].ends_with("_base"), "{emitted:?}");
        assert_ne!(emitted[0], emitted[1]);
        assert_eq!(
            named_export_value(&response, "button", OmenaBundlerHostExportKindV0::Class),
            response.class_exports.get("button").map(String::as_str)
        );
        assert_eq!(response.composes_edges.len(), 1);
        assert_eq!(response.composes_edges[0].class_name, "base");
        Ok(())
    }

    #[test]
    fn keeps_non_identifier_exports_only_on_the_default_map() {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/tokens.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/src/tokens.module.css".to_string(),
                style_source: ".foo-bar { color: red; } .class { color: blue; }".to_string(),
            }],
        ));

        assert!(response.ready, "{:?}", response.diagnostics);
        assert!(response.class_exports.contains_key("foo-bar"));
        assert!(response.class_exports.contains_key("class"));
        assert!(
            !response
                .named_exports
                .iter()
                .any(|entry| entry.exported_name == "foo-bar")
        );
        assert!(
            !response
                .named_exports
                .iter()
                .any(|entry| entry.exported_name == "class")
        );
    }

    #[test]
    fn rejects_decoded_ascii_whitespace_but_not_non_ascii_class_names() {
        let whitespace = project_omena_bundler_host_module_v0(request(
            "/src/whitespace.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/src/whitespace.module.css".to_string(),
                style_source: r".a\20 b { color: red; }".to_string(),
            }],
        ));
        assert!(!whitespace.ready);
        let whitespace_diagnostics = whitespace
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == CSS_MODULE_CLASS_NAME_WHITESPACE_DIAGNOSTIC_V0)
            .collect::<Vec<_>>();
        assert_eq!(whitespace_diagnostics.len(), 1);
        let diagnostic = whitespace_diagnostics[0];
        assert!(diagnostic.message.contains("/src/whitespace.module.css"));
        assert!(diagnostic.message.contains(r"a\20 b"));

        let non_ascii = project_omena_bundler_host_module_v0(request(
            "/src/korean.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/src/korean.module.css".to_string(),
                style_source: ".카드 { color: red; }".to_string(),
            }],
        ));
        assert!(
            non_ascii.diagnostics.iter().all(|diagnostic| diagnostic.code
                != CSS_MODULE_CLASS_NAME_WHITESPACE_DIAGNOSTIC_V0),
            "non-ASCII class names are not whitespace diagnostics: {:?}",
            non_ascii.diagnostics
        );
    }

    #[test]
    fn fails_closed_when_the_requested_module_is_absent() {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/missing.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/src/present.module.css".to_string(),
                style_source: ".present { color: red; }".to_string(),
            }],
        ));

        assert!(!response.ready);
        assert!(response.class_exports.is_empty());
        assert_eq!(response.diagnostics[0].code, "moduleNotFound");
    }

    #[test]
    fn resolves_every_raw_export_through_decoded_class_identity() {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/names.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/src/names.module.css".to_string(),
                style_source: r".a\62 c { color: red; } .abc { color: blue; } .z { color: green; }"
                    .to_string(),
            }],
        ));

        // Either one-sided canonicalization leaves one of these source-produced
        // raw keys unresolved, so the assertion names the exact missing key.
        let emitted_total = response
            .class_exports
            .values()
            .map(|value| value.split_ascii_whitespace().count())
            .sum::<usize>();
        for raw_key in [r"a\62 c", "abc", "z"] {
            assert!(
                response.class_exports.contains_key(raw_key),
                "missing emitted class for raw export key {raw_key:?}; emitted total {emitted_total}: {:?}",
                response.diagnostics
            );
        }
        assert_eq!(emitted_total, 3);
        assert!(response.ready, "{:?}", response.diagnostics);
    }

    #[test]
    fn decode_equivalent_exports_keep_distinct_raw_identity_tokens() {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/card.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/src/card.module.css".to_string(),
                style_source: r".card { color: red; } .c\61 rd { color: blue; }".to_string(),
            }],
        ));

        assert!(response.ready, "{:?}", response.diagnostics);
        assert!(
            response
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.code != "unresolvedEmittedClass")
        );
        assert!(
            response
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "decodeEquivalentClassNames")
        );
        let plain = response.class_exports.get("card");
        let escaped = response.class_exports.get(r"c\61 rd");
        assert!(
            plain.is_some() && escaped.is_some(),
            "both raw export keys must remain public"
        );
        if let (Some(plain), Some(escaped)) = (plain, escaped) {
            assert_ne!(plain, escaped);
            assert_eq!(
                [plain, escaped]
                    .into_iter()
                    .flat_map(|value| value.split_ascii_whitespace())
                    .collect::<BTreeSet<_>>()
                    .len(),
                2
            );
        }
    }

    #[test]
    fn composes_resolves_a_target_spelled_only_by_the_importer() {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/b.module.css",
            vec![
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/src/a.module.css".to_string(),
                    style_source: ".card { color: red; }".to_string(),
                },
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/src/b.module.css".to_string(),
                    style_source: r#".x { composes: c\61 rd from "./a.module.css"; color: blue; }"#
                        .to_string(),
                },
            ],
        ));

        assert!(response.ready, "{:?}", response.diagnostics);
        let emitted = response.class_exports.get("x");
        assert!(emitted.is_some(), "the local export must remain public");
        if let Some(emitted) = emitted {
            assert!(
                emitted
                    .split_ascii_whitespace()
                    .any(|name| name.ends_with("_card")),
                "cross-module canonical identity did not resolve the target token: {emitted:?}"
            );
        }
    }

    #[test]
    fn escape_free_interface_emitted_class_total_is_stable() {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/button.module.css",
            vec![
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/src/base.module.css".to_string(),
                    style_source: ".base {} .quiet {}".to_string(),
                },
                OmenaQueryStyleSourceInputV0 {
                    style_path: "/src/button.module.css".to_string(),
                    style_source: ".button { composes: base from './base.module.css'; } .label {}"
                        .to_string(),
                },
            ],
        ));

        assert!(response.ready, "{:?}", response.diagnostics);
        let emitted_total = response
            .class_exports
            .values()
            .map(|value| value.split_ascii_whitespace().count())
            .sum::<usize>();
        // The fixture itself supplies two local exports and one composed edge;
        // dropping either side of the join changes this independently counted total.
        assert_eq!(emitted_total, 3);
        assert_eq!(response.class_exports.len(), 2);
    }

    #[test]
    fn same_named_class_and_value_exports_remain_separate_and_diagnostic() {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/collision.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/src/collision.module.css".to_string(),
                style_source: ":export { button: #0af; } .button { color: red; }".to_string(),
            }],
        ));
        let payload = serde_json::to_value(&response);
        assert!(payload.is_ok(), "bundler response must serialize");
        let Ok(payload) = payload else {
            return;
        };

        let class_value = payload["classExports"]["button"].as_str();
        assert!(
            class_value.is_some(),
            "class family must retain the emitted class token"
        );
        let Some(class_value) = class_value else {
            return;
        };
        assert!(class_value.ends_with("_button"), "{class_value:?}");
        assert_eq!(payload["valueExports"]["button"], "#0af");
        assert!(payload.get("classMap").is_none());

        let named = payload["namedExports"].as_array();
        assert!(named.is_some(), "named exports must be typed entries");
        let Some(named) = named else {
            return;
        };
        assert!(named.iter().any(|entry| {
            entry["exportedName"] == "button"
                && entry["kind"] == "class"
                && entry["value"] == class_value
        }));
        assert!(named.iter().any(|entry| {
            entry["exportedName"] == "button"
                && entry["kind"] == "value"
                && entry["value"] == "#0af"
        }));

        let collision = payload["diagnostics"].as_array().and_then(|diagnostics| {
            diagnostics
                .iter()
                .find(|diagnostic| diagnostic["code"] == "exportNamespaceCollision")
        });
        assert!(collision.is_some(), "same-name collision must be diagnosed");
        let Some(collision) = collision else {
            return;
        };
        let anchors = collision["sourceAnchors"].as_array();
        assert!(
            anchors.is_some(),
            "collision diagnostic must be source-anchored"
        );
        let Some(anchors) = anchors else {
            return;
        };
        assert_eq!(anchors.len(), 2);
        assert!(anchors.iter().any(|anchor| anchor["kind"] == "class"));
        assert!(anchors.iter().any(|anchor| anchor["kind"] == "value"));
        assert!(anchors.iter().all(|anchor| {
            anchor["stylePath"] == "/src/collision.module.css"
                && anchor["startByte"].as_u64() < anchor["endByte"].as_u64()
        }));
    }

    #[test]
    fn decode_equivalent_class_and_value_exports_are_diagnosed() {
        let response = project_omena_bundler_host_module_v0(request(
            "/src/escaped-collision.module.css",
            vec![OmenaQueryStyleSourceInputV0 {
                style_path: "/src/escaped-collision.module.css".to_string(),
                style_source: ":export { button: #0af; } .b\\75 tton { color: red; }".to_string(),
            }],
        ));

        assert!(response.class_exports.contains_key("b\\75 tton"));
        assert_eq!(
            response.value_exports.get("button").map(String::as_str),
            Some("#0af")
        );
        let collisions = response
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == "exportNamespaceCollision")
            .collect::<Vec<_>>();
        assert_eq!(collisions.len(), 1);
        assert!(collisions[0].message.contains("'button'"));
        assert_eq!(collisions[0].source_anchors.len(), 2);
        assert!(
            collisions[0]
                .source_anchors
                .iter()
                .any(|anchor| anchor.kind == OmenaBundlerHostExportKindV0::Class)
        );
        assert!(
            collisions[0]
                .source_anchors
                .iter()
                .any(|anchor| anchor.kind == OmenaBundlerHostExportKindV0::Value)
        );
    }
}
