use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use serde_json::{Value, json};
use vault_core::grants::grant::{self, Grant, Use};
use vault_core::model::Secret;
use vault_core::refs::read::locate;
use vault_core::registry::{Address, AgentPolicy, Caller};
use vault_core::wire::{ErrorCode, Response};

use crate::{Daemon, error, locked};

#[derive(serde::Deserialize)]
struct AddInput {
    project: String,
    agent: String,
    secrets: Vec<String>,
    modes: Vec<AgentPolicy>,
    #[serde(default)]
    commands: Vec<String>,
    #[serde(rename = "for")]
    duration: String,
}

#[derive(serde::Deserialize)]
struct Wanted {
    name: String,
    #[serde(rename = "ref")]
    reference: String,
    policy: AgentPolicy,
}

#[derive(serde::Deserialize)]
struct UseInput {
    project: String,
    #[serde(default)]
    command: Option<String>,
    mode: AgentPolicy,
    entries: Vec<Wanted>,
}

fn needs_approval(op: &str, message: String) -> Response {
    Response::NeedsApproval {
        op: format!("daemon.{op}"),
        message,
    }
}

fn parse<T: serde::de::DeserializeOwned>(input: &Value) -> Result<T, Response> {
    serde_json::from_value(input.clone()).map_err(|e| error(ErrorCode::Input, &e.to_string()))
}

impl Daemon {
    pub(crate) fn load_grants(&mut self, file: PathBuf) -> io::Result<()> {
        match std::fs::read(&file) {
            Ok(bytes) => self.grants = serde_json::from_slice(&bytes).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        self.grants_file = Some(file);
        Ok(())
    }

    fn save_grants(&self) -> io::Result<()> {
        let Some(file) = &self.grants_file else {
            return Ok(());
        };
        let tmp = file.with_extension("json.tmp");
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        serde_json::to_writer_pretty(&mut out, &self.grants)?;
        std::fs::rename(tmp, file)
    }

    pub(crate) fn grant_control(
        &mut self,
        op: &str,
        input: &Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Option<Response> {
        let response = match op {
            "grant.add" => self.add_grant(input, caller, now_ms, seed),
            "grant.list" => Ok(json!({
                "grants": self.grants.iter().filter(|g| g.is_active(now_ms)).collect::<Vec<_>>(),
            })),
            "grant.revoke" => self.revoke_grant(input),
            "use" => self.use_secrets(input, caller, now_ms),
            "request" => Ok(self.request(input, caller, now_ms)),
            "requests" => match caller {
                Caller::Human => Ok(json!({ "requests": self.requests })),
                Caller::Agent { .. } => Err(error(ErrorCode::Denied, "only the Vault app can read requests")),
            },
            _ => return None,
        };
        Some(match response {
            Ok(value) => Response::Ok(value),
            Err(response) => response,
        })
    }

    // grant를 만드는 것은 사람만 한다. 에이전트가 스스로 권한을 늘리지 못하게 승인으로 돌린다.
    fn add_grant(
        &mut self,
        input: &Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Result<Value, Response> {
        if let Caller::Agent { .. } = caller {
            return Err(needs_approval("grant.add", "approve the grant in Vault".into()));
        }
        let input: AddInput = parse(input)?;
        let expires = grant::parse_duration(&input.duration)
            .ok_or_else(|| error(ErrorCode::Input, "--for takes 30d, 12h, 2w or until-revoked"))?
            .map(|ms| now_ms.saturating_add(ms));
        if input.secrets.is_empty() || input.modes.is_empty() || input.modes.contains(&AgentPolicy::Deny) {
            return Err(error(
                ErrorCode::Input,
                "a grant needs secrets and modes other than deny",
            ));
        }
        let grant = Grant {
            id: seed.iter().take(6).fold(String::new(), |mut id, b| {
                use std::fmt::Write as _;
                let _ = write!(id, "{b:02x}");
                id
            }),
            project: input.project,
            agent: input.agent,
            secrets: input.secrets,
            modes: input.modes,
            commands: input.commands,
            created_ms: now_ms,
            expires_ms: expires,
        };
        self.grants.retain(|g| g.is_active(now_ms));
        self.grants.push(grant.clone());
        self.save_grants()
            .map_err(|e| error(ErrorCode::Internal, &e.to_string()))?;
        Ok(json!(grant))
    }

    fn revoke_grant(&mut self, input: &Value) -> Result<Value, Response> {
        let id = input.get("id").and_then(Value::as_str).unwrap_or_default();
        let before = self.grants.len();
        self.grants.retain(|g| g.id != id);
        if self.grants.len() == before {
            return Err(error(ErrorCode::NotFound, &format!("no grant `{id}`")));
        }
        self.save_grants()
            .map_err(|e| error(ErrorCode::Internal, &e.to_string()))?;
        Ok(json!({ "revoked": id }))
    }

    // `vault run`(exec)과 `get_secret`(read)이 값을 받는 길. 사람은 그대로, 에이전트는 grant 안에서만 받는다.
    fn use_secrets(&mut self, input: &Value, caller: &Caller, now_ms: u64) -> Result<Value, Response> {
        let input: UseInput = parse(input)?;
        if let Caller::Agent { name } = caller {
            let outside: Vec<&str> = input
                .entries
                .iter()
                .filter(|e| {
                    !grant::allowed(
                        &self.grants,
                        &Use {
                            project: &input.project,
                            agent: name,
                            secret: &e.name,
                            policy: e.policy,
                            mode: input.mode,
                            command: input.command.as_deref(),
                        },
                        now_ms,
                    )
                })
                .map(|e| e.name.as_str())
                .collect();
            if !outside.is_empty() {
                let names = outside.join(", ");
                self.requests.push(json!({
                    "kind": "access",
                    "agent": name,
                    "project": input.project,
                    "secrets": outside,
                    "mode": input.mode,
                    "command": input.command,
                    "at_ms": now_ms,
                }));
                return Err(needs_approval(
                    "use",
                    format!(
                        "{names} is outside this agent's grant; approve it in Vault or run vault grant add"
                    ),
                ));
            }
        }
        if self.is_unlocked() && now_ms.saturating_sub(self.last_used_ms) > self.idle_lock_ms {
            self.lock();
        }
        if !self.is_unlocked() {
            return Err(locked());
        }
        self.last_used_ms = now_ms;
        let mut values = serde_json::Map::new();
        for entry in &input.entries {
            let value = self.lookup(&entry.reference)?;
            values.insert(entry.name.clone(), json!(value.expose()));
        }
        Ok(json!({ "values": values }))
    }

    fn lookup(&self, reference: &str) -> Result<Secret, Response> {
        let address = Address::parse(reference).map_err(|e| error(ErrorCode::Input, &e.to_string()))?;
        let (item, field) = locate(&self.state, &address).map_err(|e| Response::from_error(&e))?;
        item.fields
            .get(&field)
            .map(|f| f.value.clone())
            .ok_or_else(|| error(ErrorCode::NotFound, &format!("{reference} has no value")))
    }

    // 없는 시크릿이나 grant 밖 접근을 앱에 묻는다. 에이전트는 값이 아니라 요청이 남았다는 사실만 받는다.
    fn request(&mut self, input: &Value, caller: &Caller, now_ms: u64) -> Value {
        let mut request = input.clone();
        if let Value::Object(map) = &mut request {
            map.insert("at_ms".into(), json!(now_ms));
            map.insert(
                "agent".into(),
                match caller {
                    Caller::Agent { name } => json!(name),
                    Caller::Human => Value::Null,
                },
            );
        }
        self.requests.push(request);
        json!({ "requested": true, "pending": self.requests.len() })
    }
}
