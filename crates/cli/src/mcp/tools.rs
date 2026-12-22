use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vault_core::env::manifest::{Entry, Source};
use vault_core::grants::grant::{self, Grant, Use};
use vault_core::registry::{AgentPolicy, Caller};

use super::Server;
use crate::client::Transport;
use crate::project::{self, Project};
use crate::refs;

impl<T: Transport> Server<T> {
    pub(super) fn agent_tool(&mut self, name: &str, arguments: &Value) -> Option<Result<Value, String>> {
        let profile = arguments.get("profile").and_then(Value::as_str);
        Some(match name {
            "list_secrets" => self.list_secrets(profile),
            "run" => self.run(arguments, profile),
            "login" => {
                let text = |key: &str| arguments.get(key).and_then(Value::as_str);
                let caller = self.caller();
                crate::login::login(
                    &mut self.transport,
                    &caller,
                    &crate::login::Options {
                        cdp: text("cdp").unwrap_or("http://127.0.0.1:9222"),
                        site: text("site"),
                        item: text("item"),
                    },
                )
            }
            "request_secret" => self.request("secret", arguments),
            "request_access" => self.request("access", arguments),
            "wait_for_approval" => self.wait_for_approval(arguments),
            "get_secret" if self.get_secret => self.get_secret_value(arguments, profile),
            _ => return None,
        })
    }

    // 값은 없다. deny인 시크릿은 이름도 보이지 않는다.
    fn list_secrets(&mut self, profile: Option<&str>) -> Result<Value, String> {
        let (found, root) = project()?;
        let Some(found) = found else {
            return Ok(json!({ "secrets": [] }));
        };
        // 데몬이 이미 만료된 grant를 걸러서 준다.
        let grants: Vec<Grant> = self
            .send("daemon.grant.list", json!({}))
            .ok()
            .and_then(|v| serde_json::from_value(v.get("grants")?.clone()).ok())
            .unwrap_or_default();
        let Caller::Agent { name: agent } = self.caller() else {
            return Err("not an agent".into());
        };
        let env = found.manifest.env_for(profile).map_err(|e| e.to_string())?;
        let secrets: Vec<Value> = env
            .into_iter()
            .filter(|(_, entry)| entry.agent != AgentPolicy::Deny)
            .map(|(key, entry)| {
                let covered = |mode| {
                    grant::allowed(
                        &grants,
                        &Use {
                            project: &root,
                            agent: &agent,
                            secret: key,
                            policy: entry.agent,
                            mode,
                            command: None,
                        },
                        0,
                    )
                };
                json!({
                    "name": key,
                    "description": entry.description,
                    "policy": entry.agent,
                    "type": entry.kind(),
                    "has_value": entry.source() != Source::Missing,
                    "secret": entry.is_secret(),
                    "granted": !entry.is_secret() || covered(AgentPolicy::Exec) || covered(AgentPolicy::Proxy),
                })
            })
            .collect();
        Ok(json!({ "project": root, "secrets": secrets }))
    }

    fn run(&mut self, arguments: &Value, profile: Option<&str>) -> Result<Value, String> {
        let command: Vec<String> =
            arguments
                .get("command")
                .and_then(Value::as_array)
                .map_or_default(|parts| {
                    parts
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                });
        let caller = self.caller();
        let captured =
            refs::capture(&mut self.transport, caller, &command, profile).map_err(|f| f.message())?;
        Ok(json!({ "exit_code": captured.code, "stdout": captured.stdout, "stderr": captured.stderr }))
    }

    fn request(&mut self, kind: &str, arguments: &Value) -> Result<Value, String> {
        let (_, root) = project()?;
        let mut input = arguments.clone();
        if let Value::Object(map) = &mut input {
            map.insert("kind".into(), json!(kind));
            map.insert("project".into(), json!(root));
        }
        let out = self.send("daemon.request", input)?;
        Ok(json!({
            "requested": true,
            "id": out.get("id"),
            "message": "asked in Vault; call wait_for_approval with this id, then try again",
        }))
    }

    fn wait_for_approval(&mut self, arguments: &Value) -> Result<Value, String> {
        let id = arguments
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let timeout = Duration::from_secs(
            arguments
                .get("timeout_seconds")
                .and_then(Value::as_u64)
                .unwrap_or(30)
                .min(60),
        );
        let started = Instant::now();
        loop {
            let answer = self.send("daemon.approval", json!({ "id": id }))?;
            let pending = answer.get("status").and_then(Value::as_str) == Some("pending");
            if !pending || started.elapsed() >= timeout {
                return Ok(answer);
            }
            thread::sleep(Duration::from_millis(500));
        }
    }

    fn get_secret_value(&mut self, arguments: &Value, profile: Option<&str>) -> Result<Value, String> {
        let name = arguments.get("name").and_then(Value::as_str).unwrap_or_default();
        let (found, root) = project()?;
        let found = found.ok_or("no vault.toml here")?;
        let env = found.manifest.env_for(profile).map_err(|e| e.to_string())?;
        let entry: &Entry = env
            .get(name)
            .copied()
            .ok_or_else(|| format!("no secret `{name}`"))?;
        let Source::Reference(reference) = entry.source() else {
            return Err(format!("`{name}` is not stored in Vault"));
        };
        if entry.agent != AgentPolicy::Read {
            return Err(format!("`{name}` does not allow reading its value; use run"));
        }
        let out = self.send(
            "daemon.use",
            json!({
                "project": root,
                "mode": "read",
                "entries": [{ "name": name, "ref": reference, "policy": entry.agent }],
            }),
        )?;
        Ok(json!({ "name": name, "value": out["values"][name] }))
    }
}

fn project() -> Result<(Option<Project>, String), String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let found = project::find(&cwd).map_err(|f| f.message())?;
    let root = project::root(found.as_ref(), &cwd);
    Ok((found, root))
}
