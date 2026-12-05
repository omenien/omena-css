//! Single-binary Rust Omena LSP server with `oxc-project/tsrs` compiled in-process.
//!
//! Eliminates external `tsgo` / `tsc` child processes and stdio IPC by injecting
//! `TsrsInProcessTypeFactOracleV0` directly into `omena_lsp_server::LspShellState`.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    sync::{Arc, Mutex},
};

use omena_lsp_server::{LspShellState, handle_lsp_message_outputs};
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|arg| arg == "--collect-type-facts-json") {
        return run_collect_type_facts_cli();
    }
    let mut state = build_inproc_lsp_state();
    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let stdout = io::stdout();
    let mut writer = stdout.lock();

    while let Some(message) = read_lsp_frame(&mut reader)? {
        let outputs = handle_lsp_message_outputs(&mut state, message);
        for output in outputs {
            write_lsp_frame(&mut writer, &output)?;
        }
    }
    Ok(())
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
}
