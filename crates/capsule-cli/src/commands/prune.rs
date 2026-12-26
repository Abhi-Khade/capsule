//! Implementation of `capsule prune` (dry-run by default; requires `--yes` to delete).

use std::process::ExitCode;

use capsule_core::config::{CapsuleConfig, execute_prune, plan_prune};
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::XdgPaths;

use crate::cli::{OutputFormat, PruneArgs};

pub fn execute(args: PruneArgs) -> ExitCode {
    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let cfg = CapsuleConfig::load(&paths).unwrap_or_default();
    let Some(days) = args.older_than_days.or(cfg.retention_days) else {
        eprintln!(
            "capsule: error: specify --older-than-days <N> or configure `retention_days` in config.toml"
        );
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let candidates = match plan_prune(&paths, days) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("capsule: error: failed planning prune: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    let deleted = if args.yes {
        match execute_prune(&paths, &candidates) {
            Ok(n) => n,
            Err(err) => {
                eprintln!("capsule: error: failed pruning artifacts: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        }
    } else {
        0
    };

    match args.format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "older_than_days": days,
                "dry_run": !args.yes,
                "matched": candidates,
                "deleted": deleted,
            });
            println!("{}", serde_json::to_string_pretty(&payload).unwrap());
        }
        OutputFormat::Text => {
            if candidates.is_empty() {
                println!("No executions older than {days} day(s).");
            } else if args.yes {
                println!("Deleted {deleted} execution(s) older than {days} day(s).");
            } else {
                println!(
                    "Dry-run: {} execution(s) older than {days} day(s) would be deleted (pass --yes to confirm):",
                    candidates.len()
                );
                for c in &candidates {
                    println!("  - {} ({}) {}", c.id, c.started_at, c.command_display);
                }
            }
        }
    }

    ExitCode::SUCCESS
}
