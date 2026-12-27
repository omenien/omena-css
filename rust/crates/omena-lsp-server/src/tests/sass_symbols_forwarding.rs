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
    for (id, uri, line, character) in [(7, &target, 0, 2), (8, &src, 1, 21)] {
        let response=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":id,"method":"textDocument/rename","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character},"newName":"paint"}})).ok_or("rename")?;
        assert!(
            response["result"].is_null(),
            "prefix/filter must not be stripped: {response:?}"
        );
    }
    fs::remove_dir_all(workspace)?;
    Ok(())
}

#[test]
fn sass_checked_rename_respects_flow_parameter_capture_and_collision_boundaries() -> TestResult {
    let uri = "file:///workspace/edit.scss";
    for (text, needle, replacement, count) in [
        (
            "$x:red;@function f(){@if true{$x:blue;@return $x;}}.b{color:$x}",
            "return $x",
            "tmp",
            2,
        ),
        (
            "$x:red;@function f(){@if true{$x:blue;}@return $x;}.b{color:$x}",
            "return $x",
            "tone",
            3,
        ),
        (
            "@function inc($p){$p:$p + 1;@return $p;}",
            "return $p",
            "arg",
            4,
        ),
        (
            "$x:red; @if true{@if true{$x:blue;}}.b{color:$x}",
            "color:$x",
            "tone",
            3,
        ),
        (
            "$s:1;@mixin m{@content($s:1)} .a{@include m using($s){top:$s}}",
            "$s:1",
            "b",
            1,
        ),
        (
            "$name:red; @mixin using($c){color:$c} .a{@include using($name)}",
            "$name:red",
            "alt",
            2,
        ),
        (
            "@mixin m{@content($s:1)} .a{@include m using($s){top:$s}}",
            "top:$s",
            "b",
            0,
        ),
        (
            "@mixin m($s){top:$s} .a{@include m($s:1)}",
            "top:$s",
            "b",
            0,
        ),
        ("@mixin m($s){top:$s} .a{@include m(1)}", "top:$s", "b", 2),
        ("$x:red;$y:blue;.a{color:$x}", "color:$x", "y", 0),
        ("$x:red;.a{$y:blue;color:$x}", "color:$x", "y", 0),
        (
            "@mixin m(){color:$x} $x:red;.a{@include m()}",
            "$x:red",
            "tone",
            0,
        ),
        (
            "$ink:red; .a{content:'😀';color:$ink}",
            "color:$ink",
            "a-b",
            2,
        ),
        (
            "$a_b:red;$target:blue; .a{color:$target}",
            "color:$target",
            "a-b",
            0,
        ),
    ] {
        let mut state = LspShellState::default();
        handle_lsp_message(
            &mut state,
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":"scss","version":1,"text":text}}}),
        );
        let offset = text.find(needle).ok_or("needle")? + needle.find('$').ok_or("sigil")? + 1;
        let response=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":2,"method":"textDocument/rename","params":{
            "textDocument":{"uri":uri},"position":parser_position_for_byte_offset(text,offset),"newName":replacement}})).ok_or("rename")?;
        let result = &response["result"];
        if count == 0 {
            assert!(result.is_null(), "{text}: {result:?}");
        } else {
            assert_eq!(
                result["changes"][uri].as_array().map(Vec::len),
                Some(count),
                "{text}: {result:?}"
            );
        }
        assert_eq!(state.document(uri).map(|doc| doc.text.as_str()), Some(text));
    }
    Ok(())
}

#[test]
fn private_sass_binding_cannot_cross_visibility_or_capture_an_unedited_reader() -> TestResult {
    let mut state = LspShellState::default();
    let owner = "file:///workspace/_t.scss";
    for (uri, text) in [
        (owner, "$-x:1;$z:1; .a{color:$-x}"),
        ("file:///workspace/_o.scss", "$y:2;"),
        (
            "file:///workspace/app.scss",
            "@use './t' as *;@use './o' as *;.b{gap:$y}",
        ),
    ] {
        handle_lsp_message(
            &mut state,
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"scss","version":1,"text":text}}}),
        );
    }
    for (replacement, allowed) in [("y", false), ("-next", true)] {
        let response=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":9,"method":"textDocument/rename","params":{"textDocument":{"uri":owner},"position":{"line":0,"character":2},"newName":replacement}})).ok_or("no rename response")?;
        if allowed {
            assert_eq!(
                response["result"]["changes"][owner]
                    .as_array()
                    .map(Vec::len),
                Some(2),
                "{response}"
            );
        } else {
            assert!(response["result"].is_null(), "{response}");
        }
    }
    Ok(())
}

#[test]
fn sass_prefix_rename_checks_transitive_header_authority() -> TestResult {
    let dir = std::env::temp_dir().join(format!(
        "omena-forward-rename-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    fs::create_dir_all(&dir)?;
    for (app, forward, allowed) in [
        ("@use './m' with ($p-v:2);", "@forward './b' as p-*;", false),
        ("@forward './m' show $p-v;", "@forward './b' as p-*;", false),
        ("@use './m';", "@forward './b';", true),
    ] {
        let mut state = LspShellState::default();
        let base = path_to_file_uri(&dir.join("_b.scss"));
        handle_lsp_message(
            &mut state,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"workspaceFolders":[{"uri":path_to_file_uri(&dir),"name":"rename"}]}}),
        );
        for (file, text) in [
            ("_b.scss", "$v:1 !default;"),
            ("_m.scss", forward),
            ("app.scss", app),
        ] {
            let path = dir.join(file);
            fs::write(&path, text)?;
            handle_lsp_message(
                &mut state,
                json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":path_to_file_uri(&path),"languageId":"scss","version":1,"text":text}}}),
            );
        }
        let response=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":10,"method":"textDocument/rename","params":{"textDocument":{"uri":base},"position":{"line":0,"character":1},"newName":"new-v"}})).ok_or("rename")?;
        assert!(
            response.pointer("/result/changes").is_some() == allowed,
            "partial rename for {app}: {response}"
        );
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}
