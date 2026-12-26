# Capsule Artifact Format & Storage

## XDG Directory Layout

```text
$XDG_CONFIG_HOME/capsule/
└── config.toml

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

## Crash-Durable Finalization

1. Flush and `fsync` all payload files (`stdout.raw`, `stderr.raw`, `events.jsonl`, optional `git-context.json`).
2. Compute SHA-256 digests and sizes; write `manifest.json` and `checksums.json` and `fsync` them.
3. Remove `manifest.partial.json`.
4. `fsync` the staging directory `.tmp-<uuid>/`.
5. Atomically rename `.tmp-<uuid>/` → `<uuid>/` on the same filesystem.
6. `fsync` the parent `executions/` directory.

Abandoned `.tmp-<uuid>/` directories are **never silently deleted**. `capsule doctor` detects and reports them as recoverable incomplete captures.

## Portable `.cap` Archives

`.cap` archives are zstd-compressed tar files containing the artifact's flat relative entries (`manifest.json`, `checksums.json`, `events.jsonl`, optional `stdout.raw`, `stderr.raw`, `git-context.json`).

`capsule verify` checks entry safety, rejects `..` / absolute paths / symlinks / hardlinks / duplicates / decompression bombs, enforces major schema version compatibility, and checks sizes, SHA-256 digests, and the canonical digest without executing contents or extracting to disk.
