# omena-tsrs-inproc

In-process TypeScript 7.1 (`tsrs`) implementation of `omena_tsgo_client::SourceTypeFactOracleV0`.

Provides `OmenaOverlayFs` and pinned incremental `tsrs_api::Session` snapshots so `omena-lsp-inproc` resolves source literal and union type facts without spawning an external `tsgo` or `tsc` child process.

Requires Rust `1.100.0` (pinned in `rust/inproc-host/rust-toolchain.toml`).
