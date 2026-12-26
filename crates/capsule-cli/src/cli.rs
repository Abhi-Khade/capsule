//! Clap CLI definition for the `capsule` executable.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;

#[derive(Debug, Parser)]
#[command(
    name = "capsule",
    about = "Capture Linux command execution evidence and compare runs",
    version,
    disable_help_subcommand = false
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Run a non-interactive Linux command under Capsule supervision.
    Run(RunArgs),
    /// List locally stored executions.
    List(ListArgs),
    /// Inspect one execution artifact by ID, prefix, path, or `latest`.
    Inspect(InspectArgs),
    /// Compare two execution artifacts and report evidence-backed differences.
    Diff(DiffArgs),
    /// Export an execution artifact to a portable `.cap` (tar + zstd) archive.
    Export(ExportArgs),
    /// Strictly verify and import a `.cap` archive into local storage.
    Import(ImportArgs),
    /// Generate a Markdown or JSON report (single run or comparison) for CI/PR summaries.
    Report(ReportArgs),
    /// Explicitly run a command N times to analyze flakiness and variance.
    Repeat(RepeatArgs),
    /// Verify integrity and safety of an artifact directory or `.cap` archive.
    Verify(VerifyArgs),
    /// Check Linux kernel, /proc, storage, SQLite index, and staging recovery health.
    Doctor(DoctorArgs),
    /// Inspect effective Capsule configuration.
    Config(ConfigArgs),
    /// Remove old committed execution artifacts (dry-run unless --yes is passed).
    Prune(PruneArgs),
    /// Generate shell completion scripts.
    Completions(CompletionsArgs),
    /// Print Capsule version and schema metadata.
    Version,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DiffOutputFormat {
    Text,
    Json,
    Ndjson,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    /// Working directory for the command (defaults to current directory).
    #[arg(long)]
    pub cwd: Option<PathBuf>,

    /// Maximum runtime before sending SIGTERM to the process group (e.g., 500ms, 10s, 2m).
    #[arg(long)]
    pub timeout: Option<String>,

    /// Grace period between SIGTERM and SIGKILL escalation.
    #[arg(long)]
    pub grace: Option<String>,

    /// Explicit environment override (KEY=VALUE); repeatable.
    #[arg(long = "env", value_name = "KEY=VALUE")]
    pub env: Vec<OsString>,

    /// Start with a cleared environment before applying --env overrides.
    #[arg(long)]
    pub clear_env: bool,

    /// Explicitly allow a non-secret environment variable's value to be captured.
    #[arg(long = "env-allow", value_name = "NAME")]
    pub env_allow: Vec<String>,

    /// Additional regex pattern used for best-effort argument/env-name redaction.
    #[arg(long = "redact-pattern", value_name = "REGEX")]
    pub redact_pattern: Vec<String>,

    /// Human-readable label for this execution.
    #[arg(long)]
    pub label: Option<String>,

    /// Metadata tag (KEY=VALUE); repeatable.
    #[arg(long = "tag", value_name = "KEY=VALUE")]
    pub tag: Vec<String>,

    /// Maximum stored bytes per stream (e.g., 64KiB, 10MiB). Draining continues past limit.
    #[arg(long)]
    pub max_output: Option<String>,

    /// `/proc` sampling interval (e.g., 250ms, 1s; 0ms disables sampling).
    #[arg(long)]
    pub sample_interval: Option<String>,

    /// Do not mirror captured stdout/stderr live to the terminal.
    #[arg(long)]
    pub no_tee: bool,

    /// Disable output stream capture (pipes are still drained to avoid deadlocks).
    #[arg(long)]
    pub no_capture: bool,

    /// Disable optional Git working-tree metadata collection.
    #[arg(long)]
    pub no_git_context: bool,

    /// Disable before/after workspace mutation snapshotting.
    #[arg(long)]
    pub no_workspace: bool,

    /// Additional directory/file name to ignore during workspace snapshots.
    #[arg(long = "workspace-ignore", value_name = "NAME")]
    pub workspace_ignore: Vec<String>,

    /// Run without writing an execution artifact to disk.
    #[arg(long)]
    pub no_persist: bool,

    /// Summary output format (`json` disables live tee to keep stdout valid JSON).
    #[arg(long, value_enum)]
    pub format: Option<OutputFormat>,

    /// Executable and exact argument vector (no shell interpretation).
    #[arg(last = true, required = true, allow_hyphen_values = true, value_name = "COMMAND")]
    pub command: Vec<OsString>,
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Filter by outcome status (`ok`, `failed`, `exited`, `timed_out`, `interrupted`, `signaled`).
    #[arg(long)]
    pub status: Option<String>,

    /// Filter by substring in command line.
    #[arg(long)]
    pub command: Option<String>,

    /// Filter by exact label.
    #[arg(long)]
    pub label: Option<String>,

    /// Filter by tag (KEY=VALUE).
    #[arg(long)]
    pub tag: Option<String>,

    /// Maximum number of rows to display.
    #[arg(long)]
    pub limit: Option<usize>,

    /// Rebuild `capsule.db` from committed artifact manifests before listing.
    #[arg(long)]
    pub rebuild_index: bool,

    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

#[derive(Debug, Args)]
pub struct InspectArgs {
    /// Execution ID, unique prefix, artifact directory path, or `latest`.
    pub target: String,

    /// Display captured stdout content.
    #[arg(long, conflicts_with = "stderr")]
    pub stdout: bool,

    /// Display captured stderr content.
    #[arg(long, conflicts_with = "stdout")]
    pub stderr: bool,

    /// Write exact raw bytes (only valid with --stdout or --stderr).
    #[arg(long)]
    pub raw: bool,

    /// Maximum bytes shown in text preview mode.
    #[arg(long, default_value_t = 65_536)]
    pub max_bytes: usize,

    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DiffModeArg {
    Exact,
    Text,
    Normalized,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ReportFormat {
    Markdown,
    Json,
}

#[derive(Debug, Args)]
pub struct DiffArgs {
    /// Baseline execution ID, prefix, path, or `latest`.
    pub baseline: String,

    /// Candidate execution ID, prefix, path, or `latest`.
    pub candidate: String,

    /// Output comparison mode (`exact`, `text` with context, or `normalized`).
    #[arg(long, value_enum, default_value_t = DiffModeArg::Text)]
    pub diff_mode: DiffModeArg,

    /// Unchanged context lines retained around diff hunks.
    #[arg(long, default_value_t = 2)]
    pub context: usize,

    /// Extra regex pattern masked when `--diff-mode normalized` is used.
    #[arg(long = "normalize-pattern", value_name = "REGEX")]
    pub normalize_pattern: Vec<String>,

    /// Maximum bytes read per stream when computing text diffs.
    #[arg(long, default_value_t = 262_144)]
    pub max_bytes: usize,

    /// Maximum lines per stream fed into bounded diff table.
    #[arg(long, default_value_t = 400)]
    pub max_lines: usize,

    #[arg(long, value_enum, default_value_t = DiffOutputFormat::Text)]
    pub format: DiffOutputFormat,
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    /// Path to a `.cap` archive file to verify and import.
    pub archive: PathBuf,

    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

#[derive(Debug, Args)]
pub struct ReportArgs {
    /// Target execution ID, prefix, path, or `latest`.
    pub target: String,

    /// Optional baseline execution to generate a comparison report instead.
    #[arg(long)]
    pub against: Option<String>,

    /// Output comparison mode when `--against` is set.
    #[arg(long, value_enum, default_value_t = DiffModeArg::Text)]
    pub diff_mode: DiffModeArg,

    #[arg(long, value_enum, default_value_t = ReportFormat::Markdown)]
    pub format: ReportFormat,
}

#[derive(Debug, Args)]
pub struct RepeatArgs {
    /// Number of sequential supervised runs to execute (must be >= 2).
    #[arg(long, default_value_t = 3)]
    pub runs: usize,

    /// Optional per-run timeout (e.g., 5s, 2m).
    #[arg(long)]
    pub timeout: Option<String>,

    /// Working directory for each run.
    #[arg(long)]
    pub cwd: Option<PathBuf>,

    /// Disable before/after workspace snapshots for repeated runs.
    #[arg(long)]
    pub no_workspace: bool,

    /// Disable Git metadata collection.
    #[arg(long)]
    pub no_git_context: bool,

    /// Extra regex pattern masked when clustering normalized stderr signatures.
    #[arg(long = "normalize-pattern", value_name = "REGEX")]
    pub normalize_pattern: Vec<String>,

    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,

    /// Executable and exact argument vector (no shell interpretation).
    #[arg(last = true, required = true, allow_hyphen_values = true, value_name = "COMMAND")]
    pub command: Vec<OsString>,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Execution ID, unique prefix, artifact directory path, or `latest`.
    pub target: String,

    /// Destination `.cap` archive path.
    #[arg(long, short = 'o')]
    pub output: PathBuf,

    /// Omit `stdout.raw` from the exported archive.
    #[arg(long)]
    pub omit_stdout: bool,

    /// Omit `stderr.raw` from the exported archive.
    #[arg(long)]
    pub omit_stderr: bool,

    /// Omit `git-context.json` from the exported archive.
    #[arg(long)]
    pub omit_git_context: bool,

    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

#[derive(Debug, Args)]
pub struct VerifyArgs {
    /// Path to an artifact directory or `.cap` archive file.
    pub target: PathBuf,

    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

#[derive(Debug, Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: ConfigSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum ConfigSubcommand {
    /// Display effective configuration with defaults and env overrides applied.
    Show {
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
}

#[derive(Debug, Args)]
pub struct PruneArgs {
    /// Remove artifacts older than this many days (falls back to config `retention_days`).
    #[arg(long)]
    pub older_than_days: Option<u64>,

    /// Actually delete matched artifacts (without this flag, prune runs as a dry-run).
    #[arg(long)]
    pub yes: bool,

    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

#[derive(Debug, Args)]
pub struct CompletionsArgs {
    pub shell: Shell,
}
