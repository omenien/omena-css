//! Single-binary Rust Omena LSP server with `oxc-project/tsrs` compiled in-process.
//!
//! Eliminates external `tsgo` / `tsc` child processes and stdio IPC by injecting
//! `TsrsInProcessTypeFactOracleV0` directly into `omena_lsp_server::LspShellState`.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use omena_lsp_server::{LspShellState, run_stdio_server_with_state};
use omena_tsrs_inproc::{TsrsInProcessTypeFactOracleV0, collect_with_oracle};
#[cfg(test)]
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

#[cfg(test)]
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

fn run_collect_type_facts_cli() -> Result<(), Box<dyn std::error::Error>> {
    let mut raw = String::new();
    io::stdin().read_to_string(&mut raw)?;
    let output = collect_with_oracle(&mut TsrsInProcessTypeFactOracleV0::new(), &raw)?;
    writeln!(io::stdout().lock(), "{output}")?;
    Ok(())
}

/// Runs the unified 7-thread `omena-lsp-server` stdio runtime (interactive &
/// heavy query lanes, background workspace indexing, deferred optimizing
/// diagnostics, Tide 2-lane republishing, external SIF refresh, output
/// coalescing, and `omena/status` notifications) with the in-process `tsrs`
/// type-fact oracle already installed on `state`.
pub fn run_multilane_inproc_stdio_server<R: BufRead + Send + 'static, W: Write + Send + 'static>(
    reader: R,
    writer: W,
    state: LspShellState,
) -> Result<(), Box<dyn std::error::Error>> {
    run_stdio_server_with_state(reader, writer, state)
}

fn parse_cache_dir_arg(args: &[String]) -> Option<PathBuf> {
    let mut index = 1usize;
    while index < args.len() {
        if let Some(value) = args[index].strip_prefix("--cache-dir=") {
            if !value.is_empty() {
                return Some(PathBuf::from(value));
            }
        } else if args[index] == "--cache-dir"
            && let Some(value) = args.get(index + 1)
        {
            return Some(PathBuf::from(value));
        }
        index += 1;
    }
    None
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--collect-type-facts-json") {
        return run_collect_type_facts_cli();
    }
    let mut state = build_inproc_lsp_state();
    state.configure_standalone_cache_storage(parse_cache_dir_arg(&args));
    run_multilane_inproc_stdio_server(BufReader::new(io::stdin()), io::stdout(), state)
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use omena_lsp_server::handle_lsp_message_outputs;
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
    fn configured_mapper_survives_css_overlay_changes_at_the_lsp_reference_boundary()
    -> Result<(), Box<dyn std::error::Error>> {
        let base = std::env::temp_dir().join(format!(
            "omena-mapped-lsp-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let mapper = base.join("node_modules/@omena/typescript-content-mapper");
        std::fs::create_dir_all(&mapper)?;
        let root = std::fs::canonicalize(&base)?;
        for name in ["package.json", "index.cjs"] {
            std::fs::copy(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../../packages/typescript-content-mapper")
                    .join(name),
                mapper.join(name),
            )?;
        }
        std::fs::write(
            root.join("tsconfig.json"),
            r#"{
          "compilerOptions":{"strict":true,"jsx":"preserve","noEmit":true,"module":"esnext","moduleResolution":"bundler","types":[]},
          "files":["Button.tsx"], "contentMappers":[{"package":"@omena/typescript-content-mapper"}]
        }"#,
        )?;
        let source = r#"import bind from 'classnames/bind';
import styles from './Button.module.css';
const cx = bind.bind(styles);
type Variant = keyof typeof styles;
export function Btn({variant}:{variant:Variant}) {return <button className={cx(variant)}/>;}"#;
        let css = ".primary {color:red}\n.other {color:green}";
        let style_path = root.join("Button.module.css");
        let source_path = root.join("Button.tsx");
        std::fs::write(&style_path, css)?;
        std::fs::write(&source_path, source)?;
        let folder = file_uri(&root);
        let style = file_uri(&style_path);
        let main = file_uri(&source_path);
        let mut state = build_inproc_lsp_state_for_backend(Some("tsrs"));
        handle_lsp_message_outputs(
            &mut state,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "rootUri":folder,"workspaceFolders":[{"uri":folder,"name":"mapped"}],"capabilities":{}
            }}),
        );
        handle_lsp_message_outputs(
            &mut state,
            json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        );
        for (uri, language, text) in [(&style, "css", css), (&main, "typescriptreact", source)] {
            handle_lsp_message_outputs(
                &mut state,
                json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
                    "textDocument":{"uri":uri,"languageId":language,"version":1,"text":text}
                }}),
            );
        }
        for (revision, key) in [(1, "primary"), (2, "another"), (3, "primary")] {
            if revision > 1 {
                handle_lsp_message_outputs(
                    &mut state,
                    json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
                        "textDocument":{"uri":style,"version":revision},"contentChanges":[{"text":css.replace("primary",key)}]
                    }}),
                );
            }
            let response = handle_lsp_message_outputs(
                &mut state,
                json!({"jsonrpc":"2.0","id":revision+1,
                "method":"textDocument/references","params":{"textDocument":{"uri":style},
                "position":{"line":0,"character":3},"context":{"includeDeclaration":false}}}),
            );
            let response = serde_json::to_value(response)?;
            assert!(
                response
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|frame| frame["result"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|item| item["uri"] == main && item["range"]["start"]["line"] == 4)),
                "expected TSX use for {key} in revision {revision}: {response}"
            );
        }
        // The source still binds Button.module.css. Its allowed keys are
        // imported via a TS file whose own CSS dependency is *different*.
        // Neither opening nor closing the dependency edits Button.tsx.
        let variants_path = root.join("Variants.module.css");
        let keys_path = root.join("keys.ts");
        let variants_uri = file_uri(&variants_path);
        let keys_uri = file_uri(&keys_path);
        std::fs::write(&variants_path, ".primary{}")?;
        std::fs::write(
            &keys_path,
            "import styles from './Variants.module.css';export type Key=keyof typeof styles;",
        )?;
        let derived = source.replace(
            "type Variant = keyof typeof styles;",
            "import type {Key as Variant} from './keys';",
        );
        let mut send = |method: &str, params: Value| {
            handle_lsp_message_outputs(
                &mut state,
                json!({"jsonrpc":"2.0","method":method,"params":params}),
            );
            let response = handle_lsp_message_outputs(
                &mut state,
                json!({"jsonrpc":"2.0","id":77,
                "method":"textDocument/references","params":{"textDocument":{"uri":style},
                "position":{"line":0,"character":3},"context":{"includeDeclaration":false}}}),
            );
            let output = serde_json::to_value(response).unwrap_or_default();
            output.as_array().into_iter().flatten().any(|frame| {
                frame["result"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|item| item["uri"] == main && item["range"]["start"]["line"] == 4)
            })
        };
        assert!(
            send(
                "textDocument/didChange",
                json!({"textDocument":{"uri":main,"version":2},"contentChanges":[{"text":derived}]})
            ),
            "the imported keyof should contain primary"
        );
        assert!(
            !send(
                "textDocument/didOpen",
                json!({"textDocument":{"uri":variants_uri,"languageId":"css","version":1,"text":".other{}"}})
            ),
            "transitive CSS overlay must retire primary"
        );
        assert!(
            send(
                "textDocument/didChange",
                json!({"textDocument":{"uri":variants_uri,"version":2},"contentChanges":[{"text":".primary{}"}]})
            ),
            "undo must restore primary"
        );
        assert!(
            !send(
                "textDocument/didChange",
                json!({"textDocument":{"uri":variants_uri,"version":3},"contentChanges":[{"text":".other{}"}]})
            ),
            "new revision must retire primary"
        );
        assert!(
            !send(
                "textDocument/didChange",
                json!({"textDocument":{"uri":variants_uri,"version":2},"contentChanges":[{"text":".primary{}"}]})
            ),
            "a late revision must not resurrect primary"
        );
        assert!(
            !send(
                "textDocument/didChange",
                json!({"textDocument":{"uri":variants_uri,"version":4},"contentChanges":[{"text":".primary{}"},{"range":{"start":{"line":1,"character":0},"end":{"line":0,"character":0}},"text":"poison"}]})
            ),
            "a rejected batch must not commit its first edit"
        );
        assert!(
            send(
                "textDocument/didChange",
                json!({"textDocument":{"uri":variants_uri,"version":4},"contentChanges":[{"text":".primary{}"}]})
            ),
            "a rejected batch must not advance the reader"
        );
        assert!(!send(
            "textDocument/didChange",
            json!({"textDocument":{"uri":variants_uri,"version":5},"contentChanges":[{"text":".other{}"}]})
        ));
        assert!(
            send(
                "textDocument/didClose",
                json!({"textDocument":{"uri":variants_uri}})
            ),
            "close restores disk"
        );
        assert!(
            !send(
                "textDocument/didOpen",
                json!({"textDocument":{"uri":keys_uri,"languageId":"typescript","version":1,"text":"export type Key='other';"}})
            ),
            "transitive TS overlay must retire primary"
        );
        assert!(
            send(
                "textDocument/didClose",
                json!({"textDocument":{"uri":keys_uri}})
            ),
            "close TypeScript restores disk"
        );
        let config_uri = file_uri(&root.join("tsconfig.json"));
        let unmapped = r#"{"compilerOptions":{"strict":true,"types":[],"jsx":"preserve","module":"esnext","moduleResolution":"bundler"},"files":["Button.tsx"]}"#;
        assert!(
            !send(
                "textDocument/didOpen",
                json!({"textDocument":{"uri":config_uri,"languageId":"json","version":1,"text":unmapped}})
            ),
            "removing the mapper from an open config must retire mapped keys"
        );
        assert!(
            send(
                "textDocument/didClose",
                json!({"textDocument":{"uri":config_uri}})
            ),
            "close config restores disk mapper"
        );
        std::fs::write(&variants_path, ".other{}")?;
        assert!(
            !send(
                "workspace/didChangeWatchedFiles",
                json!({"changes":[{"uri":variants_uri,"type":2}]})
            ),
            "a disk change in a transitive CSS dependency must retire primary"
        );
        std::fs::write(&variants_path, ".primary{}")?;
        assert!(
            send(
                "workspace/didChangeWatchedFiles",
                json!({"changes":[{"uri":variants_uri,"type":2}]})
            ),
            "a disk update must restore primary"
        );
        drop(state);
        std::fs::remove_dir_all(base)?;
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
