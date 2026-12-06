# omena-lsp-inproc

Single-binary Rust LSP server packaged into the VS Code extension (`dist/bin/<platform>-<arch>/omena-lsp-server`).

Injects `TsrsInProcessTypeFactOracleV0` from `omena-tsrs-inproc` into `omena_lsp_server::LspShellState` and executes the unified 7-thread `omena_lsp_server::run_stdio_server_with_state` runtime (interactive and heavy query lanes, background workspace indexing, deferred optimizing diagnostics, Tide 2-lane republishing, external SIF refresh, output coalescing, and `omena/status` updates).

Requires Rust `1.100.0` (pinned in `rust/inproc-host/rust-toolchain.toml`).
