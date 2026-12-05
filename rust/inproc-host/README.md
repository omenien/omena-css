# `rust/inproc-host` — In-Process `tsrs` Distribution Host Workspace

Isolated Cargo workspace (`publish = false`, Rust `1.100.0`) that links `oxc-project/tsrs` (`tsrs_api` + `tsrs_vfs` with bundled TypeScript 7.1 `lib.*.d.ts`) directly into Omena's first-party binaries without affecting `rust/Cargo.toml`'s `crates.io` publish train (`MSRV 1.94`, `publish = true`).

## Crates

- `omena-tsrs-inproc`: Implements `omena_tsgo_client::SourceTypeFactOracleV0` directly on top of `tsrs_api::Session` and an unsaved-buffer `OmenaOverlayFs` wrapped with `tsrs_vfs::bundled::wrap_fs`.
- `omena-lsp-inproc`: Single-binary Rust Omena LSP server with `tsrs` compiled in-process (default `OMENA_TYPE_FACT_BACKEND=tsrs`, overridable to `ts7` / `tsgo` / `tsc-workspace` / `disabled`), plus `--collect-type-facts-json` CLI mode for cross-backend parity checks.
- `omena-napi-inproc`: Node N-API addon (`collectTypeFactsInProcessJson` + stateful `OmenaTsrsInProcSessionV0`) bringing zero-child-process TypeScript 7.1 type facts directly into `@omena/eslint-plugin`, `@omena/vite-plugin`, and `@omena/postcss-plugin`.

## Build, Test & Parity

```bash
cargo +1.100.0 test --manifest-path rust/inproc-host/Cargo.toml
cargo +1.100.0 build --release --manifest-path rust/inproc-host/Cargo.toml -p omena-lsp-inproc
node --import tsx ./scripts/verify-tsrs-inproc-parity.ts
OMENA_LSP_SERVER_SOURCE=rust/inproc-host/target/release/omena-lsp-inproc node ./scripts/prepare-omena-lsp-server.mjs
```
