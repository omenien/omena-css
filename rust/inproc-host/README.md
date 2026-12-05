# `rust/inproc-host` — In-Process `tsrs` Distribution Host Workspace

Isolated Cargo workspace (`publish = false`, Rust `1.100.0`) that links `oxc-project/tsrs` (`tsrs_api` + `tsrs_vfs` with bundled TypeScript 7.1 `lib.*.d.ts`) directly into Omena's first-party binaries without affecting `rust/Cargo.toml`'s `crates.io` publish train (`MSRV 1.94`, `publish = true`).

## Build & Test

```bash
cargo +1.100.0 test --manifest-path rust/inproc-host/Cargo.toml
```
