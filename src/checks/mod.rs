//! Review checks. Each check looks at one staged file and reports findings.
//!
//! Checks only look at *added* lines, so existing code in a file you touch
//! does not produce noise.

mod conflict;
mod debug;
mod secrets;
mod todo;

pub use conflict::ConflictMarkers;
pub use debug::DebugStatements;
pub use secrets::Secrets;
pub use todo::TodoMarkers;

use crate::diff::FileChange;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Finding {
    /// Name of the check that produced this finding.
    pub check: &'static str,
    pub severity: Severity,
    pub path: String,
    /// Line number in the new file, if the finding is about a specific line.
    pub line: Option<u32>,
    pub message: String,
    /// The offending line, trimmed. None when it should not be printed
    /// (for example, a line that contains a secret).
    pub snippet: Option<String>,
}

pub trait Check {
    /// Short identifier, shown in output, e.g. `secrets`.
    fn name(&self) -> &'static str;
    fn check(&self, file: &FileChange) -> Vec<Finding>;
}

/// The checks `precheck review` runs.
pub fn default_checks() -> Vec<Box<dyn Check>> {
    vec![
        Box::new(Secrets),
        Box::new(ConflictMarkers),
        Box::new(DebugStatements),
        Box::new(TodoMarkers),
    ]
}

/// Run every check on every file. Findings come back sorted by severity
/// (most severe first), then by path and line.
pub fn run_checks(files: &[FileChange], checks: &[Box<dyn Check>]) -> Vec<Finding> {
    let mut findings: Vec<Finding> = files
        .iter()
        .flat_map(|file| checks.iter().flat_map(move |c| c.check(file)))
        .collect();
    findings.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.line.cmp(&b.line))
    });
    findings
}

#[cfg(test)]
pub(crate) mod test_util {
    use crate::diff::{DiffLine, FileChange, FileStatus, Hunk, LineKind};

    /// A modified file whose added lines are `added`, numbered from 1.
    pub fn file_with_added(path: &str, added: &[&str]) -> FileChange {
        let lines = added
            .iter()
            .enumerate()
            .map(|(i, text)| DiffLine {
                kind: LineKind::Added,
                old_lineno: None,
                new_lineno: Some(i as u32 + 1),
                content: text.to_string(),
            })
            .collect();
        FileChange {
            path: path.to_string(),
            old_path: None,
            status: FileStatus::Modified,
            is_binary: false,
            hunks: vec![Hunk {
                header: "@@ -0,0 +1 @@".into(),
                lines,
            }],
        }
    }
}
