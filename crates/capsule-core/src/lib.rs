//! Core domain types, error contracts, XDG path conventions, artifact engine,
//! SQLite index, context collectors, process/resource models, diff engine,
//! reporting, `.cap` archives, doctor diagnostics, and config for Capsule.

pub mod archive;
pub mod artifact;
pub mod config;
pub mod context;
pub mod diff;
pub mod doctor;
pub mod error;
pub mod events;
pub mod execution;
pub mod os_bytes;
pub mod paths;
pub mod process;
pub mod repeat;
pub mod report;
pub mod storage;
pub mod workspace;

/// Artifact and report schema version produced by this build.
pub const SCHEMA_VERSION: &str = "1.0.0";

/// Producer identifier embedded in artifacts and reports.
pub const PRODUCER_NAME: &str = "capsule";

/// Producer version derived from Cargo package metadata.
pub const PRODUCER_VERSION: &str = env!("CARGO_PKG_VERSION");
