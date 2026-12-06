//! Single-binary Rust Omena LSP server with `oxc-project/tsrs` compiled in-process.
//!
//! Eliminates external `tsgo` / `tsc` child processes and stdio IPC by injecting
//! `TsrsInProcessTypeFactOracleV0` directly into `omena_lsp_server::LspShellState`.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
};

use omena_lsp_server::{
    LspLoopTurnV0, LspQueryDispatchV0, LspShellState, complete_dispatched_query_response,
    dispatched_query_internal_error_response, dispatched_query_is_heavy,
    handle_lsp_message_outputs, handle_lsp_message_scheduled_outputs_or_dispatch,
    resolve_dispatched_query_response,
};
use omena_tsgo_client::{
    SourceTypeFactOracleV0, TsgoNeverCancelledTokenV0, TsgoSpanTypeFactRequestV0,
    TsgoSpanTypeFactTargetV0, TsgoTypeFactRequestV0, TsgoTypeFactTargetV0,
    TypeFactDocumentOverlayV0,
};
use omena_tsrs_inproc::TsrsInProcessTypeFactOracleV0;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub fn build_inproc_lsp_state() -> LspShellState {
    build_inproc_lsp_state_for_backend(std::env::var("OMENA_TYPE_FACT_BACKEND").ok().as_deref())
}

pub fn build_inproc_lsp_state_for_backend(backend: Option<&str>) -> LspShellState {
    let mut state = LspShellState::default();
    let normalized = backend.map(str::trim).unwrap_or("tsrs");
    let explicit_external_tsgo = std::env::var("OMENA_TSGO_PATH")
        .ok()
        .is_some_and(|value| !value.trim().is_empty())
        || std::env::var("OMENA_TSGO_RESOLUTION").ok().as_deref() == Some("workspace");
    let use_inproc_tsrs = normalized.is_empty()
        || normalized.eq_ignore_ascii_case("tsrs")
        || normalized.eq_ignore_ascii_case("tsrs-inproc")
        || (normalized.eq_ignore_ascii_case("tsgo") && !explicit_external_tsgo);
    if use_inproc_tsrs {
        let oracle = Arc::new(Mutex::new(TsrsInProcessTypeFactOracleV0::new()));
        state.set_custom_type_fact_oracle(oracle);
    }
    state
}

fn read_lsp_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            content_length = value.trim().parse::<usize>().ok();
        }
    }
    let Some(length) = content_length else {
        return Ok(None);
    };
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let message: Value = serde_json::from_slice(&body)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    Ok(Some(message))
}

fn write_lsp_frame<W: Write>(writer: &mut W, payload: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(payload)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CliCollectTypeFactsInputV0 {
    workspace_root: String,
    config_path: String,
    #[serde(default)]
    targets: Vec<CliPositionTargetV0>,
    #[serde(default)]
    span_targets: Vec<CliSpanTargetV0>,
    #[serde(default)]
    overlays: Vec<TypeFactDocumentOverlayV0>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CliPositionTargetV0 {
    file_path: String,
    expression_id: String,
    position: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CliSpanTargetV0 {
    file_path: String,
    expression_id: String,
    start_position: u32,
    end_position: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CliCollectTypeFactsOutputV0 {
    provider_id: &'static str,
    engine_fingerprint: String,
    type_fact_entries: Vec<omena_tsgo_client::TsgoTypeFactResultEntryV0>,
    span_type_fact_entries: Vec<omena_tsgo_client::TsgoSpanTypeFactResultEntryV0>,
}

fn run_collect_type_facts_cli() -> Result<(), Box<dyn std::error::Error>> {
    let mut raw = String::new();
    io::stdin().read_to_string(&mut raw)?;
    let input: CliCollectTypeFactsInputV0 = serde_json::from_str(raw.as_str())?;
    let mut oracle = TsrsInProcessTypeFactOracleV0::new();
    if !input.overlays.is_empty() {
        oracle.sync_overlay_documents(1, input.overlays.as_slice());
    }
    let request = TsgoTypeFactRequestV0 {
        workspace_root: input.workspace_root.clone(),
        config_path: input.config_path.clone(),
        targets: input
            .targets
            .into_iter()
            .map(|target| TsgoTypeFactTargetV0 {
                file_path: target.file_path,
                expression_id: target.expression_id,
                position: target.position,
            })
            .collect(),
    };
    let span_request = TsgoSpanTypeFactRequestV0::new(
        input.workspace_root,
        input.config_path,
        input
            .span_targets
            .into_iter()
            .map(|target| {
                TsgoSpanTypeFactTargetV0::new(
                    target.file_path,
                    target.expression_id,
                    target.start_position,
                    target.end_position,
                )
            })
            .collect(),
    );
    let collected = oracle
        .collect_type_facts_batch(&request, &span_request, &TsgoNeverCancelledTokenV0)
        .map_err(|err| format!("tsrs in-process type-fact collection failed: {err:?}"))?;
    let output = CliCollectTypeFactsOutputV0 {
        provider_id: oracle.provider_id(),
        engine_fingerprint: oracle.engine_fingerprint().to_string(),
        type_fact_entries: collected.type_fact_entries,
        span_type_fact_entries: collected.span_type_fact_entries,
    };
    serde_json::to_writer(io::stdout().lock(), &output)?;
    println!();
    Ok(())
}

fn is_dispatchable_query_request(message: &Value) -> bool {
    if message.get("id").is_none() {
        return false;
    }
    matches!(
        message.get("method").and_then(Value::as_str),
        Some(
            "textDocument/hover"
                | "textDocument/definition"
                | "textDocument/references"
                | "textDocument/prepareRename"
                | "textDocument/documentColor"
                | "textDocument/documentLink"
                | "workspace/symbol"
                | "textDocument/codeLens"
        )
    )
}

fn spawn_inproc_query_worker<W: Write + Send + 'static>(
    writer: Arc<Mutex<W>>,
    receiver: mpsc::Receiver<Box<LspQueryDispatchV0>>,
) -> JoinHandle<Result<(), String>> {
    thread::spawn(move || {
        while let Ok(dispatch) = receiver.recv() {
            let computed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                resolve_dispatched_query_response(&dispatch)
            }))
            .unwrap_or_else(|_| dispatched_query_internal_error_response(&dispatch));
            let Some(response) = complete_dispatched_query_response(&dispatch, computed) else {
                continue;
            };
            let mut guard = writer
                .lock()
                .map_err(|_| "stdout lock poisoned".to_string())?;
            write_lsp_frame(&mut *guard, &response).map_err(|err| err.to_string())?;
        }
        Ok(())
    })
}

/// Non-blocking multi-lane LSP stdio server loop:
/// - Dedicated stdin reader thread prevents head-of-line blocking behind queries
/// - Separate interactive and heavy (`codeLens`) worker lanes for read-only queries
/// - Immediate `$/cancelRequest` and `didChange` ingestion on the main loop
/// - Single-wave full optimizing diagnostics on document open/edit/watch events
pub fn run_multilane_inproc_stdio_server<R: BufRead + Send + 'static, W: Write + Send + 'static>(
    mut reader: R,
    writer: W,
    mut state: LspShellState,
) -> Result<(), Box<dyn std::error::Error>> {
    let writer = Arc::new(Mutex::new(writer));
    let (query_sender, query_receiver) = mpsc::sync_channel::<Box<LspQueryDispatchV0>>(256);
    let (heavy_query_sender, heavy_query_receiver) =
        mpsc::sync_channel::<Box<LspQueryDispatchV0>>(256);

    let (input_sender, input_receiver) = mpsc::channel::<Result<Option<Value>, String>>();
    let _input_reader = thread::spawn(move || {
        loop {
            match read_lsp_frame(&mut reader) {
                Ok(Some(message)) => {
                    if input_sender.send(Ok(Some(message))).is_err() {
                        break;
                    }
                }
                Ok(None) => {
                    let _ = input_sender.send(Ok(None));
                    break;
                }
                Err(error) => {
                    let _ = input_sender.send(Err(error.to_string()));
                    break;
                }
            }
        }
    });

    let query_worker = spawn_inproc_query_worker(Arc::clone(&writer), query_receiver);
    let heavy_query_worker = spawn_inproc_query_worker(Arc::clone(&writer), heavy_query_receiver);

    while let Ok(next_message) = input_receiver.recv() {
        let message = match next_message {
            Ok(Some(msg)) => msg,
            Ok(None) => break,
            Err(err) => return Err(io::Error::other(err).into()),
        };

        if is_dispatchable_query_request(&message) {
            match handle_lsp_message_scheduled_outputs_or_dispatch(&mut state, message) {
                LspLoopTurnV0::DispatchQuery(dispatch) => {
                    if dispatched_query_is_heavy(&dispatch) {
                        heavy_query_sender
                            .send(dispatch)
                            .map_err(|_| "heavy query worker exited before shutdown")?;
                    } else {
                        query_sender
                            .send(dispatch)
                            .map_err(|_| "query worker exited before shutdown")?;
                    }
                }
                LspLoopTurnV0::Outputs(outputs) => {
                    let mut guard = writer
                        .lock()
                        .map_err(|_| io::Error::other("stdout lock poisoned"))?;
                    for output in outputs {
                        write_lsp_frame(&mut *guard, &output.value)?;
                    }
                }
                LspLoopTurnV0::OutputsAndDeferredDiagnostics { outputs, .. } => {
                    let mut guard = writer
                        .lock()
                        .map_err(|_| io::Error::other("stdout lock poisoned"))?;
                    for output in outputs {
                        write_lsp_frame(&mut *guard, &output.value)?;
                    }
                }
            }
        } else {
            let outputs = handle_lsp_message_outputs(&mut state, message);
            if !outputs.is_empty() {
                let mut guard = writer
                    .lock()
                    .map_err(|_| io::Error::other("stdout lock poisoned"))?;
                for output in outputs {
                    write_lsp_frame(&mut *guard, &output)?;
                }
            }
        }

        if state.should_exit {
            break;
        }
    }

    drop(query_sender);
    drop(heavy_query_sender);
    let _ = query_worker.join();
    let _ = heavy_query_worker.join();
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|arg| arg == "--collect-type-facts-json") {
        return run_collect_type_facts_cli();
    }
    let state = build_inproc_lsp_state();
    run_multilane_inproc_stdio_server(BufReader::new(io::stdin()), io::stdout(), state)
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file_uri(path: &std::path::Path) -> String {
        let normalized = path.to_string_lossy().replace('\\', "/");
        if normalized.starts_with('/') {
            format!("file://{normalized}")
        } else {
            format!("file:///{normalized}")
        }
    }

    #[test]
    fn lsp_server_resolves_css_module_union_diagnostics_in_process_via_tsrs()
    -> Result<(), Box<dyn std::error::Error>> {
        let workspace_root =
            std::env::temp_dir().join(format!("omena-lsp-inproc-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&workspace_root);
        std::fs::create_dir_all(workspace_root.join("src"))?;
        let workspace_root = std::fs::canonicalize(&workspace_root)?;
        std::fs::write(
            workspace_root.join("tsconfig.json"),
            r#"{"compilerOptions":{"strict":true,"jsx":"preserve","noEmit":true},"include":["src/**/*"]}"#,
        )?;
        let style_path = workspace_root.join("src/Button.module.css");
        let source_path = workspace_root.join("src/Button.tsx");
        let css_text = ".primary { color: red; }\n.tone-light { opacity: 0.5; }\n";
        let tsx_text = concat!(
            "import bind from 'classnames/bind';\n",
            "import styles from './Button.module.css';\n",
            "const cx = bind.bind(styles);\n",
            "type Variant = 'primary' | 'missing';\n",
            "declare function pickTone(): 'light' | 'ghost';\n",
            "export function Btn({ variant }: { variant: Variant }) {\n",
            "  return <button className={cx(variant, `tone-${pickTone()}`)} />;\n",
            "}\n",
        );
        std::fs::write(&style_path, css_text)?;
        std::fs::write(&source_path, tsx_text)?;

        let mut state = build_inproc_lsp_state();
        let workspace_uri = file_uri(&workspace_root);
        let style_uri = file_uri(&style_path);
        let source_uri = file_uri(&source_path);

        let _ = handle_lsp_message_outputs(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "rootUri": workspace_uri,
                    "workspaceFolders": [{ "uri": workspace_uri, "name": "e2e" }],
                    "capabilities": {}
                }
            }),
        );
        let _ = handle_lsp_message_outputs(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "method": "initialized",
                "params": {}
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
                        "languageId": "css",
                        "version": 1,
                        "text": css_text
                    }
                }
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
                        "text": tsx_text
                    }
                }
            }),
        );

        let primary_refs = handle_lsp_message_outputs(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "textDocument/references",
                "params": {
                    "textDocument": { "uri": style_uri },
                    "position": { "line": 0, "character": 3 },
                    "context": { "includeDeclaration": false }
                }
            }),
        );
        let tone_light_refs = handle_lsp_message_outputs(
            &mut state,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "textDocument/references",
                "params": {
                    "textDocument": { "uri": style_uri },
                    "position": { "line": 1, "character": 3 },
                    "context": { "includeDeclaration": false }
                }
            }),
        );
        let primary_refs_json = serde_json::to_string(&primary_refs)?;
        let tone_light_refs_json = serde_json::to_string(&tone_light_refs)?;
        assert!(
            primary_refs_json.contains("Button.tsx"),
            "in-process tsrs oracle must resolve TypeScript union 'primary' back to Button.tsx: {primary_refs_json}"
        );
        assert!(
            tone_light_refs_json.contains("Button.tsx"),
            "in-process tsrs oracle must decode TS 7.1 binary AST template literal 'tone-light' back to Button.tsx: {tone_light_refs_json}"
        );

        let _ = std::fs::remove_dir_all(&workspace_root);
        Ok(())
    }

    #[test]
    fn backend_routing_selects_inproc_tsrs_by_default_and_honors_workspace_opt_out() {
        let default_state = build_inproc_lsp_state_for_backend(None);
        let tsrs_state = build_inproc_lsp_state_for_backend(Some("tsrs"));
        let tsgo_inproc_state = build_inproc_lsp_state_for_backend(Some("tsgo"));
        let workspace_tsc_state = build_inproc_lsp_state_for_backend(Some("tsc-workspace"));
        let workspace_tsgo_state = build_inproc_lsp_state_for_backend(Some("tsgo-workspace"));
        let disabled_state = build_inproc_lsp_state_for_backend(Some("disabled"));

        assert!(format!("{default_state:?}").contains("LspCustomTypeFactOracleHandle"));
        assert!(format!("{tsrs_state:?}").contains("LspCustomTypeFactOracleHandle"));
        assert!(format!("{tsgo_inproc_state:?}").contains("LspCustomTypeFactOracleHandle"));
        assert!(!format!("{workspace_tsc_state:?}").contains("LspCustomTypeFactOracleHandle"));
        assert!(!format!("{workspace_tsgo_state:?}").contains("LspCustomTypeFactOracleHandle"));
        assert!(!format!("{disabled_state:?}").contains("LspCustomTypeFactOracleHandle"));
    }

    #[test]
    fn multilane_inproc_server_dispatches_queries_and_cancellation_non_blocking()
    -> Result<(), Box<dyn std::error::Error>> {
        fn encode_frame(payload: &Value) -> Vec<u8> {
            let body = serde_json::to_vec(payload).unwrap_or_default();
            let mut framed = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
            framed.extend_from_slice(&body);
            framed
        }

        let mut input = Vec::new();
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "rootUri": null, "capabilities": {} }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        })));
        let style_uri = "file:///virtual/multilane/Button.module.css";
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "css",
                    "version": 1,
                    "text": ".primary { color: red; }\n"
                }
            }
        })));
        // Heavy codeLens + immediate cancel + interactive hover + shutdown/exit.
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/codeLens",
            "params": { "textDocument": { "uri": style_uri } }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "method": "$/cancelRequest",
            "params": { "id": 2 }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": style_uri },
                "position": { "line": 0, "character": 3 }
            }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "shutdown",
            "params": null
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "method": "exit",
            "params": null
        })));

        let output_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        struct SharedVecWriter(Arc<Mutex<Vec<u8>>>);
        impl Write for SharedVecWriter {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                if let Ok(mut guard) = self.0.lock() {
                    guard.extend_from_slice(buf);
                }
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let state = build_inproc_lsp_state();
        run_multilane_inproc_stdio_server(
            BufReader::new(io::Cursor::new(input)),
            SharedVecWriter(Arc::clone(&output_buf)),
            state,
        )?;

        let bytes = output_buf.lock().map_err(|_| "lock poisoned")?.clone();
        let mut cursor = BufReader::new(io::Cursor::new(bytes));
        let mut response_ids = Vec::new();
        while let Some(frame) = read_lsp_frame(&mut cursor)? {
            if let Some(id) = frame.get("id").and_then(Value::as_i64) {
                response_ids.push(id);
            }
        }
        assert!(
            response_ids.contains(&1),
            "expected initialize response: {response_ids:?}"
        );
        assert!(
            response_ids.contains(&3),
            "expected interactive hover response: {response_ids:?}"
        );
        assert!(
            response_ids.contains(&4),
            "expected shutdown response: {response_ids:?}"
        );
        Ok(())
    }

    #[test]
    fn multilane_dispatches_references_and_honors_cancel_request_with_32800()
    -> Result<(), Box<dyn std::error::Error>> {
        let encode_frame = |payload: &Value| -> Vec<u8> {
            let body = payload.to_string();
            format!("Content-Length: {}\r\n\r\n{}", body.len(), body).into_bytes()
        };
        let mut input = Vec::new();
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "capabilities": {} }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        })));
        let style_uri = "file:///virtual/multilane-cancel/Button.module.css";
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": style_uri,
                    "languageId": "css",
                    "version": 1,
                    "text": ".primary { color: red; }\n"
                }
            }
        })));
        // Pre-cancel request id 10 before sending `textDocument/references` to
        // deterministically verify `-32800 RequestCancelled` on the heavy lane,
        // followed by a live `textDocument/prepareRename` (id 11) and `hover` (id 12).
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "method": "$/cancelRequest",
            "params": { "id": 10 }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "textDocument/references",
            "params": {
                "textDocument": { "uri": style_uri },
                "position": { "line": 0, "character": 3 },
                "context": { "includeDeclaration": true }
            }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "textDocument/prepareRename",
            "params": {
                "textDocument": { "uri": style_uri },
                "position": { "line": 0, "character": 3 }
            }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": style_uri },
                "position": { "line": 0, "character": 3 }
            }
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "shutdown",
            "params": null
        })));
        input.extend(encode_frame(&json!({
            "jsonrpc": "2.0",
            "method": "exit",
            "params": null
        })));

        let output_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
        struct SharedVecWriter(Arc<Mutex<Vec<u8>>>);
        impl Write for SharedVecWriter {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                if let Ok(mut guard) = self.0.lock() {
                    guard.extend_from_slice(buf);
                }
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let state = build_inproc_lsp_state();
        run_multilane_inproc_stdio_server(
            BufReader::new(io::Cursor::new(input)),
            SharedVecWriter(Arc::clone(&output_buf)),
            state,
        )?;

        let bytes = output_buf.lock().map_err(|_| "lock poisoned")?.clone();
        let mut cursor = BufReader::new(io::Cursor::new(bytes));
        let mut responses_by_id = std::collections::BTreeMap::<i64, Value>::new();
        while let Some(frame) = read_lsp_frame(&mut cursor)? {
            if let Some(id) = frame.get("id").and_then(Value::as_i64) {
                responses_by_id.insert(id, frame);
            }
        }
        let cancelled = responses_by_id
            .get(&10)
            .ok_or("missing cancelled response 10")?;
        assert_eq!(
            cancelled.pointer("/error/code").and_then(Value::as_i64),
            Some(-32800),
            "expected RequestCancelled (-32800), got {cancelled}"
        );
        let prep = responses_by_id
            .get(&11)
            .ok_or("missing prepareRename response 11")?;
        assert_eq!(
            prep.pointer("/result/placeholder").and_then(Value::as_str),
            Some("primary")
        );
        assert!(
            responses_by_id.contains_key(&12),
            "missing hover response 12"
        );
        assert!(
            responses_by_id.contains_key(&13),
            "missing shutdown response 13"
        );
        Ok(())
    }
}
