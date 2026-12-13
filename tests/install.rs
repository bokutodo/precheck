//! End-to-end tests for `precheck install` / `uninstall`, including real
//! `git commit` runs through the installed hook.

mod common;

use std::fs;

use common::{TestRepo, stderr, stdout};
use precheck::hook::MARKER;

const SECRET_LINE: &str = "KEY = 'AKIAIOSFODNN7EXAMPLE'\n";

/// Git sends hook stdout to stderr, so look at both.
fn output(o: &std::process::Output) -> String {
    stdout(o) + &stderr(o)
}

fn hook_file(r: &TestRepo) -> std::path::PathBuf {
    r.path().join(".git/hooks/pre-commit")
}

fn install(r: &TestRepo, args: &[&str]) {
    let mut full = vec!["install"];
    full.extend_from_slice(args);
    let out = r.precheck(&full);
    assert_eq!(
        out.status.code(),
        Some(0),
        "install failed: {}",
        stderr(&out)
    );
}

#[test]
fn installs_executable_hook() {
    let r = TestRepo::new();
    install(&r, &[]);

    let hook = hook_file(&r);
    let script = fs::read_to_string(&hook).unwrap();
    assert!(script.contains(MARKER));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&hook).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "hook is not executable");
    }
}

#[test]
fn reinstall_updates_in_place() {
    let r = TestRepo::new();
    install(&r, &[]);
    let out = r.precheck(&["install"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).contains("Updated"));
}

#[test]
fn refuses_to_overwrite_foreign_hook() {
    let r = TestRepo::new();
    r.write(".git/hooks/pre-commit", "#!/bin/sh\necho mine\n");

    let out = r.precheck(&["install"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("--force"));
    let script = fs::read_to_string(hook_file(&r)).unwrap();
    assert!(script.contains("echo mine"), "foreign hook was modified");
}

#[test]
fn force_backs_up_and_uninstall_restores() {
    let r = TestRepo::new();
    r.write(".git/hooks/pre-commit", "#!/bin/sh\necho mine\n");

    install(&r, &["--force"]);
    let backup = r.path().join(".git/hooks/pre-commit.precheck-backup");
    assert!(fs::read_to_string(&backup).unwrap().contains("echo mine"));
    assert!(fs::read_to_string(hook_file(&r)).unwrap().contains(MARKER));

    let out = r.precheck(&["uninstall"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).contains("restored"));
    assert!(!backup.exists());
    assert!(
        fs::read_to_string(hook_file(&r))
            .unwrap()
            .contains("echo mine")
    );
}

#[test]
fn uninstall_leaves_foreign_hook_alone() {
    let r = TestRepo::new();
    r.write(".git/hooks/pre-commit", "#!/bin/sh\necho mine\n");

    let out = r.precheck(&["uninstall"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(hook_file(&r).exists());
}

#[test]
fn uninstall_when_nothing_installed() {
    let r = TestRepo::new();
    let out = r.precheck(&["uninstall"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).contains("nothing to do"));
}

#[test]
fn respects_core_hooks_path() {
    let r = TestRepo::new();
    r.repo
        .config()
        .unwrap()
        .set_str("core.hooksPath", ".githooks")
        .unwrap();

    install(&r, &[]);
    assert!(r.path().join(".githooks/pre-commit").exists());
    assert!(!hook_file(&r).exists());
}

#[test]
fn hook_blocks_commit_with_secret() {
    let r = TestRepo::new();
    install(&r, &[]);
    r.write_and_stage("config.py", SECRET_LINE);

    let out = r.git(&["commit", "-m", "add config"]);
    assert!(!out.status.success(), "commit should have been blocked");
    assert!(output(&out).contains("error[secrets]"), "{}", output(&out));
    assert!(r.repo.head().is_err(), "a commit was created");

    // --no-verify skips the hook.
    let out = r.git(&["commit", "--no-verify", "-m", "add config"]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn hook_allows_clean_commit() {
    let r = TestRepo::new();
    install(&r, &[]);
    r.write_and_stage("main.rs", "fn main() {}\n");

    let out = r.git(&["commit", "-m", "init"]);
    assert!(out.status.success(), "{}", output(&out));
    assert!(output(&out).contains("No issues found"), "{}", output(&out));
}

#[test]
fn hook_sees_changes_from_commit_all() {
    // `git commit -a` stages into a temporary index (GIT_INDEX_FILE); the
    // hook must review that, not the untouched real index.
    let r = TestRepo::new();
    r.write_and_stage("config.py", "KEY = None\n");
    r.commit("init");
    install(&r, &[]);
    r.write("config.py", SECRET_LINE); // modified, NOT staged

    let out = r.git(&["commit", "-a", "-m", "oops"]);
    assert!(!out.status.success(), "secret slipped through `commit -a`");
    assert!(output(&out).contains("error[secrets]"), "{}", output(&out));
}
