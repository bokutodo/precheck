use std::process::ExitCode;

use clap::{Parser, Subcommand};
use colored::Colorize;

use precheck::checks::{self, Finding, Severity};
use precheck::diff::{FileChange, LineKind};
use precheck::git;
use precheck::hook::{self, InstallOutcome, UninstallOutcome};

#[derive(Parser)]
#[command(name = "precheck", version)]
#[command(about = "A pre-commit code reviewer and commit message generator", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run code review checks on staged changes
    Review {
        /// Also print the staged diff
        #[arg(long)]
        diff: bool,
    },
    /// Generate a commit message from staged changes
    Message,
    /// Run review, then commit with generated message
    Commit,
    /// Install a git pre-commit hook that runs `precheck review`
    Install {
        /// Back up and replace an existing pre-commit hook not made by precheck
        #[arg(long)]
        force: bool,
    },
    /// Remove the pre-commit hook installed by `precheck install`
    Uninstall,
}

/// Exit codes: 0 = no errors found, 1 = review found errors,
/// 2 = precheck itself failed (not a repo, git error, ...).
const EXIT_FINDINGS: u8 = 1;
const EXIT_FAILURE: u8 = 2;

fn main() -> ExitCode {
    let cli = Cli::parse();

    let result = match cli.command {
        Commands::Review { diff } => run_review(diff),
        Commands::Install { force } => run_install(force),
        Commands::Uninstall => run_uninstall(),
        Commands::Message | Commands::Commit => {
            eprintln!("{}", "Not implemented yet.".yellow());
            Ok(ExitCode::from(EXIT_FAILURE))
        }
    };

    result.unwrap_or_else(|e| {
        eprintln!("{} {:#}", "error:".red().bold(), e);
        ExitCode::from(EXIT_FAILURE)
    })
}

fn run_review(show_diff: bool) -> anyhow::Result<ExitCode> {
    let files = git::staged_changes()?;

    if files.is_empty() {
        println!(
            "{}",
            "No staged changes. Use `git add` to stage files first.".yellow()
        );
        return Ok(ExitCode::SUCCESS);
    }

    println!(
        "{} {} staged file(s)",
        "Reviewing".blue().bold(),
        files.len()
    );
    for file in &files {
        print_file_summary(file);
    }

    if show_diff {
        println!();
        for file in &files {
            print_file_diff(file);
        }
    }

    let findings = checks::run_checks(&files, &checks::default_checks());
    println!();
    for finding in &findings {
        print_finding(finding);
    }

    let count = |s| findings.iter().filter(|f| f.severity == s).count();
    let (errors, warnings, infos) = (
        count(Severity::Error),
        count(Severity::Warning),
        count(Severity::Info),
    );

    if findings.is_empty() {
        println!("{}", "✓ No issues found".green().bold());
    } else {
        println!("{errors} error(s), {warnings} warning(s), {infos} note(s)");
    }

    if errors > 0 {
        println!(
            "{}",
            "✗ Review failed: fix the errors above before committing"
                .red()
                .bold()
        );
        Ok(ExitCode::from(EXIT_FINDINGS))
    } else {
        if !findings.is_empty() {
            println!("{}", "✓ No blocking issues".green().bold());
        }
        Ok(ExitCode::SUCCESS)
    }
}

fn run_install(force: bool) -> anyhow::Result<ExitCode> {
    let repo = git::open_repo()?;
    let path = hook::hook_path(&repo)?;
    match hook::install(&repo, force)? {
        InstallOutcome::Installed => {
            println!(
                "{} pre-commit hook at {}",
                "Installed".green().bold(),
                path.display()
            )
        }
        InstallOutcome::Updated => {
            println!(
                "{} pre-commit hook at {}",
                "Updated".green().bold(),
                path.display()
            )
        }
        InstallOutcome::ReplacedWithBackup { backup } => println!(
            "{} pre-commit hook at {} (previous hook saved to {})",
            "Installed".green().bold(),
            path.display(),
            backup.display()
        ),
    }
    println!(
        "`precheck review` will now run before every commit. Skip it once with `git commit --no-verify`."
    );
    Ok(ExitCode::SUCCESS)
}

fn run_uninstall() -> anyhow::Result<ExitCode> {
    let repo = git::open_repo()?;
    match hook::uninstall(&repo)? {
        UninstallOutcome::Removed => println!("{} pre-commit hook", "Removed".green().bold()),
        UninstallOutcome::RestoredBackup => println!(
            "{} pre-commit hook and restored the previous one",
            "Removed".green().bold()
        ),
        UninstallOutcome::NotInstalled => println!("No pre-commit hook installed; nothing to do"),
    }
    Ok(ExitCode::SUCCESS)
}

fn print_file_summary(file: &FileChange) {
    let name = match &file.old_path {
        Some(old) => format!("{old} -> {}", file.path),
        None => file.path.clone(),
    };
    let stats = if file.is_binary {
        "binary".dimmed().to_string()
    } else {
        format!(
            "{} {}",
            format!("+{}", file.lines_added()).green(),
            format!("-{}", file.lines_removed()).red()
        )
    };
    println!("  {} {name}  {stats}", file.status.code());
}

fn print_file_diff(file: &FileChange) {
    println!(
        "{}",
        format!("--- {}", file.old_path.as_deref().unwrap_or(&file.path)).bold()
    );
    println!("{}", format!("+++ {}", file.path).bold());
    if file.is_binary {
        println!("{}", "Binary file changed".dimmed());
    }
    for hunk in &file.hunks {
        println!("{}", hunk.header.cyan());
        for line in &hunk.lines {
            let text = format!("{}{}", line.kind.prefix(), line.content);
            match line.kind {
                LineKind::Added => println!("{}", text.green()),
                LineKind::Removed => println!("{}", text.red()),
                LineKind::Context => println!("{text}"),
            }
        }
    }
    println!();
}

fn print_finding(f: &Finding) {
    let label = format!("{}[{}]", f.severity.label(), f.check);
    let label = match f.severity {
        Severity::Error => label.red().bold(),
        Severity::Warning => label.yellow().bold(),
        Severity::Info => label.blue(),
    };
    let location = match f.line {
        Some(line) => format!("{}:{line}", f.path),
        None => f.path.clone(),
    };
    println!("{label} {}: {}", location.bold(), f.message);
    if let Some(snippet) = &f.snippet {
        println!("    {} {}", "|".dimmed(), snippet.dimmed());
    }
}
