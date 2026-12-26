use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use capsule_core::archive::{ArchiveLimits, verify_archive};
use capsule_core::paths::{MANIFEST_FILENAME, STDERR_FILENAME, STDOUT_FILENAME};

fn capsule_bin() -> &'static str {
    env!("CARGO_BIN_EXE_capsule")
}

fn isolated_cmd(root: &Path) -> Command {
    let mut cmd = Command::new(capsule_bin());
    cmd.env("XDG_CONFIG_HOME", root.join("cfg"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CACHE_HOME", root.join("cache"));
    cmd
}

#[test]
fn version_command_prints_metadata() {
    let out = Command::new(capsule_bin()).arg("version").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("capsule 0.1.0"));
    assert!(stdout.contains("schema 1.0.0"));
}

#[test]
fn run_json_emits_valid_json_without_mixing_child_stdout() {
    let root = tempfile::tempdir().unwrap();
    let out = isolated_cmd(root.path())
        .args([
            "run",
            "--format",
            "json",
            "--",
            "sh",
            "-c",
            "echo noisy-stdout; echo noisy-stderr >&2; exit 7",
        ])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(7));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["producer"], "capsule");
    assert_eq!(json["schema_version"], "1.0.0");
    assert_eq!(json["mapped_exit_code"], 7);
    assert_eq!(json["result"]["outcome"]["kind"], "exited");
    assert_eq!(json["result"]["outcome"]["code"], 7);
    assert_eq!(json["result"]["root_resources"]["source"], "wait4(rusage)");

    let artifact_dir = Path::new(json["artifact_dir"].as_str().unwrap());
    assert!(artifact_dir.join(STDOUT_FILENAME).is_file());
    assert!(artifact_dir.join(STDERR_FILENAME).is_file());
    assert!(artifact_dir.join(MANIFEST_FILENAME).is_file());
    assert!(artifact_dir.join("checksums.json").is_file());
    assert!(artifact_dir.join("events.jsonl").is_file());

    // Restrictive Unix permissions (0700 dir, 0600 files).
    assert_eq!(fs::metadata(artifact_dir).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(
        fs::metadata(artifact_dir.join(STDOUT_FILENAME))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}

#[test]
fn run_propagates_timeout_and_launch_error_codes() {
    let root = tempfile::tempdir().unwrap();
    let timeout = isolated_cmd(root.path())
        .args([
            "run",
            "--timeout",
            "150ms",
            "--grace",
            "200ms",
            "--no-tee",
            "--",
            "sleep",
            "10",
        ])
        .output()
        .unwrap();
    assert_eq!(timeout.status.code(), Some(124));

    let missing = isolated_cmd(root.path())
        .args(["run", "--", "/definitely/missing/capsule-cli-bin"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(127));

    let non_exec = root.path().join("nope");
    fs::write(&non_exec, "hi").unwrap();
    fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();

    let eacces = isolated_cmd(root.path())
        .args(["run", "--", non_exec.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(eacces.status.code(), Some(126));

    let bad_cwd = isolated_cmd(root.path())
        .args(["run", "--cwd", "/no/such/dir/capsule-xyz", "--", "true"])
        .output()
        .unwrap();
    assert_eq!(bad_cwd.status.code(), Some(125));
}

#[test]
fn run_passes_leading_dashes_and_spaces_verbatim() {
    let root = tempfile::tempdir().unwrap();
    let out = isolated_cmd(root.path())
        .args([
            "run",
            "--no-persist",
            "--",
            "printf",
            "%s|%s|%s",
            "a b",
            "--not-a-capsule-flag",
            "",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"a b|--not-a-capsule-flag|");
}

#[test]
fn run_forwards_sigint_and_exits_130() {
    let root = tempfile::tempdir().unwrap();
    let marker = root.path().join("got-int");
    let script = format!(
        "trap 'echo int > \"{}\"; exit 0' INT; echo ready; sleep 10",
        marker.display()
    );

    let child = isolated_cmd(root.path())
        .args(["run", "--format", "json", "--", "sh", "-c", &script])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    std::thread::sleep(Duration::from_millis(250));
    let pid = child.id() as libc::pid_t;
    assert_eq!(unsafe { libc::kill(pid, libc::SIGINT) }, 0);

    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(130));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["result"]["outcome"]["kind"], "interrupted");
    assert_eq!(json["result"]["outcome"]["signal"], libc::SIGINT);
    assert!(marker.exists(), "child should have received forwarded SIGINT");
}

#[test]
fn full_loop_run_list_rebuild_inspect_diff_export_verify() {
    let root = tempfile::tempdir().unwrap();

    // Baseline run (passes, outputs hello).
    let base_out = isolated_cmd(root.path())
        .args([
            "run",
            "--format",
            "json",
            "--label",
            "baseline",
            "--tag",
            "suite=smoke",
            "--env",
            "CAPSULE_FLAG=on",
            "--env",
            "API_TOKEN=secret-value-never-stored",
            "--env-allow",
            "CAPSULE_FLAG",
            "--env-allow",
            "API_TOKEN",
            "--no-git-context",
            "--",
            "sh",
            "-c",
            "echo hello; echo warn1 >&2",
        ])
        .output()
        .unwrap();
    assert!(base_out.status.success());
    let base_json: serde_json::Value = serde_json::from_slice(&base_out.stdout).unwrap();
    let base_id = base_json["execution_id"].as_str().unwrap().to_owned();
    let base_dir = base_json["artifact_dir"].as_str().unwrap().to_owned();

    // Candidate run (fails, different stderr & env).
    let cand_out = isolated_cmd(root.path())
        .args([
            "run",
            "--format",
            "json",
            "--label",
            "candidate",
            "--tag",
            "suite=smoke",
            "--env",
            "CAPSULE_FLAG=off",
            "--env",
            "NEW_KEY=1",
            "--env-allow",
            "CAPSULE_FLAG",
            "--no-git-context",
            "--",
            "sh",
            "-c",
            "echo hello; echo 'Error: connection refused' >&2; exit 1",
        ])
        .output()
        .unwrap();
    assert_eq!(cand_out.status.code(), Some(1));
    let cand_json: serde_json::Value = serde_json::from_slice(&cand_out.stdout).unwrap();
    let cand_id = cand_json["execution_id"].as_str().unwrap().to_owned();

    // Ensure secret env value never landed in manifest.json.
    let manifest_raw = fs::read_to_string(Path::new(&base_dir).join(MANIFEST_FILENAME)).unwrap();
    assert!(!manifest_raw.contains("secret-value-never-stored"));

    // Delete SQLite DB and verify `list --rebuild-index` reconstructs everything.
    let db_path = root.path().join("data/capsule/capsule.db");
    fs::remove_file(&db_path).unwrap();
    let list_out = isolated_cmd(root.path())
        .args([
            "list",
            "--rebuild-index",
            "--tag",
            "suite=smoke",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(list_out.status.success());
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&list_out.stdout).unwrap();
    assert_eq!(rows.len(), 2);

    // Inspect raw stderr bytes.
    let raw_err = isolated_cmd(root.path())
        .args(["inspect", "latest", "--stderr", "--raw"])
        .output()
        .unwrap();
    assert!(raw_err.status.success());
    assert_eq!(raw_err.stdout, b"Error: connection refused\n");

    // Diff baseline vs candidate (JSON + NDJSON + text).
    let diff_json_out = isolated_cmd(root.path())
        .args(["diff", &base_id, &cand_id, "--format", "json"])
        .output()
        .unwrap();
    assert!(diff_json_out.status.success());
    let diff: serde_json::Value = serde_json::from_slice(&diff_json_out.stdout).unwrap();
    assert_eq!(diff["overall"], "different");
    assert_eq!(diff["outcome_state"], "different");
    assert_eq!(diff["stdout"]["state"], "identical");
    assert_eq!(diff["stderr"]["state"], "different");
    assert_eq!(diff["environment"]["state"], "different");
    let codes: Vec<&str> = diff["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"OUTCOME_CHANGED"));
    assert!(codes.contains(&"EXIT_CODE_CHANGED"));
    assert!(codes.contains(&"STDERR_CHANGED"));
    assert!(codes.contains(&"ENVIRONMENT_KEYS_CHANGED"));
    assert!(
        diff["interpretation_note"]
            .as_str()
            .unwrap()
            .contains("does not establish a proven root cause")
    );

    let diff_text_out = isolated_cmd(root.path())
        .args(["diff", &base_id, &cand_id])
        .output()
        .unwrap();
    assert!(diff_text_out.status.success());
    let diff_text = String::from_utf8(diff_text_out.stdout).unwrap();
    assert!(diff_text.contains("[HIGH] EXIT_CODE_CHANGED"));
    assert!(diff_text.contains("Error: connection refused"));

    let diff_ndjson = isolated_cmd(root.path())
        .args(["diff", &base_id, &cand_id, "--format", "ndjson"])
        .output()
        .unwrap();
    assert!(diff_ndjson.status.success());
    for line in String::from_utf8(diff_ndjson.stdout).unwrap().lines() {
        let _: serde_json::Value = serde_json::from_str(line).unwrap();
    }

    // Export full .cap and verify.
    let cap_path = root.path().join("candidate.cap");
    let exp = isolated_cmd(root.path())
        .args([
            "export",
            &cand_id,
            "--output",
            cap_path.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(exp.status.success());
    let ver = isolated_cmd(root.path())
        .args(["verify", cap_path.to_str().unwrap(), "--format", "json"])
        .output()
        .unwrap();
    assert!(ver.status.success());
    let ver_json: serde_json::Value = serde_json::from_slice(&ver.stdout).unwrap();
    assert_eq!(ver_json["ok"], true);

    // Export with --omit-stderr stays internally consistent.
    let cap_omitted = root.path().join("omitted.cap");
    let exp2 = isolated_cmd(root.path())
        .args([
            "export",
            &cand_id,
            "--omit-stderr",
            "--output",
            cap_omitted.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(exp2.status.success());
    assert!(verify_archive(&cap_omitted, ArchiveLimits::default()).ok);

    // Tampering with payload file fails directory verify.
    let stdout_file = Path::new(&base_dir).join(STDOUT_FILENAME);
    fs::write(&stdout_file, b"tampered!").unwrap();
    let bad_ver = isolated_cmd(root.path())
        .args(["verify", &base_dir])
        .output()
        .unwrap();
    assert_eq!(bad_ver.status.code(), Some(1));
}

#[test]
fn verify_rejects_path_traversal_symlink_and_size_bomb_archives() {
    let dir = tempfile::tempdir().unwrap();

    // 1. Path traversal `../evil`.
    let traversal = dir.path().join("traversal.cap");
    {
        let f = File::create(&traversal).unwrap();
        let enc = zstd::Encoder::new(f, 1).unwrap();
        let mut tar = tar::Builder::new(enc);
        let data = b"boom";
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_cksum();
        let _ = tar.append_data(&mut h, "../evil", &data[..]);
        let enc = tar.into_inner().unwrap();
        enc.finish().unwrap();
    }
    let res = verify_archive(&traversal, ArchiveLimits::default());
    assert!(!res.ok);

    // 2. Symlink entry.
    let sym = dir.path().join("symlink.cap");
    {
        let f = File::create(&sym).unwrap();
        let enc = zstd::Encoder::new(f, 1).unwrap();
        let mut tar = tar::Builder::new(enc);
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        h.set_cksum();
        tar.append_link(&mut h, "escape", "/etc/passwd").unwrap();
        let enc = tar.into_inner().unwrap();
        enc.finish().unwrap();
    }
    let res = verify_archive(&sym, ArchiveLimits::default());
    assert!(!res.ok);
    assert!(res.errors.iter().any(|e| e.contains("disallowed")));

    // 3. Size bomb exceeding ArchiveLimits.
    let bomb = dir.path().join("bomb.cap");
    {
        let f = File::create(&bomb).unwrap();
        let enc = zstd::Encoder::new(f, 1).unwrap();
        let mut tar = tar::Builder::new(enc);
        let data = vec![b'Z'; 4096];
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_cksum();
        tar.append_data(&mut h, "stdout.raw", &data[..]).unwrap();
        let enc = tar.into_inner().unwrap();
        enc.finish().unwrap();
    }
    let res = verify_archive(
        &bomb,
        ArchiveLimits {
            max_entries: 10,
            max_file_bytes: 1024,
            max_total_bytes: 2048,
        },
    );
    assert!(!res.ok);
    assert!(res.errors.iter().any(|e| e.contains("exceeds")));
}

#[test]
fn doctor_detects_abandoned_staging_without_deleting_it() {
    let root = tempfile::tempdir().unwrap();
    let doc_ok = isolated_cmd(root.path())
        .args(["doctor", "--format", "json"])
        .output()
        .unwrap();
    assert!(doc_ok.status.success());

    let abandoned = root.path().join("data/capsule/executions/.tmp-deadbeef");
    fs::create_dir_all(&abandoned).unwrap();

    let doc_warn = isolated_cmd(root.path())
        .args(["doctor", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(doc_warn.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&doc_warn.stdout).unwrap();
    assert_eq!(json["healthy"], false);
    assert_eq!(json["incomplete_staging"].as_array().unwrap().len(), 1);
    assert!(abandoned.is_dir(), "doctor must never silently delete staging dirs");
}

#[test]
fn config_show_prune_and_completions_work() {
    let root = tempfile::tempdir().unwrap();
    let cfg_dir = root.path().join("cfg/capsule");
    fs::create_dir_all(&cfg_dir).unwrap();
    fs::write(cfg_dir.join("config.toml"), "sampling_interval_ms = 123\n").unwrap();

    let cfg_out = isolated_cmd(root.path())
        .env("CAPSULE_FORMAT", "json")
        .args(["config", "show", "--format", "json"])
        .output()
        .unwrap();
    assert!(cfg_out.status.success());
    let cfg: serde_json::Value = serde_json::from_slice(&cfg_out.stdout).unwrap();
    assert_eq!(cfg["sampling_interval_ms"], 123);
    assert_eq!(cfg["default_format"], "json");

    // Prune dry-run matches nothing when no old runs exist.
    let prune = isolated_cmd(root.path())
        .args(["prune", "--older-than-days", "30", "--format", "json"])
        .output()
        .unwrap();
    assert!(prune.status.success());
    let pj: serde_json::Value = serde_json::from_slice(&prune.stdout).unwrap();
    assert_eq!(pj["dry_run"], true);
    assert_eq!(pj["deleted"], 0);

    // Shell completions emit bash script.
    let comp = Command::new(capsule_bin())
        .args(["completions", "bash"])
        .output()
        .unwrap();
    assert!(comp.status.success());
    assert!(String::from_utf8(comp.stdout).unwrap().contains("_capsule"));
}

#[test]
fn forensics_diff_modes_workspace_repeat_import_and_markdown_report() {
    let root = tempfile::tempdir().unwrap();
    let work = root.path().join("work");
    fs::create_dir_all(&work).unwrap();

    // 1. Run A: writes volatile timestamp + UUID + creates a file in workspace.
    let a_out = isolated_cmd(root.path())
        .args([
            "run",
            "--format",
            "json",
            "--cwd",
            work.to_str().unwrap(),
            "--no-git-context",
            "--",
            "sh",
            "-c",
            "echo '2026-12-27T01:02:03Z run 550e8400-e29b-41d4-a716-446655440000 took 12ms' >&2; echo a > gen.txt",
        ])
        .output()
        .unwrap();
    assert!(a_out.status.success());
    let a_id = serde_json::from_slice::<serde_json::Value>(&a_out.stdout).unwrap()["execution_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // 2. Run B: different volatile timestamp/UUID/duration, no file creation.
    let b_out = isolated_cmd(root.path())
        .args([
            "run",
            "--format",
            "json",
            "--cwd",
            work.to_str().unwrap(),
            "--no-git-context",
            "--",
            "sh",
            "-c",
            "echo '2026-12-28T09:10:11Z run 123e4567-e89b-12d3-a456-426614174000 took 99ms' >&2",
        ])
        .output()
        .unwrap();
    assert!(b_out.status.success());
    let b_id = serde_json::from_slice::<serde_json::Value>(&b_out.stdout).unwrap()["execution_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Workspace mutation recorded on Run A and flagged in diff.
    let exact_diff = isolated_cmd(root.path())
        .args(["diff", &a_id, &b_id, "--diff-mode", "exact", "--format", "json"])
        .output()
        .unwrap();
    assert!(exact_diff.status.success());
    let ed: serde_json::Value = serde_json::from_slice(&exact_diff.stdout).unwrap();
    assert_eq!(ed["stderr"]["state"], "different");
    assert_eq!(ed["stderr"]["classification"], "hash_mismatch");
    assert!(ed["stderr"]["diff_lines"].as_array().unwrap().is_empty());
    assert_eq!(ed["workspace"]["state"], "different");
    let codes: Vec<&str> = ed["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"WORKSPACE_FILES_CHANGED"));

    // Normalized diff recognizes volatile-only difference as identical normalized content.
    let norm_diff = isolated_cmd(root.path())
        .args(["diff", &a_id, &b_id, "--diff-mode", "normalized", "--format", "json"])
        .output()
        .unwrap();
    assert!(norm_diff.status.success());
    let nd: serde_json::Value = serde_json::from_slice(&norm_diff.stdout).unwrap();
    assert_eq!(nd["stderr"]["normalized_match"], true);
    assert_eq!(nd["stderr"]["state"], "identical");

    // Diff text includes side-by-side RESOURCE COMPARISON table.
    let diff_text = isolated_cmd(root.path())
        .args(["diff", &a_id, &b_id, "--diff-mode", "text"])
        .output()
        .unwrap();
    assert!(diff_text.status.success());
    assert!(String::from_utf8(diff_text.stdout).unwrap().contains("RESOURCE COMPARISON"));

    // Markdown report works for both single run and comparison.
    let md_single = isolated_cmd(root.path())
        .args(["report", &a_id, "--format", "markdown"])
        .output()
        .unwrap();
    assert!(md_single.status.success());
    assert!(String::from_utf8(md_single.stdout).unwrap().contains("## Capsule Execution"));

    let md_diff = isolated_cmd(root.path())
        .args(["report", &b_id, "--against", &a_id, "--format", "markdown"])
        .output()
        .unwrap();
    assert!(md_diff.status.success());
    assert!(String::from_utf8(md_diff.stdout).unwrap().contains("### Resources"));

    // Export from store 1 -> Import into fresh isolated store 2 -> Inspect works.
    let cap_file = root.path().join("ci-run.cap");
    assert!(
        isolated_cmd(root.path())
            .args(["export", &a_id, "--output", cap_file.to_str().unwrap()])
            .output()
            .unwrap()
            .status
            .success()
    );
    let store2 = tempfile::tempdir().unwrap();
    let imp = isolated_cmd(store2.path())
        .args(["import", cap_file.to_str().unwrap(), "--format", "json"])
        .output()
        .unwrap();
    assert!(imp.status.success());
    let imp_json: serde_json::Value = serde_json::from_slice(&imp.stdout).unwrap();
    assert_eq!(imp_json["execution_id"].as_str().unwrap(), a_id);
    assert!(
        isolated_cmd(store2.path())
            .args(["inspect", &a_id])
            .output()
            .unwrap()
            .status
            .success()
    );

    // Repeat command analyzes flaky pass/fail run distribution.
    let counter = root.path().join("counter");
    let flaky_script = format!(
        "c=$(cat '{0}' 2>/dev/null || echo 0); c=$((c+1)); echo $c > '{0}'; if [ $c -eq 2 ]; then echo 'boom 12ms' >&2; exit 1; fi; echo 'ok' >&2",
        counter.display()
    );
    let rep = isolated_cmd(root.path())
        .args([
            "repeat",
            "--runs",
            "3",
            "--no-workspace",
            "--no-git-context",
            "--format",
            "json",
            "--",
            "sh",
            "-c",
            &flaky_script,
        ])
        .output()
        .unwrap();
    assert_eq!(rep.status.code(), Some(1));
    let rj: serde_json::Value = serde_json::from_slice(&rep.stdout).unwrap();
    assert_eq!(rj["total_runs"], 3);
    assert_eq!(rj["passed"], 2);
    assert_eq!(rj["failed"], 1);
    assert_eq!(rj["exact_stderr_clusters"].as_array().unwrap().len(), 2);
}
