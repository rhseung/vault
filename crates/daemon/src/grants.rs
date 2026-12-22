use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use serde_json::{Value, json};
use vault_core::crypto::SymmetricKey;
use vault_core::grants::grant::{self, Grant, Use};
use vault_core::model::Secret;
use vault_core::proxy::fake::fake;
use vault_core::proxy::rules::Proxy;
use vault_core::refs::read::value;
use vault_core::registry::{Address, AgentPolicy, Caller};
use vault_core::wire::{ErrorCode, Response};
use zeroize::Zeroizing;

use crate::approvals::{Pending, hex_id};
use crate::grant_cache::Slot;
use crate::proxy::{self, Session};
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
    #[serde(rename = "ref", default)]
    reference: Option<String>,
    #[serde(default)]
    sealed: Option<String>,
    policy: AgentPolicy,
    // provider·lease 값은 CLI가 직접 가져온다. 데몬은 grant만 확인하고 값을 돌려주지 않는다.
    #[serde(default)]
    external: bool,
    // provider·lease 설정에 쓰는 참조는 그것을 쓰는 변수의 grant로 판단한다.
    #[serde(rename = "for", default)]
    owner: Option<String>,
}

impl Wanted {
    fn granted_as(&self) -> &str {
        self.owner
            .as_deref()
            .filter(|o| !o.is_empty())
            .unwrap_or(&self.name)
    }
}

#[derive(serde::Deserialize)]
struct ProxyInput {
    project: String,
    #[serde(default)]
    command: Option<String>,
    entries: Vec<Wanted>,
    proxy: Proxy,
}

#[derive(Clone, Copy)]
struct Access<'a> {
    op: &'a str,
    project: &'a str,
    command: Option<&'a str>,
    mode: AgentPolicy,
    entries: &'a [Wanted],
}

#[derive(serde::Deserialize)]
struct UseInput {
    project: String,
    #[serde(default)]
    command: Option<String>,
    mode: AgentPolicy,
    entries: Vec<Wanted>,
}

const REF_PREFIX: &str = "ref:";

// 같은 이름이라도 참조나 봉인 값이 바뀌면 다른 칸으로 친다. 옛 값을 새 참조의 값으로 내주지 않기 위해서다.
fn slot(project: &str, entry: &Wanted) -> Option<Slot> {
    let source = match (&entry.reference, &entry.sealed) {
        (Some(reference), _) => format!("{REF_PREFIX}{reference}"),
        (None, Some(armored)) => format!("sealed:{armored}"),
        (None, None) => return None,
    };
    Some(Slot {
        project: project.to_owned(),
        name: entry.name.clone(),
        source,
    })
}

fn needs_approval(op: &str, message: String, id: String) -> Response {
    Response::NeedsApproval {
        op: format!("daemon.{op}"),
        message,
        id: Some(id),
    }
}

fn object(value: &Value) -> serde_json::Map<String, Value> {
    match value {
        Value::Object(map) => map.clone(),
        _ => serde_json::Map::new(),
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

    pub(crate) fn save_grants(&self) -> io::Result<()> {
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
        let kept: Vec<&Grant> = self.grants.iter().filter(|g| !g.once).collect();
        serde_json::to_writer_pretty(&mut out, &kept)?;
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
            "grant.revoke" => self.revoke_grant(input, now_ms),
            "use" => self.use_secrets(input, caller, now_ms, seed),
            "proxy.start" => self.start_proxy(input, caller, now_ms, seed),
            "proxy.stop" => Ok(self.stop_proxy(input)),
            "request" => Ok(self.request(input, caller, now_ms, seed)),
            _ => return None,
        };
        Some(match response {
            Ok(value) => Response::Ok(value),
            Err(response) => response,
        })
    }

    // grant를 만드는 것은 사람만 한다. 에이전트가 스스로 권한을 늘리지 못하게 승인으로 돌린다.
    pub(crate) fn add_grant(
        &mut self,
        input: &Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Result<Value, Response> {
        let parsed: AddInput = parse(input)?;
        if let Caller::Agent { .. } = caller {
            let id = self.ask(caller, Pending::Grant(input.clone()), object(input), now_ms, seed);
            return Err(needs_approval(
                "grant.add",
                "approve the grant in Vault".into(),
                id,
            ));
        }
        let input = parsed;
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
            id: hex_id(seed),
            project: input.project,
            agent: input.agent,
            secrets: input.secrets,
            modes: input.modes,
            commands: input.commands,
            created_ms: now_ms,
            expires_ms: expires,
            once: false,
        };
        self.grants.retain(|g| g.is_active(now_ms));
        self.grants.push(grant.clone());
        self.save_grants()
            .map_err(|e| error(ErrorCode::Internal, &e.to_string()))?;
        Ok(json!(grant))
    }

    fn revoke_grant(&mut self, input: &Value, now_ms: u64) -> Result<Value, Response> {
        let id = input.get("id").and_then(Value::as_str).unwrap_or_default();
        let before = self.grants.len();
        self.grants.retain(|g| g.id != id);
        if self.grants.len() == before {
            return Err(error(ErrorCode::NotFound, &format!("no grant `{id}`")));
        }
        self.save_grants()
            .map_err(|e| error(ErrorCode::Internal, &e.to_string()))?;
        self.grant_cache
            .prune(&self.grants, now_ms)
            .map_err(|e| error(ErrorCode::Internal, &e.to_string()))?;
        self.prune_proxy(now_ms);
        Ok(json!({ "revoked": id }))
    }

    // `vault run`(exec)과 `get_secret`(read)이 값을 받는 길. 사람은 그대로, 에이전트는 grant 안에서만 받는다.
    fn use_secrets(
        &mut self,
        input: &Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Result<Value, Response> {
        let input: UseInput = parse(input)?;
        if input.mode == AgentPolicy::Proxy {
            return Err(error(
                ErrorCode::Denied,
                "proxy secrets stay inside vaultd; use `vault proxy run`",
            ));
        }
        let access = Access {
            op: "use",
            project: &input.project,
            command: input.command.as_deref(),
            mode: input.mode,
            entries: &input.entries,
        };
        self.check_grant(&access, caller, now_ms, seed)?;
        self.resolve_values(&input.entries, Self::scope(caller, &input.project), now_ms)
            .map(|values| {
                let values: serde_json::Map<String, Value> = values
                    .iter()
                    .map(|(name, value)| (name.clone(), json!(value.expose())))
                    .collect();
                if let Caller::Agent { name } = caller {
                    self.grants
                        .retain(|g| !(g.once && &g.agent == name && g.project == input.project));
                }
                json!({ "values": values })
            })
    }

    fn check_grant(
        &mut self,
        access: &Access<'_>,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Result<(), Response> {
        let Access {
            op,
            project,
            command,
            mode,
            entries,
        } = *access;
        if let Caller::Agent { name } = caller {
            let outside: Vec<&str> = entries
                .iter()
                .filter(|e| {
                    !grant::allowed(
                        &self.grants,
                        &Use {
                            project,
                            agent: name,
                            secret: e.granted_as(),
                            policy: e.policy,
                            mode,
                            command,
                        },
                        now_ms,
                    )
                })
                .map(Wanted::granted_as)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            if !outside.is_empty() {
                let names = outside.join(", ");
                let secrets: Vec<String> = outside.iter().map(|s| (*s).to_owned()).collect();
                let summary = object(&json!({
                    "project": project,
                    "secrets": secrets,
                    "mode": mode,
                    "command": command,
                }));
                let pending = Pending::Access {
                    project: project.to_owned(),
                    secrets,
                    mode,
                    command: command.map(str::to_owned),
                };
                let id = self.ask(caller, pending, summary, now_ms, seed);
                return Err(needs_approval(
                    op,
                    format!(
                        "{names} is outside this agent's grant; approve it in Vault, then wait with `vault approval wait {id}`"
                    ),
                    id,
                ));
            }
        }
        Ok(())
    }

    // 에이전트는 check_grant를 지난 뒤에만 여기 온다. 그래서 에이전트가 받은 값은 모두 grant 안의 값이라 캐시해도 된다.
    fn scope<'a>(caller: &Caller, project: &'a str) -> Option<&'a str> {
        matches!(caller, Caller::Agent { .. }).then_some(project)
    }

    fn resolve_values(
        &mut self,
        entries: &[Wanted],
        cached_for: Option<&str>,
        now_ms: u64,
    ) -> Result<Vec<(String, Secret)>, Response> {
        if self.is_unlocked() && now_ms.saturating_sub(self.last_used_ms) > self.idle_lock_ms {
            self.lock();
        }
        let wanted: Vec<&Wanted> = entries.iter().filter(|e| !e.external).collect();
        if !self.is_unlocked() {
            return cached_for
                .and_then(|project| self.cached(project, &wanted))
                .ok_or_else(locked);
        }
        self.last_used_ms = now_ms;
        let mut values = Vec::new();
        for entry in &wanted {
            let value = match (&entry.reference, &entry.sealed) {
                (Some(reference), _) => self.lookup(reference)?,
                (None, Some(armored)) => self.open_sealed(&entry.name, armored)?,
                (None, None) => {
                    return Err(error(
                        ErrorCode::Input,
                        &format!("`{}` has no ref or sealed value", entry.name),
                    ));
                }
            };
            values.push((entry.name.clone(), value));
        }
        if let Some(project) = cached_for {
            let slots = wanted
                .iter()
                .zip(&values)
                .filter_map(|(entry, (_, value))| Some((slot(project, entry)?, Secret::new(value.expose()))));
            self.grant_cache
                .put(slots)
                .map_err(|e| error(ErrorCode::Internal, &e.to_string()))?;
        }
        Ok(values)
    }

    fn cached(&self, project: &str, wanted: &[&Wanted]) -> Option<Vec<(String, Secret)>> {
        wanted
            .iter()
            .map(|entry| {
                let value = self.grant_cache.get(&slot(project, entry)?)?;
                Some((entry.name.clone(), Secret::new(value.expose())))
            })
            .collect()
    }

    // 잠금을 풀 때마다 캐시한 참조를 지금 값으로 다시 읽는다. 항목이 바뀌었거나 사라진 것을 따라간다.
    pub(crate) fn refresh_grant_cache(&mut self, now_ms: u64) {
        if !self.grant_cache.has_key() {
            return;
        }
        let _ = self.grant_cache.prune(&self.grants, now_ms);
        let mut fresh = Vec::new();
        for slot in self.grant_cache.slots() {
            let Some(reference) = slot.source.strip_prefix(REF_PREFIX) else {
                continue;
            };
            match self.lookup(reference) {
                Ok(value) => fresh.push((slot, value)),
                Err(_) => {
                    let _ = self.grant_cache.remove(&slot);
                }
            }
        }
        let _ = self.grant_cache.put(fresh);
    }

    pub(crate) fn set_grant_key(&mut self, input: &mut Value, caller: &Caller, now_ms: u64) -> Response {
        if matches!(caller, Caller::Agent { .. }) {
            return error(ErrorCode::Denied, "only the Vault app hands over the grant key");
        }
        let Some(key) = crate::take_bytes(input, "key").and_then(|k| SymmetricKey::from_slice(&k).ok())
        else {
            return error(ErrorCode::Input, "key must be 32 bytes");
        };
        self.grant_cache.set_key(key);
        let _ = self.grant_cache.prune(&self.grants, now_ms);
        if self.is_unlocked() {
            self.refresh_grant_cache(now_ms);
        }
        Response::Ok(json!({ "grant_key": true }))
    }

    fn lookup(&self, reference: &str) -> Result<Secret, Response> {
        let address = Address::parse(reference).map_err(|e| error(ErrorCode::Input, &e.to_string()))?;
        value(&self.state, &address).map_err(|e| Response::from_error(&e))
    }

    // 없는 시크릿이나 grant 밖 접근을 앱에 묻는다. 에이전트는 값이 아니라 요청이 남았다는 사실만 받는다.
    fn request(&mut self, input: &Value, caller: &Caller, now_ms: u64, seed: [u8; 16]) -> Value {
        let summary = object(input);
        let pending = if input.get("kind").and_then(Value::as_str) == Some("access") {
            Pending::Access {
                project: input
                    .get("project")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                secrets: input
                    .get("secrets")
                    .and_then(Value::as_array)
                    .map_or_default(|s| s.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
                mode: input
                    .get("mode")
                    .cloned()
                    .and_then(|m| serde_json::from_value(m).ok())
                    .unwrap_or(AgentPolicy::Exec),
                command: None,
            }
        } else {
            Pending::Secret
        };
        let id = self.ask(caller, pending, summary, now_ms, seed);
        json!({ "requested": true, "id": id })
    }

    // 진짜 값은 데몬 안의 프록시에만 넣고, 부른 쪽에는 가짜 값과 프록시 주소만 준다.
    fn start_proxy(
        &mut self,
        input: &Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Result<Value, Response> {
        let input: ProxyInput = parse(input)?;
        let wanted: Vec<&str> = input.proxy.secrets().collect();
        let entries: Vec<Wanted> = input
            .entries
            .into_iter()
            .filter(|e| wanted.contains(&e.name.as_str()))
            .collect();
        if let Some(missing) = wanted.iter().find(|w| !entries.iter().any(|e| e.name == **w)) {
            return Err(error(
                ErrorCode::Input,
                &format!("proxy rule secret `{missing}` has no entry"),
            ));
        }
        let access = Access {
            op: "proxy.start",
            project: &input.project,
            command: input.command.as_deref(),
            mode: AgentPolicy::Proxy,
            entries: &entries,
        };
        self.check_grant(&access, caller, now_ms, seed)?;
        let values = self.resolve_values(&entries, Self::scope(caller, &input.project), now_ms)?;
        let mut secrets = Vec::new();
        for (name, value) in values {
            let real = Zeroizing::new(value.expose().to_owned());
            let fake = loop {
                let mut random = Zeroizing::new(vec![0u8; real.len().max(1)]);
                getrandom::fill(&mut random).map_err(|e| error(ErrorCode::Internal, &e.to_string()))?;
                let fake = fake(&real, &random);
                if fake != *real {
                    break fake;
                }
            };
            let policy = entries
                .iter()
                .find(|e| e.name == name)
                .map_or(AgentPolicy::Proxy, |e| e.policy);
            secrets.push(proxy::Secret {
                name,
                policy,
                fake,
                real,
            });
        }
        if self.proxy.is_none() {
            let server = proxy::Server::start(proxy::Options::default())
                .map_err(|e| error(ErrorCode::Internal, &format!("proxy did not start: {e}")))?;
            self.proxy = Some(server);
        }
        let Some(server) = &self.proxy else {
            return Err(error(ErrorCode::Internal, "proxy did not start"));
        };
        let mut token_bytes = [0u8; 24];
        getrandom::fill(&mut token_bytes).map_err(|e| error(ErrorCode::Internal, &e.to_string()))?;
        let token = token_bytes.iter().fold(String::new(), |mut out, b| {
            use std::fmt::Write as _;
            let _ = write!(out, "{b:02x}");
            out
        });
        let fakes: serde_json::Map<String, Value> =
            secrets.iter().map(|s| (s.name.clone(), json!(s.fake))).collect();
        server.add(
            token.clone(),
            Session {
                agent: match caller {
                    Caller::Agent { name } => Some(name.clone()),
                    Caller::Human => None,
                },
                project: input.project,
                command: input.command,
                proxy: input.proxy,
                secrets,
            },
        );
        Ok(json!({ "port": server.port, "token": token, "ca": server.ca_pem, "fakes": fakes }))
    }

    fn stop_proxy(&mut self, input: &Value) -> Value {
        let token = input.get("token").and_then(Value::as_str).unwrap_or_default();
        let stopped = self.proxy.as_ref().is_some_and(|p| p.remove(token));
        json!({ "stopped": stopped })
    }

    // grant를 거두면 그 grant로 연 프록시 세션도 바로 닫는다.
    pub(crate) fn prune_proxy(&self, now_ms: u64) {
        let Some(server) = &self.proxy else { return };
        server.retain(|session| {
            let Some(agent) = &session.agent else { return true };
            session.secrets.iter().all(|s| {
                grant::allowed(
                    &self.grants,
                    &Use {
                        project: &session.project,
                        agent,
                        secret: &s.name,
                        policy: s.policy,
                        mode: AgentPolicy::Proxy,
                        command: session.command.as_deref(),
                    },
                    now_ms,
                )
            })
        });
    }
}
