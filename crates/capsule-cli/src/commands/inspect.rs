//! Implementation of `capsule inspect`.

use std::fs::File;
use std::io::{self, Read, Write};
use std::process::ExitCode;

use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::{STDERR_FILENAME, STDOUT_FILENAME, XdgPaths};
use capsule_core::report::{render_inspect_text, should_use_color};
use capsule_core::storage::resolve_artifact_ref;
use serde::Serialize;

use crate::cli::{InspectArgs, OutputFormat};

#[derive(Serialize)]
struct JsonInspectReport<'a> {
    artifact_dir: String,
    integrity: &'a capsule_core::artifact::VerifyResult,
    manifest: &'a capsule_core::artifact::Manifest,
    git_context: &'a Option<capsule_core::context::GitContext>,
    workspace: &'a Option<capsule_core::workspace::WorkspaceMutationSummary>,
}

pub fn execute(args: InspectArgs) -> ExitCode {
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

    if args.stdout || args.stderr {
        let filename = if args.stdout { STDOUT_FILENAME } else { STDERR_FILENAME };
        let stream_path = loaded.dir.join(filename);
        let mut file = match File::open(&stream_path) {
            Ok(f) => f,
            Err(err) => {
                eprintln!("capsule: error: failed opening {filename}: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        };
        if args.raw {
            let mut stdout = io::stdout().lock();
            if let Err(err) = io::copy(&mut file, &mut stdout).and_then(|_| stdout.flush()) {
                eprintln!("capsule: error: failed streaming {filename}: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        } else {
            let mut buf = Vec::new();
            if let Err(err) = file.take(args.max_bytes as u64).read_to_end(&mut buf) {
                eprintln!("capsule: error: failed reading {filename}: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
            print!("{}", String::from_utf8_lossy(&buf));
        }
        return ExitCode::SUCCESS;
    }

    match args.format {
        OutputFormat::Json => {
            let report = JsonInspectReport {
                artifact_dir: loaded.dir.to_string_lossy().into_owned(),
                integrity: &loaded.integrity,
                manifest: &loaded.manifest,
                git_context: &loaded.git_context,
                workspace: &loaded.workspace,
            };
            match serde_json::to_string_pretty(&report) {
                Ok(json) => println!("{json}"),
                Err(err) => {
                    eprintln!("capsule: error: failed serializing inspect JSON: {err}");
                    return ExitCode::from(EXIT_INTERNAL_ERROR);
                }
            }
        }
        OutputFormat::Text => {
            let color = should_use_color(unsafe { libc::isatty(libc::STDOUT_FILENO) == 1 });
            print!("{}", render_inspect_text(&loaded, color));
        }
    }

    ExitCode::SUCCESS
}
