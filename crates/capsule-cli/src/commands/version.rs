//! Implementation of `capsule version`.

use std::process::ExitCode;

use capsule_core::{PRODUCER_NAME, PRODUCER_VERSION, SCHEMA_VERSION};

pub fn execute() -> ExitCode {
    println!("{PRODUCER_NAME} {PRODUCER_VERSION} (schema {SCHEMA_VERSION})");
    ExitCode::SUCCESS
}
