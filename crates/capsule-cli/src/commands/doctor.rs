//! Implementation of `capsule doctor`.

use std::process::ExitCode;

use capsule_core::doctor::run_doctor;
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::XdgPaths;
use capsule_core::report::render_doctor_text;

use crate::cli::{DoctorArgs, OutputFormat};

pub fn execute(args: DoctorArgs) -> ExitCode {
    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let report = run_doctor(&paths);
    match args.format {
        OutputFormat::Json => match serde_json::to_string_pretty(&report) {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("capsule: error: failed serializing doctor JSON: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        },
        OutputFormat::Text => print!("{}", render_doctor_text(&report)),
    }

    if report.healthy {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
