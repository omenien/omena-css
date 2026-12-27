use crate::{
    LspShellState,
    open_document_inputs::style_sources_from_open_documents,
    protocol::{
        byte_offset_for_parser_position, document_uri_from_params, file_label_from_uri,
        is_style_document_uri, lsp_range_from_value,
    },
    resolution_inputs_for_workspace_uri,
};
use omena_query::{
    OmenaQueryCodeActionV0, OmenaQueryStyleRepairV0, OmenaQueryWorkspaceTextEditV0,
    ParserPositionV0, summarize_omena_query_style_refactor_code_actions_with_resolution_inputs,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) fn resolve_lsp_code_actions(state: &LspShellState, params: Option<&Value>) -> Value {
    let diagnostics = params
        .and_then(|value| value.get("context"))
        .and_then(|value| value.get("diagnostics"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    if !crate::workspace_edit::matches_request_version(state, params) {
        return Value::Null;
    }
    let actions = if diagnostics.is_empty() {
        resolve_lsp_refactor_code_actions(state, params)
    } else {
        diagnostic_actions(state, &document_uri_from_params(params), diagnostics)
    };
    if actions.is_empty() {
        Value::Null
    } else {
        json!(actions)
    }
}

fn diagnostic_actions(state: &LspShellState, uri: &str, supplied: &[Value]) -> Vec<Value> {
    use crate::workspace_edit::current_disk_or_overlay;
    let Some(document) = state.document(uri) else {
        return Vec::new();
    };
    if document.origin != crate::LspDocumentOrigin::Local
        || !current_disk_or_overlay(state, document)
    {
        return Vec::new();
    }
    // Context can come from another server or an older request. Never
    // interpolate client strings or take an edit target from this payload.
    let live = crate::resolve_document_diagnostics_for_uri(state, uri);
    let Some(live) = live.as_array() else {
        return Vec::new();
    };
    let style = is_style_document_uri(uri);
    let proposals = std::cell::OnceCell::new();
    let mut actions = Vec::new();
    let mut suppressions = Vec::new();
    for (index, requested) in supplied.iter().enumerate() {
        let mut matches = live.iter().filter(|item| same_diagnostic(requested, item));
        let Some(now) = matches.next() else { continue };
        if matches.next().is_some() {
            continue;
        }
        let (repair, owner) = if style {
            suppressions.extend(suppression_actions(state, document, now, index));
            if !matches!(
                now["code"].as_str(),
                Some(
                    "missingCustomProperty"
                        | "missingComposedModule"
                        | "missingValueModule"
                        | "missingComposedSelector"
                        | "missingImportedValue"
                        | "missingSassSymbol"
                        | "missingKeyframes"
                )
            ) {
                continue;
            }
            let sites = proposals.get_or_init(|| style_repairs(state, uri));
            let Some(range) = lsp_range_from_value(&now["range"]) else {
                continue;
            };
            let Some((_, repair)) = sites.iter().find(|(d, _)| {
                now["code"] == d.code && now["message"] == d.message && d.range == range
            }) else {
                continue;
            };
            (repair.clone(), "omenaQueryStyleDiagnosticsForFile")
        } else {
            let Some(repair) = source_repair(now) else {
                continue;
            };
            (repair, "omenaQuerySourceSyntaxIndex")
        };
        if let Some((title, edit)) = checked_repair(state, document, repair) {
            actions.push(json!({
                "title":title,"kind":"quickfix","diagnostics":[requested],"edit":edit,
                "data":{"source":owner,"diagnosticIndex":index}
            }));
        }
    }
    actions.extend(suppressions);
    actions
}

fn same_diagnostic(requested: &Value, live: &Value) -> bool {
    ["range", "code", "message", "source"]
        .iter()
        .all(|key| requested[*key] == live[*key])
        && requested
            .get("severity")
            .is_none_or(|s| *s == live["severity"])
        && requested.get("data").is_none_or(|data| {
            data.is_null()
                || data.as_object().is_some_and(|obj| {
                    obj.iter().all(|(key, value)| {
                        // Only the snapshot and edit-bearing fields are preconditions.
                        // Timing and scheduling evidence belongs to the publish wave.
                        let bound = key.starts_with("create")
                            || matches!(
                                key.as_str(),
                                "snapshotId" | "documentVersion" | "provenance" | "querySeverity"
                            );
                        !bound || live["data"].get(key) == Some(value)
                    })
                })
        })
}

fn style_repairs(
    state: &LspShellState,
    uri: &str,
) -> Vec<(
    omena_query::OmenaQueryStyleDiagnosticV0,
    OmenaQueryStyleRepairV0,
)> {
    let coverage = crate::workspace_index::IndexCoverage::from_view(state);
    if coverage.style_failed {
        return Vec::new();
    }
    let Some(i) =
        crate::style_diagnostics::owned_style_diagnostics_render_inputs_for_uri(state, uri)
    else {
        return Vec::new();
    };
    omena_query::OmenaQueryStyleDiagnosticsRequestV0 {
        target_style_path: &i.document_uri,
        style_sources: &i.style_sources,
        source_documents: &i.source_documents,
        package_manifests: &i.package_manifests,
        classname_transform: None,
        external_mode: omena_query::OmenaQueryExternalModuleModeV0::Auto,
        external_sifs: &i.external_sifs,
        resolution_inputs: &i.resolution_inputs,
        suppression_mode: omena_query::OmenaQueryDiagnosticSuppressionModeV0::Apply,
        source_corpus_complete: !coverage.any() && !i.source_documents.is_empty(),
    }
    .diagnostic_repairs()
}

fn source_repair(live: &Value) -> Option<OmenaQueryStyleRepairV0> {
    if !matches!(
        live["code"].as_str(),
        Some("missingStaticClass" | "missingSelector")
    ) {
        return None;
    }
    let payload = live.pointer("/data/createSelector")?;
    let name = payload["selectorName"].as_str()?;
    if !omena_query::is_sass_member_identifier(name, false) {
        return None;
    }
    Some(OmenaQueryStyleRepairV0::Insert {
        label: format!(".{name}"),
        edit: OmenaQueryWorkspaceTextEditV0 {
            uri: payload["uri"].as_str()?.into(),
            range: lsp_range_from_value(&payload["range"])?,
            new_text: payload["newText"].as_str()?.into(),
        },
    })
}

fn checked_repair(
    state: &LspShellState,
    document: &crate::LspTextDocumentState,
    repair: OmenaQueryStyleRepairV0,
) -> Option<(String, Value)> {
    match repair {
        OmenaQueryStyleRepairV0::Insert { label, edit } => {
            let target = state.document(&edit.uri)?;
            if !is_style_document_uri(&target.uri)
                || target.uri.ends_with(".sass")
                || target.workspace_folder_uri != document.workspace_folder_uri
            {
                return None;
            }
            let title = format!("Add '{label}' to {}", file_label_from_uri(&edit.uri));
            Some((
                title,
                crate::workspace_edit::project_insertion(state, edit)?,
            ))
        }
        OmenaQueryStyleRepairV0::CreateModule {
            specifier,
            candidates,
        } => {
            let uri = creatable_module(state, document, &specifier, &candidates)?;
            Some((
                format!("Create {}", file_label_from_uri(&uri)),
                json!({
                    "documentChanges":[{"kind":"create","uri":uri,
                        "options":{"overwrite":false,"ignoreIfExists":false}}]
                }),
            ))
        }
    }
}

// File creation has no document version. Restrict it to a literal child
// path in an existing workspace directory and require failure on a race.
fn creatable_module(
    state: &LspShellState,
    document: &crate::LspTextDocumentState,
    specifier: &str,
    candidates: &[String],
) -> Option<String> {
    use crate::protocol::{canonicalize_path_for_identity, file_uri_to_path};
    let relative = specifier.strip_prefix("./")?;
    if !state.client_supports_create_file
        || !state.client_supports_document_changes
        || relative
            .split('/')
            .any(|c| c.is_empty() || c == "." || c == ".." || c == "node_modules")
        || relative.contains(['\\', '?', '#', '%', ':'])
        || relative.chars().any(char::is_control)
        || ![".module.css", ".module.scss", ".module.less"]
            .iter()
            .any(|ext| relative.ends_with(ext))
    {
        return None;
    }
    let workspace = file_uri_to_path(document.workspace_folder_uri.as_deref()?)?;
    let root = canonicalize_path_for_identity(&workspace).ok()?;
    let path = file_uri_to_path(&document.uri)?.parent()?.join(relative);
    let parent = path.parent()?;
    let physical = canonicalize_path_for_identity(parent).ok()?;
    if !physical.starts_with(&root)
        || !physical.is_dir()
        || physical != parent
        || !matches!(path.symlink_metadata(), Err(e) if e.kind()==std::io::ErrorKind::NotFound)
    {
        return None;
    }
    // Do not re-resolve a missing destination through a cached directory alias.
    let uri = omena_query::file_uri::path_to_file_uri_from_normalized_path(&path);
    if !candidates.iter().any(|candidate| {
        candidate == &uri || file_uri_to_path(candidate).is_some_and(|p| p == path)
    }) {
        return None;
    }
    state.document(&uri).is_none().then_some(uri)
}

fn suppression_actions(
    state: &LspShellState,
    document: &crate::LspTextDocumentState,
    diagnostic: &Value,
    index: usize,
) -> Vec<Value> {
    let mut actions = Vec::new();
    let Some(code) = diagnostic["code"].as_str() else {
        return actions;
    };
    let Some(range) = lsp_range_from_value(&diagnostic["range"]) else {
        return actions;
    };
    let line = range.start.line;
    let mut add = |line: usize, directive: &str, title: &str| {
        let indent = source_line_indent(&document.text, line);
        let pos = ParserPositionV0 { line, character: 0 };
        let edit = OmenaQueryWorkspaceTextEditV0 {
            uri: document.uri.clone(),
            range: omena_query::ParserRangeV0 {
                start: pos,
                end: pos,
            },
            new_text: format!("{indent}/* {directive} {code} [reason: 'TODO'] */\n"),
        };
        if let Some(edit) = crate::workspace_edit::project_insertion(state, edit) {
            let mut data = json!({"source":"omenaLspDiagnosticSuppressionCodeAction","diagnosticIndex":index,"code":code});
            if directive == "omena-ignore" {
                data["scope"] = json!("block");
            }
            actions.push(json!({
                "title":title,"kind":"quickfix","diagnostics":[diagnostic],"edit":edit,"data":data
            }));
        }
    };
    add(
        line,
        "omena-ignore-next-line",
        "Suppress this diagnostic on the next line",
    );
    if let Some(open) = enclosing_style_block_open_line(&document.text, line, range.start.character)
    {
        add(open, "omena-ignore", "Suppress diagnostics in this block");
    }
    actions
}

fn source_line_indent(source: &str, line: usize) -> String {
    source
        .lines()
        .nth(line)
        .map(|text| {
            text.chars()
                .take_while(|character| character.is_whitespace())
                .collect()
        })
        .unwrap_or_default()
}

fn enclosing_style_block_open_line(source: &str, line: usize, character: usize) -> Option<usize> {
    let offset = byte_offset_for_parser_position(source, ParserPositionV0 { line, character })?;
    let prefix = source.get(..offset)?;
    let mut block_stack = Vec::new();
    let mut current_line = 0usize;
    let mut quote: Option<char> = None;
    let mut in_block_comment = false;
    let mut characters = prefix.chars().peekable();

    while let Some(character) = characters.next() {
        if character == '\n' {
            current_line += 1;
            continue;
        }
        if in_block_comment {
            if character == '*' && characters.peek() == Some(&'/') {
                characters.next();
                in_block_comment = false;
            }
            continue;
        }
        if let Some(quote_character) = quote {
            if character == '\\' {
                if characters.peek().is_some() {
                    characters.next();
                }
            } else if character == quote_character {
                quote = None;
            }
            continue;
        }
        if character == '/' && characters.peek() == Some(&'*') {
            characters.next();
            in_block_comment = true;
            continue;
        }
        match character {
            '"' | '\'' => quote = Some(character),
            '{' => block_stack.push(current_line),
            '}' => {
                block_stack.pop();
            }
            _ => {}
        }
    }

    block_stack.last().copied()
}

fn resolve_lsp_refactor_code_actions(state: &LspShellState, params: Option<&Value>) -> Vec<Value> {
    let document_uri = document_uri_from_params(params);
    let Some(document) = state.document(document_uri.as_str()) else {
        return Vec::new();
    };
    if !is_style_document_uri(document.uri.as_str()) {
        return Vec::new();
    }
    let Some(range) = params
        .and_then(|value| value.get("range"))
        .and_then(lsp_range_from_value)
    else {
        return Vec::new();
    };

    let style_sources = style_sources_from_open_documents(
        state,
        document.workspace_folder_uri.as_deref(),
        Some(document.uri.as_str()),
    );
    let resolution_inputs =
        resolution_inputs_for_workspace_uri(state, document.workspace_folder_uri.as_deref());
    let actions = summarize_omena_query_style_refactor_code_actions_with_resolution_inputs(
        document.uri.as_str(),
        style_sources.as_slice(),
        document.text.as_str(),
        range,
        &[],
        &resolution_inputs,
    )
    .actions;
    render_omena_query_lsp_code_actions(actions)
}

fn render_omena_query_lsp_code_actions(actions: Vec<OmenaQueryCodeActionV0>) -> Vec<Value> {
    actions
        .into_iter()
        .enumerate()
        .map(|(index, action)| {
            let mut changes_by_uri = BTreeMap::<String, Vec<Value>>::new();
            for edit in action.edits {
                changes_by_uri.entry(edit.uri).or_default().push(json!({
                    "range": edit.range,
                    "newText": edit.new_text,
                }));
            }

            let changes = changes_by_uri
                .into_iter()
                .map(|(uri, edits)| (uri, Value::Array(edits)))
                .collect::<serde_json::Map<_, _>>();

            json!({
                "title": action.title,
                "kind": action.kind,
                "edit": {
                    "changes": Value::Object(changes),
                },
                "data": {
                    "source": action.source,
                    "actionIndex": index,
                },
            })
        })
        .collect()
}
