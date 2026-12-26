# Security & Privacy Model

Capsule V1 is **privacy-first**, not a guarantee that artifacts never contain secrets, and **integrity-checkable**, not cryptographically authenticated proof of execution.

## Defaults
- **Local-only:** Zero network uploads or telemetry.
- **Restrictive permissions:** `0700` directories and `0600` files on Unix.
- **Environment variables:** Keys and presence only by default. Values are captured only when explicitly listed via `--env-allow` / `env_allowlist`, and secret-like names (`TOKEN`, `SECRET`, `PASSWORD`, `API_KEY`, `DATABASE_URL`, etc.) are always redacted best-effort.
- **Command arguments:** Common secret flags (`--token`, `--api-key`, `--password`, `--secret`, etc.) and configured regex patterns are redacted without retaining original values in a side channel.
- **Host identity:** Uses a local random pseudonymous `host-id` instead of the machine hostname.
- **Raw outputs:** Commands may still print secrets to `stdout`/`stderr`. Use `--no-capture`, `--max-output`, or `capsule export --omit-stdout --omit-stderr` when needed.

## Verification Limits
SHA-256 hashes verify that files match their manifest and `checksums.json`. Someone who alters an artifact and recomputes all hashes produces a newly self-consistent package. Digital signatures are out of scope for V1.

## Untrusted `.cap` Archives
`capsule verify` streams directly from tar+zstd without extracting files or running code, and enforces strict limits on entry count, per-file size, total uncompressed bytes, entry types (regular files only), path safety (single-level normal filename only), and duplicates.
