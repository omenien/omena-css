//! documentLink (style dependency specifiers → resolved files) and
//! workspace/symbol (name search over precomputed style declarations).

use super::*;

fn open(state: &mut LspShellState, uri: &str, language: &str, text: &str) {
    handle_lsp_message(
        state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": uri,
                    "languageId": language,
                    "version": 1,
                    "text": text,
                },
            },
        }),
    );
}

#[test]
fn document_links_resolve_style_dependency_specifiers() -> TestResult {
    let workspace_path = std::env::temp_dir().join(format!(
        "omena-lsp-document-links-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let src_dir = workspace_path.join("src");
    fs::create_dir_all(src_dir.as_path())?;
    fs::write(src_dir.join("_tokens.scss").as_path(), "$brand: #fff;\n")?;
    let style_path = src_dir.join("App.module.scss");
    let style_text = "@use \"./tokens\" as *;\n.root { color: $brand; }\n";
    fs::write(style_path.as_path(), style_text)?;
    let style_uri = path_to_file_uri(style_path.as_path());
    let mut state = LspShellState::default();
    handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {"uri": path_to_file_uri(workspace_path.as_path()), "name": "links"},
                ],
            },
        }),
    );
    open(&mut state, style_uri.as_str(), "scss", style_text);

    let response = handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/documentLink",
            "params": { "textDocument": { "uri": style_uri } },
        }),
    );
    let links = response
        .as_ref()
        .and_then(|value| value.pointer("/result"))
        .and_then(Value::as_array)
        .cloned()
        .ok_or("documentLink must answer with an array")?;
    assert_eq!(links.len(), 1, "one @use specifier, one link: {links:?}");
    let target = links[0]
        .pointer("/target")
        .and_then(Value::as_str)
        .ok_or("link carries a target")?;
    assert!(
        target.ends_with("_tokens.scss"),
        "the link targets the RESOLVED partial, not the literal specifier: {target}"
    );
    let start_character = links[0]
        .pointer("/range/start/character")
        .and_then(Value::as_u64)
        .ok_or("link carries a range")?;
    assert_eq!(
        start_character, 6,
        "the range sits INSIDE the quotes of `@use \"./tokens\"`"
    );
    let _ = fs::remove_dir_all(workspace_path.as_path());
    Ok(())
}

#[test]
fn workspace_symbols_search_style_declarations() -> TestResult {
    let mut state = LspShellState::default();
    open(
        &mut state,
        "file:///ws-symbols/src/App.module.scss",
        "scss",
        ".navBadge { color: red; }\n.plain { color: blue; }\n",
    );
    open(
        &mut state,
        "file:///ws-symbols/src/_tokens.scss",
        "scss",
        "$navSpacing: 12px;\n",
    );

    // Foreign (node_modules) stylesheets are admitted for resolution but
    // must never surface their internals in the symbol search.
    open(
        &mut state,
        "file:///ws-symbols/node_modules/pkg/dist/_lib.scss",
        "scss",
        ".navLibraryInternal { color: green; }\n",
    );

    let response = handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "workspace/symbol",
            "params": { "query": "nav" },
        }),
    );
    let symbols = response
        .as_ref()
        .and_then(|value| value.pointer("/result"))
        .and_then(Value::as_array)
        .cloned()
        .ok_or("workspace/symbol must answer with an array")?;
    let names = symbols
        .iter()
        .filter_map(|symbol| symbol.pointer("/name").and_then(Value::as_str))
        .collect::<Vec<_>>();
    assert!(
        names.contains(&".navBadge"),
        "class declarations are searchable: {names:?}"
    );
    assert!(
        names.contains(&"$navSpacing"),
        "sass variable declarations are searchable: {names:?}"
    );
    assert!(
        !names.contains(&".plain"),
        "non-matching names stay out: {names:?}"
    );
    assert!(
        !names.contains(&".navLibraryInternal"),
        "foreign-origin declarations stay out: {names:?}"
    );
    Ok(())
}

#[test]
fn sass_roots_keep_links_and_member_reads_on_their_own_directive() -> TestResult {
    let mut state = LspShellState::default();
    let root = "file:///workspace";
    let uri = "file:///workspace/src/main.scss";
    let regular = "file:///workspace/a/_tokens.scss";
    let legacy = "file:///workspace/a/_tokens.import.scss";
    let alternate = "file:///workspace/b/_tokens.scss";
    let source = "@use 'tokens' as t; /* @use 'tokens'; */\n@import 'tokens';\n.a { content: 'tokens'; color:t.$v; background:$v; }";
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"workspaceFolders":[{"uri":root,"name":"links"}]}}),
    );
    for (file, text) in [
        (regular, "$v:red;"),
        (legacy, "$v:blue;"),
        (alternate, "$v:green;"),
        (uri, source),
    ] {
        open(&mut state, file, "scss", text);
    }
    for (roots, targets) in [
        (["a", "b"], [regular, legacy]),
        (["b", "a"], [alternate, alternate]),
        (["a", "b"], [regular, legacy]),
    ] {
        state
            .resolution
            .workspace_style_resolution_inputs
            .entry(root.to_string())
            .or_default()
            .sass_load_paths = Some(roots.map(|name| format!("/workspace/{name}")).to_vec());
        let request = |state: &mut LspShellState, method: &str, position: Value| {
            handle_lsp_message(
                state,
                json!({"jsonrpc":"2.0","id":2,"method":method,"params":{"textDocument":{"uri":uri},"position":position}}),
            )
        };
        let response =
            request(&mut state, "textDocument/documentLink", Value::Null).ok_or("links")?;
        let links = response["result"].as_array().ok_or("document links")?;
        assert_eq!(links.len(), 2, "{response}");
        for (index, target) in targets.iter().enumerate() {
            assert_eq!(links[index]["target"], *target, "{response}");
            assert_eq!(
                links[index]["range"]["start"],
                json!({"line":index,"character":([6,9][index])})
            );
            let offset = if index == 0 {
                source.find("$v")
            } else {
                source.rfind("$v")
            }
            .ok_or("member")?
                + 1;
            let position = parser_position_for_byte_offset(source, offset);
            let definition = request(&mut state, "textDocument/definition", json!(position))
                .ok_or("definition")?;
            assert_eq!(definition["result"][0]["uri"], *target, "{definition}");
        }
    }
    Ok(())
}

#[test]
fn sass_legacy_inventory_does_not_depend_on_open_tabs() -> TestResult {
    let root = std::env::temp_dir().join(format!(
        "omena-sass-inventory-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let a = root.join("a/s/_t.scss");
    let b = root.join("b/s/_t.scss");
    let ws = path_to_file_uri(&root);
    let uri = path_to_file_uri(&root.join("main.scss"));
    let a_uri = path_to_file_uri(&a);
    let b_uri = path_to_file_uri(&b);
    for path in [&a, &b] {
        fs::create_dir_all(path.parent().ok_or("parent")?)?;
        fs::write(path, "$v:red;")?;
    }
    let mut state = LspShellState::default();
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"workspaceFolders":[{"uri":ws,"name":"inventory"}]}}),
    );
    index_workspace_style_files(&mut state);
    open(&mut state, &a_uri, "scss", "$v:blue;");
    let source = "@use 's/t.scss' as t;.p{color:t.$v}";
    open(&mut state, &uri, "scss", source);
    let position = parser_position_for_byte_offset(source, source.find("$v").ok_or("read")? + 1);
    let observe = |s: &LspShellState| {
        crate::observe_lsp_sass_route(
            s,
            &uri,
            Some(&ws),
            "s/t.scss",
            omena_query::SassDirectiveV0::Module,
        )
    };
    let ambiguous = observe(&state);
    assert!(ambiguous.target.is_none(), "{ambiguous:?}");
    for file in [&a_uri, &b_uri] {
        assert!(ambiguous.candidates.contains(file), "{ambiguous:?}");
    }
    let rename=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":2,"method":"textDocument/rename","params":{"textDocument":{"uri":uri},"position":position,"newName":"paint"}})).ok_or("rename reply")?;
    assert!(rename["result"].is_null(), "{rename}");
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":a_uri}}}),
    );
    assert!(observe(&state).target.is_none());
    fs::remove_file(&b)?;
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":b_uri,"type":3}]}}),
    );
    assert_eq!(observe(&state).target.as_deref(), Some(a_uri.as_str()));
    state.style_index_incomplete = true;
    assert!(observe(&state).target.is_none());
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn sass_reexports_legacy_imports_but_never_wildcard_use() -> TestResult {
    let b = "file:///workspace/_b.scss";
    let m = "file:///workspace/_m.scss";
    let a = "file:///workspace/app.scss";
    let source = "@use './m' as m; .x{color:m.$v}";
    for (middle, visible) in [
        ("@import './b';", true),
        ("@use './b' as *;", false),
        (".nested{@import './b';}", false),
        ("@media all{@import './b';}", false),
    ] {
        let mut state = LspShellState::default();
        for (uri, text) in [(b, "$v:#f00;"), (m, middle), (a, source)] {
            open(&mut state, uri, "scss", text);
        }
        let position =
            parser_position_for_byte_offset(source, source.find("$v").ok_or("read")? + 1);
        let def=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":a},"position":position}})).ok_or("definition")?;
        assert_eq!(def["result"][0]["uri"] == b, visible, "{def}");
        let colors=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":3,"method":"textDocument/documentColor","params":{"textDocument":{"uri":a}}})).ok_or("color")?;
        assert_eq!(
            colors["result"][0]["color"]["red"] == 1.0,
            visible,
            "{colors}"
        );
        let rename=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":4,"method":"textDocument/rename","params":{"textDocument":{"uri":b},"position":{"line":0,"character":1},"newName":"paint"}})).ok_or("rename")?;
        assert_eq!(
            rename["result"]["changes"][b][0]["newText"], "paint",
            "{rename}"
        );
        let edits = &rename["result"]["changes"][a];
        if visible {
            let start = source.find("$v").ok_or("read")? + 1;
            assert_eq!(
                edits,
                &json!([{"range":{"start":{"line":0,"character":start},"end":{"line":0,"character":start+1}},"newText":"paint"}])
            );
            let mut applied = source.to_owned();
            applied.replace_range(
                start..start + 1,
                edits[0]["newText"].as_str().ok_or("text")?,
            );
            assert_eq!(applied, "@use './m' as m; .x{color:m.$paint}");
        } else {
            assert!(edits.is_null(), "{rename}");
        }
    }
    Ok(())
}

#[test]
fn sass_inherited_search_roots_rebind_cached_colors_and_foreign_members() -> TestResult {
    let root = std::env::temp_dir().join(format!(
        "omena-sass-policy-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let ws = path_to_file_uri(&root);
    let uri = path_to_file_uri(&root.join("main.scss"));
    let base = root.join("settings/base.json");
    let alias = root.join("omena.toml");
    fs::create_dir_all(root.join("settings"))?;
    fs::write(
        &alias,
        "extends = ['settings/default.toml','settings/base.json']\n",
    )?;
    fs::write(
        root.join("settings/default.toml"),
        "[sass]\nloadPaths=['ignored']",
    )?;
    for (dir, color) in [("red", "#f00"), ("blue", "#00f")] {
        let path = root.join("node_modules").join(dir);
        fs::create_dir_all(&path)?;
        fs::write(path.join("_t.scss"), format!("$v:{color};"))?;
        fs::write(path.join("_t.import.scss"), "$v:#0f0;")?;
    }
    let write = |dir: &str| {
        fs::write(
            &base,
            json!({"sass":{"loadPaths":[format!("node_modules/{dir}")]}}).to_string(),
        )
    };
    write("red")?;
    let mut state = LspShellState::default();
    handle_lsp_message(
        &mut state,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"workspaceFolders":[{"uri":ws,"name":"config"}]}}),
    );
    let source = "@use 't' as t; @import 't'; .p{color:t.$v; background:$v}";
    open(&mut state, &uri, "scss", source);
    let request = |state: &mut LspShellState, method: &str| {
        handle_lsp_message(
            state,
            json!({"jsonrpc":"2.0","id":2,"method":method,"params":{"textDocument":{"uri":uri}}}),
        )
    };
    let notify = |state: &mut LspShellState, kind: u32| {
        handle_lsp_message(
            state,
            json!({"jsonrpc":"2.0","method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":path_to_file_uri(&base),"type":kind}]}}),
        );
    };
    for (dir, event) in [("red", 0), ("blue", 2), ("red", 1)] {
        if event != 0 {
            if event == 1 {
                fs::remove_file(&base)?;
                notify(&mut state, 3);
                let absent =
                    request(&mut state, "textDocument/documentColor").ok_or("absent colors")?;
                assert_eq!(absent["result"], json!([]), "{absent}");
            }
            write(dir)?;
            notify(&mut state, event);
        }
        let links = request(&mut state, "textDocument/documentLink").ok_or("links")?;
        let colors = request(&mut state, "textDocument/documentColor").ok_or("colors")?;
        assert_eq!(
            colors["result"][0]["color"][dir], 1.0,
            "{dir} {links} {colors}"
        );
        assert_eq!(
            colors["result"][1]["color"]["green"], 1.0,
            "{dir} {links} {colors}"
        );
        for (n, file) in ["_t.scss", "_t.import.scss"].iter().enumerate() {
            let target = path_to_file_uri(&root.join("node_modules").join(dir).join(file));
            assert_eq!(links["result"][n]["target"], target, "{links}");
            assert!(state.document(&target).is_some(), "{target}");
        }
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn legacy_imports_bind_only_after_insertion_in_their_block() -> TestResult {
    let a = "file:///workspace/app.scss";
    let b = "file:///workspace/_b.scss";
    let c = "file:///workspace/_c.scss";
    let source = ".a{a:$v; @import './b'; b:$v} .x{c:$v} .c{@import './c'; d:$v}";
    let mut state = LspShellState::default();
    for (uri, text) in [(b, "$v:#f00;"), (c, "$v:#00f;"), (a, source)] {
        open(&mut state, uri, "scss", text);
    }
    for ((offset, _), expected) in source
        .match_indices("$v")
        .zip([None, Some(b), None, Some(c)])
    {
        let position = parser_position_for_byte_offset(source, offset + 1);
        let def=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":a},"position":position}})).ok_or("definition")?;
        assert_eq!(def["result"][0]["uri"].as_str(), expected, "{offset} {def}");
    }
    let colors=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":3,"method":"textDocument/documentColor","params":{"textDocument":{"uri":a}}})).ok_or("color")?;
    assert_eq!(
        colors["result"].as_array().ok_or("array")?.len(),
        2,
        "{colors}"
    );
    assert_eq!(colors["result"][0]["color"]["red"], 1.0);
    assert_eq!(colors["result"][1]["color"]["blue"], 1.0);
    let rename=handle_lsp_message(&mut state,json!({"jsonrpc":"2.0","id":4,"method":"textDocument/rename","params":{"textDocument":{"uri":b},"position":{"line":0,"character":1},"newName":"paint"}})).ok_or("rename")?;
    let app = rename["result"]["changes"][a].as_array().ok_or("edits")?;
    assert_eq!(app.len(), 1, "{rename}");
    let start = source.find("b:$v").ok_or("b")? + 3;
    assert_eq!(app[0]["range"]["start"]["character"], start);
    assert_eq!(app[0]["range"]["end"]["character"], start + 1);
    assert_eq!(app[0]["newText"], "paint");
    let mut applied = source.to_owned();
    applied.replace_range(start..start + 1, app[0]["newText"].as_str().ok_or("text")?);
    assert_eq!(applied, source.replace("b:$v", "b:$paint"));
    Ok(())
}

#[test]
fn rename_projection_checks_every_range_and_revision_before_returning_any_edits() {
    use omena_query::{OmenaQueryWorkspaceTextEditV0, ParserRangeV0};
    let mut state = LspShellState::default();
    let a = "file:///workspace/rename-test.module.css";
    let b = "file:///workspace/rename-test.ts";
    open(&mut state, a, "css", "/*😀*/.hero{}");
    open(&mut state, b, "typescript", "s.hero");
    let edit = |uri: &str, start, end, name: &str| OmenaQueryWorkspaceTextEditV0 {
        uri: uri.to_owned(),
        range: ParserRangeV0 {
            start: ParserPositionV0 {
                line: 0,
                character: start,
            },
            end: ParserPositionV0 {
                line: 0,
                character: end,
            },
        },
        new_text: name.to_owned(),
    };
    let class = edit(a, 7, 11, "primary");
    let read = edit(b, 2, 6, "primary");
    let plan = vec![read.clone(), class.clone(), class.clone()];
    let legacy = workspace_edit::project(&state, plan.clone());
    assert_eq!(legacy["changes"][a].as_array().map(Vec::len), Some(1));
    assert_eq!(legacy["changes"][b][0]["newText"], "primary");
    state.client_supports_document_changes = true;
    let current = workspace_edit::project(&state, plan.clone());
    let docs = &current["documentChanges"];
    assert_eq!(docs.as_array().map(Vec::len), Some(2));
    assert_eq!(docs[0]["textDocument"], json!({"uri": a, "version": 1}));
    assert_eq!(docs[0]["edits"], legacy["changes"][a]);
    for bad in [
        edit(a, 3, 4, "split-surrogate"),
        edit(a, 7, 11, "conflict"),
        edit(a, 6, 8, "overlap"),
        edit(b, 0, 7, "out-of-bounds"),
        edit("file:///workspace/missing.ts", 0, 1, "unknown"),
    ] {
        let mut edits = plan.clone();
        edits.push(bad);
        assert!(workspace_edit::project(&state, edits).is_null());
    }
    for (version, valid) in [(json!(1), true), (json!(0), false), (Value::Null, false)] {
        assert_eq!(
            workspace_edit::matches_request_version(
                &state,
                Some(&json!({"textDocument":{"uri":b,"version":version}}))
            ),
            valid
        );
    }
    state.remove_open_document_uri(b);
    assert!(workspace_edit::project(&state, plan).is_null());
}
