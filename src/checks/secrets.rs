use std::sync::LazyLock;

use regex::Regex;

use super::{Check, Finding, Severity};
use crate::diff::FileChange;

/// Flags credentials in added lines and staged `.env` files.
pub struct Secrets;

struct Pattern {
    regex: Regex,
    description: &'static str,
    severity: Severity,
}

static PATTERNS: LazyLock<Vec<Pattern>> = LazyLock::new(|| {
    let p = |re: &str, description, severity| Pattern {
        regex: Regex::new(re).expect("valid secret regex"),
        description,
        severity,
    };
    vec![
        p(
            r"\bAKIA[0-9A-Z]{16}\b",
            "AWS access key ID",
            Severity::Error,
        ),
        p(
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
            "private key",
            Severity::Error,
        ),
        p(
            r"\bgh[pousr]_[A-Za-z0-9]{36,}\b",
            "GitHub token",
            Severity::Error,
        ),
        p(
            r"\bxox[baprs]-[A-Za-z0-9-]{10,}",
            "Slack token",
            Severity::Error,
        ),
        p(
            r"\bsk-[A-Za-z0-9_-]{20,}",
            "API secret key (sk-...)",
            Severity::Error,
        ),
        p(
            r#"(?i)\b(api[_-]?key|secret|password|passwd|token)\b\s*[:=]\s*["'][^"'\s]{8,}["']"#,
            "hard-coded credential",
            Severity::Warning,
        ),
    ]
});

/// `.env`, `.env.local`, `.env.production`... but not templates.
fn is_env_file(name: &str) -> bool {
    let templates = [".env.example", ".env.sample", ".env.template", ".env.dist"];
    (name == ".env" || name.starts_with(".env.")) && !templates.contains(&name)
}

impl Check for Secrets {
    fn name(&self) -> &'static str {
        "secrets"
    }

    fn check(&self, file: &FileChange) -> Vec<Finding> {
        let mut findings = Vec::new();

        if is_env_file(file.file_name()) && file.status != crate::diff::FileStatus::Deleted {
            findings.push(Finding {
                check: self.name(),
                severity: Severity::Error,
                path: file.path.clone(),
                line: None,
                message:
                    "environment file staged; these usually hold secrets and belong in .gitignore"
                        .into(),
                snippet: None,
            });
        }

        for (lineno, text) in file.added_lines() {
            // Report the first (most specific) match per line only.
            if let Some(p) = PATTERNS.iter().find(|p| p.regex.is_match(text)) {
                findings.push(Finding {
                    check: self.name(),
                    severity: p.severity,
                    path: file.path.clone(),
                    line: Some(lineno),
                    message: format!("possible {}", p.description),
                    // Never echo the secret back to the terminal.
                    snippet: None,
                });
            }
        }

        findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::test_util::file_with_added;

    fn run(lines: &[&str]) -> Vec<Finding> {
        Secrets.check(&file_with_added("src/config.rs", lines))
    }

    #[test]
    fn flags_aws_key() {
        let f = run(&["let key = \"AKIAIOSFODNN7EXAMPLE\";"]);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].severity, Severity::Error);
        assert!(f[0].snippet.is_none(), "secret must not be echoed");
    }

    #[test]
    fn flags_private_key_and_github_token() {
        let f = run(&[
            "-----BEGIN RSA PRIVATE KEY-----",
            "token: ghp_abcdefghijklmnopqrstuvwxyz0123456789",
        ]);
        assert_eq!(f.len(), 2);
        assert_eq!(f[1].line, Some(2));
    }

    #[test]
    fn hard_coded_password_is_warning() {
        let f = run(&[r#"password = "hunter2hunter2""#]);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].severity, Severity::Warning);
    }

    #[test]
    fn ignores_ordinary_code() {
        assert!(run(&["let password = read_password()?;", "// set the token here"]).is_empty());
    }

    #[test]
    fn env_files() {
        assert!(is_env_file(".env"));
        assert!(is_env_file(".env.local"));
        assert!(!is_env_file(".env.example"));
        assert!(!is_env_file("env.rs"));

        let f = Secrets.check(&file_with_added("app/.env", &["FOO=bar"]));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].line, None);
    }
}
