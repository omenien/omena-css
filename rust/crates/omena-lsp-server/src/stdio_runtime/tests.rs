use super::*;
use std::io;

/// Regression pin for the pump completion gate: a streaming wave
/// trickles items across loop turns, so a momentarily-empty apply queue
/// BEFORE the final chunk must NOT complete the tide — completing early
/// clears the lane's in-flight state and turns every subsequent window
/// reopen into a no-op (no disown, no abort, no demand carry-over).
#[cfg(all(
    feature = "parallel-style-diagnostics",
    feature = "salsa-style-diagnostics"
))]
#[test]
fn pump_completes_only_after_the_final_chunk() -> Result<(), String> {
    let mut state = LspShellState::default();
    crate::enable_deferred_external_sif_refresh(&mut state);
    crate::handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace/src/Pump.module.scss",
                    "languageId": "scss",
                    "version": 1,
                    "text": ".pump { color: red; }",
                },
            },
        }),
    );
    crate::handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace/src/Other.module.scss",
                    "languageId": "scss",
                    "version": 1,
                    "text": ".other { color: blue; }",
                },
            },
        }),
    );
    let sif_job = prepare_deferred_external_sif_refresh_job(&mut state)
        .ok_or("startup SIF demand must flush")?;
    let sif_result = crate::collect_deferred_external_sif_refresh(sif_job);
    apply_deferred_external_sif_refresh_result(&mut state, sif_result);
    // A diagnostics-settings change deposits a workspace republish.
    crate::handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeConfiguration",
            "params": {
                "settings": {
                    "omena": {
                        "diagnostics": { "severity": "hint" },
                    },
                },
            },
        }),
    );
    let job = prepare_tide_workspace_republish_job(&mut state, true)
        .ok_or("republish demand must flush")?;
    let generation = job.generation;
    assert!(state.tide_republish_lane_in_flight());

    let (result_sender, result_receiver) = mpsc::sync_channel::<TideWorkspaceRepublishResultV0>(8);
    let writer = Arc::new(Mutex::new(SharedBufferWriter::default()));
    let coalescer = Arc::new(Mutex::new(ScheduledOutputCoalescer::default()));
    let mut delayed_outputs: Vec<JoinHandle<Result<(), String>>> = Vec::new();
    let (diagnostics_sender, _diagnostics_receiver) =
        mpsc::sync_channel::<DeferredDiagnosticsWorkV0>(8);
    let mut in_flight = 1usize;
    let mut pending: Option<PendingTideRepublishApplyV0> = None;

    // A mid-stream chunk with a drained queue must NOT complete the tide.
    result_sender
        .send(TideWorkspaceRepublishResultV0 {
            generation,
            items: Vec::new(),
            uncovered_uris: Vec::new(),
            final_chunk: false,
        })
        .map_err(|error| error.to_string())?;
    drain_and_pump_tide_republish(
        &mut state,
        &result_receiver,
        &mut in_flight,
        &mut pending,
        TideRepublishPumpIo {
            writer: &writer,
            coalescer: &coalescer,
            delayed_outputs: &mut delayed_outputs,
            diagnostics_sender: &diagnostics_sender,
        },
    )
    .map_err(|error| error.to_string())?;
    assert!(
        state.tide_republish_lane_in_flight(),
        "an empty apply queue before the final chunk must not complete the tide"
    );

    // The final chunk drains the stream and completes the tide.
    result_sender
        .send(TideWorkspaceRepublishResultV0 {
            generation,
            items: Vec::new(),
            uncovered_uris: Vec::new(),
            final_chunk: true,
        })
        .map_err(|error| error.to_string())?;
    drain_and_pump_tide_republish(
        &mut state,
        &result_receiver,
        &mut in_flight,
        &mut pending,
        TideRepublishPumpIo {
            writer: &writer,
            coalescer: &coalescer,
            delayed_outputs: &mut delayed_outputs,
            diagnostics_sender: &diagnostics_sender,
        },
    )
    .map_err(|error| error.to_string())?;
    assert!(
        !state.tide_republish_lane_in_flight(),
        "the final chunk with a drained queue completes the tide"
    );
    assert_eq!(in_flight, 0);
    Ok(())
}
use crate::prepare_background_workspace_index_job;
#[cfg(feature = "salsa-style-diagnostics")]
use omena_query::OmenaQueryExternalSifInputV0;
#[cfg(feature = "salsa-style-diagnostics")]
use omena_sif::{
    OmenaSifExportsV1, OmenaSifGeneratorV1, OmenaSifSourceSyntaxV1, OmenaSifSourceV1, OmenaSifV1,
};
use serde_json::{Value, json};

const APP_STYLE_URI: &str = "file:///workspace-a/src/App.module.scss";
const DYNAMIC_SOURCE_URI: &str = "file:///workspace-a/src/Dynamic.tsx";
const THEME_STYLE_URI: &str = "file:///workspace-a/src/_theme.scss";
/// Distinct, non-substring color keywords: one per didChange generation so a
/// hover response pins exactly which corpus generation it was computed from.
const GENERATION_COLORS: [&str; 7] = [
    "blue",
    "tomato",
    "orchid",
    "salmon",
    "sienna",
    "peachpuff",
    "honeydew",
];

#[derive(Clone, Default)]
struct SharedBufferWriter(Arc<Mutex<Vec<u8>>>);

impl Write for SharedBufferWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("shared writer poisoned"))?
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn frame(message: &Value) -> Result<Vec<u8>, String> {
    let body = serde_json::to_vec(message).map_err(|error| error.to_string())?;
    let mut framed = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    framed.extend_from_slice(&body);
    Ok(framed)
}

fn parse_lsp_frames(bytes: &[u8]) -> Result<Vec<Value>, String> {
    const HEADER_SEPARATOR: &[u8] = b"\r\n\r\n";
    let mut messages = Vec::new();
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        let header_end = bytes[cursor..]
            .windows(HEADER_SEPARATOR.len())
            .position(|window| window == HEADER_SEPARATOR)
            .ok_or_else(|| "missing LSP header separator".to_string())?
            + cursor;
        let headers =
            std::str::from_utf8(&bytes[cursor..header_end]).map_err(|error| error.to_string())?;
        let length = headers
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length:"))
            .ok_or_else(|| "missing Content-Length header".to_string())?
            .trim()
            .parse::<usize>()
            .map_err(|error| error.to_string())?;
        let body_start = header_end + HEADER_SEPARATOR.len();
        let body = bytes
            .get(body_start..body_start + length)
            .ok_or_else(|| "truncated LSP frame body".to_string())?;
        messages.push(serde_json::from_slice(body).map_err(|error| error.to_string())?);
        cursor = body_start + length;
    }
    Ok(messages)
}

fn publish_diagnostics_for_uri<'a>(messages: &'a [Value], uri: &str) -> Vec<&'a Value> {
    messages
        .iter()
        .filter(|message| {
            message.get("method") == Some(&json!("textDocument/publishDiagnostics"))
                && message.pointer("/params/uri").and_then(Value::as_str) == Some(uri)
        })
        .collect()
}

fn diagnostic_codes(message: &Value) -> Vec<&str> {
    message
        .pointer("/params/diagnostics")
        .and_then(Value::as_array)
        .map(|diagnostics| {
            diagnostics
                .iter()
                .filter_map(|diagnostic| diagnostic.get("code").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default()
}

fn app_style_open_message(version: u64, text: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": APP_STYLE_URI,
                "languageId": "scss",
                "version": version,
                "text": text,
            },
        },
    })
}

fn app_style_change_message(version: u64, text: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": {
                "uri": APP_STYLE_URI,
                "version": version,
            },
            "contentChanges": [
                {
                    "text": text,
                },
            ],
        },
    })
}

fn text_document_open_message(uri: &str, language_id: &str, version: u64, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": uri,
                "languageId": language_id,
                "version": version,
                "text": text,
            },
        },
    })
}

fn text_document_change_message(uri: &str, version: u64, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": {
                "uri": uri,
                "version": version,
            },
            "contentChanges": [
                {
                    "text": text,
                },
            ],
        },
    })
}

fn initialize_workspace_message(workspace_uri: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "workspaceFolders": [
                {
                    "uri": workspace_uri,
                    "name": "workspace",
                },
            ],
        },
    })
}

fn initialize_workspace_a_message() -> Value {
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
    })
}

fn synchronous_app_style_publishes(text: &str) -> Vec<Value> {
    synchronous_app_style_publish_sequence(&[text.to_string()])
        .into_iter()
        .next()
        .unwrap_or_default()
}

fn synchronous_app_style_publish_sequence(texts: &[String]) -> Vec<Vec<Value>> {
    let mut state = LspShellState::default();
    let _ = crate::handle_lsp_message_outputs(&mut state, initialize_workspace_a_message());
    texts
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let message = if index == 0 {
                app_style_open_message(1, text.clone())
            } else {
                app_style_change_message(index as u64 + 1, text.clone())
            };
            crate::handle_lsp_message_outputs(&mut state, message)
                .into_iter()
                .filter(|message| {
                    message.get("method") == Some(&json!("textDocument/publishDiagnostics"))
                        && message.pointer("/params/uri").and_then(Value::as_str)
                            == Some(APP_STYLE_URI)
                })
                .collect()
        })
        .collect()
}

struct FanoutDiagnosticsFixture {
    workspace_root: std::path::PathBuf,
    workspace_uri: String,
    source_uri: String,
    peer_uri: String,
    theme_uri: String,
    source_text: String,
    peer_text: String,
    theme_initial_text: String,
    theme_changed_text: String,
}

impl FanoutDiagnosticsFixture {
    fn new(label: &str) -> Result<Self, String> {
        let requested_workspace_root =
            std::env::temp_dir().join(format!("omena-lsp-deferral-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(requested_workspace_root.as_path());
        let src_dir = requested_workspace_root.join("src");
        std::fs::create_dir_all(src_dir.as_path()).map_err(|error| error.to_string())?;
        let workspace_root = std::fs::canonicalize(requested_workspace_root.as_path())
            .map_err(|error| error.to_string())?;
        let src_dir = workspace_root.join("src");
        let theme_path = src_dir.join("_theme.scss");
        let peer_path = src_dir.join("Importer.module.scss");
        let source_path = src_dir.join("App.tsx");
        let theme_initial_text = "$tone: red;\n.shared { color: red; }".to_string();
        let theme_changed_text =
            "$tone-renamed: green;\n.sharedRenamed { color: green; }".to_string();
        let peer_text = concat!(
            "@use \"./theme\" as theme;\n",
            ".peer { composes: shared from \"./_theme.scss\"; ",
            "width: var(--missing); color: theme.$tone; ",
            "border-color: red; border-color: blue; }",
        )
        .to_string();
        let source_text = concat!(
            "import styles from \"./_theme.scss\";\n",
            "const view = <div className={styles.shared} />;",
        )
        .to_string();
        std::fs::write(theme_path.as_path(), theme_initial_text.as_str())
            .map_err(|error| error.to_string())?;
        std::fs::write(peer_path.as_path(), peer_text.as_str())
            .map_err(|error| error.to_string())?;
        std::fs::write(source_path.as_path(), source_text.as_str())
            .map_err(|error| error.to_string())?;
        Ok(Self {
            workspace_uri: format!("file://{}", workspace_root.display()),
            source_uri: format!("file://{}", source_path.display()),
            peer_uri: format!("file://{}", peer_path.display()),
            theme_uri: format!("file://{}", theme_path.display()),
            workspace_root,
            source_text,
            peer_text,
            theme_initial_text,
            theme_changed_text,
        })
    }

    fn setup_messages(&self) -> Vec<Value> {
        vec![
            initialize_workspace_message(self.workspace_uri.as_str()),
            text_document_open_message(
                self.theme_uri.as_str(),
                "scss",
                1,
                self.theme_initial_text.as_str(),
            ),
            text_document_open_message(self.peer_uri.as_str(), "scss", 1, self.peer_text.as_str()),
            text_document_open_message(
                self.source_uri.as_str(),
                "typescriptreact",
                1,
                self.source_text.as_str(),
            ),
        ]
    }

    fn changed_theme_message(&self) -> Value {
        text_document_change_message(self.theme_uri.as_str(), 2, self.theme_changed_text.as_str())
    }

    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(self.workspace_root.as_path());
    }
}

fn synchronous_source_publishes(fixture: &FanoutDiagnosticsFixture) -> Vec<Value> {
    synchronous_fanout_publishes(fixture, fixture.source_uri.as_str())
}

fn synchronous_peer_publishes(fixture: &FanoutDiagnosticsFixture) -> Vec<Value> {
    synchronous_fanout_publishes(fixture, fixture.peer_uri.as_str())
}

fn synchronous_fanout_publishes(
    fixture: &FanoutDiagnosticsFixture,
    target_uri: &str,
) -> Vec<Value> {
    let mut state = LspShellState::default();
    for message in fixture.setup_messages() {
        let _ = crate::handle_lsp_message_outputs(&mut state, message);
    }
    crate::handle_lsp_message_outputs(&mut state, fixture.changed_theme_message())
        .into_iter()
        .filter(|message| {
            message.get("method") == Some(&json!("textDocument/publishDiagnostics"))
                && message.pointer("/params/uri").and_then(Value::as_str) == Some(target_uri)
        })
        .collect()
}

#[cfg(feature = "salsa-style-diagnostics")]
fn warmup_wave_count_baseline() -> Result<(u64, usize), String> {
    let baseline_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("baselines")
        .join("z5-warmup-wave-count-baseline-v0.json");
    let baseline: Value = serde_json::from_str(
        std::fs::read_to_string(baseline_path)
            .map_err(|error| error.to_string())?
            .as_str(),
    )
    .map_err(|error| error.to_string())?;
    let refresh_delta = baseline
        .get("externalSifRefreshRevisionDelta")
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing externalSifRefreshRevisionDelta".to_string())?;
    let follow_up_wave_count = baseline
        .get("followUpWaveCount")
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing followUpWaveCount".to_string())?
        .try_into()
        .map_err(|error: std::num::TryFromIntError| error.to_string())?;
    Ok((refresh_delta, follow_up_wave_count))
}

#[cfg(feature = "salsa-style-diagnostics")]
fn external_sif_input(seed: &str) -> Result<OmenaQueryExternalSifInputV0, String> {
    let canonical_url = format!("https://cdn.example/{seed}.scss");
    let source = format!("${seed}: red !default;");
    let sif = OmenaSifV1::from_static_exports(
        canonical_url.as_str(),
        OmenaSifGeneratorV1 {
            name: "omena-lsp-server-test-sifgen".to_string(),
            version: "0.0.0".to_string(),
            toolchain_id: "omena-lsp-server-test-sifgen@0.0.0".to_string(),
        },
        OmenaSifSourceV1 {
            syntax: OmenaSifSourceSyntaxV1::Scss,
        },
        OmenaSifExportsV1::default(),
        Vec::new(),
        source.as_bytes(),
    )
    .map_err(|error| error.to_string())?;
    Ok(OmenaQueryExternalSifInputV0 {
        admitted_resolution_edges: Vec::new(),
        canonical_url,
        sif,
    })
}

#[cfg(feature = "salsa-style-diagnostics")]
fn external_sif_result(
    stamp: crate::tide::TideFootprintStampV0,
    generation: u64,
    external_sifs: Vec<OmenaQueryExternalSifInputV0>,
) -> LspExternalSifRefreshResultV0 {
    LspExternalSifRefreshResultV0 {
        stamp,
        generation,
        bridge_external_sif_urls: external_sifs
            .iter()
            .map(|input| input.canonical_url.clone())
            .collect(),
        external_sifs,
        lock_read_count: 0,
        bridge_generation_count: 0,
        trust_records: Vec::new(),
        resolution_edges: Vec::new(),
    }
}

#[cfg(feature = "salsa-style-diagnostics")]
fn external_sif_drain_state() -> Result<LspShellState, String> {
    let mut state = LspShellState::default();
    let _ = crate::handle_lsp_message_outputs(&mut state, initialize_workspace_a_message());
    let _ = crate::handle_lsp_message_outputs(
        &mut state,
        app_style_open_message(
            1,
            "@use \"https://cdn.example/c.scss\" as tokens;\n.button { color: red; }".to_string(),
        ),
    );
    enable_deferred_external_sif_refresh(&mut state);
    if state.document_count() == 0 {
        return Err("external SIF drain fixture did not open a style document".to_string());
    }
    Ok(state)
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn external_sif_production_drain_routes_one_follow_up_for_distinct_burst() -> Result<(), String> {
    let (baseline_refresh_delta, baseline_follow_up_wave_count) = warmup_wave_count_baseline()?;
    let mut state = external_sif_drain_state()?;
    let job = prepare_deferred_external_sif_refresh_job(&mut state)
        .ok_or_else(|| "external SIF refresh job was not scheduled".to_string())?;
    let stamp = job.stamp.clone();
    let generation = job.generation;
    let inputs = vec![
        external_sif_input("a")?,
        external_sif_input("b")?,
        external_sif_input("c")?,
    ];
    let (sender, receiver) = mpsc::channel();
    for index in 0..inputs.len() {
        sender
            .send(external_sif_result(
                stamp.clone(),
                generation,
                inputs[..=index].to_vec(),
            ))
            .map_err(|error| error.to_string())?;
    }
    drop(sender);

    let writer = Arc::new(Mutex::new(SharedBufferWriter::default()));
    let coalescer = Arc::new(Mutex::new(ScheduledOutputCoalescer::default()));
    let mut delayed_outputs = Vec::new();
    let (diagnostics_sender, diagnostics_receiver) =
        mpsc::sync_channel::<DeferredDiagnosticsWorkV0>(8);
    let mut in_flight = inputs.len();

    drain_external_sif_refresh_results(
        &mut state,
        &receiver,
        &mut in_flight,
        &writer,
        &coalescer,
        &mut delayed_outputs,
        &diagnostics_sender,
    )
    .map_err(|error| error.to_string())?;
    // The executor drain only applies results and deposits the republish
    // demand; the gate flush is the loop's business. Drive it here the way
    // the loop does and route its per-file fallback arm through the
    // diagnostics channel to count the waves of the burst.
    let flush_effects = crate::tide_workspace_republish_flush_effects(&mut state);
    for dispatch in flush_effects.deferred_diagnostics {
        dispatch_deferred_diagnostics(&diagnostics_sender, &coalescer, dispatch)
            .map_err(|error| error.to_string())?;
    }
    drop(diagnostics_sender);

    assert_eq!(in_flight, 0);
    assert!(
        baseline_refresh_delta >= 1,
        "external SIF refresh revision baseline must cover one scheduled job"
    );
    let routed_waves = diagnostics_receiver.try_iter().collect::<Vec<_>>();
    assert!(
        routed_waves.len() <= baseline_follow_up_wave_count,
        "workspace follow-up diagnostics wave count must not exceed the committed baseline: observed={}, baseline={}",
        routed_waves.len(),
        baseline_follow_up_wave_count
    );
    assert_eq!(
        routed_waves.len(),
        1,
        "production external-SIF drain must route one follow-up for a distinct K-burst"
    );

    let mut reference_state = external_sif_drain_state()?;
    let reference_job = prepare_deferred_external_sif_refresh_job(&mut reference_state)
        .ok_or_else(|| "reference external SIF refresh job was not scheduled".to_string())?;
    assert!(apply_deferred_external_sif_refresh_result(
        &mut reference_state,
        external_sif_result(
            reference_job.stamp.clone(),
            reference_job.generation,
            inputs
        )
    ));
    let reference_effects =
        crate::external_sif_refresh_follow_up_diagnostics_effects(&mut reference_state);
    assert_eq!(reference_effects.deferred_diagnostics.len(), 1);

    let mut actual_host = omena_query::OmenaQueryStyleMemoHostV0::default();
    let mut reference_host = omena_query::OmenaQueryStyleMemoHostV0::default();
    let actual_notification = crate::resolve_deferred_diagnostics_notification(
        &mut actual_host,
        &routed_waves[0].dispatch,
    );
    let reference_notification = crate::resolve_deferred_diagnostics_notification(
        &mut reference_host,
        &reference_effects.deferred_diagnostics[0],
    );
    assert_eq!(actual_notification, reference_notification);
    Ok(())
}

fn run_script(script: &[Value]) -> Result<Vec<Value>, String> {
    let mut input: Vec<u8> = Vec::new();
    for message in script {
        input.extend_from_slice(frame(message)?.as_slice());
    }
    let sink = SharedBufferWriter::default();
    let reader = io::Cursor::new(input);
    run_stdio_server(reader, sink.clone()).map_err(|error| error.to_string())?;
    let output = sink
        .0
        .lock()
        .map_err(|_| "shared writer poisoned".to_string())?
        .clone();
    parse_lsp_frames(output.as_slice())
}

fn lsp_position_for_byte_offset(source: &str, offset: usize) -> Result<Value, String> {
    let prefix = source
        .get(..offset)
        .ok_or_else(|| format!("byte offset {offset} is outside the source"))?;
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count();
    let character = prefix
        .rsplit_once('\n')
        .map_or(prefix, |(_, tail)| tail)
        .encode_utf16()
        .count();
    Ok(json!({ "line": line, "character": character }))
}

fn response_for_id(messages: &[Value], id: u64) -> Option<&Value> {
    messages
        .iter()
        .find(|message| message.get("id") == Some(&json!(id)))
}

#[test]
fn stdio_escaped_css_module_member_supports_product_navigation() -> Result<(), String> {
    let style_uri = "file:///workspace-a/src/App.module.css";
    let source_uri = "file:///workspace-a/src/App.tsx";
    let style_text = r#".\6d d\:flex { display: flex; }
.plain { display: block; }
"#;
    let source_text = r#"import styles from "./App.module.css";
export const escapedClass = styles["md\\:flex"];
export const plainClass = styles.plain;
"#;
    let escaped_access_offset = source_text
        .find(r#"md\\:flex"#)
        .ok_or_else(|| "escaped computed member is missing".to_string())?
        + 2;
    let plain_access_offset = source_text
        .find("styles.plain")
        .ok_or_else(|| "plain member is missing".to_string())?
        + "styles.".len()
        + 2;
    let escaped_style_offset = style_text
        .find(r#"\6d d\:flex"#)
        .ok_or_else(|| "escaped style class is missing".to_string())?
        + 2;

    let messages = run_script(&[
        initialize_workspace_a_message(),
        text_document_open_message(source_uri, "typescriptreact", 1, source_text),
        text_document_open_message(style_uri, "css", 1, style_text),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/definition",
            "params": {
                "textDocument": { "uri": source_uri },
                "position": lsp_position_for_byte_offset(
                    source_text,
                    escaped_access_offset,
                )?,
            },
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/definition",
            "params": {
                "textDocument": { "uri": source_uri },
                "position": lsp_position_for_byte_offset(source_text, plain_access_offset)?,
            },
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "textDocument/references",
            "params": {
                "textDocument": { "uri": style_uri },
                "position": lsp_position_for_byte_offset(
                    style_text,
                    escaped_style_offset,
                )?,
                "context": { "includeDeclaration": true },
            },
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "textDocument/completion",
            "params": {
                "textDocument": { "uri": source_uri },
                "position": lsp_position_for_byte_offset(
                    source_text,
                    escaped_access_offset,
                )?,
            },
        }),
    ])?;

    for id in [2, 3] {
        let definition = response_for_id(messages.as_slice(), id)
            .ok_or_else(|| format!("definition response {id} is missing"))?;
        assert!(
            definition
                .pointer("/result")
                .and_then(Value::as_array)
                .is_some_and(|locations| locations.iter().any(|location| {
                    location.get("uri").and_then(Value::as_str) == Some(style_uri)
                })),
            "definition {id} should resolve to the style document: {definition}"
        );
    }

    let references = response_for_id(messages.as_slice(), 4)
        .ok_or_else(|| "references response is missing".to_string())?;
    assert!(
        references
            .pointer("/result")
            .and_then(Value::as_array)
            .is_some_and(|locations| locations.iter().any(|location| {
                location.get("uri").and_then(Value::as_str) == Some(source_uri)
            })),
        "escaped class references should include the TSX access: {references}"
    );

    let diagnostics = publish_diagnostics_for_uri(messages.as_slice(), style_uri);
    let final_diagnostics = diagnostics
        .last()
        .ok_or_else(|| "style diagnostics notification is missing".to_string())?;
    let unused_messages = final_diagnostics
        .pointer("/params/diagnostics")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|diagnostic| diagnostic.get("code") == Some(&json!("unusedSelector")))
        .filter_map(|diagnostic| diagnostic.get("message").and_then(Value::as_str))
        .collect::<Vec<_>>();
    assert!(
        !unused_messages
            .iter()
            .any(|message| message.contains("md") || message.contains("plain")),
        "escaped and plain references must suppress unusedSelector: {unused_messages:?}"
    );

    let completion = response_for_id(messages.as_slice(), 5)
        .ok_or_else(|| "completion response is missing".to_string())?;
    let escaped_item = completion
        .pointer("/result/items")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("label") == Some(&json!(r#"\6d d\:flex"#)))
        })
        .ok_or_else(|| "escaped class completion is missing".to_string())?;
    assert_eq!(
        escaped_item.get("insertText"),
        Some(&json!(r#"\\6d d\\:flex"#)),
        "computed-member completion must escape the CSS spelling for TypeScript"
    );
    Ok(())
}

#[test]
fn stdio_external_sif_refresh_worker_publishes_follow_up_diagnostics() -> Result<(), String> {
    let root = std::env::temp_dir().join(format!(
        "omena-lsp-stdio-external-sif-refresh-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(root.as_path());
    let source = root.join("src/App.module.scss");
    let app_package = root.join("node_modules/@app/theme");
    let design_package = root.join("node_modules/@design/tokens");
    std::fs::create_dir_all(
        source
            .parent()
            .ok_or_else(|| "source parent missing".to_string())?,
    )
    .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(app_package.as_path()).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(design_package.as_path()).map_err(|error| error.to_string())?;
    std::fs::write(
        app_package.join("package.json"),
        r#"{"exports":{"./index":{"sass":"./index.scss"}}}"#,
    )
    .map_err(|error| error.to_string())?;
    std::fs::write(
        design_package.join("package.json"),
        r#"{"exports":{"./colors":{"sass":"./colors.scss"}}}"#,
    )
    .map_err(|error| error.to_string())?;
    std::fs::write(
        app_package.join("index.scss"),
        "@forward \"@design/tokens/colors\";\n@forward \"./radius\";\n",
    )
    .map_err(|error| error.to_string())?;
    std::fs::write(app_package.join("_radius.scss"), "$ds_radius-card: 12px;\n")
        .map_err(|error| error.to_string())?;
    std::fs::write(design_package.join("colors.scss"), "$ds_gray-700: #333;\n")
        .map_err(|error| error.to_string())?;
    let source_text = "@use \"@app/theme/index\" as ds;\n.button { color: ds.$ds_gray-700; border-radius: ds.$ds_radius-card; }\n";
    std::fs::write(source.as_path(), source_text).map_err(|error| error.to_string())?;

    let workspace_uri = format!("file://{}", root.to_string_lossy());
    let source_uri = format!("file://{}", source.to_string_lossy());
    let messages = run_script(&[
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {
                        "uri": workspace_uri,
                        "name": "workspace",
                    },
                ],
            },
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": source_uri,
                    "languageId": "scss",
                    "version": 1,
                    "text": source_text,
                },
            },
        }),
    ])?;

    let diagnostic_sets = publish_diagnostics_for_uri(messages.as_slice(), source_uri.as_str());
    assert!(
        diagnostic_sets.iter().any(|message| {
            let codes = diagnostic_codes(message);
            !codes.contains(&"missingSassSymbol") && !codes.contains(&"missingExternalSif")
        }),
        "external SIF refresh worker should publish a follow-up diagnostics set without external SIF misses: {diagnostic_sets:?}"
    );

    let _ = std::fs::remove_dir_all(root.as_path());
    Ok(())
}

fn write_lsp_frame<W: Write>(writer: &mut W, message: &Value) -> Result<(), String> {
    writer
        .write_all(frame(message)?.as_slice())
        .map_err(|error| error.to_string())?;
    writer.flush().map_err(|error| error.to_string())
}

fn theme_text_for_generation(generation: usize) -> String {
    // Each generation pads the selector down one line, so a definition
    // request at (line = generation) only resolves against the corpus that
    // includes that generation's didChange — a stale snapshot returns null.
    format!(
        "{}.btn {{ color: {}; }}",
        "\n".repeat(generation),
        GENERATION_COLORS[generation]
    )
}

fn did_change_theme(generation: usize) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": {
                "uri": THEME_STYLE_URI,
                "version": generation + 1,
            },
            "contentChanges": [
                {
                    "text": theme_text_for_generation(generation),
                },
            ],
        },
    })
}

#[test]
fn workspace_index_auto_continues_after_single_initialized() -> Result<(), String> {
    let workspace_root = std::env::temp_dir().join(format!(
        "omena-lsp-stdio-index-frontier-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(workspace_root.as_path());
    let src_dir = workspace_root.join("src");
    std::fs::create_dir_all(src_dir.as_path()).map_err(|error| error.to_string())?;
    let style_path = src_dir.join("Button.module.scss");
    let late_source_path = src_dir.join("ZTarget.tsx");
    let style_text = ".root { color: red; }";
    std::fs::write(style_path.as_path(), style_text).map_err(|error| error.to_string())?;
    for index in 0..520 {
        std::fs::write(
            src_dir.join(format!("A{index:04}.tsx")),
            format!("export const value{index} = {index};"),
        )
        .map_err(|error| error.to_string())?;
    }
    std::fs::write(
        late_source_path.as_path(),
        "import styles from \"./Button.module.scss\";\nconst view = <div className={styles.root} />;",
    )
    .map_err(|error| error.to_string())?;

    let workspace_uri = format!("file://{}", workspace_root.display());
    let style_uri = format!("file://{}", style_path.display());
    let late_source_uri = format!(
        "file://{}",
        std::fs::canonicalize(late_source_path.as_path())
            .map_err(|error| error.to_string())?
            .display()
    );
    let (server_stream, mut client_stream) =
        std::os::unix::net::UnixStream::pair().map_err(|error| error.to_string())?;
    let sink = SharedBufferWriter::default();
    let server_sink = sink.clone();
    let server = thread::spawn(move || {
        run_stdio_server(io::BufReader::new(server_stream), server_sink)
            .map_err(|error| error.to_string())
    });

    write_lsp_frame(
        &mut client_stream,
        &initialize_workspace_message(workspace_uri.as_str()),
    )?;
    write_lsp_frame(
        &mut client_stream,
        &text_document_open_message(style_uri.as_str(), "scss", 1, style_text),
    )?;
    write_lsp_frame(
        &mut client_stream,
        &json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {},
        }),
    )?;
    // Condition-based wait, not a fixed request count: the background
    // scan is time-budgeted per tick, so its wall-clock depends on
    // machine load — a fixed 20-poll window flakes on slow machines.
    // Poll until the shared sink shows a reference into the late source
    // or a generous deadline expires; the assertion below stays the
    // arbiter either way.
    let poll_deadline = std::time::Instant::now() + Duration::from_secs(20);
    let mut request_index = 0u64;
    loop {
        thread::sleep(Duration::from_millis(75));
        write_lsp_frame(
            &mut client_stream,
            &json!({
                "jsonrpc": "2.0",
                "id": 20 + request_index,
                "method": "textDocument/references",
                "params": {
                    "textDocument": {
                        "uri": style_uri,
                    },
                    "position": {
                        "line": 0,
                        "character": 2,
                    },
                    "context": {
                        "includeDeclaration": false,
                    },
                },
            }),
        )?;
        request_index += 1;
        thread::sleep(Duration::from_millis(75));
        let observed = {
            let output = sink
                .0
                .lock()
                .map_err(|_| "shared writer poisoned".to_string())?
                .clone();
            String::from_utf8_lossy(output.as_slice()).contains(late_source_uri.as_str())
        };
        if observed || std::time::Instant::now() >= poll_deadline {
            break;
        }
    }
    write_lsp_frame(
        &mut client_stream,
        &json!({
            "jsonrpc": "2.0",
            "id": 100,
            "method": "shutdown",
            "params": null,
        }),
    )?;
    write_lsp_frame(
        &mut client_stream,
        &json!({
            "jsonrpc": "2.0",
            "method": "exit",
            "params": null,
        }),
    )?;
    drop(client_stream);
    server
        .join()
        .map_err(|_| "stdio server panicked".to_string())??;

    let output = sink
        .0
        .lock()
        .map_err(|_| "shared writer poisoned".to_string())?
        .clone();
    let messages = parse_lsp_frames(output.as_slice())?;
    assert!(
        messages.iter().any(|message| {
            message
                .get("id")
                .and_then(Value::as_u64)
                .is_some_and(|id| (20..100).contains(&id))
                && message
                    .pointer("/result")
                    .and_then(Value::as_array)
                    .is_some_and(|references| {
                        references.iter().any(|location| {
                            location
                                .get("uri")
                                .and_then(Value::as_str)
                                .is_some_and(|uri| uri == late_source_uri)
                        })
                    })
        }),
        "a single initialized notification should auto-advance the workspace index frontier until the late source is indexed: {messages:?}"
    );
    let _ = std::fs::remove_dir_all(workspace_root.as_path());
    Ok(())
}

#[test]
fn stale_workspace_index_result_ends_progress_without_continuation() -> Result<(), String> {
    let mut state = LspShellState::default();
    let mut stale_job = prepare_background_workspace_index_job(&mut state);
    stale_job.progress_token = Some("workspace-index-progress-stale".to_string());
    let mut current_job = prepare_background_workspace_index_job(&mut state);
    current_job.progress_token = Some("workspace-index-progress-current".to_string());

    let (result_sender, result_receiver) = mpsc::channel();
    let (job_sender, job_receiver) = mpsc::channel();
    result_sender
        .send(crate::workspace_index::IndexBatch {
            coverage: Default::default(),
            result: crate::LspWorkspaceIndexResultV0 {
                revision: stale_job.revision,
                progress_token: stale_job.progress_token.clone(),
                documents: Vec::new(),
                pending_file_uris: vec!["file:///workspace/src/Late.module.scss".to_string()],
                indexed_count: 0,
                pending_file_count: 1,
                exhausted: true,
            },
        })
        .map_err(|error| error.to_string())?;
    result_sender
        .send(crate::workspace_index::IndexBatch {
            coverage: Default::default(),
            result: crate::LspWorkspaceIndexResultV0 {
                revision: current_job.revision,
                progress_token: current_job.progress_token.clone(),
                documents: Vec::new(),
                pending_file_uris: Vec::new(),
                indexed_count: 0,
                pending_file_count: 0,
                exhausted: false,
            },
        })
        .map_err(|error| error.to_string())?;

    let writer = Arc::new(Mutex::new(Vec::<u8>::new()));
    let coalescer = Arc::new(Mutex::new(ScheduledOutputCoalescer::default()));
    let mut delayed_outputs = Vec::new();
    let mut in_flight = 2usize;
    drain_workspace_index_results(
        &mut state,
        &result_receiver,
        &job_sender,
        &mut in_flight,
        &writer,
        &coalescer,
        &mut delayed_outputs,
    )
    .map_err(|error| error.to_string())?;

    assert_eq!(
        in_flight, 0,
        "both completed workspace index jobs must be accounted for"
    );
    assert!(
        job_receiver.try_recv().is_err(),
        "a stale exhausted result must not enqueue a continuation job"
    );

    let output = writer
        .lock()
        .map_err(|_| "writer lock poisoned".to_string())?
        .clone();
    let messages = parse_lsp_frames(output.as_slice())?;
    let progress_ends: Vec<(&str, &str)> = messages
        .iter()
        .filter_map(|message| {
            if message.get("method") != Some(&json!("$/progress")) {
                return None;
            }
            let token = message.pointer("/params/token").and_then(Value::as_str)?;
            let kind = message
                .pointer("/params/value/kind")
                .and_then(Value::as_str)?;
            Some((token, kind))
        })
        .collect();
    assert_eq!(
        progress_ends,
        vec![
            ("workspace-index-progress-stale", "end"),
            ("workspace-index-progress-current", "end"),
        ],
        "stale workspace index results still have to close their progress token exactly once"
    );

    Ok(())
}

fn hover_app_btn(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "textDocument/hover",
        "params": {
            "textDocument": {
                "uri": APP_STYLE_URI,
            },
            "position": {
                "line": 1,
                "character": 2,
            },
        },
    })
}

fn definition_theme_btn(id: u64, line: usize) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "textDocument/definition",
        "params": {
            "textDocument": {
                "uri": THEME_STYLE_URI,
            },
            "position": {
                "line": line,
                "character": 2,
            },
        },
    })
}

/// RFC 0009 Pillar A (rfcs#67) dispatcher stress contract: a burst of
/// didChange + hover/definition interleavings through the REAL
/// `run_stdio_server` plumbing (loop + query worker + shared writer) must
/// (a) answer every request exactly once, (b) answer from a state no older
/// than the last didChange acknowledged before dispatch — asserted exactly:
/// the loop is FIFO up to dispatch, so each response must reflect precisely
/// the generation preceding it in the script — and (c) lose nothing on
/// clean shutdown, including requests dispatched immediately before
/// shutdown/exit.
#[test]
fn dispatcher_answers_did_change_hover_definition_burst_exactly_once_and_fresh()
-> Result<(), String> {
    let mut script: Vec<Value> = vec![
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
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": APP_STYLE_URI,
                    "languageId": "scss",
                    "version": 1,
                    "text": "@use \"./theme\";\n.btn { color: red; }\n.btn { color: green; }",
                },
            },
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": THEME_STYLE_URI,
                    "languageId": "scss",
                    "version": 1,
                    "text": theme_text_for_generation(0),
                },
            },
        }),
    ];
    let last_generation = GENERATION_COLORS.len() - 1;
    for generation in 1..=last_generation {
        script.push(did_change_theme(generation));
        script.push(hover_app_btn(100 + generation as u64));
        script.push(definition_theme_btn(200 + generation as u64, generation));
    }
    // Final volley right before shutdown: drain must deliver these even
    // though exit follows immediately in the input stream.
    script.push(hover_app_btn(300));
    script.push(definition_theme_btn(301, last_generation));
    script.push(json!({
        "jsonrpc": "2.0",
        "id": 999,
        "method": "shutdown",
    }));
    script.push(json!({
        "jsonrpc": "2.0",
        "method": "exit",
    }));

    let messages = run_script(&script)?;

    // (a) + (c): every request answered exactly once, nothing lost at exit.
    let expected_ids: Vec<u64> = std::iter::once(1)
        .chain((1..=last_generation).flat_map(|g| [100 + g as u64, 200 + g as u64]))
        .chain([300, 301, 999])
        .collect();
    for id in &expected_ids {
        let responses = messages
            .iter()
            .filter(|message| message.get("id") == Some(&json!(id)))
            .collect::<Vec<_>>();
        assert_eq!(
            responses.len(),
            1,
            "request {id} must get exactly one response, got {responses:?}"
        );
        assert!(
            responses[0].get("error").is_none(),
            "request {id} must not error: {:?}",
            responses[0]
        );
    }
    let response_count = messages
        .iter()
        .filter(|message| message.get("id").is_some())
        .count();
    assert_eq!(
        response_count,
        expected_ids.len(),
        "no unexpected responses"
    );

    // (b): each dispatched response reflects exactly the generation that
    // the loop had acknowledged when it dispatched the request.
    for generation in 1..=last_generation {
        let hover_markdown = messages
            .iter()
            .find(|message| message.get("id") == Some(&json!(100 + generation as u64)))
            .and_then(|message| message.pointer("/result/contents/value"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("hover {generation} must render markdown"))?;
        assert!(
            hover_markdown.contains(GENERATION_COLORS[generation]),
            "hover after didChange {generation} must see that generation: {hover_markdown}"
        );
        assert!(
            !hover_markdown.contains(GENERATION_COLORS[generation - 1]),
            "hover after didChange {generation} must not see the previous generation: {hover_markdown}"
        );
        let definition_line = messages
            .iter()
            .find(|message| message.get("id") == Some(&json!(200 + generation as u64)))
            .and_then(|message| message.pointer("/result/0/range/start/line"))
            .and_then(Value::as_u64);
        assert_eq!(
            definition_line,
            Some(generation as u64),
            "definition after didChange {generation} must resolve in that generation's corpus"
        );
    }
    Ok(())
}

#[test]
fn deferred_style_diagnostics_publish_baseline_then_forced_full() -> Result<(), String> {
    let style_text = "@use \"./missing\";\n:root { --brand: red; }\n.btn { width: var(--missing); color: red; color: blue; }";
    let synchronous_publishes = synchronous_app_style_publishes(style_text);
    assert_eq!(
        synchronous_publishes.len(),
        2,
        "the synchronous oracle must publish baseline and full diagnostics"
    );
    let script = vec![
        initialize_workspace_a_message(),
        app_style_open_message(1, style_text.to_string()),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "shutdown",
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "exit",
        }),
    ];
    let messages = run_script(&script)?;
    let publishes = publish_diagnostics_for_uri(&messages, APP_STYLE_URI);
    assert!(
        publishes.len() >= 2,
        "deferred diagnostics must publish baseline and full sets: {publishes:?}"
    );

    assert_eq!(
        publishes[0], &synchronous_publishes[0],
        "immediate baseline publish must byte-match the synchronous Baseline subset"
    );
    assert_eq!(
        publishes[publishes.len() - 1],
        &synchronous_publishes[1],
        "deferred full publish must byte-match the synchronous full diagnostics"
    );

    let first_codes = diagnostic_codes(publishes[0]);
    assert!(
        first_codes.contains(&"missingCustomProperty"),
        "immediate baseline publish must include file-local baseline diagnostics: {first_codes:?}"
    );
    assert!(
        first_codes.contains(&"missing-module"),
        "immediate baseline publish must include target-only Sass missing-module parity: {first_codes:?}"
    );
    assert!(
        !first_codes.contains(&"unreachableDeclaration"),
        "immediate baseline publish must not include optimizing diagnostics: {first_codes:?}"
    );
    assert!(
        publishes[0]
            .pointer("/params/diagnostics")
            .and_then(Value::as_array)
            .is_some_and(|diagnostics| diagnostics
                .iter()
                .all(|diagnostic| diagnostic.pointer("/data/pipelineTier")
                    == Some(&json!("baseline")))),
        "all immediate diagnostics must be baseline-tier annotated"
    );

    let last_codes = diagnostic_codes(publishes[publishes.len() - 1]);
    assert!(
        last_codes.contains(&"missingCustomProperty")
            && last_codes.contains(&"missing-module")
            && last_codes.contains(&"unreachableDeclaration"),
        "forced full publish must equal the tier-union shape: {last_codes:?}"
    );
    assert!(
        publishes[publishes.len() - 1]
            .pointer("/params/diagnostics")
            .and_then(Value::as_array)
            .is_some_and(|diagnostics| diagnostics
                .iter()
                .any(|diagnostic| diagnostic.pointer("/data/pipelineTier")
                    == Some(&json!("optimizing")))),
        "forced full publish must carry optimizing-tier annotations"
    );
    Ok(())
}

#[test]
fn deferred_source_fanout_matches_synchronous_oracle() -> Result<(), String> {
    let fixture = FanoutDiagnosticsFixture::new("source")?;
    let synchronous_publishes = synchronous_source_publishes(&fixture);
    assert!(
        !synchronous_publishes.is_empty(),
        "source fan-out oracle must publish at least a baseline set"
    );
    let mut script = fixture.setup_messages();
    script.push(fixture.changed_theme_message());
    script.push(json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "shutdown",
    }));
    script.push(json!({
        "jsonrpc": "2.0",
        "method": "exit",
    }));
    let messages = run_script(&script)?;
    let publishes = publish_diagnostics_for_uri(&messages, fixture.source_uri.as_str());
    fixture.cleanup();

    assert!(
        publishes.len() >= 2,
        "source fan-out must publish an immediate baseline and a deferred full set: {publishes:?}"
    );
    assert_eq!(
        publishes[publishes.len() - 2],
        &synchronous_publishes[0],
        "source fan-out immediate baseline must byte-match the synchronous Baseline subset"
    );
    assert_eq!(
        publishes[publishes.len() - 1],
        synchronous_publishes
            .last()
            .ok_or_else(|| "missing synchronous source publish".to_string())?,
        "source fan-out deferred full publish must byte-match the synchronous full set"
    );
    Ok(())
}

#[test]
fn deferred_style_peer_fanout_matches_synchronous_oracle() -> Result<(), String> {
    let fixture = FanoutDiagnosticsFixture::new("peer")?;
    let synchronous_publishes = synchronous_peer_publishes(&fixture);
    assert!(
        !synchronous_publishes.is_empty(),
        "style peer fan-out oracle must publish at least a baseline set"
    );
    let mut script = fixture.setup_messages();
    script.push(fixture.changed_theme_message());
    script.push(json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "shutdown",
    }));
    script.push(json!({
        "jsonrpc": "2.0",
        "method": "exit",
    }));
    let messages = run_script(&script)?;
    let publishes = publish_diagnostics_for_uri(&messages, fixture.peer_uri.as_str());
    fixture.cleanup();

    assert!(
        publishes.len() >= synchronous_publishes.len(),
        "style peer fan-out must publish the synchronous oracle tail: {publishes:?}"
    );
    let tail_start = publishes.len() - synchronous_publishes.len();
    for (index, expected) in synchronous_publishes.iter().enumerate() {
        assert_eq!(
            publishes[tail_start + index],
            expected,
            "style peer deferred fan-out publish {index} must byte-match the synchronous oracle"
        );
    }
    Ok(())
}

#[test]
fn deferred_source_fanout_does_not_clear_on_empty_baseline() -> Result<(), String> {
    let source_text = r#"import { cva } from "class-variance-authority";
const button = cva("btn", {
  variants: {
intent: {
  primary: "btn-primary",
  secondary: "btn-secondary",
},
  },
});
const view = button({ intent: "ghost" });
"#;
    let style_text = ".btn { color: red; }";
    let changed_style_text = ".btn { color: blue; }";
    let script = vec![
        initialize_workspace_a_message(),
        text_document_open_message(DYNAMIC_SOURCE_URI, "typescriptreact", 1, source_text),
        app_style_open_message(1, style_text.to_string()),
        app_style_change_message(2, changed_style_text.to_string()),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "shutdown",
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "exit",
        }),
    ];
    let messages = run_script(&script)?;
    let publishes = publish_diagnostics_for_uri(&messages, DYNAMIC_SOURCE_URI);
    assert!(
        !publishes.is_empty(),
        "source optimizing diagnostics should publish without an empty clear: {publishes:?}"
    );
    assert!(
        publishes.iter().all(|publish| publish
            .pointer("/params/diagnostics")
            .and_then(Value::as_array)
            .is_some_and(|diagnostics| !diagnostics.is_empty())),
        "empty baseline publishes must be suppressed instead of clearing source diagnostics: {publishes:?}"
    );
    let last = publishes[publishes.len() - 1];
    let last_codes = diagnostic_codes(last);
    assert!(
        last_codes.contains(&"missingClassValueOption"),
        "final source publish must keep the optimizing-only diagnostic: {last_codes:?}"
    );
    assert!(
        last.pointer("/params/diagnostics")
            .and_then(Value::as_array)
            .is_some_and(|diagnostics| diagnostics
                .iter()
                .all(|diagnostic| diagnostic.pointer("/data/pipelineTier")
                    == Some(&json!("optimizing")))),
        "optimizing-only source diagnostics must be annotated as optimizing tier"
    );
    Ok(())
}

#[test]
fn deferred_style_diagnostics_supersession_finishes_on_full_latest_state() -> Result<(), String> {
    let style_text = |token: &str| {
        format!(
            ":root {{ --brand: red; }}\n.btn {{ width: var(--{token}); color: red; color: blue; }}"
        )
    };
    let first_text = style_text("first");
    let second_text = style_text("second");
    let third_text = style_text("third");
    let expected_sequence = synchronous_app_style_publish_sequence(&[
        first_text.clone(),
        second_text.clone(),
        third_text.clone(),
    ]);
    assert_eq!(
        expected_sequence.len(),
        3,
        "the synchronous oracle must return one publish set per textDocument event"
    );
    let script = vec![
        initialize_workspace_a_message(),
        app_style_open_message(1, first_text),
        app_style_change_message(2, second_text),
        app_style_change_message(3, third_text),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "shutdown",
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "exit",
        }),
    ];
    let messages = run_script(&script)?;
    let publishes = publish_diagnostics_for_uri(&messages, APP_STYLE_URI);
    assert!(
        publishes.len() >= 4,
        "rapid edits must publish immediate baselines plus one final full set: {publishes:?}"
    );
    assert_eq!(
        publishes[0], &expected_sequence[0][0],
        "didOpen baseline must byte-match a fresh synchronous Baseline subset"
    );
    assert_eq!(
        publishes[1], &expected_sequence[1][0],
        "first didChange baseline must byte-match the synchronous Baseline subset for the same event sequence"
    );
    assert_eq!(
        publishes[2], &expected_sequence[2][0],
        "latest didChange baseline must byte-match the synchronous Baseline subset for the same event sequence"
    );
    let last = publishes[publishes.len() - 1];
    assert_eq!(
        last, &expected_sequence[2][1],
        "latest deferred full publish must byte-match the synchronous full diagnostics for the same event sequence"
    );
    let last_codes = diagnostic_codes(last);
    assert!(
        last_codes.contains(&"missingCustomProperty")
            && last_codes.contains(&"unreachableDeclaration"),
        "latest state must not be left baseline-only: {last_codes:?}"
    );
    assert!(
        last.pointer("/params/diagnostics")
            .and_then(Value::as_array)
            .is_some_and(|diagnostics| diagnostics
                .iter()
                .any(|diagnostic| diagnostic.pointer("/data/pipelineTier")
                    == Some(&json!("optimizing")))),
        "latest state must receive an optimizing-tier full publish"
    );
    Ok(())
}

#[test]
fn delayed_output_with_stale_coalesce_revision_is_skipped() -> Result<(), String> {
    let writer = Arc::new(Mutex::new(Vec::<u8>::new()));
    let coalescer = Arc::new(Mutex::new(ScheduledOutputCoalescer::default()));
    let mut delayed_outputs = Vec::new();
    let uri = "file:///workspace/App.module.scss";
    let key = format!("textDocument/publishDiagnostics:{uri}");
    let diagnostics = json!([{"code": "same-optimizing-payload"}]);
    let registry = crate::DiagnosticsPublishDigestRegistryV0::default();
    let stale_receipt = registry
        .tier_receipt(
            uri,
            crate::DiagnosticsPublishTierV0::Optimizing,
            &diagnostics,
            true,
        )
        .ok_or_else(|| "diagnostics payload must serialize".to_string())?;

    write_scheduled_lsp_output(
        &writer,
        &coalescer,
        ScheduledLspOutput::delayed_coalesced(
            json!({
                "jsonrpc": "2.0",
                "method": "oldOptimizingDiagnostics",
            }),
            10,
            key.clone(),
        )
        .with_diagnostics_publish_receipt(stale_receipt),
        &mut delayed_outputs,
    )
    .map_err(|error| error.to_string())?;

    write_scheduled_lsp_output(
        &writer,
        &coalescer,
        ScheduledLspOutput::immediate_coalesced(
            json!({
                "jsonrpc": "2.0",
                "method": "newBaselineDiagnostics",
            }),
            key.clone(),
        ),
        &mut delayed_outputs,
    )
    .map_err(|error| error.to_string())?;

    for handle in delayed_outputs {
        handle
            .join()
            .map_err(|_| "delayed writer panicked".to_string())??;
    }

    let retry_receipt = registry
        .tier_receipt(
            uri,
            crate::DiagnosticsPublishTierV0::Optimizing,
            &diagnostics,
            true,
        )
        .ok_or_else(|| "diagnostics payload must serialize".to_string())?;
    assert!(
        retry_receipt.should_deliver(),
        "stale work must not commit a digest that suppresses a later delivery"
    );
    write_scheduled_lsp_output(
        &writer,
        &coalescer,
        ScheduledLspOutput::immediate_coalesced(
            json!({
                "jsonrpc": "2.0",
                "method": "retryOptimizingDiagnostics",
            }),
            key,
        )
        .with_diagnostics_publish_receipt(retry_receipt),
        &mut Vec::new(),
    )
    .map_err(|error| error.to_string())?;

    let body = String::from_utf8(
        writer
            .lock()
            .map_err(|_| "writer lock poisoned".to_string())?
            .clone(),
    )
    .map_err(|error| error.to_string())?;

    assert!(body.contains("\"method\":\"newBaselineDiagnostics\""));
    assert!(!body.contains("\"method\":\"oldOptimizingDiagnostics\""));
    assert!(body.contains("\"method\":\"retryOptimizingDiagnostics\""));

    Ok(())
}

#[test]
fn diagnostics_digest_is_recorded_only_after_a_successful_write() -> Result<(), String> {
    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let uri = "file:///workspace/App.module.scss";
    let diagnostics = json!([{"code": "retryable"}]);
    let notification = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": uri,
            "diagnostics": diagnostics.clone(),
        },
    });
    let registry = crate::DiagnosticsPublishDigestRegistryV0::default();
    let failed_receipt = registry
        .tier_receipt(
            uri,
            crate::DiagnosticsPublishTierV0::Baseline,
            &diagnostics,
            true,
        )
        .ok_or_else(|| "diagnostics payload must serialize".to_string())?;
    assert!(
        write_lsp_response_with_diagnostics_receipt(
            &mut FailingWriter,
            &notification,
            Some(&failed_receipt),
        )
        .is_err()
    );

    let retry_receipt = registry
        .tier_receipt(
            uri,
            crate::DiagnosticsPublishTierV0::Baseline,
            &diagnostics,
            true,
        )
        .ok_or_else(|| "diagnostics payload must serialize".to_string())?;
    assert!(
        retry_receipt.should_deliver(),
        "a failed write must leave the payload eligible for retry"
    );
    Ok(())
}

#[test]
fn diagnostics_digest_suppresses_only_a_previously_written_payload() -> Result<(), String> {
    let uri = "file:///workspace/App.module.scss";
    let diagnostics = json!([{"code": "stable"}]);
    let notification = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": uri,
            "diagnostics": diagnostics.clone(),
        },
    });
    let registry = crate::DiagnosticsPublishDigestRegistryV0::default();
    let mut writer = Vec::<u8>::new();

    let first = registry
        .tier_receipt(
            uri,
            crate::DiagnosticsPublishTierV0::Baseline,
            &diagnostics,
            true,
        )
        .ok_or_else(|| "diagnostics payload must serialize".to_string())?;
    assert!(
        write_lsp_response_with_diagnostics_receipt(&mut writer, &notification, Some(&first),)
            .map_err(|error| error.to_string())?
    );

    let duplicate = registry
        .tier_receipt(
            uri,
            crate::DiagnosticsPublishTierV0::Baseline,
            &diagnostics,
            true,
        )
        .ok_or_else(|| "diagnostics payload must serialize".to_string())?;
    assert!(
        !write_lsp_response_with_diagnostics_receipt(&mut writer, &notification, Some(&duplicate),)
            .map_err(|error| error.to_string())?
    );
    assert_eq!(
        String::from_utf8(writer)
            .map_err(|error| error.to_string())?
            .matches("\"method\":\"textDocument/publishDiagnostics\"")
            .count(),
        1
    );
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn tide_r7_same_stamp_needs_a_live_sif_generation() -> Result<(), String> {
    let mut state = external_sif_drain_state()?;
    let old = prepare_deferred_external_sif_refresh_job(&mut state).ok_or("first")?;
    state.tide_sif_lane.reopen_window();
    let live = prepare_deferred_external_sif_refresh_job(&mut state).ok_or("second")?;
    assert_ne!(old.generation, live.generation);
    assert!(state.tide_ledger.is_current(&old.stamp));
    let response = |generation, name| -> Result<_, String> {
        Ok(external_sif_result(
            live.stamp.clone(),
            generation,
            vec![external_sif_input(name)?],
        ))
    };
    assert!(!apply_deferred_external_sif_refresh_result(
        &mut state,
        response(old.generation, "a")?
    ));
    assert!(state.tide_sif_lane.in_flight());
    assert!(apply_deferred_external_sif_refresh_result(
        &mut state,
        response(live.generation, "b")?
    ));
    assert!(!apply_deferred_external_sif_refresh_result(
        &mut state,
        response(live.generation, "c")?
    ));
    assert_eq!(
        state.resolution.external_sifs,
        vec![external_sif_input("b")?]
    );
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn tide_r7_closed_index_raises_one_sif_alarm_without_dispatch() -> Result<(), String> {
    let mut state = external_sif_drain_state()?;
    state.workspace_index_pending_file_count = 1;
    let start = state.tide_tick;
    for (elapsed, alarms) in [(1_999, 0), (2_000, 1), (2_001, 1)] {
        state.tide_tick = start + elapsed;
        assert!(prepare_deferred_external_sif_refresh_job(&mut state).is_none());
        assert_eq!(state.tide_sif_lane.starvation_alarm_count(), alarms);
    }
    state.workspace_index_pending_file_count = 0;
    assert!(prepare_deferred_external_sif_refresh_job(&mut state).is_some());
    Ok(())
}

#[cfg(feature = "parallel-style-diagnostics")]
fn tide_r7_nine_documents() -> Result<(LspShellState, TideWorkspaceRepublishJobV0), String> {
    let mut state = LspShellState::default();
    enable_deferred_external_sif_refresh(&mut state);
    for i in 1..=9 {
        let mut msg = app_style_open_message(i, format!(".c{i} {{ color: red; }}"));
        msg["params"]["textDocument"]["uri"] =
            json!(format!("file:///workspace-a/src/Test{i}.module.scss"));
        crate::handle_lsp_message(&mut state, msg);
    }
    let job = prepare_deferred_external_sif_refresh_job(&mut state).ok_or("SIF prepare")?;
    let sif = crate::collect_deferred_external_sif_refresh(job);
    apply_deferred_external_sif_refresh_result(&mut state, sif);
    state
        .tide_republish_lane
        .deposit(crate::tide::TideRepublishDemandV0::All, state.tide_tick);
    let job = prepare_tide_workspace_republish_job(&mut state, true).ok_or("republish prepare")?;
    assert_eq!(job.target_uris_for_test().len(), 9);
    Ok((state, job))
}

#[cfg(feature = "parallel-style-diagnostics")]
#[test]
fn tide_r7_harvest_pump_and_deliver_nine_versions() -> Result<(), String> {
    let (mut state, job) = tide_r7_nine_documents()?;
    let generation = job.generation;
    let (sender, receiver) = mpsc::channel();
    collect_tide_workspace_republish_streaming(job, &|result| sender.send(result).is_ok());
    let writer = Arc::new(Mutex::new(SharedBufferWriter::default()));
    let coalescer = Arc::new(Mutex::new(ScheduledOutputCoalescer::default()));
    let mut delayed_outputs = Vec::new();
    let (diagnostics_sender, diagnostics_receiver) = mpsc::sync_channel(16);
    let mut in_flight = 1;
    let mut pending = None;
    let traces: Value = serde_json::from_str(include_str!("../../../../../tools/tide/replay.json"))
        .map_err(|e| e.to_string())?;
    // Production overlaps harvest with the first pump, and performs writes
    // during apply. Compare the common queue cuts and terminal wire count.
    let delivery = traces["cover-delivery"]
        .as_array()
        .ok_or("delivery trace")?;
    let remaining = delivery
        .iter()
        .filter(|r| r[9].as_u64().is_some_and(|v| v > 0) && r[3] != "done")
        .map(|r| r[8].as_u64().ok_or("missing queue count"))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(remaining, [1, 0]);
    for tick in 1..=2 {
        let complete = drain_and_pump_tide_republish(
            &mut state,
            &receiver,
            &mut in_flight,
            &mut pending,
            TideRepublishPumpIo {
                writer: &writer,
                coalescer: &coalescer,
                delayed_outputs: &mut delayed_outputs,
                diagnostics_sender: &diagnostics_sender,
            },
        )
        .map_err(|e| e.to_string())?;
        let queue = pending.as_ref().map_or(0, |slot| slot.items.len());
        eprintln!(
            "tide-r7 pump tick={tick} K={TIDE_REPUBLISH_APPLY_CHUNK} generation={generation} remaining={queue} completed={complete}"
        );
        assert_eq!(in_flight, 0, "harvest the final chunk");
        assert_eq!(
            complete,
            tick == 2,
            "final chunk must not discharge a nonempty queue"
        );
        assert_eq!(state.tide_republish_lane_in_flight(), tick == 1);
        assert_eq!(queue as u64, remaining[tick - 1]);
    }
    assert!(diagnostics_receiver.try_recv().is_err());
    for thread in delayed_outputs {
        thread.join().map_err(|_| "writer panic")??;
    }
    assert_eq!(lock_coalescer(&coalescer).outstanding, 0);
    let sink = writer.lock().map_err(|_| "writer")?.0.clone();
    let frames = parse_lsp_frames(&sink.lock().map_err(|_| "frames")?)?;
    assert_eq!(
        delivery.last().ok_or("no delivered frames")?[10],
        frames.len()
    );
    for i in 1..=9 {
        let uri = format!("file:///workspace-a/src/Test{i}.module.scss");
        let diagnostics = publish_diagnostics_for_uri(&frames, &uri);
        assert!(!diagnostics.is_empty(), "missing published {uri}");
        for frame in diagnostics {
            assert_eq!(
                frame["params"]["version"],
                json!(i),
                "wrong input for {uri}"
            );
        }
    }
    eprintln!(
        "tide-r7 observed 9/9 versioned URIs from {} physical writes",
        frames.len()
    );
    let duplicate = complete_tide_workspace_republish(
        &mut state,
        generation,
        vec!["file:///workspace-a/src/Test1.module.scss".into()],
    );
    assert!(duplicate.deferred_diagnostics.is_empty() && duplicate.outputs.is_empty());
    Ok(())
}

#[cfg(feature = "parallel-style-diagnostics")]
#[test]
fn tide_r7_reopen_restores_oldest_and_revokes_watch() -> Result<(), String> {
    use crate::tide::{TideDisownCauseV0, TideInputKindV0, TideRepublishDemandV0};
    let (mut state, job) = tide_r7_nine_documents()?;
    let issued = job.generation;
    state.tide_tick += 2_000;
    state.tide_reopen_republish_window(TideDisownCauseV0::all(TideInputKindV0::DocumentText));
    let watch = state
        .tide_republish_gen_watch
        .load(std::sync::atomic::Ordering::Relaxed);
    assert_ne!(issued, watch);
    assert_eq!(watch, state.tide_republish_lane_generation());
    assert!(state.tide_republish_lane.has_demand());
    assert!(
        state
            .tide_republish_lane
            .oldest_deposit_age_ticks(state.tide_tick)
            .is_some_and(|age| age >= 2_000)
    );
    let next = prepare_tide_workspace_republish_job(&mut state, false);
    assert!(next.is_some(), "age must bypass courtesy");
    let next = next.ok_or("no aged job")?;
    assert_eq!(
        state.tide_republish_lane.in_flight_demand(),
        Some(&TideRepublishDemandV0::All)
    );
    let effects = complete_tide_workspace_republish(
        &mut state,
        issued,
        vec!["file:///workspace-a/src/Test1.module.scss".into()],
    );
    assert!(effects.outputs.is_empty() && effects.deferred_diagnostics.is_empty());
    assert!(state.tide_republish_lane.owns_flight(next.generation));
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn tide_r7_stdio_settles_after_last_frame_even_at_eof() -> Result<(), String> {
    let frames = run_script(&[
        initialize_workspace_a_message(),
        app_style_open_message(91, ".latest { color: red; }".into()),
    ])?;
    let diag = frames
        .iter()
        .rposition(|f| {
            f["method"] == "textDocument/publishDiagnostics" && f["params"]["uri"] == APP_STYLE_URI
        })
        .ok_or("no diagnostic")?;
    assert_eq!(frames[diag]["params"]["version"], 91);
    let settled = frames
        .iter()
        .rposition(|f| f["method"] == "omena/status" && f["params"]["settled"] == true)
        .ok_or("not settled")?;
    assert!(
        diag < settled,
        "settled at {settled} before final frame {diag}"
    );
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn tide_r7_sif_does_not_wait_for_its_dependent() -> Result<(), String> {
    let mut state = external_sif_drain_state()?;
    state
        .tide_republish_lane
        .deposit(crate::tide::TideRepublishDemandV0::All, state.tide_tick);
    assert!(!crate::diagnostics_follow_up::workspace_republish_frontier_passed(&state));
    assert!(prepare_deferred_external_sif_refresh_job(&mut state).is_some());
    Ok(())
}

#[test]
fn tide_r7_status_waits_for_owned_publications() {
    let coalescer = Arc::new(Mutex::new(ScheduledOutputCoalescer::default()));
    let state = LspShellState::default();
    let first = PendingPublication::reserve(&coalescer);
    let last = PendingPublication::reserve(&coalescer);
    drop(first);
    assert!(publications_pending(&state, &coalescer));
    drop(last);
    assert!(!publications_pending(&state, &coalescer));
}

#[test]
fn tide_r7_empty_style_wave_still_refreshes_source_readers() -> Result<(), String> {
    let mut state = LspShellState::default();
    enable_deferred_external_sif_refresh(&mut state);
    let uri = "file:///workspace-a/src/App.tsx";
    crate::handle_lsp_message(
        &mut state,
        json!({
            "jsonrpc":"2.0","method":"textDocument/didOpen",
            "params":{"textDocument":{"uri":uri,"languageId":"typescriptreact","version":7,
                "text":"import styles from './Gone.module.css'; export const v=styles.button;" }}
        }),
    );
    let job = prepare_deferred_external_sif_refresh_job(&mut state).ok_or("open index")?;
    let result = crate::collect_deferred_external_sif_refresh(job);
    apply_deferred_external_sif_refresh_result(&mut state, result);
    state
        .tide_republish_lane
        .deposit(crate::tide::TideRepublishDemandV0::All, 0);
    #[cfg(feature = "parallel-style-diagnostics")]
    let effects = {
        let job =
            prepare_tide_workspace_republish_job(&mut state, true).ok_or("open source demand")?;
        assert!(job.target_uris_for_test().is_empty());
        let generation = job.generation;
        let (send, recv) = mpsc::channel();
        collect_tide_workspace_republish_streaming(job, &|chunk| send.send(chunk).is_ok());
        let chunk = recv.try_recv().map_err(|e| e.to_string())?;
        assert!(chunk.final_chunk);
        complete_tide_workspace_republish(&mut state, generation, chunk.uncovered_uris)
    };
    #[cfg(not(feature = "parallel-style-diagnostics"))]
    let effects = crate::tide_workspace_republish_flush_effects(&mut state);
    assert!(
        effects.deferred_diagnostics.iter().any(|d| d.uri == uri)
            || effects
                .outputs
                .iter()
                .any(|o| o.value["params"]["uri"] == uri)
    );
    Ok(())
}

#[cfg(feature = "salsa-style-diagnostics")]
#[test]
fn tide_r7_watcher_events_revoke_sif_provenance_before_the_result() -> Result<(), String> {
    use crate::tide::TideInputKindV0::*;
    for (name, kind) in [
        ("package.json", PackageManifest),
        ("pnpm-lock.yaml", LockfileFingerprint),
        ("tsconfig.json", ResolutionSettings),
        ("node_modules/pkg", PackageManifest),
        ("workspace", WorkspaceFolders),
    ] {
        let mut state = external_sif_drain_state()?;
        let job = prepare_deferred_external_sif_refresh_job(&mut state).ok_or("first refresh")?;
        let previous = state.tide_ledger.mark(kind);
        let event = if name == "workspace" {
            json!({"method":"workspace/didChangeWorkspaceFolders","params":{"event":{"added":[],"removed":[{"uri":"file:///workspace-a","name":"a"}]}}})
        } else {
            json!({"method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":format!("file:///workspace-a/{name}"),"type":2}]}})
        };
        crate::handle_lsp_message(&mut state, event);
        assert!(
            state.tide_ledger.mark(kind) > previous,
            "missing invalidation of {name}"
        );
        assert!(!state.tide_ledger.is_current(&job.stamp));
        let wrong = external_sif_result(
            job.stamp,
            job.generation,
            vec![external_sif_input("wrong")?],
        );
        assert!(!apply_deferred_external_sif_refresh_result(
            &mut state, wrong
        ));
        assert!(state.tide_sif_lane.has_demand());
        assert!(prepare_deferred_external_sif_refresh_job(&mut state).is_some());
    }
    Ok(())
}

#[cfg(feature = "parallel-style-diagnostics")]
#[test]
fn tide_r7_did_change_revokes_pending_apply_without_waiting_again() -> Result<(), String> {
    let (mut state, job) = tide_r7_nine_documents()?;
    let uri = "file:///workspace-a/src/Test9.module.scss";
    let stamp = state
        .tide_ledger
        .stamp(crate::external_sif_loader::EXTERNAL_SIF_FOOTPRINT);
    state.tide_tick += 2000;
    crate::handle_lsp_message(
        &mut state,
        json!({
            "method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":11},
            "contentChanges":[{"text":".c9 {color: blue;}"}]}
        }),
    );
    assert!(
        state.tide_ledger.is_current(&stamp),
        "plain text edit must not stale SIF"
    );
    assert!(!state.tide_republish_lane.owns_flight(job.generation));
    assert!(prepare_tide_workspace_republish_job(&mut state, false).is_some());
    Ok(())
}

#[cfg(feature = "parallel-style-diagnostics")]
#[test]
fn tide_r7_stale_item_cannot_publish_over_a_new_document_or_write_behind() -> Result<(), String> {
    let (mut state, job) = tide_r7_nine_documents()?;
    let pending = std::sync::Mutex::new(Vec::new());
    collect_tide_workspace_republish_streaming(job, &|chunk| {
        if let Ok(mut items) = pending.lock() {
            items.extend(chunk.items);
        }
        true
    });
    let mut items = pending.into_inner().map_err(|_| "poisoned")?;
    let current = items.pop().ok_or("missing fresh item")?;
    let current_version = state
        .document(&current.uri)
        .ok_or("missing document")?
        .version;
    let outputs = apply_tide_workspace_republish_item(&mut state, current);
    assert!(!outputs.is_empty());
    for output in outputs {
        assert_eq!(
            output.value.pointer("/params/version"),
            Some(&json!(current_version))
        );
    }
    let stale = items.pop().ok_or("missing item to race")?;
    // Keep the generation unchanged to exercise document-version admission.
    let doc = state
        .document_mut(&stale.uri)
        .ok_or("missing stale document")?;
    doc.version += 1;
    assert!(apply_tide_workspace_republish_item(&mut state, stale).is_empty());
    Ok(())
}

#[test]
fn partial_index_drains_at_eof_without_reporting_complete() -> Result<(), String> {
    let root = std::env::temp_dir().join(format!("omena-eof-gap-{}", std::process::id()));
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    std::fs::write(root.join("gap.ts"), [255]).map_err(|e| e.to_string())?;
    let uri = crate::protocol::path_to_file_uri(&root);
    let frames = run_script(&[
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"workspaceFolders":[{"name":"gap","uri":uri}]}}),
        serde_json::json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
    ])?;
    let status = frames
        .iter()
        .rev()
        .find(|f| f["method"] == "omena/status")
        .ok_or("status missing")?;
    assert_eq!(status["params"]["settled"], false, "{status}");
    std::fs::remove_dir_all(root).map_err(|e| e.to_string())?;
    Ok(())
}
