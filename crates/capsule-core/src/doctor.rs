//! Environment and local storage health diagnostics (`capsule doctor`).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::artifact::{IncompleteStaging, create_private_dir, discover_incomplete_staging};
use crate::paths::XdgPaths;
use crate::storage::ExecutionIndex;

/// One diagnostic check result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

/// Complete `capsule doctor` report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub healthy: bool,
    pub checks: Vec<DoctorCheck>,
    pub incomplete_staging: Vec<IncompleteStaging>,
}

/// Runs local OS, `/proc`, storage, SQLite index, and staging-recovery checks.
pub fn run_doctor(paths: &XdgPaths) -> DoctorReport {
    let mut checks = Vec::new();

    // 1. OS / architecture.
    let os_ok = std::env::consts::OS == "linux";
    let arch = std::env::consts::ARCH;
    checks.push(DoctorCheck {
        name: "os".to_owned(),
        ok: os_ok,
        detail: format!("{} ({arch})", std::env::consts::OS),
    });

    // 2. Kernel release.
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .ok()
        .map(|s| s.trim().to_owned());
    checks.push(DoctorCheck {
        name: "kernel".to_owned(),
        ok: kernel.is_some(),
        detail: kernel.unwrap_or_else(|| "unavailable".to_owned()),
    });

    // 3. /proc availability.
    let proc_ok = Path::new("/proc/self/stat").is_file();
    checks.push(DoctorCheck {
        name: "procfs".to_owned(),
        ok: proc_ok,
        detail: if proc_ok {
            "/proc readable (sampled_best_effort available)".to_owned()
        } else {
            "/proc unavailable; process observation will degrade to unavailable".to_owned()
        },
    });

    // 4. Storage writability.
    let storage_ok = create_private_dir(&paths.executions_dir()).is_ok();
    checks.push(DoctorCheck {
        name: "storage".to_owned(),
        ok: storage_ok,
        detail: if storage_ok {
            format!("writable: {}", paths.data_dir.display())
        } else {
            format!("cannot create/write: {}", paths.data_dir.display())
        },
    });

    // 5. SQLite index integrity.
    let db_check = match ExecutionIndex::open(paths) {
        Ok(idx) => match idx.integrity_check() {
            Ok(true) => DoctorCheck {
                name: "index_db".to_owned(),
                ok: true,
                detail: format!("ok ({})", idx.db_path().display()),
            },
            Ok(false) => DoctorCheck {
                name: "index_db".to_owned(),
                ok: false,
                detail: "PRAGMA integrity_check failed; run `capsule list --rebuild-index`".to_owned(),
            },
            Err(e) => DoctorCheck {
                name: "index_db".to_owned(),
                ok: false,
                detail: format!("integrity check error: {e}"),
            },
        },
        Err(e) => DoctorCheck {
            name: "index_db".to_owned(),
            ok: false,
            detail: format!("failed opening capsule.db: {e}"),
        },
    };
    checks.push(db_check);

    // 6. Abandoned `.tmp-*` staging directories (reported, never deleted).
    let incomplete_staging = discover_incomplete_staging(&paths.executions_dir()).unwrap_or_default();
    checks.push(DoctorCheck {
        name: "staging_recovery".to_owned(),
        ok: incomplete_staging.is_empty(),
        detail: if incomplete_staging.is_empty() {
            "no abandoned .tmp-* staging directories".to_owned()
        } else {
            format!(
                "{} recoverable incomplete staging director(y/ies) found",
                incomplete_staging.len()
            )
        },
    });

    let healthy = checks.iter().all(|c| c.ok);
    DoctorReport {
        healthy,
        checks,
        incomplete_staging,
    }
}
