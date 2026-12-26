//! Implementation of `capsule report` (Markdown / JSON for PRs and `$GITHUB_STEP_SUMMARY`).

use std::process::ExitCode;

use capsule_core::diff::{DiffOptions, compare_artifacts};
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::XdgPaths;
use capsule_core::report::{render_diff_markdown, render_inspect_markdown};
use capsule_core::storage::resolve_artifact_ref;

use crate::cli::{ReportArgs, ReportFormat};
use crate::commands::diff::map_diff_mode;

pub fn execute(args: ReportArgs) -> ExitCode {
    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let target = match resolve_artifact_ref(&paths, &args.target) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("capsule: error: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    if let Some(ref baseline_ref) = args.against {
        let baseline = match resolve_artifact_ref(&paths, baseline_ref) {
            Ok(a) => a,
            Err(err) => {
                eprintln!("capsule: error: baseline: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        };
        let opts = DiffOptions {
            mode: map_diff_mode(args.diff_mode),
            ..DiffOptions::default()
        };
        let report = compare_artifacts(&baseline, &target, opts);
        match args.format {
            ReportFormat::Markdown => print!("{}", render_diff_markdown(&report)),
            ReportFormat::Json => {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            }
        }
    } else {
        match args.format {
            ReportFormat::Markdown => print!("{}", render_inspect_markdown(&target)),
            ReportFormat::Json => {
                let payload = serde_json::json!({
                    "manifest": target.manifest,
                    "git_context": target.git_context,
                    "workspace": target.workspace,
                    "integrity": target.integrity,
                });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap());
            }
        }
    }

    ExitCode::SUCCESS
}
