mod cli;
mod commands;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::{Cli, Commands};

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::Run(args) => commands::run::execute(args),
        Commands::List(args) => commands::list::execute(args),
        Commands::Inspect(args) => commands::inspect::execute(args),
        Commands::Diff(args) => commands::diff::execute(args),
        Commands::Export(args) => commands::export::execute(args),
        Commands::Import(args) => commands::import::execute(args),
        Commands::Report(args) => commands::report::execute(args),
        Commands::Repeat(args) => commands::repeat::execute(args),
        Commands::Verify(args) => commands::verify::execute(args),
        Commands::Doctor(args) => commands::doctor::execute(args),
        Commands::Config(args) => commands::config::execute(args),
        Commands::Prune(args) => commands::prune::execute(args),
        Commands::Completions(args) => commands::completions::execute(args),
        Commands::Version => commands::version::execute(),
    }
}
