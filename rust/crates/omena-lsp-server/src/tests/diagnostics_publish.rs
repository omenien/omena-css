use super::*;

#[test]
fn refreshes_open_document_diagnostics_after_initialized_indexing() {
    let workspace_root = std::env::temp_dir().join(format!(
        "omena-lsp-server-initialized-diagnostics-{}",
        std::process::id()
    ));
    let src_dir = workspace_root.join("src");
    let style_path = src_dir.join("App.module.scss");
    let _ = std::fs::remove_dir_all(&workspace_root);
    let create_dir_result = std::fs::create_dir_all(&src_dir);
    assert!(
        create_dir_result.is_ok(),
        "create initialized-diagnostics fixture directory: {:?}",
        create_dir_result.err(),
    );
    let write_result = std::fs::write(&style_path, ".known { color: red; }");
    assert!(
        write_result.is_ok(),
        "write initialized-diagnostics style fixture: {:?}",
        write_result.err(),
    );

    let workspace_uri = format!("file://{}", workspace_root.display());
    let source_uri = format!("file://{}/src/App.tsx", workspace_root.display());
    let mut state = LspShellState::default();
    let initialize_outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": "initialized-diagnostics",
                    },
                ],
            },
        }),
    );
    assert_eq!(initialize_outputs.len(), 1);

    let open_outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "const view = <div className=\"missing\" />;",
                },
            },
        }),
    );
    assert_eq!(
        open_outputs
            .first()
            .and_then(|value| value.pointer("/params/diagnostics")),
        Some(&json!([])),
    );

    let initialized_outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {},
        }),
    );
    assert_eq!(
        initialized_outputs
            .first()
            .and_then(|value| value.pointer("/params/uri")),
        Some(&json!(source_uri)),
    );
    assert_eq!(
        initialized_outputs
            .first()
            .and_then(|value| value.pointer("/params/diagnostics/0/range")),
        Some(&json!({
            "start": {
                "line": 0,
                "character": 29,
            },
            "end": {
                "line": 0,
                "character": 36,
            },
        })),
    );
    let _ = std::fs::remove_dir_all(&workspace_root);
}

#[test]
fn dedupes_watched_style_diagnostics_notifications() {
    let workspace_uri = "file:///workspace-dedupe";
    let source_uri = "file:///workspace-dedupe/src/App.tsx";
    let style_uri = "file:///workspace-dedupe/src/App.module.scss";
    let mut state = LspShellState::default();

    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": "workspace-dedupe",
                    },
                ],
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 1,
                    "text": ".root { color: red; }",
                },
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "import styles from \"./App.module.scss\";\nconst view = <div className={styles.root} />;",
                },
            },
        }),
    );

    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeWatchedFiles",
            "params": {
                "changes": [
                    {
                        "uri": style_uri,
                        "type": 2,
                    },
                    {
                        "uri": style_uri,
                        "type": 2,
                    },
                ],
            },
        }),
    );
    let published_uris = outputs
        .iter()
        .filter_map(|value| value.pointer("/params/uri").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(
        published_uris.is_empty(),
        "duplicate watched-file events must not redeliver unchanged diagnostics: {published_uris:?}"
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        1,
        "duplicate watched URIs must still collapse to one dependency refresh"
    );
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn style_text_edit_republishes_only_dependent_open_source_documents() {
    let workspace_uri = "file:///workspace-source-republish";
    let style_uri = "file:///workspace-source-republish/src/Widget.module.scss";
    let related_source_uri = "file:///workspace-source-republish/src/App.tsx";
    let source_uri = "file:///workspace-source-republish/src/Unrelated.tsx";
    let mut state = LspShellState::default();

    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": "source-republish",
                    },
                ],
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 1,
                    "text": ".root { color: red; }",
                },
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "const view = <section />;",
                },
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": related_source_uri,
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "import styles from \"./Widget.module.scss\";\nconst view = <section className={styles.root} />;",
                },
            },
        }),
    );

    let unrelated_before = resolve_source_diagnostics_for_uri(&state, source_uri);
    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "version": 2,
                },
                "contentChanges": [
                    {
                        "text": ".other { color: blue; }",
                    },
                ],
            },
        }),
    );
    let published_uris = outputs
        .iter()
        .filter_map(|value| value.pointer("/params/uri").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(
        published_uris.contains(&related_source_uri),
        "dependent open source document must be republished: {published_uris:?}"
    );
    assert!(
        !published_uris.contains(&source_uri),
        "unrelated open source document must not be republished: {published_uris:?}"
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        1
    );

    let published_by_uri = published_diagnostics_by_uri(outputs.as_slice());
    let expected_related_diagnostics =
        resolve_source_diagnostics_for_uri(&state, related_source_uri);
    let expected_related_outputs =
        crate::diagnostics_scheduler::publish_tiered_diagnostics_notifications(
            &mut state,
            related_source_uri,
            expected_related_diagnostics,
        );
    assert_eq!(
        published_by_uri.get(related_source_uri),
        published_diagnostics_by_scheduled_output(expected_related_outputs.as_slice())
            .get(related_source_uri)
    );
    assert_eq!(
        unrelated_before,
        resolve_source_diagnostics_for_uri(&state, source_uri),
        "skipped unrelated source diagnostics must stay byte-identical to a fresh recompute"
    );
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn style_open_republishes_source_first_dependent_document() {
    let workspace_uri = "file:///tmp/omena-lsp-source-first-republish";
    let style_uri = "file:///tmp/omena-lsp-source-first-republish/src/Widget.module.scss";
    let source_uri = "file:///tmp/omena-lsp-source-first-republish/src/App.tsx";
    let mut state = LspShellState::default();

    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": "source-first-republish",
                    },
                ],
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "import styles from \"./Widget.module.scss\";\nconst view = <section className={styles.root} />;",
                },
            },
        }),
    );

    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 1,
                    "text": ".other { color: blue; }",
                },
            },
        }),
    );
    let published_uris = outputs
        .iter()
        .filter_map(|value| value.pointer("/params/uri").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(
        published_uris.contains(&source_uri),
        "dependent source opened before its style target must be republished: {published_uris:?}",
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        1
    );
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn style_text_edit_skips_source_republish_when_module_interface_is_unchanged() {
    let workspace_uri = "file:///workspace-source-republish-body-only";
    let style_uri = "file:///workspace-source-republish-body-only/src/Widget.module.scss";
    let source_uri = "file:///workspace-source-republish-body-only/src/App.tsx";
    let mut state = LspShellState::default();

    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": "source-republish-body-only",
                    },
                ],
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 1,
                    "text": ".root { color: red; }",
                },
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "import styles from \"./Widget.module.scss\";\nconst view = <section className={styles.root} />;",
                },
            },
        }),
    );

    let source_before = resolve_source_diagnostics_for_uri(&state, source_uri);
    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "version": 2,
                },
                "contentChanges": [
                    {
                        "text": ".root { color: blue; }",
                    },
                ],
            },
        }),
    );
    let published_uris = outputs
        .iter()
        .filter_map(|value| value.pointer("/params/uri").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(
        !published_uris.contains(&source_uri),
        "source diagnostics must not republish when the module interface is unchanged: {published_uris:?}"
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        0
    );
    assert_eq!(
        source_before,
        resolve_source_diagnostics_for_uri(&state, source_uri),
        "skipped source diagnostics must stay byte-identical to a fresh recompute",
    );
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn disk_backed_style_close_and_identical_reopen_skip_source_fanout() -> TestResult {
    let workspace_path = std::env::temp_dir().join(format!(
        "omena-lsp-style-lifecycle-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let src_dir = workspace_path.join("src");
    fs::create_dir_all(src_dir.as_path())?;
    let style_path = src_dir.join("Widget.module.scss");
    let style_text = ".root { color: red; }\n";
    fs::write(style_path.as_path(), style_text)?;
    let style_uri = path_to_file_uri(style_path.as_path());
    let source_uris = (0..5)
        .map(|index| path_to_file_uri(src_dir.join(format!("View{index}.tsx")).as_path()))
        .collect::<Vec<_>>();

    let mut state = LspShellState::default();
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [{
                    "uri": path_to_file_uri(workspace_path.as_path()),
                    "name": "style-lifecycle",
                }],
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 1,
                    "text": style_text,
                },
            },
        }),
    );
    for source_uri in &source_uris {
        let _ = handle_lsp_message_outputs(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {
                    "textDocument": {
                        "uri": source_uri,
                        "languageId": "typescriptreact",
                        "version": 1,
                        "text": "import styles from \"./Widget.module.scss\";\nconst view = <div className={styles.root} />;",
                    },
                },
            }),
        );
    }

    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let close_outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                },
            },
        }),
    );
    let reopen_outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 2,
                    "text": style_text,
                },
            },
        }),
    );

    assert_eq!(
        close_outputs
            .iter()
            .find(|output| output.pointer("/params/uri") == Some(&json!(style_uri)))
            .and_then(|output| output.pointer("/params/diagnostics")),
        Some(&json!([])),
        "closing the document must still clear its diagnostics"
    );
    assert!(
        reopen_outputs
            .iter()
            .any(|output| output.pointer("/params/uri") == Some(&json!(style_uri))),
        "reopening the document must publish its own diagnostics"
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        0,
        "a disk-backed byte-identical close and reopen must not republish source dependents"
    );

    let dirty_text = ".renamed { color: blue; }\n";
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "version": 3,
                },
                "contentChanges": [{
                    "text": dirty_text,
                }],
            },
        }),
    );
    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                },
            },
        }),
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        source_uris.len() as u64,
        "closing a dirty buffer must republish the affected source cone after restoring disk state"
    );

    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 4,
                    "text": dirty_text,
                },
            },
        }),
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        source_uris.len() as u64,
        "reopening with a genuinely changed module interface must republish the affected source cone"
    );

    let _ = fs::remove_dir_all(workspace_path.as_path());
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn style_peer_republish_requires_a_module_interface_change() -> TestResult {
    let workspace_path = std::env::temp_dir().join(format!(
        "omena-lsp-style-peer-interface-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let src_dir = workspace_path.join("src");
    fs::create_dir_all(src_dir.as_path())?;
    let consumer_path = src_dir.join("App.module.scss");
    let partial_path = src_dir.join("_tokens.scss");
    let consumer_text = "@use \"./tokens\";\n.app { color: tokens.$tone; }\n";
    let partial_text = "$tone: red;\n";
    fs::write(consumer_path.as_path(), consumer_text)?;
    fs::write(partial_path.as_path(), partial_text)?;
    let consumer_uri = path_to_file_uri(consumer_path.as_path());
    let partial_uri = path_to_file_uri(partial_path.as_path());

    let mut state = LspShellState::default();
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [{
                    "uri": path_to_file_uri(workspace_path.as_path()),
                    "name": "style-peer-interface",
                }],
            },
        }),
    );
    for (uri, text) in [
        (consumer_uri.as_str(), consumer_text),
        (partial_uri.as_str(), partial_text),
    ] {
        let _ = handle_lsp_message_outputs(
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

    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    crate::diagnostics_scheduler::reset_peer_change_republish_fanout_for_test();
    let body_only_outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {
                    "uri": partial_uri,
                    "version": 2,
                },
                "contentChanges": [{
                    "text": "$tone: blue;\n",
                }],
            },
        }),
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_peer_change_republish_fanout_for_test(),
        0,
        "a body-only edit must have zero style-peer fanout"
    );
    assert!(
        !body_only_outputs
            .iter()
            .any(|output| output.pointer("/params/uri") == Some(&json!(consumer_uri))),
        "a body-only partial edit must not republish importer diagnostics"
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        0,
        "evaluating the shared interface verdict must not create source fanout without sources"
    );

    crate::diagnostics_scheduler::reset_peer_change_republish_fanout_for_test();
    let interface_outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {
                    "uri": partial_uri,
                    "version": 3,
                },
                "contentChanges": [{
                    "text": "$accent: blue;\n",
                }],
            },
        }),
    );
    assert!(
        interface_outputs
            .iter()
            .any(|output| output.pointer("/params/uri") == Some(&json!(consumer_uri))),
        "an interface-affecting partial edit must republish importer diagnostics"
    );
    assert!(
        crate::diagnostics_scheduler::read_peer_change_republish_fanout_for_test() >= 1,
        "an interface-affecting edit must retain conservative style-peer fanout"
    );
    assert!(
        interface_outputs.iter().any(|output| {
            output.pointer("/params/uri") == Some(&json!(consumer_uri))
                && output
                    .pointer("/params/diagnostics")
                    .and_then(Value::as_array)
                    .is_some_and(|diagnostics| {
                        diagnostics.iter().any(|diagnostic| {
                            diagnostic.pointer("/code") == Some(&json!("missingSassSymbol"))
                        })
                    })
        }),
        "removing a referenced Sass variable must refresh the importer with a missing-symbol diagnostic"
    );

    let _ = fs::remove_dir_all(workspace_path.as_path());
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn removing_a_style_document_evicts_its_module_interface_projection() {
    let style_uri = "file:///workspace-style-interface-lifecycle/_tokens.scss";
    let mut state = LspShellState::default();

    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 1,
                    "text": "$tone: red;\n",
                },
            },
        }),
    );
    assert!(
        state
            .style_module_interface_memo
            .borrow()
            .contains_key(style_uri),
        "opening a style document must record the interface projection used by fanout"
    );

    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                },
            },
        }),
    );

    assert!(state.document(style_uri).is_none());
    assert!(
        !state
            .style_module_interface_memo
            .borrow()
            .contains_key(style_uri),
        "a projection must not outlive a document that leaves the server state"
    );
}

#[test]
fn watched_style_change_fails_open_when_dependency_scope_is_unavailable() {
    let workspace_uri = "file:///workspace-source-republish-fail-open";
    let style_uri = "file:///workspace-source-republish-fail-open/src/Widget.module.scss";
    let source_uri = "file:///workspace-source-republish-fail-open/src/Unrelated.tsx";
    let mut state = LspShellState::default();

    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": "source-republish-fail-open",
                    },
                ],
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "const view = <section />;",
                },
            },
        }),
    );

    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeWatchedFiles",
            "params": {
                "changes": [
                    {
                        "uri": style_uri,
                        "type": 2,
                    },
                ],
            },
        }),
    );
    let published_uris = outputs
        .iter()
        .filter_map(|value| value.pointer("/params/uri").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(
        !published_uris.contains(&source_uri),
        "an unchanged source payload must not be redelivered after the fail-open dependency refresh: {published_uris:?}"
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        1
    );
}

#[cfg(all(unix, feature = "salsa-style-diagnostics"))]
#[test]
fn watched_style_change_republishes_source_across_symlinked_path_identity() -> TestResult {
    let fixture_root = std::path::PathBuf::from("/tmp").join(format!(
        "omena-lsp-watched-style-identity-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let real_workspace = fixture_root.join("real-workspace");
    let linked_workspace = fixture_root.join("linked-workspace");
    let real_src = real_workspace.join("src");
    let real_style = real_src.join("Widget.module.scss");
    let linked_style = linked_workspace.join("src/Widget.module.scss");
    let real_source = real_src.join("App.tsx");
    std::fs::create_dir_all(real_src.as_path())?;
    std::fs::write(real_style.as_path(), ".root { color: red; }")?;
    std::fs::write(
        real_source.as_path(),
        "import styles from \"./Widget.module.scss\";\nconst view = <section className={styles.root} />;",
    )?;
    std::os::unix::fs::symlink(real_workspace.as_path(), linked_workspace.as_path())?;

    let watched_style_uri = raw_test_file_uri(linked_style.as_path());
    let canonical_style_uri = raw_test_file_uri(std::fs::canonicalize(linked_style)?.as_path());
    let source_uri = raw_test_file_uri(real_source.as_path());
    assert_ne!(watched_style_uri, canonical_style_uri);
    assert!(file_uri_equivalent(
        watched_style_uri.as_str(),
        canonical_style_uri.as_str()
    ));

    let mut state = LspShellState::default();
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [{
                    "uri": raw_test_file_uri(linked_workspace.as_path()),
                    "name": "watched-style-identity",
                }],
            },
        }),
    );
    for (uri, language_id, text) in [
        (
            canonical_style_uri.as_str(),
            "scss",
            ".root { color: red; }",
        ),
        (
            source_uri.as_str(),
            "typescriptreact",
            "import styles from \"./Widget.module.scss\";\nconst view = <section className={styles.root} />;",
        ),
    ] {
        let _ = handle_lsp_message_outputs(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {
                    "textDocument": {
                        "uri": uri,
                        "languageId": language_id,
                        "version": 1,
                        "text": text,
                    },
                },
            }),
        );
    }

    let index = omena_query::ReverseDependencyIndexV0 {
        rev: std::collections::BTreeMap::from([(
            canonical_style_uri.clone(),
            std::collections::BTreeSet::from([source_uri.clone()]),
        )]),
        edges_by_from: std::collections::BTreeMap::new(),
    };
    let style_id = state
        .document_file_id(canonical_style_uri.as_str())
        .ok_or("style file id")?;
    let source_id = state
        .document_file_id(source_uri.as_str())
        .ok_or("source file id")?;
    *state.reverse_dependency_index_memo.borrow_mut() =
        Some(crate::state::LspReverseDependencyIndexMemo {
            revision: 1,
            summary_hash: "watched-style-identity".to_string(),
            ledger_epoch: 0,
            index,
            file_id_rev: std::collections::BTreeMap::from([(
                style_id,
                std::collections::BTreeSet::from([source_id]),
            )]),
        });

    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeWatchedFiles",
            "params": {
                "changes": [{
                    "uri": watched_style_uri,
                    "type": 2,
                }],
            },
        }),
    );
    let published_uris = outputs
        .iter()
        .filter_map(|value| value.pointer("/params/uri").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(
        !published_uris.contains(&source_uri.as_str()),
        "an alias-resolved refresh must not redeliver an unchanged source payload: {published_uris:?}"
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        1
    );

    std::fs::remove_dir_all(fixture_root.as_path())?;
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn style_text_edit_refreshes_transitive_source_dependents_without_redundant_delivery() {
    let workspace_uri = "file:///workspace-source-republish-transitive";
    let base_uri = "file:///workspace-source-republish-transitive/src/Base.module.scss";
    let mid_uri = "file:///workspace-source-republish-transitive/src/Mid.module.scss";
    let source_uri = "file:///workspace-source-republish-transitive/src/App.tsx";
    let mut state = LspShellState::default();

    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": "source-republish-transitive",
                    },
                ],
            },
        }),
    );
    for (uri, text) in [
        (base_uri, ".base { color: red; }"),
        (
            mid_uri,
            ".mid { composes: base from \"./Base.module.scss\"; color: blue; }",
        ),
    ] {
        let _ = handle_lsp_message_outputs(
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
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                    "languageId": "typescriptreact",
                    "version": 1,
                    "text": "import styles from \"./Mid.module.scss\";\nconst view = <section className={styles.mid} />;",
                },
            },
        }),
    );

    crate::diagnostics_scheduler::reset_source_change_republish_fanout_for_test();
    let outputs = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {
                    "uri": base_uri,
                    "version": 2,
                },
                "contentChanges": [
                    {
                        "text": ".baseRenamed { color: green; }",
                    },
                ],
            },
        }),
    );
    let published_uris = outputs
        .iter()
        .filter_map(|value| value.pointer("/params/uri").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(
        !published_uris.contains(&source_uri),
        "a transitive source dependent with unchanged diagnostics must not be redelivered: {published_uris:?}"
    );
    assert_eq!(
        crate::diagnostics_scheduler::read_source_change_republish_fanout_for_test(),
        1
    );
}

#[cfg(feature = "salsa-style-diagnostics")]
fn published_diagnostics_by_uri(outputs: &[Value]) -> std::collections::BTreeMap<String, Value> {
    outputs
        .iter()
        .filter(|value| value.get("method") == Some(&json!("textDocument/publishDiagnostics")))
        .filter_map(|value| {
            let uri = value.pointer("/params/uri").and_then(Value::as_str)?;
            let diagnostics = value.pointer("/params/diagnostics")?.clone();
            Some((uri.to_string(), diagnostics))
        })
        .collect()
}

#[cfg(feature = "salsa-style-diagnostics")]
fn published_diagnostics_by_scheduled_output(
    outputs: &[crate::ScheduledLspOutput],
) -> std::collections::BTreeMap<String, Value> {
    outputs
        .iter()
        .map(|output| &output.value)
        .filter(|value| value.get("method") == Some(&json!("textDocument/publishDiagnostics")))
        .filter_map(|value| {
            let uri = value.pointer("/params/uri").and_then(Value::as_str)?;
            let diagnostics = value.pointer("/params/diagnostics")?.clone();
            Some((uri.to_string(), diagnostics))
        })
        .collect()
}

// rfcs#61 FIX-1: a watched change to a style file must also republish diagnostics for
// OPEN style documents that (transitively) import it — resolved over disk, so an
// intermediate partial that is neither open nor indexed does not break the importer
// chain. An unrelated open style document must NOT be republished.
#[test]
fn refreshes_open_style_importer_after_watched_transitive_dependency_change() -> TestResult {
    let canonical_temp_dir = fs::canonicalize(std::env::temp_dir())?;
    let workspace_path = canonical_temp_dir.join(format!(
        "omena-lsp-style-peer-refresh-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let consumer_path = workspace_path.join("src/App.module.scss");
    let unrelated_path = workspace_path.join("src/Other.module.scss");
    let mid_path = workspace_path.join("src/partials/_mid.scss");
    let leaf_path = workspace_path.join("src/partials/_leaf.scss");
    fs::create_dir_all(fixture_parent(
        consumer_path.as_path(),
        "consumer fixture path has parent directory",
    )?)?;
    fs::create_dir_all(fixture_parent(
        mid_path.as_path(),
        "partials fixture path has parent directory",
    )?)?;
    let consumer_text = "@use \"./partials/mid\";\n.app { color: red; }\n";
    let unrelated_text = ".other { color: blue; }\n";
    fs::write(consumer_path.as_path(), consumer_text)?;
    fs::write(unrelated_path.as_path(), unrelated_text)?;
    fs::write(mid_path.as_path(), "@use \"./leaf\";\n")?;
    fs::write(leaf_path.as_path(), "$tone: red;\n")?;

    let workspace_uri = path_to_file_uri(workspace_path.as_path());
    let consumer_uri = path_to_file_uri(consumer_path.as_path());
    let unrelated_uri = path_to_file_uri(unrelated_path.as_path());
    let leaf_uri = path_to_file_uri(leaf_path.as_path());

    let mut state = LspShellState::default();
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    { "uri": workspace_uri, "name": "style-peer-refresh" },
                ],
            },
        }),
    );
    for (uri, text) in [
        (consumer_uri.as_str(), consumer_text),
        (unrelated_uri.as_str(), unrelated_text),
    ] {
        let _ = handle_lsp_message_outputs(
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

    let outputs = handle_lsp_message_scheduled_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeWatchedFiles",
            "params": {
                "changes": [
                    { "uri": leaf_uri, "type": 2 },
                ],
            },
        }),
    );
    let published_uris = outputs
        .iter()
        .filter_map(|output| output.value.pointer("/params/uri").and_then(Value::as_str))
        .collect::<Vec<_>>();

    assert!(
        published_uris.contains(&consumer_uri.as_str()),
        "open importer must be republished after its transitive dependency changes: {published_uris:?}"
    );
    assert!(
        !published_uris.contains(&unrelated_uri.as_str()),
        "unrelated open style document must not be republished: {published_uris:?}"
    );

    let _ = fs::remove_dir_all(workspace_path.as_path());
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn deferred_style_arm_serves_verified_disk_cache_hits() -> TestResult {
    let workspace_path = std::env::temp_dir().join(format!(
        "omena-lsp-deferred-tidepool-{}-{}",
        std::process::id(),
        current_time_millis()
    ));
    let src_dir = workspace_path.join("src");
    fs::create_dir_all(src_dir.as_path())?;
    let style_path = src_dir.join("App.module.scss");
    fs::write(style_path.as_path(), ".root { color: red; }\n")?;
    let style_uri = path_to_file_uri(style_path.as_path());
    let mut state = LspShellState::default();
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": path_to_file_uri(workspace_path.as_path()),
                        "name": "deferred-tidepool",
                    },
                ],
            },
        }),
    );
    let _ = handle_lsp_message_outputs(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "scss",
                    "version": 1,
                    "text": ".root { color: red; }\n",
                },
            },
        }),
    );

    // The serial arm computes and stores the shard.
    let serial_diagnostics = crate::resolve_style_diagnostics_for_uri(&state, style_uri.as_str());

    // A FRESH worker host resolving the same corpus must now serve the shard
    // instead of building a selector: a hit returns no reverse-dependency
    // refresh (the race-free witness — a computed resolve on this corpus
    // always produces one), and the payload is byte-identical to the serial
    // arm because it IS the serial arm's stored bytes.
    let (_baseline, dispatch) = crate::prepare_deferred_style_diagnostics_for_uri(
        &state,
        style_uri.as_str(),
        crate::DiagnosticsPipelineTierPlanV0 {
            baseline_evidence: "test-baseline",
            optimizing_evidence: "test-optimizing",
            baseline_feedback_evidence: None,
        },
    )
    .ok_or("an open style document must produce a deferred dispatch")?;
    let mut worker_host = omena_query::OmenaQueryStyleMemoHostV0::new();
    let (notification, reverse_refresh) =
        crate::resolve_deferred_diagnostics_notification_with_reverse_refresh(
            &mut worker_host,
            &dispatch,
        );
    assert!(
        reverse_refresh.is_none(),
        "a verified shard hit must skip the worker selector build"
    );
    assert_eq!(
        notification.pointer("/params/diagnostics"),
        Some(&serial_diagnostics),
        "the served shard must be the serial arm's exact diagnostics"
    );
    let _ = fs::remove_dir_all(workspace_path.as_path());
    Ok(())
}

#[test]
fn bind_reference_to_global_class_discloses_fallthrough_instead_of_missing() {
    let mut state = LspShellState::default();
    let open = |state: &mut LspShellState, uri: &str, language: &str, text: &str| {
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
    };
    // Tier two: a GLOBAL (non-module) stylesheet defines .blind.
    open(
        &mut state,
        "file:///ws-global/src/_globals.scss",
        "scss",
        ".blind { position: absolute; }",
    );
    open(
        &mut state,
        "file:///ws-global/src/App.module.scss",
        "scss",
        ".root { color: red; }",
    );
    open(
        &mut state,
        "file:///ws-global/src/App.tsx",
        "typescriptreact",
        concat!(
            "import styles from \"./App.module.scss\";\n",
            "import classNames from \"classnames/bind\";\n",
            "const cx = classNames.bind(styles);\n",
            "const a = cx(\"blind\");\n",
            "const b = cx(\"tpyo\");\n",
            "const c = styles[\"blind\"];\n",
        ),
    );

    let diagnostics =
        crate::resolve_source_diagnostics_for_uri(&state, "file:///ws-global/src/App.tsx");
    let codes_by_line = diagnostics
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|diagnostic| {
            Some((
                diagnostic.pointer("/range/start/line")?.as_u64()?,
                diagnostic.pointer("/code")?.as_str()?.to_string(),
            ))
        })
        .collect::<Vec<_>>();

    assert!(
        codes_by_line.contains(&(3, "globalClassFallthrough".to_string())),
        "bind reference resolving in the global universe discloses fall-through: {codes_by_line:?}"
    );
    assert!(
        !codes_by_line
            .iter()
            .any(|(line, code)| *line == 3 && code != "globalClassFallthrough"),
        "the fall-through replaces the module-tier miss at that site: {codes_by_line:?}"
    );
    assert!(
        codes_by_line
            .iter()
            .any(|(line, code)| *line == 4 && code.starts_with("missing")),
        "a name missing from BOTH tiers stays a real miss: {codes_by_line:?}"
    );
    assert!(
        codes_by_line
            .iter()
            .any(|(line, code)| *line == 5 && code.starts_with("missing")),
        "property access has no fall-through and stays strict even for global names: {codes_by_line:?}"
    );
}

#[test]
fn escaped_global_class_spelling_joins_source_diagnostics_by_canonical_identity() {
    let mut state = LspShellState::default();
    let open = |state: &mut LspShellState, uri: &str, language: &str, text: &str| {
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
    };

    open(
        &mut state,
        "file:///ws-escaped/src/_globals.scss",
        "scss",
        r".f\6f o { display: block; }",
    );
    open(
        &mut state,
        "file:///ws-escaped/src/App.module.scss",
        "scss",
        ".root { color: red; }",
    );
    open(
        &mut state,
        "file:///ws-escaped/src/App.tsx",
        "typescriptreact",
        concat!(
            "import styles from \"./App.module.scss\";\n",
            "import classNames from \"classnames/bind\";\n",
            "const cx = classNames.bind(styles);\n",
            "const value = cx(\"foo\");\n",
        ),
    );

    let diagnostics =
        crate::resolve_source_diagnostics_for_uri(&state, "file:///ws-escaped/src/App.tsx");
    let codes = diagnostics
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|diagnostic| diagnostic.pointer("/code")?.as_str())
        .collect::<Vec<_>>();

    assert!(
        codes.contains(&"globalClassFallthrough"),
        "escaped authored spelling and decoded source spelling must join: {diagnostics}",
    );
    assert!(
        !codes.iter().any(|code| code.starts_with("missing")),
        "the canonical global hit must replace the missing-selector diagnostic: {diagnostics}",
    );
}
