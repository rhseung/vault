use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use vault_core::registry::Caller;
use vault_core::wire::{ErrorCode, Response};

const KEEP: usize = 5000;
const ROTATE_BYTES: u64 = 5 * 1024 * 1024;

// 값은 기록하지 않는다. 시크릿은 이름, 항목은 id만 남긴다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub at_ms: u64,
    pub agent: Option<String>,
    pub op: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub detail: Map<String, Value>,
}

#[derive(Debug, Default)]
pub struct Audit {
    file: Option<PathBuf>,
    recent: VecDeque<Entry>,
}

#[derive(Debug, Deserialize, Default)]
pub struct Query {
    #[serde(default)]
    pub since_ms: Option<u64>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub op: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

impl Audit {
    pub fn open(&mut self, file: PathBuf) -> io::Result<()> {
        match fs::File::open(&file) {
            Ok(f) => {
                for line in BufReader::new(f).lines() {
                    if let Ok(entry) = serde_json::from_str::<Entry>(&line?) {
                        self.remember(entry);
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        self.file = Some(file);
        Ok(())
    }

    fn remember(&mut self, entry: Entry) {
        if self.recent.len() == KEEP {
            self.recent.pop_front();
        }
        self.recent.push_back(entry);
    }

    pub fn record(&mut self, entry: Entry) {
        if let Some(file) = &self.file {
            // 기록을 못 남겼다고 요청을 실패시키지는 않는다. 디스크가 차면 메모리에만 남는다.
            let _ = append(file, &entry);
        }
        self.remember(entry);
    }

    pub fn query(&self, query: &Query) -> Vec<&Entry> {
        let limit = query.limit.unwrap_or(100).min(KEEP);
        let mut out: Vec<&Entry> = self
            .recent
            .iter()
            .rev()
            .filter(|e| query.since_ms.is_none_or(|since| e.at_ms >= since))
            .filter(|e| query.agent.as_ref().is_none_or(|a| e.agent.as_ref() == Some(a)))
            .filter(|e| query.op.as_ref().is_none_or(|op| &e.op == op))
            .take(limit)
            .collect();
        out.reverse();
        out
    }
}

fn append(file: &PathBuf, entry: &Entry) -> io::Result<()> {
    if fs::metadata(file).is_ok_and(|m| m.len() > ROTATE_BYTES) {
        fs::rename(file, file.with_extension("jsonl.1"))?;
    }
    let mut out = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(file)?;
    let mut line = serde_json::to_vec(entry)?;
    line.push(b'\n');
    out.write_all(&line)
}

pub fn outcome(response: &Response) -> &'static str {
    match response {
        Response::Ok(_) => "ok",
        Response::NeedsApproval { .. } => "approval_required",
        Response::Error { code, .. } => match code {
            ErrorCode::Denied => "denied",
            ErrorCode::Locked => "locked",
            ErrorCode::NotFound => "not_found",
            ErrorCode::Input | ErrorCode::UnknownOp => "invalid",
            ErrorCode::Internal => "error",
        },
    }
}

fn copy(detail: &mut Map<String, Value>, input: &Value, keys: &[&str]) {
    for key in keys {
        if let Some(value) = input.get(*key).filter(|v| !v.is_null()) {
            detail.insert((*key).to_owned(), value.clone());
        }
    }
}

// 기록할 요청인지와 남길 내용을 정한다. 입력을 통째로 남기지 않고 이름과 id만 골라낸다.
pub fn describe(op: &str, input: &Value) -> Option<Map<String, Value>> {
    let mut detail = Map::new();
    match op {
        "daemon.status"
        | "daemon.changes"
        | "daemon.requests"
        | "daemon.approval"
        | "daemon.audit"
        | "daemon.dry-run"
        | "daemon.grant.list"
        | "daemon.proxy.stop"
        | "daemon.remote-records"
        | "daemon.helper"
        | "daemon.helper.report"
        | "daemon.shortcuts"
        | "daemon.agents"
        | "daemon.password" => return None,
        "daemon.use" | "daemon.proxy.start" => {
            copy(&mut detail, input, &["project", "command", "mode"]);
            if op == "daemon.proxy.start" {
                detail.insert("mode".into(), json!("proxy"));
            }
            let names: Vec<&str> = input
                .get("entries")
                .and_then(Value::as_array)
                .map_or_default(|entries| entries.iter().filter_map(|e| e.get("name")?.as_str()).collect());
            detail.insert("secrets".into(), json!(names));
        }
        "daemon.grant.add" => copy(
            &mut detail,
            input,
            &["project", "agent", "secrets", "modes", "commands", "for"],
        ),
        "daemon.grant.revoke" | "daemon.decide" => copy(&mut detail, input, &["id", "approve", "scope"]),
        "daemon.ssh.sign" => copy(&mut detail, input, &["client"]),
        "daemon.decide-remote" => {
            if let Some(answer) = input.get("answer") {
                copy(&mut detail, answer, &["id", "approve", "scope", "device"]);
            }
        }
        "daemon.request" => copy(&mut detail, input, &["kind", "name", "secrets", "project"]),
        "daemon.unlock" | "daemon.lock" | "daemon.age.identity" => {}
        "daemon.fill" | "daemon.login" => {
            copy(&mut detail, input, &["item"]);
            if let Some(page) = input
                .get("page")
                .or_else(|| input.get("url"))
                .and_then(Value::as_str)
            {
                detail.insert("site".into(), json!(vault_core::import::draft::host(page)));
            }
        }
        _ if op.starts_with("daemon.") => return None,
        _ => copy(
            &mut detail,
            input,
            &["id", "item", "ref", "type", "field", "section"],
        ),
    }
    Some(detail)
}

pub fn agent(caller: &Caller) -> Option<String> {
    match caller {
        Caller::Agent { name } => Some(name.clone()),
        Caller::Human => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::describe;

    #[test]
    fn keeps_names_not_values() {
        let detail = describe(
            "daemon.use",
            &json!({ "project": "/p", "mode": "exec", "entries": [{ "name": "STRIPE_KEY", "ref": "vault://personal/x/token", "policy": "exec" }] }),
        );
        let text = serde_json::to_string(&detail).unwrap_or_default();
        assert!(text.contains("STRIPE_KEY"));
        assert!(!text.contains("vault://"));
        let unlock = describe("daemon.unlock", &json!({ "root_key": "c2VjcmV0" }));
        assert!(
            !serde_json::to_string(&unlock)
                .unwrap_or_default()
                .contains("c2VjcmV0")
        );
        let created = describe(
            "item.create",
            &json!({ "type": "login", "title": "GitHub", "fields": { "password": "hunter2" } }),
        );
        assert!(
            !serde_json::to_string(&created)
                .unwrap_or_default()
                .contains("hunter2")
        );
        assert!(describe("daemon.status", &json!({})).is_none());
    }
}
