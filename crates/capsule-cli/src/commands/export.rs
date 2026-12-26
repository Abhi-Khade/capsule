//! Implementation of `capsule export`.

use std::process::ExitCode;

use capsule_core::archive::{ExportOptions, export_artifact};
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::XdgPaths;
use capsule_core::report::format_bytes;
use capsule_core::storage::resolve_artifact_ref;

use crate::cli::{ExportArgs, OutputFormat};

pub fn execute(args: ExportArgs) -> ExitCode {
    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let loaded = match resolve_artifact_ref(&paths, &args.target) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("capsule: error: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    let opts = ExportOptions {
        omit_stdout: args.omit_stdout,
        omit_stderr: args.omit_stderr,
        omit_git_context: args.omit_git_context,
    };

    let summary = match export_artifact(&loaded.dir, &args.output, opts) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("capsule: error: export failed: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    match args.format {
        OutputFormat::Json => match serde_json::to_string_pretty(&summary) {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("capsule: error: failed serializing export JSON: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        },
        OutputFormat::Text => {
            println!("Exported: {}", summary.output_path.display());
            println!("Size:     {}", format_bytes(summary.archive_bytes));
            println!("Included: {}", summary.included_files.join(", "));
            if !summary.omitted_files.is_empty() {
                println!("Omitted:  {}", summary.omitted_files.join(", "));
            }
            println!("Note: exported raw streams may still contain sensitive output printed by the command.");
        }
    }

    ExitCode::SUCCESS
}
