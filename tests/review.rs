//! End-to-end tests: build a throwaway git repo, stage files, run the binary.

mod common;

use std::process::Command;

use common::{TestRepo, stdout};
use tempfile::TempDir;

#[test]
fn works_in_repo_with_no_commits() {
    let r = TestRepo::new();
    r.write_and_stage("hello.txt", "hi\n");

    let out = r.precheck(&["review"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("A hello.txt"));
}

#[test]
fn works_from_subdirectory() {
    let r = TestRepo::new();
    r.write_and_stage("src/lib.rs", "pub fn f() {}\n");
    r.commit("init");
    r.write_and_stage("src/lib.rs", "pub fn f() {}\npub fn g() {}\n");

    let out = r.precheck_in("src", &["review"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("M src/lib.rs"));
}

#[test]
fn diff_shows_line_markers() {
    let r = TestRepo::new();
    r.write_and_stage("f.txt", "a\nold\n");
    r.commit("init");
    r.write_and_stage("f.txt", "a\nnew\n");

    let out = stdout(&r.precheck(&["review", "--diff"]));
    assert!(out.contains("\n a\n"), "context line missing:\n{out}");
    assert!(out.contains("\n-old\n"), "removed line missing:\n{out}");
    assert!(out.contains("\n+new\n"), "added line missing:\n{out}");
}

#[test]
fn nothing_staged_is_not_an_error() {
    let r = TestRepo::new();
    r.write_and_stage("f.txt", "a\n");
    r.commit("init");

    let out = r.precheck(&["review"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).contains("No staged changes"));
}

#[test]
fn secret_fails_review_without_echoing_it() {
    let r = TestRepo::new();
    r.write_and_stage("config.py", "KEY = 'AKIAIOSFODNN7EXAMPLE'\n");

    let out = r.precheck(&["review"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("error[secrets] config.py:1"), "{text}");
    assert!(
        !text.contains("AKIAIOSFODNN7EXAMPLE"),
        "secret was echoed:\n{text}"
    );
}

#[test]
fn warnings_do_not_fail_review() {
    let r = TestRepo::new();
    r.write_and_stage(
        "src/main.rs",
        "fn main() {\n    dbg!(1);\n    // TODO: tidy\n}\n",
    );

    let out = r.precheck(&["review"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("warning[debug] src/main.rs:2"), "{text}");
    assert!(text.contains("info[todo] src/main.rs:3"), "{text}");
}

#[test]
fn only_added_lines_are_checked() {
    let r = TestRepo::new();
    r.write_and_stage("a.rs", "fn main() { dbg!(1); }\n");
    r.commit("init");
    r.write_and_stage("a.rs", "fn main() { dbg!(1); }\nfn other() {}\n");

    let text = stdout(&r.precheck(&["review"]));
    assert!(
        !text.contains("warning[debug]"),
        "pre-existing line was flagged:\n{text}"
    );
}

#[test]
fn outside_a_repo_exits_with_failure() {
    let dir = TempDir::new().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_precheck"))
        .arg("review")
        .current_dir(dir.path())
        .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Are you in a git project?"));
}
