//! Implementation of `capsule diff` (exact, text with context, and normalized modes).

use std::process::ExitCode;

use capsule_core::diff::{DiffOptions, OutputDiffMode, compare_artifacts};
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::XdgPaths;
use capsule_core::report::{render_diff_ndjson, render_diff_text, should_use_color};
use capsule_core::storage::resolve_artifact_ref;

use crate::cli::{DiffArgs, DiffModeArg, DiffOutputFormat};

pub fn map_diff_mode(arg: DiffModeArg) -> OutputDiffMode {
    match arg {
        DiffModeArg::Exact => OutputDiffMode::Exact,
        DiffModeArg::Text => OutputDiffMode::Text,
        DiffModeArg::Normalized => OutputDiffMode::Normalized,
    }
}

pub fn execute(args: DiffArgs) -> ExitCode {
    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let baseline = match resolve_artifact_ref(&paths, &args.baseline) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("capsule: error: baseline: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };
    let candidate = match resolve_artifact_ref(&paths, &args.candidate) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("capsule: error: candidate: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    let opts = DiffOptions {
        mode: map_diff_mode(args.diff_mode),
        max_bytes: args.max_bytes,
        max_lines: args.max_lines,
        context_lines: args.context,
        normalize_patterns: args.normalize_pattern,
        ..DiffOptions::default()
    };
    let report = compare_artifacts(&baseline, &candidate, opts);

    match args.format {
        DiffOutputFormat::Json => match serde_json::to_string_pretty(&report) {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("capsule: error: failed serializing diff JSON: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        },
        DiffOutputFormat::Ndjson => match render_diff_ndjson(&report) {
            Ok(ndjson) => print!("{ndjson}"),
            Err(err) => {
                eprintln!("capsule: error: failed serializing diff NDJSON: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        },
        DiffOutputFormat::Text => {
            let color = should_use_color(unsafe { libc::isatty(libc::STDOUT_FILENO) == 1 });
            print!("{}", render_diff_text(&report, color));
        }
    }

    ExitCode::SUCCESS
}
