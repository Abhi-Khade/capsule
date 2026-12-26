# Capsule

**A local-first Linux CLI that runs non-interactive commands under supervision, saves integrity-checkable execution evidence, and compares runs to reveal exactly what changed.**

**Core loop:** `run` → `inspect` → `diff` → `export` → `verify`

---

## Why Capsule?

When a build or test behaves differently between two runs—or between your laptop and CI—plain terminal scrollback and a bare exit code leave you guessing. Capsule wraps your command without modifying how it runs, preserves `stdout` and `stderr` as raw bytes alongside outcome, timing, resource, host, environment, and best-effort process observations, and provides a deterministic **diff engine** that highlights concrete, evidence-backed differences without overclaiming causation.

- **Local-first & offline:** No cloud account, no daemon, no telemetry.
- **No elevated privileges:** No root, `ptrace`, eBPF, or kernel modules required.
- **Privacy-first defaults:** Environment values are excluded unless explicitly allowlisted, common secret flags are redacted best-effort, and storage uses `0700`/`0600` permissions.
- **Integrity-checkable artifacts:** SHA-256 digests and canonical checksums verify internal consistency against the manifest (not cryptographic proof of origin).
- **Honest capture limits:** Sampled, redacted, truncated, and unavailable data are always labeled explicitly—never disguised as zero or complete.

---

## Architecture

Capsule is a 3-crate **Rust 2024** workspace targeting Linux (`x86_64`):

```mermaid
flowchart TD
    CLI["capsule-cli (bin: capsule)"]
    SUP["capsule-supervisor"]
    CORE["capsule-core"]
    CHILD["Supervised Child Process (process_group 0)"]
    PROC["/proc (sampled_best_effort)"]
    ART["executions/&lt;uuid&gt;/ (manifest, .raw, events, checksums)"]
    DB["capsule.db (rebuildable SQLite index)"]
    CAP[".cap Archive (tar + zstd)"]

    CLI --> SUP
    CLI --> CORE
    SUP --> CORE
    SUP -->|"exec + pipes + SIGTERM/SIGKILL"| CHILD
    SUP -->|"wait4(rusage)"| CHILD
    SUP -->|"optional sampling"| PROC
    CLI -->|"atomic staging rename"| ART
    ART -->|"upsert / rebuild"| DB
    CORE -->|"pure compare_artifacts"| ART
    CORE -->|"export / hardened verify"| CAP
```

| Crate | Import | Responsibility |
|---|---|---|
| `crates/capsule-cli` | binary `capsule` | Clap CLI surface, exit-code mapping, command orchestration |
| `crates/capsule-core` | `capsule_core` | Domain types, XDG paths, lossless `EncodedOsBytes`, atomic artifact staging, streaming SHA-256, `events.jsonl`, host/env/Git context, `/proc` parsers, SQLite index, pure `diff` engine, renderers (`text`/`json`/`ndjson`), `.cap` export/verify, `doctor`, TOML/env config |
| `crates/capsule-supervisor` | `capsule_supervisor` | Direct `Command` launch (`process_group(0)`), concurrent 64 KiB fixed-buffer pipe drainers, `signal-hook` forwarding (`SIGINT`/`SIGTERM`), single authoritative `wait4(WNOHANG)` reaper, background `/proc` descendant sampler |

See [docs/architecture.md](docs/architecture.md) for engineering invariants.

---

## Storage Layout (XDG)

```text
$XDG_CONFIG_HOME/capsule/
└── config.toml                 # optional user configuration

$XDG_DATA_HOME/capsule/
├── capsule.db                  # rebuildable SQLite index (0600)
├── host-id                     # local pseudonymous UUID (0600)
└── executions/
    ├── .tmp-<uuid>/            # sibling staging dir (0700)
    │   ├── manifest.partial.json
    │   ├── stdout.raw
    │   ├── stderr.raw
    │   └── events.jsonl
    └── <uuid>/                 # committed artifact (0700)
        ├── manifest.json       # versioned summary + payload hashes (0600)
        ├── checksums.json      # sorted hashes incl. manifest.json (0600)
        ├── stdout.raw          # raw stdout bytes (0600)
        ├── stderr.raw          # raw stderr bytes (0600)
        ├── events.jsonl        # append-only monotonic event log (0600)
        └── git-context.json    # optional concise Git state (0600)

$XDG_CACHE_HOME/capsule/
└── temporary/                  # disposable cache only
```

Abandoned `.tmp-<uuid>/` staging directories are never silently deleted; `capsule doctor` detects and reports them as recoverable incomplete captures.

---

## Build & Install

Requirements: **Linux (`x86_64`)**, Rust toolchain supporting **edition 2024**, system `sqlite3` and `libzstd` development headers.

```bash
# Build release binary
cargo build --release

# Install onto PATH
cargo install --path crates/capsule-cli

# Verify local environment health
capsule doctor
```

---

## Quickstart

```bash
# 1. Capture a baseline and a candidate run
capsule run --label good -- sh -c 'echo ok; exit 0'
capsule run --label broken -- sh -c 'echo ok; echo "Error: connection refused" >&2; exit 1'

# 2. List stored executions (or rebuild capsule.db from disk anytime)
capsule list
capsule list --status failed --limit 10
capsule list --rebuild-index

# 3. Inspect a run (summary, JSON, or exact raw bytes)
capsule inspect latest
capsule inspect latest --stderr --raw
capsule inspect latest --format json

# 4. Compare two runs (text, json, or ndjson)
capsule diff <baseline-id> latest
capsule diff <baseline-id> latest --format json
capsule diff <baseline-id> latest --format ndjson

# 5. Export and verify a portable .cap archive (tar + zstd)
capsule export latest --output ./failure.cap
capsule export latest --omit-stdout --omit-stderr --output ./meta-only.cap
capsule verify ./failure.cap

# 6. Additional utilities
capsule run --timeout 30s -- make build
capsule run --env NODE_ENV=test --env-allow NODE_ENV -- npm test
capsule config show
capsule prune --older-than-days 30          # dry-run by default; add --yes to delete
capsule completions bash                   # bash / zsh / fish / elvish / powershell
```

*(Unique ID prefixes work anywhere an execution ID is accepted.)*

---

## Exit Codes

| Code | Meaning |
|---|---|
| `0..255` | Child process normal exit code |
| `124` | Command exceeded `--timeout` |
| `125` | Launch failure (e.g., invalid working directory) |
| `126` | Executable exists but cannot be invoked (`EACCES`, `ENOEXEC`, `EISDIR`) |
| `127` | Executable not found (`ENOENT`) |
| `128 + sig` | Terminated by signal or forwarded interrupt (e.g., `130` for `SIGINT`) |
| `70` | Internal Capsule error (`EX_SOFTWARE`) |

---

## Non-Goals (V1)

- Not a shell (`capsule run -- bash -lc 'a && b'` for shell operators)
- Not a PTY recorder for interactive full-screen programs
- Not a syscall tracer (`ptrace`/eBPF), deterministic record/replay debugger, or sandbox
- Not an AI root-cause analyzer (`diff` reports observed evidence, not proven causation)
- Not a hosted cloud service or observability platform

---

## Documentation

- [Architecture](docs/architecture.md)
- [Artifact Format & Storage](docs/artifact-format.md)
- [Security & Privacy Model](docs/security.md)
- [Capture Limitations](docs/capture-limitations.md)
- [Contributing](CONTRIBUTING.md)

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
