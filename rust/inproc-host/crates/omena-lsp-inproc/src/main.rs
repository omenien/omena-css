//! Single-binary Rust Omena LSP server with `oxc-project/tsrs` compiled in-process.
//!
//! Eliminates external `tsgo` / `tsc` child processes and stdio IPC by injecting
//! `TsrsInProcessTypeFactOracleV0` directly into `omena_lsp_server::LspShellState`.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
};

#[cfg(test)]
use omena_lsp_server::handle_lsp_message_outputs;
use omena_lsp_server::{
    LspLoopTurnV0, LspQueryDispatchV0, LspShellState, LspWorkspaceIndexCacheStorageV0,
    LspWorkspaceIndexJobV0, LspWorkspaceIndexResultV0, ScheduledLspOutput,
    apply_background_workspace_index_result, collect_background_workspace_index_with_cache_storage,
    complete_dispatched_query_response, dispatched_query_internal_error_response,
    dispatched_query_is_heavy, handle_lsp_message_scheduled_outputs_or_dispatch,
    prepare_background_workspace_index_cache_storage,
    prepare_background_workspace_index_continuation_job, resolve_dispatched_query_response,
    workspace_index_progress_end_output,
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
    if normalized.is_empty()
        || normalized.eq_ignore_ascii_case("tsrs")
        || normalized.eq_ignore_ascii_case("tsrs-inproc")
    {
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

fn write_scheduled_output<W: Write>(
    writer: &Arc<Mutex<W>>,
    output: ScheduledLspOutput,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut guard = writer
        .lock()
        .map_err(|_| io::Error::other("stdout lock poisoned"))?;
    write_lsp_frame(&mut *guard, &output.value)?;
    Ok(())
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

/// Non-blocking multi-lane LSP stdio server loop matching `omena-lsp-server`:
/// - Dedicated stdin reader thread prevents head-of-line blocking behind queries
/// - Separate interactive and heavy (`codeLens`/warmup) worker lanes
/// - Background workspace index worker
/// - Immediate `$/cancelRequest` and `didChange` ingestion on the main loop
pub fn run_multilane_inproc_stdio_server<R: BufRead + Send + 'static, W: Write + Send + 'static>(
    mut reader: R,
    writer: W,
    mut state: LspShellState,
) -> Result<(), Box<dyn std::error::Error>> {
    let writer = Arc::new(Mutex::new(writer));
    let (query_sender, query_receiver) = mpsc::sync_channel::<Box<LspQueryDispatchV0>>(256);
    let (heavy_query_sender, heavy_query_receiver) =
        mpsc::sync_channel::<Box<LspQueryDispatchV0>>(256);
    let (workspace_index_sender, workspace_index_receiver) =
        mpsc::channel::<(LspWorkspaceIndexJobV0, LspWorkspaceIndexCacheStorageV0)>();
    let (workspace_index_result_sender, workspace_index_result_receiver) =
        mpsc::channel::<LspWorkspaceIndexResultV0>();

    let workspace_index_worker: JoinHandle<Result<(), String>> = thread::spawn(move || {
        while let Ok((job, cache_storage)) = workspace_index_receiver.recv() {
            let result = collect_background_workspace_index_with_cache_storage(job, cache_storage);
            if workspace_index_result_sender.send(result).is_err() {
                break;
            }
        }
        Ok(())
    });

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
    let mut workspace_index_in_flight = 0usize;

    loop {
        while let Ok(result) = workspace_index_result_receiver.try_recv() {
            let progress_end = workspace_index_progress_end_output(&result);
            let continuation_file_uris = result.pending_file_uris.clone();
            let is_exhausted = result.exhausted;
            let applied = apply_background_workspace_index_result(&mut state, result);
            workspace_index_in_flight = workspace_index_in_flight.saturating_sub(1);
            if let Some(end_output) = progress_end {
                write_scheduled_output(&writer, end_output)?;
            }
            if applied && is_exhausted && !continuation_file_uris.is_empty() && !state.should_exit {
                let next_job = prepare_background_workspace_index_continuation_job(
                    &mut state,
                    continuation_file_uris,
                );
                let _ = workspace_index_sender.send((
                    next_job,
                    prepare_background_workspace_index_cache_storage(&state),
                ));
                workspace_index_in_flight = workspace_index_in_flight.saturating_add(1);
            }
        }

        let next_message = if workspace_index_in_flight > 0 {
            match input_receiver.recv_timeout(Duration::from_millis(10)) {
                Ok(item) => item,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => Ok(None),
            }
        } else {
            match input_receiver.recv() {
                Ok(item) => item,
                Err(_) => Ok(None),
            }
        };

        let message = match next_message {
            Ok(Some(msg)) => msg,
            Ok(None) => break,
            Err(err) => return Err(io::Error::other(err).into()),
        };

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
                for output in outputs {
                    write_scheduled_output(&writer, output)?;
                }
            }
            LspLoopTurnV0::OutputsAndDeferredDiagnostics {
                outputs,
                deferred_diagnostics: _,
                workspace_index_jobs,
            } => {
                for output in outputs {
                    write_scheduled_output(&writer, output)?;
                }
                for job in workspace_index_jobs {
                    workspace_index_sender
                        .send((
                            job,
                            prepare_background_workspace_index_cache_storage(&state),
                        ))
                        .map_err(|_| "workspace index worker exited before shutdown")?;
                    workspace_index_in_flight = workspace_index_in_flight.saturating_add(1);
                }
            }
        }
        if state.should_exit {
            break;
        }
    }

    drop(query_sender);
    drop(heavy_query_sender);
    drop(workspace_index_sender);
    let _ = query_worker.join();
    let _ = heavy_query_worker.join();
    let _ = workspace_index_worker.join();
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
        let workspace_tsc_state = build_inproc_lsp_state_for_backend(Some("tsc-workspace"));
        let workspace_tsgo_state = build_inproc_lsp_state_for_backend(Some("tsgo-workspace"));
        let disabled_state = build_inproc_lsp_state_for_backend(Some("disabled"));

        assert!(format!("{default_state:?}").contains("LspCustomTypeFactOracleHandle"));
        assert!(format!("{tsrs_state:?}").contains("LspCustomTypeFactOracleHandle"));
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
}
