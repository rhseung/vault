use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use vault_core::grants::grant::{self, Grant};
use vault_core::registry::{self, AgentPolicy, Caller, Env};
use vault_core::sync::remote_approval::{self, ApprovalRecord, RemoteAnswer};
use vault_core::wire::{ErrorCode, Response};

use crate::{Daemon, error, locked};

// 끝난 요청과 답 없는 요청을 이만큼 지나면 버린다.
const KEEP_MS: u64 = 60 * 60 * 1000;
const MAX_APPROVALS: usize = 100;
const ONCE_MS: u64 = 10 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Pending,
    Approved,
    Denied,
    Expired,
}

#[derive(Debug)]
pub(crate) enum Pending {
    // 승인되면 데몬이 이 입력으로 op를 다시 실행한다. 입력에 값이 있을 수 있어 목록에는 내보내지 않는다.
    Op {
        op: String,
        input: Value,
        caller: Caller,
    },
    Grant(Value),
    Access {
        project: String,
        secrets: Vec<String>,
        mode: AgentPolicy,
        command: Option<String>,
    },
    Secret,
    // 승인 결과에 로그인 값이 들어간다. 요청 id만 아는 에이전트가 값을 가져가지 못하게,
    // 결과는 vault login이 만든 claim을 대야 한 번만 내준다.
    Login {
        input: Value,
        caller: Caller,
        claim: String,
    },
    // 카드, 신분 정보, 다시 확인할 칸을 페이지에 넣는 것. 결과에 값이 들어가므로 사람 호출자만 읽는다.
    Fill {
        input: Value,
    },
    // SSH 서명은 매번 사람이 확인한다. 서명할 데이터는 세션 해시라 비밀이 아니다.
    Sign {
        item: String,
        data: Vec<u8>,
        flags: u32,
    },
}

#[derive(Debug)]
pub(crate) struct Approval {
    id: String,
    agent: Option<String>,
    status: Status,
    at_ms: u64,
    decided_ms: Option<u64>,
    summary: Map<String, Value>,
    pending: Pending,
    // 승인 처리 때 pending은 비워지므로 결과를 받을 열쇠는 따로 둔다.
    claim: Option<String>,
    // 채울 값(카드 번호 등)과 승인받아 실행한 op의 결과(읽은 값)는 한 번 읽으면 지운다.
    once: bool,
    result: Option<Value>,
}

impl Approval {
    fn kind(&self) -> &'static str {
        match self.pending {
            Pending::Op { .. } | Pending::Login { .. } => "op",
            Pending::Fill { .. } => "fill",
            Pending::Grant(_) => "grant",
            Pending::Access { .. } => "access",
            Pending::Secret => "secret",
            Pending::Sign { .. } => "ssh-sign",
        }
    }

    fn listed(&self) -> Value {
        let mut out = self.summary.clone();
        out.insert("id".into(), json!(self.id));
        out.insert("kind".into(), json!(self.kind()));
        out.insert("agent".into(), json!(self.agent));
        out.insert("status".into(), json!(self.status));
        out.insert("at_ms".into(), json!(self.at_ms));
        Value::Object(out)
    }
}

#[derive(Deserialize)]
struct Decision {
    id: String,
    approve: bool,
    #[serde(default)]
    scope: Scope,
    #[serde(default, rename = "for")]
    duration: Option<String>,
}

#[derive(Deserialize, Default, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum Scope {
    #[default]
    Once,
    Grant,
}

pub(crate) fn hex_id(seed: [u8; 16]) -> String {
    seed.iter().take(6).fold(String::new(), |mut id, b| {
        use std::fmt::Write as _;
        let _ = write!(id, "{b:02x}");
        id
    })
}

fn agent_name(caller: &Caller) -> Option<String> {
    match caller {
        Caller::Agent { name } => Some(name.clone()),
        Caller::Human => None,
    }
}

// 승인 창에 보일 것만 남긴다. 필드 값은 빼고 이름만.
pub(crate) fn op_summary(op: &str, input: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("op".into(), json!(op));
    for key in ["id", "item", "ref", "type", "title", "section", "field"] {
        if let Some(Value::String(v)) = input.get(key) {
            out.insert(key.into(), json!(v));
        }
    }
    if let Some(host) = input
        .get("url")
        .and_then(Value::as_str)
        .and_then(|u| u.split_once("://").map(|(_, rest)| rest))
        .and_then(|rest| rest.split(['/', '?', '#', ':']).next())
        .filter(|h| !h.is_empty())
    {
        out.insert("site".into(), json!(host));
    }
    if let Some(Value::Object(fields)) = input.get("fields") {
        out.insert("fields".into(), json!(fields.keys().collect::<Vec<_>>()));
    }
    out
}

impl Daemon {
    pub(crate) fn ask(
        &mut self,
        caller: &Caller,
        pending: Pending,
        summary: Map<String, Value>,
        now_ms: u64,
        seed: [u8; 16],
    ) -> String {
        self.prune_approvals(now_ms);
        let id = hex_id(seed);
        let claim = match &pending {
            Pending::Login { claim, .. } => Some(claim.clone()),
            _ => None,
        };
        let once = matches!(pending, Pending::Fill { .. } | Pending::Op { .. });
        self.approvals.push(Approval {
            id: id.clone(),
            agent: agent_name(caller),
            status: Status::Pending,
            at_ms: now_ms,
            decided_ms: None,
            summary,
            pending,
            claim,
            once,
            result: None,
        });
        id
    }

    pub(crate) fn ask_op(
        &mut self,
        op: &str,
        input: Value,
        caller: Caller,
        message: String,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Response {
        let summary = op_summary(op, &input);
        let id = self.ask(
            &caller.clone(),
            Pending::Op {
                op: op.to_owned(),
                input,
                caller,
            },
            summary,
            now_ms,
            seed,
        );
        Response::NeedsApproval {
            op: op.to_owned(),
            message,
            id: Some(id),
        }
    }

    fn prune_approvals(&mut self, now_ms: u64) {
        for approval in &mut self.approvals {
            if approval.status == Status::Pending && now_ms.saturating_sub(approval.at_ms) > KEEP_MS {
                approval.status = Status::Expired;
                approval.decided_ms = Some(now_ms);
                approval.pending = Pending::Secret;
            }
        }
        self.approvals
            .retain(|a| a.decided_ms.is_none_or(|at| now_ms.saturating_sub(at) <= KEEP_MS));
        let extra = self.approvals.len().saturating_sub(MAX_APPROVALS - 1);
        self.approvals.drain(..extra);
    }

    pub(crate) fn approval_control(
        &mut self,
        op: &str,
        input: &Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Option<Response> {
        let response = match op {
            "requests" => match caller {
                Caller::Human => {
                    self.prune_approvals(now_ms);
                    Ok(json!({
                        "requests": self.approvals.iter().filter(|a| a.status == Status::Pending).map(Approval::listed).collect::<Vec<_>>(),
                    }))
                }
                Caller::Agent { .. } => Err(error(ErrorCode::Denied, "only the Vault app can read requests")),
            },
            "approval" => self.approval(input, caller, now_ms),
            "remote-records" => match caller {
                Caller::Human => Ok(self.remote_records(now_ms)),
                Caller::Agent { .. } => Err(error(ErrorCode::Denied, "only the Vault app can read requests")),
            },
            "decide-remote" => match caller {
                Caller::Human => self.decide_remote(input, now_ms, seed),
                Caller::Agent { .. } => Err(error(ErrorCode::Denied, "only the Vault app can relay answers")),
            },
            "decide" => match caller {
                Caller::Human => self.decide(input, now_ms, seed),
                Caller::Agent { .. } => {
                    Err(error(ErrorCode::Denied, "only the Vault app can answer requests"))
                }
            },
            _ => return None,
        };
        Some(response.map_or_else(|r| r, Response::Ok))
    }

    // 맥 앱이 CloudKit Approval 레코드로 올린다. 요약에는 값이 없다(op_summary).
    fn remote_records(&mut self, now_ms: u64) -> Value {
        self.prune_approvals(now_ms);
        let mac = self.clock.device().to_owned();
        let records: Vec<ApprovalRecord> = self
            .approvals
            .iter()
            .filter(|a| a.status == Status::Pending)
            .map(|a| ApprovalRecord {
                id: a.id.clone(),
                kind: a.kind().to_owned(),
                agent: a.agent.clone(),
                summary: a.summary.clone(),
                at_ms: a.at_ms,
                mac: mac.clone(),
            })
            .collect();
        json!({ "records": records })
    }

    // 맥 앱이 CloudKit에서 받은 아이폰·워치 답을 넘긴다. 앱은 믿지 않고 기기 서명을 여기서 확인한다.
    fn decide_remote(&mut self, input: &Value, now_ms: u64, seed: [u8; 16]) -> Result<Value, Response> {
        let answer: RemoteAnswer = input
            .get("answer")
            .cloned()
            .and_then(|a| serde_json::from_value(a).ok())
            .ok_or_else(|| error(ErrorCode::Input, "answer is missing or malformed"))?;
        if self.is_unlocked() {
            self.approvers = remote_approval::approvers(self.state.devices());
        }
        let approver = answer
            .verify(&self.approvers, now_ms)
            .map_err(|e| error(ErrorCode::Denied, &e.to_string()))?
            .name
            .clone();
        let decision = json!({
            "id": answer.id,
            "approve": answer.approve,
            "scope": answer.scope,
            "for": answer.duration,
        });
        let mut out = self.decide(&decision, now_ms, seed)?;
        if let Value::Object(map) = &mut out {
            map.insert("approved_by".into(), json!(approver));
        }
        Ok(out)
    }

    // 잠그면 승인 뒤 남은 결과(채울 값, 로그인 결과)도 지운다.
    pub(crate) fn forget_approval_results(&mut self) {
        for approval in &mut self.approvals {
            approval.result = None;
        }
    }

    fn approval(&mut self, input: &Value, caller: &Caller, now_ms: u64) -> Result<Value, Response> {
        self.prune_approvals(now_ms);
        let id = input.get("id").and_then(Value::as_str).unwrap_or_default();
        let agent = agent_name(caller);
        let approval = self
            .approvals
            .iter_mut()
            .find(|a| a.id == id && (agent.is_none() || a.agent == agent))
            .ok_or_else(|| error(ErrorCode::NotFound, &format!("no request `{id}`")))?;
        let mut out = json!({ "id": approval.id, "kind": approval.kind(), "status": approval.status });
        let result = match &approval.claim {
            Some(claim) => {
                if input.get("claim").and_then(Value::as_str) != Some(claim.as_str()) {
                    return Ok(out);
                }
                approval.result.take()
            }
            None if approval.once => approval.result.take(),
            None => approval.result.clone(),
        };
        if let Some(result) = result {
            out["result"] = result;
        }
        Ok(out)
    }

    fn decide(&mut self, input: &Value, now_ms: u64, seed: [u8; 16]) -> Result<Value, Response> {
        let decision: Decision =
            serde_json::from_value(input.clone()).map_err(|e| error(ErrorCode::Input, &e.to_string()))?;
        self.prune_approvals(now_ms);
        let index = self
            .approvals
            .iter()
            .position(|a| a.id == decision.id && a.status == Status::Pending)
            .ok_or_else(|| {
                error(
                    ErrorCode::NotFound,
                    &format!("no pending request `{}`", decision.id),
                )
            })?;
        let duration = match (&self.approvals[index].pending, decision.scope) {
            (Pending::Access { .. }, Scope::Once) => Some(ONCE_MS),
            (Pending::Access { .. } | Pending::Grant(_), Scope::Grant) | (Pending::Grant(_), Scope::Once) => {
                grant::parse_duration(decision.duration.as_deref().unwrap_or("30d"))
                    .ok_or_else(|| error(ErrorCode::Input, "for takes 30d, 12h, 2w or until-revoked"))?
            }
            (Pending::Op { .. } | Pending::Login { .. } | Pending::Sign { .. } | Pending::Fill { .. }, _)
                if decision.approve && !self.is_unlocked() =>
            {
                return Err(locked());
            }
            (Pending::Sign { .. }, Scope::Grant) => {
                grant::parse_duration(decision.duration.as_deref().unwrap_or("1h"))
                    .ok_or_else(|| error(ErrorCode::Input, "for takes 30d, 12h, 2w or until-revoked"))?
            }
            _ => None,
        };
        let pending = std::mem::replace(&mut self.approvals[index].pending, Pending::Secret);
        let agent = self.approvals[index].agent.clone().unwrap_or_default();
        let result = if decision.approve {
            self.carry_out(pending, &agent, decision.scope, duration, now_ms, seed)
        } else {
            None
        };
        let approval = &mut self.approvals[index];
        approval.status = if decision.approve {
            Status::Approved
        } else {
            Status::Denied
        };
        approval.decided_ms = Some(now_ms);
        approval.result = result;
        Ok(json!({ "id": approval.id, "status": approval.status, "result": approval.result }))
    }

    fn carry_out(
        &mut self,
        pending: Pending,
        agent: &str,
        scope: Scope,
        duration: Option<u64>,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Option<Value> {
        match pending {
            Pending::Op { op, input, caller } => {
                let spec = registry::op(&op)?;
                let env = Env {
                    now_ms,
                    device: self.clock.device().to_owned(),
                    hlc: self.clock.tick(now_ms),
                    seed,
                    entropy: crate::entropy(),
                    caller,
                    approved: true,
                };
                Some(match spec.run(&self.state, input, &env) {
                    Ok(outcome) => {
                        for effect in &outcome.effects {
                            self.track(effect);
                            self.state.apply(effect);
                        }
                        outcome.output
                    }
                    Err(e) => json!({ "error": e.to_string() }),
                })
            }
            Pending::Grant(input) => {
                let mut input = input;
                input["for"] = json!(match duration {
                    Some(ms) => format!("{}h", ms.div_ceil(60 * 60 * 1000)),
                    None => "until-revoked".to_owned(),
                });
                Some(match self.add_grant(&input, &Caller::Human, now_ms, seed) {
                    Ok(grant) => json!({ "grant": grant["id"] }),
                    Err(Response::Error { message, .. }) => json!({ "error": message }),
                    Err(_) => json!({ "error": "the grant was not added" }),
                })
            }
            Pending::Access {
                project,
                secrets,
                mode,
                command,
            } => {
                let once = scope == Scope::Once;
                let grant = Grant {
                    id: hex_id(seed),
                    project,
                    agent: agent.to_owned(),
                    secrets,
                    modes: vec![mode],
                    commands: command.into_iter().collect(),
                    created_ms: now_ms,
                    expires_ms: duration.map(|ms| now_ms.saturating_add(ms)),
                    once,
                };
                let id = grant.id.clone();
                self.grants.push(grant);
                if !once && let Err(e) = self.save_grants() {
                    return Some(json!({ "error": e.to_string() }));
                }
                Some(json!({ "grant": id, "once": once }))
            }
            Pending::Sign { item, data, flags } => {
                if scope == Scope::Grant {
                    self.ssh_allowed.insert(
                        item.clone(),
                        duration.map_or(u64::MAX, |ms| now_ms.saturating_add(ms)),
                    );
                }
                Some(self.ssh_signature(&item, &data, flags))
            }
            Pending::Login { input, caller, .. } => Some(self.login_values(input, caller, now_ms, seed)),
            Pending::Fill { input } => Some(self.confirmed_fill(input, now_ms)),
            Pending::Secret => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::op_summary;

    #[test]
    fn summaries_leave_values_out() {
        let summary = op_summary(
            "item.create",
            &json!({ "type": "login", "title": "GitHub", "fields": { "password": "hunter2" } }),
        );
        let text = serde_json::to_string(&summary).unwrap_or_default();
        assert!(text.contains("password"));
        assert!(!text.contains("hunter2"));
    }
}
