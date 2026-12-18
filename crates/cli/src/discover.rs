use clap::Command;
use serde_json::{Value, json};

use crate::commands;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub about: String,
}

pub fn entries() -> Vec<Entry> {
    let mut out = Vec::new();
    walk(&commands::command(), "", &mut out);
    out
}

fn walk(command: &Command, prefix: &str, out: &mut Vec<Entry>) {
    for sub in command
        .get_subcommands()
        .filter(|c| !c.is_hide_set() && c.get_name() != "help")
    {
        let path = format!("{prefix}{} ", sub.get_name());
        let has_children = sub.get_subcommands().any(|c| c.get_name() != "help");
        if has_children {
            walk(sub, &path, out);
        } else {
            out.push(Entry {
                path: format!("vault {}", path.trim_end()),
                about: sub.get_about().map_or_default(ToString::to_string),
            });
        }
    }
}

// 같은 일을 다르게 부르는 말. 에이전트가 쓰는 낱말로 명령을 찾게 한다.
const SYNONYMS: &[(&str, &[&str])] = &[
    (
        "secret",
        &["password", "token", "key", "credential", "api", "value"],
    ),
    ("run", &["execute", "start", "launch", "dev", "server", "test"]),
    ("env", &["dotenv", ".env", "environment", "variable", "variables"]),
    ("grant", &["permission", "allow", "access", "authorize"]),
    ("approval", &["approve", "wait", "pending", "request"]),
    ("item", &["entry", "login", "record"]),
    ("read", &["get", "show", "print", "fetch"]),
    ("set", &["save", "store", "add", "put", "create"]),
    ("import", &["migrate", "move", "load"]),
    ("lock", &["unlock", "touch", "biometric", "locked"]),
];

const STOP: &[&str] = &[
    "a", "an", "the", "my", "to", "for", "into", "in", "of", "with", "and", "i", "me", "it", "this", "that",
    "on", "is", "be", "how", "do", "can",
];

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '.')
        .filter(|w| !w.is_empty() && !STOP.contains(&w.to_lowercase().as_str()))
        .map(str::to_lowercase)
        .collect()
}

fn expand(word: &str) -> Vec<&str> {
    SYNONYMS
        .iter()
        .filter(|(head, others)| *head == word || others.contains(&word))
        .flat_map(|(head, others)| std::iter::once(*head).chain(others.iter().copied()))
        .collect()
}

fn score(entry: &Entry, query: &[String]) -> u32 {
    let path = words(&entry.path);
    let about = words(&entry.about);
    query
        .iter()
        .map(|q| {
            let exact = |w: &String| w == q || w.trim_end_matches('s') == q.trim_end_matches('s');
            if path.iter().any(exact) {
                4
            } else if about.iter().any(exact) {
                2
            } else {
                u32::from(
                    expand(q)
                        .iter()
                        .any(|s| path.iter().chain(&about).any(|w| w == s)),
                )
            }
        })
        .sum()
}

pub fn search(query: &str, limit: usize) -> Value {
    let query = words(query);
    let mut scored: Vec<(u32, Entry)> = entries()
        .into_iter()
        .map(|e| (score(&e, &query), e))
        .filter(|(s, _)| *s > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    json!({
        "results": scored
            .into_iter()
            .take(limit)
            .map(|(score, e)| json!({ "command": e.path, "summary": e.about, "score": score }))
            .collect::<Vec<_>>(),
    })
}

pub fn tree() -> Value {
    fn node(command: &Command) -> Value {
        let args: Vec<Value> = command
            .get_arguments()
            .filter(|a| !a.is_hide_set() && !matches!(a.get_id().as_str(), "help" | "version"))
            .map(|a| {
                json!({
                    "name": a.get_id().as_str(),
                    "long": a.get_long(),
                    "short": a.get_short().map(String::from),
                    "required": a.is_required_set(),
                    "positional": a.is_positional(),
                    "help": a.get_help().map(ToString::to_string),
                })
            })
            .collect();
        let subcommands: Vec<Value> = command
            .get_subcommands()
            .filter(|c| !c.is_hide_set() && c.get_name() != "help")
            .map(node)
            .collect();
        json!({
            "name": command.get_name(),
            "about": command.get_about().map(ToString::to_string),
            "args": args,
            "subcommands": subcommands,
        })
    }
    node(&commands::command())
}

pub const TOPICS: &[&str] = &["agent", "grant", "policy", "vault-toml", "exit-codes"];

pub fn doc(topic: &str) -> Option<String> {
    Some(match topic {
        "agent" => crate::agent::skill(),
        "grant" => GRANT.to_owned(),
        "policy" => POLICY.to_owned(),
        "vault-toml" => VAULT_TOML.to_owned(),
        "exit-codes" => EXIT_CODES.to_owned(),
        _ => return None,
    })
}

const GRANT: &str = r"# Grants

A grant lets one agent use some of a project's secrets without asking each time.

    vault grant add --agent claude-code --secrets 'STRIPE_*,DATABASE_URL' --mode exec --command 'pnpm *' --for 30d
    vault grant ls
    vault grant revoke <id>

- Only people make grants. When an agent asks, Vault shows an approval panel instead.
- A grant covers one project folder, one agent, secret name patterns (`*` only), modes and, for exec, command patterns.
- Inside the grant, `vault run` works without Touch ID. Outside it the command exits 4 with an `approval_id`.
- Wait for the answer with `vault approval wait <approval_id>`, then run the command again. The person can allow it once or add it to the grant.
";

const POLICY: &str = r#"# Agent policy

Each secret in vault.toml has `agent = "..."`, the most an agent may do with it:

- `deny`: agents never see it, not even its name.
- `proxy`: only through `vault proxy run`, which injects it at the network edge.
- `exec` (default): `vault run` puts it in the environment of the command; output is masked.
- `read`: an agent with a read grant may get the value itself (`vault mcp --allow-get-secret`).

read includes exec, and exec includes proxy. A grant can never be wider than the policy.
"#;

const VAULT_TOML: &str = r#"# vault.toml

    [project]
    name = "folio"
    vault = "personal"

    [env]
    DATABASE_URL = { ref = "vault://personal/<item-id>/token", agent = "exec" }
    NEXT_PUBLIC_SITE = { value = "https://example.com" }

    [profiles.prod.env]
    DATABASE_URL = { ref = "vault://personal/<other-id>/token" }

- `ref` points into Vault, `value` is plain config, `sealed` is an age ciphertext for CI and teammates.
- `vault set NAME` stores a new secret and writes its `ref`. `vault env import` moves a .env file in.
- `vault.local.toml` overrides it on this machine and is not committed.
- `-p NAME` or `VAULT_PROFILE` picks a profile.
"#;

const EXIT_CODES: &str = r"# Exit codes

0 ok, 1 error, 2 usage, 3 locked, 4 approval required, 5 outside the grant, 6 not found.

When stderr is not a terminal, errors are one JSON line: `{code, message, hint, retryable, docs}`.
An approval error also has `approval_id`; wait with `vault approval wait <approval_id>`.
";

#[cfg(test)]
mod tests {
    use super::{TOPICS, doc, entries, search};

    #[test]
    fn finds_commands_by_task() {
        let top = |q: &str| {
            search(q, 5)["results"][0]["command"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        assert_eq!(top("move my .env file into vault"), "vault env import");
        assert_eq!(top("let an agent use secrets"), "vault grant add");
        assert_eq!(top("wait for approval"), "vault approval wait");
        assert!(entries().iter().all(|e| !e.path.contains("hook-env")));
    }

    #[test]
    fn every_topic_has_a_doc() {
        assert!(TOPICS.iter().all(|t| doc(t).is_some()));
        assert!(doc("nope").is_none());
    }
}
