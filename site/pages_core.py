"""Real captured outputs and core documentation pages for Capsule."""

GITHUB_URL = "https://github.com/Abhi-Khade/capsule"

REAL_DIFF_OUTPUT = """CAPSULE EXECUTION COMPARISON
Baseline:  13f67d2b-fe4d-4f9c-9bc0-93f6b99e317f
Candidate: 86286b69-e03d-46bb-a1c6-d7d05a4b2a8a
Diff mode: Text
Overall:   DIFFERENT

DIMENSIONS
  outcome:     DIFFERENT
  command:     DIFFERENT
  stdout:      DIFFERENT (text)
  stderr:      DIFFERENT (text)
  environment: REDACTED
  host:        IDENTICAL
  processes:   IDENTICAL
  resources:   DIFFERENT
  workspace:   DIFFERENT
  git:         NOT CAPTURED
  integrity:   IDENTICAL

RESOURCE COMPARISON
  METRIC                   BASELINE         CANDIDATE
  Duration (wall)          3.4 ms           3.4 ms
  Root CPU (wait4)         922 us           943 us
  Root peak RSS (wait4)    6.0 MiB          6.0 MiB
  Tree RSS peak (sampled)  976.0 KiB        968.0 KiB
  Observed procs (max)     1                1

WORKSPACE DIFF
  baseline only:  +result.txt

STDERR DIFF
  - 2026-12-27T01:00:00Z db=localhost:5432 ok
  + 2026-12-27T01:04:12Z Error: connection refused 10.0.0.24:5432

STDOUT DIFF
  - tests passed: 14
  + tests passed: 13

FINDINGS
  [HIGH] EXIT_CODE_CHANGED (DirectlyObserved)
    Exit code changed from 0 to 1.
  [HIGH] OUTCOME_CHANGED (DirectlyObserved)
    Execution outcome changed between baseline and candidate.
  [MEDIUM] WORKSPACE_FILES_CHANGED (DirectlyObserved)
    Workspace mutation summary differs (1 -> 0 changed entries).
  [INFO] CPU_TIME_CHANGED (Derived)
    Root child CPU time changed from 922000 ns to 943000 ns.

IMPORTANT
  These findings identify observed differences only. Correlation does not establish a proven root cause."""

REAL_INSPECT_OUTPUT = """Execution: 86286b69-e03d-46bb-a1c6-d7d05a4b2a8a
State:     Complete
Outcome:   FAILED (exit code 1)
Command:   sh -c echo "tests passed: 13"; echo "2026-12-27T01:04:12Z Error: connection refused 10.0.0.24:5432" >&2; exit 1
Resolved:  /usr/bin/bash
Directory: /work/demo/proj
Duration:  3.4 ms
Label:     broken

OUTPUT
  stdout: 17 B stored / 17 B observed
  stderr: 62 B stored / 62 B observed
  integrity: verified (matches manifest)

CONTEXT
  host: linux / x86_64 / 6.18.68-2-lts
  env: policy=inherit, status=redacted, keys=73, redacted=12

PROCESS OBSERVATION
  mode: sampled_best_effort (samples=1, observed=1, access_failures=0)
  bash (pid=37, state=R, seen=0ms, rss=968.0 KiB)

WORKSPACE MUTATIONS
  created=0, modified=0, deleted=0
  note: Observed before/after workspace state; Capsule does not attribute which child process caused a change without syscall tracing.

RESOURCES
  root CPU time: 943 us (source: wait4(rusage))
  root peak RSS: 6.0 MiB (source: wait4(rusage))
  sampled tree RSS peak: 968.0 KiB (source: sampled_best_effort)"""

REAL_REPEAT_OUTPUT = """CAPSULE REPEAT ANALYSIS (group: 925dd001-40a9-46d3-97f0-e7944de49a85)
Runs: 3 total | 2 passed | 1 failed (66.7% pass rate)
Outcomes: exit_0=2, exit_1=1
stderr clusters: 2 exact, 2 normalized
Duration: min 3.3 ms / median 3.4 ms / max 7.8 ms
Root peak RSS: min 6.1 MiB / median 8.8 MiB / max 8.8 MiB
Observed procs: min 1 / median 1 / max 1
Note: Repeated runs execute the command multiple times; commands may mutate files, databases, or external services."""

REAL_DOCTOR_OUTPUT = """Capsule Doctor — HEALTHY
  [OK] os: linux (x86_64)
  [OK] kernel: 6.18.68-2-lts
  [OK] procfs: /proc readable (sampled_best_effort available)
  [OK] storage: writable: /work/demo/data/capsule
  [OK] index_db: ok (/work/demo/data/capsule/capsule.db)
  [OK] staging_recovery: no abandoned .tmp-* staging directories"""

REAL_EXPORT_VERIFY = """Exported: /work/demo/broken.cap
Size:     3.5 KiB
Included: checksums.json, events.jsonl, manifest.json, stderr.raw, stdout.raw, workspace.json
Note: exported raw streams may still contain sensitive output printed by the command.

Verify: /work/demo/broken.cap -> OK
Schema: 1.0.0
Checked files: 6
Note: SHA-256 verification confirms internal consistency against the manifest; it is not cryptographic proof of origin."""

REAL_REPORT_MD = """## Capsule Execution Comparison — `DIFFERENT`

- **Baseline:** `13f67d2b-fe4d-4f9c-9bc0-93f6b99e317f`
- **Candidate:** `86286b69-e03d-46bb-a1c6-d7d05a4b2a8a`
- **Output diff mode:** `Text`

### Resources
| Metric | Baseline | Candidate |
|---|---|---|
| Wall duration | 3.4 ms | 3.4 ms |
| Root CPU (`wait4`) | 922 us | 943 us |
| Root peak RSS (`wait4`) | 6.0 MiB | 6.0 MiB |
| Tree RSS peak (`sampled`) | 976.0 KiB | 968.0 KiB |

### Findings
- **`[HIGH]` `EXIT_CODE_CHANGED`** (`DirectlyObserved`): Exit code changed from 0 to 1.
- **`[MEDIUM]` `STDERR_CHANGED`** (`DirectlyObserved`): stderr bytes differ between runs.

### stderr diff
```diff
-2026-12-27T01:00:00Z db=localhost:5432 ok
+2026-12-27T01:04:12Z Error: connection refused 10.0.0.24:5432
```

> These findings identify observed differences only. Correlation does not establish a proven root cause."""


def _highlight_shell_line(raw: str) -> str:
    import html
    import re
    stripped = raw.lstrip()
    if stripped.startswith("#"):
        return f'<span class="syn-comment">{html.escape(raw)}</span>'
    prefix = ""
    rest = raw
    if raw.startswith("$ "):
        prefix = '<span class="syn-prompt">$ </span>'
        rest = raw[2:]
    # Tokenize keeping quotes intact.
    parts = re.split(r"(\s+|'[^']*'|\"[^\"]*\")", rest)
    out = []
    seen_cmd = False
    for tok in parts:
        if not tok:
            continue
        if tok.isspace():
            out.append(tok)
        elif (tok.startswith("'") and tok.endswith("'")) or (tok.startswith('"') and tok.endswith('"')):
            out.append(f'<span class="syn-str">{html.escape(tok)}</span>')
        elif not seen_cmd:
            out.append(f'<span class="syn-cmd">{html.escape(tok)}</span>')
            seen_cmd = True
        elif tok.startswith("-"):
            out.append(f'<span class="syn-flag">{html.escape(tok)}</span>')
        else:
            out.append(html.escape(tok))
    return prefix + "".join(out)


def _highlight_output_line(esc: str) -> str:
    esc = esc.replace("[HIGH]", '<span class="sev-badge sev-high">HIGH</span>')
    esc = esc.replace("[MEDIUM]", '<span class="sev-badge sev-med">MEDIUM</span>')
    esc = esc.replace("[INFO]", '<span class="sev-badge sev-info">INFO</span>')
    esc = esc.replace("[OK]", '<span class="sev-badge sev-ok">OK</span>')
    return esc


def code_block(code: str, label: str = "shell", diff_mode: bool = False) -> str:
    import html
    lines_html = []
    for raw in code.splitlines():
        if diff_mode and (raw.startswith("  + ") or raw.startswith("+")):
            lines_html.append(f'<span class="diff-add">{html.escape(raw)}</span>')
        elif diff_mode and (raw.startswith("  - ") or raw.startswith("-")):
            lines_html.append(f'<span class="diff-remove">{html.escape(raw)}</span>')
        elif label == "shell":
            lines_html.append(_highlight_shell_line(raw))
        else:
            lines_html.append(_highlight_output_line(html.escape(raw)))
    body = "\n".join(lines_html)
    return (
        f'<div class="code-block">'
        f'<div class="code-header"><span>{html.escape(label)}</span>'
        f'<button type="button" class="copy-btn" aria-label="Copy code">Copy</button></div>'
        f'<pre><code>{body}</code></pre>'
        f'</div>'
    )


ARCHITECTURE_SVG = """
<figure class="diagram-card" aria-label="Capsule execution capture architecture diagram">
  <figcaption class="diagram-caption">Figure 1 &mdash; How Capsule captures an execution</figcaption>
  <svg class="arch-svg" viewBox="0 0 720 330" role="img" aria-label="Command execution feeds Process Supervisor, which fans out to stdout collector, stderr collector, best-effort process sampler, resources, and workspace snapshots, writing an Execution Artifact consumed by the Comparison Engine.">
    <defs>
      <marker id="arr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
        <path d="M 0 0 L 10 5 L 0 10 z" class="arrow"/>
      </marker>
    </defs>
    <!-- Row 1: Command -->
    <rect x="210" y="10" width="300" height="48" rx="4" class="box"/>
    <text x="360" y="30" text-anchor="middle" class="title">Command execution</text>
    <text x="360" y="46" text-anchor="middle" class="sub">executable · argv (OsString) · cwd</text>
    <line x1="360" y1="58" x2="360" y2="82" class="edge" marker-end="url(#arr)"/>

    <!-- Row 2: Supervisor -->
    <rect x="190" y="84" width="340" height="48" rx="4" class="box-accent"/>
    <text x="360" y="104" text-anchor="middle" class="title">Process supervisor</text>
    <text x="360" y="120" text-anchor="middle" class="sub">process_group(0) · wait4(WNOHANG) · SIGTERM/SIGKILL</text>

    <!-- Fan-out edges -->
    <path d="M 360 132 L 360 148 L 76 148 L 76 164" class="edge" marker-end="url(#arr)"/>
    <path d="M 360 148 L 218 148 L 218 164" class="edge" marker-end="url(#arr)"/>
    <path d="M 360 148 L 360 164" class="edge" marker-end="url(#arr)"/>
    <path d="M 360 148 L 502 148 L 502 164" class="edge" marker-end="url(#arr)"/>
    <path d="M 360 148 L 644 148 L 644 164" class="edge" marker-end="url(#arr)"/>

    <!-- Row 3: Collectors -->
    <rect x="12" y="166" width="128" height="48" rx="4" class="box"/>
    <text x="76" y="186" text-anchor="middle" class="title">stdout</text>
    <text x="76" y="202" text-anchor="middle" class="sub">64 KiB raw pipe</text>

    <rect x="154" y="166" width="128" height="48" rx="4" class="box"/>
    <text x="218" y="186" text-anchor="middle" class="title">stderr</text>
    <text x="218" y="202" text-anchor="middle" class="sub">64 KiB raw pipe</text>

    <rect x="296" y="166" width="128" height="48" rx="4" class="box"/>
    <text x="360" y="186" text-anchor="middle" class="title">Processes</text>
    <text x="360" y="202" text-anchor="middle" class="sub">/proc best-effort</text>

    <rect x="438" y="166" width="128" height="48" rx="4" class="box"/>
    <text x="502" y="186" text-anchor="middle" class="title">Resources</text>
    <text x="502" y="202" text-anchor="middle" class="sub">wait4 + sampled</text>

    <rect x="580" y="166" width="128" height="48" rx="4" class="box"/>
    <text x="644" y="186" text-anchor="middle" class="title">Workspace</text>
    <text x="644" y="202" text-anchor="middle" class="sub">before / after</text>

    <!-- Fan-in edges -->
    <path d="M 76 214 L 76 230 L 360 230 L 360 246" class="edge" marker-end="url(#arr)"/>
    <path d="M 218 214 L 218 230 L 360 230" class="edge"/>
    <path d="M 360 214 L 360 230" class="edge"/>
    <path d="M 502 214 L 502 230 L 360 230" class="edge"/>
    <path d="M 644 214 L 644 230 L 360 230" class="edge"/>

    <!-- Row 4: Artifact & Comparison -->
    <rect x="64" y="248" width="286" height="58" rx="4" class="box"/>
    <text x="207" y="271" text-anchor="middle" class="title">Execution artifact</text>
    <text x="207" y="289" text-anchor="middle" class="sub">manifest · events · .raw · checksums</text>

    <line x1="350" y1="277" x2="394" y2="277" class="edge" marker-end="url(#arr)"/>

    <rect x="396" y="248" width="260" height="58" rx="4" class="box-accent"/>
    <text x="526" y="271" text-anchor="middle" class="title">Comparison engine</text>
    <text x="526" y="289" text-anchor="middle" class="sub">exact · text · normalized diff</text>
  </svg>
</figure>
"""

FINALIZE_SVG = """
<figure class="diagram-card" aria-label="Crash-durable atomic finalization sequence">
  <figcaption class="diagram-caption">Figure 2 &mdash; Crash-durable atomic finalization</figcaption>
  <svg class="arch-svg" viewBox="0 0 720 82" role="img" aria-label="Stage directory, fsync payload files, write manifest and checksums, atomic rename, fsync parent executions directory.">
    <defs>
      <marker id="arr2" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
        <path d="M 0 0 L 10 5 L 0 10 z" class="arrow"/>
      </marker>
    </defs>
    <rect x="6" y="14" width="124" height="52" rx="4" class="box"/>
    <text x="68" y="36" text-anchor="middle" class="title">1. Stage</text>
    <text x="68" y="52" text-anchor="middle" class="sub">.tmp-&lt;uuid&gt;/</text>
    <line x1="130" y1="40" x2="152" y2="40" class="edge" marker-end="url(#arr2)"/>

    <rect x="154" y="14" width="124" height="52" rx="4" class="box"/>
    <text x="216" y="36" text-anchor="middle" class="title">2. Sync files</text>
    <text x="216" y="52" text-anchor="middle" class="sub">flush + fsync</text>
    <line x1="278" y1="40" x2="300" y2="40" class="edge" marker-end="url(#arr2)"/>

    <rect x="302" y="14" width="124" height="52" rx="4" class="box"/>
    <text x="364" y="36" text-anchor="middle" class="title">3. Hash</text>
    <text x="364" y="52" text-anchor="middle" class="sub">manifest + sha256</text>
    <line x1="426" y1="40" x2="448" y2="40" class="edge" marker-end="url(#arr2)"/>

    <rect x="450" y="14" width="124" height="52" rx="4" class="box-accent"/>
    <text x="512" y="36" text-anchor="middle" class="title">4. Rename</text>
    <text x="512" y="52" text-anchor="middle" class="sub">atomic swap</text>
    <line x1="574" y1="40" x2="596" y2="40" class="edge" marker-end="url(#arr2)"/>

    <rect x="598" y="14" width="116" height="52" rx="4" class="box"/>
    <text x="656" y="36" text-anchor="middle" class="title">5. Sync dir</text>
    <text x="656" y="52" text-anchor="middle" class="sub">executions/</text>
  </svg>
</figure>
"""

ARTIFACT_TREE_HTML = """
<div class="file-tree" role="region" aria-label="Capsule data and artifact directory layout">
  <div class="file-tree-header"><span>$XDG_DATA_HOME/capsule/</span><span>mode &middot; role</span></div>
  <ul class="file-tree-list">
    <li class="file-tree-row"><span class="ft-name"><span class="ft-dir">capsule.db</span></span><span class="ft-perm">0600</span><span class="ft-desc">Rebuildable SQLite index for fast queries</span></li>
    <li class="file-tree-row"><span class="ft-name">host-id</span><span class="ft-perm">0600</span><span class="ft-desc">Generated pseudonymous local host UUID</span></li>
    <li class="file-tree-row"><span class="ft-name"><span class="ft-dir">executions/</span></span><span class="ft-perm">0700</span><span class="ft-desc">Authoritative storage root (same filesystem for rename)</span></li>
    <li class="file-tree-row"><span class="ft-name">├── <span class="ft-dir">.tmp-&lt;uuid&gt;/</span></span><span class="ft-perm">0700</span><span class="ft-desc">In-progress staging dir (retained on crash for recovery)</span></li>
    <li class="file-tree-row"><span class="ft-name">│   └── manifest.partial.json</span><span class="ft-perm">0600</span><span class="ft-desc">Partial marker written before spawning child</span></li>
    <li class="file-tree-row"><span class="ft-name">└── <span class="ft-dir">&lt;uuid&gt;/</span></span><span class="ft-perm">0700</span><span class="ft-desc">Committed, immutable execution artifact</span></li>
    <li class="file-tree-row"><span class="ft-name">    ├── manifest.json</span><span class="ft-perm">0600</span><span class="ft-desc">Versioned metadata, outcome, limits, payload hashes</span></li>
    <li class="file-tree-row"><span class="ft-name">    ├── checksums.json</span><span class="ft-perm">0600</span><span class="ft-desc">Sorted SHA-256 list including manifest.json</span></li>
    <li class="file-tree-row"><span class="ft-name">    ├── stdout.raw</span><span class="ft-perm">0600</span><span class="ft-desc">Verbatim stdout bytes (never altered for display)</span></li>
    <li class="file-tree-row"><span class="ft-name">    ├── stderr.raw</span><span class="ft-perm">0600</span><span class="ft-desc">Verbatim stderr bytes (separate OS pipe)</span></li>
    <li class="file-tree-row"><span class="ft-name">    ├── events.jsonl</span><span class="ft-perm">0600</span><span class="ft-desc">Append-only monotonic lifecycle &amp; sample events</span></li>
    <li class="file-tree-row"><span class="ft-name">    ├── workspace.json</span><span class="ft-perm">0600</span><span class="ft-desc">Optional before/after file mutation summary</span></li>
    <li class="file-tree-row"><span class="ft-name">    └── git-context.json</span><span class="ft-perm">0600</span><span class="ft-desc">Optional commit, branch, dirty count, shortstat</span></li>
  </ul>
</div>
"""


def callout(label: str, text: str, warn: bool = False) -> str:
    cls = "callout callout-warn" if warn else "callout"
    return f'<aside class="{cls}"><span class="callout-label">{label}</span><p>{text}</p></aside>'


def get_core_pages():
    return [
        {
            "url": "/",
            "title": "Capsule — Find what changed between two command executions",
            "nav_title": "Home",
            "description": "Local-first Linux CLI in Rust that supervises commands, preserves integrity-checkable execution evidence, and diffs runs with honest capture limits.",
            "keywords": "capsule linux cli execution forensics diff command output process tree",
            "schema_type": "SoftwareApplication",
            "group": None,
            "body": f"""
<p class="eyebrow">Linux CLI &middot; Rust &middot; Apache-2.0</p>
<h1>Find what changed between two command executions.</h1>
<p class="lead">Capsule supervises non-interactive Linux commands, records raw output, process observations, resource usage, and workspace mutations, then compares two runs with evidence-backed findings.</p>

<div class="btn-row">
  <a class="btn btn-primary" href="/docs/install/">Install Capsule</a>
  <a class="btn btn-secondary" href="{GITHUB_URL}">View on GitHub</a>
</div>

<h2 id="install">Install</h2>
{code_block("$ cargo install --git https://github.com/Abhi-Khade/capsule capsule-cli", "shell")}
<p>Requires Linux (<code>x86_64</code>), Rust edition 2024, and system <code>sqlite3</code> and <code>libzstd</code> headers. See <a href="/docs/install/">Installation</a> for build details.</p>

<h2 id="real-diff">Real diff output</h2>
<p>Captured directly from <code>capsule 0.1.0</code> on Linux:</p>
{code_block(REAL_DIFF_OUTPUT, "capsule diff 13f67d2b 86286b69", diff_mode=True)}

<div class="demo-controls">
  <button type="button" id="demo-play" class="btn btn-secondary">Play demo</button>
  <span class="muted-note">Optional click-to-play replay (starts only on click; uses real captured output above).</span>
</div>
<div class="code-block">
  <div class="code-header"><span>terminal replay</span></div>
  <pre><code id="demo-screen" data-lines="$ capsule run --label good -- sh -c 'echo tests passed: 14; ...'&#10;[saved] 13f67d2b (exit 0, 3.4 ms)&#10;$ capsule run --label broken -- sh -c 'echo tests passed: 13; ...; exit 1'&#10;[saved] 86286b69 (exit 1, 3.4 ms)&#10;$ capsule diff 13f67d2b 86286b69&#10;Overall: DIFFERENT&#10;[HIGH] EXIT_CODE_CHANGED: 0 -> 1&#10;[MEDIUM] STDERR_CHANGED: connection refused&#10;[MEDIUM] WORKSPACE_FILES_CHANGED: +result.txt">Click "Play demo" to step through the workflow.</code></pre>
</div>

<h2 id="how-it-works">Three steps</h2>
<div class="steps-list">
  <div class="step-card">
    <h3>1. Run</h3>
    <p>Wrap a command with <code>capsule run -- &lt;cmd&gt;</code>. Streams stay raw, exit code passes through, and evidence saves atomically.</p>
  </div>
  <div class="step-card">
    <h3>2. Inspect</h3>
    <p>Review outcome, output sizes, checksums, best-effort process tree, workspace changes, and limits with <code>capsule inspect latest</code>.</p>
  </div>
  <div class="step-card">
    <h3>3. Diff</h3>
    <p>Compare any two runs with <code>capsule diff &lt;a&gt; &lt;b&gt;</code> in <code>exact</code>, <code>text</code>, or <code>normalized</code> mode.</p>
  </div>
</div>

{ARCHITECTURE_SVG}

<h2 id="limitations">Limitations</h2>
<p>Capsule keeps its claims narrow and honest:</p>
<ul>
  <li>Non-interactive Linux commands only (no PTY recording for full-screen editors).</li>
  <li><code>/proc</code> process observation is <code>sampled_best_effort</code>; short-lived descendants may exit between samples.</li>
  <li><code>wait4(rusage)</code> measures the waited root child, not guaranteed whole-tree resource totals.</li>
  <li>Environment values are excluded unless explicitly allowlisted; redaction is best-effort.</li>
  <li>SHA-256 verifies internal consistency against the manifest, not cryptographic proof of origin.</li>
  <li>Observed differences do not prove causation.</li>
</ul>
<p>Read the full list in <a href="/docs/limitations/">Limitations</a> or inspect the source on <a href="{GITHUB_URL}">GitHub</a>.</p>
""",
        },
        {
            "url": "/docs/quickstart/",
            "title": "Quickstart — Capsule",
            "nav_title": "Quickstart",
            "description": "Run your first command under Capsule, inspect the saved artifact, compare two runs, and export a portable .cap archive.",
            "keywords": "quickstart tutorial run inspect diff export verify getting started",
            "schema_type": "TechArticle",
            "group": "Documentation",
            "body": f"""
<p class="eyebrow">Documentation</p>
<h1>Quickstart</h1>
<p class="lead">Capture a command, inspect what was recorded, and compare it against another run in under two minutes.</p>

<h2 id="check-environment">1. Check your environment</h2>
{code_block("$ capsule doctor", "shell")}
<p>Example output from Linux <code>x86_64</code>:</p>
{code_block(REAL_DOCTOR_OUTPUT, "output")}

<h2 id="capture-runs">2. Capture two runs</h2>
<p>Put <code>--</code> before your command so Capsule passes arguments directly without interpreting shell operators.</p>
{code_block("""$ capsule run --label good -- sh -c 'echo "tests passed: 14"; echo "2026-12-27T01:00:00Z db=localhost:5432 ok" >&2; echo "ok" > result.txt'
$ capsule run --label broken -- sh -c 'echo "tests passed: 13"; echo "2026-12-27T01:04:12Z Error: connection refused 10.0.0.24:5432" >&2; exit 1'""", "shell")}
<p>Capsule streams stdout and stderr live and exits with the child command's real exit code (<code>0</code> for the first run, <code>1</code> for the second).</p>

<h2 id="list-and-inspect">3. List and inspect</h2>
{code_block("""$ capsule list
$ capsule inspect latest""", "shell")}
{code_block(REAL_INSPECT_OUTPUT, "output")}
<p>To read the exact captured raw bytes of a stream (binary-safe):</p>
{code_block("$ capsule inspect latest --stderr --raw", "shell")}

<h2 id="compare">4. Compare two runs</h2>
<p>Use full UUIDs, unique prefixes, artifact paths, or <code>latest</code>:</p>
{code_block("""$ capsule diff 13f67d2b 86286b69
$ capsule diff 13f67d2b 86286b69 --diff-mode normalized
$ capsule diff 13f67d2b 86286b69 --format json""", "shell")}

<h2 id="export-verify">5. Export and verify</h2>
{code_block("""$ capsule export latest --output ./broken.cap
$ capsule verify ./broken.cap""", "shell")}
{code_block(REAL_EXPORT_VERIFY, "output")}

<p>Next: read <a href="/docs/commands/">Command reference</a> or <a href="/docs/concepts/">Concepts &amp; artifact format</a>.</p>
""",
        },
        {
            "url": "/docs/install/",
            "title": "Installation — Capsule",
            "nav_title": "Installation",
            "description": "Install Capsule on Linux x86_64: requirements, Arch/Ubuntu/Debian/Fedora dependencies, Rust setup, Cargo install, verification, updating, uninstalling, and troubleshooting.",
            "keywords": "install linux x86_64 arch ubuntu debian fedora cargo rust sqlite3 zstd pkg-config uninstall update troubleshooting",
            "schema_type": "TechArticle",
            "group": "Documentation",
            "body": f"""
<p class="eyebrow">Documentation</p>
<h1>Installation</h1>
<p class="lead">Install Capsule on Linux (<code>x86_64</code>) from source with Cargo. No root privileges, background daemon, or kernel modules are required to run Capsule.</p>

<div class="quick-install">
  <p class="quick-install-label">Working source install (development branch <code>main</code>)</p>
  {code_block("$ cargo install --git https://github.com/Abhi-Khade/capsule capsule-cli", "shell")}
</div>

<h2 id="requirements">A. Requirements</h2>
<p>Capsule links against system <code>sqlite3</code> and <code>libzstd</code> libraries (no bundled SQLite in <code>Cargo.toml</code>). Build-time and runtime requirements are separate:</p>
<div class="table-wrap"><table>
<thead><tr><th>Requirement</th><th>Build time</th><th>Runtime</th><th>Notes</th></tr></thead>
<tbody>
<tr><td>Linux kernel (<code>x86_64</code>)</td><td>Yes</td><td>Yes</td><td>Primary tested target. Windows and macOS are not supported in V1.</td></tr>
<tr><td>Readable <code>/proc</code></td><td>No</td><td>Optional</td><td>Required for <code>sampled_best_effort</code> process observation; core capture still works if restricted.</td></tr>
<tr><td>SQLite (<code>libsqlite3</code>)</td><td>Headers + library</td><td>Shared library</td><td>Backs the rebuildable <code>capsule.db</code> metadata index (<code>rusqlite</code> 0.37).</td></tr>
<tr><td>zstd (<code>libzstd</code>)</td><td>Headers + library</td><td>Shared library</td><td>Compresses and verifies portable <code>.cap</code> archives (<code>zstd</code> 0.13).</td></tr>
<tr><td>C compiler &amp; <code>pkg-config</code></td><td>Yes</td><td>No</td><td>Used by <code>libsqlite3-sys</code> and <code>zstd-sys</code> build scripts.</td></tr>
<tr><td>Rust 1.85+ &amp; Cargo</td><td>Yes</td><td>No</td><td>Required for source builds (workspace uses Rust edition 2024).</td></tr>
<tr><td>Git</td><td>Git install only</td><td>Optional</td><td>Needed for <code>cargo install --git</code> and optional <code>git-context.json</code> collection.</td></tr>
</tbody></table></div>

{callout("Note", "Capsule itself runs as an unprivileged user without <code>sudo</code>. You may need <code>sudo</code> only when installing distribution packages below.")}

<h2 id="system-dependencies">B. Install system dependencies</h2>
<p>Select your Linux distribution to install the C toolchain, <code>pkg-config</code>, SQLite, zstd, and Git:</p>
<div class="tabs" data-tabs="distros">
  <div class="tablist" role="tablist" aria-label="Linux distribution">
    <button type="button" class="tab-btn" role="tab" id="tab-arch" aria-controls="panel-arch" aria-selected="true">Arch Linux</button>
    <button type="button" class="tab-btn" role="tab" id="tab-ubuntu" aria-controls="panel-ubuntu" aria-selected="false">Ubuntu / Debian</button>
    <button type="button" class="tab-btn" role="tab" id="tab-fedora" aria-controls="panel-fedora" aria-selected="false">Fedora</button>
  </div>
  <div class="tab-panel" role="tabpanel" id="panel-arch" aria-labelledby="tab-arch">
    <p class="tab-panel-label">Arch Linux</p>
    {code_block("$ sudo pacman -S --needed base-devel pkgconf sqlite zstd git", "shell")}
  </div>
  <div class="tab-panel" role="tabpanel" id="panel-ubuntu" aria-labelledby="tab-ubuntu">
    <p class="tab-panel-label">Ubuntu / Debian</p>
    {code_block("$ sudo apt-get update && sudo apt-get install -y build-essential pkg-config libsqlite3-dev libzstd-dev git", "shell")}
  </div>
  <div class="tab-panel" role="tabpanel" id="panel-fedora" aria-labelledby="tab-fedora">
    <p class="tab-panel-label">Fedora</p>
    {code_block("$ sudo dnf install -y gcc pkgconf-pkg-config sqlite-devel libzstd-devel git", "shell")}
  </div>
</div>

<h2 id="install-rust">C. Install Rust</h2>
<p>Source installation requires Rust 1.85 or newer (edition 2024). This step is not required for future prebuilt binaries. Install Rust via <a href="https://rustup.rs/">rustup.rs</a>, then verify both tools are available:</p>
{code_block("""$ rustc --version
$ cargo --version""", "shell")}
<p>Ensure <code>$HOME/.cargo/bin</code> is on your <code>PATH</code> (rustup adds it to your shell profile by default).</p>

<h2 id="install-capsule">D. Install Capsule</h2>

<div class="method-card">
  <div class="method-head">
    <h3>1. Prebuilt Linux binary</h3>
    <span class="status-tag status-tag-pending">Pending release assets</span>
  </div>
  <p>Once tagged GitHub Releases are published, prebuilt Linux <code>x86_64</code> binaries with SHA-256 checksums will be the recommended installation method (no Rust toolchain required).</p>
  <p>No GitHub Releases or version tags exist yet on <a href="{GITHUB_URL}/releases">github.com/Abhi-Khade/capsule/releases</a>. Use the Cargo source installation below for now.</p>
</div>

<div class="method-card method-card-active">
  <div class="method-head">
    <h3>2. Cargo installation from GitHub (source)</h3>
    <span class="status-tag status-tag-ready">Available now</span>
  </div>
  <p>Installs the <code>capsule</code> binary from the <code>capsule-cli</code> package directly from the development <code>main</code> branch (not a tagged stable release):</p>
  {code_block("$ cargo install --git https://github.com/Abhi-Khade/capsule capsule-cli", "shell")}
  <p>To lock compilation against the repository's <code>Cargo.lock</code>, add <code>--locked</code>:</p>
  {code_block("$ cargo install --locked --git https://github.com/Abhi-Khade/capsule capsule-cli", "shell")}
  <p>To build and install from a local clone instead (recommended if you want to run the test suite first):</p>
  {code_block("""$ git clone https://github.com/Abhi-Khade/capsule.git
$ cd capsule
$ cargo test --workspace
$ cargo install --locked --path crates/capsule-cli""", "shell")}
  <p>Tagged release installs (<code>--tag &lt;version-tag&gt;</code>) will work once the first release tag is pushed to GitHub.</p>
</div>

<h2 id="verify">E. Verify installation</h2>
<p>Confirm the installed binary version and run the built-in environment check:</p>
{code_block("""$ capsule --version
capsule 0.1.0
$ capsule version
capsule 0.1.0 (schema 1.0.0)
$ capsule doctor""", "shell")}
<p>Example <code>capsule doctor</code> output on Linux <code>x86_64</code>:</p>
{code_block(REAL_DOCTOR_OUTPUT, "output")}

<h2 id="first-execution">F. First execution</h2>
<p>Wrap a simple command with <code>--</code> and inspect the resulting artifact:</p>
{code_block("""$ capsule run -- echo "Hello from Capsule"
Hello from Capsule
$ capsule inspect latest""", "shell")}
<p>Actual output captured from <code>capsule 0.1.0</code> (paths shortened):</p>
{code_block("""Execution: e963ec70-b3ad-46bb-a1c6-d7d0257a66f8
State:     Complete
Outcome:   SUCCESS (exit code 0)
Command:   echo Hello from Capsule
Resolved:  /usr/bin/echo
Directory: /work/project
Duration:  1.7 ms

OUTPUT
  stdout: 19 B stored / 19 B observed
  stderr: 0 B stored / 0 B observed
  integrity: verified (matches manifest)

CONTEXT
  host: linux / x86_64 / 6.18.68-2-lts
  env: policy=inherit, status=redacted, keys=73, redacted=12

PROCESS OBSERVATION
  mode: sampled_best_effort (samples=1, observed=1, access_failures=0)
  echo (pid=37, state=R, seen=0ms, rss=600.0 KiB)

WORKSPACE MUTATIONS
  created=0, modified=0, deleted=0
  note: Observed before/after workspace state; Capsule does not attribute which child process caused a change without syscall tracing.

RESOURCES
  root CPU time: 403 us (source: wait4(rusage))
  root peak RSS: 6.1 MiB (source: wait4(rusage))
  sampled tree RSS peak: 600.0 KiB (source: sampled_best_effort)""", "output")}
<p>Next, follow the <a href="/docs/quickstart/">Quickstart</a> to compare two runs with <code>capsule diff</code>.</p>

<h2 id="supported-platforms">Supported platforms</h2>
<div class="table-wrap"><table>
<thead><tr><th>Platform</th><th>Architecture</th><th>Status</th></tr></thead>
<tbody>
<tr><td>Linux</td><td><code>x86_64</code></td><td>Primary supported target</td></tr>
<tr><td>Linux</td><td><code>aarch64</code></td><td>Untested (not claimed supported in V1)</td></tr>
<tr><td>macOS / Windows</td><td>All</td><td>Not supported in V1</td></tr>
</tbody></table></div>

<h2 id="storage-paths">Where Capsule stores data</h2>
<p>Capsule follows the XDG Base Directory specification with restrictive defaults (<code>0700</code> directories, <code>0600</code> files):</p>
<div class="table-wrap"><table>
<thead><tr><th>Purpose</th><th>Path (default when XDG env var unset)</th></tr></thead>
<tbody>
<tr><td>Configuration</td><td><code>$XDG_CONFIG_HOME/capsule/config.toml</code> (<code>~/.config/capsule/config.toml</code>)</td></tr>
<tr><td>Execution artifacts</td><td><code>$XDG_DATA_HOME/capsule/executions/</code> (<code>~/.local/share/capsule/executions/</code>)</td></tr>
<tr><td>SQLite index (rebuildable)</td><td><code>$XDG_DATA_HOME/capsule/capsule.db</code> (<code>~/.local/share/capsule/capsule.db</code>)</td></tr>
<tr><td>Pseudonymous host ID</td><td><code>$XDG_DATA_HOME/capsule/host-id</code></td></tr>
<tr><td>Disposable cache</td><td><code>$XDG_CACHE_HOME/capsule/temporary/</code> (<code>~/.cache/capsule/temporary/</code>)</td></tr>
</tbody></table></div>
<p>See <a href="/docs/concepts/#artifact-layout">Artifact layout</a> for every file inside an execution directory.</p>

<h2 id="shell-completions">Shell completions</h2>
<p><code>capsule completions</code> is built in and supports Bash, Zsh, and Fish (plus Elvish and PowerShell):</p>
{code_block("""# Bash
$ capsule completions bash > ~/.local/share/bash-completion/completions/capsule

# Zsh (ensure ~/.zfunc is in your $fpath before compinit)
$ mkdir -p ~/.zfunc
$ capsule completions zsh > ~/.zfunc/_capsule

# Fish
$ capsule completions fish > ~/.config/fish/completions/capsule.fish""", "shell")}

<h2 id="updating">Updating Capsule</h2>
<p>Re-run the Cargo install command with <code>--force</code> to pull and rebuild the latest commit on <code>main</code>:</p>
{code_block("$ cargo install --force --locked --git https://github.com/Abhi-Khade/capsule capsule-cli", "shell")}
<p>From a local clone, pull first and reinstall:</p>
{code_block("""$ git pull
$ cargo install --force --locked --path crates/capsule-cli""", "shell")}

<h2 id="uninstalling">Uninstalling Capsule</h2>
<p>Remove the binary installed by Cargo:</p>
{code_block("$ cargo uninstall capsule-cli", "shell")}
<p>This removes only the executable. Your configuration and captured execution artifacts remain intact.</p>

<h2 id="removing-data">Removing local execution data</h2>
{callout("Warning", "Deleting the data directory permanently erases all stored execution artifacts, raw outputs, and <code>capsule.db</code>. Export any evidence you want to keep with <code>capsule export</code> first.", warn=True)}
{code_block("""# Optional: remove only older artifacts safely (dry-run first)
$ capsule prune --older-than-days 30
$ capsule prune --older-than-days 30 --yes

# Or delete all local Capsule config, data, and cache
$ rm -rf "${{XDG_DATA_HOME:-$HOME/.local/share}}/capsule"
$ rm -rf "${{XDG_CONFIG_HOME:-$HOME/.config}}/capsule"
$ rm -rf "${{XDG_CACHE_HOME:-$HOME/.cache}}/capsule" """, "shell")}

<h2 id="offline">Offline installation &amp; checksum verification</h2>
<p>To build on an air-gapped Linux machine, pre-fetch crates on a connected machine with <code>cargo fetch</code> inside a clone, copy the repository and Cargo cache (or vendor directory) across, and build offline:</p>
{code_block("""$ cargo fetch --locked
$ cargo build --release --offline --locked""", "shell")}
<p>Checksum verification for prebuilt release tarballs (<code>sha256sum -c</code>) will be documented here once official GitHub Release assets and checksum files are published.</p>

<h2 id="troubleshooting">Troubleshooting</h2>
<h3>Missing <code>sqlite3</code> or <code>libzstd</code> headers</h3>
<p>If <code>libsqlite3-sys</code> or <code>zstd-sys</code> fails during compilation with <code>could not find system library</code> or missing <code>sqlite3.h</code> / <code>zstd.h</code>, re-run the package command for your distribution in <a href="#system-dependencies">Install system dependencies</a> and confirm <code>pkg-config --modversion sqlite3 libzstd</code> succeeds.</p>

<h3><code>capsule: command not found</code> / <code>Unknown command: capsule</code></h3>
<p>Cargo installs binaries into <code>~/.cargo/bin</code>. Add it to your shell's <code>PATH</code> permanently:</p>
{code_block("""# Works immediately in ALL shells if ~/.local/bin is already on PATH
$ ln -sf ~/.cargo/bin/capsule ~/.local/bin/capsule

# Or add ~/.cargo/bin directly to your shell's PATH:
# Fish
$ fish_add_path ~/.cargo/bin

# Bash
$ echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.bashrc && source ~/.bashrc

# Zsh
$ echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.zshrc && source ~/.zshrc""", "shell")}

<h3><code>cc</code> / linker not found</h3>
<p>Install your distribution's C build tools (<code>base-devel</code> on Arch, <code>build-essential</code> on Ubuntu/Debian, <code>gcc</code> on Fedora).</p>

<h3><code>/proc</code> warning in <code>capsule doctor</code></h3>
<p>In hardened containers where <code>/proc</code> is restricted, core command capture and output diffing still work; process observation is reported honestly as <code>unavailable</code>.</p>
""",
        },
        {
            "url": "/docs/commands/",
            "title": "Command Reference — Capsule",
            "nav_title": "Commands",
            "description": "Complete CLI reference for capsule run, inspect, diff, list, repeat, export, import, verify, report, doctor, config show, prune, and completions.",
            "keywords": "cli reference commands run inspect diff list repeat export import verify report doctor prune",
            "schema_type": "TechArticle",
            "group": "Documentation",
            "body": f"""
<p class="eyebrow">Documentation</p>
<h1>Command reference</h1>
<p class="lead">Every Capsule subcommand preserves clean stdout for machine-readable output (<code>json</code> / <code>ndjson</code>) and sends diagnostics to stderr.</p>

<h2 id="run">capsule run</h2>
<p>Runs a non-interactive Linux command directly inside its own process group (no shell interpretation).</p>
{code_block("$ capsule run [OPTIONS] -- <COMMAND> [ARGS...]", "shell")}
<div class="table-wrap"><table>
<thead><tr><th>Flag</th><th>Purpose</th></tr></thead>
<tbody>
<tr><td><code>--cwd &lt;PATH&gt;</code></td><td>Working directory for the command.</td></tr>
<tr><td><code>--timeout &lt;DUR&gt;</code></td><td>Send <code>SIGTERM</code> to process group after timeout (e.g. <code>500ms</code>, <code>30s</code>, <code>2m</code>); exit <code>124</code>.</td></tr>
<tr><td><code>--grace &lt;DUR&gt;</code></td><td>Wait before escalating to <code>SIGKILL</code> (default <code>5s</code>).</td></tr>
<tr><td><code>--env KEY=VALUE</code></td><td>Repeatable environment override.</td></tr>
<tr><td><code>--clear-env</code></td><td>Start with an empty environment before applying <code>--env</code>.</td></tr>
<tr><td><code>--env-allow &lt;NAME&gt;</code></td><td>Explicitly capture one non-secret env var value.</td></tr>
<tr><td><code>--redact-pattern &lt;REGEX&gt;</code></td><td>Additional regex for best-effort argument/env redaction.</td></tr>
<tr><td><code>--max-output &lt;SIZE&gt;</code></td><td>Cap stored bytes per stream (draining continues past limit).</td></tr>
<tr><td><code>--sample-interval &lt;DUR&gt;</code></td><td><code>/proc</code> sampling interval (<code>0ms</code> disables).</td></tr>
<tr><td><code>--no-tee</code> / <code>--no-capture</code></td><td>Disable terminal mirroring or output persistence.</td></tr>
<tr><td><code>--no-git-context</code> / <code>--no-workspace</code></td><td>Skip Git metadata or before/after workspace snapshot.</td></tr>
<tr><td><code>--label &lt;TEXT&gt;</code>, <code>--tag K=V</code></td><td>Attach searchable label or metadata tags.</td></tr>
<tr><td><code>--format text|json</code></td><td><code>json</code> disables live tee to keep stdout valid JSON.</td></tr>
</tbody></table></div>

<h2 id="inspect">capsule inspect</h2>
<p>Displays a summary of a stored execution (UUID, unique prefix, artifact path, or <code>latest</code>), including its best-effort process tree, workspace mutations, resource metrics, and capture limits.</p>
{code_block("""$ capsule inspect latest
$ capsule inspect latest --stderr
$ capsule inspect latest --stdout --raw
$ capsule inspect latest --format json""", "shell")}

<h2 id="diff">capsule diff</h2>
<p>Compares two immutable artifacts across outcome, command, stdout, stderr, environment, host, process observations, resources, workspace mutations, Git context, and integrity.</p>
{code_block("""$ capsule diff <baseline> <candidate>
$ capsule diff <baseline> <candidate> --diff-mode exact|text|normalized
$ capsule diff <baseline> <candidate> --context 3 --normalize-pattern 'req-[0-9]+'
$ capsule diff <baseline> <candidate> --format text|json|ndjson""", "shell")}

<h2 id="other-commands">Other commands</h2>
<div class="table-wrap"><table>
<thead><tr><th>Command</th><th>Purpose</th></tr></thead>
<tbody>
<tr><td><code>capsule list</code></td><td>Query stored runs (<code>--status</code>, <code>--command</code>, <code>--label</code>, <code>--tag</code>, <code>--limit</code>, <code>--rebuild-index</code>).</td></tr>
<tr><td><code>capsule repeat --runs N -- &lt;cmd&gt;</code></td><td>Explicitly run a command <code>N</code> times and cluster outcomes, stderr signatures, and metric ranges.</td></tr>
<tr><td><code>capsule export &lt;id&gt; -o file.cap</code></td><td>Pack an artifact into tar+zstd (<code>--omit-stdout</code>, <code>--omit-stderr</code>, <code>--omit-git-context</code>).</td></tr>
<tr><td><code>capsule import file.cap</code></td><td>Strictly verify a <code>.cap</code> archive before atomically importing it locally.</td></tr>
<tr><td><code>capsule verify &lt;dir|file.cap&gt;</code></td><td>Validate structure, schema version, path/type safety, size limits, and SHA-256 digests.</td></tr>
<tr><td><code>capsule report &lt;id&gt; [--against &lt;base&gt;]</code></td><td>Render GitHub-Flavored Markdown (or JSON) for PRs and <code>$GITHUB_STEP_SUMMARY</code>.</td></tr>
<tr><td><code>capsule doctor</code></td><td>Check OS, kernel, <code>/proc</code>, storage, <code>capsule.db</code>, and abandoned <code>.tmp-*</code> dirs.</td></tr>
<tr><td><code>capsule config show</code></td><td>Print effective configuration (defaults + <code>config.toml</code> + <code>CAPSULE_*</code> env).</td></tr>
<tr><td><code>capsule prune --older-than-days N</code></td><td>Dry-run by default; requires <code>--yes</code> to delete artifacts.</td></tr>
<tr><td><code>capsule completions &lt;shell&gt;</code></td><td>Generate shell completion scripts.</td></tr>
</tbody></table></div>

<h2 id="exit-codes">Exit codes</h2>
<div class="table-wrap"><table>
<thead><tr><th>Code</th><th>Meaning</th></tr></thead>
<tbody>
<tr><td><code>0..255</code></td><td>Child process normal exit code</td></tr>
<tr><td><code>124</code></td><td>Exceeded <code>--timeout</code></td></tr>
<tr><td><code>125</code></td><td>Launch failure (e.g. invalid working directory)</td></tr>
<tr><td><code>126</code></td><td>Cannot invoke executable (<code>EACCES</code>, <code>ENOEXEC</code>, <code>EISDIR</code>)</td></tr>
<tr><td><code>127</code></td><td>Executable not found (<code>ENOENT</code>)</td></tr>
<tr><td><code>128 + sig</code></td><td>Signal termination or forwarded interrupt (<code>130</code> for <code>SIGINT</code>)</td></tr>
<tr><td><code>70</code></td><td>Internal Capsule error (<code>EX_SOFTWARE</code>)</td></tr>
</tbody></table></div>
""",
        },
        {
            "url": "/docs/concepts/",
            "title": "Concepts & Artifact Format — Capsule",
            "nav_title": "Concepts",
            "description": "How Capsule supervises Linux commands, writes crash-durable artifacts atomically, and compares executions using typed evidence.",
            "keywords": "concepts artifact format manifest stdout.raw stderr.raw checksums staging atomic sqlite",
            "schema_type": "TechArticle",
            "group": "Documentation",
            "body": f"""
<p class="eyebrow">Documentation</p>
<h1>Concepts &amp; artifact format</h1>
<p class="lead">Capsule treats filesystem execution artifacts as the single source of truth. The SQLite database is only a rebuildable index.</p>

<h2 id="supervision">How capture works</h2>
{ARCHITECTURE_SVG}
<div class="concept-grid">
  <div class="concept-card">
    <span class="concept-num">01 &middot; LAUNCH</span>
    <h3>Direct process-group exec</h3>
    <p>Invokes the target directly with <abbr title="Rust Unix CommandExt API that puts the child in its own process group (pgid == pid)"><code>process_group(0)</code></abbr>. No shell wrapper is injected.</p>
  </div>
  <div class="concept-card">
    <span class="concept-num">02 &middot; STREAMS</span>
    <h3>Concurrent 64 KiB pipe drainers</h3>
    <p>Two threads drain <code>stdout</code> and <code>stderr</code> concurrently in fixed 64 KiB buffers straight to <code>.raw</code> files, continuing past <code>--max-output</code> to avoid pipe deadlocks.</p>
  </div>
  <div class="concept-card">
    <span class="concept-num">03 &middot; LIFECYCLE</span>
    <h3>Single authoritative reaper</h3>
    <p>One coordinator loop polls <abbr title="Linux syscall returning both exit status and root-child resource usage in one reap call"><code>wait4(WNOHANG)</code></abbr> (1&ndash;10 ms backoff), forwards <code>SIGINT</code>/<code>SIGTERM</code>, and escalates timeouts to <code>SIGKILL</code>.</p>
  </div>
  <div class="concept-card">
    <span class="concept-num">04 &middot; CONTEXT</span>
    <h3>Sampled procs &amp; workspace</h3>
    <p>Optional <code>/proc</code> polling runs <abbr title="Periodic snapshot; short-lived children may start and exit between samples"><code>sampled_best_effort</code></abbr> keyed by <code>(pid, start_ticks)</code>. Workspace snapshots compare before/after state.</p>
  </div>
</div>

{callout("Limitation", "If a detached descendant inherits <code>stdout</code> or <code>stderr</code> and keeps the pipe open after the root process exits, Capsule's pipe drainers wait for EOF before finalizing the artifact. Likewise, descendants that move into another session or process group can escape process-group timeout signals.", warn=True)}

<h2 id="artifact-layout">What an artifact holds</h2>
<p>Every artifact lives in its own private directory with explicit Unix permissions. No SQLite database is required to inspect, diff, or verify an artifact.</p>
{ARTIFACT_TREE_HTML}

<h2 id="atomic-finalization">Crash-durable finalization</h2>
{FINALIZE_SVG}
<p>If Capsule terminates mid-run, the sibling <code>.tmp-&lt;uuid&gt;/</code> directory and its <code>manifest.partial.json</code> remain untouched on disk. <code>capsule doctor</code> reports them rather than silently deleting them.</p>

<h2 id="diff-model">Evidence &amp; severity model</h2>
<p>Every compared dimension carries an explicit state: <code>identical</code>, <code>different</code>, <code>not_captured</code>, <code>unavailable</code>, <code>redacted</code>, or <code>truncated</code>.</p>
<p>Findings carry a stable code (for example <code>EXIT_CODE_CHANGED</code> or <code>WORKSPACE_FILES_CHANGED</code>), a severity (<code>HIGH</code>, <code>MEDIUM</code>, or <code>INFO</code>), an epistemic confidence label (<code>directly_observed</code>, <code>derived</code>, or <code>hypothesis</code>), evidence references, and any limiting caveats.</p>
""",
        },
        {
            "url": "/docs/limitations/",
            "title": "Limitations — Capsule",
            "nav_title": "Limitations",
            "description": "What Capsule V1 does not capture or guarantee: PTY, /proc sampling, detached descendants, wait4 scope, redaction limits, and causation.",
            "keywords": "limitations pty proc sampling wait4 rusage redaction sha256 root cause",
            "schema_type": "TechArticle",
            "group": "Documentation",
            "body": f"""
<p class="eyebrow">Documentation</p>
<h1>Limitations</h1>
<p class="lead">Capsule documents the boundaries of its evidence so you know what was observed—and what could have been missed.</p>

<h2 id="execution">Execution &amp; signals</h2>
<ul>
  <li><strong>Non-interactive commands only:</strong> Capsule captures piped <code>stdout</code>/<code>stderr</code> and does not record a PTY. Interactive editors and full-screen TUIs may behave differently.</li>
  <li><strong>No implicit shell:</strong> Shell operators (<code>&amp;&amp;</code>, <code>|</code>, globs, <code>$VAR</code>) are not interpreted unless you explicitly run a shell such as <code>capsule run -- bash -lc '...'</code>.</li>
  <li><strong>Process-group boundary &amp; pipe EOF:</strong> Timeouts and forwarded signals target <code>-pgid</code>. Descendants that detach into a new session or process group can escape cleanup, and if an inherited pipe stays open after the root exits, finalization waits for EOF.</li>
  <li><strong>Linux <code>x86_64</code> primary target:</strong> Windows and macOS are not supported in V1.</li>
</ul>

<h2 id="observation">Process, resource &amp; workspace observation</h2>
<ul>
  <li><strong>Sampled process tree:</strong> <code>/proc</code> polling is labeled <code>sampled_best_effort</code>. Short-lived processes can start and exit between samples, and permissions or namespaces may hide entries.</li>
  <li><strong>Resource scope:</strong> <code>wait4(rusage)</code> covers the waited root child process, not a guaranteed total across every descendant. Sampled tree RSS peaks are labeled separately as estimates.</li>
  <li><strong>Workspace attribution:</strong> <code>workspace.json</code> records before/after directory state (defaulting to ignores such as <code>.git</code>, <code>target</code>, and <code>node_modules</code>). Without syscall tracing, Capsule does not attribute which child process changed a file.</li>
  <li><strong>Separate output pipes:</strong> <code>stdout.raw</code> and <code>stderr.raw</code> preserve byte order independently; cross-stream ordering is not guaranteed.</li>
  <li><strong>Truncation:</strong> When <code>--max-output</code> is exceeded, draining continues to prevent deadlock, excess bytes are not stored, and the stream is flagged <code>truncated</code>.</li>
</ul>

<h2 id="interpretation">Interpretation &amp; integrity</h2>
<ul>
  <li><strong>Correlation is not causation:</strong> <code>capsule diff</code> never claims a correlated change caused the outcome change.</li>
  <li><strong>Integrity, not authenticity:</strong> SHA-256 checksums verify internal consistency against the manifest; they do not cryptographically prove who created the archive.</li>
  <li><strong>Best-effort redaction:</strong> Secret heuristics cannot catch every token printed in stdout or stderr. See <a href="/security/">Security &amp; privacy</a>.</li>
</ul>
""",
        },
        {
            "url": "/security/",
            "title": "Security, Privacy & Redaction — Capsule",
            "nav_title": "Security & privacy",
            "description": "How Capsule handles secrets, environment variables, local permissions, redaction limits, and untrusted .cap archive verification.",
            "keywords": "security privacy secrets redaction permissions archive verification tar zstd",
            "schema_type": "TechArticle",
            "group": "Documentation",
            "body": f"""
<p class="eyebrow">Trust &amp; Safety</p>
<h1>Security, privacy &amp; redaction</h1>
<p class="lead">Capsule V1 is privacy-first—not a guarantee that raw command output never contains secrets.</p>

<h2 id="defaults">Default privacy controls</h2>
<ul>
  <li><strong>Local-only:</strong> Zero network uploads or telemetry.</li>
  <li><strong>Restrictive permissions:</strong> Directories use <code>0700</code>; data files and <code>capsule.db</code> use <code>0600</code>.</li>
  <li><strong>Environment variables:</strong> Only variable names and presence are stored by default. Values require explicit <code>--env-allow</code>, and secret-like names (<code>TOKEN</code>, <code>SECRET</code>, <code>PASSWORD</code>, <code>API_KEY</code>, <code>DATABASE_URL</code>, etc.) remain redacted.</li>
  <li><strong>Command arguments:</strong> Common secret flags (<code>--token</code>, <code>--api-key</code>, <code>--password</code>, <code>--secret</code>) and user <code>--redact-pattern</code> regexes are redacted without keeping originals in a side channel.</li>
  <li><strong>Pseudonymous host ID:</strong> Stores a generated local UUID instead of the machine hostname.</li>
</ul>

{callout("Warning", "Commands can still print tokens or credentials directly to stdout or stderr. Review raw streams before sharing an archive, or use <code>--no-capture</code> / <code>capsule export --omit-stdout --omit-stderr</code>.", warn=True)}

<h2 id="archive-safety">Untrusted .cap archive verification</h2>
<p><code>capsule verify</code> streams archives directly from <code>tar</code> + <code>zstd</code> without extracting to disk or executing embedded content. It rejects:</p>
<ul>
  <li>Path traversal (<code>..</code>), absolute paths, and nested paths.</li>
  <li>Symlinks, hardlinks, FIFOs, and device entries.</li>
  <li>Duplicate archive entries.</li>
  <li>Decompression bombs exceeding entry-count, single-file, or total-size limits.</li>
  <li>Unknown major schema versions.</li>
</ul>
<p><code>capsule import</code> runs the same full verification before staging any file locally.</p>

<h2 id="integrity-model">What SHA-256 proves</h2>
<p>Checksums confirm that files inside an artifact match its <code>manifest.json</code> and <code>checksums.json</code>. Someone who edits a file and recomputes every hash creates a newly consistent archive. Digital signatures are out of scope for V1.</p>

<h2 id="website-privacy">Website privacy</h2>
<p>This documentation site sets <strong>no tracking cookies</strong>, loads <strong>no third-party analytics or scripts</strong>, and makes no external font or CDN requests. Your light/dark theme choice is stored only in your browser's <code>localStorage</code> under the key <code>capsule-theme</code>.</p>

<h2 id="reporting">Reporting security issues</h2>
<p>Please report suspected vulnerabilities privately via GitHub Security Advisories on <a href="{GITHUB_URL}/security">github.com/Abhi-Khade/capsule/security</a> rather than opening a public issue.</p>
""",
        },
        {
            "url": "/license/",
            "title": "License & Legal Notes — Capsule",
            "nav_title": "License & legal",
            "description": "Apache-2.0 software license, trademark disclaimer, third-party dependencies, and privacy statement for Capsule.",
            "keywords": "license apache 2.0 legal trademark disclaimer privacy copyright",
            "schema_type": "TechArticle",
            "group": "Project",
            "body": f"""
<p class="eyebrow">Legal</p>
<h1>License &amp; legal notes</h1>

<h2 id="software-license">Apache License 2.0</h2>
<p>Capsule is open-source software licensed under the <a href="https://www.apache.org/licenses/LICENSE-2.0">Apache License, Version 2.0</a>. See the full verbatim license file in the repository at <a href="{GITHUB_URL}/blob/main/LICENSE">LICENSE</a>.</p>
<p>Software is provided &ldquo;as is&rdquo;, without warranties or conditions of any kind.</p>

<h2 id="trademark">Naming &amp; trademark note</h2>
<p>&ldquo;Capsule&rdquo; is used as this open-source project's repository and CLI name. It is not claimed as a registered or legally cleared trademark, and is unaffiliated with unrelated projects using the same name.</p>

<h2 id="third-party">Third-party dependencies</h2>
<p>Capsule uses standard open-source Rust crates (recorded in <code>Cargo.lock</code>) and links against system <code>sqlite3</code> and <code>libzstd</code> libraries. Third-party names mentioned in comparison pages (<code>rr</code>, <code>ReproZip</code>, <code>script(1)</code>, GitHub, Linux) belong to their respective owners.</p>

<h2 id="site-privacy">Website privacy policy</h2>
<p>This static documentation site runs on GitHub Pages with no cookies, no analytics, no tracking pixels, and no user accounts. The only client-side storage used is an optional <code>localStorage</code> entry (<code>capsule-theme</code>) remembering your theme toggle. GitHub Pages itself may log standard HTTP request metadata per GitHub's privacy policy.</p>
""",
        },
        {
            "url": "/about/",
            "title": "About Capsule",
            "nav_title": "About",
            "description": "Who builds Capsule, why it exists, and the engineering principles guiding its local-first Linux design.",
            "keywords": "about capsule author purpose principles rust open source",
            "schema_type": "TechArticle",
            "group": "Project",
            "body": f"""
<p class="eyebrow">Project</p>
<h1>About Capsule</h1>
<p class="lead">Capsule is an open-source, Apache-2.0 Linux CLI built by <a href="https://github.com/Abhi-Khade">Abhi-Khade</a>.</p>

<h2 id="why">Why it exists</h2>
<p>Too much command-line debugging still relies on disappearing terminal scrollback and bare exit codes. When a test fails in CI but passes locally, or stops passing after an unrelated update, reconstructing what actually ran takes guesswork.</p>
<p>Capsule keeps the scope small and practical: wrap the command, preserve honest evidence locally, and make comparing two runs fast and clear.</p>

<h2 id="principles">Engineering principles</h2>
<ul>
  <li><strong>Evidence before interpretation:</strong> Every finding points to a captured field, byte count, hash, or line diff.</li>
  <li><strong>Unknown is not zero:</strong> Missing, sampled, redacted, and truncated values stay explicitly labeled.</li>
  <li><strong>No false completeness:</strong> Never describe a <code>/proc</code> snapshot as a full syscall trace or deterministic replay.</li>
  <li><strong>Local-first utility:</strong> Useful offline on day one with no account or hosted backend.</li>
</ul>
<p>Source code and issue tracking live on <a href="{GITHUB_URL}">GitHub</a>.</p>

<h2 id="naming">Project name</h2>
<p>&ldquo;Capsule&rdquo; is used here as an open-source project and CLI name; it is not claimed as a registered trademark. See <a href="/license/">License &amp; legal notes</a>.</p>
""",
        },
        {
            "url": "/faq/",
            "title": "FAQ — Capsule",
            "nav_title": "FAQ",
            "description": "Frequently asked questions about Capsule: root access, shell operators, privacy, Tracebox/rr differences, and CI usage.",
            "keywords": "faq questions help root shell privacy windows macos ci",
            "schema_type": "FAQPage",
            "group": "Project",
            "body": f"""
<p class="eyebrow">Project</p>
<h1>Frequently asked questions</h1>

<h2 id="need-root">Does Capsule require root, ptrace, or eBPF?</h2>
<p>No. Default capture uses standard pipes, <code>wait4(2)</code>, and readable <code>/proc</code> entries as your normal user.</p>

<h2 id="shell-operators">Why didn't <code>&amp;&amp;</code> or <code>|</code> work?</h2>
<p>Capsule executes the command after <code>--</code> directly to avoid shell quoting surprises. Pass a shell explicitly when needed: <code>capsule run -- bash -lc 'make test &amp;&amp; make build'</code>.</p>

<h2 id="upload-data">Does Capsule upload anything?</h2>
<p>No. V1 is strictly local-only with zero telemetry. Sharing an artifact happens only when you run <code>capsule export</code> and send the <code>.cap</code> file yourself.</p>

<h2 id="delete-db">What happens if I delete <code>capsule.db</code>?</h2>
<p>Nothing is lost. Artifacts under <code>executions/&lt;uuid&gt;/</code> are authoritative. Run <code>capsule list --rebuild-index</code> to recreate the SQLite index from disk.</p>

<h2 id="platforms">Does it support macOS or Windows?</h2>
<p>Not in V1. Capsule targets Linux (<code>x86_64</code> primary) because it relies directly on Linux process groups, <code>wait4(rusage)</code>, and <code>/proc</code>.</p>

<h2 id="replay">Can Capsule replay a failed run step-by-step?</h2>
<p>No. For deterministic record/replay debugging, use <a href="/compare/rr/">rr</a>. Capsule focuses on fast command-level evidence and run-to-run comparison.</p>
""",
        },
        {
            "url": "/changelog/",
            "title": "Changelog — Capsule",
            "nav_title": "Changelog",
            "description": "Release history for Capsule CLI, artifact schema, and execution forensics capabilities.",
            "keywords": "changelog releases version 0.1.0 updates",
            "schema_type": "TechArticle",
            "group": "Project",
            "body": f"""
<p class="eyebrow">Project</p>
<h1>Changelog</h1>

<h2 id="v0-1-0">0.1.0 (schema 1.0.0)</h2>
<p>Initial Linux <code>x86_64</code> release covering the full execution forensics loop:</p>
<ul>
  <li>Process-group command supervisor with concurrent 64 KiB pipe draining, <code>SIGTERM</code> &rarr; grace &rarr; <code>SIGKILL</code> escalation, <code>SIGINT</code> forwarding, and single <code>wait4(rusage)</code> reap path.</li>
  <li>Atomic sibling staging (<code>executions/.tmp-&lt;uuid&gt;/</code>), <code>fsync</code> durability sequence, <code>stdout.raw</code> / <code>stderr.raw</code>, streaming SHA-256, <code>events.jsonl</code>, <code>checksums.json</code>, and <code>0700</code>/<code>0600</code> permissions.</li>
  <li>Rebuildable SQLite index (<code>capsule.db</code>), <code>list</code> filters, <code>inspect</code> (with ASCII process tree and <code>--raw</code> output), <code>doctor</code>, <code>config show</code>, <code>prune</code>, and shell completions.</li>
  <li>3-mode <code>diff</code> engine (<code>exact</code>, <code>text</code> with context lines, <code>normalized</code>), side-by-side resource table, subprocess added/removed diffing, and deterministic <code>HIGH</code>/<code>MEDIUM</code>/<code>INFO</code> findings.</li>
  <li>Before/after bounded workspace mutation snapshots (<code>workspace.json</code>).</li>
  <li>Flaky-test repeat analysis (<code>capsule repeat --runs N</code>) with exact and normalized stderr clustering.</li>
  <li>Portable <code>.cap</code> (tar + zstd) <code>export</code>, hardened streaming <code>verify</code>, atomic <code>import</code>, and Markdown <code>report</code> with GitHub Actions example.</li>
</ul>
<p>Track commits on <a href="{GITHUB_URL}/commits/main">GitHub</a>.</p>
""",
        },
    ]
