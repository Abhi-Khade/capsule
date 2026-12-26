//! Implementation of `capsule repeat --runs N -- <CMD>` for flaky-test analysis.

use std::process::ExitCode;

use capsule_core::artifact::load_artifact;
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::execution::ExecutionId;
use capsule_core::paths::XdgPaths;
use capsule_core::repeat::summarize_repeats;
use capsule_core::report::render_repeat_text;

use crate::cli::{OutputFormat, RepeatArgs, RunArgs};
use crate::commands::run::execute_capture;

pub fn execute(args: RepeatArgs) -> ExitCode {
    if args.runs < 2 {
        eprintln!("capsule: error: --runs must be at least 2");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    }

    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let group_id = match ExecutionId::new_v4() {
        Ok(id) => id.to_string(),
        Err(err) => {
            eprintln!("capsule: error: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    let mut loaded = Vec::with_capacity(args.runs);
    for i in 1..=args.runs {
        let run_args = RunArgs {
            cwd: args.cwd.clone(),
            timeout: args.timeout.clone(),
            grace: None,
            env: Vec::new(),
            clear_env: false,
            env_allow: Vec::new(),
            redact_pattern: Vec::new(),
            label: Some(format!("repeat-{i}")),
            tag: vec![format!("repeat_group={group_id}")],
            max_output: None,
            sample_interval: None,
            no_tee: true,
            no_capture: false,
            no_git_context: args.no_git_context,
            no_workspace: args.no_workspace,
            workspace_ignore: Vec::new(),
            no_persist: false,
            format: Some(OutputFormat::Json),
            command: args.command.clone(),
        };

        let (_, artifact_dir) = match execute_capture(&run_args) {
            Ok(res) => res,
            Err(err) => {
                eprintln!("capsule: error: repeat run {i} failed: {err}");
                return ExitCode::from(EXIT_INTERNAL_ERROR);
            }
        };

        if let Some(dir) = artifact_dir {
            match load_artifact(&dir) {
                Ok(a) => loaded.push(a),
                Err(err) => {
                    eprintln!("capsule: error: failed loading repeat artifact {i}: {err}");
                    return ExitCode::from(EXIT_INTERNAL_ERROR);
                }
            }
        } else {
            eprintln!("capsule: error: repeat requires persisted artifacts in {}", paths.data_dir.display());
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    }

    let report = summarize_repeats(group_id, &loaded, &args.normalize_pattern);
    match args.format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
        }
        OutputFormat::Text => {
            print!("{}", render_repeat_text(&report));
        }
    }

    if report.failed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
