use std::sync::LazyLock;

use regex::Regex;

use super::{Check, Finding, Severity};
use crate::diff::FileChange;

/// Flags debugging leftovers such as `dbg!`, `console.log` and `breakpoint()`.
pub struct DebugStatements;

struct LangPatterns {
    extensions: &'static [&'static str],
    patterns: Vec<(Regex, &'static str)>,
}

static LANGS: LazyLock<Vec<LangPatterns>> = LazyLock::new(|| {
    let re = |s: &str| Regex::new(s).expect("valid debug regex");
    vec![
        LangPatterns {
            extensions: &["rs"],
            patterns: vec![(re(r"\bdbg!\s*\("), "dbg! macro")],
        },
        LangPatterns {
            extensions: &["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte"],
            patterns: vec![
                (re(r"\bconsole\.(log|debug|trace)\s*\("), "console logging"),
                (re(r"\bdebugger\s*;?\s*$"), "debugger statement"),
            ],
        },
        LangPatterns {
            extensions: &["py"],
            patterns: vec![
                (re(r"\bbreakpoint\s*\(\s*\)"), "breakpoint() call"),
                (re(r"\b(i?pdb)\.set_trace\s*\("), "pdb.set_trace() call"),
            ],
        },
    ]
});

/// True when the line is a whole-line comment, so `// dbg!(x)` is not flagged.
fn is_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("//") || t.starts_with('#') || t.starts_with("/*") || t.starts_with('*')
}

impl Check for DebugStatements {
    fn name(&self) -> &'static str {
        "debug"
    }

    fn check(&self, file: &FileChange) -> Vec<Finding> {
        let Some(ext) = file.extension() else {
            return Vec::new();
        };
        let Some(lang) = LANGS.iter().find(|l| l.extensions.contains(&ext.as_str())) else {
            return Vec::new();
        };

        file.added_lines()
            .filter(|(_, text)| !is_comment(text))
            .filter_map(|(lineno, text)| {
                let (_, what) = lang.patterns.iter().find(|(re, _)| re.is_match(text))?;
                Some(Finding {
                    check: self.name(),
                    severity: Severity::Warning,
                    path: file.path.clone(),
                    line: Some(lineno),
                    message: format!("{what} left in code"),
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
    fn rust_dbg() {
        let f = DebugStatements.check(&file_with_added("src/main.rs", &["let x = dbg!(y);"]));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].severity, Severity::Warning);
    }

    #[test]
    fn js_and_python() {
        let js =
            DebugStatements.check(&file_with_added("app.ts", &["console.log(x)", "debugger;"]));
        assert_eq!(js.len(), 2);
        let py = DebugStatements.check(&file_with_added(
            "a.py",
            &["breakpoint()", "import pdb; pdb.set_trace()"],
        ));
        assert_eq!(py.len(), 2);
    }

    #[test]
    fn patterns_are_per_language() {
        // console.log in a Rust string, dbg! in a Python file: not flagged.
        assert!(
            DebugStatements
                .check(&file_with_added("a.rs", &["let s = \"console.log(x)\";"]))
                .is_empty()
        );
        assert!(
            DebugStatements
                .check(&file_with_added("a.py", &["dbg!(x)"]))
                .is_empty()
        );
        assert!(
            DebugStatements
                .check(&file_with_added("Makefile", &["dbg!(x)"]))
                .is_empty()
        );
    }

    #[test]
    fn skips_comments() {
        assert!(
            DebugStatements
                .check(&file_with_added("a.rs", &["    // dbg!(x);"]))
                .is_empty()
        );
        assert!(
            DebugStatements
                .check(&file_with_added("a.py", &["# breakpoint()"]))
                .is_empty()
        );
    }
}
