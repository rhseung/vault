use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use vault_core::env::manifest::Source;
use vault_core::registry::Address;
use vault_core::wire::{Request, Response};

use crate::client::{self, Socket, Transport};
use crate::{output, plugin, project};

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
enum State {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, serde::Serialize)]
struct Check {
    name: &'static str,
    state: State,
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fix: Option<String>,
}

impl Check {
    fn ok(name: &'static str, detail: impl Into<String>) -> Self {
        Self {
            name,
            state: State::Ok,
            detail: detail.into(),
            fix: None,
        }
    }

    fn warn(name: &'static str, detail: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            name,
            state: State::Warn,
            detail: detail.into(),
            fix: Some(fix.into()),
        }
    }

    fn fail(name: &'static str, detail: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            name,
            state: State::Fail,
            detail: detail.into(),
            fix: Some(fix.into()),
        }
    }
}

// 값은 읽지 않는다. 데몬 상태, 셸 훅, 프로젝트 파일의 모양, 에이전트 설정, 플러그인 도구만 본다.
pub fn run() -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    let mut checks = daemon();
    checks.push(shell_hook(
        &home,
        std::env::var("SHELL").unwrap_or_default().as_str(),
    ));
    checks.extend(project_checks(&cwd));
    checks.extend(plugins(std::env::var_os("PATH").unwrap_or_default().as_os_str()));
    report(&checks)
}

fn report(checks: &[Check]) -> ExitCode {
    let failed = checks.iter().any(|c| c.state == State::Fail);
    let mut out = io::stdout().lock();
    if out.is_terminal() {
        for check in checks {
            let mark = match check.state {
                State::Ok => "ok  ",
                State::Warn => "warn",
                State::Fail => "fail",
            };
            let _ = writeln!(out, "{mark}  {:<10} {}", check.name, check.detail);
            if let Some(fix) = &check.fix {
                let _ = writeln!(out, "      {:<10} {fix}", "");
            }
        }
    } else {
        drop(out);
        let _ = output::print(&json!({ "checks": checks }));
    }
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn status() -> Option<Value> {
    let request = Request {
        op: "daemon.status".into(),
        input: json!({}),
        caller: client::caller(),
    };
    match Socket::from_env().ok()?.send(&request).ok()? {
        Response::Ok(value) => Some(value),
        _ => None,
    }
}

fn daemon() -> Vec<Check> {
    let Some(status) = status() else {
        return vec![Check::fail(
            "daemon",
            "vaultd is not running",
            "open the Vault app, which starts vaultd",
        )];
    };
    let version = status["version"].as_str().unwrap_or("?");
    let mut checks = vec![Check::ok("daemon", format!("vaultd {version}"))];
    checks.push(if status["locked"] == Value::Bool(false) {
        Check::ok(
            "unlocked",
            format!("{} items", status["items"].as_u64().unwrap_or(0)),
        )
    } else {
        Check::warn("unlocked", "Vault is locked", "run `vault unlock`")
    });
    if status["grant_key"] == Value::Bool(false) {
        checks.push(Check::warn(
            "app",
            "the Vault app has not connected to vaultd",
            "open the Vault app so granted secrets keep working while Vault is locked",
        ));
    }
    checks
}

fn shell_hook(home: &Path, shell: &str) -> Check {
    let (name, rc) = if shell.ends_with("fish") {
        ("fish", home.join(".config/fish/config.fish"))
    } else if shell.ends_with("bash") {
        ("bash", home.join(".bashrc"))
    } else {
        ("zsh", home.join(".zshrc"))
    };
    let text = std::fs::read_to_string(&rc).unwrap_or_default();
    if text.contains("vault activate") {
        Check::ok("shell", format!("{name} hook in {}", rc.display()))
    } else {
        let line = if name == "fish" {
            "vault activate fish | source".to_owned()
        } else {
            format!("eval \"$(vault activate {name})\"")
        };
        Check::warn(
            "shell",
            format!("no vault hook in {}", rc.display()),
            format!("add `{line}` to {}", rc.display()),
        )
    }
}

fn project_checks(cwd: &Path) -> Vec<Check> {
    let found = match project::find(cwd) {
        Ok(Some(found)) => found,
        Ok(None) => return vec![Check::ok("project", "no vault.toml here")],
        Err(e) => {
            return vec![Check::fail(
                "project",
                e.message(),
                "fix vault.toml, then run `vault doctor` again",
            )];
        }
    };
    let dir = found.file.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let mut bad = Vec::new();
    for (name, entry) in &found.manifest.env {
        match entry.source() {
            Source::Reference(reference) if Address::parse(reference).is_err() => bad.push(name.as_str()),
            Source::Missing => bad.push(name.as_str()),
            _ => {}
        }
    }
    let mut checks = vec![if bad.is_empty() {
        Check::ok(
            "project",
            format!("{} keys in {}", found.manifest.env.len(), found.file.display()),
        )
    } else {
        Check::fail(
            "project",
            format!("{} has no usable source", bad.join(", ")),
            "set them with `vault set NAME` or fix the ref",
        )
    }];
    let plain: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| (n == ".env" || n.starts_with(".env.")) && !n.ends_with(".example"))
        .collect();
    if !plain.is_empty() {
        checks.push(Check::warn(
            "dotenv",
            format!("plaintext {} next to vault.toml", plain.join(", ")),
            "move them with `vault env import`",
        ));
    }
    let mcp = std::fs::read_to_string(dir.join(".mcp.json")).unwrap_or_default();
    checks.push(if mcp.contains("\"vault\"") {
        Check::ok("agent", "Claude Code uses `vault mcp`")
    } else {
        Check::warn(
            "agent",
            "no Vault MCP server for this project",
            "run `vault agent setup claude-code`",
        )
    });
    checks
}

fn plugins(path: &std::ffi::OsStr) -> Vec<Check> {
    plugin::installed()
        .into_iter()
        .map(|p| {
            if std::env::split_paths(path).any(|dir| dir.join(&p.executable).is_file()) {
                Check::ok("plugin", format!("{} wraps `{}`", p.name, p.executable))
            } else {
                Check::warn(
                    "plugin",
                    format!("{} is set up but `{}` is not on PATH", p.name, p.executable),
                    format!("install {} or `vault plugin remove {}`", p.executable, p.id),
                )
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{State, shell_hook};

    #[test]
    fn finds_the_hook_in_the_shell_rc() -> Result<(), Box<dyn std::error::Error>> {
        let home = std::env::temp_dir().join(format!("vault-doctor-{}", std::process::id()));
        std::fs::create_dir_all(&home)?;
        assert_eq!(shell_hook(&home, "/bin/zsh").state, State::Warn);
        std::fs::write(home.join(".zshrc"), "eval \"$(vault activate zsh)\"\n")?;
        assert_eq!(shell_hook(&home, "/bin/zsh").state, State::Ok);
        let fish = shell_hook(&home, "/opt/homebrew/bin/fish");
        assert_eq!(fish.state, State::Warn);
        assert_eq!(
            fish.fix
                .as_deref()
                .map(|f| f.contains("vault activate fish | source")),
            Some(true)
        );
        std::fs::remove_dir_all(home)?;
        Ok(())
    }
}
