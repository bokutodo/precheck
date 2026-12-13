use super::{Check, Finding, Severity};
use crate::diff::FileChange;

/// Flags unresolved merge conflict markers.
pub struct ConflictMarkers;

fn is_marker(line: &str) -> bool {
    // `<<<<<<< HEAD`, `>>>>>>> branch`, `||||||| base` (diff3 style) and a
    // bare `=======`. Exactly seven characters, followed by a space or the
    // end of the line, so `========` rules in docs are not flagged.
    ["<<<<<<<", ">>>>>>>", "|||||||", "======="]
        .iter()
        .any(|m| {
            line.strip_prefix(m)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
}

impl Check for ConflictMarkers {
    fn name(&self) -> &'static str {
        "conflict"
    }

    fn check(&self, file: &FileChange) -> Vec<Finding> {
        // A bare `=======` is also a Markdown/RST heading underline, so in
        // docs only the unambiguous markers count.
        let is_doc = matches!(
            file.extension().as_deref(),
            Some("md" | "markdown" | "rst" | "txt")
        );

        file.added_lines()
            .filter(|(_, text)| is_marker(text) && !(is_doc && text.starts_with('=')))
            .map(|(lineno, text)| Finding {
                check: self.name(),
                severity: Severity::Error,
                path: file.path.clone(),
                line: Some(lineno),
                message: "unresolved merge conflict marker".into(),
                snippet: Some(text.trim().to_string()),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::test_util::file_with_added;

    #[test]
    fn flags_all_three_markers() {
        let f = ConflictMarkers.check(&file_with_added(
            "src/lib.rs",
            &["<<<<<<< HEAD", "a", "=======", "b", ">>>>>>> feature"],
        ));
        let lines: Vec<_> = f.iter().map(|f| f.line.unwrap()).collect();
        assert_eq!(lines, [1, 3, 5]);
    }

    #[test]
    fn ignores_longer_rules_and_doc_underlines() {
        assert!(
            ConflictMarkers
                .check(&file_with_added("a.rs", &["// ========"]))
                .is_empty()
        );
        assert!(
            ConflictMarkers
                .check(&file_with_added("a.rs", &["=========="]))
                .is_empty()
        );
        assert!(
            ConflictMarkers
                .check(&file_with_added("README.md", &["Title", "======="]))
                .is_empty()
        );
    }
}
