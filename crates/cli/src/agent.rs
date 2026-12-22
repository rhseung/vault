use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::{Value, json};
use toml_edit::{DocumentMut, value};
use vault_core::env::manifest::{Manifest, Source};
use vault_core::registry::{AgentPolicy, Caller};

use crate::client::{self, Socket};
use crate::project::{self, Project};
use crate::refs::Failure;
use crate::{config, output};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    ClaudeCode,
    Codex,
    Cursor,
}

impl Agent {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "claude-code" | "claude" => Some(Self::ClaudeCode),
            "codex" => Some(Self::Codex),
            "cursor" => Some(Self::Cursor),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::Cursor => "cursor-agent",
        }
    }
}

const BEGIN: &str = "<!-- vault:begin -->";
const END: &str = "<!-- vault:end -->";

pub fn skill() -> String {
    format!(
        r"---
name: vault
description: Use this project's secrets through Vault. Read when a command needs an API key, database URL or other secret, or when a .env file seems missing.
---

# Secrets in this project

Secrets live in Vault, not in `.env` files. `vault.toml` lists them by name; you never see their values.

- Run commands that need secrets with `vault run -- <command>` (for example `vault run -- pnpm dev`). Values are injected as environment variables and masked in the output.
- Do not read `.env` files, key files, or print environment variables. They are not there, and the hook blocks it.
- To see which secrets this project has, read `vault.toml` or call the MCP tool `list_secrets`.
- If a command exits with code 4 (`approval_required`), it needs the person's approval. Tell them what you need and why, run `vault approval wait <approval_id>` (MCP: `wait_for_approval`), then run the command again. Do not try another way to get the value.
- Commands that delete or overwrite need `--force`; check them first with `--dry-run`.
- Find a command with `vault cli search <what you want>`.
- If a secret the project needs is missing, call `request_secret` (MCP) with its name and what it is for. The person types it into Vault; you only learn that it was saved.
- Never ask the person to paste a secret into the chat. Ask them to run `vault set NAME` instead.
- When a browser you drive reaches a login page, run `vault login` (MCP: `login`) instead of asking for the password. Vault fills the form after the person approves; you get back only which fields were filled.

Exit codes: 0 ok, 1 error, 2 usage, 3 locked (ask the person to unlock Vault), 4 approval required, 5 outside the grant, 6 not found.

vault {}
",
        env!("CARGO_PKG_VERSION")
    )
}

pub fn docs(topic: &str) -> ExitCode {
    match crate::discover::doc(topic) {
        Some(text) => {
            let _ = io::stdout().write_all(text.as_bytes());
            ExitCode::SUCCESS
        }
        None => output::fail(
            "usage",
            &format!("no doc `{topic}`; topics: {}", crate::discover::TOPICS.join(", ")),
            2,
        ),
    }
}

pub fn setup(name: &str, offer_grant: bool) -> Result<ExitCode, Failure> {
    let agent = Agent::parse(name).ok_or_else(|| {
        Failure::Usage(format!(
            "unknown agent `{name}`; use claude-code, codex or cursor"
        ))
    })?;
    if let Caller::Agent { .. } = client::caller() {
        return Err(Failure::Usage(
            "run vault agent setup yourself, not from inside an agent".into(),
        ));
    }
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    let found = project::find(&cwd)?;
    let dir = found
        .as_ref()
        .and_then(|p| p.file.parent())
        .map_or_else(|| cwd.clone(), Path::to_path_buf);
    let mut written = Vec::new();
    written.push(register_mcp(agent, &dir)?);
    written.push(install_skill(agent, &dir)?);
    if agent == Agent::ClaudeCode {
        written.push(install_hook(&dir)?);
    }
    written.push(write_context(agent, &dir, found.as_ref())?);
    register_shell(agent)?;
    let grant = match &found {
        Some(found) if offer_grant => offer(agent, found, &dir)?,
        _ => Value::Null,
    };
    Ok(output::print(&json!({
        "agent": agent.name(),
        "written": written,
        "shell_wrapper": agent.command(),
        "grant": grant,
    })))
}

fn read_json(file: &Path) -> Result<Value, Failure> {
    match fs::read_to_string(file) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| Failure::Usage(format!("{}: {e}", file.display())))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(Failure::Io(e)),
    }
}

fn write_file(file: &Path, text: &str) -> Result<PathBuf, Failure> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(Failure::Io)?;
    }
    fs::write(file, text).map_err(Failure::Io)?;
    Ok(file.to_path_buf())
}

fn write_json(file: &Path, value: &Value) -> Result<PathBuf, Failure> {
    let text = serde_json::to_string_pretty(value).map_err(|e| Failure::Io(e.into()))?;
    write_file(file, &format!("{text}\n"))
}

fn register_mcp(agent: Agent, dir: &Path) -> Result<PathBuf, Failure> {
    let server = json!({ "command": "vault", "args": ["mcp"] });
    match agent {
        Agent::ClaudeCode | Agent::Cursor => {
            let file = if agent == Agent::ClaudeCode {
                dir.join(".mcp.json")
            } else {
                dir.join(".cursor/mcp.json")
            };
            let mut config = read_json(&file)?;
            set_path(&mut config, &["mcpServers", "vault"], server);
            write_json(&file, &config)
        }
        Agent::Codex => {
            let file = dir.join(".codex/config.toml");
            let mut doc: DocumentMut = fs::read_to_string(&file)
                .unwrap_or_default()
                .parse()
                .map_err(|e: toml_edit::TomlError| Failure::Usage(e.to_string()))?;
            doc["mcp_servers"]["vault"]["command"] = value("vault");
            let mut args = toml_edit::Array::new();
            args.push("mcp");
            doc["mcp_servers"]["vault"]["args"] = value(args);
            write_file(&file, &doc.to_string())
        }
    }
}

fn set_path(target: &mut Value, path: &[&str], leaf: Value) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut node = target;
    for key in parents {
        if !node.get(*key).is_some_and(Value::is_object) {
            node[*key] = json!({});
        }
        node = &mut node[*key];
    }
    node[*last] = leaf;
}

fn install_skill(agent: Agent, dir: &Path) -> Result<PathBuf, Failure> {
    match agent {
        Agent::ClaudeCode => write_file(&dir.join(".claude/skills/vault/SKILL.md"), &skill()),
        Agent::Codex => write_file(&dir.join(".agents/skills/vault/SKILL.md"), &skill()),
        Agent::Cursor => {
            let body = skill();
            let body = body.split_once("\n---\n").map_or(body.as_str(), |(_, rest)| rest);
            write_file(
                &dir.join(".cursor/rules/vault.mdc"),
                &format!(
                    "---\ndescription: Use this project's secrets through Vault\nalwaysApply: true\n---\n{body}"
                ),
            )
        }
    }
}

fn install_hook(dir: &Path) -> Result<PathBuf, Failure> {
    let file = dir.join(".claude/settings.json");
    let mut settings = read_json(&file)?;
    let entry = json!({
        "matcher": "Bash|Read|Edit|Write|Grep",
        "hooks": [{ "type": "command", "command": "vault agent hook" }],
    });
    let hooks = settings
        .pointer("/hooks/PreToolUse")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let present = hooks.iter().any(|h| h.to_string().contains("vault agent hook"));
    if !present {
        let mut hooks = hooks;
        hooks.push(entry);
        set_path(&mut settings, &["hooks", "PreToolUse"], Value::Array(hooks));
    }
    write_json(&file, &settings)
}

fn context_file(agent: Agent, dir: &Path) -> PathBuf {
    let agents = dir.join("AGENTS.md");
    let claude = dir.join("CLAUDE.md");
    if agent == Agent::ClaudeCode && !agents.exists() {
        let points_elsewhere = fs::read_to_string(&claude).is_ok_and(|t| t.contains("@AGENTS.md"));
        if !points_elsewhere {
            return claude;
        }
    }
    agents
}

fn write_context(agent: Agent, dir: &Path, found: Option<&Project>) -> Result<PathBuf, Failure> {
    let file = context_file(agent, dir);
    let existing = fs::read_to_string(&file).unwrap_or_default();
    let section = context_section(found.map(|p| &p.manifest));
    let updated = match (existing.find(BEGIN), existing.find(END)) {
        (Some(start), Some(end)) if start < end => {
            format!("{}{section}{}", &existing[..start], &existing[end + END.len()..])
        }
        _ if existing.is_empty() => format!("{section}\n"),
        _ => format!("{}\n\n{section}\n", existing.trim_end()),
    };
    write_file(&file, &updated)
}

fn context_section(manifest: Option<&Manifest>) -> String {
    let mut names = Vec::new();
    if let Some(manifest) = manifest {
        for (name, entry) in &manifest.env {
            if entry.agent != AgentPolicy::Deny && entry.is_secret() {
                names.push(format!("`{name}`"));
            }
        }
    }
    let list = if names.is_empty() {
        "none yet".to_owned()
    } else {
        names.join(", ")
    };
    format!(
        "{BEGIN}\n## Secrets\n\nSecrets come from Vault, not `.env`. Run commands that need them with `vault run -- <command>`; values are masked in output. Do not read `.env` or print the environment. Secrets in `vault.toml`: {list}. Exit code 4 means the secret is outside your grant: tell the person and wait.\n{END}"
    )
}

fn register_shell(agent: Agent) -> Result<(), Failure> {
    let mut doc = config::read();
    let shell = doc.entry("shell").or_insert(toml_edit::table());
    let Some(shell) = shell.as_table_like_mut() else {
        return Err(Failure::Usage(
            "[shell] in the vault config is not a table".into(),
        ));
    };
    let agents = shell.entry("agents").or_insert(value(toml_edit::Array::new()));
    if let Some(list) = agents.as_array_mut()
        && !list.iter().any(|v| v.as_str() == Some(agent.command()))
    {
        list.push(agent.command());
    }
    config::write(&doc)
}

// 마지막에 grant를 제안한다. 사람이 터미널에서 직접 답할 때만 만든다.
fn offer(agent: Agent, found: &Project, dir: &Path) -> Result<Value, Failure> {
    let mut exec = Vec::new();
    let mut proxy = Vec::new();
    for (name, entry) in &found.manifest.env {
        if !matches!(entry.source(), Source::Reference(_)) {
            continue;
        }
        match entry.agent {
            AgentPolicy::Exec | AgentPolicy::Read => exec.push(name.clone()),
            AgentPolicy::Proxy => proxy.push(name.clone()),
            AgentPolicy::Deny => {}
        }
    }
    if exec.is_empty() && proxy.is_empty() {
        return Ok(Value::Null);
    }
    let mut secrets = exec.clone();
    secrets.extend(proxy.iter().cloned());
    let modes: Vec<&str> = if proxy.is_empty() {
        vec!["exec"]
    } else {
        vec!["exec", "proxy"]
    };
    let suggestion = format!(
        "vault grant add --agent {} --secrets '{}' --mode {} --for 30d",
        agent.name(),
        secrets.join(","),
        modes.join(",")
    );
    if !io::stdin().is_terminal() {
        return Ok(json!({ "suggested": suggestion }));
    }
    let mut err = io::stderr().lock();
    let _ = write!(
        err,
        "Let {} use {} for 30 days? [y/N] ",
        agent.name(),
        secrets.join(", ")
    );
    let _ = err.flush();
    drop(err);
    let mut answer = String::new();
    io::stdin().read_line(&mut answer).map_err(Failure::Io)?;
    if !matches!(answer.trim(), "y" | "Y" | "yes") {
        return Ok(json!({ "suggested": suggestion }));
    }
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    project::call(
        &mut socket,
        "daemon.grant.add",
        json!({
            "project": project::root(Some(found), dir),
            "agent": agent.name(),
            "secrets": secrets,
            "modes": modes,
            "for": "30d",
        }),
    )
}

// Claude Code PreToolUse 훅. 종료 코드 2와 stderr가 에이전트에게 돌아간다.
pub fn hook() -> ExitCode {
    let mut input = String::new();
    if io::stdin().take(1 << 20).read_to_string(&mut input).is_err() {
        return ExitCode::SUCCESS;
    }
    let Ok(event) = serde_json::from_str::<Value>(&input) else {
        return ExitCode::SUCCESS;
    };
    let cwd = event
        .get("cwd")
        .and_then(Value::as_str)
        .map_or_else(|| std::env::current_dir().unwrap_or_default(), PathBuf::from);
    let secrets = project::find(&cwd)
        .ok()
        .flatten()
        .map_or_default(|p| secret_names(&p.manifest));
    let tool = event.get("tool_name").and_then(Value::as_str).unwrap_or_default();
    let input = event.get("tool_input").cloned().unwrap_or(Value::Null);
    let staged = || staged_files(&cwd);
    let reason = check(tool, &input, &secrets, &staged)
        .or_else(|| commits(tool, &input).then(|| leaks(&cwd)).flatten());
    match reason {
        Some(reason) => {
            let _ = writeln!(io::stderr(), "vault: {reason}");
            ExitCode::from(2)
        }
        None => ExitCode::SUCCESS,
    }
}

fn commits(tool: &str, input: &Value) -> bool {
    let command = input.get("command").and_then(Value::as_str).unwrap_or_default();
    tool == "Bash"
        && command
            .split_whitespace()
            .collect::<Vec<_>>()
            .windows(2)
            .any(|w| w == ["git", "commit"])
}

// 값이 아니라 위치만 알려 준다. 에이전트가 고칠 곳을 찾으면 된다.
fn leaks(cwd: &Path) -> Option<String> {
    let texts = crate::scan::staged_texts(cwd).ok()?;
    let found = crate::scan::findings(&texts);
    let first = found.first()?;
    let place = match first.get("line") {
        Some(line) => format!("{}:{line}", first["path"].as_str().unwrap_or_default()),
        None => first["path"].as_str().unwrap_or_default().to_owned(),
    };
    Some(format!(
        "the staged changes hold {} plaintext secret(s), first at {place} ({}). Put the value in Vault with `vault set <NAME>` and use its vault:// reference; see `vault scan --staged`.",
        found.len(),
        first["title"].as_str().unwrap_or_default(),
    ))
}

fn secret_names(manifest: &Manifest) -> Vec<String> {
    let mut names: Vec<String> = manifest
        .env
        .iter()
        .chain(manifest.profiles.values().flat_map(|p| p.env.iter()))
        .filter(|(_, e)| e.is_secret())
        .map(|(n, _)| n.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

fn staged_files(cwd: &Path) -> Vec<String> {
    Command::new("git")
        .args(["diff", "--cached", "--name-only"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map_or_default(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::to_owned)
                .collect()
        })
}

pub fn is_secret_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let dotenv = (name == ".env" || name.starts_with(".env."))
        && !name.ends_with(".example")
        && !name.ends_with(".sample");
    let key = matches!(name, "id_rsa" | "id_ed25519" | "id_ecdsa" | "id_dsa")
        || [".pem", ".p12", ".pfx", ".key"]
            .iter()
            .any(|ext| name.ends_with(ext));
    dotenv || key || path.contains("/.ssh/") || name == "vault.local.toml"
}

pub fn check(
    tool: &str,
    input: &Value,
    secrets: &[String],
    staged: &dyn Fn() -> Vec<String>,
) -> Option<String> {
    if tool != "Bash" {
        let path = input
            .get("file_path")
            .or_else(|| input.get("path"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        return is_secret_file(path).then(|| {
            format!(
                "{path} holds secrets. Secrets come from Vault: run commands with `vault run -- <command>`."
            )
        });
    }
    let command = input.get("command").and_then(Value::as_str).unwrap_or_default();
    let words: Vec<&str> = command
        .split(|c: char| c.is_whitespace() || matches!(c, '|' | ';' | '&' | '(' | ')' | '<' | '>' | '`'))
        .filter(|w| !w.is_empty())
        .collect();
    let mentions_file = words
        .iter()
        .map(|w| w.trim_matches(['\'', '"']))
        .find(|w| is_secret_file(w));
    if let Some(file) = mentions_file {
        return Some(format!(
            "`{file}` holds secrets and is not to be read. Use `vault run -- <command>` to give a command its secrets."
        ));
    }
    let dumps_env = command
        .split(['|', ';', '&', '(', ')', '`', '\n'])
        .map(|segment| segment.split_whitespace().collect::<Vec<_>>())
        .any(|w| match w.as_slice() {
            ["printenv", ..] | ["set"] => true,
            ["env" | "export" | "declare" | "typeset", rest @ ..] => rest.iter().all(|a| a.starts_with('-')),
            _ => false,
        });
    if dumps_env {
        return Some("printing the environment would show secrets. Ask for the variable names instead, or read vault.toml.".into());
    }
    if let Some(name) = secrets
        .iter()
        .find(|n| command.contains(&format!("${n}")) || command.contains(&format!("${{{n}}}")))
    {
        return Some(format!(
            "this command expands ${name}, a secret. Let the program read it from its environment instead of putting it on the command line."
        ));
    }
    if words.windows(2).any(|w| w == ["git", "commit"])
        && let Some(file) = staged().into_iter().find(|f| is_secret_file(f))
    {
        return Some(format!(
            "{file} is staged and holds secrets. Unstage it with `git restore --staged {file}`."
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{check, context_section, is_secret_file, skill};

    fn bash(command: &str) -> Option<String> {
        check(
            "Bash",
            &json!({ "command": command }),
            &["STRIPE_KEY".into()],
            &Vec::new,
        )
    }

    #[test]
    fn blocks_secret_reads() {
        assert!(bash("cat .env").is_some());
        assert!(bash("grep KEY .env.local").is_some());
        assert!(bash("printenv").is_some());
        assert!(bash("env | grep STRIPE").is_some());
        assert!(bash("export").is_some());
        assert!(bash("vault run -- sh -c 'echo $STRIPE_KEY'").is_some());
        assert!(bash("curl -H \"Authorization: ${STRIPE_KEY}\" x").is_some());
        assert!(bash("cat ~/.ssh/id_ed25519").is_some());
        assert!(check("Read", &json!({ "file_path": "/p/.env" }), &[], &Vec::new).is_some());
        let staged = || vec![".env.production".to_owned()];
        assert!(check("Bash", &json!({ "command": "git commit -m x" }), &[], &staged).is_some());
    }

    #[test]
    fn lets_normal_work_through() {
        assert!(bash("vault run -- pnpm dev").is_none());
        assert!(bash("cat .env.example").is_none());
        assert!(bash("env FOO=1 pnpm test").is_none());
        assert!(bash("export FOO=1").is_none());
        assert!(bash("set -euo pipefail; pnpm test").is_none());
        assert!(bash("git commit -m 'fix'").is_none());
        assert!(check("Read", &json!({ "file_path": "/p/src/env.ts" }), &[], &Vec::new).is_none());
        assert!(!is_secret_file("vault.toml"));
    }

    #[test]
    fn documents_the_flow() {
        assert!(skill().starts_with("---\nname: vault\n"));
        assert!(context_section(None).contains("vault run"));
    }
}
