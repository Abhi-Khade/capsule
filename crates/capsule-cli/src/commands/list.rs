//! Implementation of `capsule list`.

use std::process::ExitCode;

use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::XdgPaths;
use capsule_core::report::render_list_text;
use capsule_core::storage::{ExecutionIndex, ListFilter};

use crate::cli::{ListArgs, OutputFormat};

pub fn execute(args: ListArgs) -> ExitCode {
    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let mut index = match ExecutionIndex::open(&paths) {
        Ok(idx) => idx,
        Err(err) => {
            eprintln!("capsule: error: failed opening capsule.db: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    if args.rebuild_index {
        match index.rebuild_from_disk(&paths.executions_dir()) {
            Ok((indexed, skipped)) => {
                eprintln!("capsule: rebuilt index ({indexed} indexed, {skipped} skipped)");
            }
            Err(err) => {
                eprintln!("capsule: error: failed rebuilding index: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        }
    }

    let tag = match args.tag.as_deref() {
        Some(raw) => match raw.split_once('=') {
            Some((k, v)) if !k.is_empty() => Some((k.to_owned(), v.to_owned())),
            _ => {
                eprintln!("capsule: error: invalid --tag '{raw}', expected KEY=VALUE");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        },
        None => None,
    };

    let filter = ListFilter {
        status: args.status,
        command_contains: args.command,
        label: args.label,
        tag,
        since: None,
        limit: args.limit,
    };

    let entries = match index.query(&filter) {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("capsule: error: query failed: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    match args.format {
        OutputFormat::Json => match serde_json::to_string_pretty(&entries) {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("capsule: error: failed serializing list JSON: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        },
        OutputFormat::Text => print!("{}", render_list_text(&entries)),
    }

    ExitCode::SUCCESS
}
