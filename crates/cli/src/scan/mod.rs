mod files;
pub mod rules;

use std::io::{self, IsTerminal, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};

pub use files::{home, staged_texts};

use crate::output;
use crate::refs::Failure;

pub struct Options<'a> {
    pub paths: Vec<&'a str>,
    pub staged: bool,
    pub home: bool,
}

pub fn run(options: &Options<'_>) -> Result<ExitCode, Failure> {
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    if options.home {
        let dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| Failure::Usage("HOME is not set".into()))?;
        let found = home(&dir);
        let count = found.len();
        let _ = output::print(&json!({ "found": found }));
        return Ok(report(count, "plaintext secrets in your home folder"));
    }
    let texts = if options.staged {
        staged_texts(&cwd)?
    } else {
        let roots: Vec<PathBuf> = if options.paths.is_empty() {
            vec![cwd.clone()]
        } else {
            options.paths.iter().map(|p| cwd.join(p)).collect()
        };
        files::texts(&roots, &cwd)
    };
    let findings = findings(&texts);
    let count = findings.len();
    let _ = output::print(&json!({ "findings": findings, "files": texts.len() }));
    Ok(report(count, "plaintext secrets"))
}

// 값은 내보내지 않는다. 위치와 규칙, 길이만 알려 준다.
pub fn findings(texts: &[(String, files::Text)]) -> Vec<Value> {
    let mut out = Vec::new();
    for (path, text) in texts {
        match text {
            files::Text::SecretFile => out.push(json!({
                "path": path,
                "rule": "secret-file",
                "title": "File that holds secrets",
            })),
            files::Text::Content(text) => {
                for hit in rules::scan(text) {
                    out.push(json!({
                        "path": path,
                        "line": hit.line,
                        "column": hit.column,
                        "length": hit.length,
                        "rule": hit.rule,
                        "title": rules::title(hit.rule),
                    }));
                }
            }
        }
    }
    out
}

fn report(count: usize, what: &str) -> ExitCode {
    if count == 0 {
        return ExitCode::SUCCESS;
    }
    let message = format!("{what}: {count}");
    let mut body = output::error_body("secrets_found", &message);
    body.insert(
        "hint".into(),
        json!("Move each value into Vault with `vault set <NAME>` and use a vault:// reference, or end the line with `# vault-scan: allow` if it is not a secret."),
    );
    output::fail_with(&body, 1)
}

const HOOK_MARK: &str = "# vault scan";

fn hook_line(exe: &str) -> String {
    let quoted = format!("'{}'", exe.replace('\'', r"'\''"));
    format!("\"$(command -v vault || echo {quoted})\" scan --staged 1>&2 || exit 1 {HOOK_MARK}\n")
}

// 이미 있는 pre-commit 훅은 지우지 않고 한 줄을 더한다.
pub fn install_hook(cwd: &Path) -> Result<ExitCode, Failure> {
    let dir = files::git_dir(cwd).ok_or_else(|| Failure::Usage("not inside a Git repository".into()))?;
    let hooks = dir.join("hooks");
    std::fs::create_dir_all(&hooks).map_err(Failure::Io)?;
    let file = hooks.join("pre-commit");
    let existing = std::fs::read_to_string(&file).unwrap_or_default();
    if existing.contains(HOOK_MARK) {
        return Ok(output::print(&json!({ "hook": file, "installed": false })));
    }
    let mut text = if existing.is_empty() {
        "#!/bin/sh\n".to_owned()
    } else {
        existing
    };
    if !text.ends_with('\n') {
        text.push('\n');
    }
    // PATH가 짧은 GUI Git 클라이언트에서도 돌도록 지금 실행 중인 vault의 경로를 함께 적는다.
    let exe = std::env::current_exe().map_or_else(|_| "vault".into(), |p| p.display().to_string());
    text.push_str(&hook_line(&exe));
    std::fs::write(&file, text).map_err(Failure::Io)?;
    files::make_executable(&file).map_err(Failure::Io)?;
    if io::stderr().is_terminal() {
        let _ = writeln!(
            io::stderr(),
            "vault: commits in this repository are checked for plaintext secrets"
        );
    }
    Ok(output::print(&json!({ "hook": file, "installed": true })))
}
