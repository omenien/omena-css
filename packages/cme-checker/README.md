# `@omena/checker`

TS-side checker verification helpers shared by `scripts/check-rust-checker-*`
gates. It builds on the contract-parity fixtures without replacing the Rust
`omena-checker` crate.

The helper surface includes per-field canonical-candidate diff reports. Checker
gates should use `assertCheckerCanonicalCandidateEqual` instead of raw object
equality so drift reports identify the exact summary/finding field that
changed.
