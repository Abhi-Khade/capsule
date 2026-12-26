//! Implementation of `capsule import` (verify-first safe `.cap` import).

use std::process::ExitCode;

use capsule_core::archive::{ArchiveLimits, import_archive};
use capsule_core::error::EXIT_INTERNAL_ERROR;
use capsule_core::paths::XdgPaths;
use capsule_core::storage::ExecutionIndex;

use crate::cli::{ImportArgs, OutputFormat};

pub fn execute(args: ImportArgs) -> ExitCode {
    let Some(paths) = XdgPaths::from_env() else {
        eprintln!("capsule: error: could not resolve XDG directories");
        return ExitCode::from(EXIT_INTERNAL_ERROR);
    };

    let loaded = match import_archive(&args.archive, &paths, ArchiveLimits::default()) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("capsule: error: import failed: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    if let Ok(index) = ExecutionIndex::open(&paths) {
        let _ = index.upsert_manifest(&loaded.manifest, &loaded.dir);
    }

    match args.format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "execution_id": loaded.manifest.execution_id,
                "artifact_dir": loaded.dir,
                "state": loaded.manifest.artifact.state,
                "integrity": loaded.integrity,
            });
            println!("{}", serde_json::to_string_pretty(&payload).unwrap());
        }
        OutputFormat::Text => {
            println!("Imported: {}", loaded.manifest.execution_id);
            println!("Path:     {}", loaded.dir.display());
            println!("Integrity: verified (matches manifest)");
            println!("Next:     capsule inspect {}", loaded.manifest.execution_id);
        }
    }

    ExitCode::SUCCESS
}
