"""Search-driven guides, fair comparisons, examples, blog, roadmap, and contributing pages."""

from pages_core import (
    GITHUB_URL,
    REAL_DIFF_OUTPUT,
    REAL_EXPORT_VERIFY,
    REAL_INSPECT_OUTPUT,
    REAL_REPEAT_OUTPUT,
    REAL_REPORT_MD,
    callout,
    code_block,
)


def get_extra_pages():
    return [
        {
            "url": "/guides/works-locally-fails-in-ci/",
            "title": "Debugging 'works locally, fails in CI' — Capsule",
            "nav_title": "Local vs CI",
            "description": "Capture a passing local run and a failing CI run as portable .cap archives, import the CI artifact, and diff them side-by-side.",
            "keywords": "works locally fails in ci debugging github actions diff artifact import export",
            "schema_type": "TechArticle",
            "group": "Guides",
            "body": f"""
<p class="eyebrow">Guide</p>
<h1>Debugging &ldquo;works locally, fails in CI&rdquo;</h1>
<p class="lead">Instead of squinting at two unrelated logs, compare both executions as portable, integrity-checkable artifacts.</p>

<h2 id="capture-local">1. Capture your passing local run</h2>
{code_block("$ capsule run --label local-pass -- cargo test --workspace", "shell")}

<h2 id="capture-ci">2. Capture and export the failing CI run</h2>
<p>In CI, run the same command under Capsule and upload the <code>.cap</code> file even when the step fails (<code>if: always()</code>). See the <a href="/guides/github-actions/">GitHub Actions guide</a>.</p>
{code_block("""$ capsule run --label ci-fail -- cargo test --workspace
$ capsule export latest --output ./ci-fail.cap""", "shell")}

<h2 id="import-and-diff">3. Import and compare locally</h2>
{code_block("""$ capsule import ./ci-fail.cap
$ capsule diff <local-pass-id> <ci-fail-id>
$ capsule diff <local-pass-id> <ci-fail-id> --diff-mode normalized""", "shell")}
<p>Look first at <code>OUTCOME</code>, <code>EXECUTABLE_RESOLUTION_CHANGED</code>, <code>ENVIRONMENT_KEYS_CHANGED</code>, <code>HOST_KERNEL_CHANGED</code>, <code>WORKSPACE_FILES_CHANGED</code>, and <code>STDERR_CHANGED</code>.</p>
{callout("Note", "If a difference appears alongside a failure (such as a newer kernel release or higher memory usage), treat it as a clue to test—not proof of root cause.")}
""",
        },
        {
            "url": "/guides/debug-intermittent-failures/",
            "title": "Debugging flaky builds and tests — Capsule",
            "nav_title": "Flaky tests",
            "description": "Use capsule repeat to run an intermittent command N times, cluster stderr signatures, and inspect exit-code and resource variance.",
            "keywords": "flaky test intermittent failure repeat analysis clustering stderr variance",
            "schema_type": "TechArticle",
            "group": "Guides",
            "body": f"""
<p class="eyebrow">Guide</p>
<h1>Debugging intermittent failures</h1>
<p class="lead">Use <code>capsule repeat</code> when a command passes on one attempt and fails on another.</p>

<h2 id="run-repeat">Run repeated attempts explicitly</h2>
{code_block("$ capsule repeat --runs 10 -- cargo test flaky_case", "shell")}
<p>Real output from a 3-run alternating test:</p>
{code_block(REAL_REPEAT_OUTPUT, "output")}

<h2 id="cluster">Inspect failures vs passes</h2>
<p>Every attempt is stored with a shared <code>repeat_group</code> tag. Request JSON output to grab specific execution IDs from each cluster and diff one passing run against one failing run:</p>
{code_block("""$ capsule repeat --runs 10 --format json -- cargo test flaky_case > repeat.json
$ capsule diff <pass-id> <fail-id> --diff-mode normalized""", "shell")}

{callout("Warning", "Capsule never repeats commands automatically. Commands executed via <code>capsule repeat</code> may mutate files, databases, or external services.", warn=True)}
""",
        },
        {
            "url": "/guides/compare-command-output/",
            "title": "Comparing two command runs — Capsule",
            "nav_title": "Compare runs",
            "description": "Choose between exact, text (with context), and normalized diff modes in capsule diff without ever altering raw captured output.",
            "keywords": "compare command output diff exact text normalized timestamps uuid",
            "schema_type": "TechArticle",
            "group": "Guides",
            "body": f"""
<p class="eyebrow">Guide</p>
<h1>Comparing two command runs</h1>
<p class="lead">Capsule always compares raw SHA-256 hashes first, then applies your chosen diff mode without altering the stored <code>.raw</code> files.</p>

<h2 id="modes">Three output diff modes</h2>
<div class="table-wrap"><table>
<thead><tr><th>Mode</th><th>Flag</th><th>Best for</th></tr></thead>
<tbody>
<tr><td><code>exact</code></td><td><code>--diff-mode exact</code></td><td>Fast CI gates checking byte count &amp; SHA-256 only.</td></tr>
<tr><td><code>text</code></td><td><code>--diff-mode text</code></td><td>Default bounded line diff with surrounding context lines (<code>--context 2</code>).</td></tr>
<tr><td><code>normalized</code></td><td><code>--diff-mode normalized</code></td><td>Hiding volatile timestamps, UUIDs, <code>/tmp/...</code> paths, and durations (<code>--normalize-pattern</code> for custom tokens).</td></tr>
</tbody></table></div>

<h2 id="examples">Examples</h2>
{code_block("""# Raw hash check only
$ capsule diff base cand --diff-mode exact

# Text diff with 4 context lines
$ capsule diff base cand --context 4

# Ignore noisy timestamps and request IDs
$ capsule diff base cand --diff-mode normalized --normalize-pattern 'req-[0-9]+'

# Machine-readable NDJSON findings (one JSON object per line)
$ capsule diff base cand --format ndjson""", "shell")}
""",
        },
        {
            "url": "/guides/github-actions/",
            "title": "GitHub Actions CI setup — Capsule",
            "nav_title": "GitHub Actions",
            "description": "Run tests under Capsule in GitHub Actions, write Markdown evidence to $GITHUB_STEP_SUMMARY, and upload .cap artifacts even on failure.",
            "keywords": "github actions ci workflow summary artifact upload always",
            "schema_type": "TechArticle",
            "group": "Guides",
            "body": f"""
<p class="eyebrow">Guide</p>
<h1>GitHub Actions setup</h1>
<p class="lead">Keep evidence from failing CI jobs automatically using <code>if: always()</code>, <code>capsule report</code>, and <code>capsule export</code>.</p>

<h2 id="workflow">Workflow example</h2>
{code_block("""- name: Run tests under Capsule
  run: ./target/release/capsule run --label ci -- cargo test --workspace

- name: Write Markdown summary even on failure
  if: always()
  run: ./target/release/capsule report latest --format markdown >> "$GITHUB_STEP_SUMMARY" || true

- name: Export .cap artifact even on failure
  if: always()
  run: ./target/release/capsule export latest --output ./ci-run.cap || true

- name: Upload artifact
  if: always()
  uses: actions/upload-artifact@v4
  with:
    name: capsule-ci-evidence
    path: ./ci-run.cap
    if-no-files-found: warn""", "yaml")}

<h2 id="summary-output">Example Markdown output</h2>
{code_block(REAL_REPORT_MD, "markdown", diff_mode=True)}
<p>Full workflow file: <a href="{GITHUB_URL}/blob/main/.github/workflows/capsule-evidence-example.yml">.github/workflows/capsule-evidence-example.yml</a>.</p>
""",
        },
        {
            "url": "/compare/rr/",
            "title": "Capsule vs rr — Fair comparison",
            "nav_title": "vs rr",
            "description": "How Capsule (command-level execution forensics and diffing) compares with rr (deterministic record/replay debugging).",
            "keywords": "compare capsule rr deterministic replay gdb debugging",
            "schema_type": "TechArticle",
            "group": "Compare",
            "body": f"""
<p class="eyebrow">Compare</p>
<h1>Capsule vs rr</h1>
<p class="lead">These tools solve different stages of debugging and complement each other well.</p>

<div class="table-wrap"><table>
<thead><tr><th>Area</th><th>Capsule</th><th>rr</th></tr></thead>
<tbody>
<tr><td>Primary job</td><td>Capture command evidence and compare two runs</td><td>Deterministic record/replay and reverse debugging with GDB</td></tr>
<tr><td>Inspection level</td><td>Command, raw streams, sampled <code>/proc</code> tree, resources, workspace delta</td><td>Instruction/syscall-level deterministic execution inside GDB</td></tr>
<tr><td>Privileges / mechanism</td><td>Unprivileged pipes, <code>wait4</code>, <code>/proc</code> polling</td><td>Performance counters + ptrace recording</td></tr>
<tr><td>Best used when</td><td>A build/test behaves differently across runs or CI</td><td>You need to step backward through a crash inside a specific binary</td></tr>
</tbody></table></div>

<p>Use <strong>Capsule</strong> first to see what changed between a passing and failing run. Reach for <strong>rr</strong> when you already know which binary failed and need instruction-level reverse debugging.</p>
""",
        },
        {
            "url": "/compare/reprozip/",
            "title": "Capsule vs ReproZip — Fair comparison",
            "nav_title": "vs ReproZip",
            "description": "How Capsule compares with ReproZip for Linux command capture, packaging, and run-to-run comparison.",
            "keywords": "compare capsule reprozip ptrace reproducibility packaging",
            "schema_type": "TechArticle",
            "group": "Compare",
            "body": f"""
<p class="eyebrow">Compare</p>
<h1>Capsule vs ReproZip</h1>
<p class="lead">ReproZip traces system calls to package reproducible experiments; Capsule captures fast command-level evidence to compare runs.</p>

<div class="table-wrap"><table>
<thead><tr><th>Area</th><th>Capsule</th><th>ReproZip</th></tr></thead>
<tbody>
<tr><td>Primary job</td><td>Execution forensics and run-to-run comparison</td><td>Tracing dependencies and unpacking experiments to reproduce them</td></tr>
<tr><td>Tracing mechanism</td><td>Pipes, <code>wait4</code>, best-effort <code>/proc</code> polling</td><td><code>ptrace</code> system-call tracing</td></tr>
<tr><td>Run comparison</td><td>Built-in 3-mode diff, resource table, subprocess diff, workspace delta</td><td>Focused on pack/unpack reproduction</td></tr>
<tr><td>Best used when</td><td>Investigating why two command executions differed</td><td>Shipping a full dependency bundle so another machine can re-run an experiment</td></tr>
</tbody></table></div>
""",
        },
        {
            "url": "/compare/script-command/",
            "title": "Capsule vs script(1) — Fair comparison",
            "nav_title": "vs script(1)",
            "description": "How Capsule compares with the classic Unix script(1) terminal recorder.",
            "keywords": "compare capsule script command typescript pty logging",
            "schema_type": "TechArticle",
            "group": "Compare",
            "body": f"""
<p class="eyebrow">Compare</p>
<h1>Capsule vs <code>script(1)</code></h1>
<p class="lead"><code>script(1)</code> records interactive terminal sessions over a PTY; Capsule captures structured, comparable evidence for non-interactive commands.</p>

<div class="table-wrap"><table>
<thead><tr><th>Area</th><th>Capsule</th><th><code>script(1)</code></th></tr></thead>
<tbody>
<tr><td>Interactive PTY</td><td>No (non-interactive commands only)</td><td>Yes</td></tr>
<tr><td>Stream separation</td><td>Separate <code>stdout.raw</code> and <code>stderr.raw</code></td><td>Combined terminal output stream</td></tr>
<tr><td>Metadata &amp; context</td><td>Exit/signal/timeout, host, env keys, Git, <code>/proc</code>, resources, workspace delta</td><td>Raw terminal typescript (plus optional timing file)</td></tr>
<tr><td>Comparison &amp; integrity</td><td>Built-in <code>diff</code>, SHA-256 verification, <code>.cap</code> archive</td><td>Manual text inspection</td></tr>
</tbody></table></div>
<p>Use <code>script(1)</code> for interactive terminal sessions; use Capsule for automated builds, tests, scripts, and CI comparisons.</p>
""",
        },
        {
            "url": "/examples/",
            "title": "Real Debugging Example — Capsule",
            "nav_title": "Examples",
            "description": "Walk through a real command capture, inspection, diff, export, and verification recorded directly with Capsule 0.1.0.",
            "keywords": "examples real output inspect diff export verify walkthrough",
            "schema_type": "TechArticle",
            "group": "Project",
            "body": f"""
<p class="eyebrow">Examples</p>
<h1>Real captured case</h1>
<p class="lead">Every block below is verbatim output from <code>capsule 0.1.0</code> on Linux <code>x86_64</code> (paths normalized to <code>/work/demo</code>).</p>

<h2 id="inspect-case">Inspect the failing run</h2>
{code_block(REAL_INSPECT_OUTPUT, "capsule inspect 86286b69")}

<h2 id="diff-case">Compare passing vs failing run</h2>
{code_block(REAL_DIFF_OUTPUT, "capsule diff 13f67d2b 86286b69", diff_mode=True)}

<h2 id="export-case">Export &amp; verify portable archive</h2>
{code_block(REAL_EXPORT_VERIFY, "capsule export / verify")}
""",
        },
        {
            "url": "/blog/",
            "title": "Blog — Capsule",
            "nav_title": "Blog",
            "description": "Engineering notes and design write-ups from building Capsule.",
            "keywords": "blog engineering notes root cause correlation design",
            "schema_type": "TechArticle",
            "group": "Project",
            "body": f"""
<p class="eyebrow">Blog</p>
<h1>Engineering notes</h1>

<h2 id="why-no-root-cause">Why Capsule refuses to claim root cause</h2>
<p>Two runs rarely differ in only one variable. A CI run might fail with a different stderr message <em>and</em> a newer kernel <em>and</em> higher peak RSS. Reporting &ldquo;root cause found: kernel changed&rdquo; sounds confident—and sends developers down the wrong path.</p>
<p>Instead, Capsule emits typed facts (<code>directly_observed</code> or <code>derived</code>) paired with explicit caveats. Severity (<code>HIGH</code>, <code>MEDIUM</code>, <code>INFO</code>) measures how important the observed difference is—never how certain we are about why it happened.</p>
""",
        },
        {
            "url": "/roadmap/",
            "title": "Roadmap — Capsule",
            "nav_title": "Roadmap",
            "description": "What is shipped in Capsule 0.1.0 and what is planned next.",
            "keywords": "roadmap planned features future releases",
            "schema_type": "TechArticle",
            "group": "Project",
            "body": f"""
<p class="eyebrow">Project</p>
<h1>Roadmap</h1>

<h2 id="shipped">Shipped (0.1.0)</h2>
<ul>
  <li>Process-group supervision, concurrent raw-byte draining, single <code>wait4(rusage)</code> reap path.</li>
  <li>Atomic staging artifacts, streaming SHA-256, rebuildable SQLite index.</li>
  <li>Process tree rendering, resource comparison table, 3-mode output diff (<code>exact</code>/<code>text</code>/<code>normalized</code>).</li>
  <li>Bounded before/after workspace mutation snapshots (<code>workspace.json</code>).</li>
  <li><code>capsule repeat</code> flaky-test clustering, <code>export</code>/<code>import</code>/<code>verify</code>, Markdown <code>report</code>, and GitHub Actions example.</li>
</ul>

<h2 id="planned">Planned next</h2>
<ul>
  <li>Checksum-verified prebuilt Linux <code>x86_64</code> (and tested <code>aarch64</code>) release binaries.</li>
  <li>Published overhead benchmarks against unwrapped commands.</li>
  <li>Optional opt-in deeper tracing mode (kept strictly separate from the unprivileged default).</li>
  <li>Optional signed artifacts for provenance verification.</li>
</ul>
""",
        },
        {
            "url": "/contributing/",
            "title": "Contributing — Capsule",
            "nav_title": "Contributing",
            "description": "How to build, test, and contribute to Capsule while preserving its engineering invariants.",
            "keywords": "contributing development cargo test invariants",
            "schema_type": "TechArticle",
            "group": "Project",
            "body": f"""
<p class="eyebrow">Project</p>
<h1>Contributing</h1>
<p class="lead">Contributions are welcome on <a href="{GITHUB_URL}">GitHub</a>.</p>

<h2 id="dev-checks">Run checks locally</h2>
{code_block("""$ cargo test --workspace
$ cargo build --release""", "shell")}

<h2 id="invariants">Core invariants to preserve</h2>
<ul>
  <li>Keep <code>capsule-core</code> free of CLI parsing, terminal colors, and process-supervision syscalls.</li>
  <li>Maintain a single authoritative wait/reap path (<code>wait4(2)</code>) inside <code>capsule-supervisor</code>.</li>
  <li>Preserve raw bytes (<code>stdout.raw</code>, <code>stderr.raw</code>, <code>OsString</code>); never coerce missing metrics to zero.</li>
  <li>Never present correlated diff findings as proven root causes.</li>
  <li>Include tests for process lifecycle, <code>/proc</code> parsing, archive validation, and redaction changes.</li>
</ul>
""",
        },
    ]
