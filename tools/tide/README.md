# Tide progress check

Run from the repository root with `JAVA_HOME` pointing to JDK 17. The upstream release URL can change bytes. The builder verifies the source archive for [the exact TLC revision](https://github.com/tlaplus/tlaplus/tree/26dcc43cbc0e548681f88be15b128929cda2c706), Ant and the final jar before handing it to the offline checker. Use `--cache DIR` to reuse verified downloads in an existing directory.

```sh
export TLA2TOOLS_JAR="$(mktemp -d)/tla2tools.jar"
python3 tools/tide/build_tlc.py "$TLA2TOOLS_JAR"
OMENA_TIDE_EVIDENCE=/tmp/omena-tide-proof pnpm check:rust-omena-tide-model
cargo test --locked --manifest-path rust/Cargo.toml -p omena-lsp-server --lib tide_r7
python3 tools/tide/mutate.py /tmp/omena-tide-mutants
```

The original release jar remains usable by its exact digest. The rebuilt jar has the same 2,101 code and resource entries. Its archive metadata and manifest are deterministic, preserve the upstream version and omit the ambient class path. Keep the two pinned artifacts distinct in measurement receipts. Never replace the digest solely because a download changed.

Use a fresh evidence directory. The source check copies tracked inputs plus non-ignored development files to a temporary directory, runs Cargo offline and reuses the checkout target directory. Each edit has a named regression test. An absent test, compilation error, crash outside its assertion site or timeout fails the check. The two missing-fairness runs model the environment and have no Rust mutation. After changing the model, inspect the projected events before regenerating with `node scripts/check-rust-omena-tide-model.mjs --write-replay`. Regenerate on a change to a gate, footprint, queue, publication order, target threshold or cancellation. Keep the original Rust kernel and executor gates.

## Scope

One refresh and one publication window begin together. An index can be open, open after two turns or remain closed. Two seeds join by union, with a distinct All. An unrelated mark can race a refresh. A single relevant mutation can revoke either physical worker and restore the earliest pending request. The loop can discard the old result before reissuing. A late baseline can race the delivered optimization. `cases.json` binds violations to their controls. A cover run asks TLC to refute the negation of a reachable state, independently from the normal runs. BFS with one worker supplies a shortest action prefix to each invariant failure within the model. A liveness loop is a witness with no claim of shortest length.

- In the fair run weak fairness of continuing ticks and continuously enabled Ready actions suffices for eventual delivery after the last relevant change. No finite delay follows from fairness alone.
- In the bounded runs the clock starts when open and restarts on revocation. The loop gets an opportunity every G = 1 tick. Each live or retired physical worker has to announce readiness within C = 2. TLC does not assume successful consumption. With nine items and eight per turn, the last batch requires at most one harvest, two pump turns and one publication turn. The serial bound is A + 2G + 2C + G(1 + ceil(N/K) + 1) + G + C = 15 ticks, allowing the extra dispatch and retired worker. The clock reaches 16. The timing mutants must actually reach this state. A = 2 is an abstraction of the shell's 2,000 tick alarm, checked separately on both sides of the threshold. The permanent block must alarm without dispatch.
- One model step can group several Rust operations. `tests/tide_traces.rs` compares both lanes, marks, wakeups, coverage, watch, carry and order at step boundaries. Fields in each replay row are action, remaining index turns, SIF, republish, generation, watch, pending, frozen, queue, applied, frames, both alarms and retired worker. The loop abstraction batches arrivals until the final chunk and counts completed writes separately. `stdio_runtime/tests.rs` checks physical streaming, a partial and empty queue, the final nine-item backlog, actual versioned writes, empty style sets, premature status, editor and file watcher events. The model's frame count alone cannot establish delivery. A skipped duplicate may be equivalent if the client already holds the same bytes.
- `omena/status` describes workspace indexing, refresh and diagnostics convergence. Interactive requests such as hover have their own RPC response IDs and are joined on shutdown. They do not change workspace readiness. The finite model has no wall-time SLA and does not prove convergence under unbounded edits, cancellations, I/O failure or unlimited projects. Resource limit per TLC run is 512 MiB Java heap, one worker and 180 seconds. Time, resident memory, raw output, result identity and JSON traces are retained when an evidence directory is supplied.
