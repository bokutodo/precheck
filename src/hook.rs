//! Installs and removes the git `pre-commit` hook that runs `precheck review`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use git2::Repository;

/// Line written into every hook precheck installs, so it can recognise its
/// own hooks and never overwrite or delete someone else's.
pub const MARKER: &str = "# installed-by: precheck";

const HOOK_NAME: &str = "pre-commit";
const BACKUP_NAME: &str = "pre-commit.precheck-backup";

#[derive(Debug, PartialEq, Eq)]
pub enum InstallOutcome {
    Installed,
    /// A precheck hook was already there; it was rewritten.
    Updated,
    /// Another hook was there; it was moved to `backup` (only with `force`).
    ReplacedWithBackup {
        backup: PathBuf,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum UninstallOutcome {
    Removed,
    /// Removed, and the hook backed up by `install --force` was put back.
    RestoredBackup,
    NotInstalled,
}

/// The directory git runs hooks from: `core.hooksPath` if set, otherwise
/// `hooks/` in the main git directory (shared by all worktrees).
pub fn hooks_dir(repo: &Repository) -> Result<PathBuf> {
    let config = repo.config()?;
    if let Ok(custom) = config.get_path("core.hooksPath") {
        if custom.is_absolute() {
            return Ok(custom);
        }
        // Relative hooksPath is relative to the top of the working tree.
        let base = repo.workdir().unwrap_or_else(|| repo.path());
        return Ok(base.join(custom));
    }
    Ok(common_dir(repo)?.join("hooks"))
}

/// The main `.git` directory. In a linked worktree `repo.path()` is
/// `.git/worktrees/<name>`, which has a `commondir` file pointing back.
fn common_dir(repo: &Repository) -> Result<PathBuf> {
    let git_dir = repo.path();
    match fs::read_to_string(git_dir.join("commondir")) {
        Ok(rel) => Ok(git_dir.join(rel.trim())),
        Err(_) => Ok(git_dir.to_path_buf()),
    }
}

pub fn hook_path(repo: &Repository) -> Result<PathBuf> {
    Ok(hooks_dir(repo)?.join(HOOK_NAME))
}

fn is_precheck_hook(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|s| s.contains(MARKER))
}

/// Quote a string for a POSIX shell.
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The hook script. It prefers `precheck` on PATH and falls back to the
/// binary that installed it, so it also works after `cargo run -- install`.
/// If neither is found it warns and lets the commit through rather than
/// blocking every commit.
pub fn hook_script(fallback_exe: Option<&Path>) -> String {
    let fallback = fallback_exe
        .map(|p| shell_quote(&p.to_string_lossy()))
        .unwrap_or_else(|| "''".into());
    format!(
        r#"#!/bin/sh
{MARKER}
# Runs `precheck review` on staged changes before each commit.
# Skip once with `git commit --no-verify`; remove with `precheck uninstall`.

if command -v precheck >/dev/null 2>&1; then
    exec precheck review
fi

fallback={fallback}
if [ -n "$fallback" ] && [ -x "$fallback" ]; then
    exec "$fallback" review
fi

echo "precheck: binary not found, skipping review (install with: cargo install --path <precheck repo>)" >&2
exit 0
"#
    )
}

pub fn install(repo: &Repository, force: bool) -> Result<InstallOutcome> {
    let dir = hooks_dir(repo)?;
    fs::create_dir_all(&dir).with_context(|| format!("Failed to create {}", dir.display()))?;
    let path = dir.join(HOOK_NAME);

    let outcome = if !path.exists() {
        InstallOutcome::Installed
    } else if is_precheck_hook(&path) {
        InstallOutcome::Updated
    } else if force {
        let backup = dir.join(BACKUP_NAME);
        if backup.exists() {
            bail!(
                "A backup already exists at {}; move it away before using --force",
                backup.display()
            );
        }
        fs::rename(&path, &backup)
            .with_context(|| format!("Failed to back up {}", path.display()))?;
        InstallOutcome::ReplacedWithBackup { backup }
    } else {
        bail!(
            "A pre-commit hook not installed by precheck already exists at {}. \
             Re-run with --force to back it up and replace it.",
            path.display()
        );
    };

    let exe = std::env::current_exe().ok();
    fs::write(&path, hook_script(exe.as_deref()))
        .with_context(|| format!("Failed to write {}", path.display()))?;
    make_executable(&path)?;
    Ok(outcome)
}

pub fn uninstall(repo: &Repository) -> Result<UninstallOutcome> {
    let dir = hooks_dir(repo)?;
    let path = dir.join(HOOK_NAME);

    if !path.exists() {
        return Ok(UninstallOutcome::NotInstalled);
    }
    if !is_precheck_hook(&path) {
        bail!(
            "The pre-commit hook at {} was not installed by precheck; leaving it alone.",
            path.display()
        );
    }

    fs::remove_file(&path).with_context(|| format!("Failed to remove {}", path.display()))?;

    let backup = dir.join(BACKUP_NAME);
    if backup.exists() {
        fs::rename(&backup, &path)
            .with_context(|| format!("Failed to restore {}", backup.display()))?;
        return Ok(UninstallOutcome::RestoredBackup);
    }
    Ok(UninstallOutcome::Removed)
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .with_context(|| format!("Failed to make {} executable", path.display()))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<()> {
    // Git for Windows runs hooks through its bundled sh; no mode bit needed.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_survives_single_quotes_and_spaces() {
        assert_eq!(shell_quote("/a b/it's"), r"'/a b/it'\''s'");
    }

    #[test]
    fn script_has_marker_and_fallback() {
        let s = hook_script(Some(Path::new("/opt/bin/precheck")));
        assert!(s.starts_with("#!/bin/sh\n"));
        assert!(s.contains(MARKER));
        assert!(s.contains("fallback='/opt/bin/precheck'"));
        assert!(hook_script(None).contains("fallback=''"));
    }
}
