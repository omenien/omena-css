# omena-napi-inproc

Companion Node-API addon exposing `collectTypeFactsInProcessJson` and `OmenaTsrsInProcSessionV0` backed by `omena-tsrs-inproc`.

Currently an isolated companion crate (`publish = false`, Rust `1.100.0`) reserved for Node hosts requiring in-process TypeScript 7.1 type facts without external `tsgo` subprocesses.
