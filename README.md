# Capsule

**A Linux-native execution forensics CLI.**

**Understand what ran. Explain what changed.**

Capsule supervises non-interactive Linux commands, preserves raw output bytes alongside process-tree observations, resource metrics, host/environment/Git context, and before/after workspace mutations, then compares executions with evidence-backed findings—with explicit limits on what was captured.

**Core loop:** `run` → `inspect` → `diff` → `export` / `import` → `verify` → `report`

---

## Why Capsule?

A bare exit code and scrolling terminal log rarely explain why a command failed, slowed down, or passed locally but failed in CI. Capsule focuses on **execution forensics**:

- **Process-tree forensics:** Best-effort `/proc` descendant trees (with observed lifetimes, RSS, and PID/PPID lineage) plus subprocess added/removed diffs.
- **Resource attribution:** Side-by-side comparison of wall duration, root CPU & peak RSS (`wait4(rusage)`), sampled tree RSS peak, observed process count, and top memory-heavy observed children.
- **3-mode intelligent output diff:** `exact` (raw hashes/bytes), `text` (bounded LCS diff with context lines), and `normalized` (masks volatile timestamps, UUIDs, `/tmp/...` paths, and durations while keeping `.raw` untouched).
- **Workspace mutation evidence:** Bounded before/after snapshot (`workspace.json`) recording created, modified, and deleted files with size, mode, SHA-256, and symlink targets (without claiming per-process file attribution).
- **Flaky-test repeat analysis:** Explicit `capsule repeat --runs N -- <cmd>` reporting pass/fail distribution, outcome spread, exact & normalized stderr signature clusters, and resource ranges.
- **Local-to-CI workflow:** `export` / `import` portable `.cap` (tar + zstd) archives, hardened `verify`, Markdown `report` (ready for `$GITHUB_STEP_SUMMARY`), and a failure-safe GitHub Actions example.
- **Local-first & privacy-first:** No cloud account, daemon, root, `ptrace`, eBPF, or telemetry. Env values excluded unless allowlisted; `0700`/`0600` storage; SHA-256 integrity checks.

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
    WS["Workspace Snapshot (before / after)"]
    ART["executions/&lt;uuid&gt;/ (manifest, .raw, events, workspace, checksums)"]
    DB["capsule.db (rebuildable SQLite index)"]
    CAP[".cap Archive (tar + zstd)"]

    CLI --> SUP
    CLI --> CORE
    SUP --> CORE
    SUP -->|"exec + pipes + SIGTERM/SIGKILL"| CHILD
    SUP -->|"wait4(rusage)"| CHILD
    SUP -->|"optional sampling"| PROC
    CLI -->|"bounded scan"| WS
    CLI -->|"atomic staging rename"| ART
    ART -->|"upsert / rebuild"| DB
    CORE -->|"exact / text / normalized diff"| ART
    CORE -->|"export / hardened verify / import"| CAP
```

| Crate | Import | Responsibility |
|---|---|---|
| `crates/capsule-cli` | binary `capsule` | Clap CLI surface, exit-code mapping, command orchestration |
| `crates/capsule-core` | `capsule_core` | Domain types, XDG paths, `EncodedOsBytes`, atomic artifact staging, streaming SHA-256, `events.jsonl`, host/env/Git context, workspace snapshots, `/proc` parsers + tree renderer, SQLite index, 3-mode `diff` engine, `repeat` clustering, `text`/`markdown`/`json`/`ndjson` renderers, `.cap` export/import/verify, `doctor`, TOML/env config |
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
        ├── workspace.json      # optional before/after mutation summary (0600)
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
# 1. Capture runs (includes stdout/stderr, /proc tree, resources, Git & workspace snapshot)
capsule run --label good -- cargo test --workspace
capsule run --label broken -- cargo test --workspace

# 2. List stored executions (or rebuild capsule.db from disk anytime)
capsule list
capsule list --status failed --limit 10
capsule list --rebuild-index

# 3. Inspect a run (with process tree, workspace mutations, or raw bytes)
capsule inspect latest
capsule inspect latest --stderr --raw
capsule inspect latest --format json

# 4. Compare two runs (exact, text with context, or normalized)
capsule diff <baseline-id> latest
capsule diff <baseline-id> latest --diff-mode exact
capsule diff <baseline-id> latest --diff-mode normalized
capsule diff <baseline-id> latest --format json

# 5. Analyze flaky tests (explicit opt-in)
capsule repeat --runs 5 -- cargo test flaky_case

# 6. Local-to-CI workflow (export, import, verify, Markdown summary)
capsule export latest --output ./ci-failure.cap
capsule verify ./ci-failure.cap
capsule import ./ci-failure.cap
capsule report latest --against <baseline-id> --format markdown
```

See [.github/workflows/capsule-evidence-example.yml](.github/workflows/capsule-evidence-example.yml) for a failure-safe GitHub Actions setup that writes `$GITHUB_STEP_SUMMARY` and uploads `.cap` evidence even when tests fail.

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
