//! Implementation of `capsule verify`.

use std::process::ExitCode;

use capsule_core::archive::{ArchiveLimits, verify_archive};
use capsule_core::artifact::verify_artifact_dir;
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::report::render_verify_text;

use crate::cli::{OutputFormat, VerifyArgs};

pub fn execute(args: VerifyArgs) -> ExitCode {
    let result = if args.target.is_dir() {
        verify_artifact_dir(&args.target)
    } else if args.target.is_file() {
        verify_archive(&args.target, ArchiveLimits::default())
    } else {
        eprintln!("capsule: error: path does not exist: {}", args.target.display());
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    match args.format {
        OutputFormat::Json => match serde_json::to_string_pretty(&result) {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("capsule: error: failed serializing verify JSON: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        },
        OutputFormat::Text => {
            print!("{}", render_verify_text(&result, &args.target.display().to_string()));
        }
    }

    if result.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
