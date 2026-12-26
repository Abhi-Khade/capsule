# Contributing to Capsule

Thanks for your interest in Capsule!

## Development Setup

- Linux (`x86_64`)
- Rust toolchain supporting edition 2024
- System `sqlite3` and `libzstd` development headers

## Running Checks

```bash
cargo test --workspace
cargo build --release
```

## Guidelines

- Keep `capsule-core` free of CLI parsing, terminal colors, and Linux process-supervision syscalls.
- Maintain a single authoritative wait/reap path (`wait4(2)`) inside `capsule-supervisor`.
- Preserve raw bytes (`stdout.raw`, `stderr.raw`, `OsString`) and never silently replace unknown/missing metrics with zero.
- Never present correlated diff findings as proven root causes.
- Add tests alongside behavior changes, especially for process lifecycle, `/proc` parsing, archive validation, and redaction.
