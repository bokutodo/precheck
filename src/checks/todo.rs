use std::sync::LazyLock;

use regex::Regex;

use super::{Check, Finding, Severity};
use crate::diff::FileChange;

/// Notes new TODO / FIXME / XXX / HACK markers. Informational only.
pub struct TodoMarkers;

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(TODO|FIXME|XXX|HACK)\b").expect("valid todo regex"));

impl Check for TodoMarkers {
    fn name(&self) -> &'static str {
        "todo"
    }

    fn check(&self, file: &FileChange) -> Vec<Finding> {
        file.added_lines()
            .filter_map(|(lineno, text)| {
                let marker = MARKER.find(text)?.as_str();
                Some(Finding {
                    check: self.name(),
                    severity: Severity::Info,
                    path: file.path.clone(),
                    line: Some(lineno),
                    message: format!("new {marker} added"),
                    snippet: Some(text.trim().to_string()),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::test_util::file_with_added;

    #[test]
    fn finds_markers() {
        let f = TodoMarkers.check(&file_with_added(
            "a.rs",
            &[
                "// TODO: handle errors",
                "fn todo_list() {}",
                "# FIXME later",
            ],
        ));
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].message, "new TODO added");
        assert_eq!(f[1].line, Some(3));
    }
}
