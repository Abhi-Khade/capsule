# Capsule V1 — Product Requirements Document

**Provisional public name:** ProcSift  
**Internal project name:** Capsule  
**Product category:** Linux-native command execution evidence and comparison CLI  
**Document status:** Product and engineering specification  
**Document version:** 1.0  
**Prepared:** 27 December 2026  
**Implementation language:** Rust  
**Initial distribution model:** Open-core, local-first, open-source CLI and engine

> **Naming note:** This document uses `procsift` in CLI examples as a provisional executable name. The existing repository/project codename may remain `capsule` until a brand decision is made. ProcSift is not legally cleared: no obvious exact-match developer product surfaced in the open-web searches performed for this document, but domain registration, package namespaces, company names, and trademark registries must be checked independently before public launch.

---

## 1. Executive summary

ProcSift (internal codename Capsule) is a Linux-native command-line tool that captures what happened when a command ran, stores the evidence as a portable execution artifact, and compares two executions to explain their observable differences.

A developer should be able to wrap an existing command without changing the command itself:

```bash
procsift run -- npm run build
```

The tool supervises the command, preserves stdout and stderr as raw bytes, records its exit result and timing, collects selected host/environment/resource information, observes process activity within a clearly declared capture mode, and writes a versioned local artifact. The developer can then inspect it:

```bash
procsift inspect latest
```

Or compare two runs:

```bash
procsift diff <baseline-id> <candidate-id>
```

The comparison is the product's primary differentiator. It should identify differences in command identity, outcome, output, selected environment values, host fingerprint, process observations, and resource use. Reports must show the evidence supporting each finding and must not present an observed correlation as proven root cause.

The product is **not** a deterministic record/replay debugger, system-call tracer, sandbox, CI orchestrator, or general application observability platform in V1. It must state the limits of each capture rather than implying complete visibility.

### V1 product promise

**Capture a command. Keep the evidence. Compare it with another run. See what changed.**

### V1 success condition

A developer can run a command through ProcSift, obtain a durable and verifiable artifact without changing the command's arguments or working directory, inspect a clear report, and compare it with another artifact to identify actionable, evidence-backed differences.

---

## 2. Product definition

### 2.1 What ProcSift is

ProcSift is an execution evidence layer around ordinary Linux commands. It records a structured account of an execution rather than only returning a terminal exit code or leaving the developer to reconstruct context from scattered logs.

An execution record combines:

- **Command identity:** executable, resolved path when available, argument vector, working directory, and execution policy.
- **Outcome:** normal exit code, terminating signal, timeout/interruption state, and supervisor errors.
- **Output:** separate stdout and stderr streams preserved byte-for-byte within configured capture limits.
- **Timing:** wall-clock start/end timestamps and monotonic elapsed duration.
- **Process observations:** root process details and best-effort sampled observations of descendants while visible.
- **Resource observations:** CPU time and peak/resident memory observations where the Linux interfaces permit them.
- **Context:** kernel, distribution, architecture, selected environment metadata, and optional Git working-tree context.
- **Evidence integrity:** artifact schema, file sizes, SHA-256 hashes, capture mode, truncation flags, and completeness declarations.

The result is a local artifact that can be inspected, exported, verified, and compared without requiring a hosted account.

### 2.2 What problem it solves

Command-line work is often diagnosed through incomplete evidence. A command returns a non-zero status, a CI build differs from a local build, or a script behaves differently on two machines. The developer may have only a terminal scrollback, a CI log, a vague recollection of the environment, and a set of manual guesses.

Those sources often fail to answer basic questions consistently:

- Which executable actually ran?
- What exact arguments and working directory were used?
- Did the process exit normally, time out, or receive a signal?
- Did stdout or stderr change between attempts?
- Was a different executable resolved through `PATH`?
- Did the kernel, architecture, selected environment, or Git state differ?
- Did memory or CPU usage change materially?
- Were child processes observed, and how complete is that observation?
- Can the same evidence be sent to another developer without asking them to recreate the failure first?

ProcSift makes those facts inspectable and comparable.

### 2.3 Core use cases

1. **Local-versus-CI mismatch:** capture a local build and a CI-equivalent build artifact, then compare command context, output, environment, host facts, and resources.
2. **Intermittent command failure:** retain a failed test/build run with its exact output and metadata instead of relying on terminal scrollback.
3. **Regression investigation:** compare a known-good execution with a candidate execution and see changes in outcome, output, duration, resource use, or process observations.
4. **Process behavior inspection:** determine which directly observed or sampled processes were associated with a command and what could be measured about them.
5. **Portable bug reports:** export a self-contained artifact for a teammate or an issue tracker, with explicit privacy and redaction controls.
6. **Automation evidence:** use JSON reports and the child's exit status in scripts or CI without requiring a hosted service.

### 2.4 Product positioning

ProcSift sits between a plain shell invocation and a full observability or record/replay platform. It is intentionally focused on **command-level execution evidence**.

It should integrate with existing workflows rather than replace Bash, Zsh, Make, Cargo, npm, CI platforms, Sentry, Dagger, or debuggers.

**Positioning statement:** For Linux developers who need to understand why a command behaved differently, ProcSift captures structured execution evidence and compares runs in a local-first CLI. Unlike plain logs, it retains command, process, outcome, environment, and resource context in a portable artifact. Unlike full record/replay systems, it does not claim instruction-level deterministic replay.

---

## 3. Product principles

1. **Evidence before interpretation.** Every report statement must be traceable to a captured field, output range, event, or explicit aggregate.
2. **Unknown is not zero.** Missing, inaccessible, sampled, truncated, unsupported, and not-applicable values must remain distinguishable.
3. **No false completeness.** A sampled `/proc` process tree is not a complete process event trace. A captured stdout file is not a record of all system calls. A host fingerprint is not a reproducible environment.
4. **Preserve the command.** Do not silently rewrite arguments, inject a shell, alter the working directory, or change the environment policy.
5. **Local-first by default.** V1 stores data locally and performs no telemetry upload.
6. **Raw evidence remains raw.** Captured stdout/stderr are byte streams; text rendering is a view over those bytes, not a replacement for them.
7. **Fast path first.** The default capture mode should avoid ptrace, eBPF, root privileges, and unnecessary daemons.
8. **Machine-readable outputs are first-class.** JSON schemas and exit semantics are part of the product contract.
9. **Reports distinguish facts from hypotheses.** Diagnostics may suggest likely explanations but cannot claim causation from correlation alone.
10. **Safe failure handling.** A failure in the capture system must not silently leave a child process running or corrupt an already committed artifact.

---

## 4. Market and competitor analysis

The landscape contains products with overlapping parts of the problem, but they do not all solve the same job. The analysis below distinguishes direct technical overlap, adjacent products, public business models, and what can actually be verified about profitability.

### ReproZip

**Overlap:** Linux command tracing using `ptrace`, identification of files, binaries, dependencies and environment information, then packaging/unpacking for reproducible experiments. It is the closest conceptual competitor for execution capture and reproducibility.

**Commercial model / profitability visibility:** Open-source research/academic project; not a standalone public SaaS financial comparable.

**Implication:** Do not claim that command capture or dependency collection is unique. Differentiate with concise execution reports, run-to-run comparison, local developer ergonomics, and an honest capture-completeness model.

### rr

**Overlap:** Linux recording and deterministic replay of process/thread execution, with reverse debugging through GDB. It captures kernel inputs and nondeterministic effects needed for deterministic replay.

**Commercial model / profitability visibility:** Open-source project sponsored by Pernosco; not a conventional standalone SaaS financial comparable.

**Implication:** Do not compete on instruction-level replay in V1. Position ProcSift as lighter-weight execution evidence and comparison, not a replacement for rr.

### Dagger

**Overlap:** Programmable software delivery engine. Runs locally, in CI, or in the cloud; uses sandboxed functions, typed artifacts, caching, and an execution model that connects the sandbox, scheduler, runtime, and tracing.

**Commercial model / profitability visibility:** Open-source engine plus paid Dagger Cloud with usage-based resource pricing. Public profitability is not established by the reviewed sources.

**Implication:** Learn from local-first adoption and usage-based expansion. ProcSift should observe commands and compare outcomes, not become another pipeline engine or sandbox.

### Replay / Replay QA

**Overlap:** Replay's current public positioning is autonomous application testing: discover user journeys, run tests, record application behavior, and produce bug reports. Its earlier time-travel debugging product is useful historical context but should not be treated as its only current positioning.

**Commercial model / profitability visibility:** Public pricing has included free credits, individual/team tiers, and private-cloud options; current company profitability is not publicly established in the reviewed sources.

**Implication:** Focus on native command execution and Linux process evidence, not browser/session testing or autonomous QA. Avoid describing ProcSift as deterministic replay.

### Sentry

**Overlap:** Application error monitoring, distributed traces, logs, profiles, metrics, session replay, issue triage, and AI-assisted debugging. It provides application-level telemetry across many frameworks.

**Commercial model / profitability visibility:** Freemium plus team/business/enterprise subscriptions and usage-based telemetry. Public company financials do not establish current profitability.

**Implication:** Complement rather than replace Sentry. ProcSift records the command or job envelope before/around application telemetry and is useful for build, test, tooling, and environment-level failures.

### Datadog

**Overlap:** Broad enterprise observability and security platform across infrastructure, applications, logs, traces, metrics, and increasingly AI-assisted investigation.

**Commercial model / profitability visibility:** Public company; its Q3 2026 filing reports $1.2B quarterly revenue and $118.3M quarterly net income. Its Q3 2026 results announcement reports $75M GAAP operating income. This is verifiable profitability for the reported quarter, not proof that every competitor is profitable.

**Implication:** Do not attempt to out-platform Datadog. Keep ProcSift narrow, low-friction, local-first, and useful before a team adopts an observability platform.

### Runmark (runmark.live)

**Overlap:** Its public product documentation describes a local-first environment intelligence CLI with environment scans, snapshots, fingerprints, comparison, contracts, and diagnostic checks. This overlaps with environment snapshotting and semantic diff.

**Commercial model / profitability visibility:** Public project/product documentation; commercial profitability is not established by the reviewed material.

**Implication:** Treat environment fingerprinting as supporting context, not the whole product. ProcSift must capture actual command outcomes, output streams, process/resource observations, and execution artifacts.

### Runmark (runmark.dev)

**Overlap:** A separate product using the same name describes pull-request lineage and automatic grouping of code changes. It is not the same product as runmark.live, but it adds naming collision risk.

**Commercial model / profitability visibility:** Early-access positioning on the public website; profitability not established.

**Implication:** Avoid adopting the Runmark name.

### 4.1 What is actually known about competitor profitability

It is inaccurate to call all of the above “profitable competitors.” Datadog is public and reports positive GAAP operating income and net income in its Q3 2026 materials. Sentry, Dagger, and Replay are private in the reviewed sources; their profitability cannot be verified from those sources. ReproZip and rr are open-source/research or sponsored projects, not directly comparable standalone commercial businesses.

For product strategy, use competitor pricing and distribution models as evidence of monetization patterns, not as evidence of net profit:

- **Open-source plus cloud:** Dagger provides a useful example of giving developers a local engine and charging for managed collaboration/compute capabilities.
- **Freemium plus usage:** Sentry and Replay show how a free entry point can lead to paid collaboration, deeper functionality, and/or higher-volume usage.
- **Enterprise land-and-expand:** Datadog demonstrates the value of entering through a useful technical workflow and expanding into broad organizational observability.
- **Research/sponsored open source:** ReproZip and rr demonstrate that technically valuable open-source systems can be sustained through research, sponsorship, or a related commercial ecosystem.

### 4.2 ProcSift's defendable wedge

The wedge is not “we also capture executions.” It is the combined contract of:

1. A reliable and transparent command supervisor.
2. Byte-preserving output capture with bounded resource use.
3. Versioned, portable, integrity-checked execution artifacts.
4. An opinionated comparison engine that compares executions rather than only machines or source trees.
5. Reports that identify what changed, quantify where possible, and link every conclusion to evidence.
6. A local-first CLI that works before sign-in, CI integration, or cloud adoption.

### 4.3 Naming recommendation

**Recommended provisional public name: ProcSift.** It is more descriptive and more specific to process/execution analysis than Capsule. The exact-name open-web searches performed for this PRD did not surface an obvious established developer product named ProcSift. This is not proof that the name is available.

**Why not Capsule as the public brand:** public search results show multiple existing uses, including a Rust networking framework/crate, a CLI for inspecting AI coding-session logs, a file-transfer product with a CLI, and another command-line product that uses `capsule` to build, publish, install, and run application bundles. The latter is a direct executable-name collision risk. These create search, package, and trademark confusion even if no one product is identical to ProcSift.

Before adopting ProcSift, perform a proper clearance process for:

- Exact and confusingly similar marks in India and target sales regions.
- Software and hosted-service classifications relevant to the product.
- Domain availability and ownership (`.com`, `.dev`, and suitable alternatives).
- GitHub organization/repository namespace, crates.io crate/binary names, package-manager names, and social handles.
- Similar-sounding names and existing company/product use, not just exact spelling.

The IP India public trademark search, WIPO Global Brand Database, and USPTO trademark search are starting points; registry coverage and legal review are still required. If ProcSift fails clearance, retain Capsule as a private codename and select a separately cleared coined name rather than forcing a near-identical variation.

---

## 5. Target users and jobs to be done

### Primary users

- Linux application developers who run builds, tests, migrations, compilers, package managers, and scripts locally.
- Rust, C/C++, Go, Python, Node.js, and systems developers who need command/process-level diagnostics.
- CI/CD and DevOps engineers investigating local-versus-runner differences.
- Open-source maintainers who need portable, reproducible bug evidence without asking reporters to provide screenshots or terminal scrollback.

### Secondary users

- Research and data engineering teams that need structured records of command-line experiments.
- Build tooling authors and test infrastructure engineers.
- Platform teams that want a lightweight evidence artifact before adopting a full observability stack.

### Jobs to be done

- “When a command fails, preserve enough context that I can inspect it after the terminal session is gone.”
- “When two runs behave differently, show me the concrete differences without making me manually diff several log files.”
- “When I send a failure to a teammate, give them one artifact with the evidence and the limits of that evidence.”
- “When the command runs in CI, give my automation structured output and preserve the command's real exit status.”

---

## 6. Product goals and non-goals

### V1 goals

- Capture a non-interactive Linux command with correct argument semantics and child exit behavior.
- Preserve stdout and stderr independently as raw byte streams.
- Record timestamps, duration, command metadata, outcome, selected environment/host facts, and resource observations.
- Observe the root process and best-effort process descendants without pretending sampling is complete tracing.
- Persist executions locally as versioned, immutable artifacts.
- Inspect individual artifacts with clear text and JSON reports.
- Compare two artifacts and report differences across the dimensions defined in this PRD.
- Export and verify artifacts.
- Provide privacy controls and transparent capture-completeness reporting.
- Work without a cloud account, telemetry service, or elevated privileges for the default capture mode.

### Explicit non-goals for V1

- Deterministic record/replay or reverse debugging.
- Complete system-call tracing or syscall-level causality.
- Guaranteed discovery of every short-lived descendant process.
- Filesystem access tracing, full dependency packaging, or automatic environment reconstruction.
- Sandboxing, container orchestration, namespace isolation, or security containment.
- A hosted dashboard, team workspace, cloud sync, SaaS account, or central server.
- Replacing CI systems, Dagger, Sentry, Datadog, GDB, rr, or ReproZip.
- Windows/macOS support in the first release.
- AI-generated root-cause conclusions. V1 diagnostics are deterministic, rule-based, and evidence-linked.
- A full-screen TUI or graphical dashboard. Terminal reports and machine-readable output are the priority.

---

## 7. Supported platform and execution contract

### 7.1 V1 platform

- Linux only.
- Primary supported architecture: x86_64.
- aarch64 support should be enabled only after the supervisor, resource metrics, and process parsing pass the same acceptance suite.
- Work on common systemd-based distributions and Arch Linux without requiring a system daemon.
- Default operation must not require root, `CAP_SYS_PTRACE`, or a custom kernel module.
- `/proc` must be mounted for process observation; if it is unavailable or restricted, core command capture must still work and the report must mark process observation unavailable.

### 7.2 Command semantics

The CLI must treat everything after `--` as the executable and its argument vector. It must invoke the executable directly and must not inject a shell or reinterpret quoting, pipes, globs, redirects, or variable expansion.

Examples:

```bash
procsift run -- cargo test --workspace
procsift run -- python3 script.py "argument with spaces"
procsift run -- sh -lc 'make test && make package'
```

The final example explicitly asks the user's shell to interpret a command string. ProcSift itself must not do so.

The child's working directory and inherited environment must remain unchanged unless the user explicitly supplies ProcSift options to modify them. A missing executable, permission error, or invalid working directory must produce a clear supervisor error and a conventional non-zero CLI status.

### 7.3 Interactive commands

V1 is optimized for non-interactive build/test/script commands. Pipe capture changes the child's terminal relationship. Interactive full-screen programs, terminal editors, and programs requiring a controlling TTY are not guaranteed to behave correctly. The CLI must detect an interactive TTY request where possible and warn or fail clearly rather than silently presenting itself as a PTY recorder. PTY support is a separate capability and must not be implied by V1.

---

## 8. V1 functional requirements

Priority definitions: **P0** = required for a V1 release; **P1** = included when it does not weaken P0 reliability; **Later** = deliberately excluded from V1.

### 8.1 Command execution supervisor — P0

**Purpose:** Launch and supervise the requested command without altering its semantics.

Requirements:

- Accept an executable and exact argument vector after `--`.
- Support explicit working directory, environment overrides, environment clearing, and inherited environment.
- Create a distinct process group for the supervised command where supported.
- Capture process ID, start and end wall-clock timestamps, monotonic duration, exit code, and terminating signal when available.
- Handle missing executables, permission failures, invalid working directories, and spawn failures distinctly.
- Support a configurable timeout.
- On timeout, send a graceful termination signal to the supervised process group, wait for a configurable grace interval, then force-kill the group if required.
- Forward Ctrl-C/SIGINT and SIGTERM to the supervised process group and wait for termination/cleanup.
- Preserve the child's exit code as the CLI exit code for normal exits. Record signal termination separately and use documented shell-compatible exit mapping for the CLI process.
- Keep capture failures distinct from child command failures.
- Ensure that pipe-reader errors, artifact-write failures, and supervisor interruption do not silently orphan the direct child.

**Acceptance criteria:**

- Arguments containing spaces, quotes, Unicode, leading dashes, and empty strings arrive unchanged.
- A successful child produces a successful ProcSift result and CLI exit status 0.
- A child exiting non-zero produces that exit status from the CLI and records the exact code.
- Missing executable and permission errors are distinguishable.
- Timeout and Ctrl-C are recorded with distinct termination reasons.
- The supervisor does not call multiple competing wait mechanisms for the same PID.

### 8.2 Output capture and stream integrity — P0

**Purpose:** Preserve exactly what the child writes while avoiding pipe deadlocks and unbounded memory use.

Requirements:

- Capture stdout and stderr independently.
- Read both pipes concurrently; never read one stream to completion before draining the other.
- Stream data to files in fixed-size chunks. Do not buffer all output in RAM.
- Preserve raw bytes, including non-UTF-8 output, NUL bytes, and control characters.
- Optionally tee output to the user's terminal while capturing it.
- Maintain separate byte counts and SHA-256 hashes for stdout and stderr.
- Support a configurable per-stream or combined capture limit. When a limit is reached, continue draining pipes to prevent deadlock, stop storing excess bytes according to the configured policy, and set an explicit `truncated` flag with observed-versus-stored byte counts.
- A reader or writer failure must trigger a controlled supervisor error and process cleanup.
- Text display must use safe decoding with invalid-byte replacement; it must never alter the stored original bytes.
- Do not claim a total cross-stream order between stdout and stderr. The two streams are separate OS pipes; each stream's byte order is preserved independently.

**Acceptance criteria:**

- Large simultaneous stdout/stderr output completes without deadlock.
- Binary output is preserved byte-for-byte in the artifact.
- Output hashes reproduce from the stored files.
- Capture-limit behavior is explicit and the child is still drained after storage stops.
- Terminal display does not corrupt stored output.

### 8.3 Process observation — P0

**Purpose:** Add useful process context while clearly describing the limits of Linux `/proc` sampling.

Requirements:

- Record the root process PID, parent PID, executable path where available, command line where safely readable, process state, and process start identity.
- Sample visible descendants from `/proc` at a configurable interval while the root command is active.
- Associate observations using PID plus process start identity to reduce PID-reuse ambiguity.
- Record observed process count, sampled PIDs, parent/child relationships, first/last observed times, and any access failures.
- Store the observation mode as `sampled_best_effort`.
- Mark potential gaps: short-lived processes can start and exit between samples; processes can change parent, namespaces, or process group; permission restrictions can hide data.
- Do not describe the result as a complete process tree or event trace.
- On timeout or signal forwarding, use the supervised process group as the control boundary where supported.

**Acceptance criteria:**

- A normal child process visible during sampling appears in the observation data.
- An inaccessible or vanished PID does not crash the capture.
- The report states sampling interval and completeness limitations.
- Tests verify PID reuse handling and race-tolerant parsing of `/proc` entries.

### 8.4 Resource observations — P0

**Purpose:** Show whether the execution used materially different resources.

Requirements:

- Capture elapsed wall time.
- Capture CPU time and peak resident memory for the root process when supported by the chosen wait/resource backend.
- Sample resident memory and CPU counters for visible processes where practical.
- Preserve units in the schema (bytes, nanoseconds/milliseconds, CPU time units) and normalize them at the API boundary.
- Record sample interval and the origin of each metric.
- Distinguish a measured maximum from a sampled estimate.
- Missing metrics must be `null`/unknown, not zero.
- Expose optional I/O counters only when the kernel provides a clear and tested source.

**Acceptance criteria:**

- Units and sources are documented.
- Unsupported metrics are absent/unknown rather than fabricated.
- Repeated runs produce internally consistent timing and resource records.

### 8.5 Environment and host context — P0

**Purpose:** Explain relevant host differences without turning the artifact into a secret dump.

Required host fields:

- OS family and distribution identifier/version when discoverable.
- Kernel release and architecture.
- CPU model/feature summary where safely available.
- libc/runtime details where reliably discoverable.
- A local pseudonymous host identifier generated by ProcSift, not a hardware serial number.
- Working directory and executable resolution facts.

Environment requirements:

- Record environment policy: inherited, cleared, or explicit overrides.
- By default, record only selected environment variable names and presence/absence, not arbitrary values.
- Support an explicit allowlist of variables whose values may be captured.
- Apply configurable secret-name detection and redaction to known credential-like names.
- Redacted values must not be recoverable from the artifact.
- Do not upload environment data; V1 is local-only.
- Record whether environment capture was complete, partial, redacted, or disabled.

Optional Git context:

- Detect whether the working directory belongs to a Git worktree.
- If enabled, capture commit ID, branch name, dirty/clean state, and a concise diff summary.
- Do not store the full patch by default.
- Allow Git context capture to be disabled.

**Acceptance criteria:**

- No arbitrary environment value is written by default.
- Secret-like variables are redacted even if a user allowlists a broad set, unless the user explicitly overrides the safety control.
- Git context failures do not fail command execution.

### 8.6 Versioned execution artifacts — P0

**Purpose:** Make each execution durable, portable, inspectable, and integrity-checkable.

Artifact requirements:

- Unique execution ID (UUID).
- Explicit schema version and producer version.
- `manifest.json` containing command, outcome, timing, host, environment policy, process/resource summaries, output metadata, capture mode, completeness, and artifact file hashes.
- `stdout.raw` and `stderr.raw` for raw captured streams.
- `events.jsonl` for lifecycle and observer events.
- Optional metadata files for Git context or other observers.
- Stable relative file paths inside the artifact.
- SHA-256 checksums for payload files and a canonical artifact digest over the sorted file path/hash/size list.
- A `complete`, `partial`, or `failed` artifact state.
- A reason list for partial artifacts (timeout, process exit before observer finish, disk error, unsupported source, capture limit, interrupted supervisor, etc.).

Storage requirements:

- Use the XDG data directory (`$XDG_DATA_HOME/capsule` or `~/.local/share/capsule`).
- Use restrictive file permissions by default (`0700` directories and `0600` data files on Unix).
- Write to a sibling staging directory (`executions/.tmp-<uuid>/` with `manifest.partial.json`), flush and `fsync` files, validate the manifest and hashes, `fsync` the staging directory, atomically rename to `executions/<uuid>/`, then `fsync` the `executions/` parent directory.
- Keep SQLite (`capsule.db`) as a rebuildable index, not the sole source of truth.
- Never silently delete abandoned `.tmp-<uuid>/` directories on startup; detect and report recoverable incomplete captures.
- If the index is lost or corrupted, rebuild it from valid artifact manifests.
- A crash must leave either a committed artifact or a clearly marked recoverable/incomplete temporary artifact, not a silently corrupted record.
- Export a portable `.cap` archive (tar + zstd or equivalent) with path traversal protections.

**Acceptance criteria:**

- An artifact can be moved to another machine and inspected without needing the original SQLite database.
- `verify` detects modified/missing payload files.
- Unknown major schema versions are rejected with a clear compatibility error.
- Index rebuild recreates metadata from valid local artifacts.

### 8.7 Inspection and reporting — P0

**Purpose:** Make the evidence understandable directly in the terminal and usable by automation.

`inspect` must include:

- Execution ID and capture state.
- Command and redacted argument list.
- Resolved executable path and working directory.
- Exit code, signal, timeout/interruption state.
- Start time and elapsed duration.
- Stdout/stderr stored and observed byte counts, hashes, and truncation state.
- Host/environment summary and privacy flags.
- Process observations and sampling completeness.
- Resource metrics with units and source labels.
- Artifact integrity status.
- Clear next actions such as view stdout/stderr, compare, export, or verify.

Output formats:

- `text` (default for terminals): compact summary first, then sections.
- `json`: stable versioned machine-readable report.
- `ndjson`: one JSON object per event/finding where streaming use is needed.
- Disable ANSI color automatically when output is not a TTY or `NO_COLOR` is set.

Output display options:

- Show output previews with configurable byte/line limits.
- `--stdout` and `--stderr` to display captured streams.
- `--raw` to write exact binary output to stdout only when explicitly requested.
- Never mix machine-readable JSON with incidental status messages on stdout; diagnostics go to stderr.

### 8.8 Execution comparison / diff engine — P0

**Purpose:** Turn two artifacts into a clear, structured explanation of observable differences.

Comparison dimensions:

1. **Command identity:** executable path, argument vector (after redaction), working directory, environment policy.
2. **Outcome:** success/failure, exit code, signal, timeout/interruption.
3. **Timing:** elapsed-time delta in absolute and percentage terms.
4. **Output:** stdout and stderr hashes, byte counts, text/binary classification, line-oriented diff when safe and within limits.
5. **Host:** OS, kernel, architecture, CPU summary, local host identifier.
6. **Environment:** changed keys, presence/absence changes, allowlisted value differences where captured.
7. **Process observations:** observed PIDs/executable names/relationships/count deltas with completeness caveat.
8. **Resources:** CPU time, peak memory, sampled memory, and available I/O metrics.
9. **Git context:** commit, branch, dirty state, and diff summary when enabled.
10. **Capture integrity:** artifact completeness, truncation, unsupported sources, and verification results.

Diff requirements:

- Compare immutable artifacts, not live process state.
- Identify unchanged sections explicitly.
- Distinguish `changed`, `unchanged`, `unknown`, and `not_comparable` states.
- Compare raw stream hashes first. Generate text diffs only when both streams decode safely enough and remain under configured limits.
- For binary or large output, report byte count, hash change, and a safe bounded preview; do not load unlimited output into memory.
- Show the evidence and source artifact IDs for every finding.
- Do not label a timing delta as a performance regression solely because it is slower. Report measured delta; regression severity requires configurable thresholds or an explicit baseline policy.
- A comparison involving partial artifacts must prominently show the affected dimensions and lower the confidence of any conclusion dependent on them.
- Output stable JSON for CI and scripting.

Suggested diagnostic finding codes:

- `OUTCOME_CHANGED`
- `EXIT_CODE_CHANGED`
- `TERMINATION_SIGNAL_CHANGED`
- `TIMEOUT_CHANGED`
- `EXECUTABLE_RESOLUTION_CHANGED`
- `ARGUMENTS_CHANGED`
- `WORKING_DIRECTORY_CHANGED`
- `STDOUT_CHANGED`
- `STDERR_CHANGED`
- `ENVIRONMENT_KEYS_CHANGED`
- `HOST_KERNEL_CHANGED`
- `ARCHITECTURE_CHANGED`
- `PROCESS_OBSERVATION_CHANGED`
- `CPU_TIME_CHANGED`
- `PEAK_MEMORY_CHANGED`
- `GIT_REVISION_CHANGED`
- `CAPTURE_INCOMPLETE`
- `ARTIFACT_INTEGRITY_FAILED`

### 8.9 Deterministic diagnostic rules — P0

The diagnostics layer should apply transparent rules over the normalized diff. It must not rely on an AI service.

Examples:

- Same command but changed exit code + changed stderr: report a failed outcome with the relevant stderr diff.
- Same command but different resolved executable: report `EXECUTABLE_RESOLUTION_CHANGED` and show both paths.
- Different environment key presence or allowlisted value: identify the specific key only if it is safe to show; otherwise display redacted metadata.
- Same successful outcome but materially different resource metrics: report the measured delta, not an asserted cause.
- Different kernel/architecture: report host context mismatch, but do not automatically claim it caused the failure.
- Truncated stdout/stderr: say the output comparison is incomplete.
- Sampled process tree: say that process differences are limited to observed samples.

Each finding must include:

- Stable finding code.
- Severity (`HIGH`, `MEDIUM`, `INFO`). Severity describes the importance of a finding, not confidence in its explanation.
- Short explanation.
- Evidence references (field names, artifact IDs, byte ranges, line ranges, event sequence numbers, or metrics).
- Confidence label (`directly_observed`, `derived`, or `hypothesis`).
- Any capture limitation that affects the conclusion.

### 8.10 Local query, export and verification commands — P0

- `list`: enumerate stored executions, with filters for status, time, command, and tags.
- `inspect`: view one execution.
- `diff`: compare two executions.
- `export`: create a portable artifact archive.
- `verify`: check artifact structure and hashes.
- `doctor`: validate OS/kernel support, `/proc` availability, storage writability, disk space, and database/index health.
- `config show`: display effective configuration with secrets redacted.

### 8.11 Configuration and retention — P1

- TOML configuration under `$XDG_CONFIG_HOME/capsule/config.toml` or `~/.config/capsule/config.toml`.
- CLI flags override config file values.
- Environment variables may override non-secret operational settings using a documented prefix.
- Configure output limits, sampling interval, timeout, termination grace period, default output format, environment allowlist, redaction rules, Git context, and retention policy.
- Provide `prune` with dry-run and explicit confirmation before deleting stored execution artifacts.
- Do not automatically delete artifacts without an explicit configured retention policy.

---

## 9. CLI surface and user flows

The CLI is the primary product interface. The report output, command semantics, exit behavior, and artifact model deserve more attention than visual presentation.

### 9.1 Proposed command grammar

```text
procsift run [OPTIONS] -- COMMAND [ARGS...]
procsift list [OPTIONS]
procsift inspect <EXECUTION_ID|latest> [OPTIONS]
procsift diff <BASELINE_ID> <CANDIDATE_ID> [OPTIONS]
procsift export <EXECUTION_ID> --output <FILE.cap> [OPTIONS]
procsift verify <ARTIFACT_OR_ARCHIVE>
procsift doctor [OPTIONS]
procsift config show
procsift prune [OPTIONS]
procsift version
```

### 9.2 `run` options

Recommended V1 options:

- `--cwd <PATH>` — working directory.
- `--timeout <DURATION>` — execution timeout.
- `--env KEY=VALUE` — explicit environment override; repeatable.
- `--clear-env` — start with a cleared environment before explicit overrides.
- `--label <TEXT>` — human-readable label.
- `--tag <KEY=VALUE>` — repeatable metadata tags.
- `--max-output <SIZE>` — output capture limit.
- `--no-tee` — do not mirror streams to the terminal.
- `--env-allow <NAME>` — explicitly allow a safe environment value for capture.
- `--no-git-context` — disable Git metadata collection.
- `--format text|json` — final execution summary format.

The exact option names may be refined, but the behavioral contract must remain stable.

### 9.3 Example primary flow

```bash
# Capture an execution
procsift run -- cargo test --workspace

# Inspect the most recent execution
procsift inspect latest

# Compare a baseline with a candidate
procsift diff 01J...BASE 01J...CANDIDATE

# Export evidence to share
procsift export 01J...CANDIDATE --output ./test-failure.cap

# Verify an exported artifact
procsift verify ./test-failure.cap
```

### 9.4 Example text report (illustrative)

```text
Execution: 01J...CANDIDATE
Status:    FAILED (exit code 101)
Command:   cargo test --workspace
Directory: /work/project
Duration:  12.84 s

OUTPUT
  stdout:  18.4 KiB stored / 18.4 KiB observed
  stderr:  3.1 KiB stored / 3.1 KiB observed
  hashes:  verified

PROCESS OBSERVATION
  root PID: 24108
  observed processes: 4
  mode: sampled_best_effort (250 ms interval)

RESOURCES
  root peak RSS: 482 MiB (source: wait/resource backend)
  root CPU time: 8.31 s

CAPTURE QUALITY
  artifact: complete
  stdout/stderr: complete
  process tree: sampled; short-lived descendants may be missed
  environment values: redacted by policy

NEXT
  procsift inspect 01J...CANDIDATE --stderr
  procsift diff <baseline-id> 01J...CANDIDATE
```

The numbers above are examples only; they are not performance claims or measured results.

### 9.5 Example diff report (illustrative)

```text
Comparison: BASELINE -> CANDIDATE
Result:     OUTCOME CHANGED

1. EXIT_CODE_CHANGED  [HIGH]  directly_observed
   baseline: 0
   candidate: 101
   evidence: manifest.outcome.exit_code

2. STDERR_CHANGED  [MEDIUM]  directly_observed
   baseline: 1.2 KiB
   candidate: 3.1 KiB
   evidence: stderr diff, candidate bytes 0..3174

3. HOST_KERNEL_CHANGED  [INFO]  directly_observed
   baseline: Linux x.y
   candidate: Linux x.z
   evidence: host.kernel_release

4. PEAK_MEMORY_CHANGED  [INFO]  derived
   baseline: 410 MiB
   candidate: 482 MiB
   delta: +72 MiB (+17.6%)
   evidence: resource.peak_rss_bytes

INTERPRETATION
  The candidate failed and emitted different stderr. The kernel and peak
  memory also differ. These are correlated observations, not proof that the
  kernel change caused the failure.

CAPTURE LIMITS
  Process activity was sampled; short-lived processes may be absent.
```

### 9.6 Exit-code contract

- On normal child exit, ProcSift exits with the child's exit code.
- On launch failure, use documented command-not-found/permission mappings consistent with common shell conventions.
- On timeout, use a dedicated documented status (recommended 124).
- On SIGINT, use the conventional interrupted status (recommended 130) after forwarding the signal and cleaning up.
- On ProcSift internal failure, use a separate documented status range and print the detailed error to stderr.
- The JSON report must separately identify `child_exit_code`, `termination_reason`, and `procsift_error`; a single CLI status is not enough to explain the outcome.

---

## 10. Internal architecture

### 10.1 Architectural rules

- CLI parsing and terminal formatting must not own execution or persistence logic.
- The core domain types must not depend on Clap, terminal colors, SQLite, or filesystem path conventions.
- The supervisor owns process lifecycle and pipe draining.
- Observers collect facts and report their own capability/completeness.
- The artifact layer converts events and results into versioned, durable records.
- The comparison engine consumes normalized artifacts and produces a structured diff model.
- Renderers serialize the same report model into text, JSON, and NDJSON; renderers must not invent diagnostic facts.
- Storage is local and replaceable behind a repository abstraction.

### 10.2 Logical architecture

```text
CLI (clap)
  |
  v
Application / Use-case layer
  |-- RunExecution
  |-- InspectExecution
  |-- CompareExecutions
  |-- ExportArtifact
  |-- VerifyArtifact
  |
  +--> Execution Core / Domain
         |-- ExecutionRequest + policy validation
         |-- Execution lifecycle state machine
         |-- Event model + completeness model
         |
         +--> Linux Supervisor
         |      |-- process launcher / process group
         |      |-- stdout reader + stream writer
         |      |-- stderr reader + stream writer
         |      |-- timeout + signal coordinator
         |      +-- wait/status collector
         |
         +--> Observers
         |      |-- host/environment observer
         |      |-- procfs process sampler
         |      |-- resource observer
         |      +-- optional Git observer
         |
         +--> Artifact Engine
         |      |-- event normalization
         |      |-- manifest builder
         |      |-- checksum/digest builder
         |      +-- schema validation
         |
         +--> Local Storage
         |      |-- immutable artifact directories
         |      |-- SQLite metadata index
         |      +-- archive import/export
         |
         +--> Diff Engine
         |      |-- artifact compatibility checks
         |      |-- semantic comparison
         |      |-- deterministic diagnostic rules
         |      +-- structured DiffReport
         |
         +--> Renderers
                |-- terminal text
                |-- JSON
                +-- NDJSON
```

### 10.3 Suggested Rust workspace

Start with a small workspace and add crates only when the boundary becomes useful:

```text
capsule/
├── Cargo.toml
├── Cargo.lock
├── LICENSE
├── README.md
├── crates/
│   ├── capsule-cli/
│   │   └── src/{main.rs,cli.rs,commands/}
│   ├── capsule-core/
│   │   └── src/{lib.rs,execution.rs,events.rs,diff.rs,config.rs,error.rs,report.rs,paths.rs}
│   └── capsule-supervisor/
│       └── src/{lib.rs,launcher.rs,streams.rs,signals.rs,wait.rs}
├── crates-later/
│   ├── procsift-observer/
│   ├── procsift-artifact/
│   └── procsift-storage/
├── tests/
│   ├── fixtures/
│   └── integration/
└── docs/
    ├── architecture.md
    ├── artifact-format.md
    ├── security.md
    └── capture-limitations.md
```

The `crates-later` directory is a conceptual list, not a required literal directory. Do not create empty abstractions prematurely. The first implementation can keep artifact and storage modules within `procsift-core` until the APIs stabilize.

### 10.4 Core domain contracts

Illustrative domain types:

```rust
struct ExecutionRequest {
    id: Uuid,
    program: OsString,
    args: Vec<OsString>,
    working_directory: PathBuf,
    environment: EnvironmentPolicy,
    timeout: Option<Duration>,
    output_limit: OutputLimit,
    label: Option<String>,
    tags: BTreeMap<String, String>,
}

struct ExecutionResult {
    id: Uuid,
    outcome: ExecutionOutcome,
    timing: TimingRecord,
    output: OutputRecord,
    process_observation: ProcessObservationSummary,
    resources: ResourceRecord,
    completeness: CaptureCompleteness,
}

enum ExecutionOutcome {
    Exited { code: i32 },
    Signaled { signal: i32, core_dumped: Option<bool> },
    TimedOut,
    Interrupted { signal: i32 },
    LaunchFailed { kind: LaunchFailureKind },
    SupervisorFailed { kind: SupervisorFailureKind },
}

enum EnvironmentPolicy {
    Inherit,
    Clear,
    Explicit(BTreeMap<OsString, OsString>),
}
```

Types should preserve operating-system strings as `OsString`/raw OS bytes where necessary. A `String`-only command model can corrupt or reject non-UTF-8 arguments on Unix. The serialized schema should represent non-UTF-8 values safely, for example as tagged UTF-8 or base64 byte values, with terminal display using escaped/lossy output.

### 10.5 Supervisor execution model

1. Validate request and output policy.
2. Create a temporary artifact directory and open output files with restrictive permissions.
3. Snapshot pre-execution host/environment/Git context.
4. Spawn the requested executable directly with stdout and stderr piped and stdin inherited according to policy.
5. Place the child in a dedicated process group so signals/timeouts can be forwarded to the group.
6. Start independent stdout and stderr drainers. Each drainer reads fixed-size buffers and streams bytes to its output file; optional tee writes the same bytes to the appropriate parent stream.
7. Start observers. The process sampler records best-effort `/proc` snapshots at the configured interval. Resource observations record their source and sampling resolution.
8. Coordinate child completion, timeout, external signals, observer shutdown, and reader errors.
9. On timeout or interruption, signal the process group, wait the grace interval, and escalate to SIGKILL if necessary.
10. Collect final status and metrics through one authoritative wait/reap path.
11. Flush/sync output files, finalize hashes, write the manifest and event log, and validate the artifact.
12. Atomically commit the artifact and update the SQLite index.
13. Render the final report and return the mapped CLI exit status.

Reader threads must not write to an unbounded in-memory channel. If a shared event writer is used, use bounded backpressure and define behavior when it is full. Output bytes should stream directly to their files; the event log should record lifecycle and output summary facts rather than one event per tiny read chunk by default.

### 10.6 Linux implementation choices

- **Process launch:** `std::process::Command` with Unix `CommandExt` for process-group setup and explicit stdio configuration.
- **Signal handling:** a safe signal-notification mechanism (for example `signal-hook` or `signalfd`); avoid doing complex work inside an asynchronous signal handler.
- **Process lifecycle:** one authoritative wait/reap mechanism. If using `wait4` for `rusage`, do not also call `Child::wait()` for the same PID.
- **Process observation:** read `/proc/<pid>/stat`, `/status`, `/cmdline`, and `/exe` defensively. Treat process disappearance, permission denial, and parse failures as ordinary observer outcomes.
- **Identity/race control:** include PID plus process start ticks or equivalent identity fields; PID alone is not a durable identity.
- **Resources:** use documented kernel counters and label sampled estimates separately from wait-derived maxima.
- **No V1 ptrace:** avoid `ptrace`, eBPF, privileged tracing, and custom kernel modules in the default mode.

### 10.7 Artifact pipeline and storage

Recommended local layout:

```text
$XDG_CONFIG_HOME/capsule/
└── config.toml

$XDG_DATA_HOME/capsule/
├── capsule.db
└── executions/
    ├── .tmp-<execution-uuid>/
    │   ├── manifest.partial.json
    │   ├── stdout.raw
    │   ├── stderr.raw
    │   └── events.jsonl
    └── <execution-uuid>/
        ├── manifest.json
        ├── stdout.raw
        ├── stderr.raw
        ├── events.jsonl
        ├── git-context.json       # optional
        └── checksums.json

$XDG_CACHE_HOME/capsule/
└── temporary/
```

The SQLite index is a performance aid for `list` and query operations. The manifest and artifact payload are authoritative. A repair command must be able to rebuild index rows from valid artifacts.

The archive must have a documented format, schema version, safe extraction rules, and deterministic file naming. `verify` confirms structure and hashes; it does not prove that the artifact came from a trusted producer unless a future signing mechanism is added. V1 must not claim authenticity or tamper-proof provenance.

### 10.8 Event model

Use an append-only JSONL event stream with a monotonically increasing sequence number and monotonic timestamp offset from execution start. Suggested event types:

- `ExecutionStarted`
- `ProcessStarted`
- `ProcessObserved`
- `StdoutSummary`
- `StderrSummary`
- `ResourceSample`
- `SignalForwarded`
- `ExecutionTimedOut`
- `ProcessExited`
- `ExecutionFinished`
- `CaptureWarning`
- `CaptureFailed`

The event log is a record of what ProcSift observed. It is not necessarily a complete record of all operating-system events. The manifest is the normalized summary; it should be possible to validate/rebuild summary fields from the event stream and payload metadata where applicable.

### 10.9 Diff engine internals

The diff engine should be pure with respect to input artifacts: no shell commands, network calls, or mutation of stored evidence.

Recommended pipeline:

1. Validate both artifacts and schema compatibility.
2. Load summary metadata and payload hashes.
3. Build a normalized comparison model with explicit comparison states.
4. Compare scalar fields and maps.
5. Compare output hashes and byte counts; generate bounded line diffs for suitable text data.
6. Compare process/resource observations while carrying each observation's sampling/measurement metadata.
7. Run deterministic finding rules.
8. Build one `DiffReport` containing facts, derived deltas, hypotheses, and limitations.
9. Render the same report to text or JSON.

A diagnostic rule must not inspect only rendered terminal strings. It should operate on typed facts, and the renderer should only format the resulting report.

---

## 11. Artifact schema requirements

The manifest must be versioned and should include at least the following logical fields:

```text
schema_version
producer
execution_id
created_at
command
  executable_requested
  executable_resolved
  argv[]
  working_directory
  environment_policy
outcome
  kind
  exit_code?
  signal?
  timed_out
  interrupted?
timing
  started_at
  ended_at
  duration_ns
host
  os
  distribution?
  kernel_release
  architecture
  cpu_summary?
  host_id
process_observation
  mode
  sampling_interval_ms?
  root_process
  observed_processes[]
  completeness
resources
  root_cpu_time_ns?
  root_peak_rss_bytes?
  sampled_process_metrics[]
  sources
output
  stdout_path
  stderr_path
  stdout_observed_bytes
  stdout_stored_bytes
  stdout_sha256
  stdout_truncated
  stderr_observed_bytes
  stderr_stored_bytes
  stderr_sha256
  stderr_truncated
context
  environment_metadata
  git_context?
artifact
  state
  file_hashes
  canonical_digest
  warnings[]
  limitations[]
```

Schema design rules:

- Use `null` for unknown/unsupported values and explicit booleans/enums for known absence.
- Keep units in field names or typed wrappers.
- Keep wall-clock timestamps separate from monotonic durations.
- Preserve platform-specific values without assuming UTF-8.
- Include producer and schema versions independently.
- Define forward/backward compatibility rules before external integrations depend on the format.
- Never silently reinterpret a missing field as zero or false.

---

## 12. Report quality requirements

Reports are the primary user-facing value. A correct but noisy report is not sufficient.

### Every report must answer

1. What command was executed?
2. Did it succeed, fail, time out, or get interrupted?
3. What was captured and where is it stored?
4. What differs from the selected baseline?
5. Which differences are most relevant to the changed outcome?
6. What evidence supports each statement?
7. What could not be observed?
8. What should the developer inspect next?

### Reporting rules

- Put the outcome and the most consequential differences first.
- Avoid dumping every metadata field by default; provide detail sections and JSON for exhaustive data.
- Use stable finding codes, not only prose labels.
- Prefer concise numbers with units and explicit deltas.
- Do not use a generic “root cause found” label unless the cause is directly established by captured evidence.
- Label correlation-based explanations as hypotheses.
- Show completeness warnings before or adjacent to findings that depend on incomplete data.
- Never hide truncated output or failed observer status.
- Ensure the JSON report has a documented schema version.

---

## 13. Security, privacy, and data handling

Execution artifacts may contain proprietary source paths, command arguments, tokens printed by child processes, internal hostnames, and other sensitive data. Treat them as sensitive local files.

### Required controls

- No network upload or telemetry in V1.
- Private directory and file permissions by default.
- No arbitrary environment-value capture by default.
- Configurable argument redaction for common secret flags and user-supplied patterns.
- Redaction metadata records that a field was redacted; it must not store the original value in a hidden side channel.
- Output files are raw evidence. Warn that programs may print secrets; provide an option to disable output capture or cap it.
- Export must show the files and data categories being included and support explicit redaction/omission rules.
- Verify/import must reject path traversal, symlinks escaping the extraction root, duplicate paths, unsupported compression bombs, and unreasonable declared sizes.
- Do not execute commands or scripts embedded in imported artifacts.
- Do not treat artifact hashes as a signature or identity guarantee.
- Error messages and logs from ProcSift must not print environment values or secret-bearing arguments.

### Threat model

V1 protects against accidental data exposure, malformed artifacts, path traversal, common secret leakage, and ordinary process-supervision failures. It is not a sandbox and does not protect the host from a malicious command being executed. A command run through ProcSift executes with the invoking user's privileges.

### Privacy defaults

- Local-only storage.
- No hostname unless explicitly enabled; use a generated local host identifier.
- Environment names/presence by default; values only by allowlist and explicit opt-in.
- Git commit/branch metadata configurable.
- Raw output retained locally subject to configured limits and retention.
- Export is an explicit user action.

---

## 14. Non-functional requirements

### Reliability

- No pipe deadlock for simultaneous stdout/stderr.
- No unbounded output buffering in memory.
- No silent stream truncation.
- Correct child exit propagation.
- Timeout and signal forwarding with documented cleanup semantics.
- Atomic artifact commit and recoverable incomplete state.
- Index rebuildability from artifact files.
- Stable schema and deterministic diff rules.

### Performance

- Low overhead in the default capture mode.
- Process sampling interval configurable.
- No mandatory daemon, cloud API, or container runtime.
- Streaming disk writes rather than buffering all output.
- Bounded memory use independent of child output size, apart from configured diff/render windows.
- Benchmark capture overhead against the same commands without ProcSift; publish measured results only after testing.

### Usability

- One-command first-use experience.
- Clear `--help` and actionable errors.
- `latest` alias for the most recent committed execution.
- Stable JSON output for CI.
- Helpful `doctor` diagnostics.
- Shell completion for common shells can be P1.

### Portability

- Versioned artifact format independent of the local index database.
- Non-UTF-8 path/argument handling on Unix.
- Explicit compatibility errors for unsupported architectures, kernel interfaces, and future schema versions.

### Maintainability

- Unit tests around typed domain logic and comparison rules.
- Integration tests using real child processes.
- Fixtures for binary output, very large output, process races, and malformed artifacts.
- Linux-specific code isolated behind interfaces so additional platforms are not mixed into the CLI layer.

---

## 15. Testing and acceptance plan

### 15.1 Supervisor tests

- Child exits 0.
- Child exits with several non-zero codes.
- Executable not found.
- Executable exists but is not executable.
- Invalid working directory.
- Arguments with spaces, quotes, Unicode, empty values, and leading dashes.
- Child writes stdout only.
- Child writes stderr only.
- Child writes concurrently to both streams.
- Child writes output larger than pipe capacity.
- Child writes binary/non-UTF-8 bytes.
- Child sleeps past timeout.
- Child handles SIGTERM gracefully.
- Child ignores SIGTERM and requires SIGKILL escalation.
- CLI receives SIGINT and forwards it.
- Reader/writer failure injection.
- Verify direct child is not left running after supervisor failure.

### 15.2 Observer tests

- Read valid and malformed `/proc/<pid>/stat` samples.
- Process disappears between enumeration and read.
- Permission denied.
- PID reuse identity mismatch.
- Child process appears and is observed.
- Short-lived child may be missed; report must not imply completeness.
- Missing `/proc` does not break base command capture.
- Resource metrics with explicit source/units.

### 15.3 Artifact tests

- Manifest serialization and schema validation.
- Raw binary output round-trip.
- Correct SHA-256 values.
- Corrupt file detection.
- Missing file detection.
- Interrupted temporary artifact recovery.
- Atomic commit behavior.
- Archive export/import and path traversal rejection.
- Unknown schema version handling.
- Index rebuild from manifests.

### 15.4 Diff tests

- Identical artifacts compare as unchanged.
- Exit code difference.
- Signal/timeout difference.
- Command/argument/cwd changes.
- Stdout/stderr hash change.
- Text diff and binary diff.
- Truncated output handling.
- Environment key and allowed-value differences.
- Kernel/architecture difference.
- Resource changes with units and deltas.
- Process observation changes with sampling caveat.
- Partial artifact comparison.
- JSON report schema stability.
- Rule tests prevent causal language without direct evidence.

### 15.5 V1 release acceptance checklist

V1 is not ready until all P0 items below pass:

- [ ] Installs and runs on supported Linux targets without root for default capture.
- [ ] Executes commands directly and preserves argument semantics.
- [ ] Captures stdout and stderr concurrently without deadlock.
- [ ] Preserves raw output bytes and hashes.
- [ ] Enforces output limits without leaving the child blocked on a full pipe.
- [ ] Records exit code, signal, timeout, duration, and launch errors correctly.
- [ ] Forwards timeout and termination signals to the process group according to the documented policy.
- [ ] Records host/environment metadata with secret-safe defaults.
- [ ] Samples process and resource data with explicit completeness/measurement labels.
- [ ] Writes versioned artifacts atomically and stores restrictive permissions.
- [ ] Supports list, inspect, diff, export, verify, and doctor commands.
- [ ] Diff reports contain evidence and distinguish unknown/incomplete data.
- [ ] JSON reports are stable and documented.
- [ ] No network telemetry occurs in V1.
- [ ] Tests cover success, failure, timeout, signals, binary output, large output, storage failure, and malformed artifacts.
- [ ] Documentation explains exactly what ProcSift does not capture.

---

## 16. Packaging, installation, and developer experience

- Publish release binaries for supported Linux architectures.
- Provide installation instructions for common package managers and a checksum-verified direct binary download.
- Keep installation unprivileged and user-scoped by default.
- Include shell completion where feasible.
- Ship a `doctor` command to identify unsupported or partially available kernel interfaces.
- Publish the artifact format specification and JSON report schema.
- Provide minimal reproducible examples for Cargo, npm, Make, Python, and generic shell commands.
- Include a sample CI integration that runs a command and uploads/retains the `.cap` artifact through the CI provider's normal artifact mechanism; ProcSift itself does not need to host the file.
- Do not require a background service for V1.

---

## 17. Open-core and monetization direction

V1 should prioritize adoption, trust, and a strong local workflow. Do not introduce a cloud dependency merely to create a paid tier.

### Open-source core

Recommended open-source components:

- CLI and command supervisor.
- Local artifact format and reader/writer.
- Process/resource observers included in V1.
- Diff engine and deterministic diagnostic rules.
- Text and JSON report renderers.
- Local verification and export.
- Public schema and technical documentation.

A permissive license such as Apache-2.0 is a reasonable default for broad developer adoption, subject to dependency-license review.

### Future paid capabilities (not V1 requirements)

- Hosted artifact retention and search.
- Team workspaces, access control, and artifact sharing.
- CI history, trend analysis, and regression policies.
- Organization-level retention, audit, SSO, and private deployment.
- Integrations with GitHub Actions, GitLab CI, Jenkins, and issue trackers.
- Advanced process/syscall/filesystem capture modes for users who explicitly need greater observability.

The hosted service should sell collaboration, retention, governance, and workflow automation—not withhold basic local capture or make the core CLI unusable without an account.

### Acquisition model

Recommended early acquisition model:

1. **Open-source-led:** publish the engine, artifact format, examples, and transparent capture limitations.
2. **Product-led:** a developer receives immediate local value with `run`, `inspect`, and `diff` before signing up for anything.
3. **Content-led:** publish technical articles showing concrete local-versus-CI mismatches, pipe deadlocks, process observation limits, artifact integrity, and execution diffs.
4. **Integration-led:** add CI examples only after local command capture and JSON output are reliable.
5. **Bottom-up team adoption:** one developer exports an artifact, another inspects it, and the team later pays for shared retention or governance if needed.

---

## 18. Product metrics

Measure value, not vanity downloads.

### Activation

- Successful first captured execution.
- First successful `inspect` after capture.
- First successful `diff` between two artifacts.
- Time from installation to first useful report (measure; do not assume).

### Product usefulness

- Number of users with repeated captures.
- Ratio of captures inspected.
- Ratio of artifacts compared.
- Artifact export/share usage.
- Percentage of runs with complete output capture.
- Frequency of timeout, capture, and storage failures.
- Diff findings that users mark useful (if feedback is collected explicitly).

### Reliability

- Capture overhead by workload class.
- Deadlock incidence.
- Child-process cleanup failures.
- Artifact corruption/verification failures.
- Index rebuild success rate.
- Memory use as output size increases.

### Commercial validation

- Weekly active developers.
- Team invitations and shared-artifact workflows.
- CI integration usage.
- Number of teams asking for retention, collaboration, or governance.
- Willingness to pay for hosted workflow features.

---

## 19. Risks and mitigations

- **Scope becomes a general observability platform.** This delays the core workflow and creates feature competition with mature vendors. *Mitigation:* keep V1 command-centric; exclude dashboards, tracing backends, hosted alerting, and application SDKs.
- **Capture claims exceed implementation.** Users lose trust if process trees, replay, or reproducibility are overstated. *Mitigation:* include capture mode/completeness fields, explicit limitations, and acceptance tests for each guarantee.
- **Output volume exhausts memory or disk.** Build/test logs can be large. *Mitigation:* stream writes, enforce configurable limits, continue draining pipes, check disk space, and report truncation explicitly.
- **Secrets leak into artifacts.** Command arguments and logs can contain credentials. *Mitigation:* local-only defaults, environment allowlist, argument redaction, restrictive permissions, export review, and output-disable/cap options.
- **Process sampling misses short-lived descendants.** Reports could be misleading. *Mitigation:* label sampling mode, interval, missed-process possibility, and never promise complete process lineage.
- **Timing comparisons are noisy.** Users may treat small changes as regressions. *Mitigation:* report measured deltas; use user-configurable thresholds and repeat-run baselines before regression labels.
- **Capsule name collision.** Search, package, and legal confusion can arise. *Mitigation:* use a distinct public name only after trademark/domain/package clearance; use ProcSift as provisional.
- **Diff output becomes too verbose.** Large output differences overwhelm the useful summary. *Mitigation:* summary-first reports, bounded text diffs, stable finding codes, and drill-down options.
- **Storage/index divergence.** SQLite could become corrupted independently of artifacts. *Mitigation:* treat artifacts as source of truth and make the index rebuildable.
- **Product duplicates environment snapshot tools.** Environment fingerprint alone is not distinctive. *Mitigation:* make execution outcome/output/process evidence and execution comparison the central user value.
---

## 20. Implementation dependency order (no calendar estimates)

This is a dependency order, not a schedule or time estimate:

1. **Execution contract and supervisor:** direct process launch, argument preservation, exit status, concurrent pipe draining, signal/timeout behavior.
2. **Output and artifact correctness:** byte-preserving files, limits, hashes, atomic artifact commit, schema validation.
3. **Inspection:** stable manifest, text/JSON output, list and inspect operations.
4. **Context and observation:** host/environment capture, process sampling, resource observations, Git context.
5. **Comparison engine:** normalized comparisons, output diff, evidence model, deterministic finding rules.
6. **Export, verification, and operational hardening:** portable archive, integrity checks, recovery, doctor, security tests, compatibility.
7. **Distribution polish:** signed release checksums, shell completion, package-manager instructions, CI example.

Do not start hosted infrastructure, a dashboard, AI root-cause inference, full ptrace tracing, or replay until the local execution artifact and diff workflow are trusted.

---

## 21. Final product definition

ProcSift V1 is successful when it becomes a reliable command-line instrument that developers can put around real commands without changing how those commands are invoked, and then trust the resulting execution artifact as an accurate record of what ProcSift observed.

The V1 product is not the number of features in the CLI. It is the quality of the evidence:

- output is preserved correctly;
- process outcomes are reported correctly;
- unknowns are not hidden;
- artifacts survive transfer and verification;
- diffs are useful and bounded;
- diagnostic language does not overstate causation;
- the tool remains useful offline and locally.

**Product promise:** Capture the execution. Preserve the evidence. Compare the runs. Understand what changed.

---

## 22. Research references

The following sources support the competitor and naming analysis. Product capabilities and pricing can change; links should be rechecked before external publication.

- **[R1] ReproZip documentation — tracing and packaging.** Describes Linux syscall tracing with `ptrace`, collection of binaries/files/dependencies/environment, and packaging/unpacking. https://docs.reprozip.org/en/latest/packing.html
- **[R2] ReproZip project overview.** Describes the reproducibility workflow and supported packaging methods. https://www.reprozip.org/about.html
- **[R3] rr project website.** Describes deterministic record/replay, reverse execution, and supported process workloads; notes development sponsorship by Pernosco. https://rr-project.org/
- **[R4] Dagger documentation — Introduction.** Describes local/CI/cloud execution, sandboxed functions, typed artifacts, and execution architecture. https://docs.dagger.io/getting-started/introduction/
- **[R5] Dagger Cloud pricing.** Describes resource-based pricing for CPU, memory, and data movement. https://dagger.io/pricing/
- **[R6] Replay about page.** Describes the current Replay QA positioning and the product's recording/testing direction. https://replay.io/about
- **[R7] Replay pricing.** Lists free credits and paid individual/team/private-cloud plans; pricing is subject to change. https://www.replay.io/pricing
- **[R8] Sentry product overview.** Describes application monitoring across errors, logs, replay, spans, profiles, and metrics. https://sentry.io/welcome/
- **[R9] Sentry pricing.** Lists the current public plan structure and usage model. https://sentry.io/pricing/
- **[R10] Datadog Q3 2026 results announcement.** Reports Q3 2026 revenue, GAAP operating income, net income per diluted share, and cash-flow figures. https://investors.datadoghq.com/news-releases/news-release-details/datadog-announces-third-quarter-2026-financial-results
- **[R11] Datadog Q3 2026 Form 10-Q.** Reports quarterly revenue and net income. https://www.sec.gov/Archives/edgar/data/1561550/000162828026070292/ddog-20260930.htm
- **[R12] Runmark (runmark.live) product introduction.** Describes its local-first environment observation, snapshots, comparison, and environment-contract direction. https://runmark.live/docs/getting-started/introduction
- **[R13] Runmark (runmark.live) roadmap.** Lists its stated shipped environment snapshot/fingerprint/semantic-diff capabilities and planned CI integrations. https://runmark.live/roadmap
- **[R14] Runmark (runmark.dev).** Describes a separate pull-request lineage product using the same name. https://runmark.dev/
- **[R15] Capsule Rust networking framework.** Existing Rust project using the Capsule name. https://github.com/capsule-rs/capsule
- **[R16] EndorHQ Capsule.** Existing CLI/tool for inspecting AI coding-agent session logs. https://github.com/endorhq/capsule
- **[R17] withcapsule.dev.** Existing file-transfer product with a CLI and GitHub organization. https://github.com/withcapsule
- **[R18] SpecterWorks Capsule CLI reference.** Documents a separate `capsule` executable for building, publishing, installing, and running application bundles. https://specterworks.net/docs/capsule/reference/cli-reference
- **[R19] IP India Trade Mark Public Search.** Official Indian trademark search portal. https://tmrsearch.ipindia.gov.in/tmrpublicsearch/
- **[R20] WIPO Global Brand Database.** International and participating national/regional trademark collections; WIPO recommends checking national/regional registers as appropriate. https://www.wipo.int/en/web/global-brand-database
- **[R21] USPTO trademark search.** Official United States trademark search portal. https://www.uspto.gov/trademarks/search

---

**End of PRD**
