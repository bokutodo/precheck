//! A small, owned model of a diff, so checks and message generation do not
//! have to deal with libgit2 types or re-parse patch text.

use anyhow::Result;
use git2::{Delta, Diff, Patch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Other,
}

impl FileStatus {
    /// One-letter code, as in `git status --short`.
    pub fn code(self) -> char {
        match self {
            FileStatus::Added => 'A',
            FileStatus::Modified => 'M',
            FileStatus::Deleted => 'D',
            FileStatus::Renamed => 'R',
            FileStatus::Other => '?',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Added,
    Removed,
    Context,
}

impl LineKind {
    pub fn prefix(self) -> char {
        match self {
            LineKind::Added => '+',
            LineKind::Removed => '-',
            LineKind::Context => ' ',
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiffLine {
    pub kind: LineKind,
    /// Line number in the old file (None for added lines).
    pub old_lineno: Option<u32>,
    /// Line number in the new file (None for removed lines).
    pub new_lineno: Option<u32>,
    /// Line text without the trailing newline.
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct Hunk {
    /// The `@@ -a,b +c,d @@ ...` line, without the trailing newline.
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone)]
pub struct FileChange {
    /// Path in the new tree (the old path for deletions).
    pub path: String,
    /// Previous path, set only for renames.
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub is_binary: bool,
    pub hunks: Vec<Hunk>,
}

impl FileChange {
    /// Every added line, with its line number in the new file.
    pub fn added_lines(&self) -> impl Iterator<Item = (u32, &str)> {
        self.hunks
            .iter()
            .flat_map(|h| h.lines.iter())
            .filter(|l| l.kind == LineKind::Added)
            .map(|l| (l.new_lineno.unwrap_or(0), l.content.as_str()))
    }

    /// File extension, lowercased, if any.
    pub fn extension(&self) -> Option<String> {
        std::path::Path::new(&self.path)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
    }

    /// Final path component.
    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn lines_added(&self) -> usize {
        self.count(LineKind::Added)
    }

    pub fn lines_removed(&self) -> usize {
        self.count(LineKind::Removed)
    }

    fn count(&self, kind: LineKind) -> usize {
        self.hunks
            .iter()
            .flat_map(|h| h.lines.iter())
            .filter(|l| l.kind == kind)
            .count()
    }
}

/// Convert a libgit2 diff into owned `FileChange`s.
pub fn parse(diff: &Diff<'_>) -> Result<Vec<FileChange>> {
    let mut files = Vec::new();

    for idx in 0..diff.deltas().len() {
        let patch = Patch::from_diff(diff, idx)?;
        let delta = match &patch {
            Some(p) => p.delta(),
            None => diff.get_delta(idx).expect("delta index in range"),
        };

        let status = match delta.status() {
            Delta::Added => FileStatus::Added,
            Delta::Modified => FileStatus::Modified,
            Delta::Deleted => FileStatus::Deleted,
            Delta::Renamed => FileStatus::Renamed,
            _ => FileStatus::Other,
        };

        let path_of = |f: git2::DiffFile<'_>| f.path().map(|p| p.to_string_lossy().into_owned());
        let new_path = path_of(delta.new_file());
        let old_path = path_of(delta.old_file());
        let path = new_path
            .clone()
            .or_else(|| old_path.clone())
            .unwrap_or_default();
        let old_path = if status == FileStatus::Renamed {
            old_path
        } else {
            None
        };
        let is_binary = delta.flags().is_binary();

        let mut hunks = Vec::new();
        if let Some(patch) = &patch {
            for h in 0..patch.num_hunks() {
                let (hunk, line_count) = patch.hunk(h)?;
                let header = String::from_utf8_lossy(hunk.header())
                    .trim_end()
                    .to_string();
                let mut lines = Vec::with_capacity(line_count);
                for l in 0..line_count {
                    let line = patch.line_in_hunk(h, l)?;
                    let kind = match line.origin() {
                        '+' => LineKind::Added,
                        '-' => LineKind::Removed,
                        ' ' => LineKind::Context,
                        // '=', '>', '<': "no newline at end of file" markers.
                        _ => continue,
                    };
                    let content = String::from_utf8_lossy(line.content())
                        .trim_end_matches(['\n', '\r'])
                        .to_string();
                    lines.push(DiffLine {
                        kind,
                        old_lineno: line.old_lineno(),
                        new_lineno: line.new_lineno(),
                        content,
                    });
                }
                hunks.push(Hunk { header, lines });
            }
        }

        files.push(FileChange {
            path,
            old_path,
            status,
            is_binary,
            hunks,
        });
    }

    Ok(files)
}
