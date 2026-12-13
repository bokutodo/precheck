# Precheck

A Rust CLI tool for pre-commit code review and automated commit message generation.

## Features

- **Review**: Run code review checks on staged changes
- **Message**: Generate commit messages from staged changes *(not implemented yet)*
- **Commit**: Run review and commit with generated message *(not implemented yet)*
- **Install**: Add a git pre-commit hook so the review runs on every commit

### Review checks

Checks only look at lines you **added**, so existing code in a file you touch is not flagged.

| Check      | Severity      | Flags |
|------------|---------------|-------|
| `secrets`  | error/warning | AWS keys, private keys, GitHub/Slack tokens, `sk-...` keys, staged `.env` files (errors); hard-coded `password = "..."` style values (warning). Secrets are never echoed to the terminal. |
| `conflict` | error         | Unresolved merge conflict markers (`<<<<<<<`, `=======`, `>>>>>>>`, `\|\|\|\|\|\|\|`) |
| `debug`    | warning       | `dbg!` (Rust), `console.log`/`debugger` (JS/TS), `breakpoint()`/`pdb.set_trace()` (Python) |
| `todo`     | info          | New `TODO`, `FIXME`, `XXX`, `HACK` markers |

Exit codes: `0` no errors found, `1` review found errors, `2` precheck itself failed (e.g. not in a git repo).

## Installation

```bash
cargo install --path .
```

## Usage

```bash
# Review staged changes
precheck review

# Review and print the staged diff
precheck review --diff

# Run the review automatically before every commit
precheck install
precheck uninstall

# Generate commit message
precheck message

# Review and commit
precheck commit
```

## Pre-commit hook

`precheck install` writes a `pre-commit` hook into the repository (honouring `core.hooksPath`). It runs `precheck review` and blocks the commit if the review finds errors; warnings and notes do not block.

- Skip the hook for one commit with `git commit --no-verify`.
- If a different `pre-commit` hook already exists, `install` refuses. `install --force` moves it to `pre-commit.precheck-backup`, and `uninstall` puts it back.
- The hook runs `precheck` from your `PATH`, falling back to the binary that installed it. If neither exists it prints a warning and lets the commit through.
- `git commit -a` and `git commit <paths>` are reviewed correctly: precheck reads the temporary index git passes to hooks.

## Dependencies

- `clap` - CLI argument parsing
- `git2` - Git repository operations
- `regex` - Pattern matching for checks
- `colored` - Colored terminal output
- `anyhow` - Error handling

## Development

```bash
cargo build
cargo test
```

Code layout:

- `src/git.rs`: finds the repository and diffs HEAD against the index
- `src/diff.rs`: owned model of the diff (`FileChange`, `Hunk`, `DiffLine`)
- `src/checks/`: the `Check` trait and one file per check
- `src/hook.rs`: installs and removes the pre-commit hook
- `src/main.rs`: the CLI
- `tests/review.rs`, `tests/install.rs`: end-to-end tests against throwaway repositories (the hook tests run real `git commit`)

To add a check, implement `Check` in a new file under `src/checks/` and add it to `default_checks()`.

Requires a Git repository with staged changes to function properly.