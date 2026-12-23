use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use vault_core::crypto::{KeyBundle, RootKey};

use vault_core::grants::grant::Grant;
use vault_core::model::{Clock, Effect, ItemId, State};
use vault_core::registry::{self, Caller, Env, OpError};
use vault_core::sync::receive::receive;
use vault_core::sync::record::{DeviceRecord, ItemRecord};
use vault_core::wire::{ErrorCode, Request, Response};
use zeroize::{Zeroize as _, Zeroizing};

mod agents;
mod approvals;
mod audit;
mod fill;
mod grant_cache;
mod grants;
mod login;
mod peer;
mod projects;
mod proxy;
mod rng;
mod sealed;
mod shortcuts;
mod ssh;

use rng::OsRng;

// 앱이 열려 있다고 알리지 않고 아무도 쓰지 않은 채 이만큼 지나면 다시 잠근다. 앱이 꺼졌을 때를 위한 것이다.
pub const IDLE_LOCK_MS: u64 = 10 * 60 * 1000;

#[derive(Debug)]
pub struct Daemon {
    state: State,
    clock: Clock,
    keys: Option<KeyBundle>,
    records: BTreeMap<ItemId, ItemRecord>,
    changed: BTreeSet<ItemId>,
    pending: BTreeSet<ItemId>,
    deleted: BTreeSet<ItemId>,
    changed_devices: BTreeSet<String>,
    removed_devices: BTreeSet<String>,
    unlock_requested: bool,
    unlock_declined_ms: Option<u64>,
    revision: u64,
    grants: Vec<Grant>,
    grants_file: Option<PathBuf>,
    grant_cache: grant_cache::GrantCache,
    approvals: Vec<approvals::Approval>,
    // 잠겨 있어도 아이폰·워치 답을 확인하도록 마지막으로 풀었을 때의 공개 키를 들고 있다. 비밀은 아니다.
    approvers: Vec<vault_core::sync::remote_approval::Approver>,
    audit: audit::Audit,
    last_used_ms: u64,
    idle_lock_ms: u64,
    idle_locked: bool,
    proxy: Option<proxy::Server>,
    // 사람이 "한동안 묻지 않기"로 허락한 SSH 키 항목과 그 끝 시각.
    ssh_allowed: BTreeMap<String, u64>,
    helper: Option<Value>,
    agents: agents::Agents,
    projects: projects::Projects,
    shortcuts: shortcuts::Shortcuts,
}

impl Daemon {
    pub fn new(device: impl Into<String>) -> Self {
        Self {
            state: State::default(),
            clock: Clock::new(device),
            keys: None,
            records: BTreeMap::new(),
            changed: BTreeSet::new(),
            pending: BTreeSet::new(),
            deleted: BTreeSet::new(),
            changed_devices: BTreeSet::new(),
            removed_devices: BTreeSet::new(),
            unlock_requested: false,
            unlock_declined_ms: None,
            revision: 0,
            grants: Vec::new(),
            grants_file: None,
            grant_cache: grant_cache::GrantCache::default(),
            approvals: Vec::new(),
            approvers: Vec::new(),
            audit: audit::Audit::default(),
            last_used_ms: 0,
            idle_lock_ms: IDLE_LOCK_MS,
            idle_locked: false,
            proxy: None,
            ssh_allowed: BTreeMap::new(),
            helper: None,
            agents: agents::Agents::default(),
            projects: projects::Projects::default(),
            shortcuts: shortcuts::Shortcuts::default(),
        }
    }

    #[must_use]
    pub fn idle_lock_after(mut self, ms: u64) -> Self {
        self.idle_lock_ms = ms;
        self
    }

    pub fn is_unlocked(&self) -> bool {
        self.keys.is_some()
    }

    // 잠그면 키와 평문을 버린다. 아직 앱이 가져가지 않은 변경은 봉인해서 들고 있다가 다음 `daemon.changes`로 넘긴다.
    pub fn lock(&mut self) {
        self.idle_locked = false;
        self.seal_changes();
        if let Some(proxy) = &self.proxy {
            proxy.clear();
        }
        self.ssh_allowed.clear();
        self.forget_approval_results();
        if self.keys.take().is_some() {
            self.revision += 1;
        }
        self.state = State::named(self.state.vault());
    }

    // SSH와 확장은 잠겨 있으면 스스로 되풀이해 부른다. 사람이 방금 취소했으면 Touch ID를 바로 다시 띄우지 않는다.
    pub(crate) fn want_unlock(&mut self, now_ms: u64) {
        if self
            .unlock_declined_ms
            .is_some_and(|at| now_ms.saturating_sub(at) < DECLINE_QUIET_MS)
        {
            return;
        }
        self.unlock_declined_ms = None;
        self.unlock_requested = true;
    }

    pub(crate) fn lock_if_idle(&mut self, now_ms: u64) {
        if self.is_unlocked() && now_ms.saturating_sub(self.last_used_ms) > self.idle_lock_ms {
            self.lock();
            self.idle_locked = true;
        }
    }

    pub fn handle(&mut self, request: Request, now_ms: u64, seed: [u8; 16]) -> Response {
        let detail = audit::describe(&request.op, &request.input);
        let op = request.op.clone();
        let agent = audit::agent(&request.caller);
        self.agents.note(&request.caller, &op, now_ms);
        self.projects.note(&request.input, now_ms);
        let response = self.dispatch(request, now_ms, seed);
        if let Some(mut detail) = detail {
            if let (Response::Ok(out), None) = (&response, detail.get("id"))
                && let Some(id) = out.get("id").filter(|v| v.is_string())
            {
                detail.insert("id".into(), id.clone());
            }
            if let Response::NeedsApproval { id: Some(id), .. } = &response {
                detail.insert("approval_id".into(), json!(id));
            }
            self.audit.record(audit::Entry {
                at_ms: now_ms,
                agent,
                op,
                outcome: audit::outcome(&response).to_owned(),
                detail,
            });
        }
        response
    }

    fn dispatch(&mut self, request: Request, now_ms: u64, seed: [u8; 16]) -> Response {
        if request.op == "daemon.dry-run" {
            return self.dry_run(request, now_ms, seed);
        }
        if let Some(control) = request.op.strip_prefix("daemon.") {
            return self.control(control, request.input, &request.caller, now_ms, seed);
        }
        let Some(spec) = registry::op(&request.op) else {
            return Response::Error {
                code: ErrorCode::UnknownOp,
                message: format!("no op `{}`", request.op),
            };
        };
        self.lock_if_idle(now_ms);
        if !self.is_unlocked() && !WHEN_LOCKED.contains(&request.op.as_str()) {
            return locked();
        }
        self.last_used_ms = now_ms;
        let env = Env {
            now_ms,
            device: self.clock.device().to_owned(),
            hlc: self.clock.tick(now_ms),
            seed,
            entropy: entropy(),
            caller: request.caller,
            approved: false,
        };
        match spec.run(&self.state, request.input.clone(), &env) {
            Err(OpError::NeedsApproval(_)) => {
                let message = format!("{} needs approval in Vault", request.op);
                self.ask_op(&request.op, request.input, env.caller, message, now_ms, seed)
            }
            Ok(outcome) => {
                for effect in &outcome.effects {
                    self.track(effect);
                    self.state.apply(effect);
                }
                Response::Ok(outcome.output)
            }
            Err(error) => Response::from_error(&error),
        }
    }

    // 쓰는 op를 실행만 해 보고 상태에는 반영하지 않는다. 바뀔 항목의 id와 제목만 돌려준다.
    fn dry_run(&mut self, request: Request, now_ms: u64, seed: [u8; 16]) -> Response {
        let op = request
            .input
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let input = request.input.get("input").cloned().unwrap_or(Value::Null);
        let Some(spec) = registry::op(&op) else {
            return error(ErrorCode::UnknownOp, &format!("no op `{op}`"));
        };
        if !self.is_unlocked() {
            return locked();
        }
        let env = Env {
            now_ms,
            device: self.clock.device().to_owned(),
            hlc: self.clock.tick(now_ms),
            seed,
            entropy: entropy(),
            caller: request.caller,
            approved: false,
        };
        match spec.run(&self.state, input, &env) {
            Ok(outcome) => {
                let changes: Vec<Value> = outcome
                    .effects
                    .iter()
                    .map(|effect| match effect {
                        Effect::PutItem(item) => json!({
                            "change": if self.state.record(&item.id).is_some() { "update" } else { "create" },
                            "id": item.id.0,
                            "title": item.title,
                        }),
                        Effect::DeleteItem { id, .. } => json!({ "change": "delete", "id": id.0 }),
                        Effect::PutDevice(device) => json!({
                            "change": if self.state.device(&device.id).is_some() { "update-device" } else { "add-device" },
                            "id": device.id,
                            "name": device.name,
                        }),
                        Effect::RemoveDevice { id } => json!({ "change": "remove-device", "id": id }),
                    })
                    .collect();
                Response::Ok(json!({ "dry_run": true, "op": op, "changes": changes }))
            }
            Err(OpError::NeedsApproval(_)) => {
                Response::Ok(json!({ "dry_run": true, "op": op, "needs_approval": true }))
            }
            Err(e) => Response::from_error(&e),
        }
    }

    fn control(&mut self, op: &str, input: Value, caller: &Caller, now_ms: u64, seed: [u8; 16]) -> Response {
        if let Some(response) = self.grant_control(op, &input, caller, now_ms, seed) {
            return response;
        }
        if let Some(response) = self.approval_control(op, &input, caller, now_ms, seed) {
            return response;
        }
        if op == "login" {
            return self.login(input, caller, now_ms, seed);
        }
        if let Some(response) = self.ssh_control(op, &input, caller, now_ms, seed) {
            return response;
        }
        if let Some(response) = self.fill_control(op, input.clone(), caller, now_ms, seed) {
            return response;
        }
        if matches!(caller, Caller::Agent { .. })
            && matches!(
                op,
                "unlock" | "unlock-declined" | "lock" | "changes" | "keep-open" | "refresh"
            )
        {
            return error(ErrorCode::Denied, "only the Vault app and people can do this");
        }
        match op {
            "age.identity" => self.age_identity(caller, now_ms, seed),
            "audit" => match caller {
                Caller::Human => match serde_json::from_value::<audit::Query>(input) {
                    Ok(query) => Response::Ok(json!({ "entries": self.audit.query(&query) })),
                    Err(e) => error(ErrorCode::Input, &e.to_string()),
                },
                Caller::Agent { .. } => error(
                    ErrorCode::Denied,
                    "only people and the Vault app read the audit log",
                ),
            },
            "helper.report" | "helper" | "shortcuts" | "shortcuts.set" => {
                self.helper_op(op, input, caller, now_ms)
            }
            // 가입 폼 비밀번호 제안. 금고 값과 무관해 잠겨 있어도 된다.
            "password" => suggest_passwords(&input),
            "projects" | "project.add" | "project.forget" if matches!(caller, Caller::Agent { .. }) => {
                error(ErrorCode::Denied, "only the Vault app and people manage projects")
            }
            "projects" => {
                let state = self.is_unlocked().then_some(&self.state);
                Response::Ok(
                    json!({ "locked": state.is_none(), "projects": self.projects.list(state, now_ms) }),
                )
            }
            "project.add" => match input.get("path").and_then(Value::as_str) {
                Some(path) => match self.projects.add(path, now_ms) {
                    Ok(()) => Response::Ok(json!({})),
                    Err(message) => error(ErrorCode::Input, message),
                },
                None => error(ErrorCode::Input, "give the project path"),
            },
            "project.forget" => {
                let path = input.get("path").and_then(Value::as_str).unwrap_or_default();
                Response::Ok(json!({ "removed": self.projects.forget(path) }))
            }
            "agents" => match caller {
                Caller::Human => Response::Ok(json!({ "agents": self.agents.list() })),
                Caller::Agent { .. } => error(ErrorCode::Denied, "only the Vault app lists agents"),
            },
            "status" => Response::Ok(self.status()),
            "lock" => {
                self.lock();
                Response::Ok(json!({ "locked": true }))
            }
            "unlock-declined" => {
                if std::mem::take(&mut self.unlock_requested) {
                    self.unlock_declined_ms = Some(now_ms);
                }
                Response::Ok(json!({}))
            }
            // 앱의 사본이 바뀌면 열린 데몬에 다시 넘긴다. 그사이 잠긴 데몬을 이걸로 열지는 않는다.
            "refresh" if !self.is_unlocked() => locked(),
            "refresh" => match self.unlock(input, now_ms) {
                Ok(items) => Response::Ok(json!({ "items": items })),
                Err(response) => response,
            },
            "keep-open" => {
                self.last_used_ms = now_ms;
                Response::Ok(json!({}))
            }
            "changes" => Response::Ok(self.changes()),
            "grant-key" => {
                let mut input = input;
                self.set_grant_key(&mut input, caller, now_ms)
            }
            "unlock" => match self.unlock(input, now_ms) {
                Ok(items) => Response::Ok(json!({ "locked": false, "items": items })),
                Err(response) => response,
            },
            _ => Response::Error {
                code: ErrorCode::UnknownOp,
                message: format!("no op `daemon.{op}`"),
            },
        }
    }

    fn status(&self) -> Value {
        json!({
            "locked": !self.is_unlocked(),
            "vault": self.state.vault(),
            "items": self.state.items().count(),
            "version": env!("CARGO_PKG_VERSION"),
            "idle_lock_seconds": self.idle_lock_ms / 1000,
            "idle_locked": self.idle_locked,
            "unlock_requested": self.unlock_requested,
            "unlock_declined": self.unlock_declined_ms.is_some(),
            "grant_key": self.grant_cache.has_key(),
            "revision": self.revision,
        })
    }

    fn helper_op(&mut self, op: &str, input: Value, caller: &Caller, now_ms: u64) -> Response {
        match op {
            "helper.report" | "helper" if matches!(caller, Caller::Agent { .. }) => error(
                ErrorCode::Denied,
                "only the Vault app and its helper read helper status",
            ),
            // 헬퍼의 권한 상태는 헬퍼 프로세스만 알 수 있다. 샌드박스 안의 맥 앱은 데몬을 거쳐 읽는다.
            "helper.report" => {
                let mut report = input;
                if let Some(object) = report.as_object_mut() {
                    object.insert("reported_ms".into(), json!(now_ms));
                }
                self.helper = Some(report);
                Response::Ok(json!({}))
            }
            "helper" => Response::Ok(self.helper.clone().unwrap_or_else(|| json!({ "running": false }))),
            "shortcuts" | "shortcuts.set" if matches!(caller, Caller::Agent { .. }) => error(
                ErrorCode::Denied,
                "only the Vault app and its helper change shortcuts",
            ),
            "shortcuts" => Response::Ok(self.shortcuts.get()),
            "shortcuts.set" => match self.shortcuts.set(&input) {
                Ok(()) => Response::Ok(self.shortcuts.get()),
                Err(message) => error(ErrorCode::Input, &message),
            },
            _ => error(ErrorCode::UnknownOp, op),
        }
    }

    // 잠금 해제는 맥 앱이 Touch ID를 확인한 뒤 루트 키, 봉인한 키 묶음, 로컬 사본의 레코드를 넘겨서 한다.
    // 데몬은 생체 인증을 직접 묻지 않는다.
    fn unlock(&mut self, mut input: Value, now_ms: u64) -> Result<usize, Response> {
        let keys = if let Some(copy) = take_bytes(&mut input, "device_copy") {
            // 맥 앱이 Secure Enclave 사본으로 열었으면 루트 키가 없다. 그때는 연 키 묶음을 그대로 넘긴다.
            KeyBundle::from_device_copy(&copy)
                .map_err(|_| error(ErrorCode::Input, "device_copy is not a key bundle"))?
        } else if let Some(root) = take_bytes(&mut input, "root_key") {
            let root = RootKey::from_slice(&root)
                .map_err(|_| error(ErrorCode::Input, "root_key must be 32 bytes"))?;
            let account = input
                .get("account")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let bundle = take_bytes(&mut input, "bundle")
                .ok_or_else(|| error(ErrorCode::Input, "bundle is required"))?;
            KeyBundle::open(&root, &account, &bundle)
                .map_err(|_| error(ErrorCode::Denied, "the key bundle did not open"))?
        } else {
            if self.is_unlocked() {
                return Ok(self.state.items().count());
            }
            // 앱이 `unlock_requested`를 보고 Touch ID를 띄운다.
            self.unlock_requested = true;
            self.unlock_declined_ms = None;
            return Err(locked());
        };
        let vault = input
            .get("vault")
            .and_then(Value::as_str)
            .map_or_else(|| self.state.vault().to_owned(), str::to_owned);
        // 이미 열려 있으면 아직 넘기지 않은 변경을 먼저 봉인해 아래에서 다시 합친다.
        self.seal_changes();
        let mut state = State::named(vault);
        for device in self.state.devices() {
            state.apply(&Effect::PutDevice(device.clone()));
        }
        let mut records = BTreeMap::new();
        let incoming = input
            .get_mut("records")
            .and_then(Value::as_array_mut)
            .map_or_default(std::mem::take);
        for mut record in incoming {
            let record = ItemRecord {
                id: ItemId(
                    record
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                ),
                schema: record
                    .get("schema")
                    .and_then(Value::as_u64)
                    .and_then(|s| u32::try_from(s).ok())
                    .unwrap_or(1),
                key: take_bytes(&mut record, "key").map_or_default(|k| k.to_vec()),
                content: take_bytes(&mut record, "content").map_or_default(|c| c.to_vec()),
            };
            if self.deleted.contains(&record.id) {
                continue;
            }
            if receive(&mut state, &keys, &record, Some(&mut self.clock))
                .map_err(|e| error(ErrorCode::Input, &e.to_string()))?
            {
                self.changed.insert(record.id.clone());
            }
            records.insert(record.id.clone(), record);
        }
        // 앱이 아직 가져가지 않은 지난 변경은 앱 사본보다 새로우므로 다시 합친다.
        for id in &self.pending {
            if let Some(record) = self.records.get(id) {
                receive(&mut state, &keys, record, Some(&mut self.clock))
                    .map_err(|e| error(ErrorCode::Input, &e.to_string()))?;
                records.insert(id.clone(), record.clone());
            }
        }
        let count = state.items().count();
        self.approvers = vault_core::sync::remote_approval::approvers(state.devices());
        self.state = state;
        self.records = records;
        self.keys = Some(keys);
        self.unlock_requested = false;
        self.unlock_declined_ms = None;
        self.idle_locked = false;
        self.revision += 1;
        self.last_used_ms = now_ms;
        self.refresh_grant_cache(now_ms);
        Ok(count)
    }

    fn track(&mut self, effect: &Effect) {
        self.revision += 1;
        match effect {
            Effect::PutItem(item) => {
                self.deleted.remove(&item.id);
                self.changed.insert(item.id.clone());
            }
            Effect::DeleteItem { id, .. } => {
                self.changed.remove(id);
                self.pending.remove(id);
                self.records.remove(id);
                self.deleted.insert(id.clone());
            }
            Effect::PutDevice(device) => {
                self.removed_devices.remove(&device.id);
                self.changed_devices.insert(device.id.clone());
            }
            Effect::RemoveDevice { id } => {
                self.changed_devices.remove(id);
                self.removed_devices.insert(id.clone());
            }
        }
    }

    fn seal_changes(&mut self) {
        let Some(keys) = &self.keys else { return };
        let vault = self.state.vault();
        let Some(key) = keys.vaults.get(vault) else { return };
        let mut sealed = BTreeSet::new();
        for id in &self.changed {
            let Some(item) = self.state.record(id) else {
                continue;
            };
            if let Ok(record) = ItemRecord::seal(vault, key, item, self.records.get(id), &mut OsRng) {
                self.records.insert(id.clone(), record);
                sealed.insert(id.clone());
            }
        }
        self.pending.extend(sealed);
        self.changed.retain(|id| !self.pending.contains(id));
    }

    // 맥 앱이 가져가 CloudKit에 올린다. 값은 봉인된 채로만 나간다.
    fn changes(&mut self) -> Value {
        self.seal_changes();
        let put: Vec<Value> = std::mem::take(&mut self.pending)
            .iter()
            .filter_map(|id| self.records.get(id))
            .map(|record| {
                json!({
                    "id": record.id.0,
                    "schema": record.schema,
                    "key": STANDARD.encode(&record.key),
                    "content": STANDARD.encode(&record.content),
                })
            })
            .collect();
        let devices = self.sealed_devices();
        let deleted: Vec<&str> = self.deleted.iter().map(|id| id.0.as_str()).collect();
        let removed: Vec<&str> = self.removed_devices.iter().map(String::as_str).collect();
        let out = json!({ "put": put, "deleted": deleted, "devices": devices, "removed_devices": removed });
        self.deleted.clear();
        self.removed_devices.clear();
        out
    }

    fn sealed_devices(&mut self) -> Vec<Value> {
        let changed = std::mem::take(&mut self.changed_devices);
        let Some(keys) = &self.keys else { return Vec::new() };
        let vault = self.state.vault();
        let Some(key) = keys.vaults.get(vault) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for id in changed {
            let Some(device) = self.state.device(&id) else {
                continue;
            };
            if let Ok(record) = DeviceRecord::seal(vault, key, device, &mut OsRng) {
                out.push(json!({
                    "id": record.id,
                    "layout": record.layout,
                    "sealed": STANDARD.encode(&record.sealed),
                }));
            }
        }
        out
    }

    pub fn serve(&mut self, socket: &Path) -> io::Result<()> {
        if let Some(dir) = socket.parent() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
            self.load_grants(dir.join("grants.json"))?;
            self.grant_cache.set_file(dir.join("grant-cache.bin"));
            self.audit.open(dir.join("audit.jsonl"))?;
            self.projects.open(dir.join("projects.json"))?;
            self.shortcuts.open(dir.join("shortcuts.json"))?;
        }
        match std::fs::remove_file(socket) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = UnixListener::bind(socket)?;
        std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
        for stream in listener.incoming() {
            let stream = stream?;
            if !peer::same_user(&stream).unwrap_or(false) {
                continue;
            }
            // 한 연결의 입출력 오류로 데몬이 멈추지 않게 세션 오류는 버린다.
            let _ = self.session(stream);
        }
        Ok(())
    }

    fn session(&mut self, stream: UnixStream) -> io::Result<()> {
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        while reader.read_line(&mut line)? > 0 {
            let response = match serde_json::from_str::<Request>(&line) {
                Ok(request) => self.handle(request, now_ms(), seed()?),
                Err(_) => error(ErrorCode::Input, "malformed request"),
            };
            line.zeroize();
            serde_json::to_writer(&mut writer, &response)?;
            writer.write_all(b"\n")?;
        }
        Ok(())
    }
}

const DECLINE_QUIET_MS: u64 = 30_000;

// 금고 값을 읽지 않는 op. 권한을 켜는 화면은 잠긴 채로도 열린다.
const WHEN_LOCKED: [&str; 1] = ["autofill.universal-permission"];

fn locked() -> Response {
    error(ErrorCode::Locked, "Vault is locked; unlock it in the app")
}

fn error(code: ErrorCode, message: &str) -> Response {
    Response::Error {
        code,
        message: message.to_owned(),
    }
}

fn take_bytes(value: &mut Value, key: &str) -> Option<Zeroizing<Vec<u8>>> {
    let Value::String(mut encoded) = value.get_mut(key).map(Value::take)? else {
        return None;
    };
    let decoded = STANDARD.decode(encoded.as_bytes()).ok().map(Zeroizing::new);
    encoded.zeroize();
    decoded
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

// 실패하면 0을 넘기고, 키를 만드는 동작은 0을 보고 거절한다.
pub(crate) fn suggest_passwords(input: &Value) -> Response {
    let text = |key: &str| {
        input
            .get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
    };
    let inputs = vault_autofill::password::PolicyInputs {
        passwordrules: text("rules"),
        host: text("host"),
        ..Default::default()
    };
    match vault_autofill::password::suggest(&inputs, &mut OsRng) {
        Ok(suggestions) => Response::Ok(json!({ "passwords": suggestions })),
        Err(_) => error(ErrorCode::Internal, "the random number source failed"),
    }
}

fn entropy() -> registry::Entropy {
    let mut bytes = Zeroizing::new([0u8; 32]);
    if getrandom::fill(bytes.as_mut()).is_err() {
        return registry::Entropy::default();
    }
    registry::Entropy::new(*bytes)
}

fn seed() -> io::Result<[u8; 16]> {
    let mut seed = [0; 16];
    getrandom::fill(&mut seed).map_err(io::Error::other)?;
    Ok(seed)
}

#[cfg(test)]
mod tests;
