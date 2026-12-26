# Capsule Architecture

Capsule is a 3-crate Rust 2024 workspace:

- **`capsule-core` (`capsule_core`)** — Domain types, XDG paths, lossless `EncodedOsBytes`, `events.jsonl` writer, atomic artifact staging/finalization, streaming SHA-256 hashing, host/env/redaction/Git context collectors, `/proc` parsers, rebuildable SQLite index (`capsule.db`), pure `diff` engine, report renderers (`text`/`json`/`ndjson`), `.cap` archive export/verify, `doctor`, and TOML/env config.
- **`capsule-supervisor` (`capsule_supervisor`)** — Direct command launcher (`CommandExt::process_group(0)`), concurrent 64 KiB fixed-buffer pipe drainers, `signal-hook` forwarding (`SIGINT`/`SIGTERM`), single authoritative `wait4(WNOHANG)` reaper with root-child `rusage`, and background best-effort `/proc` descendant sampler.
- **`capsule-cli` (`capsule` binary)** — Clap CLI parser, exit-code mapping, and thin command orchestration.

## Key Engineering Invariants

1. **Single authoritative wait/reap path:** Only `wait4(pid, WNOHANG, &mut rusage)` reaps the supervised child; `Child::wait()` / `Child::try_wait()` are never called. Signaling (`kill(-pgid, sig)`) and `wait4` share one coordinator loop so a signal can never race past PID reaping.
2. **Concurrent raw-byte draining:** `stdout` and `stderr` are drained concurrently in fixed 64 KiB chunks. Past `--max-output`, storing stops, `truncated = true`, and draining continues to EOF so the child never deadlocks.
3. **Artifacts are authoritative:** Local directories under `executions/<uuid>/` are the source of truth. `capsule.db` is strictly a rebuildable index (`capsule list --rebuild-index`).
4. **Pure diff engine:** `compare_artifacts` never runs commands, touches the network, or mutates evidence. Findings carry `code`, `severity` (`HIGH`/`MEDIUM`/`INFO`), `confidence` (`directly_observed`/`derived`/`hypothesis`), `evidence`, and `limitations`.
