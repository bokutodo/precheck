use std::path::Path;

use anyhow::{Context, Result};
use git2::{Diff, DiffFindOptions, DiffOptions, ErrorCode, Index, Repository};

use crate::diff::{self, FileChange};

/// Find the repository containing the current directory, searching parent
/// directories too, so precheck works from anywhere inside a project.
pub fn open_repo() -> Result<Repository> {
    Repository::discover(".").context("Failed to open git repository. Are you in a git project?")
}

/// Diff between HEAD and the index (the staged changes).
///
/// In a repository with no commits yet, HEAD does not exist, so the index is
/// compared against an empty tree instead: every staged file shows as added.
pub fn staged_diff(repo: &Repository) -> Result<Diff<'_>> {
    let head_tree = match repo.head() {
        Ok(head) => Some(head.peel_to_tree()?),
        Err(e) if e.code() == ErrorCode::UnbornBranch || e.code() == ErrorCode::NotFound => None,
        Err(e) => return Err(e).context("Failed to read HEAD"),
    };

    // During `git commit -a` or `git commit <paths>`, git stages into a
    // temporary index and passes it to hooks in GIT_INDEX_FILE. libgit2 does
    // not read that variable, so open it ourselves; otherwise the hook would
    // review the wrong set of changes.
    let index = match std::env::var_os("GIT_INDEX_FILE") {
        Some(path) => Some(
            Index::open(Path::new(&path))
                .with_context(|| format!("Failed to open index {}", path.to_string_lossy()))?,
        ),
        None => None,
    };

    let mut opts = DiffOptions::new();
    let mut diff = repo
        .diff_tree_to_index(head_tree.as_ref(), index.as_ref(), Some(&mut opts))
        .context("Failed to diff HEAD against the index")?;

    // Report renames as renames rather than a delete plus an add.
    diff.find_similar(Some(DiffFindOptions::new().renames(true)))?;
    Ok(diff)
}

/// Open the repository and parse its staged changes in one step.
pub fn staged_changes() -> Result<Vec<FileChange>> {
    let repo = open_repo()?;
    let diff = staged_diff(&repo)?;
    diff::parse(&diff)
}
