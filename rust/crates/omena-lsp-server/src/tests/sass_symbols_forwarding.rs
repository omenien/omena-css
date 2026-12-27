use super::*;

#[test]
fn resolves_sass_namespace_symbols_through_forwarded_alias_targets() -> TestResult {
    let workspace_path = std::env::temp_dir().join(format!(
        "omena-lsp-sass-forward-symbols-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let source_path = workspace_path.join("src").join("App.module.scss");
    let index_path = workspace_path
        .join("src")
        .join("shared")
        .join("_index.scss");
    let tokens_path = workspace_path
        .join("src")
        .join("shared")
        .join("_tokens.scss");
    fs::create_dir_all(fixture_parent(
        tokens_path.as_path(),
        "tokens fixture path has parent directory",
    )?)?;
    fs::write(
        workspace_path.join("tsconfig.json"),
        r#"{
  "compilerOptions": {
    "baseUrl": ".",
    "paths": {
      "$shared/*": ["src/shared/*"]
    }
  }
}"#,
    )?;
    fs::write(index_path.as_path(), r#"@forward "./tokens";"#)?;
    let target_text = r#"$gap: 1rem;
@mixin raised { box-shadow: none; }
@function tone($value) { @return $value; }
"#;
    fs::write(tokens_path.as_path(), target_text)?;
    let source_text = r#"@use "$shared/index" as tokens;
.button {
  color: tokens.$gap;
  @include tokens.raised;
  border-color: tokens.tone(tokens.$gap);
}
"#;
    fs::write(source_path.as_path(), source_text)?;

    let workspace_uri = path_to_file_uri(workspace_path.as_path());
    let source_uri = path_to_file_uri(source_path.as_path());
    let index_uri = path_to_file_uri(index_path.as_path());
    let tokens_uri = path_to_file_uri(tokens_path.as_path());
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
                        "uri": workspace_uri,
                        "name": "workspace-a",
                    },
                ],
            },
        }),
    );
    for (uri, text) in [
        (source_uri.as_str(), source_text),
        (index_uri.as_str(), r#"@forward "./tokens";"#),
        (tokens_uri.as_str(), target_text),
    ] {
        handle_lsp_message(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {
                    "textDocument": {
                        "uri": uri,
                        "languageId": "scss",
                        "version": 1,
                        "text": text,
                    },
                },
            }),
        );
    }

    let gap_position = parser_position_for_byte_offset(
        source_text,
        fixture_find(
            source_text,
            "$gap",
            "source fixture contains namespaced variable",
        )?,
    );
    let gap_definition = handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                },
                "position": gap_position,
            },
        }),
    );
    assert_eq!(
        gap_definition
            .as_ref()
            .and_then(|value| value.pointer("/result/0/uri")),
        Some(&json!(tokens_uri)),
    );

    let mixin_position = parser_position_for_byte_offset(
        source_text,
        fixture_find(
            source_text,
            "raised",
            "source fixture contains namespaced mixin",
        )?,
    );
    let mixin_definition = handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                },
                "position": mixin_position,
            },
        }),
    );
    assert_eq!(
        mixin_definition
            .as_ref()
            .and_then(|value| value.pointer("/result/0/uri")),
        Some(&json!(tokens_uri)),
    );

    let function_position = parser_position_for_byte_offset(
        source_text,
        fixture_find(
            source_text,
            "tone",
            "source fixture contains namespaced function",
        )?,
    );
    let function_definition = handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                },
                "position": function_position,
            },
        }),
    );
    assert_eq!(
        function_definition
            .as_ref()
            .and_then(|value| value.pointer("/result/0/uri")),
        Some(&json!(tokens_uri)),
    );

    let _ = fs::remove_dir_all(workspace_path.as_path());
    Ok(())
}

#[test]
fn sass_lexical_definition_and_edits_follow_one_shadow_with_folded_member() -> TestResult {
    let uri = "file:///workspace/one.module.scss";
    let text = "$ink_tone:red;\n.a{$ink-tone:blue; color:$ink_tone}\n.b{color:$ink-tone}\n";
    let mut state = LspShellState::default();
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
        "textDocument":{"uri":uri,"languageId":"scss","version":1,"text":text}}}),
    );
    for (id, line, origin) in [(2, 1, 1), (3, 2, 0)] {
        let response = handle_lsp_message(
            &mut state,
            json!({"jsonrpc":"2.0","id":id,"method":"textDocument/definition","params":{
            "textDocument":{"uri":uri},"position":{"line":line,"character":if line==1 {27} else {12}}}}),
        );
        let defs = response
            .as_ref()
            .and_then(|r| r["result"].as_array())
            .ok_or_else(|| std::io::Error::other(format!("missing definition {response:?}")))?;
        assert_eq!(defs.len(), 1, "{defs:?}");
        assert_eq!(defs[0]["range"]["start"]["line"], origin);
    }
    let response = handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","id":4,"method":"textDocument/rename","params":{
        "textDocument":{"uri":uri},"position":{"line":1,"character":27},"newName":"paint"}}),
    );
    let edits = response
        .as_ref()
        .and_then(|r| r["result"]["changes"][uri].as_array())
        .ok_or_else(|| std::io::Error::other(format!("missing edits {response:?}")))?;
    assert_eq!(edits.len(), 2, "{edits:?}");
    let mut line = text.lines().nth(1).unwrap_or_default().to_owned();
    let mut spans = Vec::new();
    for edit in edits {
        let range = &edit["range"];
        assert_eq!(range["start"]["line"], 1);
        spans.push((
            range["start"]["character"].as_u64().unwrap_or_default() as usize,
            range["end"]["character"].as_u64().unwrap_or_default() as usize,
            edit["newText"].as_str().unwrap_or_default(),
        ));
    }
    spans.sort_unstable();
    for (start, end, replacement) in spans.into_iter().rev() {
        line.replace_range(start..end, replacement);
    }
    assert_eq!(line, ".a{$paint:blue; color:$paint}");
    Ok(())
}

#[test]
fn sass_forward_filters_preserve_prefix_and_exposed_member_kind_in_definitions() -> TestResult {
    let workspace = std::env::temp_dir().join(format!(
        "omena-sass-typed-forward-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    fs::create_dir_all(&workspace)?;
    let mut state = LspShellState::default();
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"workspaceFolders":[{"uri":path_to_file_uri(&workspace),"name":"typed"}]}}),
    );
    let app = "@use './index' as theme_a; .a {\ncolor:theme_a.$ui_x-t-ink;\n@include theme_a.ui-x-t_ink;\ncolor:theme_a.ui-x-t-ink();\n}";
    let src = path_to_file_uri(&workspace.join("app.scss"));
    let target = path_to_file_uri(&workspace.join("_base.scss"));
    let index = path_to_file_uri(&workspace.join("_index.scss"));
    for (filename, text) in [
        (
            "_base.scss",
            "$t_ink:red;\n@mixin t_ink {color:blue;}\n@function t_ink(){@return blue;}",
        ),
        (
            "_index.scss",
            "@forward './base' as ui_x-* show $ui-x-t_ink;\n.b{color:$t_ink}",
        ),
        ("app.scss", app),
    ] {
        let path = workspace.join(filename);
        fs::write(&path, text)?;
        handle_lsp_message(
            &mut state,
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":path_to_file_uri(&path),"languageId":"scss","version":1,"text":text}}}),
        );
    }
    for (id, uri, line, character, visible) in [
        (2, &src, 1, 21, true),
        (3, &src, 2, 22, false),
        (4, &src, 3, 22, false),
        (5, &index, 1, 12, false),
    ] {
        let response = handle_lsp_message(
            &mut state,
            json!({"jsonrpc":"2.0","id":id,"method":"textDocument/definition","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}}),
        );
        let result = &response.as_ref().ok_or("no definition response")?["result"];
        assert_eq!(result.get(0).is_some(), visible, "{id} {result}");
        if visible {
            assert_eq!(result[0]["uri"], target);
            assert_eq!(result[0]["range"]["start"]["line"], 0);
        }
    }
    fs::remove_dir_all(workspace)?;
    Ok(())
}
