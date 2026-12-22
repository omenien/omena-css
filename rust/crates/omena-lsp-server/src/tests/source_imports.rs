use super::*;

#[test]
fn resolves_source_references_from_asi_imports_without_panicking() {
    let mut state = LspShellState::default();
    handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": "file:///workspace-a",
                        "name": "workspace-a",
                    },
                ],
            },
        }),
    );
    handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace-a/src/App.tsx",
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "import {WidgetA, WidgetB} from \"@repo/widgets\"\nimport styles from \"./styles.module.scss\"\nconst view = <div className={styles.root} />",
                },
            },
        }),
    );
    let source_index = state
        .document("file:///workspace-a/src/App.tsx")
        .map(|document| document.source_syntax_index.clone());
    assert_eq!(
        source_index
            .as_ref()
            .map(|index| index.imported_style_bindings.as_slice()),
        Some(
            [ImportedStyleBinding {
                binding: "styles".to_string(),
                style_uri: "file:///workspace-a/src/styles.module.scss".to_string(),
            }]
            .as_slice()
        ),
    );

    handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace-a/src/styles.module.scss",
                    "languageId": "scss",
                    "version": 1,
                    "text": ".root { display: block; }",
                },
            },
        }),
    );

    let definition_response = handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace-a/src/App.tsx",
                },
                "position": {
                    "line": 2,
                    "character": 37,
                },
            },
        }),
    );

    assert_eq!(
        definition_response
            .as_ref()
            .and_then(|value| value.pointer("/result/0/uri")),
        Some(&json!("file:///workspace-a/src/styles.module.scss")),
    );
    assert_eq!(
        definition_response
            .as_ref()
            .and_then(|value| value.pointer("/result/0/range")),
        Some(&json!({
            "start": {
                "line": 0,
                "character": 1,
            },
            "end": {
                "line": 0,
                "character": 5,
            },
        })),
    );
}

#[test]
fn attributed_style_checks_presence_without_inventing_token_references() -> Result<(), String> {
    let mut state = LspShellState::default();
    let app = "file:///workspace-a/src/App.ts";
    let css = "file:///workspace-a/src/button.module.css";
    let ghost = "file:///workspace-a/src/ghost.module.css";
    let open = |state: &mut LspShellState, uri: &str, language: &str, text: &str| {
        handle_lsp_message(
            state,
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":language,"version":1,"text":text}}}),
        );
    };
    let diagnostic_lines = |state: &LspShellState| -> Result<Vec<(u64, String)>, String> {
        let ds = crate::resolve_source_diagnostics_for_uri(state, app);
        ds.as_array()
            .ok_or_else(|| format!("invalid diagnostics {ds}"))?
            .iter()
            .map(|d| {
                let line = d
                    .pointer("/range/start/line")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| d.to_string())?;
                let code = d
                    .get("code")
                    .and_then(Value::as_str)
                    .ok_or_else(|| d.to_string())?;
                Ok((line, code.into()))
            })
            .collect()
    };
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"workspaceFolders":[{"uri":"file:///workspace-a","name":"workspace-a"}]}}),
    );
    open(&mut state, css, "css", ".primary{color:red}");
    open(
        &mut state,
        app,
        "typescript",
        r#"import map from "./button.module.css";
import sheet from "./button.module.css" with {type:"css"};
import raw from "./button.module.css?raw";
import ghost from "./ghost.module.css" with {type:"css"};
map.primary; map.wrong; sheet.something; raw.any; ghost.test;"#,
    );
    let doc = state.document(app).ok_or("app not admitted")?;
    assert_eq!(doc.source_syntax_index.imported_style_bindings.len(), 1);
    assert_eq!(doc.source_syntax_index.style_property_accesses.len(), 2);
    assert_eq!(doc.source_resources().count(), 3);
    assert!(!doc.source_module_specifier_index_complete());
    assert_eq!(
        diagnostic_lines(&state)?,
        [
            (3, "missing-module".into()),
            (4, "missingStaticClass".into())
        ]
    );
    open(&mut state, ghost, "css", ".other{}");
    assert_eq!(
        diagnostic_lines(&state)?,
        [(4, "missingStaticClass".into())]
    );
    assert_eq!(
        crate::diagnostics_scheduler::scoped_source_republish_uris_for_style_change(
            &state,
            ghost,
            vec![app.to_owned()]
        ),
        [app]
    );
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":ghost}}}),
    );
    assert_eq!(
        diagnostic_lines(&state)?,
        [
            (3, "missing-module".into()),
            (4, "missingStaticClass".into())
        ]
    );
    Ok(())
}
