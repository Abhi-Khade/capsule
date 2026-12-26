# Capture Limitations (V1)

Capsule explicitly distinguishes what it observes from what it cannot guarantee:

1. **Non-interactive commands only:** V1 does not record a PTY. Interactive full-screen programs/editors may behave differently over pipes.
2. **Direct execution (no shell):** Shell operators (`&&`, `|`, globs, `$VAR`) are not interpreted unless you explicitly invoke a shell (e.g. `capsule run -- bash -lc '...'`).
3. **Process-group cleanup boundary:** Timeouts and forwarded signals target the supervised process group (`-pgid`). Descendants that detach into a new session or process group may escape cleanup.
4. **Best-effort `/proc` sampling:** Process observations use `sampled_best_effort` polling keyed by `(pid, start_ticks)`. Short-lived descendants may start and exit between samples, and restricted permissions/namespaces can hide entries.
5. **Resource measurement scope:** `wait4(rusage)` measures the waited root child process, not a guaranteed total across every descendant. Sampled RSS sums are labeled separately as estimates.
6. **Independent output streams:** `stdout.raw` and `stderr.raw` come from separate OS pipes; byte order is preserved within each stream, not totally ordered across both.
7. **Truncation:** When `--max-output` is exceeded, draining continues to avoid deadlock, but excess bytes are not stored and the stream is flagged `truncated`.
8. **Correlation ≠ causation:** `capsule diff` reports observed differences with evidence references and never claims a correlated change caused the outcome change.
9. **Workspace mutation attribution:** `workspace.json` records bounded before/after workspace state (skipping `.git`, `target`, `node_modules`, etc. by default). Without syscall tracing, Capsule does not attribute which specific child process caused a file change.
10. **Normalized diffs:** `--diff-mode normalized` masks volatile patterns (timestamps, UUIDs, `/tmp/...`, durations, and custom regexes) for comparison/clustering only; original `.raw` files are never altered.
11. **Repeated runs execute side effects:** `capsule repeat` runs only when explicitly invoked and executes the target command multiple times. Commands may mutate files, databases, or external services across attempts.
