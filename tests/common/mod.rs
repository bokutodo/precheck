//! Shared helpers for end-to-end tests: throwaway repos and running the binary.
#![allow(dead_code)] // each test crate uses a different subset

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use git2::{Repository, Signature};
use tempfile::TempDir;

pub struct TestRepo {
    pub dir: TempDir,
    pub repo: Repository,
}

impl TestRepo {
    pub fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        TestRepo { dir, repo }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn write(&self, rel: &str, contents: &str) {
        let p = self.path().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, contents).unwrap();
    }

    pub fn stage(&self, rel: &str) {
        let mut index = self.repo.index().unwrap();
        index.add_path(Path::new(rel)).unwrap();
        index.write().unwrap();
    }

    pub fn write_and_stage(&self, rel: &str, contents: &str) {
        self.write(rel, contents);
        self.stage(rel);
    }

    pub fn commit(&self, msg: &str) {
        let mut index = self.repo.index().unwrap();
        let tree = self.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = Signature::now("Test", "test@example.com").unwrap();
        let parent = self.repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        let parents: Vec<_> = parent.iter().collect();
        self.repo
            .commit(Some("HEAD"), &sig, &sig, msg, &tree, &parents)
            .unwrap();
    }

    pub fn precheck_in(&self, subdir: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_precheck"))
            .args(args)
            .current_dir(self.path().join(subdir))
            .env("NO_COLOR", "1")
            .env("CLICOLOR", "0")
            .output()
            .unwrap()
    }

    pub fn precheck(&self, args: &[&str]) -> Output {
        self.precheck_in("", args)
    }

    /// Run the real `git` CLI in the repo, isolated from the user's global
    /// config and with a PATH that cannot contain an installed `precheck`,
    /// so hooks fall back to the binary under test.
    pub fn git(&self, args: &[&str]) -> Output {
        let git_dir = which_git().parent().unwrap().to_path_buf();
        Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .current_dir(self.path())
            .env("PATH", format!("{}:/usr/bin:/bin", git_dir.display()))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("NO_COLOR", "1")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap()
    }
}

fn which_git() -> std::path::PathBuf {
    let out = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    std::path::PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
}

pub fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

pub fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
