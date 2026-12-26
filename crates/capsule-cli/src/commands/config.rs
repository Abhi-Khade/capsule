//! Implementation of `capsule config show`.

use std::process::ExitCode;

use capsule_core::config::CapsuleConfig;
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::XdgPaths;

use crate::cli::{ConfigArgs, ConfigSubcommand, OutputFormat};

pub fn execute(args: ConfigArgs) -> ExitCode {
    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    match args.command {
        ConfigSubcommand::Show { format } => {
            let cfg = match CapsuleConfig::load(&paths) {
                Ok(c) => c,
                Err(err) => {
                    eprintln!("capsule: error: {err}");
                    return ExitCode::from(EXIT_INTERNAL_ERROR);
                }
            };
            match format {
                OutputFormat::Json => match serde_json::to_string_pretty(&cfg) {
                    Ok(json) => println!("{json}"),
                    Err(err) => {
                        eprintln!("capsule: error: failed serializing config JSON: {err}");
                        return ExitCode::from(EXIT_INTERNAL_ERROR);
                    }
                },
                OutputFormat::Text => {
                    println!("config_file:          {}", paths.config_file().display());
                    println!("data_dir:             {}", paths.data_dir.display());
                    println!("cache_dir:            {}", paths.cache_dir.display());
                    println!("default_format:       {}", cfg.default_format);
                    println!("sampling_interval_ms: {}", cfg.sampling_interval_ms);
                    println!("default_grace_ms:     {}", cfg.default_grace_ms);
                    println!(
                        "max_output_bytes:     {}",
                        cfg.max_output_bytes
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "unlimited".to_owned())
                    );
                    println!("git_context:          {}", cfg.git_context);
                    println!("env_allowlist_count:  {}", cfg.env_allowlist.len());
                    println!("secret_pattern_count: {}", cfg.secret_patterns.len());
                    println!(
                        "retention_days:       {}",
                        cfg.retention_days
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "none (never auto-delete)".to_owned())
                    );
                }
            }
            ExitCode::SUCCESS
        }
    }
}
